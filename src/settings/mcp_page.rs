use super::SettingsStore;
use crate::{
    i18n::t,
    mcp_access::{HistoryRow, PAGE_SIZE, history_path, search},
    mcp_approvals::{Decision, Policy, Request, Rule},
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::*;

pub(super) struct HistoryNavigation;
impl EventEmitter<HistoryNavigation> for McpPage {}

struct RuleEditor {
    id: Option<i64>,
    scope: String,
    input: Entity<InputState>,
}

pub(super) struct McpPage {
    pub(super) history_open: bool,
    store: Entity<SettingsStore>,
    allow: Vec<RuleEditor>,
    deny: Entity<TextareaState>,
    filter: Entity<InputState>,
    loaded: bool,
    requests: Vec<Request>,
    approval_note: Option<String>,
    query: String,
    rows: Vec<HistoryRow>,
    more: bool,
    message: Option<SharedString>,
    loading: Option<Task<()>>,
    _deny_changes: Subscription,
}

impl McpPage {
    pub fn new(store: Entity<SettingsStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = store.read(cx).settings();
        let deny = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .default_value(settings.mcp_denylist)
        });
        let filter = cx.new(|cx| InputState::new(window, cx));
        let deny_changes = cx.subscribe(&deny, |_, _, _: &InputEvent, cx| cx.notify());
        Self {
            history_open: false,
            loaded: false,
            requests: Vec::new(),
            approval_note: None,
            store,
            allow: Vec::new(),
            deny,
            filter,
            query: String::new(),
            rows: Vec::new(),
            more: false,
            message: None,
            loading: None,
            _deny_changes: deny_changes,
        }
    }

    fn policy(&self, cx: &App) -> anyhow::Result<Policy> {
        Policy::open(
            &history_path(),
            &self.store.read(cx).settings().mcp_allowlist,
        )
    }

    fn editor(rule: Option<Rule>, window: &mut Window, cx: &mut Context<Self>) -> RuleEditor {
        let (id, scope, text) = match rule {
            Some(r) => (
                Some(r.id),
                if r.target.is_empty() {
                    t!("settings.mcp.all_targets").to_string()
                } else {
                    format!("{}   {}", r.bastion, r.target)
                },
                r.expression,
            ),
            None => (
                None,
                t!("settings.mcp.all_targets").to_string(),
                String::new(),
            ),
        };
        RuleEditor {
            id,
            scope,
            input: cx.new(|cx| InputState::new(window, cx).default_value(text)),
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = (|| -> anyhow::Result<()> {
            let p = self.policy(cx)?;
            let rules = p.rules()?;
            self.allow
                .retain(|e| e.id.is_none() || rules.iter().any(|r| Some(r.id) == e.id));
            for r in rules {
                if !self.allow.iter().any(|e| e.id == Some(r.id)) {
                    self.allow.push(Self::editor(Some(r), window, cx));
                }
            }
            self.requests = p.pending()?;
            Ok(())
        })();
        self.loaded = true;
        self.approval_note = result.err().map(|e| e.to_string());
        cx.notify();
    }

    fn save_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let row = &self.allow[index];
        match self
            .policy(cx)
            .and_then(|p| p.save(row.id, row.input.read(cx).value().as_ref()))
        {
            Ok(id) => {
                self.allow[index].id = Some(id);
                self.approval_note = Some(t!("settings.mcp.saved").to_string());
            }
            Err(e) => self.approval_note = Some(e.to_string()),
        }
        cx.notify();
    }
    fn remove_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let result = self.allow[index]
            .id
            .map(|id| self.policy(cx)?.remove(id))
            .transpose();
        match result {
            Ok(_) => {
                self.allow.remove(index);
                self.approval_note = None;
            }
            Err(e) => self.approval_note = Some(e.to_string()),
        }
        cx.notify();
    }

    fn decide(&mut self, id: i64, choice: Decision, window: &mut Window, cx: &mut Context<Self>) {
        match self.policy(cx).and_then(|mut p| p.decide(id, choice)) {
            Ok(()) => self.refresh(window, cx),
            Err(e) => {
                self.approval_note = Some(e.to_string());
                cx.notify();
            }
        }
    }
    fn approvals(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        v_flex()
            .gap_2()
            .child(
                h_flex().gap_2().child(t!("settings.mcp.requests")).child(
                    Button::new("approval-refresh")
                        .small()
                        .outline()
                        .label(t!("settings.mcp.review"))
                        .on_click(cx.listener(|this, _, w, cx| this.refresh(w, cx))),
                ),
            )
            .children(
                self.requests
                    .is_empty()
                    .then(|| t!("settings.mcp.no_requests")),
            )
            .children(self.requests.iter().map(|r| {
                let id = r.id;
                v_flex()
                    .gap_1()
                    .child(format!("#{}   {}   {}", id, r.bastion, r.target))
                    .child(r.command.clone())
                    .child(r.suggested.clone())
                    .child(
                        h_flex().gap_2().children(
                            [
                                ("exact", t!("settings.mcp.exact"), Decision::Exact),
                                ("similar", t!("settings.mcp.similar"), Decision::Similar),
                                ("reject", t!("settings.mcp.reject"), Decision::Reject),
                            ]
                            .into_iter()
                            .map(|(key, label, choice)| {
                                Button::new((key, id as usize))
                                    .outline()
                                    .small()
                                    .label(label)
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.decide(id, choice, w, cx)
                                    }))
                            }),
                        ),
                    )
            }))
    }

    fn load(&mut self, older: bool, cx: &mut Context<Self>) {
        let before = if older {
            self.rows.last().map(|r| r.id)
        } else {
            None
        };
        if !older {
            self.query = self.filter.read(cx).value().trim().to_owned();
        }
        let term = self.query.clone();
        let work = cx.background_spawn(async move { search(&history_path(), &term, before) });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                this.rows.clear();
                this.more = false;
                this.message = match result {
                    Ok(mut rows) => {
                        this.more = rows.len() > PAGE_SIZE;
                        rows.truncate(PAGE_SIZE);
                        this.rows = rows;
                        this.rows.is_empty().then(|| t!("settings.mcp.no_history"))
                    }
                    Err(e) => Some(t!("settings.mcp.history_error", error = e.to_string())),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for McpPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.loaded {
            self.refresh(window, cx);
        }
        let changed = self.deny.read(cx).value().as_ref()
            != self.store.read(cx).settings().mcp_denylist.as_str();
        if !self.history_open {
            return v_flex()
                .w_full()
                .gap_2()
                .child(t!("settings.mcp.allowlist"))
                .children(self.approval_note.clone())
                .children(self.allow.iter().enumerate().map(|(i, row)| {
                    v_flex().gap_1().child(row.scope.clone()).child(
                        h_flex()
                            .gap_2()
                            .child(Input::new(&row.input).id(("mcp-rule", i)).flex_1())
                            .child(
                                Button::new(("save-rule", i))
                                    .small()
                                    .outline()
                                    .label(t!("settings.mcp.save_one"))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.save_row(i, cx)),
                                    ),
                            )
                            .child(
                                Button::new(("remove-rule", i))
                                    .small()
                                    .outline()
                                    .label(t!("settings.mcp.remove"))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.remove_row(i, cx)),
                                    ),
                            ),
                    )
                }))
                .child(
                    h_flex().child(
                        Button::new("mcp-add-rule")
                            .small()
                            .outline()
                            .label("+")
                            .tooltip(t!("settings.mcp.add"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.allow.push(Self::editor(None, w, cx));
                                cx.notify();
                            })),
                    ),
                )
                .child(t!("settings.mcp.denylist"))
                .child(Textarea::new(&self.deny).text_sm())
                .child(
                    h_flex().child(
                        Button::new("mcp-save-rules")
                            .outline()
                            .small()
                            .disabled(!changed)
                            .label(t!("settings.mcp.save_rules"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let deny = this.deny.read(cx).value().to_string();
                                this.store
                                    .update(cx, |st, cx| st.update(|s| s.mcp_denylist = deny, cx));
                                cx.notify();
                            })),
                    ),
                )
                .child(self.approvals(cx))
                .child(
                    h_flex().child(
                        Button::new("mcp-open-history")
                            .outline()
                            .small()
                            .label(t!("settings.mcp.open_history"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.history_open = true;
                                this.load(false, cx);
                                cx.emit(HistoryNavigation);
                            })),
                    ),
                );
        }
        let mut view = v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("mcp-history-back")
                            .outline()
                            .small()
                            .label(t!("settings.mcp.back"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.history_open = false;
                                cx.emit(HistoryNavigation);
                                cx.notify();
                            })),
                    )
                    .child(t!("settings.mcp.history")),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Input::new(&self.filter)
                            .id("mcp-history-filter")
                            .aria_label(t!("settings.mcp.search"))
                            .flex_1(),
                    )
                    .child(
                        Button::new("mcp-history-search")
                            .outline()
                            .small()
                            .label(t!("settings.mcp.search"))
                            .disabled(self.loading.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.load(false, cx))),
                    ),
            );
        if let Some(message) = &self.message {
            view = view.child(message.clone());
        }
        for r in &self.rows {
            let (status, color) = match r.status.as_str() {
                "success" => (t!("settings.mcp.success"), cx.theme().success),
                "failed" => (t!("settings.mcp.failed"), cx.theme().danger),
                "blocked" => (t!("settings.mcp.blocked"), rgb(0xd97706).into()),
                "requested" => (t!("settings.mcp.requested"), cx.theme().muted_foreground),
                _ => (t!("settings.mcp.started"), cx.theme().muted_foreground),
            };
            view = view.child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(format!("{}   {}", r.time, r.tool))
                            .child(div().text_color(color).child(status)),
                    )
                    .child(format!("{}   {}   {}", r.bastion, r.target, r.commands))
                    .children(
                        r.exit_code
                            .map(|code| format!("{} {code}", t!("settings.mcp.exit_code"))),
                    )
                    .children(r.output.clone())
                    .text_sm(),
            );
        }
        if self.more {
            view = view.child(
                Button::new("mcp-history-older")
                    .outline()
                    .small()
                    .disabled(self.loading.is_some())
                    .label(t!("settings.mcp.older"))
                    .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
            );
        }
        view
    }
}
