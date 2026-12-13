mod command_text;

use super::SettingsStore;
use crate::{
    i18n::t,
    mcp_access::{HistoryRow, PAGE_SIZE, history_path, search},
    mcp_approvals::{Decision, Policy, Request, Rule},
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub(super) struct HistoryNavigation;
impl EventEmitter<HistoryNavigation> for McpPage {}

fn command_label(text: &str, cx: &App) -> Div {
    use command_text::Part;
    let theme = cx.theme();
    let syntax = &theme.highlight_theme.style.syntax;
    let highlights = command_text::parts(text)
        .into_iter()
        .map(|(range, part)| {
            let (capture, fallback) = match part {
                Part::Program => ("function", theme.primary),
                Part::Option => ("property", theme.primary),
                Part::Argument => ("string", theme.foreground),
                Part::Number => ("number", theme.success),
                Part::Pattern => ("keyword", theme.warning),
            };
            (
                range,
                syntax.style(capture).unwrap_or(HighlightStyle {
                    color: Some(fallback),
                    ..Default::default()
                }),
            )
        })
        .collect::<Vec<_>>();
    div()
        .font_family(theme.mono_font_family.clone())
        .child(StyledText::new(text.to_owned()).with_highlights(highlights))
}

struct RuleEditor {
    id: Option<i64>,
    input: Entity<InputState>,
}

pub(super) struct McpPage {
    pub(super) history_open: bool,
    store: Entity<SettingsStore>,
    allow: Vec<Rule>,
    editor: Option<RuleEditor>,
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
            editor: None,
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

    fn start_edit(&mut self, id: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let text = self
            .allow
            .iter()
            .find(|r| Some(r.id) == id)
            .map(|r| r.expression.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        input.update(cx, |input, cx| input.focus(window, cx));
        self.editor = Some(RuleEditor { id, input });
        self.approval_note = None;
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let result = (|| -> anyhow::Result<()> {
            let p = self.policy(cx)?;
            self.allow = p.rules()?;
            self.allow.sort_by_cached_key(|r| {
                (
                    r.expression.trim_start_matches('^').to_ascii_lowercase(),
                    r.id,
                )
            });
            self.requests = p.pending()?;
            Ok(())
        })();
        self.loaded = true;
        self.approval_note = result.err().map(|e| e.to_string());
        cx.notify();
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
    fn save_row(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        match self
            .policy(cx)
            .and_then(|p| p.save(editor.id, editor.input.read(cx).value().as_ref()))
        {
            Ok(_) => {
                self.editor = None;
                self.refresh(cx);
            }
            Err(e) => {
                self.approval_note = Some(e.to_string());
                cx.notify();
            }
        }
    }

    fn remove_row(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.editor.as_ref().and_then(|e| e.id)
            && let Err(e) = self.policy(cx).and_then(|p| p.remove(id))
        {
            self.approval_note = Some(e.to_string());
            cx.notify();
            return;
        }
        self.editor = None;
        self.refresh(cx);
    }

    fn rule_row(&self, rule: Option<&Rule>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = rule.map(|r| r.id);
        let mut row = div();
        if let Some(editor) = self.editor.as_ref().filter(|e| e.id == id) {
            let key = editor.input.entity_id();
            row = row
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if this
                            .editor
                            .as_ref()
                            .is_some_and(|e| e.input.entity_id() == key)
                        {
                            this.editor = None;
                            this.approval_note = None;
                            cx.notify();
                        }
                    }),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Input::new(&editor.input)
                                .id(("mcp-rule", key.as_u64() as usize))
                                .font_family(cx.theme().mono_font_family.clone())
                                .flex_1(),
                        )
                        .child(
                            Button::new("save-rule")
                                .small()
                                .outline()
                                .label(t!("settings.mcp.save_one"))
                                .on_click(cx.listener(|this, _, _, cx| this.save_row(cx))),
                        )
                        .child(
                            Button::new("remove-rule")
                                .small()
                                .outline()
                                .label(t!("settings.mcp.remove"))
                                .on_click(cx.listener(|this, _, _, cx| this.remove_row(cx))),
                        ),
                );
        } else if let Some(rule) = rule {
            row = row.child(
                Button::new(("view-rule", rule.id as usize))
                    .ghost()
                    .small()
                    .w_full()
                    .child(command_label(&rule.expression, cx).w_full().min_w_0())
                    .tooltip(t!("settings.mcp.edit_one"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.start_edit(id, window, cx)),
                    ),
            );
        }
        row
    }

    fn decide(&mut self, id: i64, choice: Decision, cx: &mut Context<Self>) {
        match self.policy(cx).and_then(|mut p| p.decide(id, choice)) {
            Ok(()) => {
                self.preview = None;
                self.refresh(cx)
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.decide(id, Decision::Similar, cx)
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
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.decide(id, Decision::Exact, cx)),
                        ),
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
        h_flex()
            .gap_2()
            .child(command_label(value, cx).flex_1().min_w_0())
            .child(actions)
            .child(
                Button::new(("reject", id as usize))
                    .small()
                    .outline()
                    .label(t!("settings.mcp.reject"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.decide(id, Decision::Reject, cx)),
                    ),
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.loaded {
            self.refresh(cx);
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
                .children(self.allow.iter().map(|r| self.rule_row(Some(r), cx)))
                .when(
                    self.editor.as_ref().is_some_and(|e| e.id.is_none()),
                    |list| list.child(self.rule_row(None, cx)),
                )
                .child(
                    h_flex().child(
                        Button::new("mcp-add-rule")
                            .small()
                            .outline()
                            .label("+")
                            .tooltip(t!("settings.mcp.add"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.start_edit(None, w, cx);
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
                    .child(format!("{}   {}", r.bastion, r.target))
                    .children((!r.commands.is_empty()).then(|| command_label(&r.commands, cx)))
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

#[cfg(test)]
mod tests {
    use super::{McpPage, Rule, SettingsStore};
    use gpui_kit::{AppContext as _, TestAppContext};

    #[gpui_kit::test]
    fn switching_rules_and_adding_discards_the_previous_draft(cx: &mut TestAppContext) {
        cx.update(gpui_kit::component::init);
        cx.add_empty_window().update(|window, app| {
            let store = app.new(|_| SettingsStore::in_memory());
            let page = app.new(|cx| McpPage::new(store, window, cx));
            page.update(app, |page, cx| {
                for (id, name) in [(1, "hostname"), (2, "date")] {
                    page.allow.push(Rule {
                        id,
                        expression: name.into(),
                        bastion: String::new(),
                        target: String::new(),
                    });
                }
                page.start_edit(Some(1), window, cx);
                page.editor.as_ref().unwrap().input.update(cx, |input, cx| {
                    input.set_value("unsaved", window, cx);
                });
                page.start_edit(Some(2), window, cx);
                assert_eq!(
                    page.editor
                        .as_ref()
                        .unwrap()
                        .input
                        .read(cx)
                        .value()
                        .as_ref(),
                    "date"
                );
                page.start_edit(Some(1), window, cx);
                assert_eq!(
                    page.editor
                        .as_ref()
                        .unwrap()
                        .input
                        .read(cx)
                        .value()
                        .as_ref(),
                    "hostname"
                );
                page.start_edit(None, window, cx);
                page.editor.as_ref().unwrap().input.update(cx, |input, cx| {
                    input.set_value("discard this too", window, cx);
                });
                page.start_edit(None, window, cx);
                assert!(
                    page.editor
                        .as_ref()
                        .unwrap()
                        .input
                        .read(cx)
                        .value()
                        .is_empty()
                );
                assert_eq!(page.allow.len(), 2);
            });
        });
    }
}
