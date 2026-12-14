//! GPU/NPU: the right sidebar's tool for the accelerators of an AI host,
//! read over the SSH terminal's own connection: how busy each is, its
//! memory, heat and health, and the processes computing on them, which it
//! ends. NVIDIA GPUs (`nvidia-smi`) and Huawei Ascend NPUs (`npu-smi`), on
//! Linux hosts; the command and what it prints are the monitor core's
//! (`shellrs_monitor::gpu`), which 状态 reads with too.

mod gpu_panel;
mod model;

pub use gpu_panel::GpuPanel;
pub use model::{
    describe_error, describe_health, format_memory, format_power, format_power_limit,
    format_process_memory, format_share, format_temperature,
};
