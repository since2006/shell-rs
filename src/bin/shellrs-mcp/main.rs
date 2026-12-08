mod bastion;
mod menu;
mod rpc;

use std::io::{self, BufRead, Write};

use clap::Parser;

#[derive(Parser)]
#[command(
    version,
    about = "Inspect authorized Linux assets through a saved JumpServer bastion over MCP stdio"
)]
struct Args {
    /// Public host ID of a saved SSH bastion. Taken from ShellRS's Copy ID action.
    #[arg(long)]
    bastion: String,
    /// Permit creating SSH profiles through the running desktop app.
    #[arg(long)]
    allow_host_create: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut server = rpc::Server::new(args.allow_host_create);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        use std::io::Read;
        let size = input.by_ref().take(65_537).read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        anyhow::ensure!(size <= 65_536, "MCP request exceeds 64 KiB");
        if let Some(reply) = server.handle(&line, |call| {
            check_access(
                &shellrs::app::settings_path()?,
                shellrs::app_lock::headless_lock_enabled,
            )?;
            match call {
                rpc::Call::Bastion(task) => runtime.block_on(bastion::inspect(&args.bastion, task)),
                rpc::Call::Create(host) => create_host(host),
            }
        }) {
            serde_json::to_writer(&mut output, &reply)?;
            writeln!(output)?;
            output.flush()?;
        }
    }
    Ok(())
}

fn check_access(
    path: &std::path::Path,
    lock_enabled: impl FnOnce() -> anyhow::Result<bool>,
) -> anyhow::Result<()> {
    use shellrs::settings::AppSettings;
    let settings: AppSettings = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => AppSettings::default(),
        Err(err) => return Err(err.into()),
    };
    anyhow::ensure!(
        settings.mcp_enabled,
        "Enable MCP tool calls in ShellRS Settings > MCP"
    );
    anyhow::ensure!(
        !lock_enabled()? || settings.app_lock_allow_cli,
        "The ShellRS application lock restricts external access"
    );
    Ok(())
}

fn create_host(host: rpc::NewHost) -> anyhow::Result<serde_json::Value> {
    use shellrs::cli::{AuthChoice, Console, HostFields, Request};
    let fields = HostFields {
        name: Some(host.name),
        host: Some(host.ip.to_string()),
        user: Some(host.user),
        port: host.port.map(|p| p.get()),
        auth: Some(AuthChoice::NoPassword),
        ..HostFields::default()
    };
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut console = Console {
        stdout: &mut stdout,
        stderr: &mut stderr,
        json: true,
        exec_json: false,
        stderr_is_terminal: false,
    };
    let code = shellrs::cli::run_request(
        &shellrs::app::cli_socket_path(),
        Request::CreateHost { fields },
        &mut console,
    );
    anyhow::ensure!(code == 0, "{}", String::from_utf8_lossy(&stderr).trim());
    let saved: serde_json::Value = serde_json::from_slice(&stdout)?;
    Ok(
        serde_json::json!({"id":saved["id"],"name":saved["name"],"host":saved["host"],"port":saved["port"]}),
    )
}

#[cfg(test)]
mod access_tests {
    use super::check_access;
    use std::fs;

    #[test]
    fn mcp_permission_is_read_for_each_operation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert!(check_access(&path, || panic!("disabled")).is_err());
        fs::write(&path, r#"{"external_cli":{"enabled":true}}"#).unwrap();
        assert!(check_access(&path, || panic!("legacy CLI setting")).is_err());
        fs::write(&path, r#"{"mcp_enabled":true}"#).unwrap();
        assert!(check_access(&path, || Ok(false)).is_ok());
        assert!(check_access(&path, || Ok(true)).is_err());
        fs::write(&path, r#"{"mcp_enabled":true,"app_lock_allow_cli":true}"#).unwrap();
        assert!(check_access(&path, || Ok(true)).is_ok());
        fs::write(&path, r#"{"mcp_enabled":false}"#).unwrap();
        assert!(check_access(&path, || panic!("disabled again")).is_err());
        fs::write(&path, "{").unwrap();
        assert!(check_access(&path, || panic!("invalid settings")).is_err());
    }
}
