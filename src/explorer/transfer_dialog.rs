use super::{ExplorerId, ExplorerPanel, FileIcon, FileIconKind, LocalFolders, TransferJob};
use crate::app::ExplorerDispatch as _;
use crate::{
    app::{ExplorerAction, ExplorerCommand},
    host::ConnectionState,
    i18n::{t, tn},
    sftp::{
        SharedLocalDirectoryProvider, TransferAnswer, TransferChoice, TransferDirection,
        TransferQuestionKind,
    },
    shared::commit_footer,
};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::{
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

impl ExplorerPanel {
    /// 上传: confirm the local items and the remote directory they go to.
    pub(super) fn open_upload(
        &mut self,
        paths: Vec<PathBuf>,
        target: String,
        delete_source: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || !self.can_confirm_transfer(window, cx) {
            return;
        }
        let sources = self.transfer_sources(
            false,
            paths.iter().map(|path| path.to_string_lossy().into_owned()),
            cx,
        );
        let job = move |target, delete_source| TransferJob::Upload {
            paths: paths.clone(),
            target,
            delete_source,
        };
        self.open_transfer(
            TransferDirection::Upload,
            sources,
            target,
            delete_source,
            job,
            window,
            cx,
        );
    }
    /// 下载: confirm the remote items and choose the local directory, which
    /// starts as `target`.
    pub(super) fn open_download(
        &mut self,
        paths: Vec<String>,
        target: String,
        delete_source: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || !self.can_confirm_transfer(window, cx) {
            return;
        }
        let sources = self.transfer_sources(true, paths.iter().cloned(), cx);
        let job = move |target, delete_source| TransferJob::Download {
            paths: paths.clone(),
            target,
            delete_source,
        };
        self.open_transfer(
            TransferDirection::Download,
            sources,
            target,
            delete_source,
            job,
            window,
            cx,
        );
    }
    fn can_confirm_transfer(&self, window: &mut Window, cx: &mut App) -> bool {
        self.connection_state() == ConnectionState::Connected && !window.has_active_dialog(cx)
    }
    /// The confirmation both directions share. `job` makes the batch out of
    /// the directory and options the user settled on.
    #[allow(clippy::too_many_arguments)]
    fn open_transfer(
        &mut self,
        direction: TransferDirection,
        sources: TransferSources,
        target: String,
        delete_source: bool,
        job: impl Fn(String, bool) -> TransferJob + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(&target));
        let form = cx.new(|_| TransferForm {
            direction,
            queued: self.is_transferring(),
            sources,
            target: input,
            offered: Some(target.clone()),
            endpoint: self.endpoint().into(),
            delete_source,
            error: None,
        });
        if direction == TransferDirection::Download {
            let local = self.local().read(cx).path();
            if target != local && LocalFolders::current(cx).download.as_ref() == Some(&target) {
                let provider = self.local_provider.clone();
                form.update(cx, |form, cx| {
                    form.give_up_missing(target, local, provider, window, cx)
                });
            }
        }
        let (title, confirm_id, confirm_label) = match direction {
            TransferDirection::Upload => (
                t!("explorer.transfer.upload_title"),
                "upload-confirm",
                t!("explorer.transfer.upload"),
            ),
            TransferDirection::Download => (
                t!("explorer.transfer.download_title"),
                "download-confirm",
                t!("explorer.transfer.download"),
            ),
        };
        let sender = self.sender();
        let job = Rc::new(job);
        let focus = window.focused(cx).unwrap_or_else(|| self.focus_handle(cx));
        let owner = cx.entity().downgrade();
        self.dialog_open = true;
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .child(form.clone())
                .overlay_closable(false)
                .footer(commit_footer(confirm_id, confirm_label.clone()))
                .on_ok({
                    let (form, sender, job) = (form.clone(), sender.clone(), job.clone());
                    move |_, window, cx| {
                        let target = form.read(cx).target.read(cx).value().to_string();
                        let problem = match direction {
                            TransferDirection::Upload if target.is_empty() => {
                                Some(t!("explorer.transfer.target_missing"))
                            }
                            TransferDirection::Download if !Path::new(&target).is_absolute() => {
                                Some(t!("explorer.transfer.local_target_relative"))
                            }
                            _ => None,
                        };
                        if let Some(problem) = problem {
                            form.update(cx, |form, cx| {
                                form.error = Some(problem.to_string());
                                cx.notify();
                            });
                            return false;
                        }
                        if direction == TransferDirection::Download
                            && form.read(cx).offered.as_ref() != Some(&target)
                        {
                            let path = target.clone();
                            sender.send(
                                ExplorerCommand::RememberDownloadFolder { path },
                                window,
                                cx,
                            );
                        }
                        let delete_source = form.read(cx).delete_source;
                        sender.send(
                            ExplorerCommand::Enqueue(job(target, delete_source)),
                            window,
                            cx,
                        );
                        true
                    }
                })
                .on_close({
                    let focus = focus.clone();
                    let owner = owner.clone();
                    move |_, window, cx| {
                        let owner = owner.clone();
                        window.defer(cx, move |_, cx| {
                            let _ = owner.update(cx, |panel, _| panel.dialog_open = false);
                        });
                        window.focus(&focus, cx);
                    }
                })
        });
    }
    /// What a transfer dialog lists for `paths`. Folders are told from
    /// files by the pane that lists them; a local path it does not list,
    /// dropped from elsewhere, is looked at on disk.
    fn transfer_sources(
        &self,
        remote: bool,
        paths: impl Iterator<Item = String>,
        cx: &App,
    ) -> TransferSources {
        let pane = self.pane(remote).read(cx);
        let listed: HashMap<String, bool> = pane
            .listed_entries(cx)
            .iter()
            .filter(|entry| !entry.is_parent())
            .map(|entry| (pane.child_path_of(&entry.name), entry.is_dir()))
            .collect();
        TransferSources::new(
            paths
                .map(|path| {
                    let is_dir = listed
                        .get(&path)
                        .copied()
                        .unwrap_or_else(|| !remote && Path::new(&path).is_dir());
                    SourceItem::new(path, remote, is_dir)
                })
                .collect(),
        )
    }

    pub(super) fn open_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.question.clone() else {
            return;
        };
        let form = cx.new(|_| ConflictForm {
            apply_all: false,
            kind: question.kind(),
        });
        let answered = Rc::new(Cell::new(false));
        let sender = self.sender();
        let request_id = question.id();
        let answer = move |choice, all, window: &mut Window, cx: &mut App| {
            let answer = TransferAnswer::new(choice, all);
            sender.send(ExplorerCommand::Answer { request_id, answer }, window, cx);
        };
        let focus = window.focused(cx).unwrap_or_else(|| self.focus_handle(cx));
        self.dialog_open = true;
        self.question_shown = true;
        let upload = self.transfer_direction() == TransferDirection::Upload;
        // Each direction says its own words: English puts them in another
        // order than Chinese.
        let either = |upload_text: SharedString, download_text: SharedString| {
            if upload { upload_text } else { download_text }
        };
        let restart_label = either(
            t!("explorer.question.restart_upload"),
            t!("explorer.question.restart_download"),
        );
        let (title, primary_label, primary_choice): (SharedString, SharedString, _) =
            match question.kind() {
                TransferQuestionKind::Conflict => (
                    t!("explorer.question.conflict_title"),
                    t!("explorer.question.overwrite"),
                    TransferChoice::Overwrite,
                ),
                TransferQuestionKind::Resume => (
                    either(
                        t!("explorer.question.resume_upload_title"),
                        t!("explorer.question.resume_download_title"),
                    ),
                    either(
                        t!("explorer.question.resume_upload"),
                        t!("explorer.question.resume_download"),
                    ),
                    TransferChoice::Resume,
                ),
                TransferQuestionKind::InvalidResume => (
                    t!("explorer.question.invalid_resume_title"),
                    restart_label.clone(),
                    TransferChoice::Restart,
                ),
                TransferQuestionKind::Error => (
                    either(
                        t!("explorer.question.upload_failed_title"),
                        t!("explorer.question.download_failed_title"),
                    ),
                    t!("explorer.question.retry"),
                    TransferChoice::Retry,
                ),
            };
        let cancel_label = either(
            t!("explorer.question.cancel_upload"),
            t!("explorer.question.cancel_download"),
        );
        window.open_dialog(cx, move |dialog, _, _| {
            let answer_button = |id: &'static str, label: SharedString, choice: TransferChoice| {
                let (answered, answer, form) = (answered.clone(), answer.clone(), form.clone());
                Button::new(id).label(label).on_click(move |_, window, cx| {
                    answered.set(true);
                    answer(choice, form.read(cx).apply_all, window, cx);
                    window.close_dialog(cx);
                })
            };
            dialog
                .title(title.clone())
                .overlay_closable(false)
                .child(
                    v_flex()
                        .gap_3()
                        .child(div().text_sm().child(question.path().to_string()))
                        .child(
                            div()
                                .text_sm()
                                .child(crate::sftp::describe_reason_link(question.message())),
                        )
                        .child(form.clone()),
                )
                .footer(
                    DialogFooter::new()
                        .child(answer_button(
                            "transfer-question-cancel",
                            cancel_label.clone(),
                            TransferChoice::Cancel,
                        ))
                        .child(answer_button(
                            "transfer-question-skip",
                            t!("explorer.question.skip"),
                            TransferChoice::Skip,
                        ))
                        .when(question.kind() == TransferQuestionKind::Resume, |footer| {
                            footer.child(answer_button(
                                "transfer-question-restart",
                                restart_label.clone(),
                                TransferChoice::Restart,
                            ))
                        })
                        .child(
                            DialogAction::new().child(
                                Button::new("transfer-question-confirm")
                                    .primary()
                                    .label(primary_label.clone()),
                            ),
                        ),
                )
                .on_ok({
                    let (answered, answer, form) = (answered.clone(), answer.clone(), form.clone());
                    move |_, window, cx| {
                        answered.set(true);
                        answer(primary_choice, form.read(cx).apply_all, window, cx);
                        true
                    }
                })
                .on_close({
                    let (answered, answer, focus) =
                        (answered.clone(), answer.clone(), focus.clone());
                    move |_, window, cx| {
                        if !answered.replace(true) {
                            answer(TransferChoice::Cancel, false, window, cx);
                        }
                        window.focus(&focus, cx);
                    }
                })
        });
    }
}
/// What an upload or download is about: the folder its items are in, once,
/// then each item by name on a line of its own. Whole paths wrapped at a `/`
/// and one item read as two.
struct TransferSources {
    /// Shared by every item, as it is for a pane's selection.
    folder: Option<String>,
    items: Vec<SourceItem>,
}

struct SourceItem {
    path: String,
    folder: String,
    name: String,
    is_dir: bool,
}

impl SourceItem {
    fn new(path: String, remote: bool, is_dir: bool) -> Self {
        let (folder, name) = if remote {
            match path.rsplit_once('/') {
                Some(("", name)) => ("/".to_string(), name.to_string()),
                Some((folder, name)) => (folder.to_string(), name.to_string()),
                None => (String::new(), path.clone()),
            }
        } else {
            let local = Path::new(&path);
            (
                local
                    .parent()
                    .map(|folder| folder.display().to_string())
                    .unwrap_or_default(),
                local
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone()),
            )
        };
        Self {
            path,
            folder,
            name,
            is_dir,
        }
    }
}

impl TransferSources {
    fn new(items: Vec<SourceItem>) -> Self {
        let folder = items
            .first()
            .map(|first| first.folder.clone())
            .filter(|folder| items.iter().all(|item| item.folder == *folder));
        Self { folder, items }
    }

    /// `2 个文件`, `1 个文件夹`, or `3 个项目（1 个文件夹、2 个文件）`.
    fn count(&self) -> SharedString {
        let folders = self.items.iter().filter(|item| item.is_dir).count();
        match (folders, self.items.len() - folders) {
            (0, files) => tn!("explorer.transfer.files", files),
            (folders, 0) => tn!("explorer.transfer.folders", folders),
            (folders, files) => tn!(
                "explorer.transfer.items",
                folders + files,
                folders = tn!("explorer.transfer.folders", folders),
                files = tn!("explorer.transfer.files", files)
            ),
        }
    }

    fn render(&self, id: &'static str, cx: &App) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let shared_folder = self.folder.is_some();
        v_flex()
            .gap_1()
            .when_some(self.folder.clone(), |this, folder| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(t!("explorer.transfer.in_folder", folder = folder)),
                )
            })
            .child(
                v_flex()
                    .id(id)
                    .max_h_32()
                    .overflow_y_scroll()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .children(self.items.iter().map(|item| {
                        let path = item.path.clone();
                        h_flex()
                            .id(ElementId::Name(format!("source:{}", item.path).into()))
                            .test_support()
                            .aria_label(item.name.clone())
                            .gap_2()
                            .px_2()
                            .py_0p5()
                            .text_sm()
                            .child(FileIcon::new(
                                item.name.clone(),
                                if item.is_dir {
                                    FileIconKind::Folder
                                } else {
                                    FileIconKind::File
                                },
                            ))
                            .child(div().min_w_0().child(item.name.clone()))
                            // Items from different folders say which.
                            .when(!shared_folder, |this| {
                                this.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(item.folder.clone()),
                                )
                            })
                            .tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
                    })),
            )
    }
}

/// Said when another batch is running, which this one will follow.
fn queued_note(cx: &App) -> impl IntoElement {
    div()
        .id("transfer-queued-note")
        .test_support()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(t!("explorer.transfer.queued_note"))
}

/// The dialog's first line: what goes where.
fn summary(text: SharedString) -> impl IntoElement {
    div()
        .id("transfer-summary")
        .test_support()
        .aria_label(text.clone())
        .text_sm()
        .child(text)
}

/// The confirmation of an upload or a download.
struct TransferForm {
    direction: TransferDirection,
    /// Another batch runs; this one will wait its turn.
    queued: bool,
    sources: TransferSources,
    target: Entity<InputState>,
    /// The directory the question offered. Any other one is the user's
    /// choice, and so is one picked with 浏览…, after which this is `None`.
    offered: Option<String>,
    endpoint: String,
    delete_source: bool,
    error: Option<String>,
}
impl TransferForm {
    /// The folder chosen last time may be gone, or on a drive that is
    /// unplugged: offer `otherwise` then, unless the user is faster. Looked
    /// at in the background, since a network drive that went away can take
    /// long to say so.
    fn give_up_missing(
        &mut self,
        remembered: String,
        otherwise: String,
        provider: SharedLocalDirectoryProvider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = PathBuf::from(&remembered);
        let found = cx.background_spawn(async move { provider.is_dir(&path) });
        cx.spawn_in(window, async move |this, cx| {
            if found.await {
                return;
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if this.offered.is_some() && this.target.read(cx).value() == remembered {
                    this.offered = Some(otherwise.clone());
                    this.target
                        .update(cx, |input, cx| input.set_value(otherwise, window, cx));
                }
            });
        })
        .detach();
    }
    /// Pick the local directory a download goes to.
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("explorer.transfer.choose_download_folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = choice.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.target.update(cx, |input, cx| {
                        input.set_value(path.to_string_lossy().into_owned(), window, cx)
                    });
                    this.offered = None;
                    this.error = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
impl Render for TransferForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.sources.count();
        let (text, list_id, label, error_id, target) = match self.direction {
            TransferDirection::Upload => (
                t!(
                    "explorer.transfer.upload_summary",
                    items = count,
                    endpoint = self.endpoint
                ),
                "upload-source-list",
                t!("explorer.transfer.target"),
                "upload-form-error",
                Input::new(&self.target)
                    .id("upload-target")
                    .small()
                    .into_any_element(),
            ),
            TransferDirection::Download => (
                t!(
                    "explorer.transfer.download_summary",
                    items = count,
                    endpoint = self.endpoint
                ),
                "download-source-list",
                t!("explorer.transfer.download_to"),
                "download-form-error",
                h_flex()
                    .gap_2()
                    .child(
                        Input::new(&self.target)
                            .id("download-target")
                            .small()
                            .flex_1(),
                    )
                    .child(
                        Button::new("download-browse")
                            .small()
                            .label(t!("explorer.browse"))
                            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx))),
                    )
                    .into_any_element(),
            ),
        };
        v_flex()
            .gap_3()
            .child(summary(text))
            .child(self.sources.render(list_id, cx))
            .when(self.queued, |this| this.child(queued_note(cx)))
            .child(Form::new().child(Field::new().label(label).required(true).child(target)))
            .child(
                Checkbox::new("transfer-delete-source")
                    .label(match self.direction {
                        TransferDirection::Download => t!("explorer.transfer.delete_source"),
                        TransferDirection::Upload if cfg!(windows) => {
                            t!("explorer.transfer.recycle_source")
                        }
                        TransferDirection::Upload => t!("explorer.transfer.trash_source"),
                    })
                    .checked(self.delete_source)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.delete_source = *value;
                        cx.notify();
                    })),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(
                    div()
                        .id(error_id)
                        .test_support()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
    }
}
struct ConflictForm {
    apply_all: bool,
    kind: TransferQuestionKind,
}
impl Render for ConflictForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().when(self.kind == TransferQuestionKind::Conflict, |this| {
            this.child(
                Checkbox::new("transfer-apply-all")
                    .label(t!("explorer.question.apply_to_all"))
                    .checked(self.apply_all)
                    .on_change(cx.listener(|this, value, _, cx| {
                        this.apply_all = *value;
                        cx.notify();
                    })),
            )
        })
    }
}
/// Ask before closing an SFTP tab with transfers under way. Confirming goes
/// through the workspace like the tab's other commands.
/// `unsaved` says which files of the tab have changes that closing it
/// would lose, so there is one question, not two.
pub fn confirm_close_transfer(
    explorer: ExplorerId,
    generation: u64,
    direction: TransferDirection,
    unsaved: Option<String>,
    dispatch: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = window.focused(cx);
    let upload = direction == TransferDirection::Upload;
    let either = |upload_text: SharedString, download_text: SharedString| {
        if upload { upload_text } else { download_text }
    };
    let kept = either(
        t!("explorer.close_transfer.upload_kept"),
        t!("explorer.close_transfer.download_kept"),
    );
    let description = match unsaved {
        Some(unsaved) => t!(
            "explorer.close_transfer.two_sentences",
            first = kept,
            second = unsaved
        ),
        None => kept,
    };
    let title = either(
        t!("explorer.close_transfer.upload_title"),
        t!("explorer.close_transfer.download_title"),
    );
    let ok = either(
        t!("explorer.close_transfer.stop_upload"),
        t!("explorer.close_transfer.stop_download"),
    );
    let cancel = either(
        t!("explorer.close_transfer.keep_uploading"),
        t!("explorer.close_transfer.keep_downloading"),
    );
    window.open_alert_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .description(description.clone())
            .button_props(
                gpui_kit::component::dialog::DialogButtonProps::default()
                    .ok_text(ok.clone())
                    .cancel_text(cancel.clone()),
            )
            .show_cancel(true)
            .on_cancel({
                let focus = focus.clone();
                move |_, window, cx| {
                    if let Some(focus) = &focus {
                        window.focus(focus, cx);
                    }
                    true
                }
            })
            .on_ok({
                let dispatch = dispatch.clone();
                move |_, window, cx| {
                    dispatch.dispatch_explorer_action(
                        &ExplorerAction::new(explorer, ExplorerCommand::CloseConfirmed)
                            .with_generation(generation),
                        window,
                        cx,
                    );
                    true
                }
            })
    });
}

#[cfg(test)]
mod tests {
    use super::{SourceItem, TransferSources};

    fn sources(items: &[(&str, bool, bool)]) -> TransferSources {
        TransferSources::new(
            items
                .iter()
                .map(|&(path, remote, is_dir)| SourceItem::new(path.into(), remote, is_dir))
                .collect(),
        )
    }

    #[test]
    fn a_selection_is_listed_by_name_under_its_folder_once() {
        let local = sources(&[
            (
                "/Users/me/Downloads/OpenWebStart_macos-aarch64_1_14_0.dmg",
                false,
                false,
            ),
            ("/Users/me/Downloads/db_dump 2.sql", false, false),
        ]);
        assert_eq!(local.folder.as_deref(), Some("/Users/me/Downloads"));
        let names: Vec<&str> = local.items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(
            names,
            ["OpenWebStart_macos-aarch64_1_14_0.dmg", "db_dump 2.sql"]
        );
        assert_eq!(local.count(), "2 个文件");

        let remote = sources(&[("/srv/app", true, true), ("/etc/hosts", true, false)]);
        assert_eq!(remote.folder, None);
        assert_eq!(remote.items[0].folder, "/srv");
        assert_eq!(remote.count(), "2 个项目（1 个文件夹、1 个文件）");

        let root = sources(&[("/boot", true, true)]);
        assert_eq!(root.folder.as_deref(), Some("/"));
        assert_eq!(root.items[0].name, "boot");
        assert_eq!(root.count(), "1 个文件夹");
    }

    #[test]
    fn english_counts_each_kind_in_its_own_number() {
        crate::i18n::isolate_thread();
        crate::i18n::set_locale("en");
        let count = |items: &[(&str, bool, bool)]| sources(items).count();
        assert_eq!(count(&[("/a", true, false)]), "1 file");
        assert_eq!(
            count(&[("/a", true, true), ("/b", true, true)]),
            "2 folders"
        );
        assert_eq!(
            count(&[("/a", true, true), ("/b", true, false)]),
            "2 items (1 folder, 1 file)"
        );
    }
}
