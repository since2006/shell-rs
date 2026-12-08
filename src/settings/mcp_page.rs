use super::SettingsStore;
use crate::{
    i18n::t,
    mcp_access::{HistoryRow, PAGE_SIZE, history_path, search},
};
use gpui_kit::component::{
    Disableable as _, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::*;

pub(super) struct McpPage {
    store: Entity<SettingsStore>,
    allow: Entity<TextareaState>,
    deny: Entity<TextareaState>,
    filter: Entity<InputState>,
    query: String,
    rows: Vec<HistoryRow>,
    more: bool,
    message: Option<SharedString>,
    loading: Option<Task<()>>,
    _changes: [Subscription; 2],
}

impl McpPage {
    pub fn new(store: Entity<SettingsStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = store.read(cx).settings();
        let allow = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .default_value(settings.mcp_allowlist)
        });
        let deny = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .default_value(settings.mcp_denylist)
        });
        let filter = cx.new(|cx| InputState::new(window, cx));
        let changes = [&allow, &deny]
            .map(|input| cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify()));
        Self {
            store,
            allow,
            deny,
            filter,
            query: String::new(),
            rows: Vec::new(),
            more: false,
            message: None,
            loading: None,
            _changes: changes,
        }
    }

    fn save(&self, cx: &mut Context<Self>) {
        let allow = self.allow.read(cx).value().to_string();
        let deny = self.deny.read(cx).value().to_string();
        self.store.update(cx, |store, cx| {
            store.update(
                |s| {
                    s.mcp_allowlist = allow;
                    s.mcp_denylist = deny;
                },
                cx,
            )
        });
        cx.notify();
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx).settings();
        let changed = self.allow.read(cx).value().as_ref() != s.mcp_allowlist.as_str()
            || self.deny.read(cx).value().as_ref() != s.mcp_denylist.as_str();
        let mut view = v_flex()
            .w_full()
            .gap_2()
            .child(t!("settings.mcp.allowlist"))
            .child(Textarea::new(&self.allow).text_sm())
            .child(t!("settings.mcp.denylist"))
            .child(Textarea::new(&self.deny).text_sm())
            .child(
                h_flex().child(
                    Button::new("mcp-save-rules")
                        .outline()
                        .small()
                        .disabled(!changed)
                        .label(t!("settings.mcp.save_rules"))
                        .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                ),
            )
            .child(t!("settings.mcp.history"))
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
            let status = match r.status.as_str() {
                "success" => t!("settings.mcp.success"),
                "failed" => t!("settings.mcp.failed"),
                "blocked" => t!("settings.mcp.blocked"),
                _ => t!("settings.mcp.started"),
            };
            view = view.child(
                v_flex()
                    .gap_1()
                    .child(format!("{}   {}   {}", r.time, r.tool, status))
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
