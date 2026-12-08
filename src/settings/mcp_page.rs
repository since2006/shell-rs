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
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::*;

pub(super) struct HistoryNavigation;
impl EventEmitter<HistoryNavigation> for McpPage {}

struct RuleEditor {
    id: Option<i64>,
    scope: String,
    sort_key: String,
    input: Entity<InputState>,
}

pub(super) struct McpPage {
    pub(super) history_open: bool,
    store: Entity<SettingsStore>,
    allow: Vec<RuleEditor>,
    preview: Option<i64>,
    filter: Entity<InputState>,
    loaded: bool,
    requests: Vec<Request>,
    approval_note: Option<String>,
    query: String,
    rows: Vec<HistoryRow>,
    more: bool,
    message: Option<SharedString>,
    loading: Option<Task<()>>,
    watch: Option<Task<()>>,
}

impl McpPage {
    pub fn new(store: Entity<SettingsStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx));
        Self {
            history_open: false,
            loaded: false,
            requests: Vec::new(),
            approval_note: None,
            store,
            allow: Vec::new(),
            preview: None,
            filter,
            query: String::new(),
            rows: Vec::new(),
            more: false,
            message: None,
            loading: None,
            watch: None,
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
                    t!("settings.mcp.scope", ip = r.target, bastion = r.bastion).to_string()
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
            sort_key: text.trim_start_matches('^').to_ascii_lowercase(),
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
            self.sort_rows();
            self.requests = p.pending()?;
            Ok(())
        })();
        self.loaded = true;
        self.approval_note = result.err().map(|e| e.to_string());
        cx.notify();
    }

    fn sort_rows(&mut self) {
        self.allow.sort_by(|a, b| {
            (a.id.is_none(), &a.sort_key, a.id).cmp(&(b.id.is_none(), &b.sort_key, b.id))
        });
    }

    fn watch_pending(&mut self, cx: &mut Context<Self>) {
        self.watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let pending = cx
                    .background_spawn(async { Policy::read_pending(&history_path()) })
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if let Ok(rows) = pending
                            && rows != this.requests
                        {
                            this.requests = rows;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
    fn save_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let row = &self.allow[index];
        match self
            .policy(cx)
            .and_then(|p| p.save(row.id, row.input.read(cx).value().as_ref()))
        {
            Ok(id) => {
                self.allow[index].id = Some(id);
                self.allow[index].sort_key = self.allow[index]
                    .input
                    .read(cx)
                    .value()
                    .trim()
                    .trim_start_matches('^')
                    .to_ascii_lowercase();
                self.sort_rows();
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
            Ok(()) => {
                self.preview = None;
                self.refresh(window, cx)
            }
            Err(e) => {
                self.approval_note = Some(e.to_string());
                cx.notify();
            }
        }
    }
    fn pending_row(&self, r: &Request, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = r.id;
        let preview = self.preview == Some(id);
        let value = if preview { &r.suggested } else { &r.command };
        let mut actions = h_flex().gap_2();
        if preview {
            actions = actions
                .child(
                    Button::new(("confirm-like", id as usize))
                        .small()
                        .outline()
                        .label(t!("settings.mcp.confirm_pattern"))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.decide(id, Decision::Similar, w, cx)
                        })),
                )
                .child(
                    Button::new(("cancel-preview", id as usize))
                        .small()
                        .outline()
                        .label(t!("settings.mcp.back_command"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.preview = None;
                            cx.notify();
                        })),
                );
        } else {
            actions = actions
                .child(
                    Button::new(("approve", id as usize))
                        .small()
                        .outline()
                        .label(t!("settings.mcp.exact"))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.decide(id, Decision::Exact, w, cx)
                        })),
                )
                .child(
                    Button::new(("preview", id as usize))
                        .small()
                        .outline()
                        .label(t!("settings.mcp.similar"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.preview = Some(id);
                            cx.notify();
                        })),
                );
        }
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(value.clone()))
                    .child(actions)
                    .child(
                        Button::new(("reject", id as usize))
                            .small()
                            .outline()
                            .label(t!("settings.mcp.reject"))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.decide(id, Decision::Reject, w, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!(
                        "settings.mcp.scope",
                        ip = r.target.clone(),
                        bastion = r.bastion.clone()
                    )),
            )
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
        if self.watch.is_none() {
            self.watch_pending(cx);
        }
        if !self.history_open {
            return v_flex()
                .w_full()
                .gap_2()
                .child(t!("settings.mcp.allowlist"))
                .children(self.requests.iter().map(|r| self.pending_row(r, cx)))
                .children(self.approval_note.clone())
                .children(self.allow.iter().enumerate().map(|(i, row)| {
                    v_flex()
                        .gap_1()
                        .child(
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
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.remove_row(i, cx)
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(row.scope.clone()),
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
