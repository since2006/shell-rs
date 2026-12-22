//! 系统服务: a Linux host's systemd services, read and controlled with the
//! desktop's own commands over the terminal's connection
//! (`Connection::exec`). systemd's own words for a state come as it writes
//! them (「enabled」「exited」), for the app to word.

use shellrs_monitor::services::{self, ActiveState, Parsed};

use crate::refusal::{HostRefusal, refusal};

/// What a service is doing: systemd's `ActiveState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ServiceState {
    Active,
    Reloading,
    Inactive,
    Failed,
    Activating,
    Deactivating,
    Other,
}

impl From<ActiveState> for ServiceState {
    fn from(state: ActiveState) -> Self {
        match state {
            ActiveState::Active => Self::Active,
            ActiveState::Reloading => Self::Reloading,
            ActiveState::Inactive => Self::Inactive,
            ActiveState::Failed => Self::Failed,
            ActiveState::Activating => Self::Activating,
            ActiveState::Deactivating => Self::Deactivating,
            ActiveState::Other => Self::Other,
        }
    }
}

/// Which of 运行中, 已停止 and 失败 a service is under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ServiceKind {
    Running,
    Stopped,
    Failed,
}

impl From<services::ServiceKind> for ServiceKind {
    fn from(kind: services::ServiceKind) -> Self {
        match kind {
            services::ServiceKind::Running => Self::Running,
            services::ServiceKind::Stopped => Self::Stopped,
            services::ServiceKind::Failed => Self::Failed,
        }
    }
}

/// What can be done to a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ServiceCommand {
    Start,
    Stop,
    Restart,
    /// Start it at boot.
    Enable,
    /// No longer start it at boot.
    Disable,
}

impl From<services::ServiceCommand> for ServiceCommand {
    fn from(command: services::ServiceCommand) -> Self {
        match command {
            services::ServiceCommand::Start => Self::Start,
            services::ServiceCommand::Stop => Self::Stop,
            services::ServiceCommand::Restart => Self::Restart,
            services::ServiceCommand::Enable => Self::Enable,
            services::ServiceCommand::Disable => Self::Disable,
        }
    }
}

impl From<ServiceCommand> for services::ServiceCommand {
    fn from(command: ServiceCommand) -> Self {
        match command {
            ServiceCommand::Start => Self::Start,
            ServiceCommand::Stop => Self::Stop,
            ServiceCommand::Restart => Self::Restart,
            ServiceCommand::Enable => Self::Enable,
            ServiceCommand::Disable => Self::Disable,
        }
    }
}

/// A service as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HostService {
    /// 「nginx.service」.
    pub name: String,
    pub description: String,
    pub state: ServiceState,
    pub kind: ServiceKind,
    /// systemd's `UnitFileState`: 「enabled」「static」, empty without a
    /// unit file.
    pub file_state: String,
    /// Its unit file is the administrator's own, in `/etc/systemd/system`.
    pub custom: bool,
    /// What its state allows, the one that matters first.
    pub commands: Vec<ServiceCommand>,
    /// Enable or disable, when its unit file can be either.
    pub boot_command: Option<ServiceCommand>,
}

impl From<&services::Service> for HostService {
    fn from(service: &services::Service) -> Self {
        Self {
            name: service.name.clone(),
            description: service.description.clone(),
            state: service.active.into(),
            kind: service.active.kind().into(),
            file_state: service.file_state.clone(),
            custom: service.custom,
            commands: service.commands().iter().map(|&each| each.into()).collect(),
            boot_command: service.boot_command().map(Into::into),
        }
    }
}

/// What the command printed, as [`parse_services`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ServiceReading {
    Services {
        /// 「systemd 249」.
        version: Option<String>,
        /// `systemctl is-system-running`: 「running」, 「degraded」 when some
        /// unit failed.
        state: Option<String>,
        /// By name.
        services: Vec<HostService>,
    },
    /// Not a host whose services systemd runs: `uname -s` when it has one,
    /// 「Linux」 without systemd, 「Darwin」.
    Unsupported { system: Option<String> },
}

/// A service's state in full, as `systemctl show` says.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ServiceStatus {
    /// As the list has it, and as it is now: what it is doing and allows.
    pub service: HostService,
    /// systemd's `LoadState`: 「loaded」.
    pub load: String,
    /// systemd's `SubState`: 「running」「exited」.
    pub sub: String,
    pub main_pid: Option<u32>,
    /// Bytes; `None` without memory accounting.
    pub memory: Option<u64>,
    pub tasks: Option<u64>,
    pub restarts: Option<u64>,
    pub exit_status: Option<i64>,
    /// 「Tue 2026-09-15 17:49:07 CST」, as the host writes it.
    pub started: Option<String>,
    pub stopped: Option<String>,
    /// The unit file.
    pub path: Option<String>,
}

/// What 系统服务 runs on the host for the list.
#[uniffi::export]
pub fn services_command() -> String {
    services::command()
}

/// What [`services_command`] printed: some hundreds of services, so call
/// it off the main thread.
#[uniffi::export]
pub fn parse_services(output: Vec<u8>) -> ServiceReading {
    match services::parse(&String::from_utf8_lossy(&output)) {
        Parsed::Table(table) => ServiceReading::Services {
            version: table.version().map(str::to_owned),
            state: table.state().map(str::to_owned),
            services: table.services().iter().map(Into::into).collect(),
        },
        Parsed::Unsupported(system) => ServiceReading::Unsupported { system },
    }
}

/// What runs `command` on the service `name`, as root or through `sudo`
/// without a password; `None`, as from those below, for a name that is not
/// one. What it prints goes to [`service_refusal`].
#[uniffi::export]
pub fn service_control_command(name: String, command: ServiceCommand) -> Option<String> {
    services::control_command(&name, command.into())
}

/// Why [`service_control_command`] did not do it, from what it printed;
/// `None` when it did.
#[uniffi::export]
pub fn service_refusal(output: Vec<u8>) -> Option<HostRefusal> {
    refusal(services::controlled(&String::from_utf8_lossy(&output)))
}

/// What reads a service's state in full, for [`parse_service_status`].
#[uniffi::export]
pub fn service_status_command(name: String) -> Option<String> {
    services::status_command(&name)
}

/// What [`service_status_command`] printed for `service`, one of the
/// list's; `None` when it is no state.
#[uniffi::export]
pub fn parse_service_status(service: HostService, output: Vec<u8>) -> Option<ServiceStatus> {
    let status = services::parse_status(&String::from_utf8_lossy(&output))?;
    let description = if status.description.is_empty() {
        &service.description
    } else {
        &status.description
    };
    let mut now: HostService = (&services::Service::new(
        &service.name,
        description,
        &status.active,
        &status.file_state,
        status.path.as_deref().unwrap_or_default(),
    ))
        .into();
    now.custom = service.custom;
    Some(ServiceStatus {
        service: now,
        load: status.load,
        sub: status.sub,
        main_pid: status.main_pid,
        memory: status.memory,
        tasks: status.tasks,
        restarts: status.restarts,
        exit_status: status.exit_status,
        started: status.started,
        stopped: status.stopped,
        path: status.path,
    })
}

/// What prints the service's last 200 lines of journal, the newest last.
#[uniffi::export]
pub fn service_log_command(name: String) -> Option<String> {
    services::log_command(&name)
}
