//! Local-only loopback HTTP MCP server (JSON-RPC 2.0) secured with a Bearer token.
//!
//! Security guarantees:
//! - Binds strictly to `127.0.0.1:<port>` (never `0.0.0.0`).
//! - Verifies `Authorization: Bearer <token>` in constant time on every `/mcp` call.
//! - Rejects non-loopback `Host` headers (DNS rebinding protection) and non-loopback `Origin` headers.
//! - Caps request body size to 1 MiB.
//! - All deletions go exclusively through `build_plan` + `run_plan_with_source("mcp")` and require `confirm: true`.

use crate::engine::Engine;
use crate::error::{CoreError, Result};
use crate::model::ProjectFilter;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const DEFAULT_MCP_PORT: u16 = 3847;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const PROTOCOL_VERSION: &str = "2024-11-05";

/// Generates a cryptographically secure 256-bit (64 lowercase hex chars) bearer token.
pub fn generate_mcp_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes)
        .map_err(|e| CoreError::External(format!("Failed to generate MCP token: {e}")))?;
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

/// Constant-time equality comparison for secrets.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn endpoint_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

/// Running loopback MCP HTTP server handle. Stops cleanly on `stop()` or `Drop`.
pub struct McpServerHandle {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl McpServerHandle {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url(&self) -> String {
        endpoint_url(self.port)
    }

    pub fn start(engine: Arc<Engine>, port: u16, token: String) -> Result<Self> {
        if token.trim().len() < 16 {
            return Err(CoreError::External(
                "MCP bearer token must be at least 16 characters.".into(),
            ));
        }
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| {
            CoreError::External(format!(
                "Could not start MCP server on 127.0.0.1:{port}: {e}"
            ))
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|e| CoreError::External(format!("Failed to configure MCP socket: {e}")))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let token = Arc::new(token);

        let thread = thread::spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let eng = Arc::clone(&engine);
                        let tok = Arc::clone(&token);
                        thread::spawn(move || {
                            let _ = handle_connection(stream, &eng, &tok);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });

        Ok(Self {
            port,
            stop,
            thread: Some(thread),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for McpServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().to_ascii_lowercase();
    let without_port = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        trimmed.split(':').next().unwrap_or("")
    };
    matches!(without_port, "127.0.0.1" | "localhost" | "::1")
}

fn is_allowed_origin(origin: Option<&str>) -> bool {
    let Some(orig) = origin else {
        return true;
    };
    let lower = orig.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "null" {
        return false;
    }
    let after_scheme = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
        .unwrap_or("");
    let host_part = after_scheme.split('/').next().unwrap_or("");
    !host_part.is_empty() && is_loopback_host(host_part)
}

fn handle_connection(
    mut stream: TcpStream,
    engine: &Engine,
    expected_token: &str,
) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("");

    let mut content_length: usize = 0;
    let mut host: Option<String> = None;
    let mut origin: Option<String> = None;
    let mut authorization: Option<String> = None;

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "content-length" => content_length = val.parse::<usize>().unwrap_or(0),
                "host" => host = Some(val.to_string()),
                "origin" => origin = Some(val.to_string()),
                "authorization" => authorization = Some(val.to_string()),
                _ => {}
            }
        }
    }

    if let Some(h) = host.as_deref() {
        if !is_loopback_host(h) {
            write_json_response(
                &mut stream,
                "403 Forbidden",
                &json!({ "error": "Non-loopback Host header rejected." }),
            )?;
            return Ok(());
        }
    }

    if !is_allowed_origin(origin.as_deref()) {
        write_json_response(
            &mut stream,
            "403 Forbidden",
            &json!({ "error": "Non-loopback Origin header rejected." }),
        )?;
        return Ok(());
    }

    if path == "/health" && method == "GET" {
        write_json_response(
            &mut stream,
            "200 OK",
            &json!({ "status": "ok", "server": "open-cargo-manager" }),
        )?;
        return Ok(());
    }

    if path != "/mcp" {
        write_json_response(
            &mut stream,
            "404 Not Found",
            &json!({ "error": "Endpoint not found. Use POST /mcp." }),
        )?;
        return Ok(());
    }

    // Require constant-time Bearer token authentication on /mcp.
    let provided = authorization
        .as_deref()
        .and_then(|v| {
            v.strip_prefix("Bearer ")
                .or_else(|| v.strip_prefix("bearer "))
        })
        .map(str::trim)
        .unwrap_or("");

    if !constant_time_eq(provided.as_bytes(), expected_token.as_bytes()) {
        write_json_response(
            &mut stream,
            "401 Unauthorized",
            &json!({ "error": "Missing or invalid Bearer token." }),
        )?;
        return Ok(());
    }

    if method != "POST" {
        write_json_response(
            &mut stream,
            "405 Method Not Allowed",
            &json!({ "error": "Use POST /mcp with JSON-RPC 2.0 body." }),
        )?;
        return Ok(());
    }

    if content_length > MAX_BODY_BYTES {
        write_json_response(
            &mut stream,
            "413 Payload Too Large",
            &json!({ "error": "Request body exceeds 1 MiB limit." }),
        )?;
        return Ok(());
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            write_json_response(
                &mut stream,
                "400 Bad Request",
                &json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                }),
            )?;
            return Ok(());
        }
    };

    match handle_jsonrpc(engine, &req) {
        Some(resp) => write_json_response(&mut stream, "200 OK", &resp)?,
        None => write_empty_response(&mut stream, "202 Accepted")?,
    }
    Ok(())
}

fn write_json_response(
    stream: &mut TcpStream,
    status: &str,
    payload: &Value,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

fn write_empty_response(stream: &mut TcpStream, status: &str) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes())?;
    stream.flush()?;
    Ok(())
}

/// Processes a single JSON-RPC 2.0 MCP message against `Engine`.
pub fn handle_jsonrpc(engine: &Engine, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications have no `id`.
    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "open-cargo-manager",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        })),
        "ping" => Some(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": tool_definitions() }
        })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(engine, name, &args) {
                Ok(result) => {
                    let text = serde_json::to_string_pretty(&result).unwrap_or_default();
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    }))
                }
                Err(msg) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                })),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_projects",
            "description": "List discovered Rust/Tauri projects with build output sizes, safety ratings, in-use status, and item IDs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional substring filter" },
                    "onlyTauri": { "type": "boolean" },
                    "hideInUse": { "type": "boolean" }
                }
            }
        },
        {
            "name": "list_cache_items",
            "description": "Inspect global CARGO_HOME cache folders and protected entries.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_disk_breakdown",
            "description": "Get total Rust disk usage breakdown across build outputs, registry cache, git cache, and toolchains.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "scan_projects",
            "description": "Run a scan across configured roots (incremental by default).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "full": { "type": "boolean", "description": "Force full re-measurement ignoring marker timestamps" }
                }
            }
        },
        {
            "name": "evaluate_rules",
            "description": "Dry-run auto-clean and per-project size limit rules without deleting anything.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "preview_clean",
            "description": "Build a verified cleanup preview plan for specific item IDs without deleting anything.",
            "inputSchema": {
                "type": "object",
                "required": ["itemIds"],
                "properties": {
                    "itemIds": { "type": "array", "items": { "type": "integer" } }
                }
            }
        },
        {
            "name": "clean_items",
            "description": "Delete specific item IDs through build_plan and all core safety checks. Requires confirm: true.",
            "inputSchema": {
                "type": "object",
                "required": ["itemIds", "confirm"],
                "properties": {
                    "itemIds": { "type": "array", "items": { "type": "integer" } },
                    "confirm": { "type": "boolean", "description": "Must be true to execute deletion" }
                }
            }
        },
        {
            "name": "list_toolchains",
            "description": "List installed rustup toolchains, sizes, and targets.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_history",
            "description": "Show local manual and automatic cleanup history.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn parse_item_ids(args: &Value) -> std::result::Result<Vec<u64>, String> {
    let arr = args
        .get("itemIds")
        .and_then(Value::as_array)
        .ok_or_else(|| "Missing required array argument `itemIds`.".to_string())?;
    let mut ids = Vec::with_capacity(arr.len());
    for v in arr {
        let id = v
            .as_u64()
            .ok_or_else(|| "Each item ID must be a positive integer.".to_string())?;
        ids.push(id);
    }
    if ids.is_empty() {
        return Err("`itemIds` cannot be empty.".into());
    }
    Ok(ids)
}

fn call_tool(engine: &Engine, name: &str, args: &Value) -> std::result::Result<Value, String> {
    match name {
        "list_projects" => {
            let filter = ProjectFilter {
                query: args.get("query").and_then(Value::as_str).map(String::from),
                only_tauri: args
                    .get("onlyTauri")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                hide_in_use: args
                    .get("hideInUse")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                sort_by: Some("size".into()),
                sort_desc: true,
                ..Default::default()
            };
            let projects = engine.list_projects(&filter).map_err(|e| e.to_string())?;
            serde_json::to_value(projects).map_err(|e| e.to_string())
        }
        "list_cache_items" => {
            let items = engine.list_cache_items().map_err(|e| e.to_string())?;
            serde_json::to_value(items).map_err(|e| e.to_string())
        }
        "get_disk_breakdown" => {
            let b = engine.get_breakdown(true).map_err(|e| e.to_string())?;
            serde_json::to_value(b).map_err(|e| e.to_string())
        }
        "scan_projects" => {
            let full = args.get("full").and_then(Value::as_bool).unwrap_or(false);
            let done = engine
                .run_scan_with_mode(None, full, |_| {}, |_| {})
                .map_err(|e| e.to_string())?;
            serde_json::to_value(done).map_err(|e| e.to_string())
        }
        "evaluate_rules" => {
            let report = engine.evaluate_rules().map_err(|e| e.to_string())?;
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        "preview_clean" => {
            let ids = parse_item_ids(args)?;
            let plan = engine.build_plan(&ids).map_err(|e| e.to_string())?;
            serde_json::to_value(plan).map_err(|e| e.to_string())
        }
        "clean_items" => {
            let confirm = args
                .get("confirm")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !confirm {
                return Err(
                    "Refusing to delete without `confirm: true`. Call `preview_clean` first."
                        .into(),
                );
            }
            let ids = parse_item_ids(args)?;
            let plan = engine.build_plan(&ids).map_err(|e| e.to_string())?;
            let summary = engine
                .run_plan_with_source(plan.id, "mcp", |_| {})
                .map_err(|e| e.to_string())?;
            serde_json::to_value(summary).map_err(|e| e.to_string())
        }
        "list_toolchains" => {
            let tc = engine.list_toolchains();
            serde_json::to_value(tc).map_err(|e| e.to_string())
        }
        "list_history" => {
            let h = engine.list_cleanup_history().map_err(|e| e.to_string())?;
            serde_json::to_value(h).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unknown MCP tool: {name}")),
    }
}
