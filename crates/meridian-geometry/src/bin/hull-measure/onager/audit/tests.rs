use super::*;
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or(Path::new("."))
}
fn changed(id: &str) -> ResultOf<()> {
    let profiles = profiles()?;
    let s = &profiles[id];
    let fleet = root().join("assets/fleet");
    let (file, i) = if id == "sh019" {
        ("support.vertices", 24)
    } else {
        ("source-triangles.bin", 0)
    };
    let changed = Source::decode(id, s, |name| {
        let mut bytes = fs::read(fleet.join(id).join(name))?;
        if name == file {
            bytes[i] ^= 1;
        }
        Ok(bytes)
    });
    assert!(
        changed
            .err()
            .is_some_and(|e| e.to_string().contains("changed surface audit input"))
    );
    assert!(
        Source::load(id, s, &fleet.join("sh008"))
            .err()
            .is_some_and(|e| e.to_string().contains("identity"))
    );
    Ok(())
}
fn replay(
    id: &str,
    target: [i64; 2],
    bounds: [[i64; 2]; 2],
    mandatory: [[i64; 2]; 2],
) -> ResultOf<()> {
    let profiles = profiles()?;
    let s = &profiles[id];
    assert_eq!(s.targets, target);
    let dir = root().join("integration").join(&s.folder);
    let bytes = fs::read(dir.join("SURFACE-FIT.json"))?;
    check(&bytes, &s.receipt)?;
    let old: Value = serde_json::from_slice(&bytes)?;
    let new = Source::load(id, s, &root().join("assets/fleet").join(id))?.measure(id, s)?;
    for field in ["hull", "manifestSha256", "legacyRevision", "pieceCount"] {
        assert_eq!(old[field], new[field])
    }
    let rows = new["perPiece"].as_array().ok_or("missing pieces")?;
    assert_eq!(rows.len(), s.count);
    assert_eq!(
        old["perPiece"]
            .as_array()
            .ok_or("missing original pieces")?
            .len(),
        rows.len()
    );
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(old["perPiece"][i]["piece"], row["piece"])
    }
    let upper = |v: &Value| v["certifiedUpperMillimetres"].as_i64();
    let lower = |v: &Value| v["largestExposedSample"]["certifiedLowerMillimetres"].as_i64();
    for (level, lod) in DOMAINS.iter().copied().enumerate() {
        let [lo, hi] = bounds[level];
        let accepted = &old["sourceComparisons"][lod];
        let actual = &new["sourceComparisons"][lod];
        assert_eq!(upper(accepted), Some(hi));
        assert_eq!(lower(accepted), Some(lo));
        assert!(
            upper(actual).is_some_and(|v| v <= hi),
            "{id} {lod} upper {:?}",
            upper(actual)
        );
        assert!(lower(actual).is_some_and(|v| v >= lo));
        assert_eq!(
            upper(actual),
            rows.iter()
                .map(|r| r["comparisons"][lod]["fullRoundedPieceUpperMillimetres"].as_i64())
                .max()
                .flatten()
        );
        for report in [&old, &new] {
            let w = &report["mandatoryCrossSourceVertices"];
            assert_eq!(w.as_array().ok_or("missing source pairs")?.len(), 2);
            let w = &w[level];
            assert_eq!(w["source"], lod);
            assert_eq!(w["comparedTo"], DOMAINS[1 - level]);
            let [i, mm] = mandatory[level];
            assert_eq!(w["vertex"], i, "{id} {lod}");
            let limit = w["certifiedLowerMillimetres"]
                .as_i64()
                .ok_or("missing bound")?;
            if std::ptr::eq(report, &old) {
                assert_eq!(limit, mm)
            } else {
                assert!(limit >= mm)
            }
        }
    }
    let piece = |name: &str, bounds: [i64; 2]| -> ResultOf<()> {
        let i = rows
            .iter()
            .position(|r| r["piece"] == name)
            .ok_or("missing named support")?;
        for (lod, b) in DOMAINS.into_iter().zip(bounds) {
            let key = "fullRoundedPieceUpperMillimetres";
            assert_eq!(old["perPiece"][i]["comparisons"][lod][key], b);
            assert!(
                rows[i]["comparisons"][lod][key]
                    .as_i64()
                    .is_some_and(|n| n <= b),
                "{id} {name} {lod}"
            );
        }
        Ok(())
    };
    match id {
        "sh017" => {
            let criteria: Value = serde_json::from_slice(&fs::read(dir.join("CRITERIA.json"))?)?;
            for (side, first) in [("negative X", 1485), ("positive X", 1493)] {
                let a = [first, 1479, 1500, 1998];
                let b = [2047, 2024, 2024, 2048];
                assert_eq!(
                    criteria["reviewEvidence"]["retainedCollarUpperMillimetres"][side],
                    json!({"detailed":a,"nativeCandidate":b})
                );
                for k in 0..4 {
                    piece(
                        &format!("boring head collar ({side}) axial {k}"),
                        [a[k], b[k]],
                    )?
                }
            }
        }
        "sh019" => {
            for (k, b) in [921, 921, 921, 921, 1204, 1118, 1118, 1204]
                .into_iter()
                .enumerate()
            {
                piece(&format!("elliptical service loop sector {k}"), [890, b])?
            }
        }
        "sh021" => {
            for end in ["aft", "forward"] {
                piece(&format!("keel cross bridge ({end})"), [581, 1142])?
            }
        }
        "sh022" => {
            for end in ["negative X", "positive X"] {
                piece(&format!("fork longitudinal envelope ({end})"), [572, 1124])?
            }
            piece("fork aft cross bridge", [759, 1497])?
        }
        _ => (),
    }
    Ok(())
}
#[test]
fn sh010_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh010",
        [800, 1197],
        [[603, 800], [1014, 1197]],
        [[1288, 998], [326, 297]],
    )
}
#[test]
fn sh010_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh010")
}
#[test]
fn sh015_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh015",
        [900, 1500],
        [[864, 900], [1524, 1530]],
        [[336, 1508], [86, 862]],
    )
}
#[test]
fn sh015_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh015")
}
#[test]
fn sh017_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh017",
        [1500, 2050],
        [[1273, 1998], [2021, 2130]],
        [[337, 2004], [91, 723]],
    )
}
#[test]
fn sh017_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh017")
}
#[test]
fn sh019_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh019",
        [700, 1400],
        [[577, 890], [1262, 1400]],
        [[2966, 1242], [102, 88]],
    )
}
#[test]
fn sh019_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh019")
}
#[test]
fn sh021_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh021",
        [1000, 1600],
        [[1060, 1063], [1515, 1597]],
        [[904, 1498], [182, 1041]],
    )
}
#[test]
fn sh021_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh021")
}
#[test]
fn sh022_rounded_surfaces() -> ResultOf<()> {
    replay(
        "sh022",
        [900, 1740],
        [[1156, 1160], [1708, 1736]],
        [[336, 1692], [74, 1138]],
    )
}
#[test]
fn sh022_refuses_mutation_and_wrong_hull() -> ResultOf<()> {
    changed("sh022")
}
