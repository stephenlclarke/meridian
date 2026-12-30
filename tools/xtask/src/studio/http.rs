use super::*;
use std::{
    io::{BufReader, Read},
    net::{TcpListener, TcpStream},
};
const LIMIT: usize = 64 * 1024 * 1024 + 32;
const JSON: &str = "application/json";
const ATTACHMENT: &str = "Content-Disposition: attachment; filename=\"ship.hull.json\"\r\n";

fn respond(s: &mut TcpStream, code: u16, mime: &str, bytes: &[u8], attachment: bool) -> Result<()> {
    let extra = if attachment { ATTACHMENT } else { "" };
    write!(
        s,
        "HTTP/1.1 {code} Response\r\nContent-Length: {}\r\nContent-Type: {mime}\r\n{extra}Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n\r\n",
        bytes.len()
    )?;
    s.write_all(bytes)?;
    Ok(())
}
fn reply(s: &mut TcpStream, code: u16, v: Value) -> Result<bool> {
    respond(s, code, JSON, &encode(&v)?, false)?;
    Ok(false)
}
fn error(s: &mut TcpStream, code: u16, msg: &str) -> Result<bool> {
    reply(s, code, json!({"error":msg}))
}

fn get(s: &mut TcpStream, app: &Studio, path: &str) -> Result<bool> {
    let js = "text/javascript; charset=utf-8";
    let (name, mime) = match path {
        "/api/example" => return reply(s, 200, app.sample.clone()),
        "/api/capabilities" => return reply(s, 200, json!({"showroom":app.game.is_some()})),
        "/" | "/index.html" => ("index.html", "text/html; charset=utf-8"),
        "/style.css" => ("style.css", "text/css; charset=utf-8"),
        "/app.js" | "/viewer.js" | "/geometry.js" => (&path[1..], js),
        _ => return error(s, 404, "Unknown resource"),
    };
    let base = super::package::data()
        .join("tools/hull_studio/web")
        .canonicalize()?;
    let file = base.join(name).canonicalize()?;
    if !file.starts_with(&base) {
        return error(s, 404, "Unknown resource");
    }
    respond(s, 200, mime, &fs::read(file)?, false)?;
    Ok(false)
}
fn post(s: &mut TcpStream, app: &Studio, path: &str, body: &[u8]) -> Result<bool> {
    let mut data = match parse(body) {
        Ok(x) => x,
        Err(e) => return error(s, 422, &e.to_string()),
    };
    if path == "/api/quit" {
        if data != json!({}) {
            return error(s, 422, "Expected an empty object");
        }
        reply(s, 200, json!({"closed":true}))?;
        return Ok(true);
    }
    if !matches!(path, "/api/export" | "/api/build" | "/api/showroom") {
        return error(s, 404, "Unknown operation");
    }
    if !data
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.contains_key("definition"))
    {
        return error(s, 422, "Expected a definition");
    }
    let v = match prepare(data["definition"].take()) {
        Ok(v) => v,
        Err(e) => return error(s, 422, &e.to_string()),
    };
    if path == "/api/export" && v["schema"] == 2 {
        return error(
            s,
            422,
            "Archived mesh inspection cannot be exported for flight",
        );
    }
    let (mut report, valid) = match app.validate(&v) {
        Ok(r) => r,
        Err(e) => return error(s, 503, &e.to_string()),
    };
    if path == "/api/build"
        && (valid
            || report["supportGroups"]
                .as_array()
                .is_some_and(|g| !g.is_empty()))
        && let Err(e) = surface::inspect(&v, &app.reference, &mut report)
    {
        report["viewWarning"] = e.to_string().into();
        report["supportPoints"] = Value::Array(
            array(&report["supportGroups"])?
                .iter()
                .flat_map(|g| g["points"].as_array().into_iter().flatten().cloned())
                .collect(),
        );
    }
    if !valid {
        return reply(
            s,
            422,
            json!({"error":"Hull validation failed","report":report}),
        );
    }
    match path {
        "/api/export" => {
            respond(s, 200, JSON, &encode(&v)?, true)?;
            Ok(false)
        }
        "/api/showroom" => match app.showroom(&v) {
            Ok(()) => reply(s, 200, json!({"opened":true})),
            Err(e) => error(s, 503, &e.to_string()),
        },
        _ => reply(s, 200, json!({"package":v,"report":report})),
    }
}
fn request(s: &mut TcpStream, app: &Studio, address: &str) -> Result<bool> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut stream = BufReader::new(s.try_clone()?);
    let mut raw = Vec::new();
    while !raw.ends_with(b"\r\n\r\n") {
        if raw.len() >= 16384
            || std::io::Read::by_ref(&mut stream)
                .take(16384 - raw.len() as u64)
                .read_until(b'\n', &mut raw)?
                == 0
        {
            return error(s, 400, "invalid headers");
        }
    }
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut req = httparse::Request::new(&mut headers);
    if !req.parse(&raw)?.is_complete() {
        return error(s, 400, "missing headers");
    }
    let header = |name: &str| -> Result<Option<&str>> {
        let mut all = req
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name));
        let v = all
            .next()
            .map(|h| std::str::from_utf8(h.value))
            .transpose()?;
        if all.next().is_some() {
            return Err("duplicate header".into());
        }
        Ok(v)
    };
    let path = req
        .path
        .ok_or("missing path")?
        .split('?')
        .next()
        .unwrap_or("");
    if header("host")? != Some(address)
        || header("origin")?.is_some_and(|o| o != format!("http://{address}"))
    {
        // Drain a bounded upload so a refused request still receives the 403.
        if let Some(n) = header("content-length")?
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n <= LIMIT)
        {
            std::io::copy(&mut stream.take(n as u64), &mut std::io::sink())?;
        }
        return error(s, 403, "Use the local Studio address");
    }
    match req.method {
        Some("GET") => get(s, app, path),
        Some("POST") => {
            if header("transfer-encoding")?.is_some() {
                return error(s, 400, "Unsupported encoding");
            }
            if !header("content-type")?.is_some_and(|v| v.split(';').next() == Some(JSON)) {
                return error(s, 415, "Send JSON");
            }
            let len = header("content-length")?
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or_default();
            if !(1..=LIMIT).contains(&len) {
                return error(s, 413, "invalid upload size");
            }
            let mut body = vec![0; len];
            stream.read_exact(&mut body)?;
            post(s, app, path, &body)
        }
        _ => error(s, 405, "Unsupported method"),
    }
}
pub(super) fn serve(app: &Studio, port: u16, browser: bool) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let addr = listener.local_addr()?.to_string();
    let url = format!("http://{addr}/");
    println!("Meridian Hull Studio is open at {url}");
    std::io::stdout().flush()?;
    if browser {
        let mut open = if cfg!(windows) {
            let mut c = Command::new("rundll32.exe");
            c.arg("url.dll,FileProtocolHandler");
            c
        } else if cfg!(target_os = "macos") {
            Command::new("open")
        } else {
            Command::new("xdg-open")
        };
        if !open.arg(url).status()?.success() {
            return Err("could not open Studio browser".into());
        }
    }
    for conn in listener.incoming() {
        let mut s = conn?;
        match request(&mut s, app, &addr) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => eprintln!("Studio request: {e}"),
        }
    }
    Ok(())
}
