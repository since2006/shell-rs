//! 紧凑模式: one window-wide density choice, from 外观 → 常规.
//!
//! Renderers read the global instead of carrying the settings store, just as
//! the host list reads `ShowHostDetails`. `settings::apply` sets it on every
//! settings change and refreshes the window, so every bar and dock resizes
//! in the same frame.

use gpui_kit::*;

/// 紧凑模式 (PR #182): a shorter title bar and status bar, a narrower tool
/// switch, and small buttons in the title bar and the tool switch. Off by
/// default, and then they are as they always were.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompactMode(pub bool);

impl Global for CompactMode {}

impl CompactMode {
    /// Whether the window is drawn at the compact density.
    pub fn get(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|compact| compact.0)
    }
}

#[cfg(test)]
mod tests {
    use super::CompactMode;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn compact_mode_is_off_without_a_global(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(!CompactMode::get(cx));
            cx.set_global(CompactMode(true));
            assert!(CompactMode::get(cx));
            cx.set_global(CompactMode(false));
            assert!(!CompactMode::get(cx));
        });
    }
}
