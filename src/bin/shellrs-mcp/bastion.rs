use std::{net::IpAddr, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, bail, ensure};
use russh::{Channel, ChannelMsg, client};
use serde_json::{Value, json};
use shellrs::{app, secrets};
use shellrs_hosts::{HostConnection, HostData, HostDatabase};
use shellrs_ssh::{
    PtySize, SshConnectionConfig, SshConnector, SshPrompts, hang_up, open_shell, write_shell,
};
use tokio::time::timeout;

use super::{
    menu,
    rpc::{Action, BastionTask, VERIFY_ADDRESS},
};

/// Each call opens its own PTY, so concurrent clients cannot change each other's target.
pub async fn inspect(bastion: &str, call: BastionTask) -> Result<Value> {
    let db = HostDatabase::open_read_only(&app::database_path()?)?;
    let store = HostData::load(db)?.with_key_dir(app::keys_dir());
    let host = store
        .hosts()
        .iter()
        .find(|h| h.public_id.as_str() == bastion)
        .context("The configured bastion is not a saved ShellRS host")?;
    let HostConnection::Ssh(login) = store.connection_of(host) else {
        bail!("The configured bastion is not an SSH host")
    };
    drop(store);
    let connector = SshConnector::new(
        app::data_dir().join("known_hosts"),
        secrets::KeychainSource::shared(secrets::system_secret_store()),
    );
    let (_alive, shutdown) = tokio::sync::watch::channel(false);
    let prompts = Arc::new(SshPrompts::new(Arc::new(|_| false), shutdown).non_interactive());
    let (handle, _) = timeout(
        Duration::from_secs(45),
        connector.connect(&SshConnectionConfig::from(&login), prompts),
    )
    .await
    .context("Bastion authentication timed out")?
    .map_err(|e| anyhow::anyhow!("{}", shellrs::ssh::describe_login_error(&e)))?;
    let result = timeout(Duration::from_secs(45), async {
        let mut channel = open_shell(
            &handle,
            "dumb",
            PtySize {
                columns: 220,
                rows: 60,
                ..Default::default()
            },
        )
        .await?;
        read_until(&mut channel, menu::menu).await?;
        // The menu can redraw Opt> while echoing "p". Wait for the asset list
        // prompt, not another copy of the home prompt, before parsing a page.
        send(&channel, "p").await?;
        let mut pages = Vec::new();
        let mut previous = None;
        let complete = loop {
            let page = read_until(&mut channel, menu::asset_page_ready).await?;
            let rows = menu::rows(&page)?;
            let position = menu::progress(&page);
            if let (Some((old, total)), Some((new, now))) = (previous, position) {
                ensure!(
                    new > old && total == now,
                    "Asset list changed while paging; retry"
                );
            }
            pages.push(rows);
            match position {
                Some((current, total)) if current < total => {
                    ensure!(pages.len() < 100, "Asset inventory exceeded 100 pages");
                    previous = position;
                    send(&channel, "n").await?;
                }
                _ => break position.is_some(),
            }
        };
        match call {
            BastionTask::List => Ok(json!({"pages":pages, "complete":complete})),
            BastionTask::Inspect(request) => {
                ensure!(
                    complete,
                    "Cannot confirm all pages of the authorized inventory"
                );
                let assets = pages.into_iter().flatten().collect::<Vec<_>>();
                menu::select(&assets, request.ip)?;
                // IDs are page-local. Submit only the exact, verified address.
                send(&channel, &request.ip.to_string()).await?;
                read_until(&mut channel, menu::shell).await?;
                let (addresses,status) = query(&mut channel, VERIFY_ADDRESS).await?;
                ensure!(status == 0, "Target IP check failed");
                ensure!(
                    addresses
                        .split_whitespace()
                        .filter_map(|s| s.parse::<IpAddr>().ok())
                        .any(|ip| ip == request.ip),
                    "Selected machine did not report the requested IP; check skipped"
                );
                match request.action {
                    Action::Command(cmd) => {
                        let command = cmd.executable()?;
                        let (output,status) = query(&mut channel, command).await?;
                        Ok(json!({"ip":request.ip,"command":command,"exit_code":status,"output":output}))
                    }
                    Action::Legacy(check) => {
                        let mut parts = Vec::new();
                        for command in &check.commands()[1..] {
                            let (body,status) = query(&mut channel, command).await?;
                            ensure!(status == 0, "Remote check exited with status {status}");
                            parts.push(body);
                        }
                        Ok(json!({"ip":request.ip,"output":parts.join("\n")}))
                    }
                }
            }
        }
    })
    .await;
    hang_up(handle, "inspection finished").await;
    result.context("Timed out waiting for a supported JumpServer text menu or Linux shell")?
}

async fn send(channel: &Channel<client::Msg>, text: &str) -> Result<()> {
    write_shell(channel, format!("{text}\r").into_bytes()).await
}

async fn read_until(
    channel: &mut Channel<client::Msg>,
    found: impl Fn(&str) -> bool,
) -> Result<String> {
    let mut bytes = Vec::new();
    loop {
        let message = timeout(Duration::from_secs(15), channel.wait()).await
            .map_err(|_| {
                let screen = menu::plain(&bytes);
                let lines = screen.lines().count();
                let table_lines = screen.lines().filter(|l| l.contains(['|', '│'])).count();
                anyhow::anyhow!("No further terminal output before a recognized response (lines: {lines}, table lines: {table_lines}, at menu: {})", menu::menu(&screen))
            })?;
        match message {
            Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                ensure!(
                    bytes.len() + data.len() <= 128 * 1024,
                    "Terminal response exceeded 128 KiB"
                );
                bytes.extend_from_slice(&data);
                let screen = menu::plain(&bytes);
                ensure!(!menu::denied(&screen), "Bastion denied access");
                ensure!(
                    !menu::challenge(&screen),
                    "Interactive authentication is required in ShellRS"
                );
                if found(&screen) {
                    return Ok(screen);
                }
            }
            Some(ChannelMsg::Close | ChannelMsg::Eof) | None => {
                bail!("Bastion closed the terminal")
            }
            _ => {}
        }
    }
}

/// The caller supplies a validated read-only command. Markers are absent from the typed command
/// so neither an echoed line nor a menu repeating it can be mistaken for the reply.
async fn query(channel: &mut Channel<client::Msg>, command: &str) -> Result<(String, i32)> {
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let begin = format!("begin{tag}");
    let end = format!("end{tag}");
    send(
        channel,
        &format!(
            "printf '\\n%s%s\\n' begin {tag}; {command}; printf '\\n%s%s %d\\n' end {tag} \"$?\""
        ),
    )
    .await?;
    let screen = read_until(channel, |s| menu::framed(s, &begin, &end).is_some()).await?;
    let (body, status) = menu::framed(&screen, &begin, &end).context("Incomplete check output")?;
    Ok((body.trim_end().to_owned(), status))
}
