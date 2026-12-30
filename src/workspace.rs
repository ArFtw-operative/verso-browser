use crate::{
    engine,
    library::{self, Entry},
    research,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tiny_http::{Header, Request, Response, Server};

const INDEX: &str = include_str!("../ui/index.html");
const SCRIPT: &str = include_str!("../ui/app.js");
const CSS: &str = include_str!("../ui/style.css");
const VOICE: &str = r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Speech -ErrorAction Stop
$r=[System.Speech.Recognition.SpeechRecognitionEngine]::new()
try { $r.LoadGrammar([System.Speech.Recognition.DictationGrammar]::new()); $r.SetInputToDefaultAudioDevice(); $v=$r.Recognize([TimeSpan]::FromSeconds(7)); if($v){$v.Text} } finally { $r.Dispose() }"#;
fn header<'a>(r: &'a Request, k: &str) -> Option<&'a str> {
    r.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(k))
        .map(|h| h.value.as_str())
}
fn respond(r: Request, code: u16, mime: &str, body: String) {
    let mut response = Response::from_string(body).with_status_code(code);
    for (k, v) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        (
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'",
        ),
    ] {
        response.add_header(Header::from_bytes(k, v).unwrap());
    }
    let _ = r.respond(response);
}
fn api(dir: &Path, action: &str, p: &Value) -> Result<Value> {
    let field = |k: &str| p[k].as_str().context("Missing field");
    match action {
        "/api/library" => Ok(json!(
            library::list(dir)?
                .iter()
                .map(|e| json!({"url":e.url,"title":e.title,"offline":e.text.is_some()}))
                .collect::<Vec<_>>()
        )),
        "/api/bookmark" | "/api/save" => {
            let url = library::web_url(field("url")?)?.to_string();
            let entry = if action == "/api/save" {
                research::read(&url)?.entry
            } else {
                Entry {
                    title: p["title"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&url)
                        .chars()
                        .take(200)
                        .collect(),
                    url: url.clone(),
                    text: None,
                }
            };
            library::edit(dir, &url, Some(entry))?;
            Ok(json!({"saved":true}))
        }
        "/api/remove" => {
            library::edit(dir, field("url")?, None)?;
            Ok(json!({}))
        }
        "/api/offline" => {
            let url = field("url")?;
            Ok(json!(
                library::list(dir)?
                    .into_iter()
                    .find(|e| e.url == url)
                    .and_then(|e| e.text)
                    .context("No saved text")?
            ))
        }
        "/api/ask" => research::run(
            field("url")?,
            field("goal")?,
            field("provider")?,
            field("model")?,
        ),
        "/api/voice" => {
            let shell = Path::new(&std::env::var("SystemRoot")?)
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
            let out = Command::new(shell)
                .args(["-NoProfile", "-NonInteractive", "-Command", VOICE])
                .creation_flags(engine::HIDDEN)
                .output()?;
            ensure!(
                out.status.success(),
                "Windows speech recognition or microphone unavailable"
            );
            let words = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            ensure!(!words.is_empty(), "No speech recognized");
            Ok(json!(words))
        }
        _ => bail!("Unknown workspace action"),
    }
}
fn authorized(
    method: &str,
    host: Option<&str>,
    origin: Option<&str>,
    key: Option<&str>,
    address: &str,
    token: &str,
) -> bool {
    method == "POST"
        && host == Some(address)
        && origin == Some(format!("http://{address}").as_str())
        && key == Some(token)
}
pub fn run(dir: &Path, initial: Option<&str>) -> Result<()> {
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let addr = server.server_addr().to_string();
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Session key generation failed"))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let homepage = format!("http://{addr}/#{token}");
    if let Some(s) = initial {
        library::web_url(s)?;
    }
    let mut engine = engine::launch(dir, initial.unwrap_or(&homepage))?;
    let busy = Arc::new(AtomicBool::new(false));
    loop {
        if let Some(s) = engine.try_wait()? {
            ensure!(s.success(), "Renderer failed ({s})");
            break;
        }
        let Some(mut r) = server.recv_timeout(Duration::from_millis(150))? else {
            continue;
        };
        let path = r.url().to_string();
        if header(&r, "Host") != Some(&addr) {
            respond(r, 403, "text/plain", "Forbidden".into());
            continue;
        }
        if r.method().as_str() == "GET" {
            let (code, mime, data) = match path.as_str() {
                "/" => (200, "text/html; charset=utf-8", INDEX),
                "/app.js" => (200, "text/javascript", SCRIPT),
                "/style.css" => (200, "text/css", CSS),
                _ => (404, "text/plain", "Unknown page"),
            };
            respond(r, code, mime, data.into());
            continue;
        }
        if !authorized(
            r.method().as_str(),
            header(&r, "Host"),
            header(&r, "Origin"),
            header(&r, "X-Verso-Key"),
            &addr,
            &token,
        ) {
            respond(r, 403, "text/plain", "Forbidden".into());
            continue;
        }
        if busy.swap(true, Ordering::AcqRel) {
            respond(
                r,
                429,
                "application/json",
                json!({"error":"Another workspace action is running"}).to_string(),
            );
            continue;
        }
        let state = busy.clone();
        let dir = dir.to_owned();
        std::thread::spawn(move || {
            let result = (|| -> Result<Value> {
                let mut buf = Vec::new();
                r.as_reader().take(16385).read_to_end(&mut buf)?;
                ensure!(buf.len() <= 16384, "Request too large");
                api(&dir, &path, &serde_json::from_slice(&buf)?)
            })();
            let (code, v) = match result {
                Ok(v) => (200, v),
                Err(e) => (400, json!({"error":e.to_string()})),
            };
            state.store(false, Ordering::Release);
            respond(r, code, "application/json", v.to_string());
        });
    }
    Ok(())
}
#[test]
fn workspace_requires_host_origin_method_and_secret() {
    let a = "127.0.0.1:15";
    let o = "http://127.0.0.1:15";
    assert!(authorized(
        "POST",
        Some(a),
        Some(o),
        Some("secret"),
        a,
        "secret"
    ));
    for (m, h, r, k) in [
        ("GET", a, o, "secret"),
        ("POST", "site.test", o, "secret"),
        ("POST", a, "https://bad.test", "secret"),
        ("POST", a, o, "bad"),
    ] {
        assert!(!authorized(m, Some(h), Some(r), Some(k), a, "secret"));
    }
}
