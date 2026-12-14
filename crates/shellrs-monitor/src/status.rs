//! Reading how busy a Linux host is: one command, and the parser for what
//! it prints. The load is read every time; the rest only as asked.

use std::collections::HashMap;
use std::time::Duration;

pub use crate::process::PROCESS_LIMIT;
use crate::process::{ProcessStat, USERS, parse_users, processes_part};
use crate::sections::Sections;

/// Which parts a reading asks for besides the load, which every one does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// Host name, architecture, system, kernel, CPU model and page size:
    /// once per connection, as they do not change while connected.
    pub system: bool,
    /// Every half minute or so: disks fill slowly, and `df` is the slowest
    /// part of a reading.
    pub disks: bool,
    /// What a page of details shows besides: TCP, the users and the
    /// processes.
    pub details: bool,
    /// Also for the details, every half minute: systemd's failed units.
    pub services: bool,
}

/// The parts asked once per connection.
const SYSTEM: &str = "echo @@host; uname -n; echo @@arch; uname -m; \
echo @@os; (. /etc/os-release && echo \"$PRETTY_NAME\") 2>/dev/null || uname -sr; \
echo @@kernel; uname -r; \
echo @@cpu; grep -E \"^(model name|Hardware|Processor|cpu model)\" /proc/cpuinfo | head -n 1; \
echo @@page; getconf PAGESIZE 2>/dev/null; ";

/// The load, every reading. Shell built-ins only (`read`, `case`, `echo`),
/// so the one process a reading starts on the host is the `sh` running it;
/// `/proc/stat` and `/proc/meminfo` are read only as far as the lines it
/// needs, which come first. `/proc/diskstats` too, for how busy the disks
/// are.
const LOAD: &str = "echo @@uptime; read -r line < /proc/uptime; echo \"$line\"; \
echo @@loadavg; read -r line < /proc/loadavg; echo \"$line\"; \
echo @@stat; while read -r line; do case \"$line\" in cpu*) echo \"$line\";; *) break;; esac; \
done < /proc/stat; \
echo @@memory; while read -r line; do case \"$line\" in \
MemTotal:*|MemFree:*|MemAvailable:*|Buffers:*|Cached:*|SwapTotal:*) echo \"$line\";; \
SwapFree:*) echo \"$line\"; break;; esac; done < /proc/meminfo; \
echo @@net; while read -r line; do echo \"$line\"; done < /proc/net/dev; \
echo @@route; while read -r line; do echo \"$line\"; done < /proc/net/route; \
echo @@diskstats; while read -r line; do echo \"$line\"; done < /proc/diskstats; ";

/// `df -l` keeps to local file systems, so a dead network mount cannot hold
/// it up; a `df` without `-l` (BusyBox) runs plain.
const DISKS: &str = "echo @@df; df -kPl 2>/dev/null || df -kP 2>/dev/null; ";

/// The details' TCP counts.
const TCP: &str = "echo @@snmp; while read -r line; do case \"$line\" in Tcp:*) echo \"$line\";; esac; \
done < /proc/net/snmp; \
echo @@sockstat; while read -r line; do echo \"$line\"; done < /proc/net/sockstat; ";

/// Only where there is a systemd to ask: no part at all otherwise.
const SERVICES: &str = "if command -v systemctl >/dev/null 2>&1; then echo @@failed; \
systemctl list-units --state=failed --no-legend --plain --no-pager 2>/dev/null; fi; ";

/// What runs on the host for a reading: `/proc` and `df`, each part under
/// an `@@` line of its own.
///
/// One line, in single quotes for `sh -c`, so that whatever the login shell
/// is (bash, zsh, fish, csh) it hands the script to `sh` untouched: the
/// script has no single quote, and no `!` for csh to expand.
pub(crate) fn command(parts: Parts) -> String {
    let mut script = String::from("export LC_ALL=C; if test -r /proc/stat; then ");
    if parts.system {
        script.push_str(SYSTEM);
    }
    script.push_str(LOAD);
    if parts.disks {
        script.push_str(DISKS);
    }
    if parts.details {
        script.push_str(TCP);
        script.push_str(USERS);
        script.push_str(&processes_part());
    }
    if parts.services {
        script.push_str(SERVICES);
    }
    script.push_str("else echo @@unsupported; uname -s; fi");
    format!("sh -c '{script}'")
}

/// What the command's output said.
#[derive(Debug, PartialEq)]
pub(crate) enum Parsed {
    Reading(Box<Reading>),
    /// Not a Linux host. Holds `uname -s` when the host has one: 「Darwin」.
    Unsupported(Option<String>),
}

/// One look at a host: its counters at that moment, and the parts asked
/// for besides.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub system: Option<SystemInfo>,
    pub uptime: Option<Duration>,
    pub load: Option<LoadAverage>,
    /// CPU time since boot: the whole machine, then each core.
    pub cpu: CpuTimes,
    pub cores: Vec<CpuTimes>,
    pub memory: Memory,
    pub interfaces: Vec<InterfaceCounters>,
    /// The interface the default route goes out of: the host's main one.
    pub default_route: Option<String>,
    pub disks: Option<Vec<DiskUsage>>,
    pub disk_io: Option<Vec<DiskCounters>>,
    pub tcp: Option<TcpCounts>,
    pub users: Option<HashMap<u32, String>>,
    pub processes: Option<Vec<ProcessStat>>,
    /// The host has more processes than a reading lists.
    pub more_processes: bool,
    /// `None` where there is no systemd.
    pub failed_units: Option<Vec<String>>,
}

/// What does not change while connected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub host_name: String,
    pub arch: String,
    /// The distribution's own name, 「Debian GNU/Linux 12 (bookworm)」.
    pub os: String,
    pub kernel: String,
    pub cpu_model: String,
    /// What resident memory counts in; 4 KiB on most hosts.
    pub page_size: Option<u64>,
}

/// CPU time since boot, in the kernel's ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    /// Taken by the hypervisor for other guests.
    pub steal: u64,
}

impl CpuTimes {
    pub fn busy(&self) -> u64 {
        self.user + self.nice + self.system + self.irq + self.softirq + self.steal
    }

    pub fn waiting(&self) -> u64 {
        self.idle + self.iowait
    }

    pub fn total(&self) -> u64 {
        self.busy() + self.waiting()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoadAverage {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
    /// Running now, of all the tasks there are.
    pub running: Option<u64>,
    pub tasks: Option<u64>,
}

/// In bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    /// What programs could still have without swapping: free memory, and
    /// the cache the kernel would give up.
    pub available: u64,
    pub free: u64,
    pub buffers: u64,
    pub cached: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

impl Memory {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn swap_used(&self) -> u64 {
        self.swap_total.saturating_sub(self.swap_free)
    }

    pub fn percent(&self) -> f64 {
        share(self.used(), self.total)
    }

    pub fn swap_percent(&self) -> f64 {
        share(self.swap_used(), self.swap_total)
    }
}

/// Bytes through a network interface since it came up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InterfaceCounters {
    pub name: String,
    pub received: u64,
    pub transmitted: u64,
}

/// A mounted file system, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskUsage {
    pub mount: String,
    pub total: u64,
    pub used: u64,
    pub available: u64,
}

impl DiskUsage {
    /// As `df` counts it: the share taken of the space ordinary users can
    /// have, which leaves out what is reserved for root.
    pub fn percent(&self) -> f64 {
        share(self.used, self.used + self.available)
    }
}

/// Bytes read from and written to a disk since boot, and how long it has
/// been busy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskCounters {
    pub name: String,
    pub read: u64,
    pub written: u64,
    /// Milliseconds with I/O under way, `iostat`'s base for %util; `None`
    /// where the kernel's lines are too short to have it.
    pub busy: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TcpCounts {
    pub established: Option<u64>,
    pub time_wait: Option<u64>,
    /// Every TCP socket open, listening ones included.
    pub in_use: Option<u64>,
}

pub(crate) fn share(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.
    } else {
        part as f64 * 100. / whole as f64
    }
}

pub(crate) fn parse(output: &str) -> Parsed {
    let sections = Sections::new(output);
    let (cpu, cores) = parse_stat(sections.lines("stat"));
    let Some(cpu) = cpu else {
        // A shell other than sh's (cmd.exe) prints nothing we know.
        return Parsed::Unsupported(sections.first("unsupported").map(str::to_owned));
    };
    let first = |name: &str| sections.first(name).map(str::to_owned);
    Parsed::Reading(Box::new(Reading {
        // Each only when the reading asked for it.
        system: sections.has("host").then(|| SystemInfo {
            host_name: first("host").unwrap_or_default(),
            arch: first("arch").unwrap_or_default(),
            os: first("os").unwrap_or_else(|| "Linux".into()),
            kernel: first("kernel").unwrap_or_default(),
            cpu_model: sections
                .first("cpu")
                .and_then(|line| Some(line.split_once(':')?.1.trim().to_owned()))
                .unwrap_or_default(),
            page_size: sections.first("page").and_then(|page| page.parse().ok()),
        }),
        uptime: sections
            .first("uptime")
            .and_then(|line| line.split_whitespace().next()?.parse::<f64>().ok())
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok()),
        load: sections.first("loadavg").and_then(parse_load),
        cpu,
        cores,
        memory: parse_memory(sections.lines("memory")),
        interfaces: parse_interfaces(sections.lines("net")),
        default_route: parse_default_route(sections.lines("route")),
        disks: sections
            .has("df")
            .then(|| parse_disks(sections.lines("df"))),
        disk_io: sections
            .has("diskstats")
            .then(|| parse_disk_stats(sections.lines("diskstats"))),
        tcp: (sections.has("snmp") || sections.has("sockstat"))
            .then(|| parse_tcp(sections.lines("snmp"), sections.lines("sockstat"))),
        users: sections
            .has("users")
            .then(|| parse_users(sections.lines("users"))),
        processes: sections.has("processes").then(|| {
            sections
                .lines("processes")
                .iter()
                .filter_map(|line| ProcessStat::parse(line))
                .collect()
        }),
        more_processes: sections.has("more"),
        failed_units: sections
            .has("failed")
            .then(|| parse_failed_units(sections.lines("failed"))),
    }))
}

/// `/proc/stat`'s `cpu` lines: the machine, then each core.
fn parse_stat(lines: &[&str]) -> (Option<CpuTimes>, Vec<CpuTimes>) {
    let mut total = None;
    let mut cores = Vec::new();
    for line in lines {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        // user nice system idle iowait irq softirq steal; guest time is
        // already counted in user.
        let ticks: Vec<u64> = fields
            .take(8)
            .filter_map(|field| field.parse().ok())
            .collect();
        if ticks.len() < 4 {
            continue;
        }
        let tick = |index: usize| ticks.get(index).copied().unwrap_or(0);
        let times = CpuTimes {
            user: tick(0),
            nice: tick(1),
            system: tick(2),
            idle: tick(3),
            iowait: tick(4),
            irq: tick(5),
            softirq: tick(6),
            steal: tick(7),
        };
        if name == "cpu" {
            total = Some(times);
        } else if name.starts_with("cpu") {
            cores.push(times);
        }
    }
    (total, cores)
}

/// `/proc/loadavg`: 「0.20 0.18 0.12 1/80 11206」.
fn parse_load(line: &str) -> Option<LoadAverage> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let average = |index: usize| fields.get(index)?.parse::<f64>().ok();
    let tasks = fields.get(3).and_then(|tasks| tasks.split_once('/'));
    Some(LoadAverage {
        one: average(0)?,
        five: average(1)?,
        fifteen: average(2)?,
        running: tasks.and_then(|(running, _)| running.parse().ok()),
        tasks: tasks.and_then(|(_, all)| all.parse().ok()),
    })
}

/// `/proc/meminfo`, whose sizes are in KiB.
fn parse_memory(lines: &[&str]) -> Memory {
    let values: HashMap<&str, u64> = lines
        .iter()
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            let kib = value.split_whitespace().next()?.parse::<u64>().ok()?;
            Some((name.trim(), kib * 1024))
        })
        .collect();
    let value = |name: &str| values.get(name).copied().unwrap_or(0);
    let total = value("MemTotal");
    // Kernels before 3.14 have no MemAvailable; free, buffers and cache
    // come closest.
    let available = values
        .get("MemAvailable")
        .copied()
        .unwrap_or_else(|| value("MemFree") + value("Buffers") + value("Cached"));
    Memory {
        total,
        available: available.min(total),
        free: value("MemFree"),
        buffers: value("Buffers"),
        cached: value("Cached"),
        swap_total: value("SwapTotal"),
        swap_free: value("SwapFree").min(value("SwapTotal")),
    }
}

/// `/proc/net/dev`: received bytes first, transmitted bytes ninth.
fn parse_interfaces(lines: &[&str]) -> Vec<InterfaceCounters> {
    lines
        .iter()
        .filter_map(|line| {
            let (name, counters) = line.split_once(':')?;
            let counters: Vec<u64> = counters
                .split_whitespace()
                .map(|field| field.parse().ok())
                .collect::<Option<_>>()?;
            Some(InterfaceCounters {
                name: name.trim().to_owned(),
                received: *counters.first()?,
                transmitted: *counters.get(8)?,
            })
        })
        .collect()
}

/// `/proc/net/route`: the interface of the route to everywhere (destination
/// and mask all zeros), the lowest metric when there are several.
fn parse_default_route(lines: &[&str]) -> Option<String> {
    lines
        .iter()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (name, destination, metric, mask) = (
                fields.first()?,
                fields.get(1)?,
                fields.get(6)?,
                fields.get(7)?,
            );
            (*destination == "00000000" && *mask == "00000000")
                .then(|| (metric.parse::<u32>().unwrap_or(u32::MAX), name.to_string()))
        })
        .min()
        .map(|(_, name)| name)
}

/// `df -kP`, without what is not a disk.
fn parse_disks(lines: &[&str]) -> Vec<DiskUsage> {
    let mut disks: Vec<DiskUsage> = Vec::new();
    for line in lines {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 6 {
            continue;
        }
        let kib = |index: usize| fields[index].parse::<u64>().ok().map(|kib| kib * 1024);
        let (Some(total), Some(used), Some(available)) = (kib(1), kib(2), kib(3)) else {
            // The heading.
            continue;
        };
        // A mount point can hold spaces.
        let mount = fields[5..].join(" ");
        if total == 0 || !is_disk(fields[0], &mount) || disks.iter().any(|d| d.mount == mount) {
            continue;
        }
        disks.push(DiskUsage {
            mount,
            total,
            used,
            available,
        });
    }
    disks
}

/// Not memory file systems, the kernel's own, snaps or container layers,
/// nor the files a container has mounted from its host (Docker's
/// `/etc/hosts`, `/etc/hostname`, `/etc/resolv.conf`), which `df` lists
/// with the host's disk.
fn is_disk(source: &str, mount: &str) -> bool {
    const NOT_DISKS: [&str; 8] = [
        "tmpfs", "devtmpfs", "udev", "overlay", "shm", "none", "run", "efivarfs",
    ];
    const SYSTEM_MOUNTS: [&str; 7] = [
        "/dev",
        "/run",
        "/sys",
        "/proc",
        "/snap/",
        "/var/lib/docker/",
        "/etc/",
    ];
    !NOT_DISKS.contains(&source)
        && !source.starts_with("/dev/loop")
        && !SYSTEM_MOUNTS.iter().any(|prefix| mount.starts_with(prefix))
}

/// `/proc/diskstats`, whole disks only: a partition's I/O is its disk's
/// too, and loop and RAM devices are no disks.
fn parse_disk_stats(lines: &[&str]) -> Vec<DiskCounters> {
    lines
        .iter()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let name = *fields.get(2)?;
            if fields.len() < 10 || !is_whole_disk(name) {
                return None;
            }
            // Sectors of 512 bytes, whatever the disk's own.
            let sectors = |index: usize| Some(fields.get(index)?.parse::<u64>().ok()? * 512);
            Some(DiskCounters {
                name: name.to_owned(),
                read: sectors(5)?,
                written: sectors(9)?,
                busy: fields.get(12).and_then(|busy| busy.parse().ok()),
            })
        })
        .collect()
}

/// `sda`, `vdb`, `xvda`, `nvme0n1`, `mmcblk0`, `md0`: not `sda1`,
/// `nvme0n1p1`, `loop0` or `dm-0` (on top of a disk already counted).
fn is_whole_disk(name: &str) -> bool {
    let letters = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase());
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    for prefix in ["xvd", "sd", "vd", "hd"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return letters(rest);
        }
    }
    if let Some(rest) = name.strip_prefix("nvme") {
        return rest
            .split_once('n')
            .is_some_and(|(controller, namespace)| digits(controller) && digits(namespace));
    }
    if let Some(rest) = name
        .strip_prefix("mmcblk")
        .or_else(|| name.strip_prefix("md"))
    {
        return digits(rest);
    }
    false
}

/// `/proc/net/snmp`'s two `Tcp:` lines, names then values, and
/// `/proc/net/sockstat`'s `TCP:` line.
fn parse_tcp(snmp: &[&str], sockstat: &[&str]) -> TcpCounts {
    let mut counts = TcpCounts::default();
    let tcp: Vec<Vec<&str>> = snmp
        .iter()
        .filter(|line| line.starts_with("Tcp:"))
        .map(|line| line.split_whitespace().skip(1).collect())
        .collect();
    if let [names, values, ..] = tcp.as_slice() {
        for (name, value) in names.iter().zip(values) {
            if *name == "CurrEstab" {
                counts.established = value.parse().ok();
            }
        }
    }
    if let Some(line) = sockstat.iter().find(|line| line.starts_with("TCP:")) {
        let fields: Vec<&str> = line.split_whitespace().skip(1).collect();
        for [name, value] in fields.as_chunks::<2>().0 {
            match *name {
                "inuse" => counts.in_use = value.parse().ok(),
                "tw" => counts.time_wait = value.parse().ok(),
                _ => {}
            }
        }
    }
    counts
}

/// `systemctl list-units --state=failed --plain`: the unit first, after
/// the 「●」 older ones put before it.
fn parse_failed_units(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| {
            line.split_whitespace()
                .find(|field| *field != "●" && *field != "*")
                .map(str::to_owned)
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ProcessState;

    /// What a small Debian VPS answers, with every part asked for.
    pub(crate) const DEBIAN: &str = "\
@@host
VM236A61A0D4D4D22
@@arch
x86_64
@@os
Debian GNU/Linux 12 (bookworm)
@@kernel
6.1.0-18-amd64
@@cpu
model name\t: AMD EPYC-Milan Processor
@@page
4096
@@uptime
5359162.33 5293480.12
@@loadavg
0.20 0.18 0.12 1/80 11206
@@stat
cpu  4705 356 584 3699176 2311 0 158 77 0 0
cpu0 4705 356 584 3699176 2311 0 158 77 0 0
@@memory
MemTotal:         996608 kB
MemFree:          120000 kB
MemAvailable:     565480 kB
Buffers:           40000 kB
Cached:           400000 kB
SwapTotal:       1048572 kB
SwapFree:         996144 kB
@@net
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:   12345      67    0    0    0     0          0         0    12345      67    0    0    0     0       0          0
  eth0: 987654321  1000    0    0    0     0          0         0 123456789   900    0    0    0     0       0          0
docker0:       0       0    0    0    0     0          0         0        0     0    0    0    0     0       0          0
@@route
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
wg0\t00000000\t00000000\t0001\t0\t0\t50\t80000000\t0\t0\t0
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
@@df
Filesystem     1024-blocks    Used Available Capacity Mounted on
udev                483152       0    483152       0% /dev
tmpfs                99664     560     99104       1% /run
/dev/vda1          9656904 3240180   5994708      36% /
tmpfs               498304       0    498304       0% /dev/shm
/dev/vda15          126678   12068    114610      10% /boot/efi
/dev/loop0           65536   65536         0     100% /snap/core20/2105
/dev/sdb1         20511312  102400  19343952       1% /mnt/My Data
/dev/vda1          9656904 3240180   5994708      36% /etc/hosts
@@diskstats
 254       0 vda 12000 300 800000 9000 5000 2000 400000 7000 0 8000 16000
 254       1 vda1 11000 300 790000 8900 5000 2000 400000 7000 0 7900 15900
   7       0 loop0 50 0 1000 10 0 0 0 0 0 10 10
 259       0 nvme0n1 100 0 2000 10 100 0 4000 10 0 20 20
 259       1 nvme0n1p1 100 0 2000 10 100 0 4000 10 0 20 20
@@snmp
Tcp: RtoAlgorithm RtoMin RtoMax MaxConn ActiveOpens PassiveOpens AttemptFails EstabResets CurrEstab InSegs
Tcp: 1 200 120000 -1 1000 2000 30 40 12 99999
@@sockstat
sockets: used 180
TCP: inuse 9 orphan 0 tw 25 alloc 12 mem 2
UDP: inuse 3 mem 1
@@users
0 root
33 www-data
@@processes
0 1 (systemd) S 0 1 1 0 -1 4194560 9000 0 80 0 120 80 0 0 20 0 1 0 5 170000000 3000 18446744073709551615
0 2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 2 0 0 18446744073709551615
33 4242 (php-fpm: pool (www)) R 1 4242 4242 0 -1 4194624 500 0 0 0 300 100 0 0 20 0 4 0 900 300000000 5000 18446744073709551615
@@failed
nginx.service loaded failed failed A high performance web server
● cron.service loaded failed failed Regular background program processing daemon
";

    pub(crate) fn reading(output: &str) -> Reading {
        match parse(output) {
            Parsed::Reading(reading) => *reading,
            other => panic!("not read as Linux: {other:?}"),
        }
    }

    #[test]
    fn a_debian_host_reads_whole() {
        let reading = reading(DEBIAN);
        assert_eq!(
            reading.system,
            Some(SystemInfo {
                host_name: "VM236A61A0D4D4D22".into(),
                arch: "x86_64".into(),
                os: "Debian GNU/Linux 12 (bookworm)".into(),
                kernel: "6.1.0-18-amd64".into(),
                cpu_model: "AMD EPYC-Milan Processor".into(),
                page_size: Some(4096),
            })
        );
        assert_eq!(reading.uptime, Some(Duration::from_secs_f64(5359162.33)));
        assert_eq!(
            reading.load,
            Some(LoadAverage {
                one: 0.2,
                five: 0.18,
                fifteen: 0.12,
                running: Some(1),
                tasks: Some(80),
            })
        );
        assert_eq!(reading.cpu.busy(), 4705 + 356 + 584 + 158 + 77);
        assert_eq!(reading.cpu.waiting(), 3699176 + 2311);
        assert_eq!(reading.cores.len(), 1);
        assert_eq!(reading.memory.total, 996608 * 1024);
        assert_eq!(reading.memory.used(), (996608 - 565480) * 1024);
        assert_eq!(reading.memory.swap_used(), (1048572 - 996144) * 1024);
        let names: Vec<_> = reading.interfaces.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["lo", "eth0", "docker0"]);
        assert_eq!(reading.interfaces[1].received, 987654321);
        assert_eq!(reading.interfaces[1].transmitted, 123456789);
        // wg0's route covers half the addresses only.
        assert_eq!(reading.default_route.as_deref(), Some("eth0"));
        let disks = reading.disks.expect("asked for");
        let mounts: Vec<_> = disks.iter().map(|d| d.mount.as_str()).collect();
        // Not a container's /etc/hosts, which is the host's disk again.
        assert_eq!(mounts, ["/", "/boot/efi", "/mnt/My Data"]);
        assert_eq!(disks[0].used, 3240180 * 1024);
        // Whole disks only.
        let disk_io = reading.disk_io.expect("every reading's");
        let names: Vec<_> = disk_io.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["vda", "nvme0n1"]);
        assert_eq!(
            disk_io[0],
            DiskCounters {
                name: "vda".into(),
                read: 800000 * 512,
                written: 400000 * 512,
                // Milliseconds busy, `iostat`'s base for %util.
                busy: Some(8000),
            }
        );
        assert_eq!(
            reading.tcp,
            Some(TcpCounts {
                established: Some(12),
                time_wait: Some(25),
                in_use: Some(9),
            })
        );
        assert_eq!(reading.users.expect("asked for")[&33], "www-data");
        // Not the kernel thread; a name may hold spaces and parentheses.
        let processes = reading.processes.expect("asked for");
        let names: Vec<_> = processes.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["systemd", "php-fpm: pool (www)"]);
        let php = &processes[1];
        assert_eq!(
            (php.pid, php.uid, php.state, php.ticks, php.info.threads),
            (4242, Some(33), ProcessState::Running, 400, 4)
        );
        assert_eq!(php.rss_pages, 5000);
        assert!(!reading.more_processes);
        assert_eq!(
            reading.failed_units,
            Some(vec!["nginx.service".into(), "cron.service".into()])
        );
    }

    #[test]
    fn parts_not_asked_for_are_not_there() {
        let reading = reading(
            "@@uptime\n100.5 90\n@@stat\ncpu  1 0 1 10 0 0 0 0 0 0\n\
             @@memory\nMemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 50 kB\nCached: 250 kB\n",
        );
        assert_eq!(reading.system, None);
        assert_eq!(reading.load, None);
        assert_eq!(reading.disks, None);
        assert_eq!(reading.disk_io, None);
        assert_eq!(reading.tcp, None);
        assert_eq!(reading.processes, None);
        // Where there is no systemd, none: not 「no failed units」.
        assert_eq!(reading.failed_units, None);
        // Kernels before 3.14 have no MemAvailable.
        assert_eq!(reading.memory.used(), 600 * 1024);
        assert_eq!(reading.memory.swap_total, 0);
    }

    #[test]
    fn a_host_without_proc_says_what_it_is() {
        assert_eq!(
            parse("@@unsupported\nDarwin\n"),
            Parsed::Unsupported(Some("Darwin".into()))
        );
        // cmd.exe has nothing to say to `sh -c`.
        assert_eq!(parse(""), Parsed::Unsupported(None));
    }

    #[test]
    fn a_host_with_more_processes_than_a_reading_lists_says_so() {
        let reading = reading(&format!("{DEBIAN}@@more\n"));
        assert!(reading.more_processes);
        assert_eq!(reading.processes.map(|p| p.len()), Some(2));
    }

    #[test]
    fn disks_count_like_df_without_the_reserved_space() {
        let disk = DiskUsage {
            mount: "/".into(),
            total: 100,
            used: 33,
            available: 62,
        };
        assert!((disk.percent() - 34.74).abs() < 0.01);
    }

    #[test]
    fn whole_disks_are_told_from_their_partitions() {
        for disk in [
            "sda", "sdab", "vdb", "xvda", "hda", "nvme0n1", "nvme12n3", "mmcblk0", "md127",
        ] {
            assert!(is_whole_disk(disk), "{disk}");
        }
        for not in [
            "sda1",
            "nvme0n1p1",
            "nvme0",
            "mmcblk0p1",
            "loop0",
            "dm-0",
            "ram0",
            "sr0",
            "zram0",
            "md",
            "sd",
        ] {
            assert!(!is_whole_disk(not), "{not}");
        }
    }

    /// Every way a reading can be asked for.
    pub(crate) fn commands() -> Vec<(Parts, String)> {
        let mut commands = Vec::new();
        for bits in 0..16u8 {
            let parts = Parts {
                system: bits & 1 != 0,
                disks: bits & 2 != 0,
                details: bits & 4 != 0,
                services: bits & 8 != 0,
            };
            commands.push((parts, command(parts)));
        }
        commands
    }

    #[test]
    fn the_commands_survive_any_login_shell() {
        for (_, command) in commands() {
            // Inside the single quotes there is nothing for the login shell.
            let script = crate::testing::script(&command);
            assert!(!script.contains('\''), "{command}");
            assert!(!script.contains('!'), "{command}");
            assert!(!script.contains('\n'), "{command}");
            // fish reads 「\\」 in single quotes as one backslash.
            assert!(!script.contains("\\\\"), "{command}");
        }
    }

    #[test]
    fn a_reading_asks_only_for_its_parts() {
        let light = command(Parts::default());
        assert!(light.contains("@@stat") && light.contains("@@loadavg"));
        for part in ["@@host", "@@df", "@@snmp", "@@processes", "@@failed"] {
            assert!(!light.contains(part), "{part} in {light}");
        }
        // The load starts no process of its own.
        for program in [
            "cat ",
            "grep ",
            "head ",
            "uname -n",
            "df ",
            "getconf",
            "systemctl",
        ] {
            assert!(!light.contains(program), "{program} in {light}");
        }
        let full = command(Parts {
            system: true,
            disks: true,
            details: true,
            services: true,
        });
        for part in [
            "@@host",
            "@@df",
            "@@snmp",
            "@@users",
            "@@processes",
            "@@failed",
        ] {
            assert!(full.contains(part), "{part} in {full}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn every_command_is_valid_sh() {
        for (parts, command) in commands() {
            assert!(
                crate::testing::sh_accepts(crate::testing::script(&command)),
                "{parts:?}: {command}"
            );
        }
    }

    /// The script run for real by this machine's `sh`, against a `/proc`
    /// and an `/etc` of the test's own: the built-ins must read what `cat`
    /// and `grep` would have.
    #[cfg(unix)]
    #[test]
    fn the_script_reads_proc_with_shell_built_ins() {
        let root = crate::testing::FakeRoot::new();
        root.write(
            "proc/stat",
            "cpu  4705 356 584 3699176 2311 0 158 77 0 0\n\
             cpu0 2000 100 300 1800000 1000 0 80 40 0 0\n\
             cpu1 2705 256 284 1899176 1311 0 78 37 0 0\n\
             intr 12345 4 5 6\nctxt 999\ncpu9 1 1 1 1 1 1 1 1 0 0\n",
        );
        root.write("proc/uptime", "5359162.33 5293480.12\n");
        root.write("proc/loadavg", "0.20 0.18 0.12 1/80 11206\n");
        root.write(
            "proc/meminfo",
            "MemTotal:         996608 kB\nMemFree:          120000 kB\n\
             MemAvailable:     565480 kB\nBuffers:           40000 kB\n\
             Cached:           400000 kB\nSwapCached:            0 kB\n\
             SwapTotal:       1048572 kB\nSwapFree:         996144 kB\n\
             MemTotal:              1 kB\n",
        );
        root.write(
            "proc/net/dev",
            "Inter-|   Receive |  Transmit\n face |bytes packets|bytes packets\n\
             \x20   lo: 12345 67 0 0 0 0 0 0 12345 67 0 0 0 0 0 0\n\
             \x20 eth0: 987654321 1000 0 0 0 0 0 0 123456789 900 0 0 0 0 0 0\n",
        );
        root.write(
            "proc/net/route",
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
             eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n",
        );
        root.write(
            "proc/diskstats",
            " 254       0 vda 12000 300 800000 9000 5000 2000 400000 7000 0 8000 16000\n",
        );
        root.write(
            "proc/net/snmp",
            "Ip: Forwarding DefaultTTL\nIp: 1 64\nTcp: RtoAlgorithm CurrEstab\nTcp: 1 12\n",
        );
        root.write(
            "proc/net/sockstat",
            "sockets: used 180\nTCP: inuse 9 orphan 0 tw 25 alloc 12 mem 2\n",
        );
        root.write(
            "proc/cpuinfo",
            "processor\t: 0\nmodel name\t: AMD EPYC-Milan Processor\nflags\t: fpu\n",
        );
        root.write(
            "proc/4242/stat",
            "4242 (php-fpm: pool (www)) R 1 4242 4242 0 -1 4194624 500 0 0 0 300 100 0 0 20 0 4 \
             0 900 300000000 5000 18446744073709551615\n",
        );
        root.write(
            "proc/4242/status",
            "Name:\tphp-fpm\nUmask:\t0022\nState:\tR (running)\nUid:\t33\t33\t33\t33\n",
        );
        root.write(
            "proc/2/stat",
            "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 2 0 0 18446744073709551615\n",
        );
        root.write("proc/2/status", "Name:\tkthreadd\nUid:\t0\t0\t0\t0\n");
        // A process that went between the listing and the reading.
        root.folder("proc/88");
        root.write(
            "etc/passwd",
            "root:x:0:0:root:/root:/bin/bash\n\
             www-data:x:33:33:www-data:/var/www:/usr/sbin/nologin\n",
        );
        root.write(
            "etc/os-release",
            "NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\n",
        );
        let all = command(Parts {
            system: true,
            disks: true,
            details: true,
            services: true,
        });
        let output = crate::testing::sh(&root.script(&all));
        for part in [
            "@@host",
            "@@os",
            "@@cpu",
            "@@page",
            "@@uptime",
            "@@loadavg",
            "@@stat",
            "@@memory",
            "@@net",
            "@@route",
            "@@diskstats",
            "@@df",
            "@@snmp",
            "@@sockstat",
            "@@users",
            "@@processes",
        ] {
            assert!(
                output.lines().any(|line| line == part),
                "{part} in\n{output}"
            );
        }

        let reading = reading(&output);
        let system = reading.system.expect("asked for");
        assert!(!system.host_name.is_empty());
        assert_eq!(system.os, "Debian GNU/Linux 12 (bookworm)");
        assert_eq!(system.cpu_model, "AMD EPYC-Milan Processor");
        assert!(system.page_size.is_some());
        assert_eq!(reading.uptime, Some(Duration::from_secs_f64(5359162.33)));
        assert_eq!(reading.load.map(|load| load.tasks), Some(Some(80)));
        // The cpu lines at the top, and nothing after the first other line.
        assert_eq!(reading.cores.len(), 2);
        assert_eq!(reading.cpu.waiting(), 3699176 + 2311);
        // Up to SwapFree, and no further.
        assert_eq!(reading.memory.total, 996608 * 1024);
        assert_eq!(reading.memory.swap_free, 996144 * 1024);
        let names: Vec<_> = reading.interfaces.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["lo", "eth0"]);
        assert_eq!(reading.interfaces[1].received, 987654321);
        assert_eq!(reading.default_route.as_deref(), Some("eth0"));
        let disk_io = reading.disk_io.expect("every reading's");
        assert_eq!(disk_io.len(), 1);
        assert_eq!(disk_io[0].busy, Some(8000));
        // This computer's own disks, which `df` reads without `/proc`: none
        // left in a container, whose root is an overlay.
        assert!(reading.disks.is_some(), "asked for");
        assert_eq!(
            reading.tcp,
            Some(TcpCounts {
                established: Some(12),
                time_wait: Some(25),
                in_use: Some(9),
            })
        );
        let users = reading.users.expect("asked for");
        assert_eq!(
            (users[&0].as_str(), users[&33].as_str()),
            ("root", "www-data")
        );
        let processes = reading.processes.expect("asked for");
        assert_eq!(processes.len(), 1, "{processes:?}");
        assert_eq!(
            (
                processes[0].pid,
                processes[0].uid,
                processes[0].name.as_str()
            ),
            (4242, Some(33), "php-fpm: pool (www)")
        );
        assert!(!reading.more_processes);
    }
}
