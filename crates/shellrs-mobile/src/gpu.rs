//! GPU/NPU: a host's accelerators and what computes on them, read with the
//! desktop's own command over the terminal's connection
//! (`Connection::exec`).

use shellrs_monitor::gpu::{self, Vendor};

use crate::status::LoadLevel;

/// Whether a device says it is well.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum GpuHealth {
    Ok,
    /// Uncorrectable ECC errors since the driver loaded.
    EccErrors {
        count: u64,
    },
    /// What `npu-smi` says besides OK, in its own word: 「Warning」.
    Reported {
        word: String,
    },
    /// Not said: an NVIDIA GPU without ECC.
    Unknown,
}

impl From<&gpu::Health> for GpuHealth {
    fn from(health: &gpu::Health) -> Self {
        match health {
            gpu::Health::Ok => Self::Ok,
            gpu::Health::EccErrors(count) => Self::EccErrors { count: *count },
            gpu::Health::Reported(word) => Self::Reported { word: word.clone() },
            gpu::Health::Unknown => Self::Unknown,
        }
    }
}

/// A GPU, or one chip of an NPU card.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GpuDevice {
    /// 「GPU 0」「NPU 3」.
    pub label: String,
    /// What it goes by from one reading to the next.
    pub key: String,
    /// The model.
    pub name: String,
    pub bus_id: Option<String>,
    pub uuid: Option<String>,
    /// NVIDIA's performance state: 「P0」 is the fastest.
    pub pstate: Option<String>,
    /// How busy it is, in percent.
    pub utilization: Option<f32>,
    /// Bytes.
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub memory_percent: Option<f32>,
    /// Celsius, and how worrying that is: busy never is.
    pub temperature: Option<f32>,
    pub heat: LoadLevel,
    /// Watts drawn, and the most it may draw.
    pub power: Option<f32>,
    pub power_limit: Option<f32>,
    /// Percent; `None` for a card without a fan of its own.
    pub fan: Option<f32>,
    pub health: GpuHealth,
    pub health_level: LoadLevel,
    /// Whether its details should say how its health is: not for an NPU
    /// that did not say.
    pub shows_health: bool,
}

impl From<&gpu::Device> for GpuDevice {
    fn from(device: &gpu::Device) -> Self {
        Self {
            label: device.label.clone(),
            key: device.key.clone(),
            name: device.name.clone(),
            bus_id: device.bus_id.clone(),
            uuid: device.uuid.clone(),
            pstate: device.pstate.clone(),
            utilization: device.utilization,
            memory_used: device.memory_used,
            memory_total: device.memory_total,
            memory_percent: device.memory_percent(),
            temperature: device.temperature,
            heat: heat(device.temperature),
            power: device.power,
            power_limit: device.power_limit,
            fan: device.fan,
            health: (&device.health).into(),
            health_level: device.health.level().into(),
            shows_health: device.vendor == Vendor::Nvidia || device.health != gpu::Health::Unknown,
        }
    }
}

fn heat(celsius: Option<f32>) -> LoadLevel {
    celsius.map_or(LoadLevel::Normal, |celsius| gpu::heat(celsius).into())
}

/// A process computing on a device.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GpuProcess {
    pub pid: u32,
    /// Its device's label; `None` when the tool named one it did not list.
    pub device: Option<String>,
    /// Its command line, else its program.
    pub title: String,
    /// The program's name without its folder, for asking before ending it.
    pub program: String,
    /// `None` for a process `ps` cannot see, as one in a container.
    pub user: Option<String>,
    /// Bytes of the device's memory it holds.
    pub memory: Option<u64>,
}

/// What a tool said instead of answering.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum GpuError {
    /// In its own words.
    Said { line: String },
    /// `tool`, 「nvidia-smi」, failed with this status and said nothing.
    Exited { tool: String, status: i32 },
    /// `tool` did not answer in so many seconds and was stopped.
    TimedOut { tool: String, seconds: u32 },
}

impl From<&gpu::GpuError> for GpuError {
    fn from(error: &gpu::GpuError) -> Self {
        match error {
            gpu::GpuError::Said(line) => Self::Said { line: line.clone() },
            gpu::GpuError::Exited { tool, status } => Self::Exited {
                tool: tool.program().to_owned(),
                status: *status,
            },
            gpu::GpuError::TimedOut { tool } => Self::TimedOut {
                tool: tool.program().to_owned(),
                seconds: gpu::TOOL_TIMEOUT.as_secs() as u32,
            },
        }
    }
}

/// The figures over every device, leaving out those that did not say.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GpuSummary {
    /// The mean.
    pub utilization: Option<f32>,
    /// Summed.
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub memory_percent: Option<f32>,
    /// The highest.
    pub temperature: Option<f32>,
    pub heat: LoadLevel,
    /// Summed.
    pub power: Option<f32>,
}

/// One reading of a host's accelerators.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GpuReading {
    pub uptime_seconds: Option<u64>,
    /// The model every device is, when they are all the same one.
    pub model: Option<String>,
    pub summary: GpuSummary,
    pub devices: Vec<GpuDevice>,
    /// By device, then the most memory first.
    pub processes: Vec<GpuProcess>,
    /// The drivers' versions.
    pub drivers: Vec<String>,
    /// Why there may be fewer devices than the host has.
    pub errors: Vec<GpuError>,
    /// A tool had to be stopped. Read no further until asked: a GPU fallen
    /// off the bus leaves `nvidia-smi` stuck in the driver, one more for
    /// every reading.
    pub timed_out: bool,
}

/// What GPU/NPU runs on the host for a reading.
#[uniffi::export]
pub fn gpu_command() -> String {
    gpu::command(true)
}

/// What [`gpu_command`] printed; `None` for a host with neither
/// `nvidia-smi` nor `npu-smi`.
#[uniffi::export]
pub fn parse_gpu(output: Vec<u8>) -> Option<GpuReading> {
    let reading = gpu::parse(&String::from_utf8_lossy(&output))?;
    let summary = reading.summary();
    Some(GpuReading {
        uptime_seconds: reading.uptime.map(|uptime| uptime.as_secs()),
        model: reading.model().map(str::to_owned),
        summary: GpuSummary {
            utilization: summary.utilization,
            memory_used: summary.memory_used,
            memory_total: summary.memory_total,
            memory_percent: summary.memory_percent(),
            temperature: summary.temperature,
            heat: heat(summary.temperature),
            power: summary.power,
        },
        devices: reading.devices.iter().map(Into::into).collect(),
        processes: reading
            .processes
            .iter()
            .map(|process| GpuProcess {
                pid: process.pid,
                device: process
                    .device
                    .and_then(|index| reading.devices.get(index))
                    .map(|device| device.label.clone()),
                title: process.title().to_owned(),
                program: process
                    .name
                    .rsplit('/')
                    .next()
                    .unwrap_or(&process.name)
                    .to_owned(),
                user: process.user.clone(),
                memory: process.memory,
            })
            .collect(),
        drivers: reading.drivers.clone(),
        errors: reading.errors.iter().map(Into::into).collect(),
        timed_out: reading.timed_out,
    })
}
