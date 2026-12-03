//! MCP server health from `claude mcp list`.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServer {
    pub name: String,
    pub ok: bool,
    /// Text after the last ` - `, e.g. `✓ Connected`.
    pub status: String,
}

const TIMEOUT: Duration = Duration::from_secs(30);

/// Parse `claude mcp list` output. Lines without `name: ` (header, blanks) are skipped.
pub fn parse(text: &str) -> Vec<McpServer> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once(": ") else { continue };
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            continue;
        }
        let status = rest.rsplit_once(" - ").map_or(rest, |(_, s)| s).trim().to_string();
        let ok = status.contains('✓') || status.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with("Connected");
        out.push(McpServer { name: name.to_string(), ok, status });
    }
    out
}

fn spawn(program: &str) -> std::io::Result<std::process::Child> {
    let mut cmd = Command::new(program);
    cmd.args(["mcp", "list"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn()
}

/// Run `claude mcp list` (30 s limit, no window). `None` when claude is missing, fails or times out.
pub fn list() -> Option<Vec<McpServer>> {
    // On Windows `claude` may be an `.exe` (found as `claude`) or an npm `.cmd` shim.
    let mut child = spawn("claude").or_else(|_| spawn("claude.cmd")).ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    match rx.recv_timeout(TIMEOUT) {
        Ok(buf) => {
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            ok.then(|| parse(&String::from_utf8_lossy(&buf)))
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Checking MCP server health...\n\n\
github: npx -y @modelcontextprotocol/server-github - ✓ Connected\n\
figma: https://mcp.figma.com/mcp (HTTP) - ✗ Failed to connect\n\
slack: https://mcp.slack.com/mcp (HTTP) - ! Needs authentication\n\
plugin:github:github: https://api.example.com/mcp/ (HTTP) - Connected\r\n";

    #[test]
    fn parses_names_and_status() {
        let v = parse(SAMPLE);
        assert_eq!(v.len(), 4);
        assert_eq!((v[0].name.as_str(), v[0].ok, v[0].status.as_str()), ("github", true, "✓ Connected"));
        assert_eq!((v[1].name.as_str(), v[1].ok), ("figma", false));
        assert_eq!(v[1].status, "✗ Failed to connect");
        assert_eq!((v[2].name.as_str(), v[2].ok), ("slack", false));
        assert_eq!((v[3].name.as_str(), v[3].ok), ("plugin:github:github", true));
    }

    #[test]
    fn empty_and_noise() {
        assert!(parse("").is_empty());
        assert!(parse("Checking MCP server health...\n\nNo MCP servers configured.\n").is_empty());
    }
}
