//! How 网络连接 words what it lists. What a host is asked and what its
//! answers say is the monitor core's (`shellrs_monitor::connections`).

use gpui_kit::SharedString;
pub use shellrs_monitor::connections::{
    Counts, Filter, Processes, ProtocolFilter, Role, Socket, SocketState, StateFilter, Table,
};

use crate::i18n::{t, tn};

/// Its name, as the list and the filters show it.
pub trait Label {
    fn label(self) -> SharedString;
}

/// 「监听」「已连接」, and the TCP name for the states only the TCP-minded
/// look for: 「TIME_WAIT」.
impl Label for SocketState {
    fn label(self) -> SharedString {
        match self {
            SocketState::Listen => t!("netstat.state.listen"),
            SocketState::Established => t!("netstat.state.established"),
            other => other.name().into(),
        }
    }
}

impl Label for Role {
    fn label(self) -> SharedString {
        match self {
            Role::Listening => t!("netstat.role.listening"),
            Role::Inbound => t!("netstat.role.inbound"),
            Role::Outbound => t!("netstat.role.outbound"),
        }
    }
}

impl Label for ProtocolFilter {
    fn label(self) -> SharedString {
        match self {
            ProtocolFilter::All => t!("netstat.filter.all_protocols"),
            ProtocolFilter::Tcp => "TCP".into(),
            ProtocolFilter::Udp => "UDP".into(),
        }
    }
}

impl Label for StateFilter {
    fn label(self) -> SharedString {
        match self {
            StateFilter::All => t!("netstat.filter.all_states"),
            StateFilter::Listen => SocketState::Listen.label(),
            StateFilter::Established => SocketState::Established.label(),
            StateFilter::TimeWait => SocketState::TimeWait.label(),
            StateFilter::CloseWait => SocketState::CloseWait.label(),
            StateFilter::Other => t!("netstat.filter.other_states"),
        }
    }
}

/// 「sshd (PID 891)」「nginx (PID 913756 等 4 个)」, `None` with none.
pub fn process_label(socket: &Socket) -> Option<String> {
    let first = socket.processes.first()?;
    Some(match socket.processes.len() {
        1 => format!("{} (PID {})", first.name, first.pid),
        count => t!(
            "netstat.process.several",
            name = first.name,
            pid = first.pid,
            count = count
        )
        .into(),
    })
}

/// 「共 96 条 · 15 个监听端口 · 21 条已连接」.
pub fn describe_counts(counts: Counts) -> String {
    format!(
        "{} · {} · {}",
        tn!("netstat.summary.total", counts.total),
        tn!("netstat.summary.listening", counts.listening),
        tn!("netstat.summary.connected", counts.connected)
    )
}

#[cfg(test)]
mod tests {
    use shellrs_monitor::connections::{Protocol, SocketProcess};

    use super::*;

    #[test]
    fn a_socket_and_the_counts_read_in_chinese() {
        let mut socket = Socket::new(
            Protocol::Tcp,
            SocketState::Listen,
            "0.0.0.0:80".into(),
            "0.0.0.0:*".into(),
        );
        assert_eq!(process_label(&socket), None);
        let nginx = |pid| SocketProcess {
            name: "nginx".into(),
            pid,
        };
        socket.processes = vec![nginx(100)];
        assert_eq!(process_label(&socket).as_deref(), Some("nginx (PID 100)"));
        socket.processes.push(nginx(101));
        assert_eq!(
            process_label(&socket).as_deref(),
            Some("nginx (PID 100 等 2 个)")
        );
        let counts = Counts {
            total: 7,
            listening: 3,
            connected: 2,
        };
        assert_eq!(
            describe_counts(counts),
            "共 7 条 · 3 个监听端口 · 2 条已连接"
        );
    }

    #[test]
    fn the_search_finds_a_state_as_the_list_words_it() {
        let socket = |state, local: &str| {
            Socket::new(Protocol::Tcp, state, local.into(), "10.0.0.9:4000".into())
        };
        let table = Table::new(
            vec![
                socket(SocketState::Established, "10.0.0.5:22"),
                socket(SocketState::TimeWait, "10.0.0.5:80"),
            ],
            None,
            Processes::All,
        );
        let filter = Filter {
            query: "已连接".into(),
            ..Filter::default()
        };
        assert_eq!(table.filtered(&filter, |state| state.label().into()), [0]);
    }
}
