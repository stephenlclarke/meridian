//! Exercise the consumer-facing worker in the workspace build as well as
//! the optimised executable used by the full fleet replay.
use std::{fs, path::Path, process::Command};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn worker() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_hull-measure"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    cmd
}

fn verify(folder: &str, report: &str, args: &[&str]) -> Result {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../integration")
        .join(folder)
        .join(report);
    let expected = fs::read(&path)?;
    let out = worker().args(args).output()?;
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !expected.is_empty() && expected == out.stdout,
        "byte mismatch for {folder}/{report} with {args:?}"
    );
    Ok(())
}

fn contacts(folders: &[&str]) -> Result {
    for folder in folders {
        let (id, _) = folder.split_once('-').ok_or("missing ship name")?;
        verify(
            folder,
            "CONTACT-RESULT.json",
            &["--original", "contacts", id],
        )?;
    }
    Ok(())
}

#[test]
fn original_decks_frames_collars_and_galleries() -> Result {
    contacts(&[
        "sh044-harpy-assault",
        "sh064-arna-cutter",
        "sh067-rhinoceros-trader",
        "sh068-badger",
        "sh077-tamaraw",
        "sh078-oryx-voyager",
        "sh080-carabao-highliner",
        "sh091-gopher",
        "sh093-giraffe-liner",
        "sh099-ox",
        "sh130-marmot-prospector",
    ])?;
    verify(
        "sh055-condor",
        "COLLISION-CONTACT-RESULT.json",
        &["--original", "contacts", "sh055", "--collision"],
    )
}

#[test]
fn flush_fittings_preserve_each_authored_clearance() -> Result {
    contacts(&[
        "sh070-baza-mk-ii",
        "sh081-jaguar",
        "sh083-hare-explorer",
        "sh084-llama",
        "sh085-laggar",
    ])
}

#[test]
fn retained_bays_glazing_shields_and_recesses() -> Result {
    contacts(&[
        "sh086-alpaca",
        "sh088-springbok-starliner",
        "sh092-aurochs",
        "sh094-shikra",
        "sh096-wisent",
        "sh098-anoa",
        "sh107-magpie",
        "sh127-gaur-trader",
        "sh150-reindeer-freighter",
        "sh168-armadillo-miner",
    ])?;
    verify(
        "sh086-alpaca",
        "SHIELD-PROFILE.json",
        &["--original", "candidate", "sh086", "--shield"],
    )?;
    verify(
        "sh088-springbok-starliner",
        "ARC-PROFILE.json",
        &["--original", "candidate", "sh088", "--arc"],
    )
}

#[test]
fn air_and_solid_difference_reports_keep_their_distinct_formats() -> Result {
    verify(
        "sh026-harrier",
        "CERTIFIED-DIFFERENCE.json",
        &["--air", "sh026", "--certified-difference"],
    )?;
    verify(
        "sh044-harpy-assault",
        "SURFACE-FIT.json",
        &["--original", "sh044"],
    )?;
    verify(
        "sh043-eagle-cruiser",
        "ORIGINAL-DIFFERENCE.json",
        &["--original", "air", "sh043", "--difference"],
    )?;
    verify(
        "sh044-harpy-assault",
        "ORIGINAL-DIFFERENCE.json",
        &["--original", "sh044", "--difference"],
    )
}

#[test]
fn vulture_shield_distinguishes_the_coverage_gap_from_the_blocker() -> Result {
    for (mode, report) in [
        ("--coverage-gap", "COVERAGE-GAP.json"),
        ("--shield", "SHIELD-BLOCKER.json"),
    ] {
        verify("sh039-vulture-mk3", report, &["--audit", "sh039", mode])?;
    }
    Ok(())
}

#[test]
fn goshawk_surface_and_escape_pod_certificate() -> Result {
    verify("sh008-goshawk", "SURFACE-FIT.json", &["--air", "sh008"])?;
    verify(
        "sh040-newt-escape-pod",
        "CERTIFIED-FIT.json",
        &["--air", "sh040", "--certified-fit"],
    )
}

#[test]
fn invalid_requests_never_emit_a_partial_report() -> Result {
    for args in [
        &["--original", "contacts", "sh000"][..],
        &["--original", "candidate", "sh088", "--shield"],
        &["--original", "candidate", "sh086", "--arc"],
        &["--original", "contacts", "sh044", "--collision"],
        &["--air", "sh000"],
    ] {
        let out = worker().args(args).output()?;
        assert!(
            !out.status.success() && out.stdout.is_empty() && !out.stderr.is_empty(),
            "{args:?}"
        );
    }
    Ok(())
}
