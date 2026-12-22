//! What Docker's containers, volumes, images and networks are called and
//! how their details read. What a host is asked and what its answers say is
//! the monitor core's (`shellrs_monitor::docker`).

use gpui_kit::SharedString;
use shellrs_monitor::docker::{self, DetailValue, Field, RowLabel, Section, Usage};
pub use shellrs_monitor::docker::{
    Container, ContainerCommand, ContainerState, DetailSection, DockerObject, DockerRow, DockerTab,
    DockerTable, Project, SectionBody,
};

use crate::i18n::{t, tn};
use crate::shared::format_bytes;

/// Its name, as the panel and the dialogs show it.
pub trait Label {
    fn label(self) -> SharedString;
}

impl Label for ContainerState {
    fn label(self) -> SharedString {
        match self {
            ContainerState::Running => t!("docker.state.running"),
            ContainerState::Paused => t!("docker.state.paused"),
            ContainerState::Restarting => t!("docker.state.restarting"),
            ContainerState::Created => t!("docker.state.created"),
            ContainerState::Exited => t!("docker.state.exited"),
            ContainerState::Dead => t!("docker.state.dead"),
            ContainerState::Removing => t!("docker.state.removing"),
        }
    }
}

impl Label for ContainerCommand {
    fn label(self) -> SharedString {
        match self {
            ContainerCommand::Start => t!("docker.command.start"),
            ContainerCommand::Stop => t!("docker.command.stop"),
            ContainerCommand::Restart => t!("docker.command.restart"),
        }
    }
}

impl Label for DockerObject {
    fn label(self) -> SharedString {
        match self {
            DockerObject::Container => t!("docker.object.container"),
            DockerObject::Image => t!("docker.object.image"),
            DockerObject::Volume => t!("docker.object.volume"),
            DockerObject::Network => t!("docker.object.network"),
        }
    }
}

impl Label for DockerTab {
    fn label(self) -> SharedString {
        match self {
            DockerTab::Containers => t!("docker.tab.containers"),
            DockerTab::Volumes => t!("docker.tab.volumes"),
            DockerTab::Images => t!("docker.tab.images"),
            DockerTab::Networks => t!("docker.tab.networks"),
        }
    }
}

/// What a container command is run on, for the question and the
/// notification: 「容器“web”」, 「项目“php-56”」.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContainerSubject {
    /// One container, by name.
    Container(String),
    /// A compose project's containers, by the project's name.
    Project(String),
}

impl ContainerSubject {
    pub fn name(&self) -> &str {
        match self {
            Self::Container(name) | Self::Project(name) => name,
        }
    }
}

/// How a tag reads: what is in use stands out, the rest is quiet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Quiet,
}

/// A volume, an image or a network as its card and its details show it.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectSummary {
    pub object: DockerObject,
    /// What Docker knows it by, for its commands: the ID, a volume's name.
    pub id: String,
    pub name: String,
    /// A line about it: 「local · /var/lib/docker/volumes/data/_data」.
    pub detail: String,
    pub tag: Option<(String, Tone)>,
    /// Whether it can be removed, and why not.
    pub removable: Result<(), SharedString>,
    /// The containers using it, by name.
    pub used_by: Vec<String>,
}

impl From<docker::ObjectSummary> for ObjectSummary {
    fn from(summary: docker::ObjectSummary) -> Self {
        let (tag, removable) = match summary.usage {
            // An image nothing runs is nothing to remark on.
            Usage::Unused if summary.object == DockerObject::Image => (None, Ok(())),
            Usage::Unused => (
                Some((t!("docker.object.unused").into(), Tone::Quiet)),
                Ok(()),
            ),
            Usage::InUse => (
                Some((t!("docker.object.in_use").into(), Tone::Good)),
                Err(t!("docker.object.in_use_by_containers")),
            ),
            Usage::Containers(count) => (
                Some((tn!("docker.network.containers", count).into(), Tone::Good)),
                Err(t!("docker.network.in_use")),
            ),
            Usage::Builtin => (
                Some((t!("docker.network.builtin").into(), Tone::Quiet)),
                Err(t!("docker.network.builtin_kept")),
            ),
        };
        Self {
            object: summary.object,
            id: summary.id,
            name: summary
                .name
                .unwrap_or_else(|| t!("docker.image.unnamed").into()),
            detail: summary.detail,
            tag,
            removable,
            used_by: summary.used_by,
        }
    }
}

/// What a section's lines are found by, 「basics」, and its heading.
pub fn section_words(section: Section) -> (&'static str, SharedString) {
    match section {
        Section::Basics => ("basics", t!("docker.section.basics")),
        Section::Ports => ("ports", t!("docker.section.ports")),
        Section::Mounts => ("mounts", t!("docker.section.mounts")),
        Section::Config => ("config", t!("docker.section.config")),
        Section::Environment => ("environment", t!("docker.section.environment")),
        Section::Users => ("users", t!("docker.section.users")),
        Section::Subnets => ("subnets", t!("docker.section.subnets")),
        Section::Containers => ("containers", t!("docker.section.containers")),
        Section::Options => ("options", t!("docker.section.options")),
        Section::Labels => ("labels", t!("docker.section.labels")),
    }
}

/// What a line of details is found by, 「mountpoint」, and its label; the
/// host's own as it is for both.
pub fn label_words(label: &RowLabel) -> (&str, SharedString) {
    let field = match label {
        RowLabel::Raw(label) => return (label, label.clone().into()),
        RowLabel::Field(field) => field,
    };
    match field {
        Field::Name => ("name", t!("docker.field.name")),
        Field::Image => ("image", t!("docker.field.image")),
        Field::Created => ("created", t!("docker.field.created")),
        Field::Entrypoint => ("entrypoint", t!("docker.field.entrypoint")),
        Field::Command => ("command", t!("docker.field.command")),
        Field::Driver => ("driver", t!("docker.field.driver")),
        Field::Mountpoint => ("mountpoint", t!("docker.field.mountpoint")),
        Field::Scope => ("scope", t!("docker.field.scope")),
        Field::Tags => ("tags", t!("docker.field.tags")),
        Field::Digests => ("digests", t!("docker.field.digests")),
        Field::Size => ("size", t!("docker.field.size")),
        Field::Platform => ("platform", t!("docker.field.platform")),
        Field::Layers => ("layers", t!("docker.field.layers")),
        Field::Author => ("author", t!("docker.field.author")),
        Field::WorkingDir => ("working_dir", t!("docker.field.working_dir")),
        Field::User => ("user", t!("docker.field.user")),
        Field::ExposedPorts => ("exposed_ports", t!("docker.field.exposed_ports")),
        Field::Internal => ("internal", t!("docker.field.internal")),
    }
}

/// A line's value: 「—」 for an empty one.
pub fn value_text(value: &DetailValue) -> SharedString {
    match value {
        DetailValue::Text(text) if text.is_empty() => "—".into(),
        DetailValue::Text(text) => text.clone().into(),
        DetailValue::Flag(true) => t!("docker.value.yes"),
        DetailValue::Flag(false) => t!("docker.value.no"),
        DetailValue::Bytes(bytes) => format_bytes(*bytes).into(),
        DetailValue::ReadOnly(path) => t!("docker.mount.read_only", path = path),
        DetailValue::Gateway(address) => t!("docker.network.gateway", address = address),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(object: DockerObject, name: Option<&str>, usage: Usage) -> ObjectSummary {
        docker::ObjectSummary {
            object,
            id: "id".into(),
            name: name.map(str::to_owned),
            detail: "local".into(),
            usage,
            used_by: Vec::new(),
        }
        .into()
    }

    #[test]
    fn a_card_says_what_is_in_use_and_what_can_go() {
        let data = summary(DockerObject::Volume, Some("web-data"), Usage::InUse);
        assert_eq!(data.tag, Some(("使用中".into(), Tone::Good)));
        assert_eq!(data.removable, Err("有容器在用，不能删除".into()));
        let old = summary(DockerObject::Volume, Some("old-data"), Usage::Unused);
        assert_eq!(old.tag, Some(("未使用".into(), Tone::Quiet)));
        assert_eq!(old.removable, Ok(()));
        let dangling = summary(DockerObject::Image, None, Usage::Unused);
        assert_eq!(dangling.name, "未命名镜像");
        assert_eq!(dangling.tag, None);
        assert_eq!(
            summary(DockerObject::Network, Some("bridge"), Usage::Builtin).removable,
            Err("Docker 自带的网络，不能删除".into())
        );
        assert_eq!(
            summary(
                DockerObject::Network,
                Some("web_default"),
                Usage::Containers(1)
            )
            .tag,
            Some(("1 个容器".into(), Tone::Good))
        );
    }

    #[test]
    fn a_value_reads_in_words() {
        assert_eq!(value_text(&String::new().into()), "—");
        assert_eq!(value_text(&DetailValue::Flag(false)), "否");
        assert_eq!(value_text(&DetailValue::Bytes(10_072)), "9.84 KB");
        assert_eq!(
            value_text(&DetailValue::ReadOnly("/etc/localtime".into())),
            "/etc/localtime（只读）"
        );
        assert_eq!(
            value_text(&DetailValue::Gateway("172.18.0.1".into())),
            "网关 172.18.0.1"
        );
        assert_eq!(
            label_words(&RowLabel::Field(Field::Mountpoint)),
            ("mountpoint", "挂载点".into())
        );
    }
}
