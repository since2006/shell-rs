//! 终端: shared terminal emulation, transports and Dock panels.

mod background;
mod box_drawing;
mod broadcast;
mod charset;
mod directory;
mod directory_setup;
mod engine;
mod environment;
mod exec;
mod font;
mod held_keys;
mod highlight;
mod hostname;
mod idle;
mod input;
mod kept_output;
mod links;
mod local_pty;
mod local_shell;
mod local_terminal_panel;
mod login_commands;
mod model;
mod mouse;
mod notices;
mod plain_text;
mod recording;
mod run;
mod scrollbar;
mod search;
mod send;
mod terminal_panel;
mod terminal_view;
mod theme;
mod transport;
mod xmodem;
mod zmodem;

pub use background::{BackgroundImage, TerminalBackground};
pub(crate) use broadcast::BroadcastSelection;
pub use charset::in_charset;
pub use directory::ReportedDirectory;
pub use directory_setup::{
    FollowCheck, FollowSetup, check_command as directory_check_command,
    install_command as directory_install_command, installed as directory_installed,
    parse_check as parse_directory_check,
};
pub use engine::{TerminalCell, TerminalEngine, TerminalEvent, TerminalSnapshot, X11Trouble};
pub(crate) use environment::strip_launcher_vars;
pub use exec::{ExecTarget, Waited, exec_answer, exec_output, wait_for_command};
pub use font::{
    DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT, FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, TerminalFont,
    TerminalFontPreview, is_font_installed, monospace_font_families,
};
pub use highlight::{
    HighlightColor, HighlightRule, HighlightSet, PatternError, TerminalHighlights,
    are_former_examples, default_rules,
};
pub use idle::{IdleInput, keeping_alive};
pub use input::{TerminalInput, TerminalInputEvent, character_count};
pub use kept_output::KEPT_LINES;
pub use local_pty::LocalPtyTransportProvider;
pub use local_shell::{
    InstalledShell, LocalLaunch, LocalShell, ShellName, command_words, default_shell_name,
    installed_shells, quote_word, typed_paths,
};
pub use local_terminal_panel::{LocalTerminalPanel, LocalTerminalPanelEvent, SavedName};
pub use login_commands::typing_on_login;
pub use model::{
    ClickAction, LocalTerminalId, RemoteTerminalId, TerminalCursorStyle, TerminalInteraction,
    TerminalLifecycle, TerminalSize, TerminalStatus, X11Status,
};
pub use notices::TerminalNotice;
pub use plain_text::TerminalText;
pub use recording::{RecordingOutcome, recording_file_name};
pub use run::{
    BusyReason, RunContext, RunEvent, RunFailure, RunHandle, RunProgress, RunShell, RunTiming,
    TerminalRun,
};
pub use search::{SearchDirection, SearchMark, SearchPosition};
pub(crate) use terminal_panel::TerminalCopy;
pub use terminal_panel::{TerminalPanel, TerminalPanelEvent};
pub(crate) use terminal_view::terminal_key_bindings;
pub use terminal_view::{
    ComposePaneShown, TERMINAL_FIND_KEY_CONTEXT, TERMINAL_KEY_CONTEXT, TerminalMenuItems,
    TerminalView,
};
pub use theme::{TerminalColors, TerminalTheme};
pub(crate) use transport::send_event;
pub use transport::{
    BackgroundCommand, ChannelStream, ExecChannelRequest, ExecEnd, ExecLimits, ExecOutcome,
    ExecOutput, ExecRequest, ExecResult, FixedLocalTerminalTransportProvider,
    FixedRemoteTerminalTransportProvider, FixedSerialTerminalTransportProvider,
    FixedTelnetTerminalTransportProvider, HostTerminalTransports, KeptBytes,
    LocalTerminalTransportProvider, RemoteTerminalTransportProvider,
    SerialTerminalTransportProvider, SftpChannel, SftpChannelRequest,
    SharedLocalTerminalTransportProvider, SharedRemoteTerminalTransportProvider,
    SharedSerialTerminalTransportProvider, SharedTelnetTerminalTransportProvider,
    SharedTerminalTransportFactory, TelnetTerminalTransportProvider, TerminalChannels,
    TerminalTransport, TerminalTransportCommand, TerminalTransportEvent, TerminalTransportFactory,
};
pub use xmodem::ModemTransfer;
pub use zmodem::{TransferDirection, ZmodemReply};
