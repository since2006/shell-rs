//! A host's accelerators: NVIDIA GPUs (`nvidia-smi`) and Huawei Ascend
//! NPUs (`npu-smi`). [`command`] and [`parse`] are one reading, as the
//! desktop's GPU/NPU reads; [`GpuReader`] decides when 状态 reads, and what
//! its readings so far say.
//!
//! Unlike the load, a reading starts the vendors' tools, which take some
//! hundred milliseconds each and can hang in a driver whose GPU fell off
//! the bus: each runs under `timeout`, and a reader that saw one stopped
//! reads no more on that connection.

mod reader;
mod smi;

pub use reader::{CARD_INTERVAL, DETAILS_INTERVAL, GpuReader, GpuRequest, GpuStatus};
pub use smi::{TOOL_TIMEOUT, command, parse};

use std::time::Duration;

use crate::Level;

/// Who made a device, which says which tool read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Ascend,
}

/// The tools a reading runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTool {
    NvidiaSmi,
    NpuSmi,
}

impl GpuTool {
    /// The program, as the host runs it: 「nvidia-smi」.
    pub fn program(self) -> &'static str {
        match self {
            GpuTool::NvidiaSmi => "nvidia-smi",
            GpuTool::NpuSmi => "npu-smi",
        }
    }
}

/// Why a reading has fewer devices than the host: what a tool said instead
/// of answering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// A line it printed, as it printed it: 「Unable to determine the device
    /// handle for GPU0000:1B:00.0: Unknown Error」. Shown as it came, it is
    /// what someone looking after the host needs to see.
    Said(String),
    /// It failed with this status and said nothing.
    Exited { tool: GpuTool, status: i32 },
    /// It did not answer in [`TOOL_TIMEOUT`] and was stopped.
    TimedOut { tool: GpuTool },
}

/// Whether a device says it is well.
#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    Ok,
    /// An NVIDIA GPU's uncorrectable ECC errors since its driver loaded,
    /// some.
    EccErrors(u64),
    /// What `npu-smi` says of an Ascend NPU besides OK: 「Warning」,
    /// 「Alarm」, 「Critical」…, as it says it.
    Reported(String),
    /// Not said: an NVIDIA GPU without ECC.
    Unknown,
}

impl Health {
    /// How much it wants looking at: anything but well at least a warning.
    pub fn level(&self) -> Level {
        match self {
            Health::Ok | Health::Unknown => Level::Normal,
            Health::EccErrors(_) => Level::Critical,
            // npu-smi's grades: Warning is minor, Alarm major, Critical
            // urgent; anything else (UNKNOWN) is at least worth a look.
            Health::Reported(word) => match word.to_ascii_lowercase().as_str() {
                "alarm" | "critical" => Level::Critical,
                _ => Level::High,
            },
        }
    }
}

/// From this temperature up a device runs warm, and from `HOT` hot enough
/// to slow itself down.
pub const WARM: f32 = 80.;
pub const HOT: f32 = 90.;

/// How worrying a temperature is. Busy is not: a GPU at 100% and memory
/// taken up front to 90% are how training and serving run, so neither
/// share is ever coloured.
pub fn heat(celsius: f32) -> Level {
    if celsius >= HOT {
        Level::Critical
    } else if celsius >= WARM {
        Level::High
    } else {
        Level::Normal
    }
}

/// One accelerator: a GPU, or one chip of an NPU card.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub vendor: Vendor,
    /// 「GPU 0」, 「NPU 3」, or 「NPU 0.1」 for a chip of a card with more
    /// than one.
    pub label: String,
    /// What it goes by from one reading to the next: its UUID, else its
    /// bus id.
    pub key: String,
    pub name: String,
    pub bus_id: Option<String>,
    pub uuid: Option<String>,
    /// NVIDIA's performance state: 「P0」 is the fastest.
    pub pstate: Option<String>,
    /// How busy it is, in percent: an NVIDIA GPU's kernels, an Ascend's AI
    /// Cores.
    pub utilization: Option<f32>,
    /// Bytes of its own memory in use and in all: an Ascend's HBM, where
    /// it has some.
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    /// Celsius.
    pub temperature: Option<f32>,
    /// Watts drawn, and the most it may draw.
    pub power: Option<f32>,
    pub power_limit: Option<f32>,
    /// Fan speed in percent; data-center cards have no fan of their own.
    pub fan: Option<f32>,
    pub health: Health,
}

impl Device {
    pub fn memory_percent(&self) -> Option<f32> {
        match (self.memory_used, self.memory_total) {
            (Some(used), Some(total)) if total > 0 => Some(used as f32 / total as f32 * 100.),
            _ => None,
        }
    }

    /// Whether it is in trouble: unwell, or hot enough to slow down. How
    /// busy it is never is.
    pub fn alerting(&self) -> bool {
        self.health.level() != Level::Normal
            || self
                .temperature
                .is_some_and(|celsius| heat(celsius) == Level::Critical)
    }
}

/// A process computing on a device.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuProcess {
    /// Where its device is in the reading's list; `None` when the tool
    /// named a device it did not list.
    pub device: Option<usize>,
    pub pid: u32,
    /// The program as the tool names it: a path, for `nvidia-smi`.
    pub name: String,
    /// Its owner and command line, from `ps`: missing for a process `ps`
    /// cannot see (another PID namespace).
    pub user: Option<String>,
    pub command: Option<String>,
    /// Bytes of the device's memory it holds.
    pub memory: Option<u64>,
}

impl GpuProcess {
    /// What to call it: its command line, else its program.
    pub fn title(&self) -> &str {
        self.command.as_deref().unwrap_or(&self.name)
    }
}

/// One reading of a host's accelerators.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuReading {
    /// How long the host has been up: a GPU gone after a reboot, or a
    /// reboot nobody asked for, shows here.
    pub uptime: Option<Duration>,
    pub devices: Vec<Device>,
    /// By device, then the most memory first; only when asked for.
    pub processes: Vec<GpuProcess>,
    /// The drivers' versions, one per tool that said.
    pub drivers: Vec<String>,
    /// What a tool said instead of answering: why there are fewer devices
    /// than the host has.
    pub errors: Vec<GpuError>,
    /// A tool did not answer in time and was stopped.
    pub timed_out: bool,
}

/// The figures over every device: what reads at a glance on a host with
/// eight. Each leaves out the devices that did not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    /// The mean.
    pub utilization: Option<f32>,
    /// Summed.
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    /// The highest.
    pub temperature: Option<f32>,
    /// Summed.
    pub power: Option<f32>,
}

impl Summary {
    /// The memory in use over all of it, in percent.
    pub fn memory_percent(&self) -> Option<f32> {
        match (self.memory_used, self.memory_total) {
            (Some(used), Some(total)) if total > 0 => Some(used as f32 / total as f32 * 100.),
            _ => None,
        }
    }
}

impl GpuReading {
    pub fn summary(&self) -> Summary {
        let utilizations: Vec<f32> = self
            .devices
            .iter()
            .filter_map(|device| device.utilization)
            .collect();
        let memory: Vec<(u64, u64)> = self
            .devices
            .iter()
            .filter_map(|device| Some((device.memory_used?, device.memory_total?)))
            .collect();
        let powers: Vec<f32> = self.devices.iter().filter_map(|d| d.power).collect();
        Summary {
            utilization: (!utilizations.is_empty())
                .then(|| utilizations.iter().sum::<f32>() / utilizations.len() as f32),
            memory_used: (!memory.is_empty()).then(|| memory.iter().map(|m| m.0).sum()),
            memory_total: (!memory.is_empty()).then(|| memory.iter().map(|m| m.1).sum()),
            temperature: self
                .devices
                .iter()
                .filter_map(|device| device.temperature)
                .reduce(f32::max),
            power: (!powers.is_empty()).then(|| powers.iter().sum()),
        }
    }

    /// The model every device is, when they are all the same one.
    pub fn model(&self) -> Option<&str> {
        let first = self.devices.first()?;
        self.devices
            .iter()
            .all(|device| device.name == first.name)
            .then_some(first.name.as_str())
    }

    /// Whether every device is an Ascend NPU: what to call them.
    pub fn all_npus(&self) -> bool {
        !self.devices.is_empty()
            && self
                .devices
                .iter()
                .all(|device| device.vendor == Vendor::Ascend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(utilization: Option<f32>, memory: Option<(u64, u64)>) -> Device {
        Device {
            vendor: Vendor::Nvidia,
            label: "GPU 0".into(),
            key: "GPU-0".into(),
            name: "NVIDIA H100 80GB HBM3".into(),
            bus_id: None,
            uuid: None,
            pstate: None,
            utilization,
            memory_used: memory.map(|m| m.0),
            memory_total: memory.map(|m| m.1),
            temperature: None,
            power: None,
            power_limit: None,
            fan: None,
            health: Health::Ok,
        }
    }

    #[test]
    fn the_summary_leaves_out_what_a_device_did_not_say() {
        let gib = 1u64 << 30;
        let mut hot = device(Some(90.), Some((60 * gib, 80 * gib)));
        hot.temperature = Some(71.);
        hot.power = Some(500.);
        let mut quiet = device(Some(10.), None);
        quiet.temperature = Some(40.);
        let mut silent = device(None, Some((gib, 80 * gib)));
        silent.power = Some(100.);
        let reading = GpuReading {
            devices: vec![hot, quiet, silent],
            ..GpuReading::default()
        };
        assert_eq!(
            reading.summary(),
            Summary {
                utilization: Some(50.),
                memory_used: Some(61 * gib),
                memory_total: Some(160 * gib),
                temperature: Some(71.),
                power: Some(600.),
            }
        );
        assert_eq!(reading.model(), Some("NVIDIA H100 80GB HBM3"));
        assert!(!reading.all_npus());
        assert_eq!(GpuReading::default().summary(), Summary::default());
    }

    #[test]
    fn a_mixed_host_has_no_one_model() {
        let mut other = device(None, None);
        other.name = "NVIDIA A100-SXM4-40GB".into();
        let reading = GpuReading {
            devices: vec![device(None, None), other],
            ..GpuReading::default()
        };
        assert_eq!(reading.model(), None);
    }

    #[test]
    fn only_heat_and_ill_health_are_trouble() {
        assert_eq!(heat(79.), Level::Normal);
        assert_eq!(heat(80.), Level::High);
        assert_eq!(heat(91.), Level::Critical);
        assert_eq!(Health::Ok.level(), Level::Normal);
        assert_eq!(Health::Unknown.level(), Level::Normal);
        assert_eq!(Health::EccErrors(2).level(), Level::Critical);
        assert_eq!(Health::Reported("Warning".into()).level(), Level::High);
        assert_eq!(Health::Reported("Alarm".into()).level(), Level::Critical);
        assert_eq!(Health::Reported("UNKNOWN".into()).level(), Level::High);

        // Flat out and full is how a GPU works.
        let mut busy = device(Some(100.), Some((80, 80)));
        busy.temperature = Some(85.);
        assert!(!busy.alerting());
        busy.temperature = Some(90.);
        assert!(busy.alerting());
        let mut unwell = device(None, None);
        unwell.health = Health::Reported("Warning".into());
        assert!(unwell.alerting());
    }
}
