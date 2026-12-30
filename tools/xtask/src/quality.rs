//! Parallel Mac checks. Every child must finish before the snapshot is removed.
mod geometry;
#[cfg(test)]
mod inventory;
pub(crate) mod portable;
pub(crate) mod replay;
use crate::*;
use std::{fs, process::Command, time::Instant};

fn check(name: &str, cmd: &mut Command) -> Result<()> {
    let start = Instant::now();
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!("{name} failed ({status})").into());
    }
    println!("{name} finished in {}s", start.elapsed().as_secs());
    Ok(())
}

pub(crate) fn contact_profiles() -> Result<std::collections::BTreeMap<String, Value>> {
    let mut map: std::collections::BTreeMap<String, Value> = serde_json::from_str(include_str!(
        "../../../crates/meridian-geometry/src/bin/hull-measure/original/contacts.json"
    ))?;
    for (id, profile) in
        serde_json::from_str::<std::collections::BTreeMap<String, Value>>(include_str!(
            "../../../crates/meridian-geometry/src/bin/hull-measure/original/candidate/joins.json"
        ))?
    {
        if map.insert(id, profile).is_some() {
            return Err("duplicate contact verifier".into());
        }
    }
    Ok(map)
}

pub fn run(args: &[String]) -> Result<()> {
    let builders = fleet::prepare::profiles()?;
    let contacts = contact_profiles()?;
    let fleet: std::collections::BTreeMap<String, Value> =
        serde_json::from_str(include_str!("fleet_tests/contracts.json"))?;
    if fleet.len() != builders.as_object().ok_or("missing fleet profiles")?.len()
        || fleet
            .keys()
            .any(|id| builders.get(id).is_none() || !contacts.contains_key(id))
        || contacts.len() != fleet.len()
    {
        return Err("incomplete fleet encoder or contact inventory".into());
    }
    let [mode, cache, toolchain] = args else {
        return Err("quality MODE CACHE TOOLCHAIN".into());
    };
    let validator = Path::new(&env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into()))
        .join("debug/meridian-hull-tool");
    let exe = env::current_exe()?;
    let rust = |tool: &str| {
        let mut cmd = Command::new("rustup");
        cmd.args(["run", toolchain, "cargo", tool]);
        cmd
    };
    let cache = Path::new(cache);
    let full = match mode.as_str() {
        "check" | "ci" => true,
        "rust" => false,
        _ => return Err("unknown mode".into()),
    };
    if full {
        check(
            "Geometry history",
            Command::new(&exe).args(["geometry-restore", "--fetch-history"]),
        )?
    }
    let paths = env::var_os("PATH").ok_or("missing PATH")?;
    let path = env::join_paths(
        std::iter::once(exe.parent().ok_or("missing xtask")?.to_owned())
            .chain(env::split_paths(&paths)),
    )?;
    // A fresh directory keeps CLI measurements separate from any earlier run.
    let tooling = || -> Result<()> {
        let mut tests = rust("llvm-cov");
        let target = env::current_exe()?
            .parent()
            .and_then(Path::parent)
            .ok_or("missing xtask target directory")?
            .to_owned();
        tests
            .env("CARGO_TARGET_DIR", target)
            .env("MERIDIAN_GEOMETRY_XTASK", &exe)
            .env("MERIDIAN_STUDIO_VALIDATOR", validator.canonicalize()?)
            .args([
                "--locked",
                "--lcov",
                "--manifest-path",
                "tools/xtask/Cargo.toml",
                "--output-path",
            ])
            .arg(env::current_dir()?.join("coverage/xtask.lcov"));
        if full {
            let binary = validator
                .parent()
                .and_then(Path::parent)
                .ok_or("missing target")?
                .join(format!("release/hull-measure{}", env::consts::EXE_SUFFIX));
            tests
                .env("MERIDIAN_CONTACTS_EXE", env::current_dir()?.join(binary))
                .args(["--features", "fleet-replay", "--", "--test-threads=6"]);
        }
        check("Rust tooling coverage", &mut tests)?;
        studio::coverage(Path::new("coverage/xtask.lcov"))
    };
    std::thread::scope(|scope| -> Result<()> {
        let mut jobs = vec![];
        // LLVM uses its own target directory. Start the workspace tests while
        // Cargo builds the binaries needed by the independent tooling tests.
        jobs.push(scope.spawn(|| -> Result<()> {
            let mut command = rust("llvm-cov");
            command
                .args([
                    "--workspace",
                    "--locked",
                    "--lcov",
                    "--output-path",
                    "coverage/lcov.info",
                ])
                .env("PATH", &path)
                .env(
                    "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER",
                    "xtask test-groups",
                );
            if full {
                geometry::run(toolchain, &cache.join("rust-geometry.json"), &mut command)?;
            } else {
                check("Rust coverage", &mut command)?;
            }
            Ok(())
        }));
        if full {
            check(
                "Rust contact verifier",
                rust("build").args([
                    "--release",
                    "--locked",
                    "-p",
                    "meridian-geometry",
                    "--bin",
                    "hull-measure",
                ]),
            )?;
        }
        check(
            "Validator",
            rust("build").args(["--locked", "-p", "meridian-hull-tool"]),
        )?;
        // Clippy uses the normal target directory so wait for both builds.
        jobs.push(scope.spawn(|| -> Result<()> {
            check(
                "Clippy",
                rust("clippy")
                    .args([
                        "--workspace",
                        "--all-targets",
                        "--locked",
                        "--message-format=json",
                        "--",
                        "-D",
                        "warnings",
                    ])
                    .stdout(fs::File::create("coverage/clippy.json")?),
            )?;
            check(
                "Shipped Medusa icons",
                Command::new(&exe).args(["branding", "--verify"]),
            )?;
            Ok(())
        }));
        if full {
            jobs.push(scope.spawn(|| {
                check(
                    "Hull evidence",
                    Command::new(&exe)
                        .args(["hull-replay", "--cache"])
                        .arg(cache.join("geometry.json")),
                )
            }));
            jobs.push(scope.spawn(|| fleet::cached(&cache.join("fleet-cache.json"))));
            jobs.push(scope.spawn(|| branding_coverage::collect(None)));
        }
        jobs.push(scope.spawn(tooling));
        let mut errors = Vec::new();
        for h in jobs {
            if let Err(e) = h.join().map_err(|_| "check worker panicked")? {
                errors.push(e.to_string())
            }
        }
        if !errors.is_empty() {
            return Err(errors.join(", ").into());
        }
        Ok(())
    })?;
    if full {
        check(
            "Studio web coverage",
            Command::new("make").arg("hull-studio-coverage"),
        )?;
    }
    Ok(())
}
