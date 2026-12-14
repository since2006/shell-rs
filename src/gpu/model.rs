//! How GPU/NPU and 状态 write a host's accelerators: amounts as cards are
//! sold, and what a tool said instead of answering. What the devices are
//! is the monitor core's (`shellrs_monitor::gpu`).

use gpui_kit::SharedString;
use shellrs_monitor::gpu::{GpuError, Health, TOOL_TIMEOUT};

use crate::i18n::{t, tn};

/// What a tool said instead of answering, in the words shown.
pub fn describe_error(error: &GpuError) -> String {
    match error {
        GpuError::Said(line) => line.clone(),
        GpuError::Exited { tool, status } => {
            t!("gpu.error.status", tool = tool.program(), status = status).to_string()
        }
        GpuError::TimedOut { tool } => t!(
            "gpu.error.timed_out",
            tool = tool.program(),
            seconds = TOOL_TIMEOUT.as_secs()
        )
        .to_string(),
    }
}

/// How a device says it is: 「正常」, its ECC errors, or `npu-smi`'s word.
pub fn describe_health(health: &Health) -> SharedString {
    match health {
        Health::Ok => t!("gpu.health.ok"),
        Health::EccErrors(count) => tn!("gpu.health.ecc", *count as usize),
        Health::Reported(word) => word.clone().into(),
        Health::Unknown => "—".into(),
    }
}

const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;

/// 「61.2 / 80 GB」, 「512 MB / 24 GB」: memory in use and in all, as tight
/// as a device's row needs it. A total of tens of GB reads whole, as cards
/// are sold.
pub fn format_memory(used: Option<u64>, total: Option<u64>) -> String {
    let total = total.map(|total| {
        let gib = total as f64 / GIB;
        if gib >= 10. {
            format!("{gib:.0} GB")
        } else if gib >= 1. {
            format!("{gib:.1} GB")
        } else {
            format!("{:.0} MB", total as f64 / MIB)
        }
    });
    // In GB it goes without its unit, which the total gives.
    let used = used.map(|used| {
        if used as f64 >= GIB {
            format!("{:.1}", used as f64 / GIB)
        } else {
            format!("{:.0} MB", used as f64 / MIB)
        }
    });
    match (used, total) {
        (Some(used), Some(total)) => format!("{used} / {total}"),
        (None, Some(total)) => format!("— / {total}"),
        (Some(used), None) if used.ends_with("MB") => used,
        (Some(used), None) => format!("{used} GB"),
        (None, None) => "—".into(),
    }
}

/// 「12.4 GB」: a process's share of a device's memory.
pub fn format_process_memory(bytes: Option<u64>) -> String {
    match bytes {
        None => "—".into(),
        Some(bytes) if bytes as f64 >= GIB => format!("{:.1} GB", bytes as f64 / GIB),
        Some(bytes) => format!("{:.0} MB", bytes as f64 / MIB),
    }
}

/// 「65 °C」.
pub fn format_temperature(celsius: Option<f32>) -> String {
    celsius.map_or("—".into(), |celsius| format!("{celsius:.0} °C"))
}

/// 「512 W」.
pub fn format_power(watts: Option<f32>) -> String {
    watts.map_or("—".into(), |watts| format!("{watts:.0} W"))
}

/// 「512 / 700 W」: drawn, and the most it may draw.
pub fn format_power_limit(watts: Option<f32>, limit: Option<f32>) -> String {
    match (watts, limit) {
        (Some(watts), Some(limit)) => format!("{watts:.0} / {limit:.0} W"),
        (watts, _) => format_power(watts),
    }
}

/// 「92%」: a whole share, which is all a bar's label needs.
pub fn format_share(percent: Option<f32>) -> String {
    percent.map_or("—".into(), |percent| format!("{percent:.0}%"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_as_cards_are_sold() {
        let mib = 1u64 << 20;
        assert_eq!(
            format_memory(Some(62_668 * mib), Some(81_559 * mib)),
            "61.2 / 80 GB"
        );
        assert_eq!(format_memory(Some(mib), Some(24_564 * mib)), "1 MB / 24 GB");
        assert_eq!(
            format_memory(Some(3379 * mib), Some(65_536 * mib)),
            "3.3 / 64 GB"
        );
        assert_eq!(
            format_memory(Some(512 * mib), Some(4096 * mib)),
            "512 MB / 4.0 GB"
        );
        assert_eq!(format_memory(None, Some(81_559 * mib)), "— / 80 GB");
        assert_eq!(format_memory(None, None), "—");
        assert_eq!(format_process_memory(Some(17_400 * mib)), "17.0 GB");
        assert_eq!(format_process_memory(Some(300 * mib)), "300 MB");
        assert_eq!(format_temperature(Some(64.6)), "65 °C");
        assert_eq!(format_power_limit(Some(512.3), Some(700.)), "512 / 700 W");
        assert_eq!(format_power_limit(Some(92.9), None), "93 W");
        assert_eq!(format_share(Some(91.6)), "92%");
        assert_eq!(format_share(None), "—");
    }

    #[test]
    fn what_a_tool_said_reads_as_it_said_it_or_as_how_it_ended() {
        use shellrs_monitor::gpu::GpuTool;

        assert_eq!(
            describe_error(&GpuError::Said("GPU is lost".into())),
            "GPU is lost"
        );
        assert_eq!(
            describe_error(&GpuError::Exited {
                tool: GpuTool::NvidiaSmi,
                status: 6
            }),
            t!("gpu.error.status", tool = "nvidia-smi", status = 6)
        );
        assert_eq!(
            describe_error(&GpuError::TimedOut {
                tool: GpuTool::NpuSmi
            }),
            t!("gpu.error.timed_out", tool = "npu-smi", seconds = 3)
        );
    }
}
