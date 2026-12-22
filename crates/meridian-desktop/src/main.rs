mod app;
mod asteroid_render;
pub mod audio;
mod authored_hull;
pub mod celestial;
mod clock;
mod defensive_lesson;
mod docked;
mod docked_render;
pub mod docked_screens;
mod equipment;
mod flight_lesson;
mod help;
mod hud;
mod market;
mod mcp;
mod mesh;
mod mule_render;
mod profile;
mod renderer;
mod session;
mod storage;
mod trade_lesson;
mod xyzzy;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--mcp-stdio") {
        if args.next().is_some() {
            return Err(
                "--mcp-stdio creates an isolated profile and accepts no other options".into(),
            );
        }
        return app::run_mcp();
    }
    app::run()
}
