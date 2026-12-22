//! What 系统服务 calls the states, tabs and commands. What a host is asked
//! and what its answers say is the monitor core's
//! (`shellrs_monitor::services`).

use gpui_kit::SharedString;
pub use shellrs_monitor::services::{
    ActiveState, Service, ServiceCommand, ServiceFilter, ServiceKind, ServiceRow, ServiceStatus,
    ServiceTable,
};

use crate::i18n::t;

/// Its name, as the list and the details show it.
pub trait Label {
    fn label(self) -> SharedString;
}

impl Label for ActiveState {
    fn label(self) -> SharedString {
        match self {
            ActiveState::Active => t!("services.active.active"),
            ActiveState::Reloading => t!("services.active.reloading"),
            ActiveState::Inactive | ActiveState::Other => t!("services.active.inactive"),
            ActiveState::Failed => t!("services.active.failed"),
            ActiveState::Activating => t!("services.active.activating"),
            ActiveState::Deactivating => t!("services.active.deactivating"),
        }
    }
}

impl Label for ServiceFilter {
    fn label(self) -> SharedString {
        match self {
            ServiceFilter::All => t!("services.filter.all"),
            ServiceFilter::Running => t!("services.filter.running"),
            ServiceFilter::Stopped => t!("services.filter.stopped"),
            ServiceFilter::Failed => t!("services.filter.failed"),
        }
    }
}

/// The button: 「停止」「禁用开机启动」.
impl Label for ServiceCommand {
    fn label(self) -> SharedString {
        match self {
            ServiceCommand::Start => t!("services.command.start"),
            ServiceCommand::Stop => t!("services.command.stop"),
            ServiceCommand::Restart => t!("services.command.restart"),
            ServiceCommand::Enable => t!("services.command.enable"),
            ServiceCommand::Disable => t!("services.command.disable"),
        }
    }
}

/// The finer state under `ActiveState`, as systemd's `SubState` says: 「已退出」
/// for a one-shot service that did its work.
pub fn sub_state_label(state: &str) -> SharedString {
    match state {
        "running" => t!("services.sub.running"),
        "exited" => t!("services.sub.exited"),
        "dead" => t!("services.sub.dead"),
        "failed" => t!("services.sub.failed"),
        "waiting" => t!("services.sub.waiting"),
        "listening" => t!("services.sub.listening"),
        "reload" => t!("services.sub.reload"),
        "auto-restart" => t!("services.sub.auto_restart"),
        "condition" => t!("services.sub.condition"),
        state if state.starts_with("start") => t!("services.sub.starting"),
        state if state.starts_with("stop") || state.starts_with("final") => {
            t!("services.sub.stopping")
        }
        state => state.to_owned().into(),
    }
}

/// Whether it starts at boot, as systemd's `UnitFileState` says; `None`
/// with nothing to say.
pub fn file_state_label(state: &str) -> Option<SharedString> {
    Some(match state {
        "enabled" => t!("services.file.enabled"),
        "enabled-runtime" => t!("services.file.enabled_runtime"),
        "disabled" => t!("services.file.disabled"),
        "static" => t!("services.file.static"),
        "masked" | "masked-runtime" => t!("services.file.masked"),
        "generated" => t!("services.file.generated"),
        "indirect" => t!("services.file.indirect"),
        "linked" | "linked-runtime" => t!("services.file.linked"),
        "transient" => t!("services.file.transient"),
        "alias" => t!("services.file.alias"),
        "bad" => t!("services.file.bad"),
        _ => return None,
    })
}

/// Whether the unit file was found and read, as systemd's `LoadState` says.
pub fn load_state_label(state: &str) -> SharedString {
    match state {
        "loaded" => t!("services.load.loaded"),
        "not-found" => t!("services.load.not_found"),
        "masked" => t!("services.load.masked"),
        "error" => t!("services.load.error"),
        "bad-setting" => t!("services.load.bad_setting"),
        state => state.to_owned().into(),
    }
}

/// How the machine as a whole is doing, as `systemctl is-system-running`
/// says: 「降级运行」 when some unit failed.
pub fn system_state_label(state: &str) -> SharedString {
    match state {
        "running" => t!("services.system.running"),
        "degraded" => t!("services.system.degraded"),
        "starting" => t!("services.system.starting"),
        "initializing" => t!("services.system.initializing"),
        "maintenance" => t!("services.system.maintenance"),
        "stopping" => t!("services.system.stopping"),
        "offline" => t!("services.system.offline"),
        state => state.to_owned().into(),
    }
}

/// 「systemd 249 · 降级运行」.
pub fn summary(table: &ServiceTable) -> String {
    [
        table.version().map(str::to_owned),
        table.state().map(|state| system_state_label(state).into()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_is_the_version_and_how_the_machine_is() {
        let table = |state: Option<&str>| {
            ServiceTable::new(
                Vec::new(),
                Some("systemd 249".into()),
                state.map(str::to_owned),
            )
        };
        assert_eq!(summary(&table(Some("degraded"))), "systemd 249 · 降级运行");
        assert_eq!(summary(&table(None)), "systemd 249");
    }

    #[test]
    fn states_read_in_chinese() {
        assert_eq!(sub_state_label("exited"), "已退出");
        assert_eq!(sub_state_label("stop-sigterm"), "正在停止");
        assert_eq!(sub_state_label("mounted"), "mounted");
        assert_eq!(file_state_label("generated"), Some("自动生成".into()));
        assert_eq!(file_state_label(""), None);
        assert_eq!(load_state_label("loaded"), "已加载");
        assert_eq!(system_state_label("running"), "运行正常");
    }
}
