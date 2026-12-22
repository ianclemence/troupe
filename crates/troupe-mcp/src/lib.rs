//! troupe-mcp: the Model Context Protocol server (five discovery tools) and
//! the client for external MCP servers.

pub mod caps;
pub mod client;
pub mod server;

pub use server::{McpServer, PROTOCOL_VERSION, SERVER_NAME};

/// Run the stdio protocol on the current process's stdin/stdout.
pub fn run_stdio(server: &McpServer) -> std::io::Result<()> {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<serde_json::Value>(&line) else {
            // JSON-RPC 2.0: a line that is not valid JSON gets a Parse error
            // (-32700) with a null id, so the client is not left waiting.
            let mut out = stdout.lock();
            writeln!(out, "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32700,\"message\":\"Parse error\"}}}}")?;
            out.flush()?;
            continue;
        };
        if let Some(response) = server.handle(&request) {
            let mut out = stdout.lock();
            writeln!(out, "{}", response)?;
            out.flush()?;
        }
    }
    Ok(())
}

/// Register the `mcp.*` client capabilities.
pub fn register(registry: &mut troupe_core::Registry) -> troupe_core::Result<()> {
    caps::register(registry)
}
