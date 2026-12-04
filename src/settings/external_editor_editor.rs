//! 设置 › SFTP › 打开文件 › 外部编辑器 (issue #168): a text field for the
//! program 用外部编辑器编辑 opens files with and any arguments, across the
//! row, with the system's file picker beside it. Every change goes to the
//! settings at once; the file lists read it when their menus open.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    setting::RenderOptions,
};
use gpui_kit::*;

use crate::app::CatalogIcon;
use crate::i18n::{UiLocale, t};
use crate::terminal::quote_word;

use super::SettingsStore;

/// The field's text, which keeps the caret while the settings change under
/// it.
pub struct ExternalEditorEditor {
    store: Entity<SettingsStore>,
    input: Entity<InputState>,
    _subscriptions: [Subscription; 3],
}

impl ExternalEditorEditor {
    pub fn new(store: Entity<SettingsStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command = stored(&store, cx).unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("settings.external_editor.placeholder"))
                .default_value(command)
        });
        let subscriptions = [
            cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let command = input.read(cx).value().to_string();
                    this.write(Some(command), cx);
                }
            }),
            // The field's own edits come back the same, but for the blanks
            // around them; anything else (重置, the settings file read
            // anew) shows in it.
            cx.observe_in(&store, window, |this, store, window, cx| {
                let command = stored(&store, cx).unwrap_or_default();
                if this.input.read(cx).value().trim() != command {
                    this.input
                        .update(cx, |input, cx| input.set_value(command, window, cx));
                }
            }),
            cx.observe_global_in::<UiLocale>(window, |this, window, cx| {
                this.input.update(cx, |input, cx| {
                    input.set_placeholder(t!("settings.external_editor.placeholder"), window, cx)
                });
            }),
        ];
        Self {
            store,
            input,
            _subscriptions: subscriptions,
        }
    }

    /// Open files with `command` from now on, `None` for no external
    /// editor: from the file picker or 重置.
    pub(super) fn choose(
        &mut self,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |input, cx| {
            input.set_value(command.clone().unwrap_or_default(), window, cx)
        });
        self.write(command, cx);
    }

    /// Ask for the program with the system's picker: a Mac app is chosen as
    /// a file.
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("settings.external_editor.browse_prompt")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.choose(Some(quote_word(&path.to_string_lossy())), window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn write(&self, command: Option<String>, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.update(|settings| settings.external_editor.command = command, cx)
        });
    }
}

/// The program the settings hold, `None` for none.
fn stored(store: &Entity<SettingsStore>, cx: &App) -> Option<String> {
    store.read(cx).settings().external_editor.command
}

/// The row's control, under its title: the field across the row, and
/// 选择程序… beside it.
pub(super) fn external_editor_field(
    editor: &Entity<ExternalEditorEditor>,
    options: &RenderOptions,
    cx: &App,
) -> Div {
    let this = editor.read(cx);
    let browse_editor = editor.downgrade();
    h_flex()
        .w_full()
        .gap_2()
        .child(
            Input::new(&this.input)
                .id("external-editor")
                .aria_label(t!("settings.external_editor.title"))
                .with_size(options.size())
                .font_family(cx.theme().mono_font_family.clone())
                .flex_1()
                .min_w_0(),
        )
        .child(
            Button::new("browse-external-editor")
                .outline()
                .with_size(options.size())
                .icon(Icon::new(CatalogIcon::FileSearch))
                .label(t!("settings.external_editor.browse"))
                .on_click(move |_, window, cx| {
                    browse_editor
                        .update(cx, |editor, cx| editor.browse(window, cx))
                        .ok();
                }),
        )
}
