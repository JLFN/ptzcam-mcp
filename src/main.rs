//! ptzcam-mcp — PTZ camera control MCP server (binary entry point).
//!
//! No arguments: serve MCP over stdio, which is how an MCP client runs this
//! binary. Any subcommand: run that one tool once and print its JSON.

use clap::Parser;
use ptzcam_mcp::{cli::Cli, PtzcamServer};
use rmcp::{transport::stdio, ServiceExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Parse before touching stdio. A subcommand prints JSON and exits; with
    // no subcommand the process falls through to the stdio server, so the
    // existing MCP registrations keep working unchanged.
    let cli = Cli::parse();
    if let Some(command) = cli.command {
        return ptzcam_mcp::cli::run(command).await;
    }

    let service = PtzcamServer::new();
    let running = service.serve(stdio()).await?;
    running.waiting().await?;
    Ok(())
}
