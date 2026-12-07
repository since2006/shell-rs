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
        if let Some(reply) = server.handle(&line, |call| match call {
            rpc::Call::Bastion(task) => runtime.block_on(bastion::inspect(&args.bastion, task)),
            rpc::Call::Create(host) => create_host(host),
        }) {
            serde_json::to_writer(&mut output, &reply)?;
            writeln!(output)?;
            output.flush()?;
        }
    }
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
