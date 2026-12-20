use std::borrow::Cow;

use gpui_kit::assets::icon_assets;
use gpui_kit::{AssetSource, Result, SharedString};

use crate::explorer::FILE_ICON_ASSETS;

// Icons beyond the default component bundle, embedded from the Lucide
// catalog shipped with `gpui-kit-assets`.
icon_assets!(
    ExtraIcons,
    [
        Server,
        Gpu,
        Layers,
        LogOut,
        ChevronsDownUp,
        Terminal,
        Upload,
        Download,
        Import,
        Share,
        Trash,
        Pencil,
        RefreshCw,
        Plug,
        Unplug,
        FolderTree,
        FolderPlus,
        FolderCode,
        Eraser,
        ClipboardPaste,
        ClipboardCopy,
        House,
        FolderUp,
        FolderRoot,
        // 同步浏览 in the SFTP toolbars.
        Link,
        // 在主机列表中定位 on tab menus, 定位 in 查找文件.
        LocateFixed,
        // 插入路径 and 移动到… in the file lists (issue #198).
        TextCursorInput,
        FolderInput,
        // The AI assistant's calls that run no command.
        ScrollText,
        FolderSymlink,
        FileSymlink,
        FilePlus,
        Bookmark,
        SquarePen,
        Settings,
        Palette,
        SquareTerminal,
        CircleMinus,
        Play,
        Square,
        ArrowLeftRight,
        // 传输文件 (XMODEM, YMODEM) in a terminal's menu.
        ArrowDownUp,
        ArrowRightToLine,
        ArrowLeftToLine,
        Laptop,
        Lock,
        CircleAlert,
        Target,
        KeyRound,
        RectangleEllipsis,
        FileKey,
        UserRoundKey,
        CircleArrowUp,
        CodeXml,
        RotateCcwClock,
        Activity,
        Monitor,
        AppWindow,
        Keyboard,
        RotateCcw,
        Network,
        Boxes,
        ShipWheel,
        RadioTower,
        Megaphone,
        Send,
        ArrowDownLeft,
        ArrowUpRight,
        ListFilter,
        LayoutList,
        // 状态's views (issue #229).
        LayoutGrid,
        LayoutPanelTop,
        Table,
        CircleStop,
        OctagonX,
        ServerCog,
        RotateCw,
        CircleCheck,
        Ban,
        CircleDot,
        FileText,
        FilePenLine,
        Save,
        Eye,
        EyeOff,
        ZoomIn,
        ZoomOut,
        Zap,
        ExternalLink,
        Highlighter,
        GripVertical,
        FileSearch,
        SquareDashedText,
        CopyPlus,
        CloudSync,
        BotMessageSquare,
        // AI 助手's 批准方式.
        Hand,
        ShieldCheck,
        ShieldAlert,
        // Icons a promotion's text link may start with (`promotion::ICONS`).
        Smartphone,
        TabletSmartphone,
        Gift,
        Sparkles,
        Rocket
    ]
);

/// Names of the icons in `ExtraIcons`, usable anywhere an `Icon` is built.
pub use gpui_kit::assets::IconName as CatalogIcon;

/// Operating-system marks for the host tree, one file per
/// [`crate::host::HostOs`] variant.
///
/// These are brand logos, not Lucide glyphs, because an approximation cannot
/// say "this is a Debian box". The artwork comes from Simple Icons (CC0); the
/// Windows mark is a plain four-pane square drawn here, since Simple Icons no
/// longer ships one. GPUI paints an SVG as a tinted mask, so single-path
/// monochrome files are all that is needed.
macro_rules! os_icons {
    ($($path:literal => $file:literal,)*) => {
        const OS_ICONS: &[(&str, &[u8])] = &[
            $(($path, include_bytes!(concat!("../../assets/icons/os/", $file, ".svg")))),*
        ];
    };
}

os_icons! {
    "icons/os/ubuntu.svg" => "ubuntu",
    "icons/os/debian.svg" => "debian",
    "icons/os/fedora.svg" => "fedora",
    "icons/os/redhat.svg" => "redhat",
    "icons/os/centos.svg" => "centos",
    "icons/os/rockylinux.svg" => "rockylinux",
    "icons/os/almalinux.svg" => "almalinux",
    "icons/os/archlinux.svg" => "archlinux",
    "icons/os/alpinelinux.svg" => "alpinelinux",
    "icons/os/opensuse.svg" => "opensuse",
    "icons/os/gentoo.svg" => "gentoo",
    "icons/os/kalilinux.svg" => "kalilinux",
    "icons/os/manjaro.svg" => "manjaro",
    "icons/os/raspberrypi.svg" => "raspberrypi",
    "icons/os/linux.svg" => "linux",
    "icons/os/apple.svg" => "apple",
    "icons/os/windows.svg" => "windows",
    "icons/os/freebsd.svg" => "freebsd",
    "icons/os/openbsd.svg" => "openbsd",
    "icons/os/netbsd.svg" => "netbsd",
}

/// Brand marks that Lucide, which draws no brands, cannot stand in for:
/// Docker's whale on the right sidebar's Docker tool. From Simple Icons (CC0),
/// single-path and monochrome like the operating-system marks.
const BRAND_ICONS: &[(&str, &[u8])] = &[(
    DOCKER_ICON,
    include_bytes!("../../assets/icons/brand/docker.svg"),
)];

/// Docker's whale, for `Icon::path`.
pub const DOCKER_ICON: &str = "icons/brand/docker.svg";

/// Lucide icons newer than the catalog `gpui-kit-assets` ships (Lucide
/// 1.43.0), copied from Lucide (ISC, `assets/icons/lucide/LICENSE`) in the
/// same form. Once gpui-kit's catalog has one, use it through `ExtraIcons`
/// and delete the copy.
const LUCIDE_ICONS: &[(&str, &[u8])] = &[(
    STATUS_ICON,
    include_bytes!("../../assets/icons/lucide/monitor-activity.svg"),
)];

/// 状态's icon (issue #220), Lucide's `monitor-activity`, for `Icon::path`.
pub const STATUS_ICON: &str = "icons/lucide/monitor-activity.svg";

/// Asset source for the application: the default component bundle plus the
/// extra icons, the marks above and the SFTP lists' color icons.
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = OS_ICONS
            .iter()
            .chain(BRAND_ICONS)
            .chain(LUCIDE_ICONS)
            .chain(FILE_ICON_ASSETS)
            .find(|(name, _)| *name == path)
        {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.extend(
            OS_ICONS
                .iter()
                .chain(BRAND_ICONS)
                .chain(LUCIDE_ICONS)
                .chain(FILE_ICON_ASSETS)
                .map(|(name, _)| *name)
                .filter(|name| name.starts_with(path))
                .map(SharedString::from),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::AppAssets;
    use crate::host::HostOs;
    use gpui_kit::AssetSource as _;

    #[test]
    fn every_operating_system_has_an_icon_in_the_bundle() {
        for os in HostOs::ALL {
            let path = os.icon_path();
            let bytes = AppAssets
                .load(path)
                .unwrap_or_else(|error| panic!("{path} 加载失败：{error}"))
                .unwrap_or_else(|| panic!("{path} 不在资源包里"));
            assert!(bytes.starts_with(b"<svg"), "{path} 不是 SVG");
        }
    }

    #[test]
    fn the_docker_tool_has_dockers_whale() {
        let bytes = AppAssets
            .load(super::DOCKER_ICON)
            .unwrap()
            .expect("in the bundle");
        assert!(bytes.starts_with(b"<svg"));
        assert!(String::from_utf8_lossy(&bytes).contains("<title>Docker</title>"));
    }

    #[test]
    fn status_has_lucides_monitor_activity() {
        let bytes = AppAssets
            .load(super::STATUS_ICON)
            .unwrap()
            .expect("in the bundle");
        assert!(bytes.starts_with(b"<svg"));
        assert!(String::from_utf8_lossy(&bytes).contains("stroke=\"currentColor\""));
    }

    #[test]
    fn every_sidebar_tool_has_its_icon_in_the_bundle() {
        for tool in crate::app::ToolKind::ALL {
            let path = tool.icon_path();
            let bytes = AppAssets.load(&path).unwrap();
            assert!(
                bytes.is_some_and(|bytes| bytes.starts_with(b"<svg")),
                "{tool:?}: {path}"
            );
        }
    }

    /// The catalog names every Lucide icon; the bundle holds only those
    /// listed in `ExtraIcons`, and one left out draws nothing. Every one
    /// the code names must be there.
    #[test]
    fn every_catalog_icon_the_code_names_is_in_the_bundle() {
        let mut names = std::collections::BTreeSet::new();
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                for (_, rest) in source.match_indices("CatalogIcon::").map(|(at, _)| {
                    let rest = &source[at + "CatalogIcon::".len()..];
                    (at, rest)
                }) {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    // A variant, not a constant such as `ALL`.
                    if name.starts_with(|c: char| c.is_ascii_uppercase())
                        && name.chars().any(|c| c.is_ascii_lowercase())
                    {
                        names.insert(name);
                    }
                }
            }
        }
        assert!(names.contains("Bookmark"), "the scan found nothing");
        let missing: Vec<_> = names
            .iter()
            .filter(|name| {
                let icon = super::CatalogIcon::ALL
                    .iter()
                    .find(|icon| format!("{icon:?}") == **name)
                    .unwrap_or_else(|| panic!("{name} is no catalog icon"));
                AppAssets.load(&icon.path()).ok().flatten().is_none()
            })
            .collect();
        assert!(missing.is_empty(), "not in ExtraIcons: {missing:?}");
    }

    #[test]
    fn the_bundle_lists_the_operating_system_icons() {
        let listed = AppAssets.list("icons/os/").unwrap();
        assert_eq!(listed.len(), HostOs::ALL.len());
    }

    #[test]
    fn the_sftp_color_icons_are_in_the_bundle() {
        for (path, _) in crate::explorer::FILE_ICON_ASSETS {
            let bytes = AppAssets.load(path).unwrap().expect("in the bundle");
            assert!(bytes.starts_with(b"<svg"), "{path} 不是 SVG");
        }
        let listed = AppAssets.list("icons/files/").unwrap();
        assert_eq!(listed.len(), crate::explorer::FILE_ICON_ASSETS.len());
    }
}
