use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
struct Channel {
    input: std::process::ChildStdin,
    stream: Stream,
    id: u64,
}
impl Channel {
    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let mut request = json!({"jsonrpc":"2.0","method":method});
        if !params.is_null() {
            request["params"] = params
        }
        let notify = method == "notifications/initialized";
        if !notify {
            self.id += 1;
            request["id"] = json!(self.id)
        }
        writeln!(self.input, "{request}")?;
        self.input.flush()?;
        if notify {
            return Ok(Value::Null);
        }
        let mut v: Value =
            serde_json::from_slice(&record(&self.stream, 16 * 1024 * 1024, secs(10))?)?;
        require(
            v["id"] == self.id && v.get("result").is_some(),
            "MCP refused request",
        )?;
        Ok(v["result"].take())
    }
    fn view(&mut self, name: &str) -> Result<Value> {
        Ok(self.call("tools/call", json!({"name":name}))?["structuredContent"].take())
    }
}
fn count(root: &Path) -> Result<usize> {
    let mut n = 0;
    for entry in fs::read_dir(root)? {
        if entry?
            .file_name()
            .to_string_lossy()
            .starts_with("meridian-mcp-")
        {
            n += 1
        }
    }
    Ok(n)
}
pub(super) fn run(bin: &Path, out: &Path) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut app = Process(
        desktop(bin, out, root, "desktop-mcp")?
            .env("TMPDIR", root)
            .arg("--mcp-stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create_new(out.join("mcp-desktop.log"))?)
            .spawn()?,
    );
    let mut c = Channel {
        input: app.0.stdin.take().ok_or("input")?,
        stream: reader(app.0.stdout.take().ok_or("output")?),
        id: 0,
    };
    let version = "2025-11-25";
    require(c.call("initialize",json!({"protocolVersion":version,"capabilities":{},"clientInfo":{"name":"Meridian native checks","version":"1"}}))?["protocolVersion"]==version,"protocol")?;
    c.call("notifications/initialized", Value::Null)?;
    let listing = c.call("tools/list", Value::Null)?;
    let tools = array(&listing["tools"])?;
    require(
        tools.len() == 3
            && ["get_game_state", "get_station_screen", "get_screenshot"]
                .iter()
                .all(|&n| {
                    tools
                        .iter()
                        .any(|v| v["name"] == n && v["annotations"]["readOnlyHint"] == true)
                }),
        "MCP tools",
    )?;
    let screen = until(&mut app.0, |_| {
        let s = c.view("get_station_screen")?;
        Ok((!s.is_null()).then_some(s))
    })?;
    let state = c.view("get_game_state")?;
    require(
        screen["screen"] == "COMMANDER DETAILS"
            && state["ship"] == "SH025"
            && state["mode"] == "Docked"
            && state["navigation"]["berth"]["class"] == "main-orbital",
        "MCP start state",
    )?;
    let result = c.call("tools/call", json!({"name":"get_screenshot"}))?;
    let png = &result["content"][0];
    require(
        result["isError"] == false && png["mimeType"] == "image/png",
        "screenshot",
    )?;
    let bytes = STANDARD.decode(string(&png["data"])?)?;
    require(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            && bytes.get(16..24) == Some(&[0, 0, 5, 0, 0, 0, 2, 208]),
        "PNG dimensions",
    )?;
    let path = out.join("mcp-commander.png");
    File::create_new(&path)?.write_all(&bytes)?;
    require(
        frames::matches(
            "commander",
            &command(&[
                "convert",
                path.to_str().ok_or("path")?,
                "-depth",
                "8",
                "rgb:-",
            ])?,
            &[],
        )?,
        "Commander PNG",
    )?;
    focus(&mut app.0)?;
    press("5")?;
    until(&mut app.0, |_| {
        Ok((c.view("get_station_screen")?["screen"] == "EQUIP SHIP").then_some(()))
    })?;
    require(count(root)? == 1, "isolated profile")?;
    drop(c);
    require(
        app.0.wait_timeout(secs(10))?.is_some_and(|s| s.success()) && count(root)? == 0,
        "MCP cleanup",
    )?;
    println!(
        "{}",
        json!({"mcp_png_sha256":digest(&path)?,"mcp_profraw":profile(out,app.0.id(),"desktop-mcp")?})
    );
    Ok(())
}
