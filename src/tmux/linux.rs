//! How tmux's commands went, in words. The commands, what is typed into the
//! terminal and the parser are the monitor core's (`shellrs_monitor::tmux`).

use shellrs_monitor::Refusal;
use shellrs_monitor::tmux;

use crate::i18n::t;

/// How a command went, from what it printed: why not, when it did not.
pub fn done(output: &str) -> Result<(), String> {
    tmux::done(output).map_err(refused)
}

/// Why tmux did not do as told, or would not list its sessions.
pub fn refused(refusal: Refusal) -> String {
    match refusal {
        Refusal::Said(said) => said,
        Refusal::Status(status) => t!("tmux.error.status", status = status).into(),
        // The others are systemd's and `kill`'s.
        Refusal::NoAnswer
        | Refusal::NeedsRoot
        | Refusal::NeedsRootNoSudo
        | Refusal::NotPermitted
        | Refusal::Gone => t!("tools.no_answer").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_tmux_did_not_reads_in_chinese() {
        assert_eq!(done("@@status 0\n"), Ok(()));
        assert_eq!(
            done("can't find session: $9\n@@status 1\n"),
            Err("can't find session: $9".into())
        );
        assert_eq!(done("@@status 1\n"), Err("tmux 返回 1".into()));
        assert_eq!(done(""), Err("主机没有回答".into()));
    }
}
