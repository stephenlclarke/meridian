//! Run the actual HTTP server and CLI as separate processes under LLVM coverage.
use super::*;
use crate::vectors::{Point, point};
use std::{collections::BTreeMap, io::Read, net::TcpStream, process::Child};
const REFERENCE: &str = "9cea25ae44ef5488d27cec4dbeff520970378798cd696757c484990b2ac7c01c";
const AUTHORED: &str = "8086a4ff181d434a0d2677d2a6031b8b5c43a729e61fad972422d7cfa8923230";
const EDITED: &str = "43816208ccf98761ea594e0f7fed045583ec0cdd5dee4bc1851d1346b79b7310";

#[test]
fn studio_process() -> Result<()> {
    let Some(args) = env::var_os("MERIDIAN_STUDIO_CHILD_ARGS") else {
        return Ok(());
    };
    run(&serde_json::from_str::<Vec<String>>(
        &args.to_string_lossy(),
    )?)
}
fn process(dir: &Path, validator: &Path, extra: &[&str]) -> Result<Command> {
    let mut cmd = Command::new(env::current_exe()?);
    let mut opts = vec![
        "--validator",
        validator.to_str().ok_or("validator")?,
        "--no-browser",
    ];
    opts.extend_from_slice(extra);
    cmd.current_dir(dir)
        .env("MERIDIAN_STUDIO_CHILD_ARGS", serde_json::to_string(&opts)?)
        .env("MERIDIAN_XTASK_ROOT", root().canonicalize()?)
        .args(["--exact", "studio::smoke::studio_process", "--nocapture"])
        .stdout(Stdio::piped());
    Ok(cmd)
}
struct Server(Child, String);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Server {
    fn start(mut c: Command) -> Result<Self> {
        let mut s = Self(c.spawn()?, String::new());
        for line in std::io::BufReader::new(s.0.stdout.as_mut().ok_or("stdout")?).lines() {
            if let Some((_, addr)) = line?.split_once("http://127.0.0.1:") {
                s.1 = format!("127.0.0.1:{}", addr.trim_end_matches('/').parse::<u16>()?);
                return Ok(s);
            }
        }
        Err("Studio did not start".into())
    }
    fn call(
        &self,
        path: &str,
        input: Option<&Value>,
        expected: u16,
        other: &str,
    ) -> Result<Vec<u8>> {
        let mut s = TcpStream::connect(&self.1)?;
        s.set_read_timeout(Some(Duration::from_secs(180)))?;
        let host = if other == "host" {
            "invalid.local"
        } else {
            &self.1
        };
        let origin = if other == "origin" {
            "https://invalid.local".into()
        } else {
            format!("http://{}", self.1)
        };
        let method = if input.is_some() { "POST" } else { "GET" };
        let body = match input {
            None => vec![],
            Some(v) if path == "/api/quit" => encode(v)?,
            Some(v) => encode(&json!({"definition":v}))?,
        };
        write!(
            s,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )?;
        s.write_all(&body)?;
        let mut data = Vec::new();
        s.read_to_end(&mut data)?;
        let offset = data
            .windows(4)
            .position(|b| b == b"\r\n\r\n")
            .ok_or("response")?
            + 4;
        let h = std::str::from_utf8(&data[..offset])?;
        assert!(
            h.starts_with(&format!("HTTP/1.1 {expected} ")),
            "{path} {h}"
        );
        assert!(h.contains("X-Content-Type-Options: nosniff")&&h.contains("Content-Security-Policy: default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"));
        assert_eq!(
            h.contains("Content-Disposition: attachment; filename=\"ship.hull.json\""),
            expected == 200 && path == "/api/export"
        );
        let mime = match path {
            "/" | "/index.html" if expected == 200 => "text/html; charset=utf-8",
            "/style.css" => "text/css; charset=utf-8",
            "/app.js" | "/viewer.js" | "/geometry.js" => "text/javascript; charset=utf-8",
            _ => "application/json",
        };
        assert!(h.contains(&format!("Content-Type: {mime}\r\n")));
        let body = data.split_off(offset);
        if expected != 200 {
            let v = parse(&body)?;
            assert!(
                !string(&v["error"])?.is_empty()
                    && v.get("package").is_none()
                    && v.get("schema").is_none()
            );
        }
        Ok(body)
    }
    fn build(&self, v: &Value) -> Result<Value> {
        let result = parse(&self.call("/api/build", Some(v), 200, "")?)?;
        assert_eq!(result.as_object().ok_or("object")?.len(), 2);
        check(&result["package"], &result["report"])?;
        for k in ["vertices", "triangles"] {
            assert!(!array(&result["report"]["envelope"][k])?.is_empty())
        }
        Ok(result)
    }
    fn export(&self, v: &Value, pin: &str) -> Result<Vec<u8>> {
        let bytes = self.call("/api/export", Some(v), 200, "")?;
        assert_eq!(fleet::sha(&bytes), pin);
        Ok(bytes)
    }
    fn finish(mut self) -> Result<()> {
        self.call("/api/quit", Some(&json!({})), 200, "")?;
        assert!(self.0.wait()?.success());
        Ok(())
    }
}
fn check(v: &Value, r: &Value) -> Result<()> {
    assert_eq!(r["valid"], true);
    assert_eq!(r["diagnostics"], json!([]));
    assert_eq!(
        r["clearances"],
        Value::Array(
            array(&v["clearances"])?
                .iter()
                .map(|a| json!({"name":a["name"],"passed":true}))
                .collect()
        )
    );
    let mut groups: BTreeMap<usize, Vec<Point>> = BTreeMap::new();
    let scale = num(&v["metresPerUnit"])?;
    for domain in ["detail", "native"] {
        let mesh = &v[domain];
        let vertices = array(&mesh["vertices"])?;
        let ids = array(&mesh["groups"])?;
        assert_eq!(vertices.len(), ids.len());
        for (p, id) in vertices.iter().zip(ids) {
            groups
                .entry(index(id)?)
                .or_default()
                .push(point(p)?.map(|x| x * scale));
        }
    }
    let actual = array(&r["supportGroups"])?;
    assert_eq!(groups.len(), actual.len());
    for ((id, mut expected), g) in groups.into_iter().zip(actual) {
        assert_eq!(id, index(&g["id"])?);
        assert_eq!(num(&v["roundingMetres"])?, num(&g["roundingMetres"])?);
        let mut observed = array(&g["points"])?
            .iter()
            .map(point)
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(observed.len(), expected.len());
        for points in [&mut observed, &mut expected] {
            points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        }
        for (a, b) in observed
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
        {
            assert!((a - b).abs() <= 1e-13f64.max(1e-14 * a.abs().max(b.abs())));
        }
    }
    Ok(())
}
fn direct(val: &Path, data: &[u8], r: &Value) -> Result<()> {
    let dir = tempdir()?;
    fs::write(dir.path().join("ship"), data)?;
    assert!(
        Command::new(val)
            .current_dir(dir.path())
            .args(["validate", "ship", "--report", "report"])
            .status()?
            .success()
    );
    let report = parse(&fs::read(dir.path().join("report"))?)?;
    check(&parse(data)?, &report)?;
    for (k, v) in report.as_object().ok_or("report")? {
        assert_eq!(&r[k], v);
    }
    Ok(())
}
fn sample() -> Result<Value> {
    parse(include_bytes!("twin-tetra.json"))
}
#[test]
fn exact_reference() -> Result<()> {
    let v = definition::example()?;
    assert_eq!(fleet::sha(&encode(&v)?), REFERENCE);
    assert_eq!(v["engineering"]["massKg"], 101208);
    assert_eq!(array(&v["clearances"])?.len(), 4);
    assert!(string(&v["provenance"]["license"])?.contains("MIT License"));
    let mut bytes = Vec::new();
    let mut groups = Vec::new();
    for (k, count) in [("detail", 3484), ("native", 512)] {
        assert_eq!(array(&v[k]["triangles"])?.len(), count);
        for p in array(&v[k]["vertices"])? {
            for x in point(p)? {
                bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
        for g in array(&v[k]["groups"])? {
            groups.push(u8::try_from(index(g)?)?);
        }
    }
    for k in ["faceTextures", "faceMaterials"] {
        assert_eq!(array(&v[k])?.len(), 3484);
    }
    let base = root().join("assets/fleet/sh023");
    assert_eq!(bytes, &fs::read(base.join("source.vertices"))?[16..]);
    assert_eq!(groups, fs::read(base.join("source-piece-membership.bin"))?);
    groups.sort_unstable();
    groups.dedup();
    assert_eq!(groups.len(), 69);
    Ok(())
}

#[test]
fn http_build_export_and_validator() -> Result<()> {
    let val = if let Some(p) = env::var_os("MERIDIAN_STUDIO_VALIDATOR") {
        PathBuf::from(p)
    } else {
        let p = root().join(format!(
            "target/debug/meridian-hull-tool{}",
            env::consts::EXE_SUFFIX
        ));
        if !p.is_file() {
            assert!(
                Command::new("cargo")
                    .current_dir(root())
                    .args(["build", "--locked", "-p", "meridian-hull-tool"])
                    .env_remove("CARGO_TARGET_DIR")
                    .status()?
                    .success()
            );
        }
        p
    }
    .canonicalize()?;
    let folder = tempdir()?;
    let dir = folder.path();
    let s = Server::start(process(dir, &val, &[])?)?;
    for name in [
        "",
        "index.html",
        "app.js",
        "geometry.js",
        "viewer.js",
        "style.css",
    ] {
        let body = s.call(&format!("/{name}"), None, 200, "")?;
        assert_eq!(
            body,
            fs::read(
                root()
                    .join("tools/hull_studio/web")
                    .join(if name.is_empty() { "index.html" } else { name })
            )?
        );
    }
    s.call("/geometry.test.mjs", None, 404, "")?;
    let original = definition::example()?;
    let data = encode(&original)?;
    assert_eq!(s.call("/api/example", None, 200, "")?, data);
    let build = s.build(&original)?;
    assert_eq!(build["package"], original);
    assert!(num(&build["report"]["fit"]["maxMetres"])? <= 1.133);
    assert_eq!(s.export(&original, REFERENCE)?, data);
    direct(&val, &data, &build["report"])?;
    assert_eq!(s.call("/api/example", None, 200, "")?, data);
    s.call("/api/example", None, 403, "host")?;
    s.call("/api/build", Some(&original), 403, "origin")?;
    s.finish()?;
    let a = sample()?;
    fs::write(dir.join("authored"), encode(&a)?)?;
    let s = Server::start(process(dir, &val, &["--definition", "authored"])?)?;
    let example = || -> Result<Value> { parse(&s.call("/api/example", None, 200, "")?) };
    assert_eq!(example()?, a);
    let first = s.build(&a)?;
    let mut v = first["package"].clone();
    assert_eq!(v["detail"]["groups"], json!([0, 0, 0, 0, 1, 1, 1, 1]));
    assert_eq!(v["native"]["groups"], json!([2, 2, 2, 2, 3, 3, 3, 3]));
    let data = s.export(&a, AUTHORED)?;
    assert_eq!(parse(&data)?, v);
    assert_eq!(s.export(&a, AUTHORED)?, data);
    let cli = |name: &str, path: &str| -> Result<bool> {
        Ok(
            process(dir, &val, &["--definition", name, "--export", path])?
                .output()?
                .status
                .success(),
        )
    };
    assert!(cli("authored", "result")?);
    assert_eq!(fs::read(dir.join("result"))?, data);
    assert!(!cli("authored", "../outside")?);
    v["metresPerUnit"] = 2.into();
    for k in ["detail", "native"] {
        for p in &mut v[k]["vertices"].as_array_mut().ok_or("points")?[..4] {
            p[0] = (num(&p[0])? - 0.5).into();
        }
        v[k]["groups"] = json!([17, 17, 17, 17, 41, 41, 41, 41]);
    }
    let second = s.build(&v)?;
    assert_eq!(second["package"], v);
    assert_ne!(
        first["report"]["supportGroups"],
        second["report"]["supportGroups"]
    );
    let edited = s.export(&v, EDITED)?;
    assert_eq!(parse(&edited)?, v);
    direct(&val, &edited, &second["report"])?;
    assert_eq!(s.build(&v)?, second);
    let mut bad = v.clone();
    bad["clearances"][0]["start"] = json!([-12, 0, 0]);
    bad["clearances"][0]["end"] = json!([12, 0, 0]);
    for path in ["/api/build", "/api/export"] {
        let failure = parse(&s.call(path, Some(&bad), 422, "")?)?;
        let r = &failure["report"];
        assert_eq!(r["valid"], false);
        assert_eq!(
            r["clearances"],
            json!([{"name":"Central gap","passed":false}])
        );
        assert!(!array(&r["diagnostics"])?.is_empty());
    }
    assert_eq!(s.export(&v, EDITED)?, edited);
    assert_eq!(example()?, a);
    fs::write(dir.join("invalid"), encode(&bad)?)?;
    assert!(!cli("invalid", "denied")?);
    assert!(!dir.join("denied").exists());
    assert!(!cli("invalid", "result")?);
    assert_eq!(fs::read(dir.join("result"))?, data);
    s.finish()
}

#[cfg(unix)]
#[test]
fn pinned_directory_and_refusal() -> Result<()> {
    let t = tempdir()?;
    let base = t.path().canonicalize()?;
    let d = base.join("d");
    fs::create_dir(&d)?;
    let path = d.join("ship");
    fs::write(&path, "before")?;
    let link = base.join("link");
    std::os::unix::fs::symlink(&d, &link)?;
    let file = base.join("file");
    std::os::unix::fs::symlink(&path, &file)?;
    for p in [
        link.join("ship"),
        file,
        d.clone(),
        d.join("../ship"),
        base.join("missing/ship"),
    ] {
        assert!(export(&p, b"wrong").is_err());
    }
    assert!(export_with(&path, b"wrong", || Err("injected refusal".into())).is_err());
    assert_eq!(fs::read(&path)?, b"before");
    assert_eq!(fs::read_dir(&d)?.count(), 1);
    let moved = base.join("moved");
    export_with(&path, b"saved", || {
        fs::rename(&d, &moved)?;
        fs::create_dir(&d)?;
        Ok(())
    })?;
    assert_eq!(fs::read(moved.join("ship"))?, b"saved");
    assert!(!path.exists());
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&d, fs::Permissions::from_mode(0o300))?;
    let result = export(&path, b"new");
    fs::set_permissions(&d, fs::Permissions::from_mode(0o700))?;
    result?;
    assert_eq!(fs::read(path)?, b"new");
    #[cfg(target_os = "macos")]
    {
        let tmp = tempfile::tempdir_in("/private/tmp")?;
        export(
            &Path::new("/tmp")
                .join(tmp.path().strip_prefix("/private/tmp")?)
                .join("out"),
            b"ok",
        )?;
        assert_eq!(fs::read(tmp.path().join("out"))?, b"ok");
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn showroom_keeps_private_workspace_until_exit() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir()?;
    let exe = temp.path().join("game");
    let mut app = Studio {
        validator: exe.clone(),
        sample: Value::Null,
        reference: Value::Null,
        game: None,
        running: Arc::default(),
    };
    let v = json!({"id":"CONFIG-ONLY"});
    assert!(app.showroom(&v).is_err());
    app.game = Some(exe.clone());
    assert!(app.showroom(&v).is_err());
    let script = |body: &str| -> Result<()> {
        fs::write(&exe, format!("#!/bin/sh\nset -eu\n{body}\n"))?;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
        Ok(())
    };
    script("echo 'Graphics adapter unavailable';exit 1")?;
    assert!(
        app.showroom(&v)
            .is_err_and(|e| e.to_string().contains("Graphics adapter"))
    );
    script(
        r#"test "$1" = --save-dir
test "$3" = --inspect-hull-package
test "$5" = --open-authored-showroom
printf '%s\n' "$2" "$4" > "$(dirname "$0")/paths"
echo MERIDIAN_HULL_STUDIO_READY
for i in $(seq 1 200);do test ! -e done || exit 0;sleep 0.02;done"#,
    )?;
    app.showroom(&v)?;
    let paths = fs::read_to_string(temp.path().join("paths"))?;
    let mut lines = paths.lines().map(Path::new);
    let profile = lines.next().ok_or("profile")?;
    let authored = lines.next().ok_or("authored")?;
    assert_eq!(profile.parent(), authored.parent());
    assert_eq!(fs::read_dir(profile)?.count(), 0);
    assert_eq!(parse(&fs::read(authored)?)?, v);
    assert!(app.showroom(&v).is_err());
    let folder = profile.parent().ok_or("workspace")?;
    fs::write(folder.join("done"), "")?;
    let _guard = app.running.lock().map_err(|_| "inspector")?;
    assert!(!folder.exists());
    Ok(())
}
#[test]
fn invalid_or_external_source() -> Result<()> {
    let tmp = tempdir()?;
    let inside = tmp.path().join("dir");
    fs::create_dir(&inside)?;
    let mut v = sample()?;
    v["detail"]["triangles"][0][2] = (-1).into();
    assert!(prepare(v.clone()).is_err());
    fs::write(tmp.path().join("mesh"), encode(&v["native"])?)?;
    v["detail"] = json!({"file":"../mesh"});
    let f = inside.join("config");
    fs::write(&f, encode(&v)?)?;
    assert!(definition::local(&f).is_err());
    let mut v = sample()?;
    v["schema"] = 2.into();
    let mut cmd = process(
        &inside,
        &env::current_exe()?,
        &["--definition", "archive", "--export", "result"],
    )?;
    fs::write(inside.join("archive"), encode(&v)?)?;
    assert!(!cmd.output()?.status.success());
    assert!(!inside.join("result").exists());
    Ok(())
}
