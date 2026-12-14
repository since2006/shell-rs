//! One reading of a host's containers: the command, and the parser for
//! what `docker ps` and `docker stats` print.

use std::collections::HashMap;

use super::{Container, ContainerHealth, ContainerState, ContainerStats, Containers};

/// How long each `docker` gets: a daemon that hangs leaves its clients
/// waiting for good, one more every reading.
pub const DOCKER_TIMEOUT: u32 = 10;

/// Who runs `docker`: as is for root and for a member of the `docker`
/// group, else `sudo -n`, which fails rather than asks when it needs a
/// password. As the right sidebar's Docker does. Each runs under `timeout`
/// where the host has it, which stops it with TERM, so that `sudo` passes
/// it on.
fn prelude() -> String {
    format!(
        "export LC_ALL=C PATH=$PATH:/usr/local/bin; \
         if command -v docker >/dev/null 2>&1; then \
         t=; if command -v timeout >/dev/null 2>&1; then t=\"timeout {DOCKER_TIMEOUT}\"; fi; \
         if test \"$(id -u)\" = 0 || $t docker version >/dev/null 2>&1; then d=docker; else d=\"sudo -n docker\"; fi; "
    )
}

/// One line a container: `|` comes in none of these, and the project,
/// which might, comes last.
const LIST: &str = "echo @@ps; \
$t $d ps -a --format \"{{.ID}}|{{.Names}}|{{.Status}}|{{.Label \\\"com.docker.compose.project\\\"}}\" 2>&1; \
echo \"@@status $?\"; ";

const STATS: &str = "echo @@stats; \
$t $d stats --no-stream --format \"{{.ID}}|{{.CPUPerc}}|{{.MemUsage}}|{{.NetIO}}\" 2>&1; \
echo \"@@status $?\"; ";

/// What runs on the host for a reading: `docker ps -a`, and with `stats`
/// `docker stats` too, each under an `@@` line with how it exited after
/// it; `@@missing` where there is no `docker`.
///
/// One line, in single quotes for `sh -c`, so that whatever the login shell
/// is it hands the script to `sh` untouched.
pub fn command(stats: bool) -> String {
    let mut script = prelude();
    script.push_str(LIST);
    if stats {
        script.push_str(STATS);
    }
    script.push_str("else echo @@missing; fi");
    format!("sh -c '{script}'")
}

#[derive(Debug, PartialEq)]
pub(crate) enum Parsed {
    /// No `docker` on the host.
    Missing,
    /// `docker ps` failed: no permission, or no daemon to ask.
    Failed,
    /// `docker ps` or `docker stats` did not answer in time and was
    /// stopped: the daemon hangs.
    TimedOut,
    Read(Containers),
}

#[derive(Default)]
struct Part<'a> {
    lines: Vec<&'a str>,
    status: Option<i32>,
}

pub(crate) fn parse(output: &str) -> Parsed {
    let mut parts: HashMap<&str, Part> = HashMap::new();
    let mut current = None;
    for line in output.lines() {
        if let Some(status) = line.strip_prefix("@@status ") {
            if let Some(part) = current.and_then(|name| parts.get_mut(name)) {
                part.status = status.trim().parse().ok();
            }
        } else if let Some(name) = line.strip_prefix("@@") {
            let name = name.trim();
            parts.entry(name).or_default();
            current = Some(name);
        } else if let Some(part) = current.and_then(|name| parts.get_mut(name)) {
            part.lines.push(line);
        }
    }
    let Some(list) = parts.get("ps") else {
        return Parsed::Missing;
    };
    // `timeout` stopped it: 124, or 137 when TERM did not do.
    let timed_out = |part: &Part| matches!(part.status, Some(124 | 137));
    if timed_out(list) || parts.get("stats").is_some_and(timed_out) {
        return Parsed::TimedOut;
    }
    if list.status != Some(0) {
        return Parsed::Failed;
    }
    let stats = parts
        .get("stats")
        .filter(|part| part.status == Some(0))
        .map(|part| {
            part.lines
                .iter()
                .filter_map(|line| parse_stats(line))
                .collect()
        });
    Parsed::Read(Containers {
        list: list
            .lines
            .iter()
            .filter_map(|line| parse_container(line))
            .collect(),
        stats,
    })
}

/// 「4f0a1b2c3d4e|shop-web-1|Up 2 hours (healthy)|shop」.
fn parse_container(line: &str) -> Option<Container> {
    let mut fields = line.trim().splitn(4, '|');
    let (id, names, status) = (fields.next()?, fields.next()?, fields.next()?);
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    // A container linked under more than one name lists them all.
    let name = names.split(',').next().unwrap_or(names);
    Some(Container {
        id: id.to_owned(),
        name: name.to_owned(),
        state: parse_state(status.trim()),
        project: fields
            .next()
            .map(str::trim)
            .filter(|project| !project.is_empty() && *project != "<no value>")
            .map(str::to_owned),
    })
}

/// The engine's words for a container's state, which `docker ps` does not
/// translate: 「Up 2 hours (unhealthy)」, 「Restarting (1) 5 seconds ago」,
/// 「Exited (137) 3 days ago」.
fn parse_state(status: &str) -> ContainerState {
    let code = |rest: &str| -> Option<i32> {
        rest.trim_start()
            .strip_prefix('(')?
            .split_once(')')?
            .0
            .trim()
            .parse()
            .ok()
    };
    if status == "Up" || status.starts_with("Up ") {
        let health = if status.ends_with("(Paused)") {
            return ContainerState::Paused;
        } else if status.contains("(unhealthy)") {
            Some(ContainerHealth::Unhealthy)
        } else if status.contains("(healthy)") {
            Some(ContainerHealth::Healthy)
        } else if status.contains("(health: starting)") {
            Some(ContainerHealth::Starting)
        } else {
            None
        };
        return ContainerState::Running(health);
    }
    if let Some(rest) = status.strip_prefix("Restarting") {
        return ContainerState::Restarting(code(rest));
    }
    if let Some(rest) = status.strip_prefix("Exited")
        && let Some(code) = code(rest)
    {
        return ContainerState::Exited(code);
    }
    match status {
        "Created" => ContainerState::Created,
        "Paused" => ContainerState::Paused,
        "Dead" => ContainerState::Dead,
        "Removal In Progress" => ContainerState::Removing,
        other => ContainerState::Other(other.to_owned()),
    }
}

/// 「4f0a1b2c3d4e|0.15%|12.3MiB / 1.944GiB|1.2kB / 648B」.
fn parse_stats(line: &str) -> Option<(String, ContainerStats)> {
    let mut fields = line.trim().split('|');
    let (id, cpu, memory, network) = (
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
    );
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |text: &str| -> (Option<u64>, Option<u64>) {
        match text.split_once('/') {
            Some((first, second)) => (bytes(first), bytes(second)),
            None => (None, None),
        }
    };
    let (memory, memory_limit) = pair(memory);
    let (received, sent) = pair(network);
    Some((
        id.to_owned(),
        ContainerStats {
            cpu: percent(cpu),
            memory,
            memory_limit: memory_limit.filter(|limit| *limit > 0),
            received,
            sent,
        },
    ))
}

/// 「0.15%」; `None` for the 「--」 of a container stopping meanwhile.
fn percent(text: &str) -> Option<f64> {
    text.trim()
        .strip_suffix('%')?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|percent| percent.is_finite() && *percent >= 0.)
}

/// 「12.3MiB」 in powers of 1024, as Docker gives memory, or 「1.2kB」 in
/// powers of 1000, as it gives the network.
fn bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number.parse().ok()?;
    let scale: f64 = match unit.trim() {
        "B" | "" => 1.,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        "KiB" => 1024.,
        "MiB" => 1024f64.powi(2),
        "GiB" => 1024f64.powi(3),
        "TiB" => 1024f64.powi(4),
        "PiB" => 1024f64.powi(5),
        _ => return None,
    };
    let value = number * scale;
    (value.is_finite() && value >= 0.).then_some(value as u64)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::containers::ContainerTrouble;

    /// A host with a Compose project, one container restarting, one that
    /// crashed and one stopped as asked; two running ones' stats.
    pub(crate) const HOST: &str = "\
@@ps
4f0a1b2c3d4e|shop-web-1|Up 2 hours (healthy)|shop
9a8b7c6d5e4f|shop-db-1|Up 2 hours (unhealthy)|shop
1234567890ab|worker|Restarting (1) 5 seconds ago|<no value>
abcdefabcdef|migrate|Exited (1) 3 hours ago|shop
0f0f0f0f0f0f|old,legacy/alias|Exited (0) 3 weeks ago|
@@status 0
@@stats
4f0a1b2c3d4e|153.20%|512MiB / 1.944GiB|1.2kB / 648B
9a8b7c6d5e4f|0.05%|1.5GiB / 0B|3.4GB / 120MB
@@status 0
";

    const MIB: u64 = 1 << 20;

    fn containers(output: &str) -> Containers {
        match parse(output) {
            Parsed::Read(containers) => containers,
            other => panic!("not read: {other:?}"),
        }
    }

    #[test]
    fn docker_ps_gives_each_container_and_its_state() {
        let containers = containers(HOST);
        let names: Vec<&str> = containers.list.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["shop-web-1", "shop-db-1", "worker", "migrate", "old"]
        );
        let web = &containers.list[0];
        assert_eq!(web.id, "4f0a1b2c3d4e");
        assert_eq!(
            web.state,
            ContainerState::Running(Some(ContainerHealth::Healthy))
        );
        assert_eq!(web.project.as_deref(), Some("shop"));
        assert_eq!(containers.list[2].project, None, "no label");
        assert_eq!(containers.list[4].project, None);
        let troubles: Vec<Option<ContainerTrouble>> =
            containers.list.iter().map(Container::trouble).collect();
        assert_eq!(
            troubles,
            [
                None,
                Some(ContainerTrouble::Unhealthy),
                Some(ContainerTrouble::Restarting),
                Some(ContainerTrouble::Crashed(1)),
                None,
            ]
        );
        assert_eq!(containers.running(), 2);
        assert_eq!(containers.stopped(), 1);
    }

    #[test]
    fn docker_stats_gives_what_each_takes() {
        let stats = containers(HOST).stats.expect("asked");
        let web = stats["4f0a1b2c3d4e"];
        assert_eq!(web.cpu, Some(153.2));
        assert_eq!(web.memory, Some(512 * MIB));
        assert_eq!(web.memory_limit, Some((1.944 * 1024. * MIB as f64) as u64));
        assert_eq!(web.received, Some(1200));
        assert_eq!(web.sent, Some(648));
        let db = stats["9a8b7c6d5e4f"];
        assert_eq!(db.memory, Some(1536 * MIB));
        assert_eq!(db.memory_limit, None, "0B is no limit read");
        assert_eq!(db.received, Some(3_400_000_000));

        // Not asked for: none, which is not 「none running」.
        let list = HOST.split("@@stats").next().unwrap();
        assert_eq!(containers(list).stats, None);
        assert_eq!(
            containers("@@ps\n@@status 0\n@@stats\n@@status 0\n").stats,
            Some(HashMap::new())
        );
    }

    #[test]
    fn every_state_the_engine_says() {
        for (status, state) in [
            ("Up 3 seconds", ContainerState::Running(None)),
            ("Up About a minute", ContainerState::Running(None)),
            (
                "Up 2 minutes (health: starting)",
                ContainerState::Running(Some(ContainerHealth::Starting)),
            ),
            ("Up 4 days (Paused)", ContainerState::Paused),
            ("Paused", ContainerState::Paused),
            (
                "Restarting (137) Less than a second ago",
                ContainerState::Restarting(Some(137)),
            ),
            ("Exited (255) 2 months ago", ContainerState::Exited(255)),
            ("Created", ContainerState::Created),
            ("Dead", ContainerState::Dead),
            ("Removal In Progress", ContainerState::Removing),
            ("Stopped", ContainerState::Other("Stopped".into())),
        ] {
            assert_eq!(parse_state(status), state, "{status}");
        }
    }

    #[test]
    fn no_docker_and_a_docker_that_will_not_answer_are_nothing_to_show() {
        assert_eq!(parse("@@missing\n"), Parsed::Missing);
        assert_eq!(
            parse(
                "@@ps\npermission denied while trying to connect to the Docker daemon socket\n\
                 @@status 1\n"
            ),
            Parsed::Failed
        );
        assert_eq!(
            parse("@@ps\nsudo: a password is required\n@@status 1\n"),
            Parsed::Failed
        );
        // Cut off before it said how it went.
        assert_eq!(
            parse("@@ps\n4f0a1b2c3d4e|web|Up 2 hours|\n"),
            Parsed::Failed
        );
        assert_eq!(parse("@@ps\n@@status 124\n"), Parsed::TimedOut);
        assert_eq!(
            parse("@@ps\n@@status 0\n@@stats\n@@status 137\n"),
            Parsed::TimedOut
        );
    }

    #[test]
    fn what_docker_says_besides_is_no_container() {
        let containers = containers(
            "@@ps\nWARNING: Error loading config file\n4f0a1b2c3d4e|web|Up 2 hours|\n@@status 0\n\
             @@stats\nnot a line\n4f0a1b2c3d4e|--|-- / --|-- / --\n@@status 0\n",
        );
        assert_eq!(containers.list.len(), 1);
        let stats = containers.stats.unwrap();
        assert_eq!(stats["4f0a1b2c3d4e"], ContainerStats::default());
    }

    #[test]
    fn the_commands_survive_any_login_shell() {
        for stats in [false, true] {
            let command = command(stats);
            let script = crate::testing::script(&command);
            assert!(!script.contains('\''), "{command}");
            assert!(!script.contains('!'), "{command}");
            assert!(!script.contains('\n'), "{command}");
            assert!(!script.contains("\\\\"), "{command}");
        }
        assert!(!command(false).contains("stats"));
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_are_valid_sh() {
        for stats in [false, true] {
            assert!(crate::testing::sh_accepts(crate::testing::script(
                &command(stats)
            )));
        }
    }

    /// The script, run by this machine's `sh` with `docker`, `id` and
    /// `sudo` stood in for, asks Docker as the parser reads it, and goes
    /// through `sudo -n` when Docker turns the user away.
    #[cfg(unix)]
    #[test]
    fn the_script_asks_docker() {
        let bin = crate::testing::Tools::new();
        let list = HOST
            .split("@@ps\n")
            .nth(1)
            .and_then(|rest| rest.split("@@status").next())
            .unwrap();
        let stats = HOST
            .split("@@stats\n")
            .nth(1)
            .and_then(|rest| rest.split("@@status").next())
            .unwrap();
        let docker = |allowed: &str| {
            format!(
                "test -n \"$SUDO\" || test {allowed} = yes || {{ echo denied; exit 1; }}\n\
                 case \"$1 $2 $3\" in\n\
                 \"version  \") exit 0;;\n\
                 \"ps -a --format\") test \"$4\" = '{{{{.ID}}}}|{{{{.Names}}}}|{{{{.Status}}}}|{{{{.Label \"com.docker.compose.project\"}}}}' || exit 2; printf '%s' '{list}';;\n\
                 \"stats --no-stream --format\") test \"$4\" = '{{{{.ID}}}}|{{{{.CPUPerc}}}}|{{{{.MemUsage}}}}|{{{{.NetIO}}}}' || exit 2; printf '%s' '{stats}';;\n\
                 *) exit 2;;\n\
                 esac\n"
            )
        };
        bin.tool("docker", &docker("yes"));
        bin.tool("id", "echo 1000\n");
        bin.tool(
            "timeout",
            "test \"$1\" = 10 || exit 2\nshift\nexec \"$@\"\n",
        );
        bin.tool(
            "sudo",
            "test \"$1\" = -n || exit 2\nshift\nSUDO=1 exec \"$@\"\n",
        );
        let script = |stats: bool| {
            crate::testing::script(&command(stats)).replace("/usr/local/bin", &bin.path())
        };

        let output = bin.sh(&script(true));
        let read = containers(&output);
        assert_eq!(read.list.len(), 5, "{output}");
        assert_eq!(read.stats.map(|stats| stats.len()), Some(2), "{output}");
        let output = bin.sh(&script(false));
        assert_eq!(containers(&output).stats, None, "{output}");

        // Not in the group: through sudo.
        bin.tool("docker", &docker("no"));
        let output = bin.sh(&script(true));
        assert_eq!(containers(&output).list.len(), 5, "{output}");

        bin.remove("docker");
        assert_eq!(bin.sh(&script(true)), "@@missing\n");
    }
}
