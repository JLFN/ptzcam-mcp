//! ptzcam-mcp — PTZ camera control MCP server (binary entry point).

use ptzcam_mcp::PtzcamServer;
use rmcp::{transport::stdio, ServiceExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let service = PtzcamServer::new();
    let running = service.serve(stdio()).await?;
    running.waiting().await?;
    Ok(())
}
