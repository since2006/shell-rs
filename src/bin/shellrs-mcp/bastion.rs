use std::{net::IpAddr, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, bail, ensure};
use russh::{Channel, ChannelMsg, client};
use serde_json::{Value, json};
use shellrs::{app, app_lock, secrets, settings::AppSettings};
use shellrs_hosts::{HostConnection, HostData, HostDatabase};
use shellrs_ssh::{
    PtySize, SshConnectionConfig, SshConnector, SshPrompts, hang_up, open_shell, write_shell,
};
use tokio::time::timeout;

use super::{
    menu,
    rpc::{BastionTask, Check},
};

/// Each call opens its own PTY, so concurrent clients cannot change each other's target.
pub async fn inspect(bastion: &str, call: BastionTask) -> Result<Value> {
    let settings: AppSettings = serde_json::from_slice(&std::fs::read(app::settings_path()?)?)?;
    ensure!(
        settings.external_cli.enabled,
        "Enable the external CLI in ShellRS first"
    );
    let protected = app_lock::headless_lock_enabled()?;
    ensure!(
        settings.is_external_cli_allowed(protected),
        "The ShellRS application lock restricts external access"
    );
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
        match call {
            BastionTask::List => {
                send(&channel, "p").await?;
                let mut pages = Vec::new();
                let mut previous = None;
                loop {
                    let page = read_until(&mut channel, menu::menu).await?;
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
                        _ => return Ok(json!({"pages": pages, "complete":position.is_some()})),
                    }
                }
            }
            BastionTask::Inspect(request) => {
                send(&channel, &request.ip.to_string()).await?;
                let page = read_until(&mut channel, |s| menu::menu(s) || menu::shell(s)).await?;
                if menu::menu(&page) {
                    let id = menu::select(&menu::rows(&page)?, request.ip)?;
                    ensure!(
                        menu::progress(&page).is_some_and(|(p, total)| p == total),
                        "Cannot confirm that all matches are visible; no selection made"
                    );
                    send(&channel, &id.to_string()).await?;
                    let selected =
                        read_until(&mut channel, |s| menu::menu(s) || menu::shell(s)).await?;
                    ensure!(
                        !menu::menu(&selected),
                        "Bastion did not open the selected asset"
                    );
                }
                let addresses = query(&mut channel, "hostname -I").await?;
                ensure!(
                    addresses
                        .split_whitespace()
                        .filter_map(|s| s.parse::<IpAddr>().ok())
                        .any(|ip| ip == request.ip),
                    "Selected machine did not report the requested IP; check skipped"
                );
                let output = match request.check {
                    Check::Identity => query(&mut channel, "hostname && id -un").await?,
                    Check::Disk => query(&mut channel, "df -Pk").await?,
                };
                Ok(json!({"ip":request.ip,"output":output}))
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
        match channel.wait().await {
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

/// Only built-in checks call this function. Markers are absent from the typed command
/// so neither an echoed line nor a menu repeating it can be mistaken for the reply.
async fn query(channel: &mut Channel<client::Msg>, command: &'static str) -> Result<String> {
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
    ensure!(status == 0, "Remote check exited with status {status}");
    Ok(body.trim_end().to_owned())
}
