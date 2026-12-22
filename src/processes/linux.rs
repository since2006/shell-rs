//! Ending a process: how it went, in words. The commands, and reading the
//! list, are the monitor core's (`shellrs_monitor::processes`).

use shellrs_monitor::Refusal;
use shellrs_monitor::processes;

use crate::i18n::t;

/// How ending a process went, from what `end_command` printed: why not,
/// when it did not.
pub fn ended(output: &str) -> Result<(), String> {
    processes::ended(output).map_err(|refusal| match refusal {
        Refusal::NotPermitted => t!("processes.error.not_permitted").into(),
        Refusal::Gone => t!("processes.error.gone").into(),
        Refusal::Status(status) => t!("processes.error.status", status = status).into(),
        Refusal::Said(said) => said,
        // Only systemd's: `kill` is never run as root for the login.
        Refusal::NoAnswer | Refusal::NeedsRoot | Refusal::NeedsRootNoSudo => {
            t!("tools.no_answer").into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_a_process_did_not_end_reads_in_chinese() {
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
}
