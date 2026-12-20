//! 空闲保活 (issue #128): a host's terminal types something by itself once
//! the user has typed nothing for a while. A bastion host (JumpServer) and
//! a shell's `TMOUT` end a session by what is typed; SSH's own keepalive
//! does not count there.
//!
//! Nobody is looking when it types, so Enter, a NUL and a command go only
//! to an empty prompt. A command typed halfway is not run, a question
//! (`[Y/n]`, a password) is not answered, and nothing is pressed in vim:
//! there goes something that counts as typing and leaves nothing behind
//! ([`IdleTyping::quiet`]). Measured on bash 3.2, 4.2 and 5.2 and zsh 5.9:
//! zsh's `TMOUT` starts again at any byte, bash's only at Enter.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;

use super::{SharedTerminalTransportFactory, TerminalTransport, TerminalTransportFactory};
use crate::host::{Backspace, IdleKeepalive, IdleSend};

/// An empty paste: shells, vim and tmux take it and do nothing. Only for a
/// program that asked for pastes to be marked; another reads it as keys.
const EMPTY_PASTE: &[u8] = b"\x1b[200~\x1b[201~";

/// `factory`'s connections, each typing as `keepalive` says while idle, in
/// a terminal whose Backspace sends `backspace`.
pub fn keeping_alive(
    factory: SharedTerminalTransportFactory,
    keepalive: Option<IdleKeepalive>,
    backspace: Backspace,
) -> SharedTerminalTransportFactory {
    match keepalive {
        None => factory,
        Some(keepalive) => Arc::new(KeepingAlive {
            factory,
            input: IdleInput {
                after: Duration::from_secs(u64::from(keepalive.minutes) * 60),
                send: keepalive.send,
                backspace,
            },
        }),
    }
}

struct KeepingAlive {
    factory: SharedTerminalTransportFactory,
    input: IdleInput,
}

impl TerminalTransportFactory for KeepingAlive {
    fn create(&self) -> Box<dyn TerminalTransport> {
        self.factory.create()
    }

    fn login_commands(&self) -> &[String] {
        self.factory.login_commands()
    }

    fn charset(&self) -> crate::host::Charset {
        self.factory.charset()
    }

    fn idle_input(&self) -> Option<&IdleInput> {
        Some(&self.input)
    }
}

/// What a connection types while idle, and after how long.
#[derive(Clone, Debug)]
pub struct IdleInput {
    pub(super) after: Duration,
    pub(super) send: IdleSend,
    pub(super) backspace: Backspace,
}

/// What the user typed last, as far as it tells whether the shell's line is
/// empty. Only how much, never what: it may be a password.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Typed {
    /// When, whatever it was.
    last: Option<Instant>,
    /// Characters since the last Enter.
    characters: usize,
    /// How many more Enters until `characters` can be relied on. History,
    /// completion and moving in the line put there what was not typed, and
    /// the Enter after them may only have picked something (fzf, zsh's
    /// menu), so two.
    doubt: u8,
}

/// Shared between the terminal, whose input it sees, and its parser thread.
#[derive(Clone, Default)]
pub(super) struct SharedTyped(Arc<Mutex<Typed>>);

impl SharedTyped {
    pub fn get(&self) -> Typed {
        *self.lock()
    }

    /// The user typed `bytes`, with `full_screen` into a full-screen
    /// program: the shell's line stays as it was.
    pub fn note(&self, bytes: &[u8], full_screen: bool, now: Instant) {
        let mut typed = self.lock();
        typed.last = Some(now);
        if !full_screen {
            typed.add(bytes);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Typed> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl Typed {
    fn add(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while let Some((&byte, after)) = rest.split_first() {
            rest = after;
            match byte {
                b'\r' | b'\n' => {
                    self.characters = 0;
                    self.doubt = self.doubt.saturating_sub(1);
                }
                // ^C and ^U empty the line.
                0x03 | 0x15 => self.characters = 0,
                0x08 | 0x7f => self.characters = self.characters.saturating_sub(1),
                // ^L only draws it again.
                0x0c => {}
                0x1b => {
                    self.doubt = 2;
                    // The newlines of a marked paste run nothing.
                    if after.starts_with(b"[200~") {
                        let end = after.windows(6).position(|six| six == b"\x1b[201~");
                        rest = end.map_or(&[][..], |end| &after[end + 6..]);
                    }
                }
                0x00..=0x1f => self.doubt = 2,
                // Not the rest of a character in UTF-8.
                0x80..=0xbf => {}
                _ => self.characters += 1,
            }
        }
    }
}

/// What the terminal shows where its cursor is.
pub(super) struct AtCursor {
    pub mode: TermMode,
    /// The window in front is on this terminal, as programs are told.
    pub focused: bool,
    /// The cursor's row up to it.
    pub before: String,
    /// Whether nothing is under the cursor.
    pub blank: bool,
}

/// What one connection types while idle, and when. The terminal's parser
/// thread keeps it: it has the screen and the transfers.
#[derive(Debug, Default)]
pub(super) struct IdleTyping {
    input: Option<IdleInput>,
    /// When the shell came up, or this last typed or let it be; `None`
    /// until the shell is up and once it is gone.
    since: Option<Instant>,
}

impl IdleTyping {
    pub fn new(input: Option<&IdleInput>) -> Self {
        Self {
            input: input.cloned(),
            since: None,
        }
    }

    /// The shell is up.
    pub fn started(&mut self, now: Instant) {
        self.since = Some(now);
    }

    /// The connection is gone.
    pub fn ended(&mut self) {
        self.since = None;
    }

    /// When it types next, unless the user does.
    pub fn deadline(&self, typed: &Typed) -> Option<Instant> {
        let input = self.input.as_ref()?;
        let since = self.since?;
        Some(typed.last.map_or(since, |last| last.max(since)) + input.after)
    }

    /// Whether it is time to type; then the next time is as long again.
    pub fn due(&mut self, typed: &Typed, now: Instant) -> bool {
        let due = self.deadline(typed).is_some_and(|deadline| deadline <= now);
        if due {
            self.since = Some(now);
        }
        due
    }

    /// What to type with the terminal as it is.
    pub fn bytes(&self, typed: &Typed, at: &AtCursor) -> Option<Vec<u8>> {
        let input = self.input.as_ref()?;
        if at.mode.contains(TermMode::ALT_SCREEN) || !at_empty_prompt(typed, at) {
            return Self::quiet(input, at);
        }
        Some(match &input.send {
            IdleSend::Enter => b"\r".to_vec(),
            IdleSend::Nul => vec![0],
            IdleSend::Command(line) => format!("{line}\r").into_bytes(),
        })
    }

    /// Typing that leaves nothing behind. A space and a Backspace do not in
    /// a line, but a full-screen program may take the space for a command
    /// (`less` turns the page): there only what the program asked to be
    /// told.
    fn quiet(input: &IdleInput, at: &AtCursor) -> Option<Vec<u8>> {
        let full_screen = at.mode.contains(TermMode::ALT_SCREEN);
        if at.mode.contains(TermMode::BRACKETED_PASTE) {
            Some(EMPTY_PASTE.to_vec())
        } else if full_screen && at.mode.contains(TermMode::FOCUS_IN_OUT) {
            // What it was told last, again.
            Some(if at.focused { b"\x1b[I" } else { b"\x1b[O" }.to_vec())
        } else if !full_screen {
            Some(vec![b' ', input.backspace.byte()])
        } else {
            None
        }
    }
}

/// Whether the cursor is at a prompt with nothing typed after it, as far as
/// what was typed and the row tell.
fn at_empty_prompt(typed: &Typed, at: &AtCursor) -> bool {
    let row = at.before.trim_end();
    if row.is_empty() {
        // A program is running, its output at the start of a row.
        false
    } else if typed.doubt > 0 {
        at.blank && is_prompt(row)
    } else {
        typed.characters == 0 && !asks(row)
    }
}

/// Whether `row` ends as a shell's prompt does, or is a switch's `[H3C]`.
fn is_prompt(row: &str) -> bool {
    row.ends_with(['$', '#', '%', '>', '❯', '➜', '»', 'λ'])
        || (row.starts_with('[') && row.ends_with(']') && !asks(row))
}

/// Whether `row` is a question waiting for its answer: `Password:`,
/// `Overwrite?`, `Continue? [Y/n]`, `(yes/no)`.
fn asks(row: &str) -> bool {
    // The last two as Chinese and Japanese programs write them.
    if row.ends_with([':', '?', '\u{ff1a}', '\u{ff1f}']) {
        return true;
    }
    let choices = row
        .strip_suffix(']')
        .and_then(|row| row.rsplit_once('['))
        .or_else(|| row.strip_suffix(')').and_then(|row| row.rsplit_once('(')));
    choices.is_some_and(|(_, choices)| {
        choices.contains('/')
            && choices.split('/').all(|choice| {
                (1..=3).contains(&choice.len()) && choice.bytes().all(|b| b.is_ascii_alphabetic())
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKSPACE_DEL: &[u8] = b" \x7f";

    fn typing(send: IdleSend) -> IdleTyping {
        IdleTyping::new(Some(&IdleInput {
            after: Duration::from_secs(600),
            send,
            backspace: Backspace::Delete,
        }))
    }

    fn typed(keys: &[&[u8]]) -> Typed {
        let mut typed = Typed::default();
        for key in keys {
            typed.add(key);
        }
        typed
    }

    fn at(row: &str, mode: TermMode) -> AtCursor {
        AtCursor {
            mode,
            focused: true,
            before: row.into(),
            blank: true,
        }
    }

    /// What goes out with `keys` typed and the cursor's row as `row`, the
    /// shell not marking pastes.
    fn enter(keys: &[&[u8]], row: &str) -> Vec<u8> {
        typing(IdleSend::Enter)
            .bytes(&typed(keys), &at(row, TermMode::empty()))
            .unwrap()
    }

    #[test]
    fn it_types_after_every_so_long_without_typing() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let shared = SharedTyped::default();
        let mut idle = typing(IdleSend::Enter);
        // Nothing before the shell is up.
        assert_eq!(idle.deadline(&shared.get()), None);
        assert!(!idle.due(&shared.get(), at(10_000)));

        idle.started(at(0));
        assert!(!idle.due(&shared.get(), at(599)));
        assert!(idle.due(&shared.get(), at(600)));
        assert_eq!(idle.deadline(&shared.get()), Some(at(1_200)));
        // Any key puts it off, in a full-screen program too.
        shared.note(b"j", true, at(1_100));
        assert!(!idle.due(&shared.get(), at(1_200)));
        assert!(idle.due(&shared.get(), at(1_700)));
        idle.ended();
        assert_eq!(idle.deadline(&shared.get()), None);

        // A host without it never types.
        let mut off = IdleTyping::new(None);
        off.started(at(0));
        assert_eq!(off.deadline(&shared.get()), None);
        assert!(!off.due(&shared.get(), at(10_000)));
    }

    #[test]
    fn an_empty_prompt_gets_what_the_host_says() {
        let prompt = at("root@web:~# ", TermMode::BRACKETED_PASTE);
        let nothing = Typed::default();
        for (send, bytes) in [
            (IdleSend::Enter, b"\r".as_slice()),
            (IdleSend::Nul, b"\0"),
            (IdleSend::Command(" uptime".into()), b" uptime\r"),
        ] {
            assert_eq!(
                typing(send).bytes(&nothing, &prompt).as_deref(),
                Some(bytes)
            );
        }
    }

    #[test]
    fn a_line_typed_halfway_is_not_run() {
        for (keys, row) in [
            (&[b"rm -rf x".as_slice()][..], "$ rm -rf x"),
            (&[b"ls\r", b"rm x"], "$ rm x"),
            // From the history, as bash, fzf and zsh's menu leave it.
            (&[b"\x1b[A"], "$ rm x"),
            (&[b"\x12", b"rm", b"\r"], "$ rm -rf /srv/old"),
            (&[b"rm /sr", b"\t", b"\r"], "$ rm /srv/"),
            // Moved back into it.
            (&[b"echo $x > y", b"\x1b[D"], "$ echo $x > "),
            (&[b"\x1b[200~a\nrm x\n\x1b[201~"], "> rm x"),
        ] {
            let mut at = at(row, TermMode::empty());
            at.blank = !row.ends_with("> ");
            let sent = typing(IdleSend::Enter).bytes(&typed(keys), &at);
            assert_eq!(sent.as_deref(), Some(BACKSPACE_DEL), "{row}");
            at.mode = TermMode::BRACKETED_PASTE;
            let sent = typing(IdleSend::Command("uptime".into())).bytes(&typed(keys), &at);
            assert_eq!(sent.as_deref(), Some(EMPTY_PASTE), "{row}");
        }
    }

    #[test]
    fn a_line_left_empty_again_gets_its_enter() {
        for (keys, row) in [
            (&[b"ls\r".as_slice()][..], "[root@web ~]# "),
            (&[b"ab", b"\x7f", b"\x7f"], "$ "),
            (
                "中文"
                    .as_bytes()
                    .chunks(6)
                    .chain([b"\x7f\x7f".as_slice()])
                    .collect::<Vec<_>>()
                    .as_slice(),
                "$ ",
            ),
            (&[b"rm x", b"\x03"], "$ "),
            (&[b"rm x", b"\x15"], "$ "),
            (&[b"cd /sr", b"\t", b"\r"], "root@web:/srv# "),
            (&[b"\x1b[A", b"\r"], "<H3C>"),
            (&[b"\t", b"\r"], "[H3C-GigabitEthernet1/0/1]"),
            // A prompt of no usual ending, once Enter can be relied on.
            (&[b"cd x", b"\r"], "➜  x "),
            (&[b"cd /sr", b"\t", b"\r", b"ls\r"], "➜  srv "),
            (&[b"\x1b[200~ls\n\x1b[201~\r", b"ls\r"], "➜  srv "),
        ] {
            assert_eq!(enter(keys, row), b"\r", "{row}");
        }
        // The host's own Backspace takes the space back.
        let mut control_h = typing(IdleSend::Enter);
        control_h.input.as_mut().unwrap().backspace = Backspace::ControlH;
        assert_eq!(
            control_h
                .bytes(&typed(&[b"rm x"]), &at("$ rm x", TermMode::empty()))
                .as_deref(),
            Some(b" \x08".as_slice())
        );
        // Without the second Enter, it may be something picked.
        assert_eq!(enter(&[b"cd /sr", b"\t", b"\r"], "➜  srv "), BACKSPACE_DEL);
    }

    #[test]
    fn a_question_is_not_answered_and_a_running_program_gets_no_line() {
        for row in [
            "[sudo] password for me: ",
            "Password:",
            "Do you want to continue? [Y/n] ",
            "Is this ok [y/N]: ",
            "Continue (y/n)",
            "Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
            "overwrite /srv/a? ",
            "确定吗？",
            // `make`, between two lines.
            "",
        ] {
            assert_eq!(enter(&[b"run\r"], row), BACKSPACE_DEL, "{row}");
        }
    }

    #[test]
    fn a_full_screen_program_gets_only_what_it_takes_for_no_key() {
        let alt = TermMode::ALT_SCREEN;
        let nothing = Typed::default();
        for send in [
            IdleSend::Enter,
            IdleSend::Nul,
            IdleSend::Command("uptime".into()),
        ] {
            let idle = typing(send);
            let bytes = |mode, focused| {
                idle.bytes(
                    &nothing,
                    &AtCursor {
                        focused,
                        ..at("$ ", mode)
                    },
                )
            };
            let paste = alt | TermMode::BRACKETED_PASTE | TermMode::FOCUS_IN_OUT;
            assert_eq!(bytes(paste, true).as_deref(), Some(EMPTY_PASTE));
            let focus = alt | TermMode::FOCUS_IN_OUT;
            assert_eq!(bytes(focus, true).as_deref(), Some(b"\x1b[I".as_slice()));
            assert_eq!(bytes(focus, false).as_deref(), Some(b"\x1b[O".as_slice()));
            // `less`, an old vim.
            assert_eq!(bytes(alt, true), None);
        }
    }

    #[test]
    fn keys_in_a_full_screen_program_are_not_on_the_shell_s_line() {
        let shared = SharedTyped::default();
        let now = Instant::now();
        shared.note(b"vim x\r", false, now);
        shared.note(b"ihello\x1b", true, now);
        assert_eq!((shared.get().characters, shared.get().doubt), (0, 0));
        // fzf over the whole screen: its Enter runs nothing.
        shared.note(b"\x12", false, now);
        shared.note(b"rm\r", true, now);
        assert_eq!(shared.get().doubt, 2);
    }
}
