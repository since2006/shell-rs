//! A batch's progress, kept the same way by uploads and downloads: what the
//! transfer queue shows, and the clock and byte counts behind it.

use std::time::{Duration, Instant};

use super::{
    EngineEvent, FileProgress, Reason, TransferDetail, TransferDirection, TransferOutcome,
    TransferPhase, TransferProgress, control::TransferControl, speed::TransferClock,
};

/// While bytes move, progress goes to the UI no more often than this.
const EMIT_INTERVAL: Duration = Duration::from_millis(50);

pub(crate) struct TransferMeter {
    pub progress: TransferProgress,
    clock: TransferClock,
    /// Bytes this run has put through, which the speed is measured from. The
    /// part of a resumed file that was already there is not among them.
    moved_bytes: u64,
    /// The size of the files that are done.
    finished_bytes: u64,
    /// The items moving now, the longest running first: several go at once.
    in_flight: Vec<InFlight>,
    next_id: u64,
    last_emit: Instant,
}

/// An item that has begun and not yet settled.
struct InFlight {
    id: FileId,
    source: String,
    target: String,
    bytes: u64,
    total: u64,
}

/// Names an item in flight to the meter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileId(u64);

impl TransferMeter {
    pub fn new(direction: TransferDirection, total: usize, total_bytes: u64) -> Self {
        Self {
            progress: TransferProgress {
                direction,
                total,
                total_bytes,
                ..TransferProgress::default()
            },
            clock: TransferClock::default(),
            moved_bytes: 0,
            finished_bytes: 0,
            in_flight: Vec::new(),
            next_id: 0,
            last_emit: Instant::now(),
        }
    }

    pub fn emit(&self, control: &TransferControl) {
        let _ = control
            .events
            .try_send(EngineEvent::Progress(self.progress.clone()));
    }

    /// Enter a phase and say so. Only transferring counts towards the time
    /// and the speed.
    pub fn phase(&mut self, phase: TransferPhase, control: &TransferControl) {
        let now = Instant::now();
        if phase == TransferPhase::Transferring {
            self.clock.run(now, self.moved_bytes);
        } else {
            self.clock.pause(now);
        }
        if phase != TransferPhase::Reconnecting {
            self.progress.note = None;
        }
        if phase == TransferPhase::Completed {
            self.progress.current.clear();
            self.progress.current_source.clear();
            self.progress.current_bytes = 0;
            self.progress.current_total = 0;
            self.progress.files.clear();
        }
        self.progress.phase = phase;
        self.progress.elapsed = self.clock.elapsed(now);
        self.progress.bytes_per_second = self.clock.speed();
        self.emit(control);
    }

    /// An item starts, `size` bytes to move. The queue shows the item that
    /// has been in flight longest.
    pub fn begin(
        &mut self,
        source: String,
        target: String,
        size: u64,
        control: &TransferControl,
    ) -> FileId {
        let id = FileId(self.next_id);
        self.next_id += 1;
        self.in_flight.push(InFlight {
            id,
            source,
            target,
            bytes: 0,
            total: size,
        });
        self.show_current();
        self.emit(control);
        id
    }

    /// `length` more bytes of `file` went through, which leaves it at
    /// `file_bytes`.
    pub fn advance(
        &mut self,
        file: FileId,
        length: u64,
        file_bytes: u64,
        control: &TransferControl,
    ) {
        self.moved_bytes += length;
        if let Some(entry) = self.in_flight.iter_mut().find(|entry| entry.id == file) {
            entry.bytes = file_bytes;
        }
        let now = Instant::now();
        self.clock.record(now, self.moved_bytes);
        self.show_current();
        self.progress.bytes_per_second = self.clock.speed();
        self.progress.elapsed = self.clock.elapsed(now);
        if self.last_emit.elapsed() >= EMIT_INTERVAL {
            self.emit(control);
            self.last_emit = Instant::now();
        }
    }

    /// `file` ended as `detail` says; `size` is what it had to move.
    pub fn settle(
        &mut self,
        file: FileId,
        detail: TransferDetail,
        size: u64,
        control: &TransferControl,
    ) {
        self.in_flight.retain(|entry| entry.id != file);
        match detail.outcome() {
            TransferOutcome::Done => {
                self.progress.succeeded += 1;
                self.finished_bytes = self.finished_bytes.saturating_add(size);
            }
            TransferOutcome::Skipped => {
                self.progress.skipped += 1;
                self.progress.settled_bytes += size;
            }
            TransferOutcome::Failed => {
                self.progress.failed += 1;
                self.progress.settled_bytes += size;
            }
        }
        self.progress.details.push(detail);
        self.show_current();
        self.emit(control);
    }

    /// The item that went to `target` was done, but what was left to do with
    /// its source failed.
    pub fn fail_done(&mut self, target: &str, reason: Reason) {
        if let Some(detail) = self
            .progress
            .details
            .iter_mut()
            .find(|detail| detail.outcome() == TransferOutcome::Done && detail.path() == target)
        {
            *detail = TransferDetail::failed(target, reason);
            self.progress.succeeded -= 1;
            self.progress.failed += 1;
        }
    }

    /// `file` goes without ending: scanning it again replaced it.
    pub fn forget(&mut self, file: FileId) {
        self.in_flight.retain(|entry| entry.id != file);
        self.show_current();
    }

    /// The items in flight were broken off, by a lost connection or a stop:
    /// the next run starts them over.
    pub fn abandon(&mut self) {
        self.in_flight.clear();
        // They start over from nothing: no bars left showing where they were.
        self.progress.files.clear();
        self.show_current();
    }

    /// Say where the batch is: what is done, the items in flight, and the
    /// one in flight longest. Between items the last ones stay up rather
    /// than flicker.
    fn show_current(&mut self) {
        self.progress.completed_bytes = self
            .in_flight
            .iter()
            .fold(self.finished_bytes, |sum, entry| {
                sum.saturating_add(entry.bytes)
            });
        if let Some(entry) = self.in_flight.first() {
            self.progress.current.clone_from(&entry.target);
            self.progress.current_source.clone_from(&entry.source);
            self.progress.current_bytes = entry.bytes;
            self.progress.current_total = entry.total;
            self.progress.files = self
                .in_flight
                .iter()
                .map(|entry| {
                    FileProgress::new(
                        entry.source.clone(),
                        entry.target.clone(),
                        entry.bytes,
                        entry.total,
                    )
                })
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TransferMeter, TransferPhase};
    use crate::sftp::{EventSink, TransferDetail, TransferDirection, control::TransferControl};

    fn control() -> TransferControl {
        let (_cancel, cancel) = tokio::sync::watch::channel(false);
        let (_answers, answers) = async_channel::unbounded();
        TransferControl {
            events: EventSink::new(|_| true),
            cancel,
            answers,
        }
    }

    fn shown(meter: &TransferMeter) -> Vec<(String, u64)> {
        meter
            .progress
            .files()
            .iter()
            .map(|file| (file.source().to_string(), file.bytes()))
            .collect()
    }

    /// Each file moving at once has its own progress, the one going
    /// longest first, as the queue shows a bar for each.
    #[test]
    fn every_file_in_flight_is_shown_until_the_batch_ends() {
        let control = control();
        let mut meter = TransferMeter::new(TransferDirection::Upload, 3, 300);
        meter.phase(TransferPhase::Transferring, &control);
        let a = meter.begin("/a".into(), "/srv/a".into(), 100, &control);
        let b = meter.begin("/b".into(), "/srv/b".into(), 100, &control);
        meter.advance(b, 40, 40, &control);
        meter.advance(a, 10, 10, &control);
        assert_eq!(shown(&meter), [("/a".into(), 10), ("/b".into(), 40)]);
        assert_eq!(meter.progress.current_source(), "/a");

        meter.settle(a, TransferDetail::done("/srv/a"), 100, &control);
        assert_eq!(shown(&meter), [("/b".into(), 40)]);
        // Between files the last one stays up.
        meter.settle(b, TransferDetail::done("/srv/b"), 100, &control);
        assert_eq!(shown(&meter), [("/b".into(), 40)]);

        let c = meter.begin("/c".into(), "/srv/c".into(), 100, &control);
        meter.advance(c, 5, 5, &control);
        // Broken off, they start over: no bars left where they were.
        meter.abandon();
        assert!(meter.progress.files().is_empty());
        let c = meter.begin("/c".into(), "/srv/c".into(), 100, &control);
        meter.settle(c, TransferDetail::done("/srv/c"), 100, &control);
        meter.phase(TransferPhase::Completed, &control);
        assert!(meter.progress.files().is_empty());
    }
}
