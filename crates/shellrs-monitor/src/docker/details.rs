//! What `docker inspect` says about a container, an image, a volume or a
//! network, in the sections its details show.

use serde_json::Value;

use super::model::DockerObject;
use super::text;

/// A part of something's details, under its heading.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailSection {
    pub section: Section,
    pub body: SectionBody,
}

/// Which part it is, for its heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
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

/// What a line of details is labelled with.
#[derive(Clone, Debug, PartialEq)]
pub enum RowLabel {
    /// One of the app's words.
    Field(Field),
    /// As it is: a port, a path, a label's key, 「ID」.
    Raw(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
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

#[derive(Clone, Debug, PartialEq)]
pub enum DetailValue {
    /// As Docker says it; empty when it says nothing.
    Text(String),
    Flag(bool),
    Bytes(u64),
    /// Where in the container something is mounted that it cannot write.
    ReadOnly(String),
    /// A subnet's gateway.
    Gateway(String),
}

impl From<String> for DetailValue {
    fn from(text: String) -> Self {
        DetailValue::Text(text)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SectionBody {
    /// Labels and their values: 「挂载点」 「/var/lib/docker/volumes/…」.
    Rows(Vec<(RowLabel, DetailValue)>),
    /// Names, one a line: the containers using it.
    List(Vec<String>),
    /// Lines of text as they are, for a fixed-width face: the environment.
    Text(Vec<String>),
}

impl SectionBody {
    pub fn is_empty(&self) -> bool {
        match self {
            SectionBody::Rows(rows) => rows.is_empty(),
            SectionBody::List(lines) | SectionBody::Text(lines) => lines.is_empty(),
        }
    }
}

/// The details of an `object` from what `inspect_command` printed, in the
/// order they are shown; `None` when it is gone. `used_by`: the containers
/// using it, from the list, for a volume or an image, whose inspect does
/// not say.
pub fn parse_details(
    object: DockerObject,
    output: &str,
    used_by: &[String],
) -> Option<Vec<DetailSection>> {
    let inspected: Value = serde_json::from_str(output.trim()).ok()?;
    let inspected = inspected.as_array()?.first()?;
    Some(match object {
        DockerObject::Container => container(inspected),
        DockerObject::Image => image(inspected, used_by),
        DockerObject::Volume => volume(inspected, used_by),
        DockerObject::Network => network(inspected),
    })
}

/// The value at `keys` down `value`, when it is there and not null.
fn at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .try_fold(value, |value, key| value.get(*key))
        .filter(|value| !value.is_null())
}

fn string_at(value: &Value, keys: &[&str]) -> String {
    at(value, keys)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// An array's items.
fn items_at<'a>(value: &'a Value, keys: &[&str]) -> impl Iterator<Item = &'a Value> {
    at(value, keys)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// An array of strings, each as it is.
fn strings_at(value: &Value, keys: &[&str]) -> Vec<String> {
    items_at(value, keys)
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// An object of strings, by key.
fn pairs_at(value: &Value, keys: &[&str]) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = at(value, keys)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned()))
        .collect();
    pairs.sort();
    pairs
}

fn flag_at(value: &Value, keys: &[&str]) -> DetailValue {
    match at(value, keys).and_then(Value::as_bool) {
        Some(flag) => DetailValue::Flag(flag),
        None => String::new().into(),
    }
}

fn section(section: Section, body: SectionBody) -> DetailSection {
    DetailSection { section, body }
}

/// The app's own labels, and 「ID」 and the like.
fn fields<const N: usize>(rows: [(RowLabel, DetailValue); N]) -> SectionBody {
    SectionBody::Rows(rows.into())
}

/// Labels and values that are both the host's.
fn pairs(pairs: Vec<(String, impl Into<DetailValue>)>) -> SectionBody {
    SectionBody::Rows(
        pairs
            .into_iter()
            .map(|(label, value)| (RowLabel::Raw(label), value.into()))
            .collect(),
    )
}

fn raw(label: &str) -> RowLabel {
    RowLabel::Raw(label.to_owned())
}

fn container(container: &Value) -> Vec<DetailSection> {
    let text_at = |keys: &[&str]| DetailValue::Text(string_at(container, keys));
    let words = |keys: &[&str]| DetailValue::Text(strings_at(container, keys).join(" "));

    // Where on the host each port is published; empty when it is not.
    let mut ports: Vec<(String, String)> = at(container, &["NetworkSettings", "Ports"])
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(port, bindings)| {
            let published = bindings
                .as_array()
                .into_iter()
                .flatten()
                .map(|binding| {
                    let (host, port) = (text(binding, "HostIp"), text(binding, "HostPort"));
                    match host {
                        "" | "0.0.0.0" => port.to_owned(),
                        host if host.contains(':') => format!("[{host}]:{port}"),
                        host => format!("{host}:{port}"),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            (port.clone(), published)
        })
        .collect();
    ports.sort();

    // Where from and where to.
    let mounts = items_at(container, &["Mounts"])
        .map(|mount| {
            let source = match text(mount, "Type") {
                "volume" => text(mount, "Name"),
                _ => text(mount, "Source"),
            };
            let destination = text(mount, "Destination").to_owned();
            let read_only = mount.get("RW").and_then(Value::as_bool) == Some(false);
            (
                source.to_owned(),
                if read_only {
                    DetailValue::ReadOnly(destination)
                } else {
                    DetailValue::Text(destination)
                },
            )
        })
        .collect();

    vec![
        section(
            Section::Basics,
            fields([
                (
                    RowLabel::Field(Field::Name),
                    string_at(container, &["Name"])
                        .trim_start_matches('/')
                        .to_owned()
                        .into(),
                ),
                (raw("ID"), text_at(&["Id"])),
                (RowLabel::Field(Field::Image), text_at(&["Config", "Image"])),
                (RowLabel::Field(Field::Created), text_at(&["Created"])),
                (
                    RowLabel::Field(Field::Entrypoint),
                    words(&["Config", "Entrypoint"]),
                ),
                (RowLabel::Field(Field::Command), words(&["Config", "Cmd"])),
            ]),
        ),
        section(Section::Ports, pairs(ports)),
        section(Section::Mounts, pairs(mounts)),
        section(
            Section::Environment,
            SectionBody::Text(strings_at(container, &["Config", "Env"])),
        ),
        section(
            Section::Labels,
            pairs(pairs_at(container, &["Config", "Labels"])),
        ),
    ]
}

fn volume(volume: &Value, used_by: &[String]) -> Vec<DetailSection> {
    let field = |field, key| {
        (
            RowLabel::Field(field),
            DetailValue::Text(string_at(volume, &[key])),
        )
    };
    vec![
        section(
            Section::Basics,
            fields([
                field(Field::Name, "Name"),
                field(Field::Driver, "Driver"),
                field(Field::Mountpoint, "Mountpoint"),
                field(Field::Scope, "Scope"),
                field(Field::Created, "CreatedAt"),
            ]),
        ),
        section(Section::Users, SectionBody::List(used_by.to_vec())),
        section(Section::Options, pairs(pairs_at(volume, &["Options"]))),
        section(Section::Labels, pairs(pairs_at(volume, &["Labels"]))),
    ]
}

fn image(image: &Value, used_by: &[String]) -> Vec<DetailSection> {
    let field = |field, text: String| (RowLabel::Field(field), DetailValue::Text(text));
    let platform = [
        string_at(image, &["Os"]),
        string_at(image, &["Architecture"]),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("/");
    let layers = at(image, &["RootFS", "Layers"])
        .and_then(Value::as_array)
        .map_or(String::new(), |layers| layers.len().to_string());
    let mut ports: Vec<String> = at(image, &["Config", "ExposedPorts"])
        .and_then(Value::as_object)
        .map(|ports| ports.keys().cloned().collect())
        .unwrap_or_default();
    ports.sort();
    vec![
        section(
            Section::Basics,
            fields([
                (
                    raw("ID"),
                    string_at(image, &["Id"])
                        .trim_start_matches("sha256:")
                        .to_owned()
                        .into(),
                ),
                field(Field::Tags, strings_at(image, &["RepoTags"]).join("\n")),
                field(
                    Field::Digests,
                    strings_at(image, &["RepoDigests"]).join("\n"),
                ),
                field(Field::Created, string_at(image, &["Created"])),
                (
                    RowLabel::Field(Field::Size),
                    at(image, &["Size"])
                        .and_then(Value::as_u64)
                        .map_or(String::new().into(), DetailValue::Bytes),
                ),
                field(Field::Platform, platform),
                field(Field::Layers, layers),
                field(Field::Author, string_at(image, &["Author"])),
            ]),
        ),
        section(Section::Users, SectionBody::List(used_by.to_vec())),
        section(
            Section::Config,
            fields([
                field(
                    Field::Entrypoint,
                    strings_at(image, &["Config", "Entrypoint"]).join(" "),
                ),
                field(
                    Field::Command,
                    strings_at(image, &["Config", "Cmd"]).join(" "),
                ),
                field(
                    Field::WorkingDir,
                    string_at(image, &["Config", "WorkingDir"]),
                ),
                field(Field::User, string_at(image, &["Config", "User"])),
                field(Field::ExposedPorts, ports.join(", ")),
            ]),
        ),
        section(
            Section::Environment,
            SectionBody::Text(strings_at(image, &["Config", "Env"])),
        ),
        section(
            Section::Labels,
            pairs(pairs_at(image, &["Config", "Labels"])),
        ),
    ]
}

/// Its containers are those running on it, with their addresses.
fn network(network: &Value) -> Vec<DetailSection> {
    let field = |field, key| {
        (
            RowLabel::Field(field),
            DetailValue::Text(string_at(network, &[key])),
        )
    };
    let subnets = items_at(network, &["IPAM", "Config"])
        .map(|config| {
            (
                text(config, "Subnet").to_owned(),
                match text(config, "Gateway") {
                    "" => String::new().into(),
                    gateway => DetailValue::Gateway(gateway.to_owned()),
                },
            )
        })
        .collect();
    let mut containers: Vec<(String, String)> = at(network, &["Containers"])
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(_, container)| {
            (
                text(container, "Name").to_owned(),
                [
                    text(container, "IPv4Address"),
                    text(container, "IPv6Address"),
                ]
                .into_iter()
                .filter(|address| !address.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
            )
        })
        .collect();
    containers.sort();
    vec![
        section(
            Section::Basics,
            fields([
                field(Field::Name, "Name"),
                (raw("ID"), string_at(network, &["Id"]).into()),
                field(Field::Driver, "Driver"),
                field(Field::Scope, "Scope"),
                field(Field::Created, "Created"),
                (raw("IPv6"), flag_at(network, &["EnableIPv6"])),
                (
                    RowLabel::Field(Field::Internal),
                    flag_at(network, &["Internal"]),
                ),
            ]),
        ),
        section(Section::Subnets, pairs(subnets)),
        section(Section::Containers, pairs(containers)),
        section(Section::Options, pairs(pairs_at(network, &["Options"]))),
        section(Section::Labels, pairs(pairs_at(network, &["Labels"]))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(sections: &[DetailSection], section: Section) -> SectionBody {
        sections
            .iter()
            .find(|each| each.section == section)
            .unwrap_or_else(|| panic!("no {section:?}"))
            .body
            .clone()
    }

    fn row(sections: &[DetailSection], section: Section, label: RowLabel) -> DetailValue {
        let SectionBody::Rows(rows) = body(sections, section) else {
            panic!("{section:?} has no rows");
        };
        rows.into_iter()
            .find(|(each, _)| *each == label)
            .unwrap_or_else(|| panic!("no {label:?} in {section:?}"))
            .1
    }

    fn field(sections: &[DetailSection], section: Section, field: Field) -> DetailValue {
        row(sections, section, RowLabel::Field(field))
    }

    fn said(text: &str) -> DetailValue {
        DetailValue::Text(text.into())
    }

    #[test]
    fn a_containers_details_come_from_docker_inspect() {
        let details = parse_details(
            DockerObject::Container,
            r#"[{"Id":"f8664a4a9b8d","Name":"/forex-web","Created":"2026-09-07T10:59:16.371325789Z",
            "State":{"Status":"running"},
            "Config":{"Image":"registry.example.com/forex-web:latest","Entrypoint":["docker-entrypoint.sh"],
              "Cmd":["node","./dist/server/entry.mjs"],"Env":["TZ=Asia/Shanghai","PORT=4321"],"Labels":{}},
            "NetworkSettings":{"Ports":{"4321/tcp":[{"HostIp":"127.0.0.1","HostPort":"4321"}],"9229/tcp":null}},
            "Mounts":[{"Type":"volume","Name":"web-data","Source":"/var/lib/docker/volumes/web-data/_data","Destination":"/data","RW":true},
              {"Type":"bind","Source":"/etc/localtime","Destination":"/etc/localtime","RW":false}]}]"#,
            &[],
        )
        .expect("details");
        assert_eq!(
            field(&details, Section::Basics, Field::Name),
            said("forex-web")
        );
        assert_eq!(
            field(&details, Section::Basics, Field::Entrypoint),
            said("docker-entrypoint.sh")
        );
        assert_eq!(
            field(&details, Section::Basics, Field::Command),
            said("node ./dist/server/entry.mjs")
        );
        assert_eq!(
            body(&details, Section::Ports),
            SectionBody::Rows(vec![
                (raw("4321/tcp"), said("127.0.0.1:4321")),
                (raw("9229/tcp"), said("")),
            ])
        );
        assert_eq!(
            body(&details, Section::Mounts),
            SectionBody::Rows(vec![
                (raw("web-data"), said("/data")),
                (
                    raw("/etc/localtime"),
                    DetailValue::ReadOnly("/etc/localtime".into())
                ),
            ])
        );
        assert_eq!(
            body(&details, Section::Environment),
            SectionBody::Text(vec!["TZ=Asia/Shanghai".into(), "PORT=4321".into()])
        );
        assert!(body(&details, Section::Labels).is_empty());
        let gone = "Error: No such object";
        assert_eq!(parse_details(DockerObject::Container, gone, &[]), None);
        assert_eq!(parse_details(DockerObject::Container, "[]", &[]), None);
    }

    #[test]
    fn volumes_images_and_networks_have_details_too() {
        let volume = parse_details(
            DockerObject::Volume,
            r#"[{"CreatedAt":"2026-09-01T08:00:00+08:00","Driver":"local","Labels":{"com.docker.compose.project":"vaultwarden"},
            "Mountpoint":"/var/lib/docker/volumes/vw-data/_data","Name":"vw-data","Options":null,"Scope":"local"}]"#,
            &["vaultwarden".into()],
        )
        .expect("volume");
        assert_eq!(
            field(&volume, Section::Basics, Field::Mountpoint),
            said("/var/lib/docker/volumes/vw-data/_data")
        );
        assert_eq!(
            body(&volume, Section::Users),
            SectionBody::List(vec!["vaultwarden".into()])
        );
        assert!(body(&volume, Section::Options).is_empty());
        assert_eq!(
            row(&volume, Section::Labels, raw("com.docker.compose.project")),
            said("vaultwarden")
        );

        let image = parse_details(
            DockerObject::Image,
            r#"[{"Id":"sha256:4a3b5c6d7e8f9a","RepoTags":["hello-world:latest"],"RepoDigests":[],
            "Created":"2025-08-09T10:00:00Z","Size":10072,"Os":"linux","Architecture":"amd64","Author":"",
            "Config":{"Cmd":["/hello"],"Entrypoint":null,"Env":["PATH=/usr/bin"],"WorkingDir":"","ExposedPorts":{"80/tcp":{}}},
            "RootFS":{"Layers":["sha256:a","sha256:b"]}}]"#,
            &[],
        )
        .expect("image");
        let basics = |name| field(&image, Section::Basics, name);
        assert_eq!(
            row(&image, Section::Basics, raw("ID")),
            said("4a3b5c6d7e8f9a")
        );
        assert_eq!(basics(Field::Size), DetailValue::Bytes(10072));
        assert_eq!(basics(Field::Platform), said("linux/amd64"));
        assert_eq!(basics(Field::Layers), said("2"));
        assert_eq!(basics(Field::Author), said(""));
        assert_eq!(
            field(&image, Section::Config, Field::Command),
            said("/hello")
        );
        assert_eq!(
            field(&image, Section::Config, Field::ExposedPorts),
            said("80/tcp")
        );
        assert!(body(&image, Section::Users).is_empty());

        let network = parse_details(
            DockerObject::Network,
            r#"[{"Name":"php-56_default","Id":"n2","Created":"2026-09-01T08:00:00Z","Scope":"local","Driver":"bridge",
            "EnableIPv6":false,"Internal":false,"IPAM":{"Config":[{"Subnet":"172.18.0.0/16","Gateway":"172.18.0.1"}]},
            "Containers":{"aaa111":{"Name":"php56","IPv4Address":"172.18.0.2/16","IPv6Address":""}},"Options":{},"Labels":{}}]"#,
            &[],
        )
        .expect("network");
        assert_eq!(
            row(&network, Section::Basics, raw("IPv6")),
            DetailValue::Flag(false)
        );
        assert_eq!(
            row(&network, Section::Subnets, raw("172.18.0.0/16")),
            DetailValue::Gateway("172.18.0.1".into())
        );
        assert_eq!(
            row(&network, Section::Containers, raw("php56")),
            said("172.18.0.2/16")
        );
    }
}
