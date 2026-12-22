//! Docker: a host's containers by compose project, its volumes, images and
//! networks, read and run with the desktop's own commands over the
//! terminal's connection (`Connection::exec`).

use shellrs_monitor::docker::{self, Complaint, DetailValue, Parsed, RowLabel, SectionBody, Usage};

/// What a container is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ContainerState {
    Running,
    Paused,
    Restarting,
    Created,
    Exited,
    Dead,
    Removing,
}

impl From<docker::ContainerState> for ContainerState {
    fn from(state: docker::ContainerState) -> Self {
        match state {
            docker::ContainerState::Running => Self::Running,
            docker::ContainerState::Paused => Self::Paused,
            docker::ContainerState::Restarting => Self::Restarting,
            docker::ContainerState::Created => Self::Created,
            docker::ContainerState::Exited => Self::Exited,
            docker::ContainerState::Dead => Self::Dead,
            docker::ContainerState::Removing => Self::Removing,
        }
    }
}

/// What can be done to containers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ContainerCommand {
    Start,
    Stop,
    Restart,
}

impl From<ContainerCommand> for docker::ContainerCommand {
    fn from(command: ContainerCommand) -> Self {
        match command {
            ContainerCommand::Start => Self::Start,
            ContainerCommand::Stop => Self::Stop,
            ContainerCommand::Restart => Self::Restart,
        }
    }
}

/// What kind of thing a command is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerObject {
    Container,
    Image,
    Volume,
    Network,
}

impl From<docker::DockerObject> for DockerObject {
    fn from(object: docker::DockerObject) -> Self {
        match object {
            docker::DockerObject::Container => Self::Container,
            docker::DockerObject::Image => Self::Image,
            docker::DockerObject::Volume => Self::Volume,
            docker::DockerObject::Network => Self::Network,
        }
    }
}

impl From<DockerObject> for docker::DockerObject {
    fn from(object: DockerObject) -> Self {
        match object {
            DockerObject::Container => Self::Container,
            DockerObject::Image => Self::Image,
            DockerObject::Volume => Self::Volume,
            DockerObject::Network => Self::Network,
        }
    }
}

/// A container as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DockerContainer {
    /// The full ID, for its commands.
    pub id: String,
    pub name: String,
    /// As it was run: 「nginx:1.27」.
    pub image: String,
    pub state: ContainerState,
    /// It stops and restarts, rather than starts; only one that is not up
    /// can be removed.
    pub up: bool,
    /// 「56000→9000/tcp」, empty with none published.
    pub ports: String,
}

impl From<&docker::Container> for DockerContainer {
    fn from(container: &docker::Container) -> Self {
        Self {
            id: container.id.clone(),
            name: container.name.clone(),
            image: container.image.clone(),
            state: container.state.into(),
            up: container.state.is_up(),
            ports: container.ports.clone(),
        }
    }
}

/// A compose project and its containers, by name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DockerProject {
    pub name: String,
    /// Where its files are on the host.
    pub working_dir: Option<String>,
    pub containers: Vec<DockerContainer>,
    /// How many of them are up.
    pub running: u32,
    /// Whether its containers show until folded or unfolded by hand.
    pub unfolded_at_first: bool,
}

/// What uses a volume, an image or a network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerUsage {
    /// No container: only then can it be removed.
    Unused,
    /// Containers use the volume or the image, running or not.
    InUse,
    /// So many containers are on the network.
    Containers { count: u32 },
    /// The network is one Docker makes itself.
    Builtin,
}

/// A volume, an image or a network as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DockerItem {
    pub object: DockerObject,
    /// What its commands take: the ID, a volume's name, an image's tag.
    pub id: String,
    /// `None` for an image without a name.
    pub name: Option<String>,
    /// 「local · /var/lib/docker/volumes/data/_data」.
    pub detail: String,
    pub usage: DockerUsage,
    /// The containers using it, by name, for [`parse_docker_details`].
    pub used_by: Vec<String>,
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

impl From<docker::ObjectSummary> for DockerItem {
    fn from(summary: docker::ObjectSummary) -> Self {
        Self {
            object: summary.object.into(),
            id: summary.id,
            name: summary.name,
            detail: summary.detail,
            usage: match summary.usage {
                Usage::Unused => DockerUsage::Unused,
                Usage::InUse => DockerUsage::InUse,
                Usage::Containers(containers) => DockerUsage::Containers {
                    count: count(containers),
                },
                Usage::Builtin => DockerUsage::Builtin,
            },
            used_by: summary.used_by,
        }
    }
}

/// Why Docker did not answer, or did not do what a command was for; the
/// app words it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerRefusal {
    /// The output does not end as the command makes it: cut short, or no
    /// `sh` there to run it.
    NoAnswer,
    /// The login is neither root nor in the `docker` group, and `sudo` asks
    /// for a password.
    NoPermission,
    /// The engine is not running.
    NotRunning,
    /// What Docker said, in its own words.
    Said { words: String },
    /// Docker said nothing: the status it exited with.
    Status { status: String },
}

impl From<Complaint> for DockerRefusal {
    fn from(complaint: Complaint) -> Self {
        match complaint {
            Complaint::NoAnswer => Self::NoAnswer,
            Complaint::NoPermission => Self::NoPermission,
            Complaint::NotRunning => Self::NotRunning,
            Complaint::Said(words) => Self::Said { words },
            Complaint::Status(status) => Self::Status { status },
        }
    }
}

/// What the command printed, as [`parse_docker`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerReading {
    Engine {
        /// 「26.0.0」.
        version: Option<String>,
        /// Compose's: 「v2.25.0」.
        compose: Option<String>,
        /// By name, as everything here.
        projects: Vec<DockerProject>,
        /// The containers of no project.
        standalone: Vec<DockerContainer>,
        volumes: Vec<DockerItem>,
        images: Vec<DockerItem>,
        networks: Vec<DockerItem>,
    },
    /// Docker is there, but would not answer.
    Unreachable { why: DockerRefusal },
    /// No `docker` on the host.
    Missing,
    /// Not a host with a shell the command can run in.
    Unsupported,
}

/// Which part of the details a section is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerSection {
    Basics,
    Ports,
    Mounts,
    /// How an image starts.
    Config,
    Environment,
    /// The containers using a volume or an image.
    Users,
    Subnets,
    /// The containers running on a network.
    Containers,
    Options,
    Labels,
}

impl From<docker::Section> for DockerSection {
    fn from(section: docker::Section) -> Self {
        match section {
            docker::Section::Basics => Self::Basics,
            docker::Section::Ports => Self::Ports,
            docker::Section::Mounts => Self::Mounts,
            docker::Section::Config => Self::Config,
            docker::Section::Environment => Self::Environment,
            docker::Section::Users => Self::Users,
            docker::Section::Subnets => Self::Subnets,
            docker::Section::Containers => Self::Containers,
            docker::Section::Options => Self::Options,
            docker::Section::Labels => Self::Labels,
        }
    }
}

/// What a line of the details is labelled with, for the app to word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerField {
    Name,
    Image,
    Created,
    Entrypoint,
    Command,
    Driver,
    Mountpoint,
    Scope,
    Tags,
    Digests,
    Size,
    Platform,
    Layers,
    Author,
    WorkingDir,
    User,
    ExposedPorts,
    /// Whether a network is cut off from the outside.
    Internal,
}

impl From<docker::Field> for DockerField {
    fn from(field: docker::Field) -> Self {
        match field {
            docker::Field::Name => Self::Name,
            docker::Field::Image => Self::Image,
            docker::Field::Created => Self::Created,
            docker::Field::Entrypoint => Self::Entrypoint,
            docker::Field::Command => Self::Command,
            docker::Field::Driver => Self::Driver,
            docker::Field::Mountpoint => Self::Mountpoint,
            docker::Field::Scope => Self::Scope,
            docker::Field::Tags => Self::Tags,
            docker::Field::Digests => Self::Digests,
            docker::Field::Size => Self::Size,
            docker::Field::Platform => Self::Platform,
            docker::Field::Layers => Self::Layers,
            docker::Field::Author => Self::Author,
            docker::Field::WorkingDir => Self::WorkingDir,
            docker::Field::User => Self::User,
            docker::Field::ExposedPorts => Self::ExposedPorts,
            docker::Field::Internal => Self::Internal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerLabel {
    Field {
        field: DockerField,
    },
    /// Shown as it is: a port, a path, a label's key, 「ID」.
    Raw {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerValue {
    /// As Docker says it; empty when it says nothing.
    Text {
        text: String,
    },
    Flag {
        on: bool,
    },
    Bytes {
        bytes: u64,
    },
    /// Where in the container something is mounted that it cannot write.
    ReadOnly {
        path: String,
    },
    /// A subnet's gateway.
    Gateway {
        address: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DockerRow {
    pub label: DockerLabel,
    pub value: DockerValue,
}

/// What a section holds; each may be empty.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DockerBody {
    Rows {
        rows: Vec<DockerRow>,
    },
    /// Names, one a line.
    Names {
        names: Vec<String>,
    },
    /// Lines for a fixed-width face: the environment.
    Lines {
        lines: Vec<String>,
    },
}

/// A part of something's details, under its heading.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DockerDetails {
    pub section: DockerSection,
    pub body: DockerBody,
}

impl From<docker::DetailSection> for DockerDetails {
    fn from(section: docker::DetailSection) -> Self {
        let row = |(label, value)| DockerRow {
            label: match label {
                RowLabel::Field(field) => DockerLabel::Field {
                    field: field.into(),
                },
                RowLabel::Raw(text) => DockerLabel::Raw { text },
            },
            value: match value {
                DetailValue::Text(text) => DockerValue::Text { text },
                DetailValue::Flag(on) => DockerValue::Flag { on },
                DetailValue::Bytes(bytes) => DockerValue::Bytes { bytes },
                DetailValue::ReadOnly(path) => DockerValue::ReadOnly { path },
                DetailValue::Gateway(address) => DockerValue::Gateway { address },
            },
        };
        Self {
            section: section.section.into(),
            body: match section.body {
                SectionBody::Rows(rows) => DockerBody::Rows {
                    rows: rows.into_iter().map(row).collect(),
                },
                SectionBody::List(names) => DockerBody::Names { names },
                SectionBody::Text(lines) => DockerBody::Lines { lines },
            },
        }
    }
}

/// What Docker runs on the host for the lists.
#[uniffi::export]
pub fn docker_command() -> String {
    docker::command()
}

/// What [`docker_command`] printed: a line for each container and image, so
/// call it off the main thread.
#[uniffi::export]
pub fn parse_docker(output: Vec<u8>) -> DockerReading {
    let table = match docker::parse(&String::from_utf8_lossy(&output)) {
        Parsed::Table(table) => table,
        Parsed::Unreachable(why) => return DockerReading::Unreachable { why: why.into() },
        Parsed::Missing(_) => return DockerReading::Missing,
        Parsed::Unsupported => return DockerReading::Unsupported,
    };
    let containers = table.containers();
    DockerReading::Engine {
        version: table.version.clone(),
        compose: table.compose.clone(),
        projects: table
            .projects()
            .iter()
            .map(|project| DockerProject {
                name: project.name.clone(),
                working_dir: project.working_dir.clone(),
                containers: project
                    .containers
                    .iter()
                    .map(|&index| (&containers[index]).into())
                    .collect(),
                running: count(project.running),
                unfolded_at_first: project.unfolded_at_first(),
            })
            .collect(),
        standalone: containers
            .iter()
            .filter(|container| container.project.is_none())
            .map(Into::into)
            .collect(),
        volumes: table
            .volumes()
            .iter()
            .map(|each| each.summary().into())
            .collect(),
        images: table
            .images()
            .iter()
            .map(|each| each.summary().into())
            .collect(),
        networks: table
            .networks()
            .iter()
            .map(|each| each.summary().into())
            .collect(),
    }
}

/// What starts, stops or restarts the containers `ids`; `None`, as from
/// those below, for an ID that is not one. What it prints goes to
/// [`docker_refusal`]. Stopping can take ten seconds: run it with
/// [`exec_within`](crate::Connection::exec_within).
#[uniffi::export]
pub fn docker_control_command(ids: Vec<String>, command: ContainerCommand) -> Option<String> {
    docker::control_command(&ids, command.into())
}

/// What removes a container, an image, a volume or a network, never by
/// force. What it prints goes to [`docker_refusal`].
#[uniffi::export]
pub fn docker_remove_command(object: DockerObject, id: String) -> Option<String> {
    docker::remove_command(object.into(), &id)
}

/// How many seconds [`exec_within`](crate::Connection::exec_within) should
/// give [`docker_control_command`] on this many containers, or
/// [`docker_remove_command`] with 0. A command that outlasts them may well
/// still be running: say that, not that it failed.
#[uniffi::export]
pub fn docker_patience_seconds(containers: u32) -> u32 {
    let patience = docker::patience(containers as usize).as_secs();
    patience.try_into().unwrap_or(u32::MAX)
}

/// Why [`docker_control_command`] or [`docker_remove_command`] did not do
/// it, from what it printed; `None` when it did.
#[uniffi::export]
pub fn docker_refusal(output: Vec<u8>) -> Option<DockerRefusal> {
    docker::done(&String::from_utf8_lossy(&output))
        .err()
        .map(Into::into)
}

/// What reads one of them in full, for [`parse_docker_details`].
#[uniffi::export]
pub fn docker_inspect_command(object: DockerObject, id: String) -> Option<String> {
    docker::inspect_command(object.into(), &id)
}

/// The details from what [`docker_inspect_command`] printed, in the order
/// they are shown; `None` once it is gone. `used_by`: the item's, empty for
/// a container.
#[uniffi::export]
pub fn parse_docker_details(
    object: DockerObject,
    output: Vec<u8>,
    used_by: Vec<String>,
) -> Option<Vec<DockerDetails>> {
    let sections =
        docker::parse_details(object.into(), &String::from_utf8_lossy(&output), &used_by)?;
    Some(sections.into_iter().map(Into::into).collect())
}

/// What prints a container's last 200 lines of output with their times,
/// the newest last.
#[uniffi::export]
pub fn docker_logs_command(id: String) -> Option<String> {
    docker::logs_command(&id)
}
