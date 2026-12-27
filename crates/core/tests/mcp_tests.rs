use ocm_core::db::Database;
use ocm_core::mcp::{constant_time_eq, generate_mcp_token, McpServerHandle};
use ocm_core::Engine;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use tempfile::tempdir;

fn send_raw_http(port: u16, raw: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect mcp");
    stream.write_all(raw.as_bytes()).expect("write http");
    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read http");
    let status = resp
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    let body = resp.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

fn post_mcp(port: u16, auth: Option<&str>, host: &str, body: &Value) -> (u16, String) {
    let bytes = serde_json::to_string(body).unwrap();
    let auth_hdr = match auth {
        Some(a) => format!("Authorization: {a}\r\n"),
        None => String::new(),
    };
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{auth_hdr}Connection: close\r\n\r\n{bytes}",
        bytes.len()
    );
    send_raw_http(port, &req)
}

#[test]
fn token_generation_and_constant_time_compare() {
    let a = generate_mcp_token().unwrap();
    let b = generate_mcp_token().unwrap();
    assert_eq!(a.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
    assert!(constant_time_eq(a.as_bytes(), a.as_bytes()));
    assert!(!constant_time_eq(a.as_bytes(), b.as_bytes()));
    assert!(!constant_time_eq(b"short", b"longer"));
}

#[test]
fn mcp_http_enforces_token_host_origin_and_confirm_guard() {
    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("ocm.db")).unwrap();
    let engine = Arc::new(Engine::open_with_homes(
        db,
        dir.path().join("cargo"),
        dir.path().join("rustup"),
    ));
    let cfg = engine.get_mcp_config().unwrap();
    let token = cfg.token;
    assert_eq!(token.len(), 64);

    // Bind ephemeral port 0 by picking a free local port first
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let mut handle = McpServerHandle::start(Arc::clone(&engine), port, token.clone()).unwrap();

    // Missing token -> 401
    let init_req = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} });
    let (code, body) = post_mcp(port, None, &format!("127.0.0.1:{port}"), &init_req);
    assert_eq!(code, 401);
    assert!(!body.contains(&token));

    // Wrong token -> 401
    let (code, body) = post_mcp(
        port,
        Some("Bearer 00000000000000000000000000000000"),
        &format!("127.0.0.1:{port}"),
        &init_req,
    );
    assert_eq!(code, 401);
    assert!(!body.contains(&token));

    // Non-loopback Host header (DNS rebinding guard) -> 403
    let auth = format!("Bearer {token}");
    let (code, _) = post_mcp(port, Some(&auth), "evil.example.com", &init_req);
    assert_eq!(code, 403);

    // Non-loopback Origin header (CSRF guard) -> 403
    let req_bad_origin = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example.com\r\nAuthorization: {auth}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    let (code, _) = send_raw_http(port, &req_bad_origin);
    assert_eq!(code, 403);

    // Valid initialize -> 200
    let (code, body) = post_mcp(port, Some(&auth), &format!("127.0.0.1:{port}"), &init_req);
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["result"]["serverInfo"]["name"], "open-cargo-manager");

    // tools/list returns all 9 tools
    let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    let (code, body) = post_mcp(port, Some(&auth), &format!("127.0.0.1:{port}"), &list_req);
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).unwrap();
    let tools = parsed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);

    // clean_items without confirm: true is refused
    let clean_req = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "clean_items",
            "arguments": { "itemIds": [1], "confirm": false }
        }
    });
    let (code, body) = post_mcp(port, Some(&auth), &format!("127.0.0.1:{port}"), &clean_req);
    assert_eq!(code, 200);
    let parsed: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["result"]["isError"], true);
    assert!(parsed["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("confirm: true"));

    handle.stop();
}
