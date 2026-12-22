//! 历史命令: the right sidebar's tool that lists the commands the login's
//! shell (bash, zsh or fish) kept in its history file on the host of the
//! SSH terminal in front, read over that terminal's own connection. A click
//! puts one on the terminal's input line; 执行 runs it there. The reading
//! itself is the monitor core's (`shellrs_monitor::history`), which the
//! mobile apps' 历史命令 share.

mod history_panel;
mod model;

pub use history_panel::HistoryPanel;
