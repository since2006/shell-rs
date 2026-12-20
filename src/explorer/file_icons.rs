//! The icon before a name in the SFTP lists, in the style chosen in
//! 设置 › SFTP: the interface's own monochrome glyphs, or color ones that
//! tell folders from files and a few types of files apart.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use super::file_icons_table::{FILE_EXTENSIONS, FILE_NAMES};
use super::{FileEntry, FileKind};
use crate::app::CatalogIcon;

/// 图标风格: color, as in WinSCP and Xftp, until the user picks
/// another. A global, set from the settings like `FileSizeFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileIconStyle {
    /// Like every other icon in the app.
    Monochrome,
    /// A flat icon for each type, in one color of its own.
    #[default]
    Color,
    /// 彩色经典: Windows's folder, and files as sheets of paper with a mark
    /// for the type, as Xftp shows them (issue #227).
    Classic,
}

impl Global for FileIconStyle {}

impl FileIconStyle {
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// What the color styles tell apart. A few types on purpose: with an icon
/// for every language, tool and common folder name, as in an editor, a list
/// was so colorful that folders no longer stood out (issue #227).
macro_rules! file_types {
    ($($(#[$doc:meta])* $kind:ident => $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum FileType {
            $($(#[$doc])* $kind,)*
        }

        impl FileType {
            /// The icon's asset in the Color style.
            fn color_icon(self) -> &'static str {
                match self {
                    $(Self::$kind => concat!("icons/files/color/", $file, ".svg"),)*
                }
            }

            /// The icon's asset in the Classic style.
            fn classic_icon(self) -> &'static str {
                match self {
                    $(Self::$kind => concat!("icons/files/classic/", $file, ".svg"),)*
                }
            }
        }

        /// The color icons, for the application's asset source: the Color
        /// style's are drawn from Material Icon Theme (MIT), the Classic
        /// style's after Win11 Icon Theme (GPL-3.0).
        pub const FILE_ICON_ASSETS: &[(&str, &[u8])] = &[$(
            (
                concat!("icons/files/color/", $file, ".svg"),
                include_bytes!(concat!("../../assets/icons/files/color/", $file, ".svg")),
            ),
            (
                concat!("icons/files/classic/", $file, ".svg"),
                include_bytes!(concat!("../../assets/icons/files/classic/", $file, ".svg")),
            ),
        )*];
    };
}

file_types! {
    /// Every folder, whatever its name.
    Folder => "folder",
    /// Shell scripts, and programs and their libraries.
    Script => "script",
    Code => "code",
    /// Settings, and data written like them (JSON, YAML).
    Config => "config",
    /// Archives, packages and disk images.
    Archive => "archive",
    Image => "image",
    /// Sound and video.
    Media => "media",
    Document => "document",
    /// Keys and certificates.
    Key => "key",
    Database => "database",
    /// Anything else: logs, plain text, files nothing is known of.
    Other => "other",
}

/// What a row names, as far as its icon goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileIconKind {
    /// `..`.
    Parent,
    Folder,
    File,
    /// A symbolic link to a folder.
    FolderLink,
    /// A symbolic link to a file, or a broken one.
    FileLink,
}

impl FileIconKind {
    fn is_folder(self) -> bool {
        matches!(self, Self::Parent | Self::Folder | Self::FolderLink)
    }

    fn is_link(self) -> bool {
        matches!(self, Self::FolderLink | Self::FileLink)
    }
}

/// The icon of a file or folder, in the style the settings ask for. A color
/// icon is a little larger than a glyph, as a filled shape reads smaller
/// than an outline; a link's carries a small arrow in its corner, as in
/// Windows.
#[derive(IntoElement)]
pub struct FileIcon {
    name: SharedString,
    kind: FileIconKind,
    dimmed: bool,
}

impl FileIcon {
    pub fn new(name: impl Into<SharedString>, kind: FileIconKind) -> Self {
        Self {
            name: name.into(),
            kind,
            dimmed: false,
        }
    }

    /// The icon of a row of the lists.
    pub fn entry(entry: &FileEntry) -> Self {
        let kind = if entry.is_parent() {
            FileIconKind::Parent
        } else {
            match (entry.kind, entry.target) {
                (FileKind::Dir, _) => FileIconKind::Folder,
                (FileKind::File, _) => FileIconKind::File,
                (FileKind::Symlink, Some(FileKind::Dir)) => FileIconKind::FolderLink,
                (FileKind::Symlink, _) => FileIconKind::FileLink,
            }
        };
        // A shortcut looks like what it points to.
        let name = match &entry.target_path {
            Some(_) => entry.opened_name().to_string().into(),
            None => entry.name.clone(),
        };
        Self::new(name, kind)
    }

    /// Lighter, for a hidden file.
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }
}

impl RenderOnce for FileIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let kind = self.kind;
        match FileIconStyle::current(cx) {
            FileIconStyle::Monochrome => match kind {
                FileIconKind::Parent => Icon::new(CatalogIcon::FolderUp),
                FileIconKind::Folder => Icon::new(IconName::Folder),
                FileIconKind::File => Icon::new(IconName::File),
                FileIconKind::FolderLink => Icon::new(CatalogIcon::FolderSymlink),
                FileIconKind::FileLink => Icon::new(CatalogIcon::FileSymlink),
            }
            .small()
            .flex_none()
            .text_color(cx.theme().muted_foreground)
            .when(self.dimmed, |icon| icon.opacity(0.6))
            .into_any_element(),
            style @ (FileIconStyle::Color | FileIconStyle::Classic) => {
                let file_type = file_type(&self.name, kind);
                let path = match style {
                    FileIconStyle::Classic => file_type.classic_icon(),
                    _ => file_type.color_icon(),
                };
                div()
                    .id("color-icon")
                    .relative()
                    .flex_none()
                    .size_4()
                    .when(self.dimmed, |icon| icon.opacity(0.6))
                    // Both sides, or the image's own ratio decides.
                    .child(img(path).size_4())
                    .when(kind.is_link(), |icon| {
                        icon.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size_2p5()
                                .rounded_sm()
                                .bg(cx.theme().background)
                                .child(
                                    Icon::new(CatalogIcon::ArrowUpRight)
                                        .size_2()
                                        .text_color(cx.theme().foreground),
                                ),
                        )
                    })
                    .test_support()
                    .into_any_element()
            }
        }
    }
}

/// What a row holds, as far as its color icon goes: a folder, or a file's
/// type by its name, then by its extensions, the longest first (`tar.gz`
/// before `gz`; a dot file's name counts as one, so `.bashrc` is `bashrc`);
/// case aside.
fn file_type(name: &str, kind: FileIconKind) -> FileType {
    if kind.is_folder() {
        return FileType::Folder;
    }
    let name = name.to_lowercase();
    let find = |table: &[(&str, FileType)], key: &str| {
        table
            .binary_search_by(|(entry, _)| (*entry).cmp(key))
            .ok()
            .map(|ix| table[ix].1)
    };
    find(FILE_NAMES, &name)
        .or_else(|| {
            name.match_indices('.')
                .map(|(ix, _)| &name[ix + 1..])
                .filter(|extension| !extension.is_empty())
                .find_map(|extension| find(FILE_EXTENSIONS, extension))
        })
        .unwrap_or(FileType::Other)
}

#[cfg(test)]
mod tests {
    use super::FileType::{self, *};
    use super::{FILE_EXTENSIONS, FILE_ICON_ASSETS, FILE_NAMES, FileIconKind, file_type};

    #[test]
    fn files_are_known_by_name_then_by_their_longest_extension() {
        let files: &[(&str, FileType)] = &[
            (".bashrc", Script),
            ("deploy.sh", Script),
            ("setup.exe", Script),
            ("gradlew", Script),
            ("app.py", Code),
            ("index.js", Code),
            ("fix.patch", Code),
            (".env", Config),
            ("config.yaml", Config),
            ("package.json", Config),
            ("Dockerfile", Config),
            ("docker-compose.yml", Config),
            ("nginx.conf", Config),
            ("php.ini", Config),
            ("shellrs.service", Config),
            ("sshd_config", Config),
            (".vimrc", Config),
            (".gitignore", Config),
            ("backup.tar.gz", Archive),
            ("app.jar", Archive),
            ("debian.iso", Archive),
            ("raspios.img", Archive),
            ("logo.png", Image),
            ("intro.mp4", Media),
            ("README.md", Document),
            ("notes.MD", Document),
            ("LICENSE", Document),
            ("report.xlsx", Document),
            ("id_ed25519", Key),
            ("server.key", Key),
            ("fullchain.pem", Key),
            ("dump.sql", Database),
            ("app.sqlite3", Database),
            // Plain text, and what nothing is known of.
            ("error.log", Other),
            ("notes.txt", Other),
            (".lesshst", Other),
            ("notes", Other),
            ("archive.", Other),
            // A copy kept aside is not a database, as it is for SQL Server.
            ("nginx.conf.bak", Other),
        ];
        for &(name, expected) in files {
            assert_eq!(file_type(name, FileIconKind::File), expected, "{name}");
            assert_eq!(file_type(name, FileIconKind::FileLink), expected, "{name}");
        }
    }

    /// Issue #227: one icon for all of them, whatever their names.
    #[test]
    fn every_folder_is_just_a_folder() {
        use FileIconKind::{Folder as Dir, FolderLink, Parent};
        for name in ["..", ".config", ".ssh", "logs", "node_modules", "app.py"] {
            for kind in [Parent, Dir, FolderLink] {
                assert_eq!(file_type(name, kind), Folder, "{name}");
            }
        }
    }

    #[test]
    fn the_tables_can_be_searched() {
        for table in [FILE_NAMES, FILE_EXTENSIONS] {
            for pair in table.windows(2) {
                assert!(pair[0].0 < pair[1].0, "未排序或重复：{pair:?}");
            }
            for (key, _) in table {
                assert_eq!(*key, key.to_lowercase(), "键要小写：{key}");
            }
        }
    }

    #[test]
    fn the_icons_are_drawn_at_16_pixels() {
        for (path, bytes) in FILE_ICON_ASSETS {
            let svg = std::str::from_utf8(bytes).unwrap();
            assert!(
                svg.starts_with(r#"<svg width="16" height="16""#),
                "{path} 没有按 16 像素生成"
            );
        }
    }
}
