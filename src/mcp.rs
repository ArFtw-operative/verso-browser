use crate::library::{self, Entry};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

const VERSION: &str = "2025-06-18";
fn result(id: &Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}
fn error(id: &Value, code: i32, msg: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":msg}})
}
fn frame(reader: &mut impl BufRead) -> Result<Option<Value>> {
    let mut buf = Vec::new();
    let n = std::io::Read::take(reader, 262145).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    ensure!(n <= 262144, "MCP frame too large");
    Ok(Some(serde_json::from_slice(&buf)?))
}
fn tools() -> Value {
    json!({"tools":[
     {"name":"library_list","description":"List saved addresses and titles in the local Verso Browser library.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
     {"name":"bookmark_add","description":"Save an HTTP or HTTPS bookmark locally.","inputSchema":{"type":"object","properties":{"url":{"type":"string"},"title":{"type":"string"}},"required":["url"],"additionalProperties":false}}
    ]})
}
fn dispatch(dir: &Path, q: &Value, phase: &mut u8) -> Option<Value> {
    let id = &q["id"];
    if q["jsonrpc"] != "2.0" {
        return Some(error(id, -32600, "Invalid request"));
    }
    let method = q["method"].as_str().unwrap_or("");
    if id.is_null() {
        if method == "notifications/initialized" && *phase == 1 {
            *phase = 2
        }
        return None;
    }
    let res = match method {
        "initialize" if *phase == 0 => {
            *phase = 1;
            json!({"protocolVersion":VERSION,"capabilities":{"tools":{}},"serverInfo":{"name":"verso-browser","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if *phase != 2 => return Some(error(id, -32002, "Initialize the session first")),
        "tools/list" => tools(),
        "tools/call" => {
            let args = &q["params"]["arguments"];
            let value = (|| -> Result<String> {
                match q["params"]["name"].as_str() {
                    Some("library_list") => Ok(serde_json::to_string(
                        &library::list(dir)?
                            .iter()
                            .map(|e| json!({"title":e.title,"url":e.url}))
                            .collect::<Vec<_>>(),
                    )?),
                    Some("bookmark_add") => {
                        let url = library::web_url(args["url"].as_str().context("Missing URL")?)?
                            .to_string();
                        let title = args["title"]
                            .as_str()
                            .unwrap_or(&url)
                            .chars()
                            .take(200)
                            .collect();
                        library::edit(
                            dir,
                            &url,
                            Some(Entry {
                                url: url.clone(),
                                title,
                                text: None,
                            }),
                        )?;
                        Ok("Saved".into())
                    }
                    _ => bail!("Unknown tool"),
                }
            })();
            let failed = value.is_err();
            json!({"content":[{"type":"text","text":value.unwrap_or_else(|e|e.to_string())}],"isError":failed})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(result(id, res))
}
pub fn serve(dir: &Path) -> Result<()> {
    let mut phase = 0;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(q) = frame(&mut input)? {
        if let Some(reply) = dispatch(dir, &q, &mut phase) {
            writeln!(output, "{reply}")?;
            output.flush()?
        }
    }
    Ok(())
}
// The executable is explicitly selected by the CLI caller. Web content cannot launch MCP servers.
pub fn client(args: &[String]) -> Result<Value> {
    ensure!(
        !args.is_empty(),
        "Use mcp-list <absolute-exe> [server arguments...] or mcp-call <tool> <json-object> <absolute-exe> [server arguments...]"
    );
    let (method, params, cmd) = if args[0] == "mcp-call" {
        ensure!(
            args.len() >= 4,
            "Missing tool, arguments or server executable"
        );
        let input: Value = serde_json::from_str(&args[2])?;
        ensure!(input.is_object(), "Arguments must be an object");
        (
            "tools/call",
            json!({"name":args[1],"arguments":input}),
            &args[3..],
        )
    } else {
        ("tools/list", json!({}), &args[1..])
    };
    let exe = Path::new(cmd.first().context("Missing executable")?);
    ensure!(
        exe.is_absolute()
            && exe
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("exe")),
        "Provide an absolute Windows executable path"
    );
    let mut c = Command::new(exe);
    c.args(&cmd[1..]).env_clear();
    for name in [
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "VERSO_PROFILE",
    ] {
        if let Some(v) = env::var_os(name) {
            c.env(name, v);
        }
    }
    let mut child = c
        .creation_flags(crate::engine::HIDDEN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut i = child.stdin.take().unwrap();
    let mut o = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let run = (|| -> Result<Value> {
            let mut receive = |id: i64| -> Result<Value> {
                loop {
                    let r = frame(&mut o)?.context("Server closed the stream")?;
                    if r["id"] == id {
                        ensure!(r["error"].is_null(), "MCP server reported an error");
                        return Ok(r["result"].clone());
                    }
                }
            };
            writeln!(
                i,
                "{}",
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"verso-browser","version":"0.1.0"}}})
            )?;
            i.flush()?;
            let init = receive(1)?;
            ensure!(
                init["protocolVersion"] == VERSION,
                "Unsupported MCP version"
            );
            writeln!(
                i,
                "{}",
                json!({"jsonrpc":"2.0","method":"notifications/initialized"})
            )?;
            writeln!(
                i,
                "{}",
                json!({"jsonrpc":"2.0","id":2,"method":method,"params":params})
            )?;
            i.flush()?;
            receive(2)
        })();
        let _ = tx.send(run);
    });
    let result = rx.recv_timeout(Duration::from_secs(15));
    let _ = child.kill();
    let _ = child.wait();
    result.context("MCP server timeout")?
}
#[test]
fn lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = 0;
    let q = |method: &str| json!({"jsonrpc":"2.0","id":1,"method":method});
    assert!(dispatch(dir.path(), &q("tools/list"), &mut state).unwrap()["error"].is_object());
    dispatch(dir.path(), &q("initialize"), &mut state);
    dispatch(
        dir.path(),
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        &mut state,
    );
    assert_eq!(
        dispatch(dir.path(), &q("tools/list"), &mut state).unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
