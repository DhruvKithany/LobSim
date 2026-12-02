//! Optional local HTTP API service for LobSim backtest runs.
//!
//! Zero external dependencies (`std::net::TcpListener`), dedicated worker thread
//! for CPU-bound backtests, API-key auth when `LOBSIM_API_KEY` is set, and
//! strict request size / event count / queue caps.
//!
//! SIMULATION ONLY: no brokerages, no real orders, no financial advice.

use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_BODY_BYTES: usize = 4096;
const MAX_EVENTS: usize = 20_000;
const MAX_STORED_RUNS: usize = 64;

#[derive(Debug, Clone)]
enum RunStatus {
    Queued,
    Running,
    Completed(String),
}

#[derive(Debug, Clone)]
struct RunEntry {
    id: String,
    strategy: String,
    seed: u64,
    n_events: usize,
    status: RunStatus,
}

struct Job {
    id: String,
    strategy: String,
    seed: u64,
    n_events: usize,
}

struct AppState {
    runs: Mutex<HashMap<String, RunEntry>>,
    run_order: Mutex<Vec<String>>,
    next_id: AtomicU64,
    api_key: Option<String>,
    last_post_ms: Mutex<Vec<Instant>>,
    tx: mpsc::Sender<Job>,
}

impl AppState {
    fn new(api_key: Option<String>) -> Arc<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let state = Arc::new(Self {
            runs: Mutex::new(HashMap::new()),
            run_order: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            api_key,
            last_post_ms: Mutex::new(Vec::new()),
            tx,
        });

        let worker_state = Arc::clone(&state);
        thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                {
                    let mut runs = worker_state.runs.lock().expect("runs lock");
                    if let Some(entry) = runs.get_mut(&job.id) {
                        entry.status = RunStatus::Running;
                    }
                }
                let report = backtest::run_builtin_report(&job.strategy, job.seed, job.n_events);
                let json = report.to_json();
                {
                    let mut runs = worker_state.runs.lock().expect("runs lock");
                    if let Some(entry) = runs.get_mut(&job.id) {
                        entry.status = RunStatus::Completed(json);
                    }
                }
            }
        });

        state
    }

    fn check_rate_limit(&self) -> bool {
        let now = Instant::now();
        let mut times = self.last_post_ms.lock().expect("rate lock");
        times.retain(|t| now.duration_since(*t) < Duration::from_secs(10));
        if times.len() >= 20 {
            return false;
        }
        times.push(now);
        true
    }
}

fn parse_json_str(body: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let idx = body.find(&pat)?;
    let rest = &body[idx + pat.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if let Some(stripped) = after.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else {
        None
    }
}

fn parse_json_u64(body: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\"");
    let idx = body.find(&pat)?;
    let rest = &body[idx + pat.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after.len());
    after[..end].parse::<u64>().ok()
}

fn send_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, state: &Arc<AppState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        send_response(
            &mut stream,
            "400 Bad Request",
            "application/json",
            "{\"error\":\"malformed request line\"}",
        );
        return;
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or(parts[1]);

    let mut content_length: usize = 0;
    let mut provided_key: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let k_lower = k.trim().to_ascii_lowercase();
            let v_trim = v.trim();
            if k_lower == "content-length" {
                content_length = v_trim.parse::<usize>().unwrap_or(0);
            } else if k_lower == "x-api-key" {
                provided_key = Some(v_trim.to_string());
            }
        }
    }

    if content_length > MAX_BODY_BYTES {
        send_response(
            &mut stream,
            "413 Payload Too Large",
            "application/json",
            "{\"error\":\"payload exceeds 4096 bytes\"}",
        );
        return;
    }

    let mut body_buf = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body_buf).is_err() {
        send_response(
            &mut stream,
            "400 Bad Request",
            "application/json",
            "{\"error\":\"incomplete body\"}",
        );
        return;
    }
    let body = String::from_utf8_lossy(&body_buf);

    if method == "GET" && path == "/healthz" {
        let resp = format!(
            "{{\"status\":\"ok\",\"engine_abi\":{}}}",
            lob::engine_abi_version()
        );
        send_response(&mut stream, "200 OK", "application/json", &resp);
        return;
    }

    if let Some(expected) = &state.api_key {
        if provided_key.as_deref() != Some(expected.as_str()) {
            send_response(
                &mut stream,
                "401 Unauthorized",
                "application/json",
                "{\"error\":\"invalid or missing X-API-Key\"}",
            );
            return;
        }
    }

    match (method, path) {
        ("POST", "/runs") => {
            if !state.check_rate_limit() {
                send_response(
                    &mut stream,
                    "429 Too Many Requests",
                    "application/json",
                    "{\"error\":\"rate limit exceeded\"}",
                );
                return;
            }
            let strategy = parse_json_str(&body, "strategy").unwrap_or_else(|| "mm".to_string());
            if !matches!(strategy.as_str(), "mm" | "ofi" | "twap") {
                send_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    "{\"error\":\"strategy must be mm, ofi, or twap\"}",
                );
                return;
            }
            let seed = parse_json_u64(&body, "seed").unwrap_or(42);
            let n_events = parse_json_u64(&body, "n_events").unwrap_or(4_000) as usize;
            if n_events == 0 || n_events > MAX_EVENTS {
                send_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    "{\"error\":\"n_events must be in 1..=20000\"}",
                );
                return;
            }

            let id_num = state.next_id.fetch_add(1, Ordering::Relaxed);
            let id = format!("run-{id_num}");
            {
                let mut runs = state.runs.lock().expect("runs lock");
                let mut order = state.run_order.lock().expect("order lock");
                if order.len() >= MAX_STORED_RUNS {
                    if let Some(oldest) = order.first().cloned() {
                        order.remove(0);
                        runs.remove(&oldest);
                    }
                }
                order.push(id.clone());
                runs.insert(
                    id.clone(),
                    RunEntry {
                        id: id.clone(),
                        strategy: strategy.clone(),
                        seed,
                        n_events,
                        status: RunStatus::Queued,
                    },
                );
            }
            let _ = state.tx.send(Job {
                id: id.clone(),
                strategy,
                seed,
                n_events,
            });
            let resp = format!("{{\"id\":\"{id}\",\"status\":\"queued\"}}");
            send_response(&mut stream, "202 Accepted", "application/json", &resp);
        }
        ("GET", "/runs") => {
            let runs = state.runs.lock().expect("runs lock");
            let order = state.run_order.lock().expect("order lock");
            let mut out = String::from("[");
            for (i, id) in order.iter().enumerate() {
                if let Some(entry) = runs.get(id) {
                    let st = match &entry.status {
                        RunStatus::Queued => "queued",
                        RunStatus::Running => "running",
                        RunStatus::Completed(_) => "completed",
                    };
                    let _ = write!(
                        out,
                        "{{\"id\":\"{}\",\"strategy\":\"{}\",\"seed\":{},\"n_events\":{},\"status\":\"{st}\"}}{}",
                        entry.id,
                        entry.strategy,
                        entry.seed,
                        entry.n_events,
                        if i + 1 < order.len() { "," } else { "" }
                    );
                }
            }
            out.push(']');
            send_response(&mut stream, "200 OK", "application/json", &out);
        }
        ("GET", p) if p.starts_with("/runs/") => {
            let id = &p["/runs/".len()..];
            let runs = state.runs.lock().expect("runs lock");
            match runs.get(id) {
                Some(entry) => match &entry.status {
                    RunStatus::Queued => {
                        let resp = format!("{{\"id\":\"{}\",\"status\":\"queued\"}}", entry.id);
                        send_response(&mut stream, "200 OK", "application/json", &resp);
                    }
                    RunStatus::Running => {
                        let resp = format!("{{\"id\":\"{}\",\"status\":\"running\"}}", entry.id);
                        send_response(&mut stream, "200 OK", "application/json", &resp);
                    }
                    RunStatus::Completed(json) => {
                        send_response(&mut stream, "200 OK", "application/json", json);
                    }
                },
                None => {
                    send_response(
                        &mut stream,
                        "404 Not Found",
                        "application/json",
                        "{\"error\":\"run not found\"}",
                    );
                }
            }
        }
        _ => {
            send_response(
                &mut stream,
                "404 Not Found",
                "application/json",
                "{\"error\":\"not found\"}",
            );
        }
    }
}

fn main() {
    let bind_addr = env::var("LOBSIM_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
    let api_key = env::var("LOBSIM_API_KEY").ok().filter(|s| !s.is_empty());
    let state = AppState::new(api_key);
    let listener = TcpListener::bind(&bind_addr).expect("bind TCP listener");
    println!("lobsim-api listening on http://{bind_addr}");

    for stream in listener.incoming().flatten() {
        let st = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, &st));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_req(addr: std::net::SocketAddr, req: &str) -> String {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.write_all(req.as_bytes()).expect("write");
        let mut resp = String::new();
        stream.read_to_string(&mut resp).expect("read");
        resp
    }

    #[test]
    fn api_auth_validation_and_async_run_lifecycle() {
        let state = AppState::new(Some("secret-token".to_string()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        let addr = listener.local_addr().expect("addr");

        let st_srv = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let st = Arc::clone(&st_srv);
                thread::spawn(move || handle_client(stream, &st));
            }
        });

        // 1. Healthz is public
        let health = http_req(addr, "GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(health.starts_with("HTTP/1.1 200 OK"));
        assert!(health.contains("\"status\":\"ok\""));

        // 2. Missing API key -> 401
        let unauth = http_req(addr, "GET /runs HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(unauth.starts_with("HTTP/1.1 401 Unauthorized"));

        // 3. Invalid n_events -> 400
        let bad_body = "{\"strategy\":\"mm\",\"seed\":42,\"n_events\":99999}";
        let bad_req = format!(
            "POST /runs HTTP/1.1\r\nHost: localhost\r\nX-API-Key: secret-token\r\nContent-Length: {}\r\n\r\n{}",
            bad_body.len(),
            bad_body
        );
        let bad_resp = http_req(addr, &bad_req);
        assert!(bad_resp.starts_with("HTTP/1.1 400 Bad Request"));

        // 4. Valid POST /runs -> 202 + poll GET /runs/run-1 -> completed JSON
        let ok_body = "{\"strategy\":\"mm\",\"seed\":42,\"n_events\":1000}";
        let ok_req = format!(
            "POST /runs HTTP/1.1\r\nHost: localhost\r\nX-API-Key: secret-token\r\nContent-Length: {}\r\n\r\n{}",
            ok_body.len(),
            ok_body
        );
        let ok_resp = http_req(addr, &ok_req);
        assert!(ok_resp.starts_with("HTTP/1.1 202 Accepted"));
        assert!(ok_resp.contains("\"id\":\"run-1\""));

        let mut completed = String::new();
        for _ in 0..40 {
            let poll = http_req(
                addr,
                "GET /runs/run-1 HTTP/1.1\r\nHost: localhost\r\nX-API-Key: secret-token\r\n\r\n",
            );
            if poll.contains("\"total_pnl\"") {
                completed = poll;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(completed.contains("avellaneda_stoikov_mm"));
        assert!(completed.contains("sharpe"));
    }
}
