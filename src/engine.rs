use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs, io,
    mem::size_of,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree},
    Security::{
        Authorization::ConvertStringSidToSidW, GetLengthSid, SID_AND_ATTRIBUTES,
        SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        TokenIntegrityLevel,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub const HIDDEN: u32 = 0x08000000;
pub fn dir() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    Ok(exe
        .parent()
        .context("Missing executable directory")?
        .to_owned())
}
pub fn profile() -> Result<PathBuf> {
    if let Some(path) = env::var_os("VERSO_PROFILE") {
        return Ok(path.into());
    }
    Ok(
        PathBuf::from(env::var_os("LOCALAPPDATA").context("Missing local app data")?)
            .join("VersoBrowser"),
    )
}
fn lower_integrity() -> Result<()> {
    // This short-lived launcher lowers only its own primary token before starting Servo.
    let sid_text: Vec<u16> = "S-1-16-4096\0".encode_utf16().collect();
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_DEFAULT | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        let mut sid = ptr::null_mut();
        if ConvertStringSidToSidW(sid_text.as_ptr(), &mut sid) == 0 {
            let e = io::Error::last_os_error();
            CloseHandle(token);
            return Err(e.into());
        }
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: sid,
                Attributes: 0x20, /* SE_GROUP_INTEGRITY */
            },
        };
        let ok = SetTokenInformation(
            token,
            TokenIntegrityLevel,
            (&label as *const TOKEN_MANDATORY_LABEL).cast(),
            (size_of::<TOKEN_MANDATORY_LABEL>() as u32) + GetLengthSid(sid),
        );
        let e = io::Error::last_os_error();
        LocalFree(sid);
        CloseHandle(token);
        if ok == 0 {
            return Err(e.into());
        }
    }
    Ok(())
}
pub fn helper(args: &[String]) -> Result<()> {
    ensure!(args.len() == 3, "Invalid renderer arguments");
    let path = dir()?.join("engine").join("verso-renderer.exe");
    let profile = Path::new(&args[1]);
    lower_integrity().context("Unable to apply low integrity")?;
    let mut cmd = Command::new(&path);
    cmd.current_dir(path.parent().unwrap())
        .arg("--multiprocess")
        .arg(format!("--config-dir={}", profile.display()))
        .arg(format!(
            "--host-file={}",
            dir()?.join("block.hosts").display()
        ))
        .arg("--window-size=1180x800")
        .arg(&args[2]);
    let status = cmd.status().context("Start Servo")?;
    if !status.success() {
        bail!("Servo exited with {status}")
    }
    Ok(())
}
pub fn launch(profile: &Path, url: &str) -> Result<Child> {
    let runtime = dir()?;
    ensure!(
        runtime.join("engine/verso-renderer.exe").is_file(),
        "Missing engine/verso-renderer.exe. Run the packaging script."
    );
    let data = profile.join("renderer");
    fs::create_dir_all(data.join("temp"))?;
    let system = PathBuf::from(env::var_os("SystemRoot").context("Missing SystemRoot")?);
    let status = Command::new(system.join("System32/icacls.exe"))
        .creation_flags(HIDDEN)
        .arg(&data)
        .args(["/setintegritylevel", "(OI)(CI)L", "/Q"])
        .output()?;
    ensure!(
        status.status.success(),
        "Could not label the renderer profile Low integrity"
    );
    let mut child = Command::new(env::current_exe()?);
    child
        .env_clear()
        .env("SystemRoot", &system)
        .env("WINDIR", &system)
        .env("PATH", system.join("System32"))
        .env("TEMP", data.join("temp"))
        .env("TMP", data.join("temp"))
        .env("APPDATA", &data)
        .env("LOCALAPPDATA", &data)
        .env("USERPROFILE", &data)
        .args(["renderer"])
        .arg(&data)
        .arg(url)
        .creation_flags(HIDDEN);
    Ok(child.spawn()?)
}
