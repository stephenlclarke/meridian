//! Native desktop journeys under a persistent authenticated X11 connection.
mod frames;
mod mcp;
mod receipt;
#[cfg(test)]
mod tests;
use crate::{Result, array, string};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    os::unix::{fs::DirBuilderExt, process::ExitStatusExt},
    path::{Component, Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;
const SAVE: &str = "commander.meridian";
const COMMANDER: &str = "Meridian | DOCKED | COMMANDER | H / ? Help";
const MULE: &str = "Meridian INTERNAL MULE VALIDATION / NO SAVE | FLIGHT | PAUSED | H / ? Help";
fn require(ok: bool, reason: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(reason.to_owned().into())
    }
}
fn digest(path: &Path) -> Result<String> {
    Ok(crate::fleet::sha(&fs::read(path)?))
}
fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn status(s: ExitStatus) -> i32 {
    s.code().unwrap_or_else(|| -s.signal().unwrap_or(1))
}
fn command(args: &[&str]) -> Result<Vec<u8>> {
    let mut out = tempfile::tempfile()?;
    let err = tempfile::tempfile()?;
    let mut child = Process(
        Command::new(args[0])
            .args(&args[1..])
            .stdout(out.try_clone()?)
            .stderr(err.try_clone()?)
            .spawn()?,
    );
    let s = child.0.wait_timeout(secs(10))?.ok_or("command timeout")?;
    out.rewind()?;
    let mut bytes = vec![];
    out.read_to_end(&mut bytes)?;
    if s.code() == Some(1)
        && args.starts_with(&["xdotool", "search"])
        && bytes.is_empty()
        && err.metadata()?.len() == 0
    {
        return Ok(bytes);
    }
    require(s.success(), &format!("command failed: {args:?}"))?;
    Ok(bytes)
}
fn text(args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(command(args)?)?.trim().into())
}
fn press(key: &str) -> Result<()> {
    command(&["xdotool", "key", "--delay", "120", key])?;
    Ok(())
}
fn until<T>(
    child: &mut Child,
    mut probe: impl FnMut(&mut Child) -> Result<Option<T>>,
) -> Result<T> {
    let start = Instant::now();
    while start.elapsed() < secs(40) {
        require(child.try_wait()?.is_none(), "desktop exited early")?;
        if let Some(v) = probe(child)? {
            return Ok(v);
        }
        thread::sleep(Duration::from_millis(150));
    }
    Err("desktop readiness timeout".into())
}
fn focus(app: &mut Child) -> Result<String> {
    let win = until(app, |c| {
        let id = text(&[
            "xdotool",
            "search",
            "--onlyvisible",
            "--pid",
            &c.id().to_string(),
        ])?;
        require(
            id.bytes().all(|n| n.is_ascii_digit()),
            "expected one visible window",
        )?;
        Ok((!id.is_empty()).then_some(id))
    })?;
    command(&["xdotool", "windowfocus", "--sync", &win])?;
    require(text(&["xdotool", "getwindowfocus"])? == win, "window focus")?;
    Ok(win)
}
fn title(win: &str) -> Result<String> {
    text(&["xdotool", "getwindowname", win])
}
fn key_title(app: &mut Child, win: &str, suffix: &str) -> Result<()> {
    press("Escape")?;
    until(app, |_| Ok(title(win)?.ends_with(suffix).then_some(())))
}
type Stream = Receiver<Vec<u8>>;
fn reader(mut stream: impl Read + Send + 'static) -> Stream {
    let (tx, rx) = mpsc::sync_channel(4);
    thread::spawn(move || {
        let mut buf = [0; 65536];
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    rx
}
fn record(stream: &Stream, max: usize, timeout: Duration) -> Result<Vec<u8>> {
    let start = Instant::now();
    let mut buf = vec![];
    loop {
        let remaining = timeout
            .checked_sub(start.elapsed())
            .ok_or("response timeout")?;
        let chunk = stream.recv_timeout(remaining)?;
        require(chunk.len() <= max - buf.len(), "oversized response")?;
        buf.extend(chunk);
        if buf.contains(&b'\n') {
            require(buf.ends_with(b"\n"), "trailing bytes")?;
            return Ok(buf);
        }
        require(buf.len() < max, "unterminated response")?;
    }
}
fn workspace(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut path = root.to_owned();
    for component in Path::new(relative).components() {
        let Component::Normal(c) = component else {
            return Err("invalid workspace path".into());
        };
        path.push(c);
        require(!path.is_symlink(), "redirected coverage path")?;
    }
    Ok(path)
}
fn session(mut cmd: Command, mut log: File, check: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut client = Process(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log.try_clone()?)
            .spawn()?,
    );
    let result = (|| -> Result<()> {
        client
            .0
            .stdin
            .as_mut()
            .ok_or("no input")?
            .write_all(b"getdisplaygeometry\n")?;
        let line = record(
            &reader(client.0.stdout.take().ok_or("no output")?),
            128,
            secs(10),
        )?;
        require(
            regex::bytes::Regex::new(r"^[1-9][0-9]* [1-9][0-9]*\n$")?.is_match(&line)
                && client.0.try_wait()?.is_none(),
            "X11 display not live",
        )?;
        write!(
            log,
            "Authenticated X11 display geometry: {}",
            std::str::from_utf8(&line)?
        )?;
        check()?;
        require(client.0.try_wait()?.is_none(), "lost X11 client")
    })();
    if let Err(e) = &result {
        writeln!(log, "Native coverage failed: {e}")?
    } else {
        writeln!(log, "Native coverage exit status: 0")?
    }
    result
}
pub fn run() -> Result<()> {
    let root = crate::root().canonicalize()?;
    let bin = workspace(&root, "target/debug/meridian-desktop")?;
    let observer = workspace(&root, "target/debug/examples/inspect_commander")?;
    require(
        bin.is_file() && observer.is_file(),
        "missing instrumented binaries",
    )?;
    let out = workspace(&root, "coverage/native")?;
    fs::create_dir_all(root.join("coverage"))?;
    let mut cmd = Command::new("xdotool");
    cmd.arg("-");
    session(
        cmd,
        File::create_new(workspace(&root, "coverage/x11-client.log")?)?,
        || {
            fs::create_dir(&out)?;
            let sha = digest(&bin)?;
            let commit = text(&[
                "git",
                "-C",
                root.to_str().ok_or("path")?,
                "rev-parse",
                "HEAD",
            ])?;
            for mule in [false, true] {
                receipt::journey(&bin, &observer, &out, &sha, &commit, mule)?;
            }
            mcp::run(&bin, &out)
        },
    )
}
fn private(path: &Path) -> Result<()> {
    fs::DirBuilder::new().mode(0o700).create(path)?;
    Ok(())
}
fn desktop(bin: &Path, out: &Path, tmp: &Path, prefix: &str) -> Result<Command> {
    let runtime = tmp.join("runtime");
    if !runtime.exists() {
        private(&runtime)?;
    }
    let mut cmd = Command::new(bin);
    cmd.env_remove("WAYLAND_DISPLAY")
        .env("XDG_RUNTIME_DIR", runtime)
        .env(
            "LLVM_PROFILE_FILE",
            out.join(format!("{prefix}-%p.profraw")),
        );
    Ok(cmd)
}
fn profile(out: &Path, id: u32, prefix: &str) -> Result<String> {
    let name = format!("{prefix}-{id}.profraw");
    let p = workspace(out, &name)?;
    require(
        p.is_file() && p.metadata()?.len() > 0,
        "missing native LLVM profile",
    )?;
    Ok(name)
}
