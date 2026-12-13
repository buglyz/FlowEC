//! Embedded local HTTP server hosting the ECC glassmorphism Web UI (`index.html`)
//! and the 6 `/api/*` endpoints with loopback Host + Origin + `X-ECC-Token` CSRF protection.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use chrono::Local;
use serde::{Deserialize, Serialize};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::config::autostart;

use super::config::EccConfig;
use super::controller::SharedEccState;
use super::logic::{valid_control_mode, valid_strategy};
use super::types::{
    HistorySample, LatestSnapshot, Point, PresetInfo, RuntimePathsInfo, StrategyInfo,
    builtin_presets, builtin_strategies, deserialize_curve,
};

const INDEX_HTML: &str = include_str!("web/index.html");
const DEFAULT_PORT: u16 = 18521;
const MAX_REQUEST_BODY: usize = 64 * 1024;
const TOKEN_HEADER: &str = "x-ecc-token";

pub struct DashboardServer {
    url: String,
    stop: Arc<AtomicBool>,
    server: Option<Arc<Server>>,
    worker: Option<JoinHandle<()>>,
}

impl DashboardServer {
    pub fn start(shared: Arc<SharedEccState>) -> Result<Self, String> {
        let server = Server::http(format!("127.0.0.1:{DEFAULT_PORT}"))
            .or_else(|_| Server::http("127.0.0.1:0"))
            .map_err(|e| format!("启动 ECC Web 控制台失败: {e}"))?;
        let Some(addr) = server.server_addr().to_ip() else {
            return Err("无法解析 Web 控制台监听地址".to_owned());
        };
        let port = addr.port();
        let url = format!("http://127.0.0.1:{port}");
        let token = generate_session_token();
        let allowed_hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];

        let server = Arc::new(server);
        let server_bg = Arc::clone(&server);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        tracing::info!("ECC Web 控制台已启动: {url}");

        let worker = thread::Builder::new()
            .name("ecc-dashboard-http".to_owned())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    let Ok(req) = server_bg.recv() else {
                        break;
                    };
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    handle_request(req, &shared, &token, &allowed_hosts);
                }
            })
            .ok();

        Ok(Self {
            url,
            stop,
            server: Some(server),
            worker,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(srv) = self.server.take() {
            srv.unblock();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DashboardServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_request(
    mut req: Request,
    shared: &SharedEccState,
    token: &str,
    allowed_hosts: &[String; 2],
) {
    let raw_url = req.url().to_owned();
    let (path, query) = split_url(&raw_url);
    let method = req.method().clone();

    let host = header_value(&req, "host")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !allowed_hosts.iter().any(|h| h == &host) {
        respond_text(req, 403, "invalid host");
        return;
    }

    if path.starts_with("/api/")
        && let Some(origin) = header_value(&req, "origin")
        && !origin_matches_host(&origin, &host)
    {
        respond_text(req, 403, "cross-origin request rejected");
        return;
    }

    let needs_token = path.starts_with("/api/")
        && !matches!(method, Method::Get | Method::Head | Method::Options);
    if needs_token {
        let candidate = header_value(&req, TOKEN_HEADER).unwrap_or_default();
        if !constant_time_eq(candidate.as_bytes(), token.as_bytes()) {
            respond_text(req, 403, "invalid or missing token");
            return;
        }
    }

    match path {
        "/" => handle_index(req, token),
        "/api/state" => handle_state(req, method, query, shared),
        "/api/config" => match handle_config(&mut req, method, shared) {
            Ok(val) => respond_json(req, 200, &val),
            Err((code, msg)) => respond_text(req, code, &msg),
        },
        "/api/preset" => match handle_preset(&mut req, method, shared) {
            Ok(val) => respond_json(req, 200, &val),
            Err((code, msg)) => respond_text(req, code, &msg),
        },
        "/api/startup" => match handle_startup(&mut req, method) {
            Ok(val) => respond_json(req, 200, &val),
            Err((code, msg)) => respond_text(req, code, &msg),
        },
        "/api/health" => handle_health(req, method),
        _ => respond_text(req, 404, "not found"),
    }
}

fn handle_index(req: Request, token: &str) {
    let html = INDEX_HTML.replace("{{.Token}}", token);
    let mut resp = Response::from_string(html).with_status_code(StatusCode(200));
    add_security_headers(&mut resp);
    add_header(&mut resp, "Content-Type", "text/html; charset=utf-8");
    add_header(&mut resp, "Cache-Control", "no-store");
    let _ = req.respond(resp);
}

#[derive(Serialize)]
struct StateResponse {
    config: EccConfig,
    latest: LatestSnapshot,
    history: Vec<HistorySample>,
    strategies: Vec<StrategyInfo>,
    presets: Vec<PresetInfo>,
    startup: bool,
    runtime_paths: RuntimePathsInfo,
}

fn handle_state(req: Request, method: Method, query: &str, shared: &SharedEccState) {
    if method != Method::Get {
        respond_text(req, 405, "method not allowed");
        return;
    }
    let cutoff = query_param(query, "minutes")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|&m| m > 0)
        .map(|m| Local::now() - chrono::Duration::minutes(m));

    let payload = StateResponse {
        config: shared.config_snapshot(),
        latest: shared.latest_snapshot(),
        history: shared.history_since(cutoff),
        strategies: builtin_strategies(),
        presets: builtin_presets(),
        startup: autostart::is_auto_start_enabled(),
        runtime_paths: shared.runtime_paths(),
    };
    respond_json(req, 200, &payload);
}

#[derive(Deserialize)]
struct UpdateConfigRequest {
    #[serde(default, deserialize_with = "deserialize_opt_curve")]
    curve: Option<Vec<Point>>,
    #[serde(default)]
    strategy: Option<String>,
    #[serde(default)]
    control_mode: Option<String>,
    target_temp: Option<f64>,
    target_hysteresis: Option<f64>,
    target_kp: Option<f64>,
    target_bias: Option<i32>,
    target_min: Option<i32>,
    target_max: Option<i32>,
    target_up_step: Option<i32>,
    target_down_step: Option<i32>,
    manual_enabled: Option<bool>,
    manual_speed: Option<i32>,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    time_entry: Option<String>,
}

fn deserialize_opt_curve<'de, D>(deserializer: D) -> Result<Option<Vec<Point>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<serde_json::Value>::deserialize(deserializer)?;
    match opt {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(val) => deserialize_curve(val)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

fn handle_config(
    req: &mut Request,
    method: Method,
    shared: &SharedEccState,
) -> Result<serde_json::Value, (u16, String)> {
    if method != Method::Post {
        return Err((405, "method not allowed".to_owned()));
    }
    let body: UpdateConfigRequest = read_json_body(req)?;
    let strategy = body.strategy.unwrap_or_default();
    let control_mode = body.control_mode.unwrap_or_default();
    let theme = body.theme.unwrap_or_default();
    let time_entry = body.time_entry.unwrap_or_default();
    if !strategy.is_empty() && !valid_strategy(&strategy) {
        return Err((400, "invalid strategy".to_owned()));
    }
    if !control_mode.is_empty() && !valid_control_mode(&control_mode) {
        return Err((400, "invalid control_mode".to_owned()));
    }

    let updated = shared
        .update_config(|cfg| {
            if let Some(curve) = body.curve
                && !curve.is_empty()
            {
                cfg.curve = curve;
            }
            if !strategy.is_empty() {
                cfg.strategy = strategy;
            }
            if !control_mode.is_empty() {
                cfg.control_mode = control_mode;
            }
            if let Some(v) = body.target_temp {
                cfg.target_temp = v;
            }
            if let Some(v) = body.target_hysteresis {
                cfg.target_hysteresis = v;
            }
            if let Some(v) = body.target_kp {
                cfg.target_kp = v;
            }
            if let Some(v) = body.target_bias {
                cfg.target_bias = v;
            }
            if let Some(v) = body.target_min {
                cfg.target_min = v;
            }
            if let Some(v) = body.target_max {
                cfg.target_max = v;
            }
            if let Some(v) = body.target_up_step {
                cfg.target_up_step = v;
            }
            if let Some(v) = body.target_down_step {
                cfg.target_down_step = v;
            }
            if let Some(v) = body.manual_speed {
                cfg.manual_speed = v.clamp(0, 100);
            }
            if let Some(v) = body.manual_enabled {
                cfg.manual_enabled = v;
            }
            if theme == "light" || theme == "dark" {
                cfg.theme = theme;
            }
            if let Ok(m) = time_entry.trim().parse::<i32>() {
                cfg.time_entry = m.clamp(1, 480).to_string();
            }
            Ok(())
        })
        .map_err(|e| (500, e))?;

    Ok(serde_json::json!({ "ok": true, "config": updated }))
}

#[derive(Deserialize)]
struct PresetRequest {
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    label: Option<String>,
}

fn handle_preset(
    req: &mut Request,
    method: Method,
    shared: &SharedEccState,
) -> Result<serde_json::Value, (u16, String)> {
    if method != Method::Post {
        return Err((405, "method not allowed".to_owned()));
    }
    let body: PresetRequest = read_json_body(req)?;
    let action_str = body.action.unwrap_or_default();
    let key = body.key.unwrap_or_default();
    let label = body.label.unwrap_or_default();
    let action = if action_str.is_empty() {
        "apply"
    } else {
        action_str.as_str()
    };

    let updated = shared
        .update_config(|cfg| {
            let ok = match action {
                "apply" => cfg.apply_preset(&key),
                "save" => cfg.save_preset(&key),
                "add" => cfg.add_preset(&label),
                "restore" => cfg.restore_preset(&key),
                "delete" => cfg.delete_preset(&key),
                _ => return Err("unknown preset action".to_owned()),
            };
            if ok {
                Ok(())
            } else {
                Err("preset action rejected".to_owned())
            }
        })
        .map_err(|e| (400, e))?;

    Ok(serde_json::json!({ "ok": true, "config": updated }))
}

#[derive(Deserialize)]
struct StartupRequest {
    enabled: bool,
}

fn handle_startup(req: &mut Request, method: Method) -> Result<serde_json::Value, (u16, String)> {
    if method != Method::Post {
        return Err((405, "method not allowed".to_owned()));
    }
    let body: StartupRequest = read_json_body(req)?;
    autostart::set_auto_start(body.enabled).map_err(|e| (500, e.to_string()))?;
    let enabled = autostart::is_auto_start_enabled();
    Ok(serde_json::json!({
        "ok": true,
        "startup": enabled,
        "elevated": true,
    }))
}

fn handle_health(req: Request, method: Method) {
    if method != Method::Get {
        respond_text(req, 405, "method not allowed");
        return;
    }
    let body = serde_json::json!({ "ok": true, "time": Local::now() });
    respond_json(req, 200, &body);
}

fn read_json_body<T: serde::de::DeserializeOwned>(req: &mut Request) -> Result<T, (u16, String)> {
    let mut buf = Vec::new();
    let mut reader = req.as_reader().take((MAX_REQUEST_BODY + 1) as u64);
    reader
        .read_to_end(&mut buf)
        .map_err(|e| (400, format!("read body failed: {e}")))?;
    if buf.len() > MAX_REQUEST_BODY {
        return Err((413, "request body exceeds 64 KiB".to_owned()));
    }
    serde_json::from_slice(&buf).map_err(|e| (400, format!("invalid JSON: {e}")))
}

fn respond_text(req: Request, status: u16, msg: &str) {
    let mut resp = Response::from_string(msg.to_owned()).with_status_code(StatusCode(status));
    add_security_headers(&mut resp);
    add_header(&mut resp, "Content-Type", "text/plain; charset=utf-8");
    let _ = req.respond(resp);
}

fn respond_json<T: Serialize>(req: Request, status: u16, value: &T) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    add_security_headers(&mut resp);
    add_header(&mut resp, "Content-Type", "application/json; charset=utf-8");
    let _ = req.respond(resp);
}

fn add_security_headers<R: Read>(resp: &mut Response<R>) {
    add_header(resp, "X-Content-Type-Options", "nosniff");
    add_header(resp, "X-Frame-Options", "DENY");
    add_header(resp, "Content-Security-Policy", "frame-ancestors 'none'");
    add_header(resp, "Referrer-Policy", "no-referrer");
}

fn add_header<R: Read>(resp: &mut Response<R>, name: &str, value: &str) {
    if let Ok(hdr) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
        resp.add_header(hdr);
    }
}

fn header_value(req: &Request, target: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(target))
        .map(|h| h.value.as_str().to_owned())
}

fn split_url(url: &str) -> (&str, &str) {
    match url.split_once('?') {
        Some((p, q)) => (p, q),
        None => (url, ""),
    }
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(v);
        }
    }
    None
}

fn origin_matches_host(origin: &str, host: &str) -> bool {
    let stripped = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or(origin);
    let authority = stripped.split('/').next().unwrap_or("");
    authority.eq_ignore_ascii_case(host)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(windows)]
fn generate_session_token() -> String {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };

    let mut bytes = [0u8; 32];
    // SAFETY: Filling stack byte array using OS CSPRNG.
    let ok = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    if !ok {
        let fallback = Local::now()
            .timestamp_nanos_opt()
            .unwrap_or(0)
            .to_le_bytes();
        bytes[..8].copy_from_slice(&fallback);
    }
    to_hex(&bytes)
}

#[cfg(not(windows))]
fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    let now = Local::now()
        .timestamp_nanos_opt()
        .unwrap_or(0)
        .to_le_bytes();
    bytes[..8].copy_from_slice(&now);
    to_hex(&bytes)
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_must_match_the_loopback_host_and_port() {
        let host = "127.0.0.1:18521";
        assert!(origin_matches_host("http://127.0.0.1:18521", host));
        assert!(origin_matches_host(
            "https://LOCALHOST:18521",
            "localhost:18521"
        ));
        assert!(!origin_matches_host("http://127.0.0.1:18522", host));
        assert!(!origin_matches_host("http://127.0.0.1:18521.evil", host));
        assert!(!origin_matches_host("null", host));
    }

    #[test]
    fn token_comparison_requires_nonempty_exact_bytes() {
        assert!(constant_time_eq(b"session-token", b"session-token"));
        assert!(!constant_time_eq(b"session-token", b"session-t0ken"));
        assert!(!constant_time_eq(b"session-token", b"session-token-extra"));
        assert!(!constant_time_eq(b"", b""));
    }

    #[test]
    fn url_helpers_keep_path_and_read_exact_query_keys() {
        assert_eq!(
            split_url("/api/state?minutes=15&x=1"),
            ("/api/state", "minutes=15&x=1")
        );
        assert_eq!(query_param("x=1&minutes=15", "minutes"), Some("15"));
        assert_eq!(query_param("x=1&minutes=15", "minute"), None);
    }
}
