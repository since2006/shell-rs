//! Small presentation pieces shared by more than one feature.

mod closable_tab;
mod command_line;
mod connection_log;
mod detail_row;
mod dialog;
mod format;
mod host_mark;
mod latency_label;
mod metrics;
mod rename_tab_dialog;
mod row_tooltip;
mod segmented_control;
mod tab_list;
mod tab_menu;
mod text_block;
mod tint;
mod web_link;

pub use closable_tab::ClosableTabTitle;
pub use command_line::{command_tooltip, one_line};
pub use connection_log::{ConnectionLog, LogLineKind, open_connection_log};
pub use detail_row::detail_row;
pub use dialog::{
    DeleteHandler, commit_footer, confirm_danger, confirm_danger_with_cancel, confirm_delete,
    dismiss_form_error, form_error_notification, parse_port,
};
pub use format::{format_bytes, format_duration, format_percent, format_rate};
pub use host_mark::HostMark;
pub use latency_label::LatencyLabel;
pub use metrics::{amount, card, gauge, load_color, meter, numeric};
pub use rename_tab_dialog::{RenamableTab, open_rename_tab_dialog};
pub use row_tooltip::{RowTooltip, RowTooltipTrigger, RowTooltips};
pub use segmented_control::{Segment, SegmentedControl};
pub use tab_list::{TabStrip, tab_bar_suffix};
pub use tab_menu::close_tab_items;
pub use text_block::text_block;
pub use tint::{soft_tag, tinted};
pub use web_link::{URL_PATTERN, linked_text, trim_url, web_links};
