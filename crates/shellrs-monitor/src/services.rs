//! 系统服务: a Linux host's systemd services, their state and journal, and
//! the commands that start, stop, restart and enable them. The desktop's
//! right sidebar and the mobile apps' tools beside a terminal.

use std::collections::HashMap;

use crate::refusal::{Refusal, answer};

/// Where a service's unit file lives, which the list groups by.
const CUSTOM_UNITS: &str = "/etc/systemd/system/";

/// What a service is doing, as systemd's `ActiveState` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveState {
    Active,
    Reloading,
    Inactive,
    Failed,
    Activating,
    Deactivating,
    Other,
}

impl ActiveState {
    pub fn parse(state: &str) -> Self {
        match state {
            "active" => ActiveState::Active,
            "reloading" => ActiveState::Reloading,
            "inactive" => ActiveState::Inactive,
            "failed" => ActiveState::Failed,
            "activating" => ActiveState::Activating,
            "deactivating" => ActiveState::Deactivating,
            _ => ActiveState::Other,
        }
    }

    /// Which tab it is under.
    pub fn kind(self) -> ServiceKind {
        match self {
            ActiveState::Active
            | ActiveState::Reloading
            | ActiveState::Activating
            | ActiveState::Deactivating => ServiceKind::Running,
            ActiveState::Failed => ServiceKind::Failed,
            ActiveState::Inactive | ActiveState::Other => ServiceKind::Stopped,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceKind {
    Running,
    Stopped,
    Failed,
}

/// What can be done to a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceCommand {
    Start,
    Stop,
    Restart,
    /// Start it at boot.
    Enable,
    /// No longer start it at boot.
    Disable,
}

impl ServiceCommand {
    /// The `systemctl` verb.
    pub fn verb(self) -> &'static str {
        match self {
            ServiceCommand::Start => "start",
            ServiceCommand::Stop => "stop",
            ServiceCommand::Restart => "restart",
            ServiceCommand::Enable => "enable",
            ServiceCommand::Disable => "disable",
        }
    }
}

/// A service as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    /// 「nginx.service」.
    pub name: String,
    pub description: String,
    pub active: ActiveState,
    /// systemd's `UnitFileState`: 「enabled」「static」, empty without a
    /// unit file.
    pub file_state: String,
    /// Its unit file is the administrator's, in `/etc/systemd/system`.
    pub custom: bool,
}

impl Service {
    pub fn new(name: &str, description: &str, active: &str, file_state: &str, path: &str) -> Self {
        Self {
            name: name.to_owned(),
            description: description.to_owned(),
            active: ActiveState::parse(active),
            file_state: file_state.to_owned(),
            custom: path.starts_with(CUSTOM_UNITS),
        }
    }

    /// The commands its buttons offer, the one that matters first: stop
    /// and restart while it runs, start otherwise.
    pub fn commands(&self) -> &'static [ServiceCommand] {
        match self.active.kind() {
            ServiceKind::Running => &[ServiceCommand::Stop, ServiceCommand::Restart],
            ServiceKind::Stopped | ServiceKind::Failed => &[ServiceCommand::Start],
        }
    }

    /// Enable or disable, when its unit file can be either.
    pub fn boot_command(&self) -> Option<ServiceCommand> {
        match self.file_state.as_str() {
            "enabled" | "enabled-runtime" => Some(ServiceCommand::Disable),
            "disabled" => Some(ServiceCommand::Enable),
            _ => None,
        }
    }

    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self.description.to_lowercase().contains(query)
    }
}

/// The tabs over the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServiceFilter {
    #[default]
    All,
    Running,
    Stopped,
    Failed,
}

impl ServiceFilter {
    pub const ALL: [ServiceFilter; 4] = [
        ServiceFilter::All,
        ServiceFilter::Running,
        ServiceFilter::Stopped,
        ServiceFilter::Failed,
    ];

    fn lets_through(self, service: &Service) -> bool {
        match self {
            ServiceFilter::All => true,
            ServiceFilter::Running => service.active.kind() == ServiceKind::Running,
            ServiceFilter::Stopped => service.active.kind() == ServiceKind::Stopped,
            ServiceFilter::Failed => service.active.kind() == ServiceKind::Failed,
        }
    }
}

/// A line of the list: a group's heading, or a service by its place in
/// `ServiceTable::services`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceRow {
    Group { custom: bool, count: usize },
    Service(usize),
}

/// One reading of a host's services, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceTable {
    services: Vec<Service>,
    /// 「systemd 249」.
    version: Option<String>,
    /// `systemctl is-system-running`: 「degraded」.
    state: Option<String>,
}

impl ServiceTable {
    pub fn new(mut services: Vec<Service>, version: Option<String>, state: Option<String>) -> Self {
        services.sort_by(|a, b| a.name.cmp(&b.name));
        services.dedup_by(|a, b| a.name == b.name);
        Self {
            services,
            version,
            state,
        }
    }

    pub fn services(&self) -> &[Service] {
        &self.services
    }

    pub fn service(&self, name: &str) -> Option<&Service> {
        self.services.iter().find(|service| service.name == name)
    }

    /// 「systemd 249」.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// How the machine is doing, as `systemctl is-system-running` says:
    /// 「degraded」.
    pub fn state(&self) -> Option<&str> {
        self.state.as_deref()
    }

    /// Whether some unit failed, so the machine is not quite well.
    pub fn degraded(&self) -> bool {
        self.state.as_deref() == Some("degraded")
    }

    /// How many services `query` finds under each tab, in the tabs' order.
    pub fn counts(&self, query: &str) -> [usize; 4] {
        let query = query.trim().to_lowercase();
        ServiceFilter::ALL.map(|filter| {
            self.services
                .iter()
                .filter(|service| filter.lets_through(service) && service.matches(&query))
                .count()
        })
    }

    /// The list under `filter` for `query` (in the name or description,
    /// ignoring case): the administrator's own services, then the rest,
    /// each group under its heading; a group with none is left out.
    pub fn rows(&self, filter: ServiceFilter, query: &str) -> Vec<ServiceRow> {
        let query = query.trim().to_lowercase();
        let mut rows = Vec::new();
        for custom in [true, false] {
            let services: Vec<usize> = self
                .services
                .iter()
                .enumerate()
                .filter(|(_, service)| {
                    service.custom == custom
                        && filter.lets_through(service)
                        && service.matches(&query)
                })
                .map(|(index, _)| index)
                .collect();
            if !services.is_empty() {
                rows.push(ServiceRow::Group {
                    custom,
                    count: services.len(),
                });
                rows.extend(services.into_iter().map(ServiceRow::Service));
            }
        }
        rows
    }
}

/// A service's state in full, for its details, as `systemctl show` says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceStatus {
    pub description: String,
    pub load: String,
    pub active: String,
    pub sub: String,
    pub file_state: String,
    pub main_pid: Option<u32>,
    /// Bytes; `None` without memory accounting.
    pub memory: Option<u64>,
    pub tasks: Option<u64>,
    pub restarts: Option<u64>,
    pub exit_status: Option<i64>,
    /// 「Tue 2026-09-15 17:49:07 CST」, as the host writes it.
    pub started: Option<String>,
    pub stopped: Option<String>,
    pub path: Option<String>,
}

/// What the list asks `systemctl show` for each service.
const LIST_PROPERTIES: [&str; 6] = [
    "Id",
    "Description",
    "ActiveState",
    "UnitFileState",
    "FragmentPath",
    "LoadState",
];

/// What a service's details ask for.
const STATUS_PROPERTIES: [&str; 14] = [
    "Id",
    "Description",
    "LoadState",
    "ActiveState",
    "SubState",
    "UnitFileState",
    "FragmentPath",
    "MainPID",
    "MemoryCurrent",
    "TasksCurrent",
    "NRestarts",
    "ExecMainStatus",
    "ActiveEnterTimestamp",
    "InactiveEnterTimestamp",
];

/// `-p Id -p Description …`: one property a flag, which systemd before 230
/// needs (later ones take them comma-separated too).
fn properties(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("-p {name}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What 系统服务 runs on the host for the list: systemd's version and how
/// the machine is doing, then every service's state in one `systemctl
/// show`: those with a unit file (but templates, which run only as
/// instances) and those loaded without one (instances, and some LSB
/// scripts). Each part under an `@@` line of its own.
///
/// One line, in single quotes for `sh -c`, so that whatever the login shell
/// is (bash, zsh, fish, csh) it hands the script to `sh` untouched: the
/// script has no single quote, no `!` for csh to expand, and no two
/// backslashes in a row for fish to make one. The `case` patterns open
/// with `(`: inside `$(…)`, bash 3.2 takes a pattern's bare `)` for the
/// end of the substitution.
pub fn command() -> String {
    format!(
        "sh -c 'export LC_ALL=C PATH=$PATH:/usr/sbin:/sbin; \
         if test -d /run/systemd/system; then \
         echo @@version; systemctl --version 2>/dev/null; \
         echo @@state; systemctl is-system-running 2>/dev/null; \
         names=$({{ systemctl list-unit-files --type=service --no-legend --no-pager 2>/dev/null; \
         systemctl list-units --type=service --all --no-legend --no-pager --plain 2>/dev/null; }} \
         | while read -r name rest; do case $name in (*@.service) ;; (*.service) printf \"%s\\n\" \"$name\";; esac; done); \
         echo @@units; systemctl show {properties} -- $names 2>/dev/null; \
         else echo @@unsupported; uname -s; fi'",
        properties = properties(&LIST_PROPERTIES),
    )
}

/// Whether `name` is a service's name and nothing else, so that it can go
/// into a command: systemd allows letters, digits and `:_.@-`, and `\` for
/// its escapes (「\x2d」).
pub fn valid_name(name: &str) -> bool {
    name.ends_with(".service")
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ":_.@-\\".contains(character))
        && !name.contains("\\\\")
}

/// `script` as root: as it is when the login is root, else through `sudo`
/// without a password, which fails at once where one is needed.
fn as_root(script: &str) -> String {
    format!("if test \"$(id -u)\" = 0; then {script}; else sudo -n {script}; fi")
}

/// What runs `command` on the service `name`, saying how it went in an
/// `@@status` line with `systemctl`'s complaint before it. `None` for a
/// name that is not one.
pub fn control_command(name: &str, command: ServiceCommand) -> Option<String> {
    valid_name(name).then(|| {
        let script = format!("systemctl {} -- \"{name}\"", command.verb());
        format!("sh -c '{} 2>&1; echo @@status $?'", as_root(&script))
    })
}

/// How a command went, from what [`control_command`] printed: why not, when
/// it did not.
pub fn controlled(output: &str) -> Result<(), Refusal> {
    let (said, status) = answer(output)?;
    if status == "0" {
        return Ok(());
    }
    Err(
        if said.contains("password is required")
            || said.contains("Interactive authentication required")
            || said.contains("Access denied")
            || said.contains("not in the sudoers")
        {
            Refusal::NeedsRoot
        } else if said.contains("command not found") && said.contains("sudo") {
            Refusal::NeedsRootNoSudo
        } else {
            Refusal::first_line(said, status)
        },
    )
}

/// What reads a service's state in full, for its details.
pub fn status_command(name: &str) -> Option<String> {
    valid_name(name).then(|| {
        format!(
            "sh -c 'export LC_ALL=C; systemctl show {} -- \"{name}\"'",
            properties(&STATUS_PROPERTIES)
        )
    })
}

/// The service's last 200 lines of journal, the newest last. The journal
/// is root's to read, besides some groups', so a login that is not root
/// asks `sudo` first and settles for what it may see.
pub fn log_command(name: &str) -> Option<String> {
    valid_name(name).then(|| {
        let journal = format!("journalctl -u \"{name}\" -n 200 --no-pager");
        format!(
            "sh -c 'export LC_ALL=C; if test \"$(id -u)\" = 0; then {journal}; \
             else sudo -n {journal} 2>/dev/null || {journal}; fi 2>&1'"
        )
    })
}

/// What the list's command printed.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    Table(ServiceTable),
    /// Not a host whose services systemd runs. Holds `uname -s` when the
    /// host has one: 「Linux」 without systemd, 「Darwin」.
    Unsupported(Option<String>),
}

pub fn parse(output: &str) -> Parsed {
    let mut sections: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut current = None;
    for line in output.lines() {
        if let Some(name) = line.strip_prefix("@@") {
            current = Some(name.trim());
            sections.entry(name.trim()).or_default();
        } else if let Some(name) = current {
            sections.entry(name).or_default().push(line);
        }
    }
    let section = |name: &str| sections.get(name).map(Vec::as_slice).unwrap_or_default();
    let first = |name: &str| {
        section(name)
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
    };
    if !sections.contains_key("units") {
        // A shell other than sh's (cmd.exe) prints nothing we know.
        return Parsed::Unsupported(first("unsupported").map(str::to_owned));
    }
    // 「systemd 249 (249.11-0ubuntu3.12)」.
    let version = first("version").map(|line| {
        line.split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    });
    let services = blocks(section("units"))
        .into_iter()
        .filter_map(|properties| {
            let property = |name: &str| properties.get(name).copied().unwrap_or_default();
            let name = property("Id");
            // A unit no file is found for is only worth a line when it
            // failed.
            let missing = property("LoadState") == "not-found";
            (name.ends_with(".service") && (!missing || property("ActiveState") == "failed")).then(
                || {
                    Service::new(
                        name,
                        property("Description"),
                        property("ActiveState"),
                        property("UnitFileState"),
                        property("FragmentPath"),
                    )
                },
            )
        })
        .collect();
    Parsed::Table(ServiceTable::new(
        services,
        version,
        first("state").map(str::to_owned),
    ))
}

/// `systemctl show`'s `Key=value` lines, a blank line between units.
fn blocks<'a>(lines: &[&'a str]) -> Vec<HashMap<&'a str, &'a str>> {
    let mut blocks = vec![HashMap::new()];
    for line in lines {
        match line.split_once('=') {
            Some((key, value)) => {
                blocks
                    .last_mut()
                    .expect("one at least")
                    .insert(key.trim(), value.trim());
            }
            None if line.trim().is_empty() => blocks.push(HashMap::new()),
            None => {}
        }
    }
    blocks.retain(|block| !block.is_empty());
    blocks
}

/// A service's details from what `status_command` printed.
pub fn parse_status(output: &str) -> Option<ServiceStatus> {
    let lines: Vec<&str> = output.lines().collect();
    let properties = blocks(&lines).into_iter().next()?;
    let property = |name: &str| {
        properties
            .get(name)
            .copied()
            .filter(|value| !value.is_empty() && *value != "[not set]")
    };
    // systemd writes an unset number as the largest one it has.
    let number = |name: &str| {
        property(name)
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value != u64::MAX)
    };
    Some(ServiceStatus {
        description: property("Description").unwrap_or_default().to_owned(),
        load: property("LoadState").unwrap_or_default().to_owned(),
        active: property("ActiveState").unwrap_or_default().to_owned(),
        sub: property("SubState").unwrap_or_default().to_owned(),
        file_state: property("UnitFileState").unwrap_or_default().to_owned(),
        main_pid: number("MainPID")
            .filter(|pid| *pid != 0)
            .map(|pid| pid as u32),
        memory: number("MemoryCurrent"),
        tasks: number("TasksCurrent"),
        restarts: number("NRestarts"),
        exit_status: property("ExecMainStatus").and_then(|value| value.parse().ok()),
        started: property("ActiveEnterTimestamp").map(str::to_owned),
        stopped: property("InactiveEnterTimestamp").map(str::to_owned),
        path: property("FragmentPath").map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
@@version
systemd 249 (249.11-0ubuntu3.12)
+PAM +AUDIT +SELINUX
@@state
degraded
@@units
Id=socialc.service
Description=Social Callback Proxy Service
ActiveState=active
UnitFileState=enabled
FragmentPath=/etc/systemd/system/socialc.service
LoadState=loaded

Id=apport.service
Description=LSB: automatic crash report generation
ActiveState=active
UnitFileState=generated
FragmentPath=/run/systemd/generator.late/apport.service
LoadState=loaded

Id=auditd.service
Description=auditd.service
ActiveState=inactive
UnitFileState=
FragmentPath=
LoadState=not-found

Id=certbot.service
Description=Certbot
ActiveState=failed
UnitFileState=static
FragmentPath=/lib/systemd/system/certbot.service
LoadState=loaded
";

    #[test]
    fn systemctl_show_gives_the_services_but_those_without_a_file() {
        let Parsed::Table(table) = parse(LIST) else {
            panic!("not a table");
        };
        assert_eq!(table.version(), Some("systemd 249"));
        assert_eq!(table.state(), Some("degraded"));
        let services: Vec<(&str, ActiveState, &str, bool)> = table
            .services()
            .iter()
            .map(|service| {
                (
                    service.name.as_str(),
                    service.active,
                    service.file_state.as_str(),
                    service.custom,
                )
            })
            .collect();
        assert_eq!(
            services,
            [
                ("apport.service", ActiveState::Active, "generated", false),
                ("certbot.service", ActiveState::Failed, "static", false),
                ("socialc.service", ActiveState::Active, "enabled", true),
            ]
        );
        assert_eq!(table.counts(""), [3, 2, 0, 1]);
        assert_eq!(table.rows(ServiceFilter::All, "").len(), 5);
    }

    #[test]
    fn a_host_without_systemd_says_what_it_is() {
        assert_eq!(
            parse("@@unsupported\nLinux\n"),
            Parsed::Unsupported(Some("Linux".into()))
        );
        assert_eq!(parse(""), Parsed::Unsupported(None));
    }

    #[test]
    fn details_leave_out_what_systemd_has_not_set() {
        let status = parse_status(
            "Id=socialc.service\nDescription=Social Callback Proxy Service\nLoadState=loaded\n\
             ActiveState=active\nSubState=running\nUnitFileState=enabled\n\
             FragmentPath=/etc/systemd/system/socialc.service\nMainPID=781\n\
             MemoryCurrent=1990656\nTasksCurrent=5\nNRestarts=0\nExecMainStatus=0\n\
             ActiveEnterTimestamp=Tue 2026-09-15 17:49:07 CST\nInactiveEnterTimestamp=\n",
        )
        .expect("details");
        assert_eq!(status.main_pid, Some(781));
        assert_eq!(status.memory, Some(1_990_656));
        assert_eq!(status.tasks, Some(5));
        assert_eq!(
            status.started.as_deref(),
            Some("Tue 2026-09-15 17:49:07 CST")
        );
        assert_eq!(status.stopped, None);

        let stopped = parse_status(
            "Id=a.service\nMainPID=0\nMemoryCurrent=[not set]\nTasksCurrent=18446744073709551615\n",
        )
        .expect("details");
        assert_eq!(
            (stopped.main_pid, stopped.memory, stopped.tasks),
            (None, None, None)
        );
    }

    #[test]
    fn only_a_services_name_goes_into_a_command() {
        assert!(valid_name("nginx.service"));
        assert!(valid_name("getty@tty1.service"));
        assert!(valid_name("systemd-fsck@dev-disk-by\\x2duuid-1234.service"));
        assert!(!valid_name("nginx"));
        assert!(!valid_name("a;reboot.service"));
        assert!(!valid_name("a b.service"));
        assert!(!valid_name("$(reboot).service"));
        assert_eq!(control_command("a\"b.service", ServiceCommand::Stop), None);
        assert_eq!(
            control_command("nginx.service", ServiceCommand::Restart).as_deref(),
            Some(
                "sh -c 'if test \"$(id -u)\" = 0; then systemctl restart -- \"nginx.service\"; \
                 else sudo -n systemctl restart -- \"nginx.service\"; fi 2>&1; echo @@status $?'"
            )
        );
    }

    #[test]
    fn a_command_says_why_it_did_not_run() {
        assert_eq!(controlled("@@status 0\n"), Ok(()));
        assert_eq!(
            controlled("sudo: a password is required\n@@status 1\n"),
            Err(Refusal::NeedsRoot)
        );
        assert_eq!(
            controlled(
                "Job for nginx.service failed because the control process exited with error code.\n\
                 See \"systemctl status nginx.service\" and \"journalctl -xeu nginx.service\" for details.\n\
                 @@status 1\n"
            ),
            Err(Refusal::Said(
                "Job for nginx.service failed because the control process exited with error code."
                    .into()
            ))
        );
        assert_eq!(controlled(""), Err(Refusal::NoAnswer));
    }

    fn scripts() -> Vec<String> {
        vec![
            command(),
            control_command("getty@tty1.service", ServiceCommand::Stop).unwrap(),
            status_command("nginx.service").unwrap(),
            log_command("nginx.service").unwrap(),
        ]
    }

    #[test]
    fn the_commands_survive_any_login_shell() {
        for command in scripts() {
            let script = crate::testing::script(&command);
            assert!(!script.contains('\''), "{script}");
            assert!(!script.contains('!'), "{script}");
            assert!(!script.contains('\n'), "{script}");
            assert!(!script.contains("\\\\"), "{script}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_are_valid_sh() {
        for command in scripts() {
            let script = crate::testing::script(&command);
            assert!(crate::testing::sh_accepts(script), "{script}");
        }
    }

    /// The list's script, run by this machine's `sh` with a `systemctl`
    /// stood in for, asks `systemctl show` for the right services.
    #[cfg(unix)]
    #[test]
    fn the_script_shows_every_service_but_templates() {
        let tools = crate::testing::Tools::new();
        tools.tool(
            "systemctl",
            "\
             case \"$1\" in\n\
             --version) echo 'systemd 249 (249.11)';;\n\
             is-system-running) echo running;;\n\
             list-unit-files) printf '%s\\n' 'ssh.service enabled enabled' 'getty@.service enabled enabled' 'sshd.service alias -';;\n\
             list-units) printf '%s\\n' 'getty@tty1.service loaded active running Getty on tty1' 'ssh.service loaded active running OpenBSD Secure Shell server';;\n\
             show) shift; while test \"$1\" = -p; do shift 2; done; shift; for unit in \"$@\"; do \
             id=$unit; test $unit = sshd.service && id=ssh.service; \
             printf 'Id=%s\\nDescription=%s\\nActiveState=active\\nUnitFileState=enabled\\nFragmentPath=/lib/systemd/system/%s\\nLoadState=loaded\\n\\n' $id $id $id; done;;\n\
             esac\n",
        );

        // A host systemd runs has the folder; this machine may not.
        let command = command().replace("/run/systemd/system", &tools.path());
        let output = tools.sh(crate::testing::script(&command));
        let Parsed::Table(table) = parse(&output) else {
            panic!("not a table");
        };
        let names: Vec<&str> = table
            .services()
            .iter()
            .map(|service| service.name.as_str())
            .collect();
        // The template is left out, and the alias is ssh itself.
        assert_eq!(names, ["getty@tty1.service", "ssh.service"]);
        assert_eq!(table.state(), Some("running"));
    }

    fn table() -> ServiceTable {
        ServiceTable::new(
            vec![
                Service::new(
                    "socialc.service",
                    "Social Callback Proxy Service",
                    "active",
                    "enabled",
                    "/etc/systemd/system/socialc.service",
                ),
                Service::new(
                    "ssh.service",
                    "OpenBSD Secure Shell server",
                    "active",
                    "enabled",
                    "/lib/systemd/system/ssh.service",
                ),
                Service::new(
                    "apport.service",
                    "LSB: automatic crash report generation",
                    "active",
                    "generated",
                    "/run/systemd/generator.late/apport.service",
                ),
                Service::new(
                    "ModemManager.service",
                    "Modem Manager",
                    "inactive",
                    "disabled",
                    "/lib/systemd/system/ModemManager.service",
                ),
                Service::new(
                    "certbot.service",
                    "Certbot",
                    "failed",
                    "static",
                    "/etc/systemd/system/certbot.service",
                ),
                // Read twice under two names, once as itself.
                Service::new(
                    "ssh.service",
                    "OpenBSD Secure Shell server",
                    "active",
                    "enabled",
                    "/lib/systemd/system/ssh.service",
                ),
            ],
            Some("systemd 249".into()),
            Some("degraded".into()),
        )
    }

    fn names(table: &ServiceTable, rows: &[ServiceRow]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                ServiceRow::Group {
                    custom: true,
                    count,
                } => format!("自定义服务 {count}"),
                ServiceRow::Group {
                    custom: false,
                    count,
                } => format!("系统服务 {count}"),
                ServiceRow::Service(index) => table.services()[*index].name.clone(),
            })
            .collect()
    }

    #[test]
    fn the_administrators_services_come_first_under_each_tab() {
        let table = table();
        assert!(table.degraded());
        assert_eq!(table.counts(""), [5, 3, 1, 1]);
        assert_eq!(
            names(&table, &table.rows(ServiceFilter::All, "")),
            [
                "自定义服务 2",
                "certbot.service",
                "socialc.service",
                "系统服务 3",
                "ModemManager.service",
                "apport.service",
                "ssh.service",
            ]
        );
        assert_eq!(
            names(&table, &table.rows(ServiceFilter::Running, "")),
            [
                "自定义服务 1",
                "socialc.service",
                "系统服务 2",
                "apport.service",
                "ssh.service",
            ]
        );
        assert_eq!(
            names(&table, &table.rows(ServiceFilter::Failed, "")),
            ["自定义服务 1", "certbot.service"]
        );
    }

    #[test]
    fn the_search_finds_names_and_descriptions() {
        let table = table();
        assert_eq!(
            names(&table, &table.rows(ServiceFilter::All, " SECURE ")),
            ["系统服务 1", "ssh.service"]
        );
        assert_eq!(
            names(&table, &table.rows(ServiceFilter::All, "modem")),
            ["系统服务 1", "ModemManager.service"]
        );
        assert_eq!(table.counts("cert"), [1, 0, 0, 1]);
        assert!(table.rows(ServiceFilter::Running, "cert").is_empty());
    }

    #[test]
    fn a_service_offers_what_its_state_allows() {
        let table = table();
        let service = |name: &str| table.service(name).expect(name);
        let ssh = service("ssh.service");
        assert_eq!(
            ssh.commands(),
            [ServiceCommand::Stop, ServiceCommand::Restart]
        );
        assert_eq!(ssh.boot_command(), Some(ServiceCommand::Disable));
        let modem = service("ModemManager.service");
        assert_eq!(modem.commands(), [ServiceCommand::Start]);
        assert_eq!(modem.boot_command(), Some(ServiceCommand::Enable));
        // Neither a static unit nor a generated one can be enabled.
        assert_eq!(service("certbot.service").boot_command(), None);
        assert_eq!(service("apport.service").boot_command(), None);
        assert_eq!(
            service("certbot.service").commands(),
            [ServiceCommand::Start]
        );
    }
}
