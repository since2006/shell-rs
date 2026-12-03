//! 历史命令: the right sidebar's tool that lists the commands the login's
//! shell (bash, zsh or fish) kept in its history file on the host of the
//! SSH terminal in front, read over that terminal's own connection. A click
//! puts one on the terminal's input line; 执行 runs it there.

mod history_panel;
mod model;
mod reading;

pub use history_panel::HistoryPanel;
