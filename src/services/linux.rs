//! How systemd's commands went, in words. The commands and the parsers are
//! the monitor core's (`shellrs_monitor::services`).

use shellrs_monitor::Refusal;
use shellrs_monitor::services;

use crate::i18n::t;

/// How a command went, from what `control_command` printed: why not, when
/// it did not.
pub fn controlled(output: &str) -> Result<(), String> {
    services::controlled(output).map_err(|refusal| match refusal {
        Refusal::NeedsRoot => t!("services.error.needs_root").into(),
        Refusal::NeedsRootNoSudo => t!("services.error.needs_root_no_sudo").into(),
        Refusal::Status(status) => t!("services.error.status", status = status).into(),
        Refusal::Said(said) => said,
        // The last two are `kill`'s.
        Refusal::NoAnswer | Refusal::NotPermitted | Refusal::Gone => t!("tools.no_answer").into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_a_command_did_not_run_reads_in_chinese() {
        assert_eq!(controlled("@@status 0\n"), Ok(()));
        assert_eq!(
            controlled("sudo: a password is required\n@@status 1\n"),
            Err("需要 root 权限：以 root 登录，或给这个用户配置免密码的 sudo".into())
        );
        assert_eq!(controlled("@@status 5\n"), Err("systemctl 返回 5".into()));
        assert_eq!(controlled(""), Err("主机没有回答".into()));
    }
}
