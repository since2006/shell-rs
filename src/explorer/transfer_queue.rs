//! The SFTP tab's transfer queue, as WinSCP keeps one: batches waiting
//! their turn, the one being transferred, and the ones that have ended.
//! Plain bookkeeping; the panel hands batches to the engine, which runs one
//! at a time and knows nothing of what waits behind it.

use std::{collections::HashSet, path::PathBuf};

use crate::i18n::{t, tn};
use crate::sftp::{TransferDirection, TransferPhase, TransferProgress};

/// Why a batch left the queue before it was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    /// 移出队列 after it stopped.
    TakenOff,
    /// 丢弃续传进度.
    Discarded,
    /// It could not be handed to the engine.
    NotStarted(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QueueId(pub u64);

/// What a batch copies, as the user confirmed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferJob {
    Upload {
        paths: Vec<PathBuf>,
        target: String,
        delete_source: bool,
    },
    Download {
        paths: Vec<String>,
        target: String,
        delete_source: bool,
    },
}

impl TransferJob {
    pub fn direction(&self) -> TransferDirection {
        match self {
            TransferJob::Upload { .. } => TransferDirection::Upload,
            TransferJob::Download { .. } => TransferDirection::Download,
        }
    }

    pub fn deletes_source(&self) -> bool {
        match self {
            TransferJob::Upload { delete_source, .. }
            | TransferJob::Download { delete_source, .. } => *delete_source,
        }
    }

    /// The 来源 column: the one item, the folder the items share, or
    /// 多个位置.
    pub fn source_label(&self) -> String {
        let (paths, folders): (Vec<String>, Vec<String>) = match self {
            TransferJob::Upload { paths, .. } => paths
                .iter()
                .map(|path| {
                    (
                        path.display().to_string(),
                        path.parent()
                            .map(|folder| folder.display().to_string())
                            .unwrap_or_default(),
                    )
                })
                .unzip(),
            TransferJob::Download { paths, .. } => paths
                .iter()
                .map(|path| {
                    let folder = match path.rsplit_once('/') {
                        Some(("", _)) => "/".to_string(),
                        Some((folder, _)) => folder.to_string(),
                        None => String::new(),
                    };
                    (path.clone(), folder)
                })
                .unzip(),
        };
        match (paths.as_slice(), folders.first()) {
            ([one], _) => one.clone(),
            (_, Some(first)) if folders.iter().all(|folder| folder == first) => first.clone(),
            _ => t!("explorer.queue.several_places").to_string(),
        }
    }

    /// The 目标 column.
    pub fn target(&self) -> &str {
        match self {
            TransferJob::Upload { target, .. } | TransferJob::Download { target, .. } => target,
        }
    }
}

/// Where a batch stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueState {
    /// Waiting its turn.
    Pending,
    /// Handed to the engine: scanning, transferring, waiting on a question
    /// or reconnecting.
    Active,
    /// Stopped with its progress kept. It holds the head of the queue until
    /// the user resumes it, discards it or takes it off the queue: the
    /// engine keeps it for 继续, and starting another batch would drop it.
    Stopped,
    /// Done, some items perhaps skipped or failed.
    Done,
    /// Taken off the queue after it stopped, or its progress discarded.
    Removed,
}

impl QueueState {
    pub fn is_finished(self) -> bool {
        matches!(self, QueueState::Done | QueueState::Removed)
    }
}

/// Where the queue stands as a whole, shown on the SFTP tab and in the
/// queue's header so that a transfer's progress and end show without the
/// tab in front or the list scrolled (issue #133).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferIndicator {
    /// A batch is running (scanning, transferring, waiting on a question,
    /// reconnecting), or batches wait their turn and will start by
    /// themselves.
    Transferring,
    /// Nothing moves until the user acts: the head stopped, or batches wait
    /// for the connection to come back.
    Stopped,
    /// The last run has ended, with items that failed.
    PartlyFailed,
    /// The last run has ended, every item done or skipped.
    Completed,
}

impl TransferIndicator {
    pub fn label(self) -> gpui_kit::SharedString {
        match self {
            TransferIndicator::Transferring => t!("explorer.transfer_indicator.transferring"),
            TransferIndicator::Stopped => t!("explorer.transfer_indicator.stopped"),
            TransferIndicator::PartlyFailed => t!("explorer.transfer_indicator.partly_failed"),
            TransferIndicator::Completed => t!("explorer.transfer_indicator.completed"),
        }
    }

    /// How a run ended, rather than where one stands.
    fn is_result(self) -> bool {
        matches!(
            self,
            TransferIndicator::PartlyFailed | TransferIndicator::Completed
        )
    }
}

pub struct QueueEntry {
    id: QueueId,
    job: TransferJob,
    run: u64,
    started: bool,
    removed: Option<Removal>,
    progress: Option<TransferProgress>,
}

impl QueueEntry {
    pub fn id(&self) -> QueueId {
        self.id
    }

    pub fn job(&self) -> &TransferJob {
        &self.job
    }

    /// The engine's last word on this batch.
    pub fn progress(&self) -> Option<&TransferProgress> {
        self.progress.as_ref()
    }

    pub fn state(&self) -> QueueState {
        if self.removed.is_some() {
            return QueueState::Removed;
        }
        match self.progress.as_ref().map(TransferProgress::phase) {
            None if !self.started => QueueState::Pending,
            Some(TransferPhase::Stopped) => QueueState::Stopped,
            Some(TransferPhase::Completed) => QueueState::Done,
            _ => QueueState::Active,
        }
    }

    /// The 进度 column in words, for everything but a running transfer's
    /// bar, which shows the percentage beside it.
    pub fn status(&self) -> String {
        let progress = self.progress.as_ref();
        match self.state() {
            QueueState::Pending => t!("explorer.queue.status.pending").into(),
            QueueState::Active => match progress.map(TransferProgress::phase) {
                None | Some(TransferPhase::Scanning) => t!("explorer.queue.status.scanning").into(),
                Some(TransferPhase::Waiting) => t!("explorer.queue.status.waiting").into(),
                Some(TransferPhase::Reconnecting) => {
                    match progress.and_then(TransferProgress::note) {
                        Some(note) => crate::sftp::describe_reason_link(note),
                        None => t!("explorer.queue.status.reconnecting").into(),
                    }
                }
                Some(_) => percent(progress.map_or(0.0, TransferProgress::fraction)),
            },
            QueueState::Stopped => t!("explorer.queue.status.stopped").into(),
            QueueState::Done => match progress.map_or(0, TransferProgress::failed) {
                0 => t!("explorer.queue.status.done").into(),
                failed => tn!("explorer.queue.status.partly_failed", failed).into(),
            },
            QueueState::Removed => match &self.removed {
                Some(Removal::Discarded) => t!("explorer.queue.status.discarded").into(),
                Some(Removal::NotStarted(reason)) => {
                    t!("explorer.queue.status.not_started", reason = reason).into()
                }
                _ => t!("explorer.queue.status.removed").into(),
            },
        }
    }

    /// The status as the right sidebar's narrow queue shows it: a word
    /// short enough to sit beside the batch's name, and what more there is
    /// to say on a line of its own, such as why it reconnects or could not
    /// start.
    pub fn status_parts(&self) -> (String, Option<String>) {
        let progress = self.progress.as_ref();
        match (self.state(), &self.removed) {
            (QueueState::Active, _)
                if progress.map(TransferProgress::phase) == Some(TransferPhase::Reconnecting) =>
            {
                (
                    t!("explorer.queue.status.reconnecting").into(),
                    progress
                        .and_then(TransferProgress::note)
                        .map(crate::sftp::describe_reason_link),
                )
            }
            (QueueState::Removed, Some(Removal::NotStarted(reason))) => (
                t!("explorer.queue.status.not_started_short").into(),
                Some(reason.clone()),
            ),
            _ => (self.status(), None),
        }
    }
}

/// `0.294` as `29%`.
pub fn percent(fraction: f32) -> String {
    format!("{}%", (fraction * 100.0).floor() as u32)
}

#[derive(Default)]
pub struct TransferQueue {
    entries: Vec<QueueEntry>,
    next_id: u64,
    selected: Option<QueueId>,
    expanded: HashSet<QueueId>,
    /// The latest run: the batches added since the queue last had nothing
    /// left to do. Once it ends, the indicators show how it went.
    run: u64,
    /// The latest run that ended while the user was in the tab, or before
    /// they came back to it: the tab no longer shows how it went.
    seen_run: u64,
}

impl TransferQueue {
    pub fn push(&mut self, job: TransferJob) -> QueueId {
        if self.unfinished_count() == 0 {
            self.run += 1;
        }
        self.next_id += 1;
        let id = QueueId(self.next_id);
        self.entries.push(QueueEntry {
            id,
            job,
            run: self.run,
            started: false,
            removed: None,
            progress: None,
        });
        id
    }

    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn entry(&self, id: QueueId) -> Option<&QueueEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The batch the engine has: running, or stopped and kept for 继续.
    pub fn head(&self) -> Option<&QueueEntry> {
        self.entries
            .iter()
            .find(|entry| matches!(entry.state(), QueueState::Active | QueueState::Stopped))
    }

    fn head_mut(&mut self) -> Option<&mut QueueEntry> {
        self.entries
            .iter_mut()
            .find(|entry| matches!(entry.state(), QueueState::Active | QueueState::Stopped))
    }

    /// The next batch to hand the engine, now marked as started: the first
    /// one waiting, unless another still holds the head.
    pub fn start_next(&mut self) -> Option<(QueueId, TransferJob)> {
        if self.head().is_some() {
            return None;
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.state() == QueueState::Pending)?;
        entry.started = true;
        Some((entry.id, entry.job.clone()))
    }

    /// The engine reports on the batch it has, which is the head. A report
    /// with no head, such as the empty one after 丢弃续传进度, is dropped.
    pub fn on_progress(&mut self, progress: TransferProgress) {
        if let Some(entry) = self.head_mut() {
            entry.progress = Some(progress);
        }
    }

    /// The head leaves the queue: it could not be handed over, or its
    /// progress is being discarded.
    pub fn abandon_head(&mut self, why: Removal) {
        if let Some(entry) = self.head_mut() {
            entry.removed = Some(why);
        }
    }

    /// What 移出队列 acts on: the selected batch unless it is running, else
    /// a stopped head.
    pub fn removable(&self) -> Option<QueueId> {
        let selected = self
            .selected
            .and_then(|id| self.entry(id))
            .filter(|entry| entry.state() != QueueState::Active);
        selected
            .or_else(|| {
                self.head()
                    .filter(|entry| entry.state() == QueueState::Stopped)
            })
            .map(QueueEntry::id)
    }

    /// Take a batch off the queue. One waiting or ended goes; a stopped head
    /// stays listed as taken off, and the queue moves on past it. A running
    /// batch has to stop first.
    pub fn remove(&mut self, id: QueueId) -> bool {
        let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
            return false;
        };
        match self.entries[index].state() {
            QueueState::Active => false,
            QueueState::Stopped => {
                self.entries[index].removed = Some(Removal::TakenOff);
                true
            }
            _ => {
                self.entries.remove(index);
                self.expanded.remove(&id);
                true
            }
        }
    }

    pub fn has_finished(&self) -> bool {
        self.entries.iter().any(|entry| entry.state().is_finished())
    }

    /// 清除已完成.
    pub fn clear_finished(&mut self) {
        let expanded = &mut self.expanded;
        self.entries.retain(|entry| {
            let keep = !entry.state().is_finished();
            if !keep {
                expanded.remove(&entry.id);
            }
            keep
        });
    }

    /// Batches not yet ended: waiting, running or stopped.
    pub fn unfinished_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| !entry.state().is_finished())
            .count()
    }

    /// Where the queue stands, for its header. `connected`: whether batches
    /// waiting their turn can start, which without the connection they do
    /// not until the user reconnects. Once everything has ended, how the
    /// latest run went: an earlier run's failures no longer count.
    pub fn indicator(&self, connected: bool) -> Option<TransferIndicator> {
        match self.head().map(QueueEntry::state) {
            Some(QueueState::Stopped) => return Some(TransferIndicator::Stopped),
            Some(_) => return Some(TransferIndicator::Transferring),
            None if self.unfinished_count() > 0 => {
                return Some(if connected {
                    TransferIndicator::Transferring
                } else {
                    TransferIndicator::Stopped
                });
            }
            None => {}
        }
        let mut result = None;
        for entry in self
            .entries
            .iter()
            .filter(|entry| entry.run == self.run && entry.state() == QueueState::Done)
        {
            if entry
                .progress()
                .is_some_and(|progress| progress.failed() > 0)
            {
                return Some(TransferIndicator::PartlyFailed);
            }
            result = Some(TransferIndicator::Completed);
        }
        result
    }

    /// The same for the tab, where how a run went shows only until the user
    /// has seen it ([`TransferQueue::mark_seen`]); the header keeps it.
    pub fn tab_indicator(&self, connected: bool) -> Option<TransferIndicator> {
        self.indicator(connected)
            .filter(|indicator| !indicator.is_result() || self.seen_run != self.run)
    }

    /// The user is in the tab: a run that has ended leaves the tab's
    /// indicator. One still going has nothing to show yet, so it stays
    /// unseen and its result shows once it ends.
    pub fn mark_seen(&mut self) {
        if self.unfinished_count() == 0 {
            self.seen_run = self.run;
        }
    }

    /// Which way the batch at the head goes, or the next one, for questions
    /// and the close confirmation.
    pub fn direction(&self) -> Option<TransferDirection> {
        self.head()
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|entry| entry.state() == QueueState::Pending)
            })
            .map(|entry| entry.job.direction())
    }

    pub fn select(&mut self, id: QueueId) {
        self.selected = Some(id);
    }

    pub fn is_selected(&self, id: QueueId) -> bool {
        self.selected == Some(id)
    }

    pub fn toggle_expanded(&mut self, id: QueueId) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
    }

    pub fn is_expanded(&self, id: QueueId) -> bool {
        self.expanded.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::TransferIndicator::{Completed, PartlyFailed, Stopped, Transferring};
    use super::{QueueId, QueueState, Removal, TransferJob, TransferQueue};
    use crate::sftp::{TransferDetail, TransferPhase, TransferProgress};

    fn upload(name: &str) -> TransferJob {
        TransferJob::Upload {
            paths: vec![PathBuf::from(format!("/local/{name}"))],
            target: "/srv".into(),
            delete_source: false,
        }
    }

    fn states(queue: &TransferQueue) -> Vec<QueueState> {
        queue.entries().iter().map(|entry| entry.state()).collect()
    }

    fn report(queue: &mut TransferQueue, phase: TransferPhase) {
        queue.on_progress(TransferProgress::new(phase));
    }

    #[test]
    fn batches_run_one_after_another() {
        let mut queue = TransferQueue::default();
        let first = queue.push(upload("a"));
        let second = queue.push(upload("b"));
        assert_eq!(states(&queue), [QueueState::Pending, QueueState::Pending]);

        assert_eq!(queue.start_next().map(|(id, _)| id), Some(first));
        // The first one holds the head until it is done.
        assert_eq!(queue.start_next(), None);
        report(&mut queue, TransferPhase::Transferring);
        assert_eq!(states(&queue), [QueueState::Active, QueueState::Pending]);
        assert_eq!(queue.unfinished_count(), 2);

        report(&mut queue, TransferPhase::Completed);
        assert_eq!(queue.start_next().map(|(id, _)| id), Some(second));
        report(&mut queue, TransferPhase::Completed);
        assert_eq!(states(&queue), [QueueState::Done, QueueState::Done]);
        assert_eq!(queue.unfinished_count(), 0);
        // The empty report 丢弃续传进度 answers with goes nowhere.
        report(&mut queue, TransferPhase::Completed);

        queue.clear_finished();
        assert!(queue.is_empty());
    }

    #[test]
    fn a_stopped_batch_holds_the_queue_until_resumed_or_taken_off() {
        let mut queue = TransferQueue::default();
        let first = queue.push(upload("a"));
        let second = queue.push(upload("b"));
        queue.start_next();
        report(&mut queue, TransferPhase::Stopped);
        assert_eq!(queue.start_next(), None);
        assert_eq!(queue.removable(), Some(first));

        // Resumed: running again, still first.
        report(&mut queue, TransferPhase::Transferring);
        assert_eq!(queue.removable(), None);
        assert!(!queue.remove(first));
        report(&mut queue, TransferPhase::Stopped);

        // Taken off: listed as such, and the next one's turn.
        assert!(queue.remove(first));
        assert_eq!(states(&queue), [QueueState::Removed, QueueState::Pending]);
        assert_eq!(queue.start_next().map(|(id, _)| id), Some(second));
    }

    #[test]
    fn waiting_and_ended_batches_can_be_removed_but_a_running_one_cannot() {
        let mut queue = TransferQueue::default();
        let first = queue.push(upload("a"));
        let second = queue.push(upload("b"));
        let third = queue.push(upload("c"));
        queue.start_next();
        report(&mut queue, TransferPhase::Transferring);

        queue.select(first);
        assert_eq!(queue.removable(), None);
        queue.select(second);
        assert_eq!(queue.removable(), Some(second));
        assert!(queue.remove(second));
        let left: Vec<QueueId> = queue.entries().iter().map(|entry| entry.id()).collect();
        assert_eq!(left, [first, third]);

        report(&mut queue, TransferPhase::Completed);
        queue.select(first);
        assert!(queue.has_finished());
        assert!(queue.remove(first));
        assert!(!queue.has_finished());
    }

    #[test]
    fn each_state_reads_as_winscp_words() {
        let mut queue = TransferQueue::default();
        let first = queue.push(upload("a"));
        queue.push(upload("b"));
        let status = |queue: &TransferQueue, index: usize| queue.entries()[index].status();
        assert_eq!(status(&queue, 0), "等待中");
        queue.start_next();
        assert_eq!(status(&queue, 0), "正在扫描");
        queue.on_progress(TransferProgress::new(TransferPhase::Transferring).with_bytes(294, 1000));
        assert_eq!(status(&queue, 0), "29%");
        report(&mut queue, TransferPhase::Waiting);
        assert_eq!(status(&queue, 0), "等待回答");
        report(&mut queue, TransferPhase::Stopped);
        assert_eq!(status(&queue, 0), "已停止");
        queue.abandon_head(Removal::Discarded);
        assert_eq!(status(&queue, 0), "已丢弃续传进度");
        assert_eq!(queue.entries()[0].id(), first);

        queue.start_next();
        queue.on_progress(
            TransferProgress::new(TransferPhase::Completed).with_details(vec![
                TransferDetail::done("/srv/a"),
                TransferDetail::failed("/srv/b", anyhow::anyhow!("permission denied")),
            ]),
        );
        assert_eq!(status(&queue, 1), "部分失败（1 项）");
    }

    #[test]
    fn the_source_is_the_item_its_folder_or_several_places() {
        let upload = |paths: &[&str]| TransferJob::Upload {
            paths: paths.iter().map(PathBuf::from).collect(),
            target: "/srv".into(),
            delete_source: false,
        };
        assert_eq!(upload(&["/data/a.zip"]).source_label(), "/data/a.zip");
        assert_eq!(upload(&["/data/a.zip", "/data/b"]).source_label(), "/data");
        assert_eq!(upload(&["/data/a", "/tmp/b"]).source_label(), "多个位置");
        let download = TransferJob::Download {
            paths: vec!["/var/log".into(), "/var/tmp".into()],
            target: "/local".into(),
            delete_source: false,
        };
        assert_eq!(download.source_label(), "/var");
        let root = TransferJob::Download {
            paths: vec!["/boot".into(), "/etc".into()],
            target: "/local".into(),
            delete_source: false,
        };
        assert_eq!(root.source_label(), "/");
    }

    fn fail(queue: &mut TransferQueue, path: &str) {
        queue.on_progress(
            TransferProgress::new(TransferPhase::Completed).with_details(vec![
                TransferDetail::failed(path, anyhow::anyhow!("denied")),
            ]),
        );
    }

    #[test]
    fn the_indicator_follows_the_head_and_then_shows_how_the_run_went() {
        let mut queue = TransferQueue::default();
        assert_eq!(queue.indicator(true), None);

        queue.push(upload("a"));
        queue.push(upload("b"));
        queue.start_next();
        assert_eq!(queue.indicator(true), Some(Transferring));
        report(&mut queue, TransferPhase::Stopped);
        assert_eq!(queue.indicator(true), Some(Stopped));
        report(&mut queue, TransferPhase::Transferring);
        report(&mut queue, TransferPhase::Completed);
        // Between two batches the next one only waits its turn.
        assert_eq!(queue.indicator(true), Some(Transferring));
        // Without the connection it waits for the user to reconnect.
        assert_eq!(queue.indicator(false), Some(Stopped));

        queue.start_next();
        fail(&mut queue, "/srv/b");
        // One failed batch is enough, whichever ended last.
        assert_eq!(queue.indicator(true), Some(PartlyFailed));

        queue.clear_finished();
        assert_eq!(queue.indicator(true), None);

        // A run whose batches were all discarded or taken off has no result.
        queue.push(upload("c"));
        queue.start_next();
        report(&mut queue, TransferPhase::Stopped);
        queue.abandon_head(Removal::Discarded);
        assert_eq!(queue.indicator(true), None);
    }

    #[test]
    fn a_new_run_drops_the_last_ones_failures() {
        let mut queue = TransferQueue::default();
        queue.push(upload("a"));
        queue.start_next();
        fail(&mut queue, "/srv/a");
        assert_eq!(queue.indicator(true), Some(PartlyFailed));

        // Added after everything ended: a run of its own.
        queue.push(upload("b"));
        queue.start_next();
        assert_eq!(queue.indicator(true), Some(Transferring));
        report(&mut queue, TransferPhase::Completed);
        assert_eq!(queue.indicator(true), Some(Completed));
    }

    #[test]
    fn the_tab_shows_how_a_run_went_until_it_is_seen() {
        let mut queue = TransferQueue::default();
        queue.push(upload("a"));
        queue.start_next();
        // Seen while it runs: the run has no result yet, so it stays unseen.
        queue.mark_seen();
        assert_eq!(queue.tab_indicator(true), Some(Transferring));
        report(&mut queue, TransferPhase::Completed);
        assert_eq!(queue.tab_indicator(true), Some(Completed));

        queue.mark_seen();
        assert_eq!(queue.tab_indicator(true), None);
        // The header keeps it until cleared or the next run.
        assert_eq!(queue.indicator(true), Some(Completed));

        // The next run shows on the tab again.
        queue.push(upload("b"));
        assert_eq!(queue.tab_indicator(true), Some(Transferring));
        queue.start_next();
        fail(&mut queue, "/srv/b");
        assert_eq!(queue.tab_indicator(true), Some(PartlyFailed));
    }
}
