//! Host-only supervisor. A single guest accepts one pre-authorised GitHub job.
mod admission;
mod guest;
#[cfg(test)]
mod tests;
use crate::{Result, array, string};
use admission::{Job, queued, verify};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{Read, Seek, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

const PATH: &str = "/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin";
const SIGNATURE: &str = r#"=anchor apple generic and identifier "com.github.cirruslabs.tart" and certificate leaf[subject.OU] = "9M2P8L4D89""#;
const BASE: &str = "meridian-ci-development-base";
struct Host {
    tart: PathBuf,
    gh: PathBuf,
    state: PathBuf,
    stop: Arc<AtomicBool>,
}
struct Managed(Child);
impl Drop for Managed {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}
// A private unlinked file lets paginated responses exceed the pipe buffer.
fn execute(cmd: &mut Command, input: Option<&Value>, timeout: u64) -> Result<Vec<u8>> {
    let mut out = tempfile::tempfile()?;
    let mut child = Managed(
        cmd.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(out.try_clone()?)
        .spawn()?,
    );
    if let Some(mut pipe) = child.0.stdin.take() {
        serde_json::to_writer(&mut pipe, &input)?;
    }
    if !child
        .0
        .wait_timeout(seconds(timeout))?
        .is_some_and(|s| s.success())
    {
        return Err(format!("{:?} failed or timed out", cmd.get_program()).into());
    }
    out.rewind()?;
    let mut bytes = vec![];
    out.read_to_end(&mut bytes)?;
    Ok(bytes)
}
impl Host {
    fn api(&self, path: &str, method: &str, body: Option<Value>) -> Result<Value> {
        let mut cmd = Command::new(&self.gh);
        cmd.args(["api", &format!("repos/stephenlclarke/meridian/{path}")]);
        match method {
            "POST" => {
                cmd.args(["--method", "POST", "--input", "-"]);
            }
            "DELETE" => {
                cmd.args(["--method", "DELETE"]);
            }
            "pages" => {
                cmd.args(["--paginate", "--slurp"]);
            }
            _ => {}
        }
        let bytes = execute(&mut cmd, body.as_ref(), 30)?;
        if method == "DELETE" {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_slice(&bytes)?)
        }
    }
    fn cleanup(&self) -> Result<()> {
        if !self.state.try_exists()? {
            return Ok(());
        }
        let v: Value = serde_json::from_slice(&fs::read(&self.state)?)?;
        let name = string(&v["vm"])?;
        if !regex::Regex::new("^meridian-job-[0-9]+-[0-9]+-[0-9a-f]{8}$")?.is_match(name) {
            return Err("unowned VM".into());
        }
        for (op, t) in [("stop", 40), ("delete", 30)] {
            let _ = execute(
                Command::new(&self.tart)
                    .args([op, name])
                    .stderr(Stdio::null()),
                None,
                t,
            );
        }
        let list: Value = serde_json::from_slice(&execute(
            Command::new(&self.tart).args(["list", "--source", "local", "--format", "json"]),
            None,
            30,
        )?)?;
        for row in array(&list)? {
            if string(&row["Name"])? == name {
                return Err("disposable VM remains".into());
            }
        }
        let registrations = || -> Result<Vec<u64>> {
            let v = self.api(&format!("actions/runners?name={name}"), "", None)?;
            let mut ids = vec![];
            for r in array(&v["runners"])? {
                if string(&r["name"])? == name {
                    ids.push(admission::id(&r["id"])?)
                }
            }
            Ok(ids)
        };
        for id in registrations()? {
            let _ = self.api(&format!("actions/runners/{id}"), "DELETE", None);
        }
        if !registrations()?.is_empty() {
            return Err("runner remains registered".into());
        }
        fs::remove_file(&self.state)?;
        eprintln!("Removed {name}");
        Ok(())
    }
    fn active(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("service stopped".into());
        }
        Ok(())
    }
    fn pause(&self, n: u64) -> Result<()> {
        for _ in 0..n {
            self.active()?;
            thread::sleep(seconds(1));
        }
        self.active()
    }
    fn work(&self, job: Job) -> Result<()> {
        verify(self, &job)?;
        let rules = guest::network()?;
        let mut nonce = [0; 4];
        File::open("/dev/urandom")?.read_exact(&mut nonce)?;
        let name = format!(
            "meridian-job-{}-{}-{:08x}",
            job.run,
            job.attempt,
            u32::from_be_bytes(nonce)
        );
        let mut record =
            tempfile::NamedTempFile::new_in(self.state.parent().ok_or("missing directory")?)?;
        serde_json::to_writer(&mut record, &json!({"vm":name}))?;
        record.as_file().sync_all()?;
        record.persist_noclobber(&self.state)?;
        let result = self.boot(&job, &name, &rules);
        self.cleanup()?;
        result
    }
}
pub fn run(args: &[String]) -> Result<()> {
    let tart = PathBuf::from(env::var_os("HOME").ok_or("missing home")?)
        .join("Library/Application Support/MeridianCI/tools/tart.app/Contents/MacOS/tart");
    let mut dir = None;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter.next().ok_or("missing option value")?;
        match flag.as_str() {
            "--tart" if Path::new(value) == tart => {}
            "--state-dir" => dir = Some(PathBuf::from(value)),
            _ => return Err("unknown option or unauthorised Tart path".into()),
        }
    }
    let dir = dir.ok_or("expected --state-dir")?;
    execute(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "-R", SIGNATURE])
            .arg(&tart),
        None,
        20,
    )?;
    if !dir.try_exists()? {
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
    }
    let attr = dir.symlink_metadata()?;
    if !attr.is_dir() || attr.mode() & 0o077 != 0 {
        return Err("private state directory required".into());
    }
    let lock = File::options()
        .create(true)
        .append(true)
        .open(dir.join("supervisor.lock"))?;
    lock.try_lock()?;
    let host = Host {
        state: dir.join("active.json"),
        gh: "/opt/homebrew/bin/gh".into(),
        tart,
        stop: Arc::default(),
    };
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        signal_hook::flag::register(sig, host.stop.clone())?;
    }
    while host.active().is_ok() {
        if let Err(e) = host
            .cleanup()
            .and_then(|_| queued(&host))
            .and_then(|job| job.map_or(Ok(()), |j| host.work(j)))
        {
            eprintln!("Meridian CI: {e}")
        }
        if host.pause(30).is_err() {
            break;
        }
    }
    Ok(())
}
