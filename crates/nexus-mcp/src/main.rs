use nexus_core::mcp::{handle_mcp_request, JsonRpcRequest};
use nexus_core::VaultService;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

fn parse_vault_arg() -> Result<PathBuf, String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--vault" {
            if let Some(p) = args.next() {
                return Ok(PathBuf::from(p));
            }
            return Err("Missing value for --vault".to_string());
        }
    }
    if let Ok(env_vault) = std::env::var("NEXUS_VAULT_PATH") {
        if !env_vault.trim().is_empty() {
            return Ok(PathBuf::from(env_vault));
        }
    }
    Err("Usage: nexus-mcp --vault <path-to-nexus-vault>".to_string())
}

fn main() {
    let vault_path = match parse_vault_arg() {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    };

    let (mut svc, _) = match VaultService::open_or_init(&vault_path) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("Failed to open NEXUS vault {}: {err}", vault_path.display());
            std::process::exit(1);
        }
    };

    eprintln!(
        "nexus-mcp ready (stdio, read-only, scoped) for vault: {}",
        vault_path.display()
    );

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                let _ = writeln!(stdout, "{err_resp}");
                let _ = stdout.flush();
                continue;
            }
        };

        if let Some(resp) = handle_mcp_request(&mut svc, "mcp_stdio_client", req) {
            if let Ok(json_str) = serde_json::to_string(&resp) {
                let _ = writeln!(stdout, "{json_str}");
                let _ = stdout.flush();
            }
        }
    }
}
