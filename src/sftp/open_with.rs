//! Files opened with a program on this computer (issues #168, #187): the one
//! the system opens them with, as a double-click in Finder or File Explorer
//! does, or 外部编辑器 from the settings. A local file opens where it is; a
//! remote one opens as a copy here, which the SFTP tab writes back each time
//! the program saves it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

/// The program a file opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenWith {
    /// What the system opens files of its kind with.
    Default,
    /// 外部编辑器: a program and any arguments, as the settings hold them.
    /// The file goes after them.
    Editor(String),
}

/// Why a file did not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenFailure {
    /// No program here opens files of this kind.
    NoProgram,
    /// 外部编辑器 names no program: nothing, or a quote left open.
    BadCommand,
    /// The program could not be started: the system's words for why, if it
    /// gave any.
    Failed(String),
}

/// How a file is handed to a program, worked out before anything runs.
#[derive(Debug, PartialEq, Eq)]
enum Launch {
    /// The system's own way: `open` on macOS, `xdg-open` on Linux, the
    /// shell's default verb on Windows.
    System,
    /// A Mac app bundle, which `open -a` starts with the file.
    App(PathBuf),
    /// A program started directly, the file after its arguments.
    Program {
        program: String,
        arguments: Vec<String>,
    },
}

/// Open `path` with `with`. Returns once the program has the file, or has
/// been started with it, not when it ends. Blocking: run it off the UI
/// thread.
pub fn open_with(path: &Path, with: &OpenWith) -> Result<(), OpenFailure> {
    match launch_for(with)? {
        Launch::System => open_with_system(path),
        Launch::App(app) => {
            let mut command = Command::new("open");
            command.arg("-a").arg(app).arg("--").arg(path);
            wait_for_opener(command)
        }
        Launch::Program { program, arguments } => {
            let mut command = Command::new(program);
            command.args(arguments).arg(path);
            #[cfg(target_os = "macos")]
            if let Some(search_path) = shellrs_ssh::program_search_path() {
                command.env("PATH", search_path);
            }
            let child = command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|error| OpenFailure::Failed(error.to_string()))?;
            // An editor runs on: reaped when it ends, so it leaves nothing
            // behind.
            reap_later(child);
            Ok(())
        }
    }
}

fn launch_for(with: &OpenWith) -> Result<Launch, OpenFailure> {
    let OpenWith::Editor(command) = with else {
        return Ok(Launch::System);
    };
    let mut words = crate::terminal::command_words(command)
        .filter(|words| !words.is_empty())
        .ok_or(OpenFailure::BadCommand)?
        .into_iter();
    let program = words.next().ok_or(OpenFailure::BadCommand)?;
    let arguments: Vec<String> = words.collect();
    if cfg!(target_os = "macos") && arguments.is_empty() && is_app_bundle(&program) {
        return Ok(Launch::App(PathBuf::from(program)));
    }
    Ok(Launch::Program { program, arguments })
}

/// `/Applications/Visual Studio Code.app`, which is a folder and not a
/// program to run.
fn is_app_bundle(program: &str) -> bool {
    let path = Path::new(program.trim_end_matches('/'));
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
}

#[cfg(target_os = "macos")]
fn open_with_system(path: &Path) -> Result<(), OpenFailure> {
    let mut command = Command::new("open");
    command.arg("--").arg(path);
    wait_for_opener(command)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_with_system(path: &Path) -> Result<(), OpenFailure> {
    let mut command = Command::new("xdg-open");
    command.arg(path);
    wait_for_opener(command).map_err(|failure| match failure {
        // No xdg-open at all: nothing here says what opens files.
        OpenFailure::Failed(_) if !has_xdg_open() => OpenFailure::NoProgram,
        failure => failure,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn has_xdg_open() -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|folder| folder.join("xdg-open").is_file())
    })
}

/// The shell's default verb, as a double-click in File Explorer: a file of
/// a kind nothing opens gets the system's 「打开方式」 to choose a program.
#[cfg(windows)]
fn open_with_system(path: &Path) -> Result<(), OpenFailure> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// `SE_ERR_ASSOCINCOMPLETE` and `SE_ERR_NOASSOC`.
    const NO_ASSOCIATION: [isize; 2] = [27, 31];

    // The shell may hand the file to a handler started through COM.
    let _com = super::shortcut::com::Com::start();
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `file` ends in a NUL and outlives the call; the other
    // pointers are null, which the call takes as not given.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else if NO_ASSOCIATION.contains(&result) {
        Err(OpenFailure::NoProgram)
    } else {
        Err(OpenFailure::Failed(
            std::io::Error::last_os_error().to_string(),
        ))
    }
}

/// How long `open` or `xdg-open` may take to hand a file over before it is
/// taken to have: some `xdg-open` fallbacks run the program itself and only
/// return when it ends.
#[cfg(unix)]
const OPENER_PATIENCE: Duration = Duration::from_secs(5);

/// Run `open` or `xdg-open` and say how it went: they hand the file over
/// and end, saying on stderr why not.
#[cfg(unix)]
fn wait_for_opener(mut command: Command) -> Result<(), OpenFailure> {
    use std::io::Read as _;

    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| OpenFailure::Failed(error.to_string()))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                let mut said = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut said);
                }
                return Err(opener_failure(said.trim()));
            }
            Ok(None) if started.elapsed() < OPENER_PATIENCE => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                reap_later(child);
                return Ok(());
            }
            Err(error) => return Err(OpenFailure::Failed(error.to_string())),
        }
    }
}

#[cfg(windows)]
fn wait_for_opener(_: Command) -> Result<(), OpenFailure> {
    Err(OpenFailure::NoProgram)
}

/// What `open` or `xdg-open` said as it failed. LaunchServices' -10814 is
/// that no app opens the file.
#[cfg(any(unix, test))]
fn opener_failure(said: &str) -> OpenFailure {
    if said.contains("-10814") {
        OpenFailure::NoProgram
    } else {
        OpenFailure::Failed(said.to_string())
    }
}

/// Wait for `child` on a thread of its own, so that it is not left a zombie
/// when it ends.
fn reap_later(mut child: Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_systems_way_and_an_editor_its_program() {
        assert_eq!(launch_for(&OpenWith::Default), Ok(Launch::System));
        assert_eq!(
            launch_for(&OpenWith::Editor("code".into())),
            Ok(Launch::Program {
                program: "code".into(),
                arguments: Vec::new(),
            })
        );
        assert_eq!(
            launch_for(&OpenWith::Editor(r#""/opt/my editor/edit" -n"#.into())),
            Ok(Launch::Program {
                program: "/opt/my editor/edit".into(),
                arguments: vec!["-n".into()],
            })
        );
    }

    #[test]
    fn an_editor_that_names_no_program_is_refused() {
        for command in ["", "   ", r#""/opt/editor"#] {
            assert_eq!(
                launch_for(&OpenWith::Editor(command.into())),
                Err(OpenFailure::BadCommand),
                "{command:?}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_app_opens_through_open() {
        assert_eq!(
            launch_for(&OpenWith::Editor(
                r#""/Applications/Visual Studio Code.app""#.into()
            )),
            Ok(Launch::App(PathBuf::from(
                "/Applications/Visual Studio Code.app"
            )))
        );
        // With arguments it is a program inside it.
        assert!(matches!(
            launch_for(&OpenWith::Editor("/Applications/Edit.app -n".into())),
            Ok(Launch::Program { .. })
        ));
    }

    #[test]
    fn what_the_opener_says_is_told() {
        assert_eq!(
            opener_failure(
                "No application knows how to open URL file:///tmp/a.zzz (Error Domain=NSOSStatusErrorDomain Code=-10814)"
            ),
            OpenFailure::NoProgram
        );
        assert_eq!(
            opener_failure("The file /tmp/gone does not exist."),
            OpenFailure::Failed("The file /tmp/gone does not exist.".into())
        );
    }
}
