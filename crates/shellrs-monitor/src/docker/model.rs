//! What a reading of a host's Docker holds: containers grouped by their
//! compose project, volumes, images and networks.

use std::collections::BTreeMap;

/// What a container is doing, as `docker ps` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerState {
    Running,
    Paused,
    Restarting,
    Created,
    Exited,
    Dead,
    Removing,
}

impl ContainerState {
    /// `docker ps`'s `State`, or, from a Docker before 20.10 without one,
    /// its `Status`: 「Up 3 days」「Exited (0) 2 hours ago」.
    pub fn parse(state: &str, status: &str) -> Self {
        match state {
            "running" => ContainerState::Running,
            "paused" => ContainerState::Paused,
            "restarting" => ContainerState::Restarting,
            "created" => ContainerState::Created,
            "exited" => ContainerState::Exited,
            "dead" => ContainerState::Dead,
            "removing" => ContainerState::Removing,
            _ if status.starts_with("Up") && status.contains("(Paused)") => ContainerState::Paused,
            _ if status.starts_with("Up") => ContainerState::Running,
            _ if status.starts_with("Restarting") => ContainerState::Restarting,
            _ if status.starts_with("Created") => ContainerState::Created,
            _ if status.starts_with("Dead") => ContainerState::Dead,
            _ if status.starts_with("Removal") => ContainerState::Removing,
            _ => ContainerState::Exited,
        }
    }

    /// Whether it is up: what stops and restarts, rather than starts.
    pub fn is_up(self) -> bool {
        matches!(
            self,
            ContainerState::Running | ContainerState::Paused | ContainerState::Restarting
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    /// The full ID.
    pub id: String,
    pub name: String,
    /// As it was run: 「nginx:1.27」, 「hello-world」.
    pub image: String,
    pub state: ContainerState,
    /// 「56000→9000/tcp, :::56000→9000/tcp」, empty with none published.
    pub ports: String,
    /// The compose project it belongs to, and that project's directory.
    pub project: Option<String>,
    pub working_dir: Option<String>,
    /// The volumes (by name) and host paths mounted into it.
    pub mounts: Vec<String>,
    pub networks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    /// The containers it is mounted into, running or not, by name: Docker
    /// will not remove it while there are any.
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// 「4a3b5c6d7e8f」. Not unique in the list: an image tagged twice is
    /// two of its lines, one per tag.
    pub id: String,
    /// What a command names this line by, unique in the list: 「nginx:1.27」,
    /// or the ID for an image without a tag. Removing a tag removes the
    /// image only with its last one, as `docker rmi nginx:1.27` does.
    pub key: String,
    /// 「nginx:1.27」, `None` for a dangling image (「<none>」).
    pub reference: Option<String>,
    /// 「187.69 MB」.
    pub size: String,
    /// 「2026-09-07」.
    pub created: String,
    /// The containers made from it, by name.
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    /// The containers attached to it, by name.
    pub used_by: Vec<String>,
}

impl Network {
    /// One of the three Docker makes itself, which cannot be removed.
    pub fn builtin(&self) -> bool {
        matches!(self.name.as_str(), "bridge" | "host" | "none")
    }
}

/// A compose project: the containers sharing its label.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    pub working_dir: Option<String>,
    /// By their place in `DockerTable::containers`, by name.
    pub containers: Vec<usize>,
    pub running: usize,
}

impl Project {
    /// Whether the list shows its containers until folded or unfolded by
    /// hand: only a project of one container, running. A project of
    /// several would push the rest of the list down; the card already says
    /// how many of them run.
    pub fn unfolded_at_first(&self) -> bool {
        self.running > 0 && self.containers.len() == 1
    }
}

/// What can be done to containers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerCommand {
    Start,
    Stop,
    Restart,
}

impl ContainerCommand {
    pub fn verb(self) -> &'static str {
        match self {
            ContainerCommand::Start => "start",
            ContainerCommand::Stop => "stop",
            ContainerCommand::Restart => "restart",
        }
    }
}

/// What kind of thing a removal removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DockerObject {
    Container,
    Image,
    Volume,
    Network,
}

/// The tabs over the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DockerTab {
    #[default]
    Containers,
    Volumes,
    Images,
    Networks,
}

impl DockerTab {
    pub const ALL: [DockerTab; 4] = [
        DockerTab::Containers,
        DockerTab::Volumes,
        DockerTab::Images,
        DockerTab::Networks,
    ];
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockerRow {
    /// A compose project by its place in `projects()`, with its containers
    /// under it when unfolded.
    Project {
        index: usize,
        unfolded: bool,
    },
    /// The heading over the containers of no project.
    Standalone,
    Container(usize),
    Volume(usize),
    Image(usize),
    Network(usize),
}

/// One reading of a host's Docker.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockerTable {
    /// 「26.0.0」.
    pub version: Option<String>,
    /// 「v2.25.0」.
    pub compose: Option<String>,
    containers: Vec<Container>,
    projects: Vec<Project>,
    volumes: Vec<Volume>,
    images: Vec<Image>,
    networks: Vec<Network>,
}

impl DockerTable {
    /// Sorts each kind by name, groups the containers by project, and
    /// marks what the containers use.
    pub fn new(
        version: Option<String>,
        compose: Option<String>,
        mut containers: Vec<Container>,
        mut volumes: Vec<Volume>,
        mut images: Vec<Image>,
        mut networks: Vec<Network>,
    ) -> Self {
        containers.sort_by(|a, b| a.name.cmp(&b.name));
        let mut grouped: BTreeMap<String, Project> = BTreeMap::new();
        for (index, container) in containers.iter().enumerate() {
            let Some(name) = &container.project else {
                continue;
            };
            let project = grouped.entry(name.clone()).or_insert_with(|| Project {
                name: name.clone(),
                working_dir: None,
                containers: Vec::new(),
                running: 0,
            });
            if project.working_dir.is_none() {
                project.working_dir = container.working_dir.clone();
            }
            project.containers.push(index);
            if container.state.is_up() {
                project.running += 1;
            }
        }

        let using = |uses: &dyn Fn(&Container) -> bool| -> Vec<String> {
            containers
                .iter()
                .filter(|container| uses(container))
                .map(|container| container.name.clone())
                .collect()
        };
        for volume in &mut volumes {
            volume.used_by = using(&|container| container.mounts.contains(&volume.name));
        }
        volumes.sort_by(|a, b| a.name.cmp(&b.name));

        for image in &mut images {
            image.used_by = using(&|container| {
                let used = container.image.as_str();
                // A container whose image lost its name since shows its ID.
                let id = used.trim_start_matches("sha256:");
                let by_id = id.len() >= 12 && id.chars().all(|c| c.is_ascii_hexdigit());
                image.reference.as_deref().is_some_and(|reference| {
                    used == reference || reference.strip_suffix(":latest") == Some(used)
                }) || (by_id && (id.starts_with(&image.id) || image.id.starts_with(id)))
            });
        }
        // Tagged ones first, by name; then those without a tag, the ones
        // without a repository either last.
        images.sort_by(|a, b| {
            let order = |image: &Image| {
                (
                    image.key == image.id,
                    image.reference.is_none(),
                    image.reference.clone(),
                    image.id.clone(),
                )
            };
            order(a).cmp(&order(b))
        });
        // One card per key: an image without a tag in two repositories is
        // one image.
        let mut seen = std::collections::HashSet::new();
        images.retain(|image| seen.insert(image.key.clone()));

        for network in &mut networks {
            network.used_by = using(&|container| container.networks.contains(&network.name));
        }
        networks.sort_by(|a, b| a.name.cmp(&b.name));

        Self {
            version,
            compose,
            containers,
            projects: grouped.into_values().collect(),
            volumes,
            images,
            networks,
        }
    }

    pub fn containers(&self) -> &[Container] {
        &self.containers
    }

    pub fn container(&self, id: &str) -> Option<&Container> {
        self.containers.iter().find(|container| container.id == id)
    }

    /// A volume, an image or a network by what Docker knows it by, as its
    /// card and its details show it.
    pub fn summary_of(&self, object: DockerObject, id: &str) -> Option<ObjectSummary> {
        match object {
            DockerObject::Container => None,
            DockerObject::Volume => self
                .volumes
                .iter()
                .find(|volume| volume.name == id)
                .map(Volume::summary),
            DockerObject::Image => self
                .images
                .iter()
                .find(|image| image.key == id)
                .map(Image::summary),
            DockerObject::Network => self
                .networks
                .iter()
                .find(|network| network.id == id)
                .map(Network::summary),
        }
    }

    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    pub fn volumes(&self) -> &[Volume] {
        &self.volumes
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    pub fn networks(&self) -> &[Network] {
        &self.networks
    }

    /// 「Docker 26.0.0 · Compose v2.25.0」.
    pub fn summary(&self) -> String {
        let mut parts = vec![
            format!("Docker {}", self.version.as_deref().unwrap_or(""))
                .trim()
                .to_owned(),
        ];
        if let Some(compose) = &self.compose {
            parts.push(format!("Compose {compose}"));
        }
        parts.join(" · ")
    }

    /// How many of each the tabs count, in their order.
    pub fn counts(&self) -> [usize; 4] {
        [
            self.containers.len(),
            self.volumes.len(),
            self.images.len(),
            self.networks.len(),
        ]
    }

    /// The list under `tab`. Containers: each compose project, its
    /// containers under it when `unfolded` says so, then the containers
    /// of no project under their heading.
    pub fn rows(&self, tab: DockerTab, unfolded: impl Fn(&Project) -> bool) -> Vec<DockerRow> {
        match tab {
            DockerTab::Containers => {
                let mut rows: Vec<DockerRow> = self
                    .projects
                    .iter()
                    .enumerate()
                    .map(|(index, project)| DockerRow::Project {
                        index,
                        unfolded: unfolded(project),
                    })
                    .collect();
                let standalone: Vec<DockerRow> = self
                    .containers
                    .iter()
                    .enumerate()
                    .filter(|(_, container)| container.project.is_none())
                    .map(|(index, _)| DockerRow::Container(index))
                    .collect();
                if !standalone.is_empty() {
                    rows.push(DockerRow::Standalone);
                    rows.extend(standalone);
                }
                rows
            }
            DockerTab::Volumes => (0..self.volumes.len()).map(DockerRow::Volume).collect(),
            DockerTab::Images => (0..self.images.len()).map(DockerRow::Image).collect(),
            DockerTab::Networks => (0..self.networks.len()).map(DockerRow::Network).collect(),
        }
    }
}

/// What uses a volume, an image or a network, which decides whether it can
/// be removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// By no container: it can go.
    Unused,
    /// A volume or an image containers use, running or not.
    InUse,
    /// A network with so many containers on it.
    Containers(usize),
    /// A network Docker makes itself, which cannot be removed.
    Builtin,
}

impl Usage {
    pub fn removable(self) -> bool {
        self == Usage::Unused
    }
}

/// A volume, an image or a network as its card and its details show it.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectSummary {
    pub object: DockerObject,
    /// What Docker knows it by, for its commands: the ID, a volume's name.
    pub id: String,
    /// `None` for an image without a repository.
    pub name: Option<String>,
    /// A line about it: 「local · /var/lib/docker/volumes/data/_data」.
    pub detail: String,
    pub usage: Usage,
    /// The containers using it, by name.
    pub used_by: Vec<String>,
}

fn joined(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn used(used_by: &[String]) -> Usage {
    if used_by.is_empty() {
        Usage::Unused
    } else {
        Usage::InUse
    }
}

impl Volume {
    pub fn summary(&self) -> ObjectSummary {
        ObjectSummary {
            object: DockerObject::Volume,
            id: self.name.clone(),
            name: Some(self.name.clone()),
            detail: joined(&[&self.driver, &self.mountpoint]),
            usage: used(&self.used_by),
            used_by: self.used_by.clone(),
        }
    }
}

impl Image {
    pub fn summary(&self) -> ObjectSummary {
        ObjectSummary {
            object: DockerObject::Image,
            id: self.key.clone(),
            name: self.reference.clone(),
            detail: joined(&[&self.id, &self.size, &self.created]),
            usage: used(&self.used_by),
            used_by: self.used_by.clone(),
        }
    }
}

impl Network {
    pub fn summary(&self) -> ObjectSummary {
        ObjectSummary {
            object: DockerObject::Network,
            id: self.id.clone(),
            name: Some(self.name.clone()),
            detail: joined(&[&self.driver, &self.scope]),
            usage: if self.builtin() {
                Usage::Builtin
            } else {
                match self.used_by.len() {
                    0 => Usage::Unused,
                    count => Usage::Containers(count),
                }
            },
            used_by: self.used_by.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(name: &str, state: ContainerState, project: Option<&str>) -> Container {
        Container {
            id: format!("{name}-id"),
            name: name.into(),
            image: format!("{name}:latest"),
            state,
            ports: String::new(),
            project: project.map(str::to_owned),
            working_dir: project.map(|project| format!("/srv/{project}")),
            mounts: Vec::new(),
            networks: vec!["bridge".into()],
        }
    }

    #[test]
    fn containers_group_under_their_project_and_the_rest_stand_alone() {
        let table = DockerTable::new(
            Some("26.0.0".into()),
            Some("v2.25.0".into()),
            vec![
                container("forex-web", ContainerState::Running, None),
                container("vaultwarden", ContainerState::Exited, Some("vaultwarden")),
                container("php56", ContainerState::Running, Some("php-56")),
                container("exciting_tesla", ContainerState::Exited, None),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(table.summary(), "Docker 26.0.0 · Compose v2.25.0");
        let projects: Vec<(&str, usize, usize)> = table
            .projects()
            .iter()
            .map(|project| {
                (
                    project.name.as_str(),
                    project.running,
                    project.containers.len(),
                )
            })
            .collect();
        assert_eq!(projects, [("php-56", 1, 1), ("vaultwarden", 0, 1)]);
        let rows = table.rows(DockerTab::Containers, |project| project.running > 0);
        let names: Vec<String> = rows
            .iter()
            .map(|row| match row {
                DockerRow::Project { index, unfolded } => {
                    format!("{} {unfolded}", table.projects()[*index].name)
                }
                DockerRow::Standalone => "standalone".into(),
                DockerRow::Container(index) => table.containers()[*index].name.clone(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            names,
            [
                "php-56 true",
                "vaultwarden false",
                "standalone",
                "exciting_tesla",
                "forex-web",
            ]
        );
        assert_eq!(table.counts(), [4, 0, 0, 0]);
    }

    #[test]
    fn only_a_running_project_of_one_container_starts_unfolded() {
        let table = DockerTable::new(
            None,
            None,
            vec![
                container("php56", ContainerState::Running, Some("php-56")),
                container("vaultwarden", ContainerState::Exited, Some("vaultwarden")),
                container("db", ContainerState::Running, Some("shop")),
                container("web", ContainerState::Running, Some("shop")),
                container("worker", ContainerState::Exited, Some("shop")),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let unfolded: Vec<(&str, bool)> = table
            .projects()
            .iter()
            .map(|project| (project.name.as_str(), project.unfolded_at_first()))
            .collect();
        assert_eq!(
            unfolded,
            [("php-56", true), ("shop", false), ("vaultwarden", false)]
        );
    }

    #[test]
    fn what_the_containers_use_is_marked() {
        let mut web = container("web", ContainerState::Running, None);
        web.mounts = vec!["web-data".into(), "/srv/web".into()];
        web.image = "nginx".into();
        web.networks = vec!["web_default".into()];
        let volume = |name: &str| Volume {
            name: name.into(),
            driver: "local".into(),
            mountpoint: String::new(),
            used_by: Vec::new(),
        };
        let image = |id: &str, reference: Option<&str>| Image {
            id: id.into(),
            key: reference.unwrap_or(id).into(),
            reference: reference.map(str::to_owned),
            size: String::new(),
            created: String::new(),
            used_by: Vec::new(),
        };
        let network = |name: &str| Network {
            id: name.into(),
            name: name.into(),
            driver: "bridge".into(),
            scope: "local".into(),
            used_by: Vec::new(),
        };
        let table = DockerTable::new(
            None,
            None,
            vec![web],
            vec![volume("web-data"), volume("old-data")],
            vec![
                image("aaa", None),
                image("bbb", Some("nginx:latest")),
                image("ccc", Some("redis:7")),
            ],
            vec![network("web_default"), network("bridge")],
        );
        assert_eq!(table.summary(), "Docker");
        let volumes: Vec<(&str, Vec<String>)> = table
            .volumes()
            .iter()
            .map(|volume| (volume.name.as_str(), volume.used_by.clone()))
            .collect();
        assert_eq!(
            volumes,
            [("old-data", vec![]), ("web-data", vec!["web".to_owned()])]
        );
        let images: Vec<(&str, usize)> = table
            .images()
            .iter()
            .map(|image| (image.id.as_str(), image.used_by.len()))
            .collect();
        // Named first; nginx:latest is what 「nginx」 runs.
        assert_eq!(images, [("bbb", 1), ("ccc", 0), ("aaa", 0)]);
        let networks: Vec<(&str, usize, bool)> = table
            .networks()
            .iter()
            .map(|network| {
                (
                    network.name.as_str(),
                    network.used_by.len(),
                    network.builtin(),
                )
            })
            .collect();
        assert_eq!(networks, [("bridge", 0, true), ("web_default", 1, false)]);

        // The card and the details say what is in use and what can go.
        let summary = |object, id: &str| table.summary_of(object, id).expect(id);
        let data = summary(DockerObject::Volume, "web-data");
        assert_eq!(data.usage, Usage::InUse);
        assert!(!data.usage.removable());
        assert_eq!(data.used_by, ["web"]);
        assert!(summary(DockerObject::Volume, "old-data").usage.removable());
        let dangling = summary(DockerObject::Image, "aaa");
        assert_eq!(dangling.name, None);
        assert_eq!(dangling.usage, Usage::Unused);
        assert_eq!(
            summary(DockerObject::Network, "bridge").usage,
            Usage::Builtin
        );
        assert_eq!(
            summary(DockerObject::Network, "web_default").usage,
            Usage::Containers(1)
        );
        assert_eq!(table.summary_of(DockerObject::Volume, "gone"), None);
    }

    #[test]
    fn a_state_reads_from_an_old_dockers_status_too() {
        assert_eq!(
            ContainerState::parse("", "Up 3 days"),
            ContainerState::Running
        );
        assert_eq!(
            ContainerState::parse("", "Up 3 days (Paused)"),
            ContainerState::Paused
        );
        assert_eq!(
            ContainerState::parse("", "Exited (0) 2 hours ago"),
            ContainerState::Exited
        );
        assert_eq!(
            ContainerState::parse("running", "Up 1 second"),
            ContainerState::Running
        );
        assert!(ContainerState::Restarting.is_up());
        assert!(!ContainerState::Created.is_up());
    }
}
