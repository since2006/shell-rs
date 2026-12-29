use std::cell::RefCell;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::COUNT;
use alacritty_terminal::term::search::RegexSearch;
use alacritty_terminal::term::{ClipboardType, Config, Osc52, TermMode};
use alacritty_terminal::vte::ansi::{
    Color, CursorShape, CursorStyle, Processor, Rgb, Timeout as _,
};
use futures::future::{Either, select};
use gpui_kit::SharedString;

use crate::connection::{ConnectionPrompt, ConnectionPromptReply, Latency, LogEvent};
use crate::host::HostOs;
use crate::i18n::t;
use crate::shared::{ConnectionLog, LogLineKind};

use super::charset::OutputDecoder;
use super::directory::ReportedDirectory;
use super::highlight::{
    HighlightColor, KeywordHit, LineWatcher, SharedHighlights, TerminalHighlights,
    advance_watching, current,
};
use super::idle::{AtCursor, IdleTyping, SharedTyped};
use super::links::{LinkMarker, url_search, visible_links};
use super::login_commands::LoginTyping;
#[cfg(test)]
use super::login_commands::QUIET;
use super::mouse::TrackingOff;
use crate::host::Charset;

use super::notices::{NoticeScanner, ProgramNotice, TerminalNotice};
use super::recording::{Recorded, RecordingLines, RecordingOutcome, record};
use super::run::{BusyReason, RunFailure, RunHandle};
use super::search::{MatchMarker, SearchDirection, SearchMark, SearchPosition, TerminalSearch};
use super::xmodem::ModemTransfer;
use super::zmodem::{Fed, Shown, TransferDirection, Zmodem, ZmodemControl, ZmodemReply};
use super::{
    ExecOutput, ExecRequest, SharedTerminalTransportFactory, TerminalChannels, TerminalColors,
    TerminalInteraction, TerminalLifecycle, TerminalSize, TerminalStatus, TerminalTheme,
    TerminalTransportCommand, TerminalTransportEvent, X11Status,
};

pub type AlacrittyTerm = Term<TerminalEventProxy>;

#[derive(Clone, Debug)]
pub struct TerminalCell {
    pub character: String,
    pub foreground: Color,
    pub background: Color,
    pub flags: Flags,
    pub selected: bool,
    pub search: SearchMark,
    /// The link the cell belongs to, an index into the snapshot's `links`.
    pub link: Option<usize>,
    /// The color a 关键字高亮 rule shows the cell in, when one matches it.
    pub highlight: Option<HighlightColor>,
}

#[derive(Clone, Debug)]
pub struct TerminalSnapshot {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<TerminalCell>,
    pub cursor_row: Option<usize>,
    pub cursor_column: usize,
    pub cursor_shape: CursorShape,
    pub cursor_blinking: bool,
    pub display_offset: usize,
    /// The lines above the screen, which the view can scroll back through.
    pub history_size: usize,
    pub colors: [Option<Rgb>; COUNT],
    /// The addresses of the links on screen, by the cells' `link`.
    pub links: Vec<gpui_kit::SharedString>,
}

impl TerminalSnapshot {
    pub fn visible_text(&self) -> String {
        self.cells
            .chunks(self.columns)
            .map(|row| {
                row.iter()
                    .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                    .map(|cell| cell.character.as_str())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct TerminalEngine {
    factory: SharedTerminalTransportFactory,
    runtime: TerminalRuntime,
    lifecycle: TerminalLifecycle,
    title: Option<String>,
    hostname: Option<String>,
    hostname_source: Option<HostnameSource>,
    /// The connection's latest round trip, while one is running.
    latency: Option<Latency>,
    /// What its X11 forwarding does, while the connection forwards it.
    x11: Option<X11Status>,
    /// The open find, if any. Rendering reads it through `&self` and still
    /// has to advance the search engine's cache, hence the `RefCell`.
    search: RefCell<Option<TerminalSearch>>,
    /// Finds the web addresses on screen, built once.
    url_search: RefCell<RegexSearch>,
    /// The 关键字高亮 rules, shared with the parser thread, which checks new
    /// lines against them; swapped when the settings change them.
    highlights: SharedHighlights,
    _highlights_observer: gpui_kit::Subscription,
    /// The theme, shared with the parser thread, which answers the colors
    /// programs ask for from it.
    theme: SharedTheme,
    _theme_observer: gpui_kit::Subscription,
    _interaction_observer: gpui_kit::Subscription,
    /// Where channels beside the shell open: the current runtime's
    /// connection, attached on every start.
    channels: TerminalChannels,
    /// The folder the shell last reported on this connection.
    directory: Option<ReportedDirectory>,
    reconnect_on_enter: bool,
    /// The recording going on (录制当前终端), if any.
    recording: Option<ActiveRecording>,
    /// Where the parser thread, this connection's and the next one's, hands
    /// the recording its lines: reconnecting goes on recording.
    recording_lines: RecordingLines,
    /// The recordings started so far, to number the next.
    recordings: u64,
    generation: u64,
    size: TerminalSize,
    event_sender: mpsc::Sender<TerminalUiEvent>,
    event_task: Option<gpui_kit::Task<()>>,
    /// What each connection told on its way (连接日志, issue #212).
    connection_log: gpui_kit::Entity<ConnectionLog>,
    /// The connection (its generation) that told the user its X11
    /// forwarding does not work: once a connection, the log has the rest.
    x11_told: u64,
}

/// A recording going on: which one, and the file it goes into.
struct ActiveRecording {
    id: u64,
    path: PathBuf,
}

impl TerminalEngine {
    pub fn new(factory: SharedTerminalTransportFactory, cx: &mut gpui_kit::Context<Self>) -> Self {
        let size = TerminalSize::DEFAULT;
        let generation = 1;
        // A timer drains this standard channel on the UI thread. Parser
        // threads therefore never wake GPUI's local executor directly, and a
        // burst of terminal bytes results in a single render notification.
        let (event_sender, event_receiver) = mpsc::channel();
        let highlights = Arc::new(Mutex::new(TerminalHighlights::current(cx)));
        let theme = Arc::new(Mutex::new(TerminalColors::current(cx)));
        let recording_lines = RecordingLines::default();
        let runtime = TerminalRuntime::start(
            generation,
            size,
            Launch::of(&factory),
            event_sender.clone(),
            ParserShared {
                highlights: highlights.clone(),
                theme: theme.clone(),
                recording: recording_lines.clone(),
            },
            TerminalInteraction::current(cx),
        );
        let channels = TerminalChannels::default();
        channels.attach(runtime.commands.clone());
        let connection_log = gpui_kit::AppContext::new(cx, |_| {
            let mut log = ConnectionLog::default();
            log.push(LogLineKind::Connecting { again: false });
            log
        });
        let highlights_observer = cx.observe_global::<TerminalHighlights>(|this, cx| {
            *this
                .highlights
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = TerminalHighlights::current(cx);
            cx.notify();
        });
        let theme_observer = cx.observe_global::<TerminalColors>(|this, cx| {
            *this.theme.lock().unwrap_or_else(|error| error.into_inner()) =
                TerminalColors::current(cx);
        });
        let interaction_observer = cx.observe_global::<TerminalInteraction>(|this, cx| {
            this.runtime
                .term
                .lock()
                .set_options(terminal_config(TerminalInteraction::current(cx)));
            cx.notify();
        });
        let mut this = Self {
            factory,
            runtime,
            lifecycle: TerminalLifecycle::Starting,
            title: None,
            hostname: None,
            hostname_source: None,
            latency: None,
            x11: None,
            search: RefCell::new(None),
            url_search: RefCell::new(url_search()),
            highlights,
            _highlights_observer: highlights_observer,
            theme,
            _theme_observer: theme_observer,
            _interaction_observer: interaction_observer,
            channels,
            directory: None,
            reconnect_on_enter: false,
            recording: None,
            recording_lines,
            recordings: 0,
            generation,
            size,
            event_sender,
            event_task: None,
            connection_log,
            x11_told: 0,
        };
        this.event_task = Some(Self::listen(event_receiver, cx));
        this
    }

    fn listen(
        events: mpsc::Receiver<TerminalUiEvent>,
        cx: &mut gpui_kit::Context<Self>,
    ) -> gpui_kit::Task<()> {
        cx.spawn(async move |this, cx| {
            // When the last frame was drawn, and whether output came in
            // since: with the processor drawing, frames are spaced out
            // (`crate::app::frame_due`).
            let mut drawn: Option<Instant> = None;
            let mut undrawn = false;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let batch: Vec<_> = events.try_iter().collect();
                if batch.is_empty() && !undrawn {
                    continue;
                }
                let now = Instant::now();
                let draw = crate::app::frame_due(drawn, now);
                if this
                    .update(cx, |this, cx| {
                        for event in batch {
                            if let Some(event) = this.handle_event(event, cx) {
                                cx.emit(event);
                            }
                        }
                        if draw {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                undrawn = !draw;
                if draw {
                    drawn = Some(now);
                }
            }
        })
    }

    /// Fold one transport event into the engine's state. Anything the view
    /// must hear about comes back as an event to emit.
    fn handle_event(
        &mut self,
        event: TerminalUiEvent,
        cx: &mut gpui_kit::App,
    ) -> Option<TerminalEvent> {
        if event.generation != self.generation {
            return None;
        }

        match event.kind {
            TerminalUiEventKind::Started => {
                self.lifecycle = TerminalLifecycle::Running;
                self.log(LogLineKind::ShellOpened, cx);
                return Some(TerminalEvent::Started);
            }
            TerminalUiEventKind::Log(entry) => {
                let trouble = X11Trouble::of(&entry.event);
                self.log(LogLineKind::Step(entry), cx);
                if let Some(trouble) = trouble
                    && self.x11_told != self.generation
                {
                    self.x11_told = self.generation;
                    return Some(TerminalEvent::X11Unavailable(trouble));
                }
            }
            TerminalUiEventKind::Wakeup => {
                self.runtime.wakeup_pending.store(false, Ordering::Release);
            }
            TerminalUiEventKind::Title(title) => {
                self.title = sanitize_title(&title);
                if let Some(host) = self.title.as_deref().and_then(super::hostname::from_title) {
                    self.set_hostname(host, HostnameSource::Title);
                }
            }
            TerminalUiEventKind::ResetTitle => self.title = None,
            TerminalUiEventKind::PromptHostname(host) => {
                self.set_hostname(host, HostnameSource::Prompt);
            }
            TerminalUiEventKind::Exited { code, signal } => {
                self.append_reconnect_hint();
                self.log(
                    LogLineKind::Exited {
                        code,
                        signal: signal.clone(),
                    },
                    cx,
                );
                self.lifecycle = TerminalLifecycle::Exited { code, signal };
                self.hostname = None;
                self.hostname_source = None;
                self.latency = None;
                self.x11 = None;
                self.directory = None;
                return Some(TerminalEvent::Exited);
            }
            TerminalUiEventKind::Failed(error) => {
                self.append_reconnect_hint();
                // Up and running, it went away; else it never came up.
                let line = if matches!(self.lifecycle, TerminalLifecycle::Running) {
                    LogLineKind::Lost(error.clone())
                } else {
                    LogLineKind::Failed(error.clone())
                };
                self.log(line, cx);
                self.lifecycle = TerminalLifecycle::Failed(error);
                self.hostname = None;
                self.hostname_source = None;
                self.latency = None;
                self.x11 = None;
                self.directory = None;
            }
            // Each prompt reports the folder again: only a change is news.
            TerminalUiEventKind::Directory(directory) => {
                if let Some(host) = directory
                    .host
                    .as_deref()
                    .and_then(super::hostname::normalize)
                {
                    self.set_hostname(host, HostnameSource::Osc7);
                }
                if self.directory.as_ref() != Some(&directory) {
                    self.directory = Some(directory.clone());
                    return Some(TerminalEvent::DirectoryChanged(directory));
                }
            }
            TerminalUiEventKind::Latency(latency) => self.latency = Some(latency),
            TerminalUiEventKind::X11(x11) => self.x11 = Some(x11),
            TerminalUiEventKind::WorkingDirectory(folder) => {
                return Some(TerminalEvent::WorkingDirectory(folder));
            }
            TerminalUiEventKind::Prompt(prompt) => {
                return Some(TerminalEvent::PromptRequested(prompt));
            }
            TerminalUiEventKind::NeedsLegacyAlgorithms => {
                return Some(TerminalEvent::NeedsLegacyAlgorithms);
            }
            TerminalUiEventKind::HostOs(os) => {
                return Some(TerminalEvent::HostOsDetected(os));
            }
            TerminalUiEventKind::ClipboardStore(text) => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            }
            TerminalUiEventKind::Notice(notice) => {
                return Some(TerminalEvent::Notice(notice.cleaned()));
            }
            TerminalUiEventKind::Bell => {
                let line = cursor_line_text(&self.runtime.term.lock());
                return Some(TerminalEvent::Notice(TerminalNotice::bell(&line)));
            }
            TerminalUiEventKind::Keyword(hit) => {
                return Some(TerminalEvent::Notice(TerminalNotice::keyword(
                    &hit.rule, &hit.line,
                )));
            }
            TerminalUiEventKind::ZmodemAsk(direction) => {
                return Some(TerminalEvent::ZmodemAsk(direction));
            }
        }
        None
    }

    /// What each connection of this terminal told on its way.
    pub fn connection_log(&self) -> gpui_kit::Entity<ConnectionLog> {
        self.connection_log.clone()
    }

    fn log(&self, line: LogLineKind, cx: &mut gpui_kit::App) {
        self.connection_log.update(cx, |log, cx| {
            log.push(line);
            cx.notify();
        });
    }

    pub(super) fn enable_reconnect_on_enter(&mut self) {
        self.reconnect_on_enter = true;
    }

    fn append_reconnect_hint(&self) {
        if self.reconnect_on_enter {
            append_message(
                &self.runtime.term,
                &t!("terminal.notice.reconnect_or_close"),
            );
        }
    }

    pub fn restart(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.start_again(false, cx);
    }

    /// Start a new connection, in a new emulator. With `keep_output`, what
    /// the old one shows is drawn in it first: a remote terminal connected
    /// again in its tab (issue #162).
    fn start_again(&mut self, keep_output: bool, cx: &mut gpui_kit::Context<Self>) {
        self.generation = self.generation.saturating_add(1);
        self.runtime.shutdown();
        let replay = keep_output
            .then(|| super::kept_output::output_for_reconnect(&mut self.runtime.term.lock()))
            .flatten();
        self.lifecycle = TerminalLifecycle::Starting;
        self.title = None;
        self.hostname = None;
        self.hostname_source = None;
        self.latency = None;
        self.x11 = None;
        self.directory = None;
        self.log(LogLineKind::Connecting { again: true }, cx);
        // Matches in the old emulator mean nothing in the new one.
        self.search.replace(None);
        self.runtime = TerminalRuntime::start(
            self.generation,
            self.size,
            Launch::of(&self.factory).showing_first(replay),
            self.event_sender.clone(),
            ParserShared {
                highlights: self.highlights.clone(),
                theme: self.theme.clone(),
                recording: self.recording_lines.clone(),
            },
            TerminalInteraction::current(cx),
        );
        self.channels.attach(self.runtime.commands.clone());
        cx.notify();
    }

    pub fn restart_with_factory(
        &mut self,
        factory: SharedTerminalTransportFactory,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        self.factory = factory;
        self.restart(cx);
    }

    /// Connect again with `factory`, what the terminal shows kept; see
    /// [`Self::start_again`].
    pub fn reconnect_with_factory(
        &mut self,
        factory: SharedTerminalTransportFactory,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        self.factory = factory;
        self.start_again(true, cx);
    }

    pub fn reply_to_prompt(&self, request_id: u64, reply: ConnectionPromptReply) {
        self.runtime.reply_to_prompt(request_id, reply);
    }

    /// Break the line, while it is connected: see
    /// [`TerminalTransportCommand::SendBreak`].
    pub fn send_break(&self) {
        if matches!(self.lifecycle, TerminalLifecycle::Running) {
            self.runtime.send_break();
        }
    }

    pub fn shutdown(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.generation = self.generation.saturating_add(1);
        self.lifecycle = TerminalLifecycle::Closing;
        self.runtime.shutdown();
        self.channels.detach();
        self.hostname = None;
        self.hostname_source = None;
        self.directory = None;
        cx.notify();
    }

    pub fn stop(&mut self, message: &str, cx: &mut gpui_kit::Context<Self>) {
        self.log(LogLineKind::Stopped(message.to_string()), cx);
        self.generation = self.generation.saturating_add(1);
        self.runtime.shutdown();
        self.channels.detach();
        self.hostname = None;
        self.hostname_source = None;
        self.directory = None;
        append_message(&self.runtime.term, message);
        self.append_reconnect_hint();
        self.lifecycle = TerminalLifecycle::Exited {
            code: 0,
            signal: None,
        };
        cx.notify();
    }

    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        if self.lifecycle.accepts_input() {
            self.runtime.write(bytes.into());
        }
    }

    /// Send bytes originating from the user. Unlike protocol writes such as
    /// terminal query responses and focus reports, interactive input returns
    /// to the live screen and retires the previous selection first.
    pub fn send_user_input(&self, bytes: impl Into<Vec<u8>>) {
        if !self.lifecycle.accepts_input() {
            return;
        }

        let bytes = bytes.into();
        let mut term = self.runtime.term.lock();
        prepare_term_for_user_input(&mut term);
        let full_screen = term.mode().contains(TermMode::ALT_SCREEN);
        drop(term);
        self.runtime.typed.note(&bytes, full_screen, Instant::now());
        self.runtime.write(bytes);
    }

    pub fn prepare_for_user_input(&self) {
        if !self.lifecycle.accepts_input() {
            return;
        }

        let mut term = self.runtime.term.lock();
        prepare_term_for_user_input(&mut term);
    }

    pub fn paste(&self, text: &str) {
        self.send_user_input(encode_paste(text, self.mode()));
    }

    /// Put `command` on the shell's input line, as a paste, and with `run`
    /// press Enter: what a click in 历史命令 and 命令片段 does. With
    /// `replace`, in place of what is typed there. Says why not while the
    /// shell is not running or a full-screen program has the keys.
    pub fn enter_command(
        &self,
        command: &str,
        run: bool,
        replace: bool,
    ) -> Result<(), SharedString> {
        self.takes_command()?;
        self.send_user_input(encode_command(command, run, replace, self.mode())?);
        Ok(())
    }

    /// Whether a command may go on the shell's input line now: not while
    /// the shell is not running or a full-screen program has the keys.
    pub fn takes_command(&self) -> Result<(), SharedString> {
        if !self.lifecycle.accepts_input() {
            return Err(t!("terminal.command.not_connected"));
        }
        if self.mode().contains(TermMode::ALT_SCREEN) {
            return Err(t!("terminal.command.full_screen"));
        }
        Ok(())
    }

    pub fn resize(&mut self, size: TerminalSize, cx: &mut gpui_kit::Context<Self>) {
        if size == self.size {
            return;
        }
        self.size = size;
        *self
            .runtime
            .size
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = size;
        self.runtime.term.lock().resize(size);
        self.runtime.resize(size);
        cx.notify();
    }

    pub fn scroll(&mut self, lines: i32, cx: &mut gpui_kit::Context<Self>) {
        self.runtime
            .term
            .lock()
            .scroll_display(Scroll::Delta(lines));
        cx.notify();
    }

    /// A page of the scrollback up or down.
    pub fn scroll_page(&mut self, up: bool, cx: &mut gpui_kit::Context<Self>) {
        let page = if up { Scroll::PageUp } else { Scroll::PageDown };
        self.runtime.term.lock().scroll_display(page);
        cx.notify();
    }

    /// Scrolls the view without a context, for the scrollbar's drag.
    pub fn scrollback(&self) -> Scrollback {
        Scrollback(self.runtime.term.clone())
    }

    pub fn start_selection(
        &mut self,
        point: Point,
        side: Side,
        selection_type: SelectionType,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        self.runtime.term.lock().selection = Some(Selection::new(selection_type, point, side));
        cx.notify();
    }

    pub fn update_selection(&mut self, point: Point, side: Side, cx: &mut gpui_kit::Context<Self>) {
        if let Some(selection) = self.runtime.term.lock().selection.as_mut() {
            selection.update(point, side);
        }
        cx.notify();
    }

    /// Scroll the view `lines` (into the history when positive), then
    /// move the selection's end to `column` of the view's row `row`: a drag
    /// held past the top or the bottom, or the wheel turned while dragging,
    /// takes in what comes into view.
    pub fn scroll_selection(
        &mut self,
        lines: i32,
        row: usize,
        column: Column,
        side: Side,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let mut term = self.runtime.term.lock();
        if lines != 0 {
            term.scroll_display(Scroll::Delta(lines));
        }
        let row = row.min(term.screen_lines().saturating_sub(1)) as i32;
        let point = Point::new(Line(row - term.grid().display_offset() as i32), column);
        if let Some(selection) = term.selection.as_mut() {
            selection.update(point, side);
        }
        drop(term);
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.runtime.term.lock().selection = None;
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut gpui_kit::Context<Self>) {
        select_all(&mut self.runtime.term.lock());
        cx.notify();
    }

    /// Open the find, or search the open one for `query`, focusing the newest
    /// match at or above the bottom of the viewport.
    pub fn set_search_query(&mut self, query: &str, cx: &mut gpui_kit::Context<Self>) {
        let mut term = self.runtime.term.lock();
        self.search
            .borrow_mut()
            .get_or_insert_with(TerminalSearch::new)
            .set_query(query, &mut term);
        drop(term);
        cx.notify();
    }

    /// Focus the next match up (older output) or down (newer output).
    pub fn step_search(&mut self, direction: SearchDirection, cx: &mut gpui_kit::Context<Self>) {
        let mut term = self.runtime.term.lock();
        if let Some(search) = self.search.borrow_mut().as_mut() {
            search.step(direction, &mut term);
        }
        drop(term);
        cx.notify();
    }

    pub fn clear_search(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if self.search.replace(None).is_some() {
            cx.notify();
        }
    }

    /// Where the focused match is, while the find has a query.
    pub fn search_position(&self) -> Option<SearchPosition> {
        self.search
            .borrow()
            .as_ref()
            .and_then(|search| search.position())
    }

    /// Whether `clear_keeping_prompt` has anything to do: a full-screen program
    /// owns its screen and has no scrollback to clear.
    pub fn accepts_clear(&self) -> bool {
        !self.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Clear the screen and the scrollback, keeping only the line the cursor
    /// is on (with everything wrapped into it), at the top. This happens in
    /// the emulator alone; the shell is not told, and carries on writing from
    /// the cursor, which stays beside its prompt.
    pub fn clear_keeping_prompt(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let mut term = self.runtime.term.lock();
        if !clear_keeping_cursor_line(&mut term) {
            return;
        }
        if let Some(search) = self.search.borrow_mut().as_mut() {
            search.refresh(&mut term);
        }
        drop(term);
        cx.notify();
    }

    pub fn selection_text(&self) -> Option<String> {
        self.runtime.term.lock().selection_to_string()
    }

    /// The last lines of output, to draw again when the terminal next
    /// opens; `None` while a full-screen program has the screen.
    pub fn kept_output(&self) -> Option<Vec<u8>> {
        super::kept_output::kept_output(&self.runtime.term.lock(), super::KEPT_LINES)
    }

    /// The last `lines` rows of output with anything in them, as plain
    /// text; on a full-screen program's screen, its picture.
    pub fn recent_text(&self, lines: usize) -> super::TerminalText {
        super::plain_text::recent_text(&self.runtime.term.lock(), lines)
    }

    /// Whether there is a selection to take on from, be it only where the
    /// last click was, with nothing in it yet.
    pub fn selection_started(&self) -> bool {
        self.runtime.term.lock().selection.is_some()
    }

    pub fn has_selection(&self) -> bool {
        self.selection_text().is_some_and(|text| !text.is_empty())
    }

    /// The file the recording going on goes into, if there is one.
    pub fn recording(&self) -> Option<&Path> {
        self.recording
            .as_ref()
            .map(|recording| recording.path.as_path())
    }

    /// Record what the terminal shows from now on into `file`, which is at
    /// `path`, until [`Self::stop_recording`] or the terminal closes; the
    /// one going on stops first. Its number, for [`Self::recording_failed`],
    /// and how it ends.
    pub fn start_recording(
        &mut self,
        path: PathBuf,
        file: File,
        cx: &mut gpui_kit::Context<Self>,
    ) -> io::Result<(u64, RecordingOutcome)> {
        self.stop_recording(cx);
        let (lines, outcome) = record(file)?;
        *lock_recording(&self.recording_lines) = Some(lines);
        self.recordings += 1;
        self.recording = Some(ActiveRecording {
            id: self.recordings,
            path,
        });
        cx.notify();
        Ok((self.recordings, outcome))
    }

    /// End the recording going on, the line the cursor is on last: its
    /// outcome tells once the file has all of it.
    pub fn stop_recording(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if self.recording.take().is_some() {
            self.end_recording();
            cx.notify();
        }
    }

    /// The recording numbered `id` stopped by itself: its file could not
    /// be written.
    pub fn recording_failed(&mut self, id: u64, cx: &mut gpui_kit::Context<Self>) {
        if self
            .recording
            .as_ref()
            .is_some_and(|recording| recording.id == id)
        {
            self.recording = None;
            lock_recording(&self.recording_lines).take();
            cx.notify();
        }
    }

    fn end_recording(&self) {
        let Some(lines) = lock_recording(&self.recording_lines).take() else {
            return;
        };
        let term = self.runtime.term.lock();
        let open = (!term.mode().contains(TermMode::ALT_SCREEN))
            .then(|| super::highlight::cursor_line(&term))
            .filter(|line| !line.trim().is_empty());
        let _ = lines.send(Recorded::End(open));
    }

    pub fn mode(&self) -> TermMode {
        *self.runtime.term.lock().mode()
    }

    pub fn set_focused(&self, focused: bool) {
        let mut term = self.runtime.term.lock();
        if term.is_focused == focused {
            return;
        }
        term.is_focused = focused;
        if term.mode().contains(TermMode::FOCUS_IN_OUT) {
            drop(term);
            self.runtime
                .write(if focused { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
        }
    }

    pub fn lifecycle(&self) -> &TerminalLifecycle {
        &self.lifecycle
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn hostname(&self) -> Option<&str> {
        self.hostname.as_deref()
    }

    fn set_hostname(&mut self, host: String, source: HostnameSource) {
        if source == HostnameSource::Prompt
            && matches!(
                self.hostname_source,
                Some(HostnameSource::Osc7 | HostnameSource::Title)
            )
            && self
                .hostname
                .as_deref()
                .is_some_and(|current| super::hostname::is_short_prefix(current, &host))
        {
            return;
        }
        self.hostname = Some(host);
        self.hostname_source = Some(source);
    }

    pub fn latency(&self) -> Option<Latency> {
        self.latency
    }

    /// Counts the transports started: every reconnect is a new connection,
    /// possibly to another machine.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Where channels beside the shell open, now and after every reconnect.
    pub fn channels(&self) -> TerminalChannels {
        self.channels.clone()
    }

    /// What the host reads, types and names its files in.
    pub fn charset(&self) -> Charset {
        self.factory.charset()
    }

    /// The folder the shell last reported on this connection, if it has.
    pub fn directory(&self) -> Option<&ReportedDirectory> {
        self.directory.as_ref()
    }

    /// Run `command` beside the shell, on the terminal's own connection; see
    /// [`ExecRequest`]. `None` while the shell is not running, and so there
    /// is no connection to run it on.
    pub fn exec(&self, command: String) -> Option<mpsc::Receiver<ExecOutput>> {
        if !matches!(self.lifecycle, TerminalLifecycle::Running) {
            return None;
        }
        self.runtime.exec(command)
    }

    /// Take up an `exec --terminal` run (see [`super::TerminalRun`]): ^C to
    /// whatever has the terminal, the rest as the output comes. Refused
    /// while a full-screen program has the screen, which ^C does not end
    /// and the command line would be keys to, and while another run has
    /// the terminal, which the ^C would end.
    pub fn run_command(&self, run: RunHandle) -> Result<(), RunFailure> {
        if !self.lifecycle.accepts_input() {
            return Err(RunFailure::NotConnected);
        }
        if self.mode().contains(TermMode::ALT_SCREEN) {
            return Err(RunFailure::Busy(BusyReason::FullScreen));
        }
        if self.runtime.transferring() {
            return Err(RunFailure::Busy(BusyReason::Transfer));
        }
        {
            let mut slot = lock_run(&self.runtime.run);
            if slot.as_ref().is_some_and(RunHandle::is_active) {
                return Err(RunFailure::Busy(BusyReason::AnotherRun));
            }
            if !run.accept(self.runtime.commands.clone()) {
                return Ok(());
            }
            *slot = Some(run);
        }
        self.send_user_input(b"\x03".to_vec());
        Ok(())
    }

    /// What the user chose for the transfer [`TerminalEvent::ZmodemAsk`]
    /// asked about.
    pub fn zmodem_reply(&self, reply: ZmodemReply) {
        let _ = self.runtime.zmodem.try_send(ZmodemControl::Reply(reply));
    }

    /// Upload `files`, dropped on the terminal: `rz` typed and run for
    /// them, which takes them without asking. Says why not while the
    /// shell is not running, a full-screen program has the keys or a
    /// transfer the terminal.
    pub fn upload_dropped(&self, files: Vec<PathBuf>) -> Result<(), SharedString> {
        if self.runtime.transferring() {
            return Err(t!("terminal.transfer.busy"));
        }
        // Sent first: `rz` answers once the other end has run it.
        let _ = self.runtime.zmodem.try_send(ZmodemControl::Dropped(files));
        self.enter_command("rz", true, false).inspect_err(|_| {
            let _ = self
                .runtime
                .zmodem
                .try_send(ZmodemControl::Dropped(Vec::new()));
        })
    }

    /// Start an XMODEM or YMODEM transfer the user chose from the menu
    /// (issue #108), once the other end runs its side. Says why not while
    /// the terminal is not connected, a transfer has it, or a run that
    /// another transfer would garble.
    pub fn start_modem(&self, transfer: ModemTransfer) -> Result<(), SharedString> {
        if !self.lifecycle.accepts_input() {
            return Err(t!("terminal.transfer.not_connected"));
        }
        if self.runtime.transferring() {
            return Err(t!("terminal.transfer.busy"));
        }
        if lock_run(&self.runtime.run)
            .as_ref()
            .is_some_and(RunHandle::is_active)
        {
            return Err(t!("terminal.transfer.running_command"));
        }
        let _ = self.runtime.zmodem.try_send(ZmodemControl::Start(transfer));
        Ok(())
    }

    /// Whether a file transfer (ZMODEM, XMODEM or YMODEM) has the terminal.
    pub fn transferring(&self) -> bool {
        self.runtime.transferring()
    }

    pub fn status(&self) -> TerminalStatus {
        TerminalStatus::new(
            self.lifecycle.clone(),
            self.size.columns(),
            self.size.rows(),
        )
        .with_x11(self.x11.clone())
    }

    /// Whether the cursor blinks: the program may say. Cheaper than a
    /// snapshot, which the blink timer would otherwise take twice a second.
    pub fn cursor_blinking(&self) -> bool {
        self.runtime.term.lock().cursor_style().blinking
    }

    pub fn snapshot(&self) -> TerminalSnapshot {
        let term = self.runtime.term.lock();
        let content = term.renderable_content();
        let selection = content.selection;
        let display_offset = content.display_offset as i32;
        let cursor_row = content.cursor.point.line.0 + display_offset;
        let cursor_point = content.cursor.point;
        let cursor_shape = content.cursor.shape;
        let columns = term.grid().columns();
        let (matches, focused) = self
            .search
            .borrow_mut()
            .as_mut()
            .map(|search| search.visible(&term))
            .unwrap_or_default();
        let mut marker = MatchMarker::new(&matches, focused.as_ref());
        let mut links = LinkMarker::new(visible_links(&term, &mut self.url_search.borrow_mut()));
        let highlights = current(&self.highlights).screen(&term);
        let mut cells: Vec<_> = content
            .display_iter
            .map(|indexed| {
                let mut character = indexed.cell.c.to_string();
                if let Some(zerowidth) = indexed.cell.zerowidth() {
                    character.extend(zerowidth);
                }
                TerminalCell {
                    character,
                    foreground: indexed.cell.fg,
                    background: indexed.cell.bg,
                    flags: indexed.cell.flags,
                    selected: selection.is_some_and(|range| {
                        range.contains_cell(&indexed, cursor_point, cursor_shape)
                    }),
                    search: marker.mark(indexed.point),
                    link: links.mark(indexed.point, indexed.cell.hyperlink()),
                    highlight: highlights.color(
                        (indexed.point.line.0 + display_offset) as usize,
                        indexed.point.column.0,
                    ),
                }
            })
            .collect();
        normalize_wide_character_selection(&mut cells, columns);
        TerminalSnapshot {
            columns,
            rows: term.grid().screen_lines(),
            cells,
            cursor_row: (0..term.grid().screen_lines() as i32)
                .contains(&cursor_row)
                .then_some(cursor_row as usize),
            cursor_column: content.cursor.point.column.0,
            cursor_shape: content.cursor.shape,
            cursor_blinking: term.cursor_style().blinking,
            display_offset: content.display_offset,
            history_size: term.grid().history_size(),
            colors: std::array::from_fn(|index| content.colors[index]),
            links: links.into_links(),
        }
    }
}

/// A terminal's view of its history, for the scrollbar, whose drag hands
/// over a position and no context: whoever draws the terminal is told to
/// redraw it. Taken for each frame, as a restart replaces the terminal.
#[derive(Clone)]
pub struct Scrollback(Arc<FairMutex<AlacrittyTerm>>);

impl Scrollback {
    /// Show the history from `lines` below its oldest line.
    pub fn scroll_to(&self, lines: usize) {
        scroll_to(&mut self.0.lock(), lines);
    }
}

/// Lines are counted from the top, which stays put while output arrives
/// below: the view stays where the pointer let it go.
fn scroll_to(term: &mut AlacrittyTerm, lines: usize) {
    let grid = term.grid();
    let offset = grid.history_size().saturating_sub(lines);
    let delta = offset as i32 - grid.display_offset() as i32;
    term.scroll_display(Scroll::Delta(delta));
}

/// The text of the line the cursor is on, or of the nearest line above it
/// on screen that has any: where a program that rings for an answer has
/// its question.
fn cursor_line_text(term: &AlacrittyTerm) -> String {
    let mut line = term.grid().cursor.point.line;
    loop {
        let text: String = term.grid()[line]
            .into_iter()
            .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
            .map(|cell| cell.c)
            .collect();
        let text = text.trim();
        if !text.is_empty() || line.0 <= 0 {
            return text.to_string();
        }
        line = Line(line.0 - 1);
    }
}

/// Keep the leading cell and spacer of a full-width glyph visually atomic,
/// for the selection and for find highlights alike.
/// Alacritty stores CJK glyphs in one `WIDE_CHAR` cell followed by a
/// `WIDE_CHAR_SPACER`; painting only one half produces a one-column highlight
/// that cannot line up with the two-column glyph.
fn normalize_wide_character_selection(cells: &mut [TerminalCell], columns: usize) {
    if columns == 0 {
        return;
    }

    for row in cells.chunks_mut(columns) {
        for column in 0..row.len().saturating_sub(1) {
            if row[column].flags.contains(Flags::WIDE_CHAR)
                && row[column + 1].flags.contains(Flags::WIDE_CHAR_SPACER)
            {
                let selected = row[column].selected || row[column + 1].selected;
                row[column].selected = selected;
                row[column + 1].selected = selected;
                let search = row[column].search.max(row[column + 1].search);
                row[column].search = search;
                row[column + 1].search = search;
            }
        }
    }
}

impl gpui_kit::EventEmitter<TerminalEvent> for TerminalEngine {}

impl Drop for TerminalEngine {
    fn drop(&mut self) {
        // Closing the tab keeps what it recorded.
        self.end_recording();
        self.runtime.shutdown();
    }
}

fn lock_recording(
    lines: &RecordingLines,
) -> std::sync::MutexGuard<'_, Option<mpsc::Sender<Recorded>>> {
    lines.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Clone, Debug)]
pub enum TerminalEvent {
    /// Emitted only by TerminalView for direct user input, never by the engine.
    Input(super::TerminalInputEvent),
    /// The user copied the selection to the clipboard: how many characters
    /// (see [`super::character_count`]). Emitted only by TerminalView;
    /// what a program copies with OSC 52 doesn't count.
    Copied(usize),
    /// The shell is there: connected, for a remote terminal, again after
    /// each reconnection.
    Started,
    /// The shell ended on its own: it exited, or the server ended it. A
    /// remote terminal's connection may outlive it for a while, as long as
    /// the right sidebar's 文件 has a channel open on it.
    Exited,
    PromptRequested(ConnectionPrompt),
    HostOsDetected(HostOs),
    /// The connection failed on a server of old algorithms only, which
    /// the login did not offer (issue #4); the failure follows.
    NeedsLegacyAlgorithms,
    /// X11 is to be forwarded but does not work on this connection: told
    /// once a connection, the first time.
    X11Unavailable(X11Trouble),
    /// Something to show the user while they look elsewhere.
    Notice(TerminalNotice),
    /// The shell reported another folder than the last one.
    DirectoryChanged(ReportedDirectory),
    /// A local shell is in another folder than the last one, as this
    /// computer tells.
    WorkingDirectory(PathBuf),
    /// `rz` or `sz` started on the other end: the user chooses the files
    /// to upload or the folder to download into, and the answer goes to
    /// [`TerminalEngine::zmodem_reply`].
    ZmodemAsk(TransferDirection),
    /// Files were dropped on a terminal that takes them (a remote one),
    /// for [`TerminalEngine::upload_dropped`]. The view sends it.
    FilesDropped(Vec<PathBuf>),
}

/// Why a terminal's X11 forwarding does not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum X11Trouble {
    /// The server would not forward it.
    Refused,
    /// This computer names no X server (`DISPLAY`).
    NoDisplay,
    /// The X server `display` named could not be reached.
    Unreachable { display: String },
}

impl X11Trouble {
    /// What `event` of the connection log says is wrong with X11, if
    /// anything the user can fix.
    fn of(event: &LogEvent) -> Option<Self> {
        match event {
            LogEvent::X11Refused => Some(Self::Refused),
            LogEvent::X11NoDisplay => Some(Self::NoDisplay),
            LogEvent::X11DisplayUnreachable { display, .. } => Some(Self::Unreachable {
                display: display.clone(),
            }),
            _ => None,
        }
    }
}

struct TerminalRuntime {
    term: Arc<FairMutex<AlacrittyTerm>>,
    commands: mpsc::Sender<TerminalTransportCommand>,
    size: Arc<Mutex<TerminalSize>>,
    wakeup_pending: Arc<AtomicBool>,
    /// The `exec --terminal` run this connection carries, which the parser
    /// thread reads the output for. Given up with the connection.
    run: Arc<Mutex<Option<RunHandle>>>,
    /// What the user says to the parser thread's ZMODEM.
    zmodem: async_channel::Sender<ZmodemControl>,
    /// A ZMODEM transfer has the terminal (see [`Zmodem::active`]): the
    /// parser thread sets it, the keys go nowhere but Ctrl+C meanwhile.
    transferring: Arc<AtomicBool>,
    /// What the user typed last: the parser thread types once it is long
    /// ago (空闲保活).
    typed: SharedTyped,
}

/// One connection of a terminal: its transport, what it types once
/// logged in and while idle, and what the terminal showed before it.
struct Launch {
    transport: Box<dyn super::TerminalTransport>,
    login: LoginTyping,
    idle: IdleTyping,
    /// What the terminal reads and types in.
    charset: Charset,
    /// Drawn in the new emulator before anything the transport sends,
    /// and before it is first shown.
    replay: Option<Vec<u8>>,
}

impl Launch {
    fn of(factory: &SharedTerminalTransportFactory) -> Self {
        Self {
            transport: factory.create(),
            login: LoginTyping::new(factory.login_commands()),
            idle: IdleTyping::new(factory.idle_input()),
            charset: factory.charset(),
            replay: None,
        }
    }

    /// The same, `replay` drawn first.
    fn showing_first(self, replay: Option<Vec<u8>>) -> Self {
        Self { replay, ..self }
    }

    #[cfg(test)]
    fn typing_nothing(transport: Box<dyn super::TerminalTransport>) -> Self {
        Self {
            transport,
            login: LoginTyping::default(),
            idle: IdleTyping::default(),
            charset: Charset::Utf8,
            replay: None,
        }
    }
}

/// What a terminal shares with the parser thread of each of its
/// connections.
#[derive(Clone)]
struct ParserShared {
    highlights: SharedHighlights,
    theme: SharedTheme,
    recording: RecordingLines,
}

impl TerminalRuntime {
    fn start(
        generation: u64,
        size: TerminalSize,
        launch: Launch,
        ui_events: mpsc::Sender<TerminalUiEvent>,
        shared: ParserShared,
        interaction: TerminalInteraction,
    ) -> Self {
        let ParserShared {
            highlights,
            theme,
            recording,
        } = shared;
        let (commands, command_receiver) = mpsc::channel();
        let (transport_events, transport_receiver) = async_channel::unbounded();
        let shared_size = Arc::new(Mutex::new(size));
        let wakeup_pending = Arc::new(AtomicBool::new(false));
        let proxy = TerminalEventProxy {
            generation,
            commands: commands.clone(),
            ui_events: ui_events.clone(),
            size: shared_size.clone(),
            wakeup_pending: wakeup_pending.clone(),
            replies: Arc::default(),
            theme,
        };
        let parser_proxy = proxy.clone();
        let config = terminal_config(interaction);
        let term = Arc::new(FairMutex::new(AlacrittyTerm::new(config, &size, proxy)));

        let run: Arc<Mutex<Option<RunHandle>>> = Arc::default();
        let (zmodem, zmodem_controls) = async_channel::unbounded();
        let transferring = Arc::new(AtomicBool::new(false));
        let typed = SharedTyped::default();
        let Launch {
            transport,
            login,
            idle,
            charset,
            replay,
        } = launch;
        let encoding = charset.encoding();
        // Everything typed goes on `commands`: in another encoding than
        // UTF-8, it is encoded on its way to the transport.
        let command_receiver = match encoding {
            Some(encoding) => super::charset::encoding_commands(command_receiver, encoding),
            None => command_receiver,
        };
        let mut parser = Parser {
            term: term.clone(),
            processor: Processor::new(),
            notices: NoticeScanner::new(charset),
            mouse: TrackingOff::default(),
            recording,
            watcher: LineWatcher::new(current(&highlights)),
            highlights,
            proxy: parser_proxy,
            run: run.clone(),
            zmodem: Zmodem::default(),
            transferring: transferring.clone(),
            login,
            idle,
            typed: typed.clone(),
            decoder: encoding.map(OutputDecoder::new),
        };
        // Here, not on the parser thread: no frame shows the new emulator
        // empty.
        if let Some(replay) = replay {
            parser.processor.advance(&mut *term.lock(), &replay);
        }
        thread::Builder::new()
            .name("shellrs-terminal-parser".into())
            .spawn(move || {
                loop {
                    parser.type_login_commands(Instant::now());
                    parser.type_while_idle(Instant::now());
                    // Output inside a synchronized update is held back until
                    // the program ends it. Alacritty's own event loop draws
                    // it anyway once the update's time is up, so a program
                    // that never ends it (killed mid-frame, or its connection
                    // lost) does not freeze the screen; this loop has to too.
                    // A transfer waits for the other end only so long, too.
                    let deadline = [
                        parser.processor.sync_timeout().sync_timeout(),
                        parser.zmodem.deadline(),
                        parser.login.deadline(),
                        parser.idle.deadline(&parser.typed.get()),
                    ]
                    .into_iter()
                    .flatten()
                    .min();
                    let event = match receive(&transport_receiver, &zmodem_controls, deadline) {
                        Received::Event(event) => event,
                        Received::Control(control) => {
                            let fed = parser.zmodem.control(control, Instant::now());
                            parser.transfer(fed);
                            continue;
                        }
                        Received::Closed => break,
                        Received::Overdue => {
                            {
                                let mut term = parser.term.lock();
                                if end_overdue_sync(&mut parser.processor, &mut term) {
                                    parser.proxy.answer(&term);
                                }
                            }
                            let fed = parser.zmodem.tick(Instant::now());
                            parser.transfer(fed);
                            parser.proxy.wakeup();
                            continue;
                        }
                    };
                    match event {
                        TerminalTransportEvent::Started => {
                            parser.login.started(Instant::now());
                            parser.idle.started(Instant::now());
                            parser.proxy.send(TerminalUiEventKind::Started);
                        }
                        TerminalTransportEvent::Output(bytes) => {
                            parser.login.output(Instant::now());
                            // Files dropped on the terminal come as a control
                            // sent before the `rz` typed for them, but its
                            // answer may be here with the control still
                            // waiting: `receive` takes the output first
                            // whenever both have come, as a busy thread finds
                            // them. The controls are read first, so the files
                            // are there when the header is.
                            while let Ok(control) = zmodem_controls.try_recv() {
                                let fed = parser.zmodem.control(control, Instant::now());
                                parser.transfer(fed);
                            }
                            // `exec --terminal` reads the output for its
                            // markers: no transfer starts under it.
                            let detect = !lock_run(&parser.run)
                                .as_ref()
                                .is_some_and(RunHandle::is_active);
                            let fed = parser.zmodem.feed(&bytes, Instant::now(), detect);
                            parser.transfer(fed);
                            parser.proxy.wakeup();
                        }
                        TerminalTransportEvent::HostOsDetected(os) => {
                            parser.proxy.send(TerminalUiEventKind::HostOs(os));
                        }
                        TerminalTransportEvent::Latency(latency) => {
                            parser.proxy.send(TerminalUiEventKind::Latency(latency));
                        }
                        TerminalTransportEvent::X11(x11) => {
                            parser.proxy.send(TerminalUiEventKind::X11(x11));
                        }
                        TerminalTransportEvent::WorkingDirectory(folder) => {
                            parser
                                .proxy
                                .send(TerminalUiEventKind::WorkingDirectory(folder));
                        }
                        TerminalTransportEvent::Replay(bytes) => {
                            parser.processor.advance(&mut *parser.term.lock(), &bytes);
                            parser.proxy.wakeup();
                        }
                        TerminalTransportEvent::Prompt(prompt) => {
                            parser.proxy.send(TerminalUiEventKind::Prompt(prompt));
                        }
                        TerminalTransportEvent::Log(entry) => {
                            // Where OpenSSH shows it, before the shell: the
                            // notice, or the link the login waits on.
                            if let LogEvent::Banner(banner) = &entry.event {
                                append_banner(&parser.term, &mut parser.processor, banner);
                                parser.proxy.wakeup();
                            }
                            parser.proxy.send(TerminalUiEventKind::Log(entry));
                        }
                        TerminalTransportEvent::NeedsLegacyAlgorithms => {
                            parser
                                .proxy
                                .send(TerminalUiEventKind::NeedsLegacyAlgorithms);
                        }
                        TerminalTransportEvent::Exited { code, signal } => {
                            let fed = parser.zmodem.disconnected();
                            parser.transfer(fed);
                            let description = signal
                                .as_deref()
                                .map(|signal| {
                                    t!(
                                        "terminal.notice.exited_signal",
                                        signal = signal,
                                        code = code
                                    )
                                })
                                .unwrap_or_else(|| t!("terminal.notice.exited", code = code));
                            append_message_with_processor(
                                &parser.term,
                                &mut parser.processor,
                                &description,
                            );
                            parser
                                .proxy
                                .send(TerminalUiEventKind::Exited { code, signal });
                            parser.proxy.wakeup();
                            break;
                        }
                        TerminalTransportEvent::Failed(error) => {
                            parser.idle.ended();
                            let fed = parser.zmodem.disconnected();
                            parser.transfer(fed);
                            append_message_with_processor(
                                &parser.term,
                                &mut parser.processor,
                                &t!("terminal.notice.error", error = error),
                            );
                            parser.proxy.send(TerminalUiEventKind::Failed(error));
                            parser.proxy.wakeup();
                        }
                        TerminalTransportEvent::Lost(reason) => {
                            parser.idle.ended();
                            let fed = parser.zmodem.disconnected();
                            parser.transfer(fed);
                            append_message_with_processor(
                                &parser.term,
                                &mut parser.processor,
                                &t!("terminal.notice.lost", reason = reason),
                            );
                            parser.proxy.send(TerminalUiEventKind::Failed(reason));
                            parser.proxy.wakeup();
                        }
                    }
                }
                if let Some(run) = lock_run(&parser.run).take() {
                    run.disconnected();
                }
            })
            .expect("terminal parser thread");

        thread::Builder::new()
            .name("shellrs-terminal-transport".into())
            .spawn(move || {
                if let Err(error) = transport.run(size, command_receiver, transport_events.clone())
                {
                    let _ = transport_events
                        .send_blocking(TerminalTransportEvent::Failed(error.to_string()));
                }
            })
            .expect("terminal transport thread");

        Self {
            term,
            commands,
            size: shared_size,
            wakeup_pending,
            run,
            zmodem,
            transferring,
            typed,
        }
    }

    fn write(&self, bytes: Vec<u8>) {
        if self.transferring() {
            // Keys would land in the transfer: only Ctrl+C means anything.
            if bytes.contains(&0x03) {
                let _ = self.zmodem.try_send(ZmodemControl::Cancel);
            }
            return;
        }
        let _ = self.commands.send(TerminalTransportCommand::Write(bytes));
    }

    fn transferring(&self) -> bool {
        self.transferring.load(Ordering::Acquire)
    }

    fn resize(&self, size: TerminalSize) {
        let _ = self.commands.send(TerminalTransportCommand::Resize(size));
    }

    fn shutdown(&self) {
        let _ = self.commands.send(TerminalTransportCommand::Shutdown);
    }

    fn exec(&self, command: String) -> Option<mpsc::Receiver<ExecOutput>> {
        let (reply, receiver) = mpsc::channel();
        self.commands
            .send(TerminalTransportCommand::Exec(ExecRequest {
                command,
                reply,
            }))
            .ok()?;
        Some(receiver)
    }

    fn reply_to_prompt(&self, request_id: u64, reply: ConnectionPromptReply) {
        let _ = self
            .commands
            .send(TerminalTransportCommand::PromptReply { request_id, reply });
    }

    fn send_break(&self) {
        let _ = self.commands.send(TerminalTransportCommand::SendBreak);
    }
}

fn terminal_config(interaction: TerminalInteraction) -> Config {
    Config {
        scrolling_history: 10_000,
        default_cursor_style: CursorStyle {
            shape: interaction.cursor_style.shape(),
            blinking: interaction.cursor_blinking,
        },
        // Programs may copy to the clipboard (vim, tmux), never read it.
        osc52: Osc52::OnlyCopy,
        // Programs that ask may have keys told apart (`encode_key`):
        // Shift+Enter is how Claude Code takes a new line.
        kitty_keyboard: true,
        ..Config::default()
    }
}

impl Drop for TerminalRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Clone)]
pub struct TerminalEventProxy {
    generation: u64,
    commands: mpsc::Sender<TerminalTransportCommand>,
    ui_events: mpsc::Sender<TerminalUiEvent>,
    size: Arc<Mutex<TerminalSize>>,
    wakeup_pending: Arc<AtomicBool>,
    /// What the output just parsed asks of the terminal, in the order it
    /// asks, until `answer`.
    replies: Arc<Mutex<Vec<Reply>>>,
    theme: SharedTheme,
}

/// The theme a terminal's parser thread answers color queries from,
/// swapped by the engine when `TerminalColors` changes.
type SharedTheme = Arc<Mutex<&'static TerminalTheme>>;

/// An answer to a query in the output.
enum Reply {
    Bytes(Vec<u8>),
    /// OSC 4, 10, 11 or 12. The answer needs the colors the program set,
    /// which only the one holding the terminal can read.
    Color(usize, Arc<dyn Fn(Rgb) -> String + Send + Sync>),
}

impl EventListener for TerminalEventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(title) => self.send(TerminalUiEventKind::Title(title)),
            Event::ResetTitle => self.send(TerminalUiEventKind::ResetTitle),
            Event::ColorRequest(index, formatter) => self.reply(Reply::Color(index, formatter)),
            Event::PtyWrite(text) => self.reply(Reply::Bytes(text.into_bytes())),
            Event::TextAreaSizeRequest(formatter) => {
                let size = *self.size.lock().unwrap_or_else(|error| error.into_inner());
                let response = formatter(WindowSize {
                    num_lines: size.rows().min(u16::MAX as usize) as u16,
                    num_cols: size.columns().min(u16::MAX as usize) as u16,
                    cell_width: size.cell_width(),
                    cell_height: size.cell_height(),
                });
                self.reply(Reply::Bytes(response.into_bytes()));
            }
            Event::Bell => {
                self.send(TerminalUiEventKind::Bell);
                self.wakeup();
            }
            Event::Wakeup
            | Event::MouseCursorDirty
            | Event::CursorBlinkingChange
            | Event::Exit
            | Event::ChildExit(_) => self.wakeup(),
            // Only the clipboard: a program setting the primary selection
            // on every selection must not overwrite it.
            Event::ClipboardStore(ClipboardType::Clipboard, text) => {
                self.send(TerminalUiEventKind::ClipboardStore(text));
            }
            Event::ClipboardStore(_, _) | Event::ClipboardLoad(_, _) => {}
        }
    }
}

impl TerminalEventProxy {
    fn reply(&self, reply: Reply) {
        self.replies
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(reply);
    }

    /// Send the answers to what the output parsed into `term` asked, at
    /// once and in the order asked. Programs read them in that order:
    /// termenv (ollama, Charm's tools) asks for the background by OSC 11
    /// and then for the cursor, which every terminal answers, and takes a
    /// cursor report coming first to mean no OSC 11 answer is coming. The
    /// shell would then read that answer as typed text.
    fn answer(&self, term: &AlacrittyTerm) {
        let replies = std::mem::take(
            &mut *self
                .replies
                .lock()
                .unwrap_or_else(|error| error.into_inner()),
        );
        if replies.is_empty() {
            return;
        }
        let theme = *self.theme.lock().unwrap_or_else(|error| error.into_inner());
        let mut bytes = Vec::new();
        for reply in replies {
            match reply {
                Reply::Bytes(reply) => bytes.extend(reply),
                Reply::Color(index, formatter) => {
                    // A color the program set itself, or else the theme's.
                    let color = term.colors()[index].unwrap_or_else(|| theme.query_color(index));
                    bytes.extend(formatter(color).into_bytes());
                }
            }
        }
        let _ = self.commands.send(TerminalTransportCommand::Write(bytes));
    }

    /// Queue an event for the UI thread, stamped with this run's generation.
    fn send(&self, kind: TerminalUiEventKind) {
        let _ = self.ui_events.send(TerminalUiEvent {
            generation: self.generation,
            kind,
        });
    }

    fn wakeup(&self) {
        if !self.wakeup_pending.swap(true, Ordering::AcqRel) {
            self.send(TerminalUiEventKind::Wakeup);
        }
    }
}

struct TerminalUiEvent {
    generation: u64,
    kind: TerminalUiEventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostnameSource {
    Osc7,
    Title,
    Prompt,
}

enum TerminalUiEventKind {
    Started,
    Wakeup,
    Title(String),
    ResetTitle,
    PromptHostname(String),
    Exited {
        code: u32,
        signal: Option<String>,
    },
    Failed(String),
    /// See [`TerminalTransportEvent::Log`].
    Log(crate::connection::LogEntry),
    /// See [`TerminalTransportEvent::NeedsLegacyAlgorithms`].
    NeedsLegacyAlgorithms,
    Prompt(ConnectionPrompt),
    HostOs(HostOs),
    Latency(Latency),
    X11(X11Status),
    /// A program's copy, by OSC 52.
    ClipboardStore(String),
    /// A notification a program asked for, by OSC 9 or 777.
    Notice(ProgramNotice),
    /// The folder the shell reported, by OSC 7 or 1337.
    Directory(ReportedDirectory),
    /// The folder a local shell is in, as this computer tells.
    WorkingDirectory(PathBuf),
    Bell,
    /// A finished line that a 关键字高亮 rule tells of.
    Keyword(KeywordHit),
    /// `rz` or `sz` started: the user chooses files or a folder.
    ZmodemAsk(TransferDirection),
}

fn append_message(term: &Arc<FairMutex<AlacrittyTerm>>, message: &str) {
    let mut processor = Processor::new();
    append_message_with_processor(term, &mut processor, message);
}

fn append_message_with_processor(
    term: &Arc<FairMutex<AlacrittyTerm>>,
    processor: &mut Processor,
    message: &str,
) {
    let line = format!("\r\n\x1b[2m[{message}]\x1b[0m\r\n");
    let mut term = term.lock();
    // A program that ended mid-frame left its synchronized update open:
    // neither that frame nor this message would show.
    if processor.sync_timeout().pending_timeout() {
        processor.stop_sync(&mut *term);
    }
    processor.advance(&mut *term, line.as_bytes());
}

/// The server's banner, on lines of its own: as it came, made safe to show
/// ([`crate::ssh::safe_banner`]). Not in the host's charset: the protocol
/// has it in UTF-8.
fn append_banner(term: &Arc<FairMutex<AlacrittyTerm>>, processor: &mut Processor, banner: &str) {
    let mut term = term.lock();
    // After what a reconnected terminal kept, which may end mid-line.
    let mut text = if term.grid().cursor.point.column.0 == 0 {
        String::new()
    } else {
        "\r\n".to_string()
    };
    text.push_str(&banner.replace('\n', "\r\n"));
    text.push_str("\r\n");
    processor.advance(&mut *term, text.as_bytes());
}

/// What waiting for the transport came to.
enum Received<T, C> {
    Event(T),
    /// The UI thread had something to say to ZMODEM.
    Control(C),
    /// The deadline is up before anything came: an open synchronized
    /// update's, or a transfer's.
    Overdue,
    /// The transport is gone.
    Closed,
}

/// The transport's next event, or what the UI thread tells ZMODEM; with a
/// `deadline`, waiting only until then.
fn receive<T, C>(
    events: &async_channel::Receiver<T>,
    controls: &async_channel::Receiver<C>,
    deadline: Option<Instant>,
) -> Received<T, C> {
    async_io::block_on(async {
        let next = std::pin::pin!(events.recv());
        let control = std::pin::pin!(controls.recv());
        let either = select(next, control);
        let received = match deadline {
            None => either.await,
            // What has come already wins over a deadline that has passed.
            Some(deadline) => match select(either, async_io::Timer::at(deadline)).await {
                Either::Left((received, _)) => received,
                Either::Right(_) => return Received::Overdue,
            },
        };
        match received {
            Either::Left((Ok(event), _)) => Received::Event(event),
            Either::Right((Ok(control), _)) => Received::Control(control),
            Either::Left((Err(_), _)) | Either::Right((Err(_), _)) => Received::Closed,
        }
    })
}

/// What the parser thread keeps: the emulator it feeds, and what reads
/// the output beside it.
struct Parser {
    term: Arc<FairMutex<AlacrittyTerm>>,
    processor: Processor,
    /// Alacritty drops the notifications programs ask for.
    notices: NoticeScanner,
    /// Alacritty turns mouse tracking off one mode at a time, xterm all of
    /// it at once.
    mouse: TrackingOff,
    /// Where the lines go while the terminal is recorded.
    recording: RecordingLines,
    watcher: LineWatcher,
    highlights: SharedHighlights,
    proxy: TerminalEventProxy,
    run: Arc<Mutex<Option<RunHandle>>>,
    /// Takes the output first: `rz` and `sz`'s is not for the screen.
    zmodem: Zmodem,
    transferring: Arc<AtomicBool>,
    /// What the connection types once logged in, as the output allows.
    login: LoginTyping,
    /// What the connection types while the user types nothing.
    idle: IdleTyping,
    typed: SharedTyped,
    /// The output's encoding, when not UTF-8: the emulator and everything
    /// beside it read it decoded.
    decoder: Option<OutputDecoder>,
}

impl Parser {
    /// Type the next of the login commands when it is due. Not into a
    /// transfer, which they wait out.
    fn type_login_commands(&mut self, now: Instant) {
        if self.zmodem.active() {
            self.login.hold(now);
        } else if let Some(line) = self.login.due(now) {
            let _ = self
                .proxy
                .commands
                .send(TerminalTransportCommand::Write(line));
        }
    }

    /// Type what the host does once the user has typed nothing for long
    /// enough. Not into a transfer or an `exec --terminal` run: it comes
    /// again as long after.
    fn type_while_idle(&mut self, now: Instant) {
        let typed = self.typed.get();
        if !self.idle.due(&typed, now)
            || self.zmodem.active()
            || lock_run(&self.run)
                .as_ref()
                .is_some_and(RunHandle::is_active)
        {
            return;
        }
        let at = at_cursor(&self.term.lock());
        if let Some(bytes) = self.idle.bytes(&typed, &at) {
            let _ = self
                .proxy
                .commands
                .send(TerminalTransportCommand::Write(bytes));
        }
    }

    /// Show what ZMODEM let through and wrote, in order, send what it
    /// answers, and ask what it asks.
    fn transfer(&mut self, fed: Fed) {
        let Fed { shown, wire, ask } = fed;
        for shown in shown {
            match shown {
                Shown::Output(bytes) => self.output(&bytes),
                Shown::Note(note) => {
                    let mut term = self.term.lock();
                    end_overdue_sync(&mut self.processor, &mut term);
                    let text = note.render(term.columns());
                    self.processor.advance(&mut *term, text.as_bytes());
                }
            }
        }
        if !wire.is_empty() {
            let _ = self
                .proxy
                .commands
                .send(TerminalTransportCommand::WriteData(wire));
        }
        if let Some(direction) = ask {
            self.proxy.send(TerminalUiEventKind::ZmodemAsk(direction));
        }
        self.transferring
            .store(self.zmodem.active(), Ordering::Release);
    }

    /// Output for the emulator, and for what reads it beside: 关键字高亮,
    /// the programs' notifications and folders, an `exec --terminal` run.
    fn output(&mut self, bytes: &[u8]) {
        let decoded = self.decoder.as_mut().map(|decoder| decoder.decode(bytes));
        let bytes = decoded.as_deref().unwrap_or(bytes);
        self.watcher.sync(current(&self.highlights));
        let recording = lock_recording(&self.recording).clone();
        // The lines are only read under the lock; the rules match them
        // once it is let go.
        let (lines, prompt_lines) = {
            let mut term = self.term.lock();
            // Output that never pauses gives the wait no chance to see the
            // time is up.
            end_overdue_sync(&mut self.processor, &mut term);
            let watching = self.watcher.is_watching() || recording.is_some();
            let mut lines = Vec::new();
            self.mouse.feed(bytes, |piece| {
                lines.extend(advance_watching(
                    &mut self.processor,
                    &mut term,
                    piece,
                    watching,
                ));
            });
            self.proxy.answer(&term);
            let prompt_lines = prompt_lines_at_cursor(&term);
            (lines, prompt_lines)
        };
        if let Some(recording) = recording
            && !lines.is_empty()
        {
            let _ = recording.send(Recorded::Lines(lines.clone()));
        }
        if let Some(hit) = self.watcher.check(lines, Instant::now()) {
            self.proxy.send(TerminalUiEventKind::Keyword(hit));
        }
        for notice in self.notices.scan(bytes) {
            self.proxy.send(TerminalUiEventKind::Notice(notice));
        }
        let directory = self.notices.take_directory();
        let has_directory_host = directory.as_ref().and_then(|d| d.host.as_deref()).is_some();
        if let Some(directory) = directory {
            self.proxy.send(TerminalUiEventKind::Directory(directory));
        }
        if !has_directory_host
            && let Some(host) = prompt_lines
                .and_then(|(before, prev)| super::hostname::from_prompt(&before, prev.as_deref()))
        {
            self.proxy.send(TerminalUiEventKind::PromptHostname(host));
        }
        feed_run(&self.run, bytes);
    }
}

/// The text before the cursor (and the previous row for two-line box-drawing
/// prompts) when the terminal is on its main screen.
fn prompt_lines_at_cursor(term: &AlacrittyTerm) -> Option<(String, Option<String>)> {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        return None;
    }
    let cursor = term.grid().cursor.point;
    if cursor.column.0 == 0 {
        return None;
    }
    let row = &term.grid()[cursor.line];
    let before: String = (0..cursor.column.0)
        .map(|column| &row[Column(column)])
        .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
        .map(|cell| cell.c)
        .collect();
    let trimmed_start = before.trim_start();
    let prev = if (trimmed_start.starts_with('╰') || trimmed_start.starts_with('└'))
        && cursor.line.0 > 0
    {
        let prev_row = &term.grid()[Line(cursor.line.0 - 1)];
        let text: String = prev_row
            .into_iter()
            .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
            .map(|cell| cell.c)
            .collect();
        Some(text.trim_end().to_string())
    } else {
        None
    };
    Some((before, prev))
}

/// What the terminal shows where its cursor is, for [`IdleTyping::bytes`].
fn at_cursor(term: &AlacrittyTerm) -> AtCursor {
    let cursor = term.grid().cursor.point;
    let row = &term.grid()[cursor.line];
    AtCursor {
        mode: *term.mode(),
        focused: term.is_focused,
        before: (0..cursor.column.0)
            .map(|column| &row[Column(column)])
            .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
            .map(|cell| cell.c)
            .collect(),
        blank: row[cursor.column].c == ' ',
    }
}

/// Hand output to the run the connection carries, and let it go once it
/// is over.
fn feed_run(run: &Mutex<Option<RunHandle>>, bytes: &[u8]) {
    let mut slot = lock_run(run);
    if let Some(handle) = slot.as_ref()
        && !handle.feed(bytes)
    {
        *slot = None;
    }
}

fn lock_run(run: &Mutex<Option<RunHandle>>) -> std::sync::MutexGuard<'_, Option<RunHandle>> {
    run.lock().unwrap_or_else(|error| error.into_inner())
}

/// Draw what an open synchronized update has held back, if its time is up.
/// Says whether it was.
fn end_overdue_sync(processor: &mut Processor, term: &mut AlacrittyTerm) -> bool {
    let overdue = processor
        .sync_timeout()
        .sync_timeout()
        .is_some_and(|deadline| deadline <= Instant::now());
    if overdue {
        processor.stop_sync(term);
    }
    overdue
}

/// Select the scrollback and the screen, from the first line with text to
/// the last; the blank lines around them would only copy as empty lines.
/// With no text at all, nothing.
fn select_all(term: &mut AlacrittyTerm) {
    let lines = term.topmost_line().0..=term.bottommost_line().0;
    let has_text = |line: &i32| !term.grid()[Line(*line)].is_clear();
    let first = lines.clone().find(has_text);
    let last = lines.rev().find(has_text);
    term.selection = first.zip(last).map(|(first, last)| {
        let mut selection = Selection::new(
            SelectionType::Simple,
            Point::new(Line(first), Column(0)),
            Side::Left,
        );
        selection.update(Point::new(Line(last), term.last_column()), Side::Right);
        selection
    });
}

fn sanitize_title(title: &str) -> Option<String> {
    let title: String = title
        .chars()
        .filter(|character| !character.is_control())
        .take(80)
        .collect();
    (!title.trim().is_empty()).then_some(title)
}

fn encode_paste(text: &str, mode: TermMode) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{}\x1b[201~", normalized.replace('\x1b', "")).into_bytes()
    } else {
        normalized.into_bytes()
    }
}

/// What `TerminalEngine::enter_command` types: with `replace` Ctrl-E and
/// Ctrl-U first, to the line's end and everything before it away (the
/// emacs keys of bash, zsh and fish alike), then the command as a paste,
/// then Enter to run it.
///
/// A full-screen program would take those keys for its own. A command of
/// several lines can only be put on the line in a bracketed paste: without
/// one, its first newline would run it.
fn encode_command(
    command: &str,
    run: bool,
    replace: bool,
    mode: TermMode,
) -> Result<Vec<u8>, SharedString> {
    if mode.contains(TermMode::ALT_SCREEN) {
        return Err(t!("terminal.command.full_screen"));
    }
    if !run && command.contains('\n') && !mode.contains(TermMode::BRACKETED_PASTE) {
        return Err(t!("terminal.command.multiline"));
    }
    let mut bytes = if replace {
        b"\x05\x15".to_vec()
    } else {
        Vec::new()
    };
    bytes.extend(encode_paste(command, mode));
    if run {
        bytes.push(b'\r');
    }
    Ok(bytes)
}

/// See `TerminalEngine::clear_keeping_prompt`. Returns whether anything was
/// cleared.
fn clear_keeping_cursor_line(term: &mut AlacrittyTerm) -> bool {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        return false;
    }
    term.scroll_display(Scroll::Bottom);
    term.selection = None;
    let cursor = term.grid().cursor.point;
    // The prompt may have wrapped onto the cursor's row; keep it whole. A part
    // already pushed into the scrollback goes with the scrollback.
    let start = term.line_search_left(cursor).line.max(Line(0));
    let lines = start.0 as usize;
    if lines > 0 {
        let screen = Line(0)..Line(term.screen_lines() as i32);
        let grid = term.grid_mut();
        grid.scroll_up(&screen, lines);
        grid.cursor.point.line -= lines;
    }
    term.grid_mut().clear_history();
    true
}

fn prepare_term_for_user_input(term: &mut AlacrittyTerm) {
    term.scroll_display(Scroll::Bottom);
    term.selection = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::vte::ansi::NamedColor;

    fn test_term(columns: usize, rows: usize) -> AlacrittyTerm {
        test_term_with_channels(columns, rows).0
    }

    /// A terminal, with what it writes back to the program and what it
    /// tells the UI.
    fn test_term_with_channels(
        columns: usize,
        rows: usize,
    ) -> (
        AlacrittyTerm,
        mpsc::Receiver<TerminalTransportCommand>,
        mpsc::Receiver<TerminalUiEvent>,
    ) {
        let size = TerminalSize::new(columns, rows, 8, 16);
        let (proxy, command_receiver, ui_receiver) = test_proxy(size);
        let term = AlacrittyTerm::new(
            terminal_config(TerminalInteraction::default()),
            &size,
            proxy,
        );
        (term, command_receiver, ui_receiver)
    }

    /// What a terminal of `size` with the light theme reports through,
    /// with what it writes back to the program and what it tells the UI.
    fn test_proxy(
        size: TerminalSize,
    ) -> (
        TerminalEventProxy,
        mpsc::Receiver<TerminalTransportCommand>,
        mpsc::Receiver<TerminalUiEvent>,
    ) {
        let (commands, command_receiver) = mpsc::channel();
        let (ui_events, ui_receiver) = mpsc::channel();
        let proxy = TerminalEventProxy {
            generation: 1,
            commands,
            ui_events,
            size: Arc::new(Mutex::new(size)),
            wakeup_pending: Arc::new(AtomicBool::new(false)),
            replies: Arc::default(),
            theme: Arc::new(Mutex::new(TerminalTheme::default_for(
                gpui_kit::component::ThemeMode::Light,
            ))),
        };
        (proxy, command_receiver, ui_receiver)
    }

    /// The answers go back together once the output is parsed, in the
    /// order asked, the colors too: termenv asks for the background and
    /// then for the cursor, and reads the answers in that order.
    #[test]
    fn queries_are_answered_in_the_order_asked() {
        let size = TerminalSize::new(20, 4, 8, 16);
        let (proxy, commands, _) = test_proxy(size);
        let mut term = AlacrittyTerm::new(
            terminal_config(TerminalInteraction::default()),
            &size,
            proxy.clone(),
        );
        feed(&mut term, b"ab\x1b]11;?\x1b\\\x1b[6n\x1b]4;1;?\x07");
        assert!(commands.try_iter().next().is_none());
        proxy.answer(&term);
        let written: Vec<_> = commands
            .try_iter()
            .map(|command| match command {
                TerminalTransportCommand::Write(bytes) => String::from_utf8(bytes).unwrap(),
                _ => panic!("only writes"),
            })
            .collect();
        assert_eq!(
            written,
            ["\x1b]11;rgb:ffff/ffff/ffff\x1b\\\x1b[1;3R\x1b]4;1;rgb:dcdc/2626/2626\x07"]
        );

        // A color the program set is the one it hears back.
        feed(&mut term, b"\x1b]11;rgb:12/34/56\x07\x1b]11;?\x07");
        proxy.answer(&term);
        assert!(matches!(
            commands.try_recv(),
            Ok(TerminalTransportCommand::Write(bytes)) if bytes == b"\x1b]11;rgb:1212/3434/5656\x07"
        ));
        // Nothing asked, nothing written.
        proxy.answer(&term);
        assert!(commands.try_recv().is_err());
    }

    /// A program asks whether keys can be told apart (Claude Code does, to
    /// take Shift+Enter), turns that on for as long as it runs and off
    /// again.
    #[test]
    fn programs_may_turn_on_the_kitty_keyboard_protocol() {
        let size = TerminalSize::new(20, 4, 8, 16);
        let (proxy, commands, _) = test_proxy(size);
        let mut term = AlacrittyTerm::new(
            terminal_config(TerminalInteraction::default()),
            &size,
            proxy.clone(),
        );
        let answer = |term: &AlacrittyTerm| {
            proxy.answer(term);
            commands
                .try_iter()
                .map(|command| match command {
                    TerminalTransportCommand::Write(bytes) => String::from_utf8(bytes).unwrap(),
                    _ => panic!("only writes"),
                })
                .collect::<Vec<_>>()
        };
        feed(&mut term, b"\x1b[?u");
        assert_eq!(answer(&term), ["\x1b[?0u"]);
        feed(&mut term, b"\x1b[>5u\x1b[?u");
        assert_eq!(answer(&term), ["\x1b[?5u"]);
        assert!(term.mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
        feed(&mut term, b"\x1b[<u");
        assert!(!term.mode().intersects(TermMode::KITTY_KEYBOARD_PROTOCOL));
    }

    /// Each link on screen: the text of its cells and where it leads.
    fn screen_links(term: &AlacrittyTerm) -> Vec<(String, String)> {
        let mut marker = LinkMarker::new(visible_links(term, &mut url_search()));
        let mut texts: Vec<String> = Vec::new();
        for indexed in term.renderable_content().display_iter {
            let Some(link) = marker.mark(indexed.point, indexed.cell.hyperlink()) else {
                continue;
            };
            if texts.len() <= link {
                texts.resize(link + 1, String::new());
            }
            if !indexed.cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                texts[link].push(indexed.cell.c);
            }
        }
        let links = marker.into_links();
        texts
            .into_iter()
            .zip(links.iter().map(ToString::to_string))
            .collect()
    }

    fn link(text: &str, uri: &str) -> (String, String) {
        (text.to_string(), uri.to_string())
    }

    #[test]
    fn web_addresses_in_the_text_are_links_without_the_sentence_around_them() {
        let mut term = test_term(80, 4);
        feed(
            &mut term,
            "Docs: https://help.ubuntu.com. (see https://a.b/c)\r\n详见https://a.b/d，谢谢\r\n"
                .as_bytes(),
        );
        feed(
            &mut term,
            b"https://en.wikipedia.org/wiki/Rust_(lang) ftp://a.b www.c.d\r\n",
        );
        assert_eq!(
            screen_links(&term),
            [
                link("https://help.ubuntu.com", "https://help.ubuntu.com"),
                link("https://a.b/c", "https://a.b/c"),
                link("https://a.b/d", "https://a.b/d"),
                link(
                    "https://en.wikipedia.org/wiki/Rust_(lang)",
                    "https://en.wikipedia.org/wiki/Rust_(lang)"
                ),
            ]
        );
    }

    #[test]
    fn a_wrapped_address_is_one_link() {
        let mut term = test_term(20, 4);
        feed(&mut term, b"go https://example.com/a/long/path now\r\n");
        let url = "https://example.com/a/long/path";
        assert_eq!(screen_links(&term), [link(url, url)]);
    }

    #[test]
    fn a_marked_link_leads_where_it_says_and_only_to_the_web() {
        let mut term = test_term(80, 4);
        feed(
            &mut term,
            "\x1b]8;;https://example.com/real\x1b\\示例\x1b]8;;\x1b\\ ".as_bytes(),
        );
        // The text of a marked link is not looked at: it is the mark that
        // says where it goes.
        feed(
            &mut term,
            b"\x1b]8;;https://x.y/\x1b\\https://elsewhere.z\x1b]8;;\x1b\\\r\n",
        );
        feed(
            &mut term,
            b"\x1b]8;;file://host/etc/hosts\x1b\\hosts\x1b]8;;\x1b\\\r\n",
        );
        assert_eq!(
            screen_links(&term),
            [
                link("示例", "https://example.com/real"),
                link("https://elsewhere.z", "https://x.y/"),
            ]
        );
    }

    #[test]
    fn notifications_and_the_bell_reach_the_ui() {
        let (mut term, _, ui_events) = test_term_with_channels(40, 4);
        // The parser thread scans what it feeds the terminal.
        let output = "构建中\r\n\x1b]777;notify;构建;完成\x07ok?\x07".as_bytes();
        let mut scanner = NoticeScanner::default();
        let found = scanner.scan(output);
        feed(&mut term, output);
        assert_eq!(
            found,
            [ProgramNotice {
                title: Some("构建".into()),
                body: "完成".into()
            }]
        );
        let bells = ui_events
            .try_iter()
            .filter(|event| matches!(event.kind, TerminalUiEventKind::Bell))
            .count();
        assert_eq!(bells, 1, "the BEL ending the OSC does not ring");
        assert_eq!(cursor_line_text(&term), "ok?");
        // An empty cursor line gives the nearest line above with text.
        feed(&mut term, b"\r\n\r\n");
        assert_eq!(cursor_line_text(&term), "ok?");
    }

    #[test]
    fn programs_may_copy_to_the_clipboard_but_not_read_it() {
        let (mut term, commands, ui_events) = test_term_with_channels(20, 2);
        feed(&mut term, b"\x1b]52;c;aGVsbG8=\x07");
        let copied: Vec<_> = ui_events
            .try_iter()
            .filter_map(|event| match event.kind {
                TerminalUiEventKind::ClipboardStore(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(copied, ["hello"]);
        // The primary selection is left alone, and asking for the clipboard
        // gets no answer.
        feed(&mut term, b"\x1b]52;p;aGVsbG8=\x07\x1b]52;c;?\x07");
        assert!(
            ui_events
                .try_iter()
                .all(|event| !matches!(event.kind, TerminalUiEventKind::ClipboardStore(_)))
        );
        assert!(commands.try_iter().next().is_none());
    }

    fn feed(term: &mut AlacrittyTerm, bytes: &[u8]) {
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(term, bytes);
    }

    fn line_text(term: &AlacrittyTerm, line: i32) -> String {
        term.grid()[Line(line)]
            .into_iter()
            .map(|cell| cell.c)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    fn position(search: &TerminalSearch) -> (Option<usize>, usize) {
        let position = search.position().unwrap();
        (position.current(), position.total())
    }

    #[test]
    fn find_reaches_into_the_scrollback_and_wraps() {
        let mut term = test_term(10, 3);
        feed(&mut term, b"err 1\r\nok\r\nerr 2\r\nok\r\nok\r\nerr 3");
        assert!(term.history_size() > 0);
        let mut search = TerminalSearch::new();

        search.set_query("err", &mut term);
        assert_eq!(position(&search), (Some(3), 3));

        search.step(SearchDirection::Up, &mut term);
        assert_eq!(position(&search), (Some(2), 3));
        search.step(SearchDirection::Up, &mut term);
        assert_eq!(position(&search), (Some(1), 3));
        // The oldest match is in the scrollback; the view scrolls up to it.
        assert!(term.grid().display_offset() > 0);
        let (_, focused) = search.visible(&term);
        assert_eq!(line_text(&term, focused.unwrap().start().line.0), "err 1");

        search.step(SearchDirection::Up, &mut term);
        assert_eq!(position(&search), (Some(3), 3));
        search.step(SearchDirection::Down, &mut term);
        assert_eq!(position(&search), (Some(1), 3));
    }

    #[test]
    fn find_starts_at_the_first_match_on_screen() {
        let mut term = test_term(10, 3);
        feed(&mut term, b"err 1\r\nok\r\nok\r\nerr 2\r\nerr 3");
        let mut search = TerminalSearch::new();
        search.set_query("err", &mut term);
        assert_eq!(position(&search), (Some(2), 3));
        assert_eq!(term.grid().display_offset(), 0);
    }

    #[test]
    fn find_is_literal_and_smart_case() {
        let mut term = test_term(20, 2);
        feed(&mut term, b"Error: err");
        let mut search = TerminalSearch::new();
        search.set_query("err", &mut term);
        assert_eq!(position(&search).1, 2);
        search.set_query("Err", &mut term);
        assert_eq!(position(&search).1, 1);
        search.set_query("e.r", &mut term);
        assert_eq!(position(&search).1, 0);
        assert_eq!(search.position().unwrap().label(), "无结果");
        search.set_query("", &mut term);
        assert!(search.position().is_none());
    }

    #[test]
    fn focused_match_follows_output_into_the_scrollback() {
        let mut term = test_term(10, 3);
        feed(&mut term, b"one\r\nmark\r\n");
        let mut search = TerminalSearch::new();
        search.set_query("mark", &mut term);
        feed(&mut term, b"two\r\nthree\r\nfour\r\n");

        let (_, focused) = search.visible(&term);
        let focused = focused.expect("the match is still in the buffer");
        assert!(focused.start().line.0 < 0);
        assert_eq!(line_text(&term, focused.start().line.0), "mark");
        assert_eq!(position(&search), (Some(1), 1));
    }

    #[test]
    fn find_highlights_both_cells_of_a_wide_match() {
        let mut term = test_term(12, 2);
        feed(&mut term, "a 日志".as_bytes());
        let mut search = TerminalSearch::new();
        search.set_query("日志", &mut term);
        let (matches, focused) = search.visible(&term);
        let mut marker = MatchMarker::new(&matches, focused.as_ref());
        let marks: Vec<_> = (0..6)
            .map(|column| marker.mark(Point::new(Line(0), Column(column))))
            .collect();
        assert_eq!(marks[1], SearchMark::None);
        assert_eq!(marks[2], SearchMark::Focused);
        assert_eq!(marks[4], SearchMark::Focused);
    }

    #[test]
    fn clearing_keeps_only_the_prompt_line() {
        let mut term = test_term(30, 4);
        feed(&mut term, b"a\r\nb\r\nc\r\nd\r\ne\r\nroot@localhost:~# ls");
        assert!(term.history_size() > 0);

        assert!(clear_keeping_cursor_line(&mut term));

        assert_eq!(term.history_size(), 0);
        assert_eq!(line_text(&term, 0), "root@localhost:~# ls");
        assert!((1..4).all(|line| line_text(&term, line).is_empty()));
        assert_eq!(term.grid().cursor.point, Point::new(Line(0), Column(20)));
        // The shell keeps writing beside its prompt.
        feed(&mut term, b"\r\nfile");
        assert_eq!(line_text(&term, 1), "file");
    }

    #[test]
    fn clearing_keeps_a_wrapped_prompt_whole() {
        let mut term = test_term(10, 4);
        feed(&mut term, b"x\r\ny\r\n0123456789abc");
        assert!(clear_keeping_cursor_line(&mut term));
        assert_eq!(line_text(&term, 0), "0123456789");
        assert_eq!(line_text(&term, 1), "abc");
        assert_eq!(term.grid().cursor.point, Point::new(Line(1), Column(3)));
    }

    #[test]
    fn clearing_leaves_a_full_screen_program_alone() {
        let mut term = test_term(10, 3);
        feed(&mut term, b"\x1b[?1049hvim");
        assert!(!clear_keeping_cursor_line(&mut term));
        assert_eq!(line_text(&term, 0), "vim");
    }

    #[test]
    fn sanitizes_terminal_titles() {
        assert_eq!(sanitize_title("hello\nworld"), Some("helloworld".into()));
        assert_eq!(sanitize_title("\n\t"), None);
    }

    #[test]
    fn terminal_size_implements_dimensions() {
        let size = TerminalSize::new(120, 40, 9, 18);
        assert_eq!(size.columns(), 120);
        assert_eq!(size.screen_lines(), 40);
    }

    #[test]
    fn default_cursor_is_a_blinking_block() {
        let term = test_term(8, 2);
        assert_eq!(term.cursor_style().shape, CursorShape::Block);
        assert!(term.cursor_style().blinking);
    }

    #[test]
    fn cursor_preferences_apply_and_programs_can_restore_the_default() {
        use super::super::TerminalCursorStyle;

        let mut term = test_term(8, 2);
        for (style, shape) in [
            (TerminalCursorStyle::Block, CursorShape::Block),
            (TerminalCursorStyle::Underline, CursorShape::Underline),
            (TerminalCursorStyle::Beam, CursorShape::Beam),
        ] {
            for blinking in [false, true] {
                let interaction = TerminalInteraction {
                    cursor_style: style,
                    cursor_blinking: blinking,
                    ..TerminalInteraction::default()
                };
                term.set_options(terminal_config(interaction));
                assert_eq!(term.cursor_style(), CursorStyle { shape, blinking });
                // A program can request a steady block, then return to the
                // user's preference with DECSCUSR 0.
                feed(&mut term, b"\x1b[2 q");
                assert_eq!(term.cursor_style().shape, CursorShape::Block);
                assert!(!term.cursor_style().blinking);
                feed(&mut term, b"\x1b[0 q");
                assert_eq!(term.cursor_style(), CursorStyle { shape, blinking });
            }
        }
    }

    #[test]
    fn parses_ansi_color_wide_characters_and_alternate_screen() {
        let mut term = test_term(12, 3);
        feed(&mut term, b"\x1b[31mA\x1b[0m");
        assert_eq!(
            term.grid()[Line(0)][Column(0)].fg,
            Color::Named(NamedColor::Red)
        );

        feed(&mut term, "你".as_bytes());
        assert!(
            term.grid()[Line(0)][Column(1)]
                .flags
                .contains(Flags::WIDE_CHAR)
        );
        assert!(
            term.grid()[Line(0)][Column(2)]
                .flags
                .contains(Flags::WIDE_CHAR_SPACER)
        );

        feed(&mut term, b"\x1b[?1049hB");
        assert!(term.mode().contains(TermMode::ALT_SCREEN));
        assert!((0..12).any(|column| term.grid()[Line(0)][Column(column)].c == 'B'));
        feed(&mut term, b"\x1b[?1049l");
        assert!(!term.mode().contains(TermMode::ALT_SCREEN));
        assert_eq!(term.grid()[Line(0)][Column(0)].c, 'A');
    }

    #[test]
    fn caps_scrollback_at_ten_thousand_lines() {
        let mut term = test_term(4, 2);
        feed(&mut term, "x\r\n".repeat(10_050).as_bytes());
        assert_eq!(
            term.grid().total_lines() - term.grid().screen_lines(),
            10_000
        );
    }

    #[test]
    fn returns_selected_text() {
        let mut term = test_term(8, 2);
        feed(&mut term, b"hello");
        term.selection = Some(Selection::new(
            SelectionType::Simple,
            Point::new(Line(0), Column(1)),
            Side::Left,
        ));
        term.selection
            .as_mut()
            .unwrap()
            .update(Point::new(Line(0), Column(3)), Side::Right);
        assert_eq!(term.selection_to_string().as_deref(), Some("ell"));
    }

    #[test]
    fn select_all_takes_the_scrollback_without_the_blank_lines_around_the_text() {
        let mut term = test_term(10, 3);
        select_all(&mut term);
        assert_eq!(term.selection, None);

        // Two blank lines scroll off the top first; the cursor ends on a
        // blank line below the text.
        feed(&mut term, b"\r\n\r\none\r\n  two  \r\nthree\r\nfour\r\n");
        select_all(&mut term);
        assert_eq!(
            term.selection_to_string().as_deref(),
            Some("one\n  two\nthree\nfour")
        );
    }

    #[test]
    fn supports_reverse_word_line_and_empty_selections() {
        let mut term = test_term(20, 2);
        feed(&mut term, b"alpha.txt beta");

        term.selection = Some(Selection::new(
            SelectionType::Simple,
            Point::new(Line(0), Column(4)),
            Side::Right,
        ));
        term.selection
            .as_mut()
            .unwrap()
            .update(Point::new(Line(0), Column(1)), Side::Left);
        assert_eq!(term.selection_to_string().as_deref(), Some("lpha"));

        term.selection = Some(Selection::new(
            SelectionType::Semantic,
            Point::new(Line(0), Column(2)),
            Side::Left,
        ));
        assert_eq!(term.selection_to_string().as_deref(), Some("alpha.txt"));

        term.selection = Some(Selection::new(
            SelectionType::Lines,
            Point::new(Line(0), Column(7)),
            Side::Left,
        ));
        assert_eq!(
            term.selection_to_string().as_deref(),
            Some("alpha.txt beta\n")
        );

        term.selection = Some(Selection::new(
            SelectionType::Simple,
            Point::new(Line(0), Column(0)),
            Side::Left,
        ));
        assert_eq!(term.selection_to_string(), None);
    }

    #[test]
    fn a_block_selection_copies_the_same_columns_of_each_line() {
        let mut term = test_term(12, 3);
        feed(&mut term, b"ID   NAME\r\n7f2  web\r\n3a9  db");
        term.selection = Some(Selection::new(
            SelectionType::Block,
            Point::new(Line(0), Column(5)),
            Side::Left,
        ));
        term.selection
            .as_mut()
            .unwrap()
            .update(Point::new(Line(2), Column(7)), Side::Right);
        // A line shorter than the block brings no trailing blanks.
        assert_eq!(term.selection_to_string().as_deref(), Some("NAM\nweb\ndb"));
    }

    #[test]
    fn selected_text_preserves_cjk_and_joins_soft_wrapped_lines() {
        let mut term = test_term(4, 2);
        feed(&mut term, "ab你cd".as_bytes());
        term.selection = Some(Selection::new(
            SelectionType::Simple,
            Point::new(Line(0), Column(1)),
            Side::Left,
        ));
        term.selection
            .as_mut()
            .unwrap()
            .update(Point::new(Line(1), Column(1)), Side::Right);
        assert_eq!(term.selection_to_string().as_deref(), Some("b你cd"));
    }

    #[test]
    fn wide_character_selection_highlights_both_grid_cells() {
        let cell = |flags, selected| TerminalCell {
            character: " ".into(),
            foreground: Color::Named(NamedColor::Foreground),
            background: Color::Named(NamedColor::Background),
            flags,
            selected,
            search: if selected {
                SearchMark::Match
            } else {
                SearchMark::None
            },
            link: None,
            highlight: None,
        };
        let mut cells = vec![
            cell(Flags::WIDE_CHAR, true),
            cell(Flags::WIDE_CHAR_SPACER, false),
            cell(Flags::empty(), false),
            cell(Flags::WIDE_CHAR, false),
            cell(Flags::WIDE_CHAR_SPACER, true),
            cell(Flags::empty(), false),
        ];

        normalize_wide_character_selection(&mut cells, 3);

        assert!(cells[0].selected);
        assert!(cells[1].selected);
        assert!(!cells[2].selected);
        assert!(cells[3].selected);
        assert!(cells[4].selected);
        assert!(!cells[5].selected);
        assert_eq!(cells[1].search, SearchMark::Match);
        assert_eq!(cells[3].search, SearchMark::Match);
        assert_eq!(cells[2].search, SearchMark::None);
    }

    #[test]
    fn the_scrollbar_counts_lines_from_the_top_of_the_history() {
        let mut term = test_term(8, 2);
        feed(&mut term, "1\r\n2\r\n3\r\n4\r\n5".as_bytes());
        assert_eq!(term.grid().history_size(), 3);

        scroll_to(&mut term, 0);
        assert_eq!(term.grid().display_offset(), 3);
        scroll_to(&mut term, 2);
        assert_eq!(term.grid().display_offset(), 1);
        // Past the bottom is the bottom.
        scroll_to(&mut term, 10);
        assert_eq!(term.grid().display_offset(), 0);
    }

    #[test]
    fn user_input_returns_to_bottom_and_clears_selection() {
        let mut term = test_term(8, 2);
        feed(&mut term, "one\r\ntwo\r\nthree\r\n".as_bytes());
        term.scroll_display(Scroll::Delta(2));
        term.selection = Some(Selection::new(
            SelectionType::Semantic,
            Point::new(Line(-1), Column(1)),
            Side::Left,
        ));
        assert!(term.grid().display_offset() > 0);
        assert!(term.selection.is_some());

        prepare_term_for_user_input(&mut term);

        assert_eq!(term.grid().display_offset(), 0);
        assert!(term.selection.is_none());
    }

    #[test]
    fn bracketed_paste_filters_escape_and_normalizes_newlines() {
        assert_eq!(
            encode_paste("a\r\nb\x1bc", TermMode::BRACKETED_PASTE),
            b"\x1b[200~a\nbc\x1b[201~"
        );
        assert_eq!(encode_paste("a\rb", TermMode::default()), b"a\nb");
    }

    #[test]
    fn a_command_takes_the_place_of_the_input_line_and_runs_on_enter() {
        assert_eq!(
            encode_command("ls -l", false, true, TermMode::BRACKETED_PASTE),
            Ok(b"\x05\x15\x1b[200~ls -l\x1b[201~".to_vec())
        );
        assert_eq!(
            encode_command("ls -l", true, true, TermMode::default()),
            Ok(b"\x05\x15ls -l\r".to_vec())
        );
        // Not replacing, only the command.
        assert_eq!(
            encode_command("dir", true, false, TermMode::default()),
            Ok(b"dir\r".to_vec())
        );
        // Several lines wait on the line only in a bracketed paste.
        let lines = "for f in *\ndo echo $f\ndone";
        assert!(encode_command(lines, false, true, TermMode::BRACKETED_PASTE).is_ok());
        assert!(encode_command(lines, false, true, TermMode::default()).is_err());
        assert!(encode_command(lines, true, true, TermMode::default()).is_ok());
        // vim and less have the keys to themselves.
        assert!(encode_command("ls", true, true, TermMode::ALT_SCREEN).is_err());
    }

    /// Sends its events, then stays quiet until shut down, as a shell does
    /// when nothing is typed.
    struct ScriptedTransport(Vec<TerminalTransportEvent>);

    impl super::super::TerminalTransport for ScriptedTransport {
        fn run(
            self: Box<Self>,
            _: TerminalSize,
            commands: mpsc::Receiver<TerminalTransportCommand>,
            events: async_channel::Sender<TerminalTransportEvent>,
        ) -> anyhow::Result<()> {
            for event in self.0 {
                events.send_blocking(event)?;
            }
            while let Ok(command) = commands.recv() {
                if matches!(command, TerminalTransportCommand::Shutdown) {
                    break;
                }
            }
            Ok(())
        }
    }

    /// A terminal whose transport plays `script`.
    fn run_script(script: Vec<TerminalTransportEvent>) -> TerminalRuntime {
        run_script_recording(script, Arc::default())
    }

    /// The same, recorded into `recording` from the start.
    fn run_script_recording(
        script: Vec<TerminalTransportEvent>,
        recording: RecordingLines,
    ) -> TerminalRuntime {
        let (ui_events, _) = mpsc::channel();
        TerminalRuntime::start(
            1,
            TerminalSize::new(40, 4, 8, 16),
            Launch::typing_nothing(Box::new(ScriptedTransport(script))),
            ui_events,
            ParserShared {
                highlights: Arc::default(),
                theme: Arc::new(Mutex::new(TerminalTheme::default_for(
                    gpui_kit::component::ThemeMode::Light,
                ))),
                recording,
            },
            TerminalInteraction::default(),
        )
    }

    /// 录制当前终端 (issue #121) keeps the text the screen shows: no colors
    /// or controls, a line as a carriage return left it, a wrapped line
    /// whole, nothing of a full-screen program.
    #[test]
    fn a_recording_gets_the_lines_as_the_screen_shows_them() {
        let (lines, recorded) = mpsc::channel();
        let _runtime = run_script_recording(
            vec![
                TerminalTransportEvent::Started,
                TerminalTransportEvent::Output(
                    "\x1b[01;32mroot@web1\x1b[00m:~# ls\r\nalpha.txt  会议纪要.md\r\n"
                        .as_bytes()
                        .to_vec(),
                ),
                TerminalTransportEvent::Output(b"10%\r100% done\r\n".to_vec()),
                TerminalTransportEvent::Output(format!("{}\r\n", "x".repeat(50)).into_bytes()),
                TerminalTransportEvent::Output(
                    b"\x1b[?1049hvim's screen\r\n~\r\n\x1b[?1049lroot@web1:~# ".to_vec(),
                ),
            ],
            Arc::new(Mutex::new(Some(lines))),
        );
        let mut got = Vec::new();
        while got.len() < 4 {
            match recorded.recv_timeout(Duration::from_secs(2)) {
                Ok(Recorded::Lines(lines)) => got.extend(lines),
                Ok(Recorded::End(_)) => panic!("only the engine ends it"),
                Err(error) => panic!("{error}: {got:?}"),
            }
        }
        assert_eq!(
            got,
            [
                "root@web1:~# ls".to_string(),
                "alpha.txt  会议纪要.md".into(),
                "100% done".into(),
                "x".repeat(50),
            ]
        );
        // The prompt has no line feed yet, and vim's lines never go in.
        assert!(recorded.recv_timeout(Duration::from_millis(200)).is_err());
    }

    /// The screen's text once it holds `text`, or what it holds after two
    /// seconds of waiting.
    fn screen_once_it_shows(runtime: &TerminalRuntime, text: &str) -> String {
        let started = Instant::now();
        loop {
            let term = runtime.term.lock();
            let screen = (0..4)
                .map(|line| {
                    term.grid()[Line(line)]
                        .into_iter()
                        .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                        .map(|cell| cell.c)
                        .collect::<String>()
                        .trim_end()
                        .to_owned()
                })
                .collect::<Vec<_>>()
                .join("\n");
            drop(term);
            if screen.contains(text) || started.elapsed() > Duration::from_secs(2) {
                return screen;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_update_left_open_is_drawn_once_its_time_is_up() {
        // `printf '\e[?2026h'`, or a program killed between beginning a
        // frame and ending it: nothing ends the update.
        let started = Instant::now();
        let runtime = run_script(vec![
            TerminalTransportEvent::Started,
            TerminalTransportEvent::Output(b"before \x1b[?2026hframe".to_vec()),
        ]);
        assert!(screen_once_it_shows(&runtime, "before frame").contains("before frame"));
        // Held back meanwhile, as the update asked.
        assert!(started.elapsed() >= Duration::from_millis(150));
    }

    /// Issue #212: the server's banner, Tailscale's sign-in link, is shown
    /// before the shell, below what a reconnected terminal kept.
    #[test]
    fn the_servers_banner_is_drawn_before_the_shell() {
        let banner = |text: &str| {
            TerminalTransportEvent::Log(crate::connection::LogEntry {
                at: std::time::SystemTime::UNIX_EPOCH,
                jump_host: None,
                event: LogEvent::Banner(text.into()),
            })
        };
        let runtime = run_script(vec![
            TerminalTransportEvent::Replay(b"$ exit".to_vec()),
            banner("# An additional check.\n# Visit: https://x.test/a"),
            TerminalTransportEvent::Started,
            TerminalTransportEvent::Output(b"$ ".to_vec()),
        ]);
        let screen = screen_once_it_shows(&runtime, "a\n$");
        assert!(
            screen.starts_with("$ exit\n# An additional check.\n# Visit: https://x.test/a\n$"),
            "{screen}"
        );
    }

    #[test]
    fn what_a_terminal_kept_is_drawn_above_its_shell() {
        let runtime = run_script(vec![
            TerminalTransportEvent::Replay(b"$ ls\r\nsrc\r\n".to_vec()),
            TerminalTransportEvent::Started,
            TerminalTransportEvent::Output(b"$ ".to_vec()),
        ]);
        let screen = screen_once_it_shows(&runtime, "src\n$");
        assert!(screen.starts_with("$ ls\nsrc\n$"), "{screen}");
    }

    /// What a terminal connected again in its tab showed (issue #162) is
    /// on its new screen from the start, the new shell below it.
    #[test]
    fn what_a_reconnected_terminal_showed_is_there_from_the_start() {
        let (ui_events, _) = mpsc::channel();
        let script = vec![
            TerminalTransportEvent::Started,
            TerminalTransportEvent::Output(b"new$ ".to_vec()),
        ];
        let runtime = TerminalRuntime::start(
            2,
            TerminalSize::new(40, 4, 8, 16),
            Launch::typing_nothing(Box::new(ScriptedTransport(script)))
                .showing_first(Some(b"old$ ls\r\nsrc\r\n".to_vec())),
            ui_events,
            ParserShared {
                highlights: Arc::default(),
                theme: Arc::new(Mutex::new(TerminalTheme::default_for(
                    gpui_kit::component::ThemeMode::Light,
                ))),
                recording: Arc::default(),
            },
            TerminalInteraction::default(),
        );
        assert_eq!(line_text(&runtime.term.lock(), 1), "src");
        let screen = screen_once_it_shows(&runtime, "new$");
        assert!(screen.starts_with("old$ ls\nsrc\nnew$"), "{screen}");
    }

    #[test]
    fn an_update_ended_in_time_is_drawn_whole() {
        let runtime = run_script(vec![
            TerminalTransportEvent::Output(b"\x1b[?2026hone ".to_vec()),
            TerminalTransportEvent::Output(b"two\x1b[?2026l".to_vec()),
        ]);
        assert!(screen_once_it_shows(&runtime, "one two").contains("one two"));
    }

    #[test]
    fn a_program_that_ends_mid_frame_still_shows_the_frame_and_its_exit() {
        let runtime = run_script(vec![
            TerminalTransportEvent::Output(b"\x1b[?2026hframe".to_vec()),
            TerminalTransportEvent::Exited {
                code: 137,
                signal: None,
            },
        ]);
        let screen = screen_once_it_shows(&runtime, "退出码 137");
        assert!(screen.contains("frame"), "{screen}");
        assert!(screen.contains("[进程已退出，退出码 137]"), "{screen}");
    }

    #[test]
    fn output_that_never_pauses_does_not_hold_an_update_open() {
        let mut term = test_term(40, 4);
        let mut processor: Processor = Processor::new();
        processor.advance(&mut term, b"\x1b[?2026hframe");
        assert!(!end_overdue_sync(&mut processor, &mut term));
        assert_eq!(line_text(&term, 0), "");
        thread::sleep(Duration::from_millis(160));
        assert!(end_overdue_sync(&mut processor, &mut term));
        assert_eq!(line_text(&term, 0), "frame");
        // Done with, the next output is drawn as it comes.
        processor.advance(&mut term, b" more");
        assert_eq!(line_text(&term, 0), "frame more");
    }

    /// A transport the test speaks through: what it sends comes out as
    /// the transport's events, and the commands it gets go back to it.
    struct PipedTransport {
        events: mpsc::Receiver<TerminalTransportEvent>,
        commands: mpsc::Sender<TerminalTransportCommand>,
    }

    impl super::super::TerminalTransport for PipedTransport {
        fn run(
            self: Box<Self>,
            _: TerminalSize,
            commands: mpsc::Receiver<TerminalTransportCommand>,
            events: async_channel::Sender<TerminalTransportEvent>,
        ) -> anyhow::Result<()> {
            let incoming = self.events;
            thread::spawn(move || {
                while let Ok(event) = incoming.recv() {
                    if events.send_blocking(event).is_err() {
                        break;
                    }
                }
            });
            while let Ok(command) = commands.recv() {
                let shutdown = matches!(command, TerminalTransportCommand::Shutdown);
                let _ = self.commands.send(command);
                if shutdown {
                    break;
                }
            }
            Ok(())
        }
    }

    /// A terminal 60 by 6 on a [`PipedTransport`]: the runtime, what the
    /// test sends as the transport, the commands the transport gets, and
    /// what the parser thread tells the UI.
    fn piped() -> (
        TerminalRuntime,
        mpsc::Sender<TerminalTransportEvent>,
        mpsc::Receiver<TerminalTransportCommand>,
        mpsc::Receiver<TerminalUiEvent>,
    ) {
        piped_typing(&[])
    }

    /// [`piped`], for a connection that types `lines` once logged in.
    fn piped_typing(
        lines: &[String],
    ) -> (
        TerminalRuntime,
        mpsc::Sender<TerminalTransportEvent>,
        mpsc::Receiver<TerminalTransportCommand>,
        mpsc::Receiver<TerminalUiEvent>,
    ) {
        piped_with(lines, Charset::Utf8, None)
    }

    /// [`piped`], typing `lines` once logged in and `idle` while idle, the
    /// terminal in `charset`.
    fn piped_with(
        lines: &[String],
        charset: Charset,
        idle: Option<&crate::terminal::IdleInput>,
    ) -> (
        TerminalRuntime,
        mpsc::Sender<TerminalTransportEvent>,
        mpsc::Receiver<TerminalTransportCommand>,
        mpsc::Receiver<TerminalUiEvent>,
    ) {
        let (events, events_in) = mpsc::channel();
        let (commands_out, commands) = mpsc::channel();
        let (ui_events, ui) = mpsc::channel();
        let runtime = TerminalRuntime::start(
            1,
            TerminalSize::new(60, 6, 8, 16),
            Launch {
                transport: Box::new(PipedTransport {
                    events: events_in,
                    commands: commands_out,
                }),
                login: LoginTyping::new(lines),
                idle: IdleTyping::new(idle),
                charset,
                replay: None,
            },
            ui_events,
            ParserShared {
                highlights: Arc::default(),
                theme: Arc::new(Mutex::new(TerminalTheme::default_for(
                    gpui_kit::component::ThemeMode::Light,
                ))),
                recording: Arc::default(),
            },
            TerminalInteraction::default(),
        );
        events.send(TerminalTransportEvent::Started).unwrap();
        (runtime, events, commands, ui)
    }

    fn screen_text(runtime: &TerminalRuntime) -> String {
        let term = runtime.term.lock();
        (0..term.screen_lines() as i32)
            .map(|line| {
                term.grid()[Line(line)]
                    .into_iter()
                    .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                    .map(|cell| cell.c)
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Wait for `done` to hold, two seconds at most.
    fn eventually(mut done: impl FnMut() -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// The next command the transport got that is not a resize, if one
    /// comes soon.
    fn next_command(
        commands: &mpsc::Receiver<TerminalTransportCommand>,
    ) -> Option<TerminalTransportCommand> {
        loop {
            match commands.recv_timeout(Duration::from_millis(300)) {
                Ok(TerminalTransportCommand::Resize(_)) => {}
                Ok(command) => return Some(command),
                Err(_) => return None,
            }
        }
    }

    /// What the transport is told to write next, two seconds at most.
    fn next_write(commands: &mpsc::Receiver<TerminalTransportCommand>) -> Option<Vec<u8>> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            if let Ok(TerminalTransportCommand::Write(bytes)) =
                commands.recv_timeout(Duration::from_millis(50))
            {
                return Some(bytes);
            }
        }
        None
    }

    /// 编码格式 (issue #117): a host in GBK shows its Chinese, and what is
    /// typed, the login commands with it, goes to it in GBK.
    #[test]
    fn a_terminal_in_gbk_reads_and_types_gbk() {
        let lines = ["cd 目录".to_string()];
        let (runtime, events, commands, _ui) = piped_with(&lines, Charset::Gbk, None);
        // 欢迎 and 中文, the second split between two reads.
        events
            .send(TerminalTransportEvent::Output(
                b"\xbb\xb6\xd3\xad\r\n\xd6\xd0\xce".to_vec(),
            ))
            .unwrap();
        events
            .send(TerminalTransportEvent::Output(b"\xc4 $ ".to_vec()))
            .unwrap();
        assert!(
            eventually(|| screen_text(&runtime).starts_with("欢迎\n中文 $")),
            "{}",
            screen_text(&runtime)
        );
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b"cd \xc4\xbf\xc2\xbc\r".as_slice())
        );
        runtime.write("ls 中文\r".as_bytes().to_vec());
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b"ls \xd6\xd0\xce\xc4\r".as_slice())
        );
    }

    #[test]
    fn login_commands_are_typed_a_line_at_a_time_once_the_output_pauses() {
        let lines = ["cd /srv".to_string(), "ls".to_string()];
        let (_runtime, events, commands, _ui) = piped_typing(&lines);
        let motd = Instant::now();
        events
            .send(TerminalTransportEvent::Output(b"Welcome\r\n$ ".to_vec()))
            .unwrap();
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b"cd /srv\r".as_slice())
        );
        assert!(motd.elapsed() >= QUIET, "{:?}", motd.elapsed());
        // The next waits for the echo, and what the line printed, to pause.
        let echo = Instant::now();
        events
            .send(TerminalTransportEvent::Output(b"cd /srv\r\n$ ".to_vec()))
            .unwrap();
        assert_eq!(next_write(&commands).as_deref(), Some(b"ls\r".as_slice()));
        assert!(echo.elapsed() >= QUIET, "{:?}", echo.elapsed());
        assert_eq!(next_write(&commands), None);
    }

    /// 空闲保活 (issue #128): the prompt gets its command every so long,
    /// vim's screen does not, and a transfer is left alone.
    #[test]
    fn an_idle_terminal_types_at_its_prompt_and_not_into_a_program() {
        let every = Duration::from_millis(300);
        let idle = crate::terminal::IdleInput {
            after: every,
            send: crate::host::IdleSend::Command(" uptime".into()),
            backspace: crate::host::Backspace::Delete,
        };
        let started = Instant::now();
        let (runtime, events, commands, _ui) = piped_with(&[], Charset::Utf8, Some(&idle));
        let output = |bytes: &[u8]| {
            events
                .send(TerminalTransportEvent::Output(bytes.to_vec()))
                .unwrap()
        };
        output(b"$ ");
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b" uptime\r".as_slice())
        );
        assert!(started.elapsed() >= every, "{:?}", started.elapsed());
        // And again, without anything typed.
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b" uptime\r".as_slice())
        );
        // A full-screen program that takes pastes: an empty one.
        output(b"\x1b[?1049h\x1b[?2004h$ ");
        assert!(eventually(|| {
            runtime.term.lock().mode().contains(TermMode::ALT_SCREEN)
        }));
        while commands.try_recv().is_ok() {}
        assert_eq!(
            next_write(&commands).as_deref(),
            Some(b"\x1b[200~\x1b[201~".as_slice())
        );
        // The connection lost, nothing.
        events
            .send(TerminalTransportEvent::Lost("gone".into()))
            .unwrap();
        assert!(eventually(|| screen_text(&runtime).contains("gone")));
        while commands.try_recv().is_ok() {}
        thread::sleep(every * 2);
        assert!(commands.try_recv().is_err());
    }

    const SZ_STARTS: &[u8] = b"rz\r**\x18B00000000000000\r\x8a\x11";

    #[test]
    fn sz_asks_for_a_folder_and_keeps_the_keys_but_ctrl_c() {
        let (runtime, events, commands, ui) = piped();
        events
            .send(TerminalTransportEvent::Output(
                [b"$ sz notes.txt\r\n".as_slice(), SZ_STARTS].concat(),
            ))
            .unwrap();
        let asked = ui
            .iter()
            .find(|event| matches!(event.kind, TerminalUiEventKind::ZmodemAsk(_)));
        assert!(matches!(
            asked.map(|event| event.kind),
            Some(TerminalUiEventKind::ZmodemAsk(TransferDirection::Download))
        ));
        assert!(runtime.transferring());
        // The header is not for the screen.
        assert_eq!(screen_text(&runtime).lines().next(), Some("$ sz notes.txt"));
        assert!(!screen_text(&runtime).contains("B00"));

        // Keys go nowhere meanwhile; Ctrl+C cancels.
        runtime.write(b"ls".to_vec());
        runtime.write(b"\x03".to_vec());
        match next_command(&commands) {
            Some(TerminalTransportCommand::WriteData(bytes)) => {
                assert!(bytes.starts_with(&[0x18; 10]));
            }
            other => panic!("expected the cancel, got {other:?}"),
        }
        assert!(eventually(|| screen_text(&runtime).contains("已取消")));
        assert!(eventually(|| !runtime.transferring()));
        runtime.write(b"ls".to_vec());
        assert!(matches!(
            next_command(&commands),
            Some(TerminalTransportCommand::Write(bytes)) if bytes == b"ls"
        ));
    }

    #[test]
    fn a_folder_chosen_starts_the_download_and_a_lost_connection_ends_it() {
        let folder = tempfile::tempdir().unwrap();
        let (runtime, events, commands, ui) = piped();
        events
            .send(TerminalTransportEvent::Output(SZ_STARTS.to_vec()))
            .unwrap();
        assert!(ui.iter().any(|event| matches!(
            event.kind,
            TerminalUiEventKind::ZmodemAsk(TransferDirection::Download)
        )));
        runtime
            .zmodem
            .try_send(ZmodemControl::Reply(ZmodemReply::Folder(
                folder.path().to_path_buf(),
            )))
            .unwrap();
        match next_command(&commands) {
            // ZRINIT: ready to receive.
            Some(TerminalTransportCommand::WriteData(bytes)) => {
                assert!(bytes.starts_with(b"**\x18B01"));
            }
            other => panic!("expected ZRINIT, got {other:?}"),
        }
        assert!(eventually(
            || screen_text(&runtime).contains("正在用 ZMODEM 下载到")
        ));

        events
            .send(TerminalTransportEvent::Failed("断了".into()))
            .unwrap();
        assert!(eventually(
            || screen_text(&runtime).contains("传输中断：连接已断开")
        ));
        assert!(eventually(|| !runtime.transferring()));
    }

    /// A connection lost under the shell says why, where an exit code
    /// would go (issue #140).
    #[test]
    fn a_lost_connection_is_said_with_its_reason() {
        let (runtime, events, _commands, ui) = piped();
        events.send(TerminalTransportEvent::Started).unwrap();
        events
            .send(TerminalTransportEvent::Lost("连接被重置".into()))
            .unwrap();
        assert!(ui.iter().any(|event| matches!(
            &event.kind,
            TerminalUiEventKind::Failed(reason) if reason == "连接被重置"
        )));
        assert!(eventually(
            || screen_text(&runtime).contains("连接已断开：连接被重置")
        ));
        assert!(!screen_text(&runtime).contains("退出码"));
    }

    #[test]
    fn waiting_stops_at_the_deadline_but_not_before_what_has_come() {
        // Something comes in the end, so a wait past the deadline fails the
        // test rather than hangs it.
        let (late, receiver) = async_channel::unbounded();
        let (control, controls) = async_channel::unbounded();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            let _ = late.send_blocking(0);
        });
        let soon = Instant::now() + Duration::from_millis(20);
        assert!(matches!(
            receive(&receiver, &controls, Some(soon)),
            Received::Overdue
        ));
        assert!(Instant::now() >= soon);

        let (sender, receiver) = async_channel::unbounded();
        sender.send_blocking(1).unwrap();
        let past = Instant::now();
        assert!(matches!(
            receive(&receiver, &controls, Some(past)),
            Received::Event(1)
        ));
        sender.send_blocking(2).unwrap();
        assert!(matches!(
            receive(&receiver, &controls, None),
            Received::Event(2)
        ));
        // What the UI thread tells a transfer comes between events.
        control.send_blocking('c').unwrap();
        assert!(matches!(
            receive(&receiver, &controls, None),
            Received::Control('c')
        ));
        drop(sender);
        assert!(matches!(
            receive(&receiver, &controls, None),
            Received::Closed
        ));
    }

    #[test]
    fn parser_ignores_prompts_on_alt_screen() {
        let (_runtime, events, _commands, ui) = piped();
        events.send(TerminalTransportEvent::Started).unwrap();
        events
            .send(TerminalTransportEvent::Output(
                b"\x1b[?1049h[root@alt-host ~]# ".to_vec(),
            ))
            .unwrap();
        // Give the parser thread a moment to process, then emit a main-screen prompt.
        events
            .send(TerminalTransportEvent::Output(
                b"\x1b[?1049l[root@main-host ~]# ".to_vec(),
            ))
            .unwrap();
        let mut saw_main = false;
        while let Ok(event) = ui.recv_timeout(Duration::from_secs(2)) {
            if let TerminalUiEventKind::PromptHostname(host) = event.kind {
                assert_ne!(host, "alt-host");
                if host == "main-host" {
                    saw_main = true;
                    break;
                }
            }
        }
        assert!(saw_main);
    }

    #[gpui_kit::test]
    fn engine_tracks_multi_hop_hostnames_and_clears_on_exit_and_reconnect(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use gpui_kit::AppContext as _;
        cx.update(gpui_kit::init);
        let factory: SharedTerminalTransportFactory = Arc::new(NeverStartsFactory);
        let engine = cx.new(|cx| TerminalEngine::new(factory, cx));
        let send =
            |engine: &mut TerminalEngine, kind: TerminalUiEventKind, cx: &mut gpui_kit::App| {
                let generation = engine.generation();
                engine.handle_event(TerminalUiEvent { generation, kind }, cx);
            };

        engine.update(cx, |engine, cx| {
            send(
                engine,
                TerminalUiEventKind::Directory(ReportedDirectory {
                    host: Some("host1".into()),
                    path: "/root".into(),
                }),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host1"));

            // SSH to host2 (prompt only)
            send(
                engine,
                TerminalUiEventKind::PromptHostname("host2".into()),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host2"));

            // SSH to host3 (OSC 0 title with FQDN)
            send(
                engine,
                TerminalUiEventKind::Title("deploy@host3.prod.internal:/app".into()),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host3.prod.internal"));

            // Short prompt on host3 must not clobber FQDN from OSC 0
            send(
                engine,
                TerminalUiEventKind::PromptHostname("host3".into()),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host3.prod.internal"));

            // Exit back to host2 (prompt for a different host wins)
            send(
                engine,
                TerminalUiEventKind::PromptHostname("host2".into()),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host2"));

            // Exit back to host1 (OSC 7)
            send(
                engine,
                TerminalUiEventKind::Directory(ReportedDirectory {
                    host: Some("host1".into()),
                    path: "/root".into(),
                }),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host1"));

            // Exit clears hostname
            send(
                engine,
                TerminalUiEventKind::Exited {
                    code: 0,
                    signal: None,
                },
                cx,
            );
            assert_eq!(engine.hostname(), None);

            // Reconnect clears hostname
            send(
                engine,
                TerminalUiEventKind::PromptHostname("host2".into()),
                cx,
            );
            assert_eq!(engine.hostname(), Some("host2"));
        });
        engine.update(cx, |engine, cx| {
            engine.start_again(false, cx);
            assert_eq!(engine.hostname(), None);
        });
    }

    struct NeverStartsFactory;

    impl super::super::TerminalTransportFactory for NeverStartsFactory {
        fn create(&self) -> Box<dyn super::super::TerminalTransport> {
            Box::new(ScriptedTransport(Vec::new()))
        }
    }
}
