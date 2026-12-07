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
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut server = rpc::Server::default();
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
            runtime.block_on(bastion::inspect(&args.bastion, call))
        }) {
            serde_json::to_writer(&mut output, &reply)?;
            writeln!(output)?;
            output.flush()?;
        }
    }
    Ok(())
}
