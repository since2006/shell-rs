//! Ending a process, and reading its whole command line: the commands, and
//! what they print. Reading the list is the monitor core's
//! (`shellrs_monitor::processes`); these say things in words, so they stay
//! with the app.

use crate::i18n::t;

/// What reads a process's whole command line: its arguments, each ended
/// by a NUL.
pub fn command_line_command(pid: u32) -> String {
    format!("sh -c 'cat /proc/{pid}/cmdline'")
}

/// The command line as `ps` shows it, the arguments joined by spaces;
/// `None` for a process without one (a zombie), or gone.
pub fn command_line(output: &str) -> Option<String> {
    let line = output
        .split('\0')
        .filter(|argument| !argument.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!line.trim().is_empty()).then_some(line)
}

/// What ends `pid`: SIGTERM, which lets it clean up, or with `force`
/// SIGKILL, which it cannot refuse. Says how `kill` went in an `@@status`
/// line, with its complaint before it.
pub fn end_command(pid: u32, force: bool) -> String {
    let signal = if force { "KILL" } else { "TERM" };
    format!("sh -c 'kill -{signal} {pid} 2>&1; echo @@status $?'")
}

/// How ending a process went, from what `end_command` printed: why not,
/// when it did not.
pub fn ended(output: &str) -> Result<(), String> {
    let (said, status) = output
        .rsplit_once("@@status")
        .ok_or_else(|| t!("tools.no_answer").to_string())?;
    if status.trim() == "0" {
        return Ok(());
    }
    let said = said.trim();
    Err(if said.contains("not permitted") {
        t!("processes.error.not_permitted").into()
    } else if said.contains("No such process") {
        t!("processes.error.gone").into()
    } else if said.is_empty() {
        t!("processes.error.status", status = status.trim()).into()
    } else {
        said.to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_is_its_arguments_joined_by_spaces() {
        assert_eq!(command_line_command(2202), "sh -c 'cat /proc/2202/cmdline'");
        assert_eq!(
            command_line("/usr/bin/java\0-Xmx256m\0-jar\0app.jar\0").as_deref(),
            Some("/usr/bin/java -Xmx256m -jar app.jar")
        );
        // A zombie's is empty, and so is a gone process's.
        assert_eq!(command_line(""), None);
    }

    #[test]
    fn ending_a_process_says_why_it_did_not_end() {
        assert_eq!(
            end_command(2202, false),
            "sh -c 'kill -TERM 2202 2>&1; echo @@status $?'"
        );
        assert_eq!(
            end_command(2202, true),
            "sh -c 'kill -KILL 2202 2>&1; echo @@status $?'"
        );
        assert_eq!(ended("@@status 0\n"), Ok(()));
        assert_eq!(
            ended("sh: 1: kill: Operation not permitted\n@@status 2\n"),
            Err("没有权限：只能结束自己的进程，root 才能结束所有进程".into())
        );
        assert_eq!(
            ended("sh: kill: (2202) - No such process\n@@status 1\n"),
            Err("进程已经退出".into())
        );
        assert_eq!(ended("@@status 1\n"), Err("kill 返回 1".into()));
        assert_eq!(ended(""), Err("主机没有回答".into()));
    }

    #[test]
    fn the_commands_survive_any_login_shell() {
        for command in [end_command(1, false), command_line_command(1)] {
            let script = command
                .strip_prefix("sh -c '")
                .and_then(|rest| rest.strip_suffix('\''))
                .expect("one sh -c in single quotes");
            assert!(!script.contains('\''));
            assert!(!script.contains('!'));
            assert!(!script.contains('\n'));
            // fish reads 「\\」 in single quotes as one backslash.
            assert!(!script.contains("\\\\"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_are_valid_sh() {
        for command in [end_command(1, true), command_line_command(1)] {
            let script = command
                .strip_prefix("sh -c '")
                .and_then(|rest| rest.strip_suffix('\''))
                .unwrap();
            assert!(crate::testing::sh_accepts(script));
        }
    }
}
