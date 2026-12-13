//! The workspace's part in editing files: opening an editor tab for a file
//! an SFTP tab read, showing the one already open instead of a second,
//! closing them, and what has to be asked first when changes would be lost.

use std::rc::Rc;

use gpui_kit::component::dock::{DockPlacement, panel_handle};
use gpui_kit::*;

use super::Workspace;
use super::closing::Ask;
use super::front::follow_focus;
use crate::analytics::Counter;
use crate::app::{CenterTab, CloseEditor, EditorAction, EditorCommand, EditorShortcut};
use crate::editor::{EditorId, EditorKey, EditorPanel, EditorPanelEvent, EditorSource};
use crate::explorer::{ExplorerId, FileLocation};
use crate::i18n::{t, tn};
use crate::sftp::TextFile;
use crate::shared::confirm_danger;

impl Workspace {
    /// The editor of one tab, for tests and the status line.
    pub fn editor(&self, id: EditorId) -> Option<&Entity<EditorPanel>> {
        self.editors.get(&id)
    }

    /// The editor already open for a file of an SFTP tab's host.
    pub(super) fn editor_for_location(
        &self,
        explorer: ExplorerId,
        location: &FileLocation,
        cx: &App,
    ) -> Option<Entity<EditorPanel>> {
        let key = match location {
            FileLocation::Remote(path) => EditorKey::Remote(
                self.explorers.get(&explorer)?.read(cx).host_id(),
                path.clone(),
            ),
            FileLocation::Local(path) => EditorKey::Local(path.clone()),
        };
        self.editors
            .values()
            .find(|editor| editor.read(cx).key() == key)
            .cloned()
    }

    /// Bring an editor's tab to the front, with focus in its text.
    pub(super) fn show_editor(
        &self,
        editor: &Entity<EditorPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group = editor.read(cx).tab_group();
        self.activate_tab(group, editor.entity_id(), window, cx);
        let focus = editor.read(cx).state().read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// A new editor tab for a file an SFTP tab has read, or the tab already
    /// open for it (it was opened again while being read).
    pub(super) fn open_editor(
        &mut self,
        explorer: ExplorerId,
        location: FileLocation,
        file: Rc<TextFile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.editor_for_location(explorer, &location, cx) {
            self.show_editor(&editor, window, cx);
            return;
        }
        let Some(panel) = self.explorers.get(&explorer) else {
            return;
        };
        self.count(if location.is_remote() {
            Counter::EditorRemote
        } else {
            Counter::EditorLocal
        });
        let source = match &location {
            FileLocation::Remote(_) => EditorSource::Remote {
                explorer: panel.downgrade(),
                explorer_id: explorer,
                host: Box::new(panel.read(cx).host().clone()),
            },
            FileLocation::Local(_) => EditorSource::Local {
                provider: self.local_directory_provider.clone(),
            },
        };
        self.create_editor(source, location, file, window, cx);
    }

    pub(super) fn create_editor(
        &mut self,
        source: EditorSource,
        location: FileLocation,
        file: Rc<TextFile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file = Rc::try_unwrap(file).unwrap_or_else(|file| (*file).clone());
        let id = EditorId(self.next_editor_id);
        self.next_editor_id += 1;
        let dispatch = self.focus_handle.clone();
        let editor =
            cx.new(|cx| EditorPanel::new(id, source, location, file, dispatch, window, cx));
        let subscription = cx.subscribe_in(&editor, window, Self::on_editor_event);
        self._subscriptions.push(subscription);
        let focus = editor.read(cx).focus_handle(cx);
        self._subscriptions
            .push(follow_focus(CenterTab::Editor(id), &focus, window, cx));
        self.editors.insert(id, editor.clone());
        self.dock_area.update(cx, |area, cx| {
            area.add_panel_view(
                panel_handle(editor),
                DockPlacement::Center,
                None,
                window,
                cx,
            );
        });
    }

    fn on_editor_event(
        &mut self,
        editor: &Entity<EditorPanel>,
        event: &EditorPanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorPanelEvent::Activated(id) => {
                self.set_active_tab(Some(CenterTab::Editor(*id)), window, cx);
                cx.notify();
            }
            EditorPanelEvent::Closed(id) => {
                self.editors.remove(id);
                if self.active_tab == Some(CenterTab::Editor(*id)) {
                    self.set_active_tab(None, window, cx);
                }
                cx.notify();
            }
            EditorPanelEvent::Changed(id) => {
                if self.active_tab == Some(CenterTab::Editor(*id)) {
                    cx.notify();
                }
            }
            // The panes that show the file's folder show its new size and
            // time: for a remote file the SFTP tabs of its host, for a
            // local one every SFTP tab.
            EditorPanelEvent::Saved(_) => {
                let (location, host) = {
                    let editor = editor.read(cx);
                    (editor.location().clone(), editor.host_id())
                };
                let explorers: Vec<_> = self
                    .explorers
                    .values()
                    .filter(|panel| host.is_none_or(|host| panel.read(cx).host_id() == host))
                    .cloned()
                    .collect();
                for panel in explorers {
                    panel.update(cx, |panel, cx| {
                        panel.reload_if_showing(&location, window, cx)
                    });
                }
            }
            EditorPanelEvent::CloseRequested(id) => self.remove_editor(*id, window, cx),
        }
    }

    pub(super) fn on_close_editor(
        &mut self,
        action: &CloseEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.editors.get(&action.0).cloned() else {
            return;
        };
        if editor.read(cx).is_dirty() {
            self.show_editor(&editor, window, cx);
            editor.update(cx, |editor, cx| editor.confirm_close(window, cx));
        } else {
            self.remove_editor(action.0, window, cx);
        }
    }

    pub(super) fn on_editor_action(
        &mut self,
        action: &EditorAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action.command() == EditorCommand::CloseConfirmed {
            self.remove_editor(action.editor(), window, cx);
        } else if let Some(editor) = self.editors.get(&action.editor()).cloned() {
            editor.update(cx, |editor, cx| {
                editor.execute(action.command(), window, cx)
            });
        }
    }

    pub(super) fn on_editor_shortcut(
        &mut self,
        action: &EditorShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self
            .editors
            .values()
            .find(|editor| editor.read(cx).contains_focus(window, cx))
            .cloned();
        if let Some(editor) = focused {
            editor.update(cx, |editor, cx| editor.execute(action.0, window, cx));
        }
    }

    /// Close an editor tab without asking.
    pub(super) fn remove_editor(
        &mut self,
        id: EditorId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.editors.get(&id).cloned() {
            self.dock_area
                .update(cx, |area, cx| area.remove_panel(editor, window, cx));
        }
    }

    /// The editors of remote files read and written through an SFTP tab.
    pub(super) fn editors_of(&self, explorer: ExplorerId, cx: &App) -> Vec<EditorId> {
        self.editors
            .iter()
            .filter(|(_, editor)| editor.read(cx).explorer_id() == Some(explorer))
            .map(|(id, _)| *id)
            .collect()
    }

    /// The names of the files with changes not saved yet, among `editors`.
    pub(super) fn unsaved_files(&self, editors: &[EditorId], cx: &App) -> Vec<String> {
        let mut names: Vec<String> = editors
            .iter()
            .filter_map(|id| self.editors.get(id))
            .filter(|editor| editor.read(cx).is_dirty())
            .map(|editor| editor.read(cx).name())
            .collect();
        names.sort();
        names
    }

    /// Every editor with changes not saved yet, and every remote file
    /// open with a program here whose save is not on the server yet.
    pub(super) fn all_unsaved_files(&self, cx: &App) -> Vec<String> {
        let ids: Vec<EditorId> = self.editors.keys().copied().collect();
        let explorers: Vec<ExplorerId> = self.explorers.keys().copied().collect();
        let mut names = self.unsaved_files(&ids, cx);
        names.extend(self.unsent_copies(&explorers, cx));
        names.sort();
        names
    }

    /// The remote files these SFTP tabs or terminals' 文件 opened with
    /// programs here whose saves are not on the server yet: closing them
    /// loses those, as it loses an editor's unsaved changes.
    pub(super) fn unsent_copies(&self, explorers: &[ExplorerId], cx: &App) -> Vec<String> {
        explorers
            .iter()
            .filter_map(|id| self.explorers.get(id))
            .flat_map(|panel| panel.read(cx).unsent_copies())
            .collect()
    }

    /// Close several center tabs of one batch (关闭其他, 关闭全部…). Editors
    /// with changes, theirs or those of SFTP tabs and terminals' 文件 in the
    /// batch, are asked about once for all, not one dialog each; so are the
    /// terminals and SFTP tabs themselves (关闭标签前确认).
    pub(super) fn close_center_tabs(
        &mut self,
        tabs: Vec<CenterTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut editors = Vec::new();
        let mut explorers = Vec::new();
        for tab in &tabs {
            match tab {
                CenterTab::Editor(id) => editors.push(*id),
                CenterTab::Explorer(id) => {
                    editors.extend(self.editors_of(*id, cx));
                    explorers.push(*id);
                }
                // A terminal's 文件 and the files it opened close with it.
                CenterTab::Terminal(id) => {
                    if let Some(&sidebar) = self.file_sidebars.get(id) {
                        editors.extend(self.editors_of(sidebar, cx));
                        explorers.push(sidebar);
                    }
                }
                _ => {}
            }
        }
        let mut unsaved = self.unsaved_files(&editors, cx);
        unsaved.extend(self.unsent_copies(&explorers, cx));
        unsaved.sort();
        let confirms = tabs.iter().any(|tab| self.confirms_closing(*tab, cx));
        // One tab asks for itself, by its name.
        if unsaved.is_empty() && (!confirms || tabs.len() == 1) {
            for tab in tabs {
                self.close_center_tab(tab, Ask::Everything, window, cx);
            }
            return;
        }
        let (note, verb, ask) = if unsaved.is_empty() {
            let ends_sessions = tabs.iter().any(|tab| self.has_session(*tab, cx));
            (
                ends_sessions.then(|| t!("workspace.close_tab.tabs_note")),
                t!("common.close"),
                Ask::Losses,
            )
        } else {
            (
                Some(t!(
                    "workspace.unsaved.close_tabs",
                    files = describe_files(&unsaved)
                )),
                t!("workspace.unsaved.discard_and_close"),
                Ask::Transfers,
            )
        };
        let this = cx.weak_entity();
        confirm_danger(
            tn!("workspace.unsaved.close_tabs_title", tabs.len()),
            note,
            verb,
            Rc::new(move |window, cx| {
                let tabs = tabs.clone();
                let _ = this.update(cx, |this, cx| {
                    for tab in tabs {
                        this.close_center_tab(tab, ask, window, cx);
                    }
                });
            }),
            window,
            cx,
        );
    }
}

/// 「“a.conf”」, 「“a.conf”和“b.conf”」, 「“a.conf”等 4 个文件」: the files
/// whose changes a close or a quit would lose.
pub(super) fn describe_files(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => t!("workspace.files.single", name = one).to_string(),
        [one, two] => t!("workspace.files.pair", first = one, second = two).to_string(),
        [one, ..] => t!("workspace.files.several", first = one, count = names.len()).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::describe_files;

    #[test]
    fn unsaved_files_are_named_while_they_are_few() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(describe_files(&names(&["a.conf"])), "“a.conf”");
        assert_eq!(
            describe_files(&names(&["a.conf", "b.yml"])),
            "“a.conf”和“b.yml”"
        );
        assert_eq!(
            describe_files(&names(&["a.conf", "b.yml", "c.sh"])),
            "“a.conf”等 3 个文件"
        );
    }
}
