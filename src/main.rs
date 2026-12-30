#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod library;
mod mcp;
mod research;
mod workspace;

use anyhow::{Result, bail};
use std::{env, io::Write};

fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("renderer") => engine::helper(args),
        Some("mcp-serve") => mcp::serve(&engine::profile()?),
        Some("mcp-list" | "mcp-call") => {
            println!("{}", mcp::client(args)?);
            Ok(())
        }
        None => workspace::run(&engine::profile()?, None),
        Some("open") if args.len() == 2 => workspace::run(&engine::profile()?, Some(&args[1])),
        _ => bail!(
            "Usage: verso-browser [open URL | mcp-serve | mcp-list EXE [ARGS...] | mcp-call TOOL JSON EXE [ARGS...]]"
        ),
    }
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        let msg = format!("{e:#}");
        let _ = writeln!(std::io::stderr(), "{msg}");
        if args.is_empty() {
            let title: Vec<u16> = "Verso Browser\0".encode_utf16().collect();
            let text: Vec<u16> = format!("{msg}\0").encode_utf16().collect();
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    title.as_ptr(),
                    16,
                );
            }
        }
        std::process::exit(1);
    }
}
