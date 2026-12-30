use super::*;
use std::{net::Ipv4Addr, os::unix::fs::FileExt};
const VERSION: &[u8] = b"meridian-admission-v8";
pub(super) fn rules(config: &str) -> Result<String> {
    let mut blocked = "out @host,out @peers,out 100.64.0.0/10,out 169.254.0.0/16".to_owned();
    let mut ips = std::collections::BTreeSet::new();
    for line in config.lines() {
        let mut a = line.split_whitespace();
        if a.next() == Some("inet") {
            ips.insert(a.next().ok_or("missing inet")?.parse::<Ipv4Addr>()?);
        }
    }
    for addr in ips {
        blocked.push_str(&format!(",out {addr}/32"))
    }
    Ok(blocked)
}
pub(super) fn privilege(uid: u32, mode: u32) -> bool {
    uid == 0 && mode & 0o4000 != 0 && mode & 0o111 != 0
}
pub(super) fn network() -> Result<String> {
    let softnet = env::split_paths(PATH)
        .map(|p| p.join("softnet"))
        .find(|p| p.is_file())
        .ok_or("missing Softnet")?
        .metadata()?;
    if !privilege(softnet.uid(), softnet.mode()) {
        return Err("require root-owned setuid Softnet".into());
    }
    rules(&String::from_utf8(execute(
        Command::new("/sbin/ifconfig").arg("-a"),
        None,
        15,
    )?)?)
}
pub(super) fn assigned(row: &Value, id: u64) -> Result<bool> {
    if row["runner_id"] == id {
        return Ok(true);
    }
    if (!row["runner_id"].is_null() && row["runner_id"] != 0) || row["status"] == "completed" {
        return Err("incorrect runner assignment".into());
    }
    Ok(false)
}
impl Host {
    pub(super) fn connect(&self, name: &str, vm: &mut Managed, j: &Job) -> Result<Managed> {
        let start = Instant::now();
        while start.elapsed() < seconds(180) {
            self.active()?;
            if vm.0.try_wait()?.is_some() {
                return Err("Tart stopped during boot".into());
            }
            let out = tempfile::tempfile()?;
            let mut worker = Managed(
                Command::new(&self.tart)
                    .args([
                        "exec",
                        "-i",
                        name,
                        "/opt/meridian-ci/bin/run-job",
                        &j.run.to_string(),
                        &j.attempt.to_string(),
                        &j.sha,
                        &j.event,
                        j.kind,
                    ])
                    .stdin(Stdio::piped())
                    .stdout(out.try_clone()?)
                    .spawn()?,
            );
            while start.elapsed() < seconds(180) && worker.0.try_wait()?.is_none() {
                let mut buf = [0; 128];
                let n = out.read_at(&mut buf, 0)?;
                if let Some(i) = buf[..n].iter().position(|&b| b == b'\n') {
                    if &buf[..i] != VERSION {
                        return Err("reprovision guest before registration".into());
                    }
                    return Ok(worker);
                }
                self.pause(1)?;
            }
            drop(worker);
            self.pause(3)?;
        }
        Err("guest boot timeout".into())
    }
    fn wait(&self, worker: &mut Managed, j: &Job, runner: u64) -> Result<()> {
        let path = format!("actions/jobs/{}", j.number);
        let start = Instant::now();
        loop {
            self.active()?;
            if start.elapsed() >= seconds(180) {
                return Err("assignment timeout".into());
            }
            if let Ok(row) = self.api(&path, "", None)
                && assigned(&row, runner)?
            {
                break;
            }
            if worker.0.try_wait()?.is_some() {
                return Err("runner exited before assignment".into());
            }
            self.pause(10)?;
        }
        let start = Instant::now();
        while start.elapsed() < seconds(10800) {
            self.active()?;
            let status = if let Some(status) = worker.0.wait_timeout(seconds(15))? {
                status
            } else if self
                .api(&path, "", None)
                .is_ok_and(|row| row["status"] == "completed")
            {
                let Some(status) = worker.0.wait_timeout(seconds(30))? else {
                    eprintln!("Job complete, removing unresponsive worker");
                    return Ok(());
                };
                status
            } else {
                continue;
            };
            if status.success() {
                return Ok(());
            }
            return Err("runner failed".into());
        }
        Err("three-hour job timeout".into())
    }
    pub(super) fn boot(&self, j: &Job, name: &str, rules: &str) -> Result<()> {
        execute(
            Command::new(&self.tart).args(["clone", BASE, name]),
            None,
            90,
        )?;
        let mut vm = Managed(
            Command::new(&self.tart)
                .args([
                    "run",
                    "--no-graphics",
                    "--no-audio",
                    "--no-usb-accessories",
                    "--no-clipboard",
                    "--net-softnet",
                    &format!("--net-softnet-block={rules}"),
                    name,
                ])
                .stdin(Stdio::null())
                .env("PATH", PATH)
                .spawn()?,
        );
        let mut worker = self.connect(name, &mut vm, j)?;
        verify(self, j)?;
        let config = self.api(
            "actions/runners/generate-jitconfig",
            "POST",
            Some(
                json!({"name":name,"runner_group_id":1,"labels":j.labels(),"work_folder":"_work"}),
            ),
        )?;
        let runner = admission::id(&config["runner"]["id"])?;
        self.active()?;
        let secret = string(&config["encoded_jit_config"])?;
        if secret.is_empty() || secret.contains(['\n', '\r']) {
            return Err("invalid registration".into());
        }
        writeln!(
            worker.0.stdin.take().ok_or("no guest connection")?,
            "{secret}"
        )?;
        eprintln!("Registered {name} for {}", j.number);
        self.wait(&mut worker, j, runner)
    }
}
