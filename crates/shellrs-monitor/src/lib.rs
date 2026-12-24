//! The ShellRS monitor core, shared by the desktop app and the mobile
//! apps: what a Linux host is asked about how busy it is, and what its
//! answers say. The desktop's 状态 and 系统监控 and the mobile apps' 状态
//! read hosts with [`StatusReader`]; the desktop's 进程管理 with
//! [`processes`]; its GPU/NPU with [`gpu`], and its 状态 the accelerators
//! and the Docker containers with [`gpu::GpuReader`] and
//! [`containers::ContainerReader`] beside the load. 历史命令, on the
//! desktop's right sidebar and in the mobile apps, reads a host's shell
//! history with [`history`]; tmux, 系统服务 and 进程管理 beside a terminal
//! change it too, with [`tmux`], [`services`] and [`processes`], and say why
//! not with [`Refusal`]. Beside a terminal too, Docker is read and run with
//! [`docker`], and 网络连接 reads the host's sockets with [`connections`].
//!
//! A reading is one command, `sh -c '…'`, run on a channel of a connection
//! the app already has; the app runs it and hands the output back. The
//! command reads `/proc` with the shell's built-ins, so most readings start
//! no process on the host but the `sh` running them, and it gets past any
//! login shell untouched (bash, zsh, fish, csh).
//!
//! It has no words, starts nothing and keeps no clock: the app says when a
//! reading was taken, as time since a moment of its own choosing, and words
//! what is shown. Linux hosts only; any other says what it is.

pub mod connections;
pub mod containers;
pub mod docker;
pub mod gpu;
pub mod history;
mod level;
mod process;
pub mod processes;
mod quoting;
mod reader;
mod refusal;
mod sections;
pub mod services;
mod status;
#[cfg(test)]
mod testing;
pub mod tmux;
mod tracker;

pub use level::Level;
pub use process::{ProcessInfo, ProcessStat, ProcessState};
pub use reader::{HISTORY, Outcome, Point, Request, SLOW_PARTS, StatusReader};
pub use refusal::Refusal;
pub use status::{
    CpuTimes, DiskCounters, DiskUsage, InterfaceCounters, LoadAverage, Memory, PROCESS_LIMIT,
    Parts, SystemInfo, TcpCounts,
};
pub use tracker::{CpuLoad, DiskRate, InterfaceRate, ProcessLoad, STALE, Snapshot};

#[cfg(test)]
mod tests {
    /// As in the sync and assistant cores: no clock is read here, so the
    /// same readings at the same times always give the same answers.
    #[test]
    fn no_clock_is_read() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![source];
        while let Some(folder) = stack.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // Put together here, so this file does not find itself.
                for clock in ["SystemTime", "Instant"] {
                    let forbidden = format!("{clock}::");
                    assert!(
                        !text.contains(&forbidden),
                        "{} reads {forbidden}",
                        path.display()
                    );
                }
            }
        }
    }
}
