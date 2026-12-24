//! 10.2 Quick native daemon latency benchmark (`asuna-bench`).
//! Talks to the live daemon on `127.0.0.1:47891` over a keep-alive TCP socket.
//! Pass `--include-gui` to also benchmark `mouse`, `hotkey {DOWN} repeat 5`, and `type`.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const DAEMON_ADDR: &str = "127.0.0.1:47891";

fn read_token() -> String {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if base.is_empty() {
        return String::new();
    }
    std::fs::read_to_string(PathBuf::from(base).join("Asuna").join("daemon.token"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn send_act(stream: &mut TcpStream, token: &str, body: &str) -> Result<String, String> {
    let req = format!(
        "POST /act HTTP/1.1\r\nHost: {DAEMON_ADDR}\r\nContent-Type: application/json\r\nX-Asuna-Token: {token}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("Daemon closed connection".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut content_len = 0usize;
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let body_start = header_end + 4;
    while buf.len() - body_start < content_len {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let end = (body_start + content_len).min(buf.len());
    Ok(String::from_utf8_lossy(&buf[body_start..end]).into_owned())
}

fn bench(stream: &mut TcpStream, token: &str, name: &str, payload: &str, budget_ms: u128) -> bool {
    bench_check(stream, token, name, payload, budget_ms, false)
}

fn bench_check(
    stream: &mut TcpStream,
    token: &str,
    name: &str,
    payload: &str,
    budget_ms: u128,
    require_nonzero_count: bool,
) -> bool {
    let t0 = Instant::now();
    match send_act(stream, token, payload) {
        Ok(resp) => {
            let ms = t0.elapsed().as_millis();
            let parsed = serde_json::from_str::<serde_json::Value>(&resp).ok();
            let engine = parsed
                .as_ref()
                .and_then(|v| v["engine"].as_str().map(String::from))
                .unwrap_or_else(|| "?".into());
            let count = parsed.as_ref().and_then(|v| v["count"].as_u64());
            let count_ok = !require_nonzero_count || count.unwrap_or(0) > 0;
            let cap_ms = parsed.as_ref().and_then(|v| v["captureMs"].as_u64());
            let hash_ms = parsed.as_ref().and_then(|v| v["hashMs"].as_u64());
            let hash_ok = hash_ms.map(|h| h < 2).unwrap_or(true);
            let pass = ms <= budget_ms && count_ok && hash_ok;
            let status = if pass {
                "PASS"
            } else if !count_ok {
                "FAIL(count=0)"
            } else {
                "SLOW"
            };
            let mut extra = match count {
                Some(c) => format!("  count={c}"),
                None => String::new(),
            };
            if let (Some(c), Some(h)) = (cap_ms, hash_ms) {
                extra.push_str(&format!("  capture={c}ms hash={h}ms"));
            }
            println!("[{status}] {name:<30} {ms:>4}ms  (budget < {budget_ms:>4}ms)  engine={engine}{extra}");
            pass
        }
        Err(e) => {
            println!("[FAIL] {name:<30} error={e}");
            false
        }
    }
}

fn main() {
    let include_gui = std::env::args().any(|a| a == "--include-gui");
    let token = read_token();
    let mut stream = match TcpStream::connect(DAEMON_ADDR) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Cannot connect to Asuna daemon at {DAEMON_ADDR}: {e}");
            std::process::exit(1);
        }
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    println!("Asuna native daemon benchmark ({DAEMON_ADDR})");
    println!("------------------------------------------------------------------");

    let mut all_ok = true;
    all_ok &= bench(&mut stream, &token, "idle-info", r#"{"command":"idle-info"}"#, 2);
    all_ok &= bench(&mut stream, &token, "list-windows", r#"{"command":"list-windows"}"#, 5);
    all_ok &= bench(
        &mut stream,
        &token,
        "mouse position",
        r#"{"command":"mouse","action":"position"}"#,
        5,
    );
    all_ok &= bench(
        &mut stream,
        &token,
        "hash-diff (500x600)",
        r#"{"command":"hash-diff","region":{"x":0,"y":0,"width":500,"height":600}}"#,
        25,
    );
    all_ok &= bench_check(
        &mut stream,
        &token,
        "ui-find (explorer, count>0)",
        r#"{"command":"ui-find","target":"explorer","query":"","limit":5}"#,
        100,
        true,
    );
    all_ok &= bench(
        &mut stream,
        &token,
        "region screen-read (500x600)",
        r#"{"command":"screen-read","mode":"ocr","region":{"x":0,"y":0,"width":500,"height":600}}"#,
        150,
    );
    all_ok &= bench(
        &mut stream,
        &token,
        "full screen-read (default)",
        r#"{"command":"screen-read","region":{"x":0,"y":0,"width":1920,"height":1080}}"#,
        350,
    );
    all_ok &= bench(
        &mut stream,
        &token,
        "full screen-read OCR (mode=ocr)",
        r#"{"command":"screen-read","mode":"ocr","region":{"x":0,"y":0,"width":1920,"height":1080}}"#,
        350,
    );
    all_ok &= bench(
        &mut stream,
        &token,
        "cdp-url (dead-port < 250ms)",
        r#"{"command":"cdp-url"}"#,
        250,
    );

    if include_gui {
        all_ok &= bench(
            &mut stream,
            &token,
            "mouse move + click",
            r#"{"command":"mouse","action":"click","x":10,"y":10}"#,
            15,
        );
        all_ok &= bench(
            &mut stream,
            &token,
            "hotkey {DOWN} (repeat 5)",
            r#"{"command":"hotkey","keys":"{DOWN}","repeat":5,"delayMs":150}"#,
            1000,
        );
        all_ok &= bench(
            &mut stream,
            &token,
            "type 20 chars",
            r#"{"command":"type","text":"12345678901234567890"}"#,
            25,
        );
    } else {
        println!("(Pass --include-gui to also benchmark mouse click, hotkey repeat, and type)");
    }

    if !all_ok {
        std::process::exit(2);
    }
}
