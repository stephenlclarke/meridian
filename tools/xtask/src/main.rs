// Use the same exact grid, distance and surface proofs as hull-measure.
mod brand;
mod branding_coverage;
#[path = "../../../crates/meridian-geometry/src/bin/hull-measure/contact.rs"]
pub mod contact;
mod coverage_paths;
#[cfg(unix)]
mod dev;
mod fleet;
#[cfg(test)]
mod fleet_tests;
mod geometry_history;
#[path = "../../../crates/meridian-import/src/local.rs"]
mod local;
#[path = "../../../crates/meridian-geometry/src/bin/hull-measure/mesh.rs"]
pub mod mesh;
mod mission;
mod mule;
mod native_coverage;
#[cfg(unix)]
mod native_window;
mod original_five;
mod parts;
mod quality;
mod release;
#[cfg(unix)]
mod runner;
#[path = "../../../crates/meridian-geometry/src/bin/hull-measure/onager/search.rs"]
pub mod search;
mod sonar;
mod station_fit;
mod studio;
#[cfg(unix)]
mod supervisor;
#[path = "../../../crates/meridian-geometry/src/bin/hull-measure/surface.rs"]
pub mod surface;
#[path = "../../../crates/meridian-geometry/src/bin/hull-measure/onager/upper.rs"]
pub mod upper;
mod vectors;
mod world;

use serde_json::Value;
use std::{env, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn array(x: &Value) -> Result<&Vec<Value>> {
    x.as_array().ok_or_else(|| "expected array".into())
}
fn index(x: &Value) -> Result<usize> {
    x.as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| "expected nonnegative index".into())
}
fn num(x: &Value) -> Result<f64> {
    x.as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "expected finite number".into())
}
fn string(x: &Value) -> Result<&str> {
    x.as_str().ok_or_else(|| "expected text".into())
}
fn root() -> std::path::PathBuf {
    if let Some(root) = env::var_os("MERIDIAN_XTASK_ROOT") {
        return root.into();
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or(Path::new("."))
        .to_owned()
}
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if studio::package::launch(&args)? {
        return Ok(());
    }
    match args.first().map(String::as_str) {
        #[cfg(unix)]
        Some("mbp-runner") => supervisor::run(&args[1..]),
        #[cfg(unix)]
        Some("test-groups") => runner::run(&args[1..]),
        #[cfg(unix)]
        Some("dev") => dev::run(&args[1..]),
        Some("quality") => quality::run(&args[1..]),
        Some("release-coverage") if args.len()==2 => quality::portable::run(Path::new(&args[1])),
        Some("release") => release::run(&args[1..]),
        Some("hull-replay") => quality::replay::run(&args[1..]),
        Some("sonar-policy") if args.len() == 1 => sonar::run(),
        Some("native-coverage") if args.len() == 1 => native_coverage::run(),
        Some("original-five") => original_five::run(&args[1..]),
        #[cfg(unix)]
        Some("native-x11") if args.len()==1 => native_window::run(),
        Some("branding") => brand::run(&args[1..]),
        Some("install-app-icon") if args.len()==2 => brand::icon::install(Path::new(&args[1])),
        Some("branding-coverage") => branding_coverage::run(&args[1..]),
        Some("coverage-paths") => coverage_paths::run(&args[1..]),
        Some("geometry-restore") => geometry_history::run(&args[1..]),
        Some("aperture") => fleet::aperture::run(&args[1..]),
        Some("goshawk") => fleet::aperture::goshawk::run(&args[1..]),
        Some("newt") => fleet::aperture::newt::run(&args[1..]),
        Some("scout") => fleet::aperture::scout::run(&args[1..]),
        Some("inspection") => fleet::aperture::inspection::run(&args[1..]),
        Some("verify-stock") => fleet::aperture::inspection::stock::run(&args[1..]),
        Some("world") => world::run(&args[1..]),
Some("mission") => mission::run(&args[1..]),
        Some("materials") => fleet::materials::run(&args[1..]),
        Some("early") => fleet::prepare::early::run(&args[1..]),
        Some("art") => fleet::art::run(&args[1..]),
        Some("creator") => fleet::creator::run(&args[1..]),
        Some("prepare") => fleet::prepare::run(&args[1..]),
        Some("fleet") => fleet::run(&args[1..]),
        Some("mule") => mule::run(&args[1..]),
        Some("station-fit") => station_fit::run(&args[1..]),
        Some("studio-coverage") if args.len()==2=>studio::coverage(Path::new(&args[1])),
        Some("package-studio") => studio::package::create(&args[1..]),
        Some("studio") => studio::run(&args[1..]),
        _ => Err(
            "expected sonar-policy, native-coverage, branding-coverage, coverage-paths, dev, fleet, geometry-restore, art, creator, prepare, mule, station-fit, studio, quality or test-groups"
                .into(),
        ),
    }
}
