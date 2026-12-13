//! A folder of this computer SFTP uses, as a text field across the row with
//! the system's folder picker beside it: 设置 › SFTP › 本地目录 › 默认打开
//! 目录, where the local side of a new SFTP tab opens, and › 打开文件 › 临时
//! 文件夹, where the copies of remote files opened with programs here go.
//! Every change goes to the settings at once; a tab reads it as it needs it.

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    setting::RenderOptions,
};
use gpui_kit::*;

use crate::i18n::{UiLocale, t};

use super::{AppSettings, SettingsStore};

/// Which folder a field sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalFolder {
    /// 默认打开目录: `None` is home.
    Start,
    /// 临时文件夹: `None` is the system's temporary folder.
    Temporary,
}

impl LocalFolder {
    /// The folder the settings hold.
    pub(super) fn stored(self, settings: &AppSettings) -> Option<String> {
        let folders = &settings.local_folders;
        match self {
            Self::Start => folders.start.clone(),
            Self::Temporary => folders.temporary.clone(),
        }
    }

    fn store(self, settings: &mut AppSettings, folder: Option<String>) {
        let folders = &mut settings.local_folders;
        match self {
            Self::Start => folders.start = folder,
            Self::Temporary => folders.temporary = folder,
        }
    }

    fn title(self) -> SharedString {
        match self {
            Self::Start => t!("settings.local_folder.title"),
            Self::Temporary => t!("settings.temporary_folder.title"),
        }
    }

    /// What an empty field means.
    fn placeholder(self) -> SharedString {
        match self {
            Self::Start => t!("settings.local_folder.placeholder"),
            Self::Temporary => t!("settings.temporary_folder.placeholder"),
        }
    }

    fn browse_prompt(self) -> SharedString {
        match self {
            Self::Start => t!("settings.local_folder.browse_prompt"),
            Self::Temporary => t!("settings.temporary_folder.browse_prompt"),
        }
    }

    /// The field's id; its picker's is `browse-` and this.
    fn id(self) -> &'static str {
        match self {
            Self::Start => "local-folder",
            Self::Temporary => "temporary-folder",
        }
    }
}

/// The field's text, which keeps the caret while the settings change under
/// it.
pub struct LocalFolderEditor {
    folder: LocalFolder,
    store: Entity<SettingsStore>,
    input: Entity<InputState>,
    _subscriptions: [Subscription; 3],
}

impl LocalFolderEditor {
    pub fn new(
        folder: LocalFolder,
        store: Entity<SettingsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let kind = folder;
        let folder = stored(kind, &store, cx).unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(kind.placeholder())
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
            cx.observe_in(&store, window, move |this, store, window, cx| {
                let folder = stored(kind, &store, cx).unwrap_or_default();
                if this.input.read(cx).value().trim() != folder {
                    this.input
                        .update(cx, |input, cx| input.set_value(folder, window, cx));
                }
            }),
            cx.observe_global_in::<UiLocale>(window, move |this, window, cx| {
                this.input.update(cx, |input, cx| {
                    input.set_placeholder(kind.placeholder(), window, cx)
                });
            }),
        ];
        Self {
            folder: kind,
            store,
            input,
            _subscriptions: subscriptions,
        }
    }

    /// Use `folder` from now on, `None` for what an empty field means: from
    /// the folder picker or 重置.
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
            prompt: Some(self.folder.browse_prompt()),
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
        let kind = self.folder;
        self.store.update(cx, |store, cx| {
            store.update(|settings| kind.store(settings, folder), cx)
        });
    }
}

/// The folder the settings hold.
fn stored(folder: LocalFolder, store: &Entity<SettingsStore>, cx: &App) -> Option<String> {
    folder.stored(&store.read(cx).settings())
}

/// The row's control, under its title: the field across the row, and
/// 选择目录… beside it.
pub(super) fn local_folder_field(
    editor: &Entity<LocalFolderEditor>,
    options: &RenderOptions,
    cx: &App,
) -> Div {
    let this = editor.read(cx);
    let id = this.folder.id();
    let browse_editor = editor.downgrade();
    h_flex()
        .w_full()
        .gap_2()
        .child(
            Input::new(&this.input)
                .id(id)
                .aria_label(this.folder.title())
                .with_size(options.size())
                .font_family(cx.theme().mono_font_family.clone())
                .flex_1()
                .min_w_0(),
        )
        .child(
            Button::new(SharedString::from(format!("browse-{id}")))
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
