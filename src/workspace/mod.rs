//! The window shell: title bar, dock area with its sidebars, the switch of
//! the right sidebar's tools, status bar, and the start page (recent hosts)
//! the center shows while no tab is open.

mod analytics;
mod app_lock;
mod app_shell;
mod assistant;
mod cli_changes;
mod closing;
mod compose;
mod compose_history;
mod compose_pane;
mod credentials;
mod dock_skin;
mod editors;
mod exports;
mod file_terminals;
mod follow;
mod forwards;
mod front;
mod imports;
mod legacy;
mod links;
mod local_shells;
mod network;
mod notices;
mod projects;
mod promotions;
mod quitting;
mod recent_hosts;
mod recording;
mod several_hosts;
mod sidebar;
mod sidebar_widths;
mod snippets;
mod status;
mod status_bar;
mod sync;
mod tabs;
mod terminal_groups;
mod title_bar;
mod tmux;
mod tool_sidebar;
mod tools;
mod updates;
mod window_state;
mod workspace_view;
mod x11;
mod zmodem;

pub use links::open_link_once_open;
pub use network::NetworkServices;
pub use tool_sidebar::ToolTerminal;
pub use window_state::{WindowState, keep_window_place};
pub use workspace_view::{Workspace, notify_once_open, window_options};

pub use app_shell::{AppShell, StartupFailure};
