# Inspect Meridian with MCP

Build the desktop app from a development checkout.

```sh
cargo build --locked -p meridian-desktop
```

Add this server to the MCP client configuration. In Codex, put it in the project
configuration if you only want it for Meridian. Set `command` to the absolute
path to the executable from the build.

```toml
[mcp_servers.meridian_inspection]
command = "/absolute/path/to/meridian/target/debug/meridian-desktop"
args = ["--mcp-stdio"]
```

The client starts a separate game window from a fresh temporary commander
profile. Click the inspection window to play through the ordinary controls.
The server uses the client's standard input and output. It opens no network
port and needs no credentials. Closing the window or ending the MCP session
exits that copy of Meridian. On normal exit, Meridian removes the temporary
profile.

| Tool | Result |
| --- | --- |
| `get_game_state` | Ship, equipment and fitted slots, credits, fuel, cargo capacity, current system and berth, and earned mission-journal clues from the latest published view. |
| `get_station_screen` | Screen title and visible text from the last published station or Commander view. |
| `get_screenshot` | A PNG of the next rendered window frame, including the current on-screen controls. |

All three tools take no arguments. Keep the inspection window visible so it
can render a frame. A tool can return a temporary error while the first frame
is pending, if the requested screen is closed, or if capture is unavailable on
the current graphics surface. Screenshot capture supports up to 8,294,400
pixels per frame.
Each request can contain up to 32 KiB. If 32 requests are pending, the server
asks the client to retry extra calls. Keep reading replies to avoid filling
the separate queue for those notices.

The tools are read-only. To check a station flow, open the Equipment screen
using the game controls, ask the client to read its labels and capture the
window, then compare the fitted slots before and after a manual action.

[Model Context Protocol stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
