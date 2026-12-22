//! Read-only stdio inspection for a disposable live game session.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

pub(crate) mod capture;

const PROTOCOL_VERSION: &str = "2025-11-25";
const SUPPORTED_VERSIONS: [&str; 2] = [PROTOCOL_VERSION, "2025-06-18"];
const MAX_REQUEST_BYTES: u64 = 32 * 1024;
const QUEUED_REQUESTS: usize = 32;
const QUEUED_REJECTIONS: usize = 256;
const FRAME_TIMEOUT: Duration = Duration::from_secs(3);
type ImageResult = Result<Vec<u8>, String>;

pub(crate) type ImageReply = mpsc::SyncSender<ImageResult>;

#[derive(Default)]
struct Inspection {
    snapshot: Option<Value>,
    screen: Option<Value>,
    screenshot: Option<ImageReply>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    closed: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Inspector(Arc<Mutex<Inspection>>);

impl Inspector {
    pub(crate) fn publish(&self, snapshot: Value, screen: Option<Value>) {
        if let Ok(mut state) = self.0.lock() {
            state.snapshot = Some(snapshot);
            state.screen = screen;
        }
    }

    pub(crate) fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut state) = self.0.lock() {
            state.wake = Some(Arc::new(wake));
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.0.lock().map_or(true, |state| state.closed)
    }

    fn close(&self) {
        let wake = self.0.lock().ok().and_then(|mut state| {
            state.closed = true;
            state.screenshot.take();
            state.wake.take()
        });
        if let Some(wake) = wake {
            wake();
        }
    }

    pub(crate) fn screenshot_requested(&self) -> bool {
        self.0.lock().is_ok_and(|state| state.screenshot.is_some())
    }

    pub(crate) fn take_screenshot_request(&self) -> Option<ImageReply> {
        self.0.lock().ok()?.screenshot.take()
    }

    fn screenshot(&self) -> ImageResult {
        let (reply, result) = mpsc::sync_channel(1);
        let wake = {
            let mut state = self.0.lock().map_err(|_| "Inspection is unavailable")?;
            if state.closed {
                return Err("The inspection session is closed.".into());
            }
            if state.snapshot.is_none() {
                return Err("Meridian has not presented its first frame yet.".into());
            }
            state.screenshot = Some(reply);
            state.wake.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
        match result.recv_timeout(FRAME_TIMEOUT) {
            Ok(image) => image,
            Err(_) => {
                self.take_screenshot_request();
                Err("No new frame was presented. Keep the game window visible and retry.".into())
            }
        }
    }

    fn tool(&self, name: &str) -> Value {
        if name == "get_screenshot" {
            return match self.screenshot() {
                Ok(png) => json!({
                    "content": [{"type": "image", "mimeType": "image/png", "data": STANDARD.encode(png)}],
                    "isError": false
                }),
                Err(error) => tool_error(error),
            };
        }
        let Ok(state) = self.0.lock() else {
            return tool_error("Inspection is unavailable.");
        };
        let value = match name {
            "get_game_state" => state.snapshot.as_ref(),
            "get_station_screen" => state.screen.as_ref(),
            _ => return tool_error("Unknown inspection tool."),
        };
        match value {
            Some(value) => json!({
                "content": [{"type": "text", "text": value.to_string()}],
                "structuredContent": value,
                "isError": false
            }),
            None => tool_error("The requested game view has not been presented."),
        }
    }

    pub(crate) fn start_stdio(&self) -> io::Result<()> {
        let (requests, input) = mpsc::sync_channel(QUEUED_REQUESTS);
        let (responses, output) = mpsc::sync_channel(1);
        let (rejections, notices) = mpsc::sync_channel(QUEUED_REJECTIONS);
        let (wake_output, ready) = mpsc::sync_channel(1);
        let server = self.clone();
        std::thread::Builder::new()
            .name("meridian-mcp-output".into())
            .spawn(move || {
                if let Err(error) = write_responses(output, notices, ready, io::stdout().lock()) {
                    eprintln!("Meridian MCP: {error}");
                }
                server.close();
            })?;
        let server = self.clone();
        let wake_worker_output = wake_output.clone();
        std::thread::Builder::new()
            .name("meridian-mcp".into())
            .spawn(move || {
                let emit = |value| {
                    let (sent, done) = mpsc::sync_channel(0);
                    responses
                        .send(Response { value, sent })
                        .map_err(io::Error::other)?;
                    let _ = wake_worker_output.try_send(());
                    done.recv().map_err(io::Error::other)
                };
                if let Err(error) = serve(input, emit, &server) {
                    eprintln!("Meridian MCP: {error}");
                }
                server.close();
            })?;
        let server = self.clone();
        std::thread::Builder::new()
            .name("meridian-mcp-input".into())
            .spawn(move || {
                let reject = |value| {
                    rejections.try_send(value).map_err(io::Error::other)?;
                    let _ = wake_output.try_send(());
                    Ok(())
                };
                if let Err(error) = queue_requests(io::stdin().lock(), &requests, reject) {
                    eprintln!("Meridian MCP: {error}");
                }
                // Exit the app even if the client stopped draining a large stdout reply.
                server.close();
            })?;
        Ok(())
    }
}

fn tool_error(message: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": message.into()}], "isError": true})
}

fn tools() -> Value {
    let descriptions = [
        (
            "get_game_state",
            "Read the last presented live commander, ship fit, fuel, cargo and mission journal.",
        ),
        (
            "get_station_screen",
            "Read the labels on the last presented station or Commander screen.",
        ),
        (
            "get_screenshot",
            "Capture the next presented frame of the disposable Meridian session as a PNG.",
        ),
    ];
    json!({ "tools": descriptions.map(|(name, description)| json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false}
    })) })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

struct Response {
    value: Value,
    sent: mpsc::SyncSender<()>,
}

fn write_responses(
    regular: mpsc::Receiver<Response>,
    notices: mpsc::Receiver<Value>,
    ready: mpsc::Receiver<()>,
    mut output: impl Write,
) -> io::Result<()> {
    let accepted = || {
        regular
            .try_recv()
            .ok()
            .map(|response| (response.value, Some(response.sent)))
    };
    let rejected = || notices.try_recv().ok().map(|value| (value, None));
    let mut prefer_accepted = true;
    for () in ready {
        loop {
            let next = if prefer_accepted {
                accepted().or_else(rejected)
            } else {
                rejected().or_else(accepted)
            };
            let Some((value, sent)) = next else {
                break;
            };
            writeln!(output, "{value}")?;
            output.flush()?;
            prefer_accepted = sent.is_none();
            if let Some(sent) = sent {
                let _ = sent.send(());
            }
        }
    }
    Ok(())
}

fn busy_response(line: &[u8]) -> Option<Value> {
    let Ok(mut request) = serde_json::from_slice::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    request.as_object_mut()?.remove("id").map(|id| {
        error(
            id,
            -32000,
            "Too many pending inspection requests; retry this call",
        )
    })
}

#[derive(PartialEq, Eq)]
enum Session {
    WaitingForInitialize,
    WaitingForClient,
    Ready,
}

fn reply(request: Value, session: &mut Session, inspector: &Inspector) -> Option<Value> {
    let id = request.get("id").cloned();
    let valid_id = id
        .as_ref()
        .is_none_or(|id| id.is_string() || id.is_i64() || id.is_u64());
    let method = request.get("method").and_then(Value::as_str);
    if !valid_id
        || request.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || method.is_none()
    {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    let method = method?;
    if method == "notifications/initialized"
        && id.is_none()
        && *session == Session::WaitingForClient
    {
        *session = Session::Ready;
    }
    let id = id?;
    let params = request.get("params");
    let result = match method {
        "initialize" if *session == Session::WaitingForInitialize => {
            let Some(protocol) = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
            else {
                return Some(error(id, -32602, "Missing protocolVersion"));
            };
            *session = Session::WaitingForClient;
            json!({
                "protocolVersion": if SUPPORTED_VERSIONS.contains(&protocol) { protocol } else { PROTOCOL_VERSION },
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "meridian-inspection", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "This session exposes read-only views of a disposable Meridian profile."
            })
        }
        "ping" => json!({}),
        _ if *session != Session::Ready => {
            return Some(error(id, -32002, "Initialize the MCP session first"));
        }
        "tools/list" => tools(),
        "tools/call" => {
            let Some(name) = params.and_then(|p| p.get("name")).and_then(Value::as_str) else {
                return Some(error(id, -32602, "Missing tool name"));
            };
            if params
                .and_then(|p| p.get("arguments"))
                .is_some_and(|args| args.as_object().is_none_or(|args| !args.is_empty()))
            {
                return Some(error(id, -32602, "Inspection tools take no arguments"));
            }
            if !matches!(
                name,
                "get_game_state" | "get_station_screen" | "get_screenshot"
            ) {
                return Some(error(id, -32602, "Unknown inspection tool"));
            }
            inspector.tool(name)
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn read_request(input: &mut impl BufRead) -> Option<io::Result<Vec<u8>>> {
    let mut line = Vec::new();
    match input
        .by_ref()
        .take(MAX_REQUEST_BYTES + 1)
        .read_until(b'\n', &mut line)
    {
        Ok(0) => None,
        Ok(_) => Some(Ok(line)),
        Err(error) => Some(Err(error)),
    }
}

fn queue_requests(
    mut input: impl BufRead,
    requests: &mpsc::SyncSender<Vec<u8>>,
    mut reject: impl FnMut(Value) -> io::Result<()>,
) -> io::Result<()> {
    while let Some(line) = read_request(&mut input) {
        let line = line?;
        if line.len() as u64 > MAX_REQUEST_BYTES {
            reject(error(Value::Null, -32600, "Request exceeds the size limit"))?;
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            continue;
        }
        match requests.try_send(line) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Disconnected(_)) => return Ok(()),
            Err(mpsc::TrySendError::Full(line)) => {
                if let Some(value) = busy_response(&line) {
                    reject(value)?;
                }
            }
        }
    }
    Ok(())
}

fn serve(
    input: impl IntoIterator<Item = Vec<u8>>,
    mut emit: impl FnMut(Value) -> io::Result<()>,
    inspector: &Inspector,
) -> io::Result<()> {
    let mut session = Session::WaitingForInitialize;
    for line in input {
        let response = match serde_json::from_slice(&line) {
            Ok(request) => reply(request, &mut session, inspector),
            Err(_) => Some(error(Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            emit(response)?;
        }
    }
    Ok(())
}

pub(crate) fn snapshot_views(
    world: &meridian_core::World,
    frame: Option<&crate::docked_screens::Frame>,
    overlay: Option<(&crate::help::Panel, [u32; 2])>,
    simulation_running: bool,
) -> (Value, Option<Value>) {
    let flight = world.snapshot();
    let navigation = flight.navigation.map(|nav| {
        let berth = world.current_dock_context().map(|dock| {
            json!({
                "class": dock.station_class(),
                "actorEntity": dock.actor_entity(),
                "sequence": dock.sequence(),
            })
        });
        json!({
            "galaxyIndex": nav.system.galaxy,
            "systemIndex": nav.system.system,
            "visit": nav.visit,
            "fuelTenthsLy": nav.fuel_units,
            "maximumFuelTenthsLy": nav.fuel_capacity_units,
            "inTransit": nav.travel.is_some(),
            "berth": berth,
        })
    });
    let cargo = world.service_snapshot().map(|cargo| {
        json!({
            "usedTonnes": cargo.used_tonnes,
            "capacityTonnes": cargo.hold_capacity_tonnes,
        })
    });
    let equipment = world.modular_fit_snapshot().map(|fit| {
        let mut items: Vec<_> = fit
            .items
            .iter()
            .map(|item| {
                json!({
                    "id": item.id.to_string(),
                    "name": item.kind.name(),
                    "slot": item.slot.map(|slot| format!("{slot:?}")),
                })
            })
            .collect();
        if let Some(bay) = world.equipment_snapshot()
            && let Some(item) = bay.owned
        {
            items.push(json!({
                "id": item.id.serial().to_string(),
                "name": bay.definition.name,
                "slot": item.fitted.then_some("CargoBay"),
            }));
        }
        if let Some(emp) = world.owned_emp() {
            items.push(json!({
                "id": emp.item.to_string(),
                "name": "EMP electrical utility",
                "slot": emp.fitted.then_some("UtilityEmp"),
                "grades": {
                    "power": emp.grades.power,
                    "capacity": emp.grades.capacity,
                    "recharge": emp.grades.recharge,
                },
            }));
        }
        if let Some(ammunition) = world.ammunition_snapshot() {
            items.extend(
                ammunition
                    .items
                    .iter()
                    .filter(|item| !item.consumed)
                    .map(|item| {
                        json!({
                            "id": item.item.to_string(),
                            "name": ammunition.name,
                            "slot": item.pylon.map(|pylon| format!("Pylon {}", u16::from(pylon) + 1)),
                        })
                    }),
            );
        }
        json!({
            "modularFitRevision": fit.fit_revision,
            "items": items,
            "utilityMountsUsed": fit.utility_mounts_used,
            "ordinaryUtilityMounts": fit.utility_mounts_capacity,
        })
    });
    let journal = world.unwritten_route_clue_progress().map(|progress| {
        json!({
            "earned": progress.earned.iter().map(|clue| json!({
                "sourceId": clue.source_id,
                "clueId": clue.clue_id,
            })).collect::<Vec<_>>(),
            "remaining": progress.missing.len(),
            "complete": progress.complete(),
        })
    });
    let state = json!({
        "tick": flight.tick,
        "paused": !simulation_running,
        "mode": format!("{:?}", flight.mode),
        "view": format!("{:?}", world.flight_view()),
        "ship": world.player_hull_kind().source_id(),
        "creditsTenths": world.credits_tenths(),
        "navigation": navigation,
        "cargo": cargo,
        "equipment": equipment,
        "missionJournal": journal,
    });
    let screen = if let Some((panel, viewport)) = overlay
        && let Some(layout) = crate::hud::HelpLayout::new(viewport)
        && let Some(title) = layout.lines(panel).next()
    {
        let clip = |line: &str| line.chars().take(layout.columns()).collect::<String>();
        Some(json!({
            "tick": flight.tick,
            "screen": clip(title),
            "stationControlsObscured": frame.is_some(),
            "labels": layout.lines(panel).map(clip).collect::<Vec<_>>(),
        }))
    } else {
        frame.map(|frame| {
            json!({
                "tick": flight.tick,
                "screen": frame.labels.first().map(|heading| heading.text.as_str()),
                "stationControlsObscured": false,
                "logicalWidth": frame.viewport.width,
                "logicalHeight": frame.viewport.height,
                "labels": frame.labels.iter().map(|label| &label.text).collect::<Vec<_>>(),
            })
        })
    };
    (state, screen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn serve_test(input: &[u8], inspector: &Inspector) -> Vec<u8> {
        let mut output = Vec::new();
        let lines = input
            .split_inclusive(|byte| *byte == b'\n')
            .map(<[u8]>::to_vec);
        serve(lines, |value| writeln!(output, "{value}"), inspector)
            .unwrap_or_else(|error| panic!("{error}"));
        output
    }

    #[test]
    fn backpressure_replies_keep_the_original_request_id() {
        let request = br#"{"jsonrpc":"2.0","id":"queued","method":"ping"}"#;
        let response = busy_response(request).unwrap_or_else(|| panic!("missing reply"));
        assert_eq!(response["id"], "queued");
        assert_eq!(response["error"]["code"], -32000);
        assert!(
            busy_response(br#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#).is_none()
        );
    }

    #[test]
    fn accepted_reply_is_written_before_a_backlog_of_retry_notices() {
        let (regular, accepted) = mpsc::sync_channel(1);
        let (rejections, notices) = mpsc::sync_channel(4);
        let (wake, ready) = mpsc::sync_channel(1);
        let (sent, done) = mpsc::sync_channel(1);
        for id in 2..=4 {
            assert!(
                rejections
                    .try_send(error(json!(id), -32000, "Retry"))
                    .is_ok()
            );
        }
        assert!(
            regular
                .try_send(Response {
                    value: json!({"id": 1}),
                    sent
                })
                .is_ok()
        );
        assert!(wake.try_send(()).is_ok());
        drop(wake);
        let mut output = Vec::new();
        write_responses(accepted, notices, ready, &mut output)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(output.starts_with(b"{\"id\":1}\n"));
        assert_eq!(done.try_recv(), Ok(()));
    }

    #[test]
    fn oversized_request_remainder_never_becomes_a_second_command() {
        let valid = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let mut stream = vec![b'x'; MAX_REQUEST_BYTES as usize + 1];
        stream.extend_from_slice(valid);
        stream.push(b'\n');
        stream.extend_from_slice(valid);
        let (requests, accepted) = mpsc::sync_channel(4);
        let (responses, rejected) = mpsc::sync_channel(4);
        let reject = |value| responses.try_send(value).map_err(io::Error::other);
        queue_requests(Cursor::new(stream), &requests, reject)
            .unwrap_or_else(|error| panic!("{error}"));
        let error = rejected
            .try_recv()
            .unwrap_or_else(|_| panic!("missing size error"));
        assert_eq!(error["error"]["code"], -32600);
        assert_eq!(
            accepted
                .try_recv()
                .unwrap_or_else(|_| panic!("missing second line")),
            valid
        );
        assert!(accepted.try_recv().is_err());
    }

    #[test]
    fn stdio_lists_only_read_only_tools_and_returns_live_state() {
        let inspector = Inspector::default();
        let world = meridian_core::World::new_commander(8601).unwrap_or_else(|e| panic!("{e}"));
        let before = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        let (state, screen) = snapshot_views(&world, None, None, false);
        inspector.publish(state, screen);
        let input = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_game_state"}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_station_screen"}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_screenshot","arguments":{"path":"/tmp/example"}}}
"#;
        let output = serve_test(input, &inspector);
        let responses = output
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice::<Value>(line).unwrap_or_else(|e| panic!("{e}")))
            .collect::<Vec<_>>();
        assert_eq!(responses.len(), 5);
        assert_eq!(responses[0]["result"]["protocolVersion"], PROTOCOL_VERSION);
        let advertised = responses[1]["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("tools"));
        assert_eq!(advertised.len(), 3);
        assert!(
            advertised
                .iter()
                .all(|tool| tool["annotations"]["readOnlyHint"] == true)
        );
        assert_eq!(responses[2]["result"]["structuredContent"]["ship"], "SH025");
        assert_eq!(
            responses[2]["result"]["structuredContent"]["navigation"]["berth"]["class"],
            "main-orbital"
        );
        assert_eq!(
            responses[2]["result"]["structuredContent"]["cargo"]["capacityTonnes"],
            92
        );
        assert_eq!(responses[3]["result"]["isError"], true);
        assert_eq!(responses[4]["error"]["code"], -32602);
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
    }

    #[test]
    fn paused_commander_and_presented_help_are_visible_to_the_client() {
        let world = meridian_core::World::new_commander(8603).unwrap_or_else(|e| panic!("{e}"));
        let panel = crate::help::Panel {
            title: "Flight controls".into(),
            lines: vec!["H closes Help".into()],
            footer: "Escape closes Help",
        };
        let (state, screen) = snapshot_views(&world, None, Some((&panel, [640, 360])), false);
        assert_eq!(state["mode"], "Docked");
        assert_eq!(state["paused"], true);
        let screen = screen.unwrap_or_else(|| panic!("help"));
        assert_eq!(screen["screen"], "Flight controls");
        assert_eq!(screen["labels"][1], "H closes Help");
        let (_, screen) = snapshot_views(&world, None, Some((&panel, [84, 66])), false);
        let screen = screen.unwrap_or_else(|| panic!("compact help"));
        assert_eq!(screen["screen"], "Flight");
        assert_eq!(screen["labels"], json!(["Flight", "H clos"]));
    }

    #[test]
    fn live_fit_includes_the_owned_cargo_bay_emp_and_installed_missiles() {
        let mut world = meridian_core::World::new_commander(8602).unwrap_or_else(|e| panic!("{e}"));
        let tick = world.snapshot().tick;
        let review = world
            .review_xyzzy(meridian_core::XyzzyAction::ActivateMedusa, tick)
            .unwrap_or_else(|e| panic!("{e}"));
        world
            .prepare_xyzzy(review, tick)
            .unwrap_or_else(|e| panic!("{e}"))
            .commit();
        let (state, _) = snapshot_views(&world, None, None, false);
        let items = state["equipment"]["items"]
            .as_array()
            .unwrap_or_else(|| panic!("equipment"));
        for slot in ["CargoBay", "UtilityEmp", "Pylon 1"] {
            assert!(items.iter().any(|item| item["slot"] == slot), "{slot}");
        }
    }

    #[test]
    fn tools_require_a_finished_handshake_and_reject_unknown_names() {
        let input = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}
{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}
{"jsonrpc":"2.0","id":3,"method":"tools/list"}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"send_input"}}
"#;
        let output = serve_test(input, &Inspector::default());
        let responses = serde_json::Deserializer::from_slice(&output)
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(responses.len(), 4);
        assert_eq!(responses[0]["error"]["code"], -32002);
        assert_eq!(responses[1]["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(responses[2]["error"]["code"], -32002);
        assert_eq!(responses[3]["error"]["code"], -32602);
    }

    #[test]
    fn screenshot_tool_waits_for_the_native_frame_result() {
        let inspector = Inspector::default();
        inspector.publish(json!({"tick": 5}), None);
        let from_renderer = inspector.clone();
        let (wake, redraw) = mpsc::sync_channel(1);
        inspector.wake_with(move || {
            let _ = wake.send(());
        });
        let renderer = std::thread::spawn(move || {
            redraw
                .recv_timeout(Duration::from_secs(1))
                .unwrap_or_else(|e| panic!("{e}"));
            let reply = from_renderer
                .take_screenshot_request()
                .unwrap_or_else(|| panic!("capture"));
            reply
                .send(Ok(vec![0x89, b'P', b'N', b'G']))
                .unwrap_or_else(|e| panic!("{e}"));
        });
        let result = inspector.tool("get_screenshot");
        renderer.join().unwrap_or_else(|_| panic!("renderer"));
        assert_eq!(result["isError"], false);
        assert_eq!(result["content"][0]["mimeType"], "image/png");
        assert_eq!(result["content"][0]["data"], "iVBORw==");
    }
}
