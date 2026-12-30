//! Recompute early hull reports with the real executable and compare raw bytes.
//! The archived x86 samples are additional historical controls. All live
//! platforms must now reproduce the canonical exposure and face order.
use super::*;
fn check(id: &str) -> Result<()> {
    let profiles: Value = serde_json::from_str(include_str!(
        "../../../../crates/meridian-geometry/src/bin/hull-measure/onager/air/profiles.json"
    ))?;
    let folder = root()
        .join("integration")
        .join(string(&profiles[id]["folder"])?);
    let prefix = match id {
        "sh009" => "SH009-",
        "sh037" => "DETERMINISTIC-",
        _ => "",
    };
    for (mode, report) in [("", "SURFACE-FIT"), ("--difference", "ORIGINAL-DIFFERENCE")] {
        if id < "sh012" && !mode.is_empty() {
            continue;
        }
        let output = replay::measurement()
            .current_dir(root())
            .args(["--air", id])
            .args(mode.split_whitespace())
            .output()?;
        if !output.status.success() {
            return Err(format!("{id} {mode}: {}", String::from_utf8_lossy(&output.stderr)).into());
        }
        let raw = read(&folder.join(format!("{prefix}{report}.json")))?;
        if raw != output.stdout {
            return Err(format!("{id} {report} differs").into());
        }
        if !mode.is_empty() {
            if matches!(id, "sh036" | "sh041") {
                let diff: Value = serde_json::from_slice(&raw)?;
                assert_eq!(diff["detailed"]["strictLowerMillimetres"], 88);
                let (field, v, mm) = if id == "sh036" {
                    ("mandatoryOppositeSourceVertex", 1744, 4967)
                } else {
                    ("oppositeSourceVertex", 2054, 1301)
                };
                assert_eq!(diff["native"][field], v);
                assert_eq!(diff["native"]["strictLowerMillimetres"], mm);
            }
            continue;
        }
        let measured: Value = serde_json::from_slice(&raw)?;
        if matches!(id, "sh036" | "sh041") {
            check_deep_bounds(id, &measured)?;
        }
        for (domain, summary) in measured["summary"]
            .as_object()
            .ok_or("missing surface summary")?
        {
            let bound = array(&measured["pieces"])?
                .iter()
                .map(|v| {
                    if id == "sh041" {
                        index(&v["comparisons"][domain]["fullUpperMillimetres"])
                    } else {
                        index(&v["sourceComparisons"][domain]["fullPieceSurfaceUpperMillimetres"])
                    }
                })
                .collect::<Result<Vec<_>>>()?;
            assert_eq!(
                bound.into_iter().max(),
                Some(index(&summary["fullUpperMillimetres"])?)
            )
        }
        if id == "sh020" {
            for (platform, pin) in [
                (
                    "LINUX",
                    "a447e2f0c55b9d4412f1fcf55bcd54734bdc260bb193584c7f775a580d3250de",
                ),
                (
                    "WINDOWS",
                    "e87fdfb51cacc07461a41f6520c4dd39463cfe86717508bf1cefc494957173f5",
                ),
            ] {
                let data = read(&folder.join(format!("SURFACE-FIT-{platform}-X86_64.json")))?;
                assert_eq!(fleet::sha(&data), pin);
                let other: Value = serde_json::from_slice(&data)?;
                assert!(
                    array(&other["pieces"])?
                        .iter()
                        .map(|p| &p["piece"])
                        .eq(array(&measured["pieces"])?.iter().map(|p| &p["piece"]))
                )
            }
        }
    }
    if matches!(
        id,
        "sh020" | "sh023" | "sh030" | "sh031" | "sh035" | "sh037"
    ) {
        let contacts = fleet::aperture::compute(id)?;
        let mut bytes = serde_json::to_vec_pretty(&contacts)?;
        bytes.push(b'\n');
        if bytes != read(&folder.join("CONTACT-RESULT.json"))? {
            return Err("changed original docking or joint control".into());
        }
    }
    Ok(())
}
macro_rules! cases{($($id:ident),*)=>{$(#[test]fn $id()->Result<()>{check(stringify!($id))})*}}
cases!(
    sh009, sh012, sh013, sh014, sh016, sh018, sh020, sh023, sh026, sh027, sh029, sh030, sh031,
    sh032, sh035, sh036, sh037, sh041
);

fn check_deep_bounds(id: &str, measured: &Value) -> Result<()> {
    let zebu = id == "sh036";
    assert_eq!(measured["refinementDepth"], 8);
    assert_eq!(
        array(&measured["pieces"])?.len(),
        if zebu { 24 } else { 23 }
    );
    let (sample, limits) = if zebu {
        assert_eq!(measured["samplesOnly"], false);
        let out = replay::measurement()
            .current_dir(root())
            .args(["--air", id, "--samples-only"])
            .output()?;
        assert!(out.status.success());
        assert_eq!(
            fleet::sha(&out.stdout),
            "31dde7587a01ca1f284af95395588bb5aa44be4ec3c1b2875314457113a8fa27"
        );
        ("largestSample", [(540, 700), (4970, 5000)])
    } else {
        ("largestCertifiedExposedSample", [(270, 360), (1310, 1340)])
    };
    for (lod, (lo, hi)) in ["detailed", "native"].into_iter().zip(limits) {
        let row = &measured["summary"][lod];
        let lower = index(&row[sample]["certifiedLowerMillimetres"])?;
        let upper = index(&row["fullUpperMillimetres"])?;
        assert!(lo <= lower && lower <= upper && upper <= hi);
    }
    Ok(())
}

#[test]
fn sh040() -> Result<()> {
    let dir = root().join("integration/sh040-newt-escape-pod");
    let expected: Value = serde_json::from_slice(&read(&dir.join("SURFACE-FIT.json"))?)?;
    let out = replay::measurement()
        .current_dir(root())
        .args(["--air", "sh040"])
        .output()?;
    assert!(out.status.success());
    let measured: Value = serde_json::from_slice(&out.stdout)?;
    for key in ["hull", "packageSHA256", "containment", "summary"] {
        assert_eq!(measured[key], expected[key]);
    }
    assert_eq!(measured["containment"]["exactSupportPlanesChecked"], 88);
    for lod in ["detailed", "native"] {
        assert_eq!(
            measured["summary"][lod]["largestSample"]["certifiedLowerMillimetres"],
            19
        );
        assert_eq!(measured["summary"][lod]["fullUpperMillimetres"], 29);
    }
    Ok(())
}

#[test]
fn sh033() -> Result<()> {
    let dir = root().join("integration/sh033-panther-scout");
    let expected: Value = serde_json::from_slice(&read(&dir.join("SURFACE-FIT.json"))?)?;
    let measure = |m: &str| -> Result<Value> {
        let out = replay::measurement()
            .current_dir(root())
            .args(["--air", "sh033"])
            .args(m.split_whitespace())
            .output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string().into());
        }
        Ok(serde_json::from_slice(&out.stdout)?)
    };
    let fit = measure("")?;
    let diff = measure("--difference")?;
    assert_eq!(
        expected["packageSHA256"],
        fleet::sha(&read(&dir.join("PANTHER-SCOUT-STUDIO.json"))?)
    );
    let rows = array(&fit["pieces"])?;
    assert_eq!(rows.len(), 35);
    assert!(
        rows.iter()
            .map(|p| &p["piece"])
            .eq(array(&expected["perGroup"])?.iter().map(|p| &p["group"]))
    );
    for (domain, minimum, maximum, lower) in
        [("detailed", 437, 1001, 88), ("native", 2164, 2292, 1848)]
    {
        let summary = &fit["summary"][domain];
        assert_eq!(
            summary["largestSample"]["certifiedLowerMillimetres"],
            minimum
        );
        assert_eq!(summary["fullUpperMillimetres"], maximum);
        assert_eq!(
            summary["largestSample"],
            expected["summary"][domain]["largestSample"]
        );
        assert_eq!(
            rows.iter()
                .filter_map(|row| {
                    row["sourceComparisons"][domain]["fullPieceSurfaceUpperMillimetres"].as_i64()
                })
                .max(),
            Some(maximum)
        );
        assert_eq!(diff[domain]["strictLowerMillimetres"], lower);
    }
    Ok(())
}

#[test]
fn sh038_rounded_and_directed() -> Result<()> {
    let out = replay::measurement()
        .current_dir(root())
        .args(["--air", "sh038"])
        .output()?;
    assert!(out.status.success());
    assert_eq!(
        out.stdout,
        fs::read(root().join("integration/sh038-vulture-mk2/SURFACE-FIT.json"))?
    );
    Ok(())
}

#[test]
fn sh008_original_surface_and_control_bounds() -> Result<()> {
    let raw = read(&root().join("integration/sh008-goshawk/SURFACE-FIT.json"))?;
    assert_eq!(
        fleet::sha(&raw),
        "7f936de1e79b7275fd72d99ac277604b8027bae25797199fce1f42bc158e6043"
    );
    let o = replay::measurement()
        .current_dir(root())
        .args(["--air", "sh008"])
        .output()?;
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout == raw);
    let r: Value = serde_json::from_slice(&o.stdout)?;
    for (lod, lower, upper) in [("detailed", 558, 699), ("nativeCandidate", 1098, 1105)] {
        let mut high = 0;
        for p in array(&r["pieces"])? {
            let row = &p["sourceComparisons"][lod];
            assert!(index(&row["fullPieceSurfaceUpperMillimetres"])? <= upper);
            high = high.max(
                row["largestExposedSample"]["certifiedLowerMillimetres"]
                    .as_u64()
                    .unwrap_or_default(),
            );
        }
        assert!(high >= lower);
    }
    assert!(
        index(
            &r["mandatoryCrossSourceVertices"]["detailedVerticesToNativeCandidate"][0]["certifiedLowerMillimetres"]
        )? >= 1082
    );
    Ok(())
}
