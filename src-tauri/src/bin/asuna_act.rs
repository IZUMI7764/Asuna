//! 9.1 Ultra-lightweight native CLI / stdio bridge for the Asuna daemon on `127.0.0.1:47891`.
//! Reads `daemon.token` once at startup and reuses a persistent `keep-alive` + `TCP_NODELAY` socket
//! (~1-2ms transport latency vs ~400-600ms cold PowerShell `Invoke-RestMethod`).
//!
//! Usage:
//!   '{"command":"idle-info"}' | asuna-act --stdio   # recommended on Windows PS 5.1
//!   asuna-act --file request.json                   # zero shell escaping
//!   asuna-act --status                              # GET /status telemetry in ~1ms
//!   asuna-act --doctor                              # GET /doctor health check (<300ms)
//!   asuna-act '{"command":"idle-info"}'             # single JSON request (POSIX/bash)

use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

const DAEMON_ADDR: &str = "127.0.0.1:47891";

fn read_token() -> String {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if base.is_empty() {
        return String::new();
    }
    let path = PathBuf::from(base).join("Asuna").join("daemon.token");
    std::fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn connect_daemon() -> io::Result<TcpStream> {
    let stream = TcpStream::connect(DAEMON_ADDR)?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    Ok(stream)
}

fn send_http(
    stream_opt: &mut Option<TcpStream>,
    method: &str,
    path: &str,
    token: &str,
    body: &str,
) -> Result<String, String> {
    for attempt in 0..2 {
        if stream_opt.is_none() {
            *stream_opt = Some(
                connect_daemon().map_err(|e| format!("Failed to connect to {DAEMON_ADDR}: {e}"))?,
            );
        }
        let stream = stream_opt.as_mut().unwrap();
        let req = if method == "GET" {
            format!(
                "GET {path} HTTP/1.1\r\nHost: {DAEMON_ADDR}\r\nConnection: keep-alive\r\n\r\n"
            )
        } else {
            format!(
                "POST {path} HTTP/1.1\r\nHost: {DAEMON_ADDR}\r\nContent-Type: application/json\r\nX-Asuna-Token: {token}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                body.len()
            )
        };
        let io_res: io::Result<String> = (|| {
            stream.write_all(req.as_bytes())?;
            let mut buf = Vec::with_capacity(4096);
            let mut tmp = [0u8; 4096];
            let header_end = loop {
                let n = stream.read(&mut tmp)?;
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "daemon closed"));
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
                let n = stream.read(&mut tmp)?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let end = (body_start + content_len).min(buf.len());
            Ok(String::from_utf8_lossy(&buf[body_start..end]).into_owned())
        })();

        match io_res {
            Ok(resp) => return Ok(resp),
            Err(e) => {
                *stream_opt = None;
                if attempt == 1 {
                    return Err(e.to_string());
                }
            }
        }
    }
    Err("Failed to communicate with daemon".into())
}

fn send_act(stream_opt: &mut Option<TcpStream>, token: &str, body: &str) -> Result<String, String> {
    send_http(stream_opt, "POST", "/act", token, body)
}

fn main() {
    let token = read_token();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stream_opt: Option<TcpStream> = None;

    if args.first().map(|s| s.as_str()) == Some("--status") {
        match send_http(&mut stream_opt, "GET", "/status", &token, "") {
            Ok(resp) => println!("{resp}"),
            Err(e) => {
                eprintln!("{{\"ok\":false,\"error\":{}}}", serde_json::json!(e));
                std::process::exit(1);
            }
        }
        return;
    }

    if args.first().map(|s| s.as_str()) == Some("--doctor") {
        match send_http(&mut stream_opt, "GET", "/doctor", &token, "") {
            Ok(resp) => println!("{resp}"),
            Err(e) => {
                eprintln!("{{\"ok\":false,\"error\":{}}}", serde_json::json!(e));
                std::process::exit(1);
            }
        }
        return;
    }

    if args.first().map(|s| s.as_str()) == Some("--file") {
        let Some(file_path) = args.get(1) else {
            eprintln!("{{\"ok\":false,\"error\":\"Usage: asuna-act --file <path>\"}}");
            std::process::exit(1);
        };
        let payload = match std::fs::read_to_string(file_path) {
            Ok(s) => s.trim().to_string(),
            Err(e) => {
                eprintln!("{{\"ok\":false,\"error\":{}}}", serde_json::json!(format!("Failed to read {file_path}: {e}")));
                std::process::exit(1);
            }
        };
        match send_act(&mut stream_opt, &token, &payload) {
            Ok(resp) => println!("{resp}"),
            Err(e) => {
                eprintln!("{{\"ok\":false,\"error\":{}}}", serde_json::json!(e));
                std::process::exit(1);
            }
        }
        return;
    }

    if args.is_empty() || args[0] == "--stdio" {
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        for line in stdin.lock().lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match send_act(&mut stream_opt, &token, trimmed) {
                Ok(resp) => {
                    let _ = writeln!(stdout, "{resp}");
                }
                Err(e) => {
                    let _ = writeln!(stdout, "{{\"ok\":false,\"error\":{}}}", serde_json::json!(e));
                }
            }
            let _ = stdout.flush();
        }
        return;
    }

    let payload = args.join(" ");
    match send_act(&mut stream_opt, &token, &payload) {
        Ok(resp) => println!("{resp}"),
        Err(e) => {
            eprintln!("{{\"ok\":false,\"error\":{}}}", serde_json::json!(e));
            std::process::exit(1);
        }
    }
}
