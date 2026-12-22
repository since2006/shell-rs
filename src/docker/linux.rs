//! What a host's Docker answered, in words. The commands and the parsers
//! are the monitor core's (`shellrs_monitor::docker`).

pub use shellrs_monitor::docker::Parsed;
use shellrs_monitor::docker::{self, Complaint};

use crate::i18n::t;

/// Docker's complaint, in ShellRS's words where it is one a user can do
/// something about.
pub fn describe_complaint(complaint: &Complaint) -> String {
    match complaint {
        Complaint::NoAnswer => t!("tools.no_answer").into(),
        Complaint::NoPermission => t!("docker.error.permission").into(),
        Complaint::NotRunning => t!("docker.error.not_running").into(),
        Complaint::Said(said) => said.clone(),
        Complaint::Status(status) => t!("docker.error.status", status = status).into(),
    }
}

/// How a command went, from what `control_command` or `remove_command`
/// printed: why not, when it did not.
pub fn done(output: &str) -> Result<(), String> {
    docker::done(output).map_err(|complaint| describe_complaint(&complaint))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_docker_did_not_do_it_reads_in_chinese() {
        assert_eq!(done("aaa\n@@status 0\n"), Ok(()));
        assert_eq!(
            done(
                "Cannot connect to the Docker daemon at unix:///var/run/docker.sock.\n@@status 1\n"
            ),
            Err("Docker 没有运行".into())
        );
        assert_eq!(
            done("sudo: a password is required\n@@status 1\n"),
            Err("没有权限：以 root 登录、把这个用户加入 docker 组，或给它配置免密码的 sudo".into())
        );
        assert_eq!(
            done(
                "Error response from daemon: conflict: unable to remove volume: volume is in use\n@@status 1\n"
            ),
            Err("conflict: unable to remove volume: volume is in use".into())
        );
        assert_eq!(done(""), Err("主机没有回答".into()));
    }
}
