//! 设置 › SFTP › 本地目录 › 默认打开目录: a text field for the folder the
//! local side of a new SFTP tab opens in, across the row, with the system's
//! folder picker beside it. Every change goes to the settings at once; a tab
//! reads it as it opens.

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    setting::RenderOptions,
};
use gpui_kit::*;

use crate::i18n::{UiLocale, t};

use super::SettingsStore;

/// The field's text, which keeps the caret while the settings change under
/// it.
pub struct LocalFolderEditor {
    store: Entity<SettingsStore>,
    input: Entity<InputState>,
    _subscriptions: [Subscription; 3],
}

impl LocalFolderEditor {
    pub fn new(store: Entity<SettingsStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folder = stored(&store, cx).unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("settings.local_folder.placeholder"))
                .default_value(folder)
        });
        let subscriptions = [
            cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let folder = input.read(cx).value().to_string();
                    this.write(Some(folder), cx);
                }
            }),
            // The field's own edits come back the same, but for the blanks
            // around them; anything else (重置, the settings file read
            // anew) shows in it.
            cx.observe_in(&store, window, |this, store, window, cx| {
                let folder = stored(&store, cx).unwrap_or_default();
                if this.input.read(cx).value().trim() != folder {
                    this.input
                        .update(cx, |input, cx| input.set_value(folder, window, cx));
                }
            }),
            cx.observe_global_in::<UiLocale>(window, |this, window, cx| {
                this.input.update(cx, |input, cx| {
                    input.set_placeholder(t!("settings.local_folder.placeholder"), window, cx)
                });
            }),
        ];
        Self {
            store,
            input,
            _subscriptions: subscriptions,
        }
    }

    /// Open new tabs in `folder` from now on, `None` for home: from the
    /// folder picker or 重置.
    pub(super) fn choose(
        &mut self,
        folder: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |input, cx| {
            input.set_value(folder.clone().unwrap_or_default(), window, cx)
        });
        self.write(folder, cx);
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings.local_folder.browse_prompt")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.choose(Some(path.to_string_lossy().into_owned()), window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn write(&self, folder: Option<String>, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.update(|settings| settings.local_folders.start = folder, cx)
        });
    }
}

/// The folder the settings hold, `None` for home.
fn stored(store: &Entity<SettingsStore>, cx: &App) -> Option<String> {
    store.read(cx).settings().local_folders.start
}

/// The row's control, under its title: the field across the row, and
/// 选择目录… beside it.
pub(super) fn local_folder_field(
    editor: &Entity<LocalFolderEditor>,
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
                .id("local-folder")
                .aria_label(t!("settings.local_folder.title"))
                .with_size(options.size())
                .font_family(cx.theme().mono_font_family.clone())
                .flex_1()
                .min_w_0(),
        )
        .child(
            Button::new("browse-local-folder")
                .outline()
                .with_size(options.size())
                .icon(Icon::new(IconName::FolderOpen))
                .label(t!("settings.local_folder.browse"))
                .on_click(move |_, window, cx| {
                    browse_editor
                        .update(cx, |editor, cx| editor.browse(window, cx))
                        .ok();
                }),
        )
}
