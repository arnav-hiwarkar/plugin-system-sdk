use std::{
    path::Path,
    process::{Child, Command, Stdio},
};

pub struct Active(pub Child);
impl Drop for Active {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn start(mode: &str) -> Result<Active, &'static str> {
    if !matches!(
        mode,
        "--kernel-worker"
            | "--kernel2-worker"
            | "--kernel3-worker"
            | "--kernel4-worker"
            | "--iris-worker"
            | "--relief-worker"
            | "--rgb-worker"
            | "--curve-worker"
    ) {
        return Err("Unknown worker mode.");
    }
    let path = std::env::current_exe().and_then(|path| path.canonicalize()).map_err(|_| "Cannot locate the author worker.")?;
    let mut command = confined(&path)?;
    command
        .arg(mode)
        .current_dir("/")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map(Active)
        .map_err(|_| "OS confinement unavailable. No worker started.")
}

#[cfg(target_os = "linux")]
fn confined(exe: &Path) -> Result<Command, &'static str> {
    let mut cmd = Command::new("/usr/bin/bwrap");
    cmd.args([
        "--die-with-parent",
        "--new-session",
        "--unshare-user",
        "--disable-userns",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-net",
        "--unshare-uts",
        "--cap-drop",
        "ALL",
        "--clearenv",
    ]);
    cmd.args(["--ro-bind", "/usr/lib", "/usr/lib", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64"]);
    cmd.arg("--ro-bind").arg(exe).args(["/worker", "--chdir", "/", "--remount-ro", "/", "--", "/worker"]);
    Ok(cmd)
}

#[cfg(target_os = "macos")]
fn confined(exe: &Path) -> Result<Command, &'static str> {
    let mut path = std::ffi::OsString::from("WORKER=");
    path.push(exe);
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.arg("-D").arg(path).args(["-p", include_str!("worker.sb")]).arg(exe);
    Ok(cmd)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn confined(_: &Path) -> Result<Command, &'static str> {
    Err("No supported worker sandbox for this system.")
}
