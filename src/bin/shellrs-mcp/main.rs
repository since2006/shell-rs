mod approval_wait;
mod bastion;
mod command;
mod menu;
mod rpc;

use std::io::{self, BufRead};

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
    let watcher = approval_wait::start(shellrs::mcp_access::history_path(), args.bastion.clone());
    let mut line = Vec::new();
    loop {
        line.clear();
        use std::io::Read;
        let size = input.by_ref().take(65_537).read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        anyhow::ensure!(size <= 65_536, "MCP request exceeds 64 KiB");
        let frame = serde_json::from_slice::<serde_json::Value>(&line).unwrap_or_default();
        if frame["jsonrpc"] == "2.0"
            && frame["method"] == "notifications/cancelled"
            && frame.get("id").is_none()
        {
            watcher.send(approval_wait::Event::Cancel(
                frame["params"]["requestId"].clone(),
            ))?;
            continue;
        }
        let mut wait = None;
        if let Some(reply) = server.handle(&line, |call| {
            use shellrs::mcp_access::{Attempt, history_path};
            use shellrs::mcp_approvals;
            if let rpc::Call::Await(id)=&call{
                check_access(&shellrs::app::settings_path()?,shellrs::app_lock::headless_lock_enabled)?;
                mcp_approvals::Policy::proposal_state(&history_path(),&args.bastion,*id)?;
                wait=Some(*id);
                return Ok(serde_json::Value::Null);
            }
            let (tool,target,command) = match &call {
                rpc::Call::Await(_)=>unreachable!(),
                rpc::Call::Bastion(rpc::BastionTask::List) => ("list_assets",String::new(),None),
                rpc::Call::Create(host) => ("create_host",host.ip.to_string(),None),
                rpc::Call::Bastion(rpc::BastionTask::Inspect(r)) => ("inspect_asset",r.ip.to_string(),Some(r.command.text())),
            };
            let path = shellrs::app::settings_path()?;
            let history = history_path();
            let commands: Vec<_> = command.into_iter().collect();
            let attempt = Attempt::start(&history, &args.bastion, &target, tool, &commands)?;
            let access = check_access(&path, shellrs::app_lock::headless_lock_enabled).and_then(|s| {
                let mut policy=mcp_approvals::Policy::open(&history,&s.mcp_allowlist)?;
                if let rpc::Call::Bastion(rpc::BastionTask::Inspect(r)) = &call {
                    if r.request_approval {
                        let pattern=r.suggested_regex.as_deref().ok_or_else(||anyhow::anyhow!("Approval requests require suggested_regex"))?;
                        return policy.submit(&args.bastion,&target,r.command.text(),pattern).map(Some);
                    }
                    anyhow::ensure!(policy.allows(&args.bastion,&target,r.command.text())?,
                        "No matching rule. Send request_approval=true with a concrete command and suggested_regex for desktop review.");
                } else {
                    anyhow::ensure!(policy.allows(&args.bastion,&target,tool)?,"No local rule for {tool}");
                }
                Ok(None)
            });
            if let Ok(Some(id)) = access {
                attempt.finish("requested")?;
                if matches!(&call,rpc::Call::Bastion(rpc::BastionTask::Inspect(r)) if r.wait_for_decision!=Some(false)){wait=Some(id);}
                return Ok(serde_json::json!({"request_id":id,"executed":false,"message":"Submitted for local review. Retry the exact command after approval."}));
            }
            if let Err(error) = access {
                attempt.finish("blocked")?;
                return Err(error);
            }
            let result = match call {
                rpc::Call::Await(_)=>unreachable!(),
                rpc::Call::Bastion(task) => runtime.block_on(bastion::inspect(&args.bastion, task)),
                rpc::Call::Create(host) => create_host(host),
            };
            let saved = match &result {
                Ok(v) => match (v["exit_code"].as_i64(), v["output"].as_str()) {
                    (Some(code), Some(output)) => attempt.finish_command(code, output),
                    _ => attempt.finish("success"),
                },
                Err(_) => attempt.finish("failed"),
            };
            saved.map_err(|e| {
                anyhow::anyhow!("Operation finished, but its history could not be updated: {e}")
            })?;
            result
        }) {
            if let Some(proposal)=wait {
                let token=&frame["params"]["_meta"]["progressToken"];
                watcher.send(approval_wait::Event::Start(approval_wait::Wait{rpc_id:reply["id"].clone(),proposal,progress_token:(token.is_number() || token.is_string()).then(||token.clone())}))?;
            }else{approval_wait::write(&reply)?;}
        }
    }
    Ok(())
}

fn check_access(
    path: &std::path::Path,
    lock_enabled: impl FnOnce() -> anyhow::Result<bool>,
) -> anyhow::Result<shellrs::settings::AppSettings> {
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
    Ok(settings)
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
