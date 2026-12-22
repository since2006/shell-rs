//! A host's Docker: its containers by compose project, its volumes, images
//! and networks, their details and a container's output; what starts, stops
//! and restarts containers, and what removes each. The desktop's Docker
//! beside a terminal and the mobile apps' run these commands and read their
//! answers here. 状态's own, simpler reading of the containers is
//! [`crate::containers`].

mod details;
mod model;

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;

pub use details::{
    DetailSection, DetailValue, Field, RowLabel, Section, SectionBody, parse_details,
};
pub use model::{
    Container, ContainerCommand, ContainerState, DockerObject, DockerRow, DockerTab, DockerTable,
    Image, Network, ObjectSummary, Project, Usage, Volume,
};

/// Where `docker` may be besides the login's `PATH` (Docker Desktop on a
/// Mac, Homebrew), and the `docker` to run as `$d`: itself for root or a
/// login allowed at its socket (the `docker` group), else through `sudo`
/// without a password, which fails at once where one is needed.
const DOCKER: &str = "export LC_ALL=C PATH=$PATH:/usr/local/bin:/opt/homebrew/bin; \
if test \"$(id -u)\" = 0 || docker version >/dev/null 2>&1; then d=docker; \
else d=\"sudo -n docker\"; fi; ";

/// What the Docker tool runs on the host for a reading: the engine's and
/// Compose's versions, then every container, volume, image and network,
/// one JSON object a line. Each part under an `@@` line of its own.
///
/// One line, in single quotes for `sh -c`, so that whatever the login shell
/// is (bash, zsh, fish, csh) it hands the script to `sh` untouched: the
/// script has no single quote, no `!` for csh to expand, and no two
/// backslashes in a row for fish to make one.
pub fn command() -> String {
    format!(
        "sh -c '{DOCKER}if command -v docker >/dev/null 2>&1; then \
         echo @@version; $d version --format \"{{{{.Server.Version}}}}\" 2>&1; \
         echo @@compose; $d compose version --short 2>/dev/null || docker-compose version --short 2>/dev/null; \
         echo @@containers; $d ps -a --no-trunc --format \"{{{{json .}}}}\" 2>/dev/null; \
         echo @@volumes; $d volume ls --format \"{{{{json .}}}}\" 2>/dev/null; \
         echo @@images; $d images --format \"{{{{json .}}}}\" 2>/dev/null; \
         echo @@networks; $d network ls --no-trunc --format \"{{{{json .}}}}\" 2>/dev/null; \
         else echo @@missing; uname -s; fi'"
    )
}

/// Whether `id` is an ID or a name Docker gave or allows, and nothing else,
/// so that it can go into a command. An image's `repository:tag` may name
/// a registry, so `/` is allowed too (`registry.example.com/app:1.0`).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && id.starts_with(|character: char| character.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_.:-/".contains(character))
}

/// `script` with `$d` for `docker`, saying how it went in an `@@status`
/// line with Docker's complaint before it.
fn with_status(script: &str) -> String {
    format!("sh -c '{DOCKER}{script} 2>&1; echo @@status $?'")
}

/// `ids` in double quotes, `None` when one is not an ID.
fn quoted(ids: &[String]) -> Option<String> {
    (!ids.is_empty() && ids.iter().all(|id| valid_id(id))).then(|| {
        ids.iter()
            .map(|id| format!("\"{id}\""))
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// What starts, stops or restarts the containers `ids`.
pub fn control_command(ids: &[String], command: ContainerCommand) -> Option<String> {
    let ids = quoted(ids)?;
    Some(with_status(&format!("$d {} {ids}", command.verb())))
}

/// How long to wait for a command that has `containers` to stop or start,
/// 0 for one that removes something. Docker gives each container ten
/// seconds to stop by itself before it kills it, and may take them one
/// after another. One set to a longer grace period may still outlast this:
/// then the command runs on unwatched, and did not fail.
pub fn patience(containers: usize) -> Duration {
    let containers = u32::try_from(containers).unwrap_or(u32::MAX);
    Duration::from_secs(30) + Duration::from_secs(10).saturating_mul(containers)
}

/// What removes a container, an image, a volume or a network.
pub fn remove_command(object: DockerObject, id: &str) -> Option<String> {
    let id = quoted(&[id.to_owned()])?;
    let verb = match object {
        DockerObject::Container => "rm",
        DockerObject::Image => "rmi",
        DockerObject::Volume => "volume rm",
        DockerObject::Network => "network rm",
    };
    Some(with_status(&format!("$d {verb} {id}")))
}

/// What reads a container, an image, a volume or a network in full, for
/// its details.
pub fn inspect_command(object: DockerObject, id: &str) -> Option<String> {
    let id = quoted(&[id.to_owned()])?;
    let verb = match object {
        DockerObject::Container => "inspect",
        DockerObject::Image => "image inspect",
        DockerObject::Volume => "volume inspect",
        DockerObject::Network => "network inspect",
    };
    Some(format!("sh -c '{DOCKER}$d {verb} {id}'"))
}

/// What reads a container's last 200 lines of output, with their times.
pub fn logs_command(id: &str) -> Option<String> {
    let id = quoted(&[id.to_owned()])?;
    Some(format!(
        "sh -c '{DOCKER}$d logs --tail 200 --timestamps {id} 2>&1'"
    ))
}

/// Why Docker did not answer, or did not do what a command was for. The app
/// puts it into words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Complaint {
    /// The output does not end as the command makes it: cut short, or no
    /// `sh` there to run it.
    NoAnswer,
    /// The login is neither root nor allowed at Docker's socket, and `sudo`
    /// asks for a password.
    NoPermission,
    /// The engine is not running.
    NotRunning,
    /// What Docker said, in its own words.
    Said(String),
    /// Docker said nothing: the status it exited with.
    Status(String),
}

impl Complaint {
    fn of(said: &str) -> Self {
        if said.contains("password is required")
            || (said.contains("permission denied") && said.contains("docker"))
        {
            Self::NoPermission
        } else if said.contains("Cannot connect to the Docker daemon") {
            Self::NotRunning
        } else {
            let line = said.lines().next().unwrap_or(said).trim();
            Self::Said(
                line.trim_start_matches("Error response from daemon: ")
                    .to_owned(),
            )
        }
    }
}

/// How `control_command` or `remove_command` went, from what it printed:
/// why not, when it did not.
pub fn done(output: &str) -> Result<(), Complaint> {
    let (said, status) = output.rsplit_once("@@status").ok_or(Complaint::NoAnswer)?;
    match status.trim() {
        "0" => Ok(()),
        status if said.trim().is_empty() => Err(Complaint::Status(status.to_owned())),
        _ => Err(Complaint::of(said.trim())),
    }
}

/// What the reading's command printed.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    Table(DockerTable),
    /// Docker is there, but would not answer, and why.
    Unreachable(Complaint),
    /// No `docker` on the host. Holds `uname -s` when the host has one.
    Missing(Option<String>),
    /// Nothing we know: not a shell that runs `sh` (cmd.exe).
    Unsupported,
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
    if sections.contains_key("missing") {
        return Parsed::Missing(first("missing").map(str::to_owned));
    }
    if !sections.contains_key("version") {
        return Parsed::Unsupported;
    }
    let version = first("version").unwrap_or_default();
    if !version.starts_with(|character: char| character.is_ascii_digit()) {
        return Parsed::Unreachable(Complaint::of(&section("version").join("\n")));
    }
    let objects = |name: &str| -> Vec<Value> {
        section(name)
            .iter()
            .filter_map(|line| serde_json::from_str(line.trim()).ok())
            .collect()
    };
    Parsed::Table(DockerTable::new(
        Some(version.to_owned()),
        first("compose").map(str::to_owned),
        objects("containers").iter().map(container).collect(),
        objects("volumes").iter().map(volume).collect(),
        objects("images").iter().map(image).collect(),
        objects("networks").iter().map(network).collect(),
    ))
}

fn text<'a>(object: &'a Value, key: &str) -> &'a str {
    object.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A comma-separated list, as `docker ps` writes mounts and networks.
fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `docker ps`'s labels, 「key=value,key=value」; a value may hold a comma
/// itself (Compose's list of config files), so a piece without `=` goes
/// with the value before it.
fn labels(text: &str) -> HashMap<String, String> {
    let mut labels: Vec<(String, String)> = Vec::new();
    for piece in text.split(',') {
        match piece.split_once('=') {
            Some((key, value)) => labels.push((key.to_owned(), value.to_owned())),
            None => {
                if let Some((_, value)) = labels.last_mut() {
                    value.push(',');
                    value.push_str(piece);
                }
            }
        }
    }
    labels.into_iter().collect()
}

/// 「0.0.0.0:56000->9000/tcp, :::56000->9000/tcp」 to 「56000→9000/tcp,
/// :::56000→9000/tcp」: published on every address goes without saying.
fn format_ports(ports: &str) -> String {
    ports
        .split(", ")
        .filter(|port| !port.is_empty())
        .map(|port| {
            port.strip_prefix("0.0.0.0:")
                .unwrap_or(port)
                .replace("->", "→")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 「187MB」 to 「187 MB」.
fn format_size(size: &str) -> String {
    match size.find(|character: char| character.is_ascii_alphabetic()) {
        Some(unit) => format!("{} {}", &size[..unit], &size[unit..]),
        None => size.to_owned(),
    }
}

fn container(object: &Value) -> Container {
    let labels = labels(text(object, "Labels"));
    Container {
        id: text(object, "ID").to_owned(),
        name: text(object, "Names").to_owned(),
        image: text(object, "Image").to_owned(),
        state: ContainerState::parse(text(object, "State"), text(object, "Status")),
        ports: format_ports(text(object, "Ports")),
        project: labels.get("com.docker.compose.project").cloned(),
        working_dir: labels
            .get("com.docker.compose.project.working_dir")
            .cloned(),
        mounts: list(text(object, "Mounts")),
        networks: list(text(object, "Networks")),
    }
}

fn volume(object: &Value) -> Volume {
    Volume {
        name: text(object, "Name").to_owned(),
        driver: text(object, "Driver").to_owned(),
        mountpoint: text(object, "Mountpoint").to_owned(),
        used_by: Vec::new(),
    }
}

fn image(object: &Value) -> Image {
    let (repository, tag) = (text(object, "Repository"), text(object, "Tag"));
    let id = text(object, "ID").trim_start_matches("sha256:").to_owned();
    let tagged = repository != "<none>" && !matches!(tag, "<none>" | "");
    Image {
        // 「nginx」 alone would be read as nginx:latest, another image.
        key: if tagged {
            format!("{repository}:{tag}")
        } else {
            id.clone()
        },
        id,
        // 「nginx:<none>」 as `docker images` puts it: plain 「nginx」 would
        // say nginx:latest, and the containers of that would count as its.
        reference: (repository != "<none>").then(|| match tag {
            "<none>" | "" => format!("{repository}:<none>"),
            tag => format!("{repository}:{tag}"),
        }),
        size: format_size(text(object, "Size")),
        // 「2026-09-07 10:59:16 +0800 CST」: the day is enough beside the
        // ID and the size, and fits the card.
        created: text(object, "CreatedAt").chars().take(10).collect(),
        used_by: Vec::new(),
    }
}

fn network(object: &Value) -> Network {
    Network {
        id: text(object, "ID").to_owned(),
        name: text(object, "Name").to_owned(),
        driver: text(object, "Driver").to_owned(),
        scope: text(object, "Scope").to_owned(),
        used_by: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_container_adds_the_time_it_has_to_stop() {
        assert_eq!(
            [0, 1, 8].map(|containers| patience(containers).as_secs()),
            [30, 40, 110]
        );
    }
    use crate::testing;

    const READING: &str = r#"@@version
26.0.0
@@compose
v2.25.0
@@containers
{"Command":"\"docker-php-entrypoint php-fpm\"","ID":"aaa111","Image":"php:5.6-fpm","Labels":"com.docker.compose.project=php-56,com.docker.compose.project.config_files=/srv/php-5.6/a.yml,/srv/php-5.6/b.yml,com.docker.compose.project.working_dir=/srv/php-5.6,com.docker.compose.service=php56","Mounts":"/srv/php-5.6/www","Names":"php56","Networks":"php-56_default","Ports":"0.0.0.0:56000->9000/tcp, :::56000->9000/tcp","State":"running","Status":"Up 3 days"}
{"ID":"bbb222","Image":"registry.example.com/forex-web:latest","Labels":"","Mounts":"","Names":"forex-web","Networks":"bridge","Ports":"127.0.0.1:4321->4321/tcp","State":"running","Status":"Up 2 hours"}
{"ID":"ccc333","Image":"hello-world","Labels":"","Mounts":"","Names":"exciting_tesla","Networks":"bridge","Ports":"","Status":"Exited (0) 3 weeks ago"}
@@volumes
{"Driver":"local","Labels":"","Mountpoint":"/var/lib/docker/volumes/vw-data/_data","Name":"vw-data","Scope":"local"}
@@images
{"CreatedAt":"2026-09-07 10:59:16 +0800 CST","CreatedSince":"3 weeks ago","ID":"4a3b5c6d7e8f","Repository":"hello-world","Size":"13.3kB","Tag":"latest"}
{"CreatedAt":"2026-08-01 08:00:00 +0800 CST","ID":"0f0f0f0f0f0f","Repository":"<none>","Size":"187MB","Tag":"<none>"}
@@networks
{"Driver":"bridge","ID":"n1","Name":"bridge","Scope":"local"}
{"Driver":"bridge","ID":"n2","Name":"php-56_default","Scope":"local"}
"#;

    fn table(output: &str) -> DockerTable {
        match parse(output) {
            Parsed::Table(table) => table,
            other => panic!("not a table: {other:?}"),
        }
    }

    #[test]
    fn a_reading_gives_containers_by_project_and_the_rest() {
        let table = table(READING);
        assert_eq!(table.summary(), "Docker 26.0.0 · Compose v2.25.0");
        assert_eq!(table.counts(), [3, 1, 2, 2]);
        let php = table.container("aaa111").expect("php56");
        assert_eq!(php.project.as_deref(), Some("php-56"));
        // The comma in the list of config files does not cut the labels
        // after it short.
        assert_eq!(php.working_dir.as_deref(), Some("/srv/php-5.6"));
        assert_eq!(php.ports, "56000→9000/tcp, :::56000→9000/tcp");
        let web = table.container("bbb222").expect("forex-web");
        assert_eq!(web.ports, "127.0.0.1:4321→4321/tcp");
        // An old Docker without State: from the status.
        assert_eq!(
            table.container("ccc333").expect("tesla").state,
            ContainerState::Exited
        );
        let images: Vec<(Option<&str>, &str, &str, bool)> = table
            .images()
            .iter()
            .map(|image| {
                (
                    image.reference.as_deref(),
                    image.size.as_str(),
                    image.created.as_str(),
                    !image.used_by.is_empty(),
                )
            })
            .collect();
        assert_eq!(
            images,
            [
                (Some("hello-world:latest"), "13.3 kB", "2026-09-07", true),
                (None, "187 MB", "2026-08-01", false),
            ]
        );
        assert_eq!(table.networks()[1].used_by, ["php56"]);
        assert!(table.volumes()[0].used_by.is_empty());
    }

    #[test]
    fn an_image_with_several_tags_is_a_line_for_each_named_by_its_tag() {
        let table = table(
            "@@version\n26.0.0\n@@containers\n@@volumes\n@@images\n\
             {\"ID\":\"aaa111\",\"Repository\":\"nginx\",\"Tag\":\"latest\",\"Size\":\"187MB\"}\n\
             {\"ID\":\"aaa111\",\"Repository\":\"nginx\",\"Tag\":\"1.27\",\"Size\":\"187MB\"}\n\
             {\"ID\":\"aaa111\",\"Repository\":\"registry.example.com/web/nginx\",\"Tag\":\"prod\",\"Size\":\"187MB\"}\n\
             {\"ID\":\"bbb222\",\"Repository\":\"nginx\",\"Tag\":\"<none>\",\"Size\":\"180MB\"}\n\
             {\"ID\":\"bbb222\",\"Repository\":\"mirror/nginx\",\"Tag\":\"<none>\",\"Size\":\"180MB\"}\n\
             @@networks\n",
        );
        let keys: Vec<&str> = table
            .images()
            .iter()
            .map(|image| image.key.as_str())
            .collect();
        // 「nginx」 with no tag is not nginx:latest: it goes by its ID, and
        // once, though two repositories hold it.
        assert_eq!(
            keys,
            [
                "nginx:1.27",
                "nginx:latest",
                "registry.example.com/web/nginx:prod",
                "bbb222"
            ]
        );
        assert_eq!(
            table.images()[3].reference.as_deref(),
            Some("mirror/nginx:<none>")
        );
        let summary = table
            .summary_of(DockerObject::Image, "nginx:1.27")
            .expect("by its tag");
        assert_eq!(summary.name.as_deref(), Some("nginx:1.27"));
        assert_eq!(summary.id, "nginx:1.27");
        // Removing a line removes that tag, wherever the registry is.
        assert_eq!(
            remove_command(DockerObject::Image, "registry.example.com/web/nginx:prod").as_deref(),
            Some(
                "sh -c 'export LC_ALL=C PATH=$PATH:/usr/local/bin:/opt/homebrew/bin; \
                 if test \"$(id -u)\" = 0 || docker version >/dev/null 2>&1; then d=docker; \
                 else d=\"sudo -n docker\"; fi; $d rmi \"registry.example.com/web/nginx:prod\" 2>&1; \
                 echo @@status $?'"
            )
        );
    }

    #[test]
    fn a_docker_that_will_not_answer_says_why() {
        assert_eq!(
            parse(
                "@@version\nCannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?\n@@compose\n@@containers\n"
            ),
            Parsed::Unreachable(Complaint::NotRunning)
        );
        assert_eq!(
            parse("@@version\nsudo: a password is required\n"),
            Parsed::Unreachable(Complaint::NoPermission)
        );
        assert_eq!(
            parse("@@missing\nLinux\n"),
            Parsed::Missing(Some("Linux".into()))
        );
        assert_eq!(parse(""), Parsed::Unsupported);
    }

    #[test]
    fn only_an_id_goes_into_a_command() {
        assert!(valid_id("f8664a4a9b8d"));
        assert!(valid_id("vw-data"));
        assert!(valid_id("sha256:4a3b5c"));
        assert!(valid_id("registry.example.com:5000/team/app:1.0"));
        assert!(!valid_id("-rf"));
        assert!(!valid_id("/etc"));
        assert!(!valid_id("a\"b"));
        assert!(!valid_id("a b"));
        assert!(!valid_id("$(reboot)"));
        assert_eq!(remove_command(DockerObject::Volume, "a;b"), None);
        assert_eq!(
            control_command(&["aaa".into(), "bbb".into()], ContainerCommand::Stop).as_deref(),
            Some(
                "sh -c 'export LC_ALL=C PATH=$PATH:/usr/local/bin:/opt/homebrew/bin; \
                 if test \"$(id -u)\" = 0 || docker version >/dev/null 2>&1; then d=docker; \
                 else d=\"sudo -n docker\"; fi; $d stop \"aaa\" \"bbb\" 2>&1; echo @@status $?'"
            )
        );
        assert_eq!(
            done(
                "Error response from daemon: conflict: unable to remove volume: volume is in use\n@@status 1\n"
            ),
            Err(Complaint::Said(
                "conflict: unable to remove volume: volume is in use".into()
            ))
        );
        assert_eq!(done("aaa\n@@status 0\n"), Ok(()));
        assert_eq!(done("@@status 125\n"), Err(Complaint::Status("125".into())));
        assert_eq!(done("aaa\n"), Err(Complaint::NoAnswer));
    }

    fn scripts() -> Vec<String> {
        vec![
            command(),
            control_command(&["aaa".into()], ContainerCommand::Restart).unwrap(),
            remove_command(DockerObject::Image, "4a3b5c6d7e8f").unwrap(),
            inspect_command(DockerObject::Container, "aaa").unwrap(),
            inspect_command(DockerObject::Network, "n1").unwrap(),
            logs_command("aaa").unwrap(),
        ]
    }

    #[test]
    fn the_commands_survive_any_login_shell() {
        for command in scripts() {
            let script = testing::script(&command);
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
            let script = testing::script(&command);
            assert!(testing::sh_accepts(script), "{script}");
        }
    }

    /// The reading's script, run by this machine's `sh` with a `docker`
    /// stood in for, hands the templates to `docker` intact.
    #[cfg(unix)]
    #[test]
    fn the_script_asks_docker_for_json() {
        let tools = testing::Tools::new();
        tools.borrow(&["id"]);
        tools.tool(
            "docker",
            "case \"$1 $2\" in\n\
             \"version \") exit 0;;\n\
             \"version --format\") echo 26.0.0;;\n\
             \"compose version\") echo v2.25.0;;\n\
             \"ps -a\") test \"$5\" = \"{{json .}}\" && echo '{\"ID\":\"aaa\",\"Names\":\"web\",\"State\":\"running\"}';;\n\
             \"volume ls\") echo '{\"Name\":\"data\",\"Driver\":\"local\"}';;\n\
             esac\n",
        );
        // Only the stand-in: this machine's own Docker must not answer.
        let script = testing::script(&command()).replace(":/usr/local/bin:/opt/homebrew/bin", "");
        let table = table(&tools.sh(&script));
        assert_eq!(table.summary(), "Docker 26.0.0 · Compose v2.25.0");
        assert_eq!(table.containers()[0].name, "web");
        assert_eq!(table.volumes()[0].name, "data");
    }
}
