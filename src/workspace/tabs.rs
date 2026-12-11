//! Moving between the center's tabs: from the keyboard, the next one, the
//! previous one, or one by its position, within the current tab's group;
//! from a tab bar's list of the tabs that do not fit, any one (#210).

use gpui_kit::component::dock::TabGroup;
use gpui_kit::*;

use crate::app::{CenterTab, NextTab, PreviousTab, ShowConnectionLog, ShowTab, SwitchToTab};
use crate::shared::{RenamableTab as _, open_connection_log};

use super::Workspace;

impl Workspace {
    pub(super) fn on_next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        self.step_tab(1, window, cx);
    }

    pub(super) fn on_previous_tab(
        &mut self,
        _: &PreviousTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.step_tab(-1, window, cx);
    }

    /// From 1; 9 is the last, as in browsers. A position past the last
    /// does nothing.
    pub(super) fn on_switch_to_tab(
        &mut self,
        action: &SwitchToTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((group, _)) = self.current_tab_group(cx) else {
            return;
        };
        group.update(cx, |group, cx| {
            let count = group.panels().len();
            let ix = if action.0 >= 9 {
                count.checked_sub(1)
            } else {
                action.0.checked_sub(1).filter(|ix| *ix < count)
            };
            if let Some(ix) = ix {
                group.select_tab(ix, window, cx);
            }
        });
    }

    /// Show one tab, picked from its tab bar's list of the tabs that do not
    /// fit. The group scrolls the tab into view itself when it becomes the
    /// displayed one.
    pub(super) fn on_show_tab(
        &mut self,
        action: &ShowTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((group, panel)) = self.center_tab_location(action.0, cx) else {
            return;
        };
        group.update(cx, |group, cx| {
            if let Some(ix) = group
                .panels()
                .iter()
                .position(|candidate| candidate.panel_id(cx) == panel)
            {
                group.select_tab(ix, window, cx);
            }
        });
    }

    /// 连接日志 of a remote terminal's or SFTP tab, titled after the tab.
    pub(super) fn on_show_connection_log(
        &mut self,
        action: &ShowConnectionLog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (log, name) = match action.0 {
            CenterTab::Terminal(id) => {
                let Some(panel) = self.terminals.get(&id) else {
                    return;
                };
                let panel = panel.read(cx);
                (panel.connection_log(cx), panel.tab_title(cx))
            }
            CenterTab::Explorer(id) => {
                let Some(panel) = self.explorer(id) else {
                    return;
                };
                let panel = panel.read(cx);
                (panel.connection_log(), panel.tab_title(cx))
            }
            _ => return,
        };
        open_connection_log(log, name, window, cx);
    }

    /// The tab `step` places away from the current one, around the ends.
    fn step_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((group, ix)) = self.current_tab_group(cx) else {
            return;
        };
        group.update(cx, |group, cx| {
            let count = group.panels().len() as isize;
            if count > 1 {
                let next = (ix as isize + step).rem_euclid(count) as usize;
                group.select_tab(next, window, cx);
            }
        });
    }

    /// The group holding the current center tab, and where in it the tab
    /// is. Its `select_tab` activates the panel, which reports back to
    /// `set_active_tab`.
    fn current_tab_group(&self, cx: &App) -> Option<(Entity<TabGroup>, usize)> {
        let (group, panel) = self.center_tab_location(self.active_tab?, cx)?;
        let ix = group
            .read(cx)
            .panels()
            .iter()
            .position(|candidate| candidate.panel_id(cx) == panel)?;
        Some((group, ix))
    }
}
