use super::*;
fn root() -> ResultOf<&'static Path> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or_else(|| "no repository".into())
}
#[test]
fn changed_vulture_manifest_streams_and_incomplete_fans_are_refused() -> ResultOf<()> {
    let base = root()?.join("assets/fleet/sh039");
    let mut s = Survey::load(&base)?;
    assert_eq!(
        s.bodies.each_ref().map(|b| b.triangles.len()),
        [8272, 3016, 508]
    );
    assert_eq!(s.supports(false)?.0.cloud.len(), 6944);
    assert_eq!(s.supports(true)?.0.cloud.len(), 5406);
    s.topology.original[0].pop();
    assert!(s.supports(false).is_err());
    for name in ["SOURCE-GEOMETRY.json", "source-triangles.bin"] {
        let mut data = fs::read(base.join(name))?;
        data[0] ^= 1;
        let pin = if name == "SOURCE-GEOMETRY.json" {
            MANIFEST.to_owned()
        } else {
            let doc: Value = serde_json::from_slice(&fs::read(base.join("SOURCE-GEOMETRY.json"))?)?;
            doc["provenance"]["derivedHashes"][name]["sha256"]
                .as_str()
                .ok_or("missing pin")?
                .to_owned()
        };
        assert!(check(&data, &pin).is_err());
    }
    Ok(())
}
#[test]
fn archived_vulture_fit_and_shield_controls() -> ResultOf<()> {
    let r = root()?.join("integration/sh039-vulture-mk3");
    let expected = |file: &str| -> ResultOf<Value> {
        Ok(serde_json::from_slice(&fs::read(
            r.join(format!("{file}.json")),
        )?)?)
    };
    let direct = expected("DIRECTED-FIT")?;
    for (key, low, high) in [
        ("detailedToderivedNative", 1150, 1210),
        ("derivedNativeTodetailed", 770, 940),
        ("archivedNativeToderivedNative", 1160, 1220),
        ("derivedNativeToarchivedNative", 630, 950),
    ] {
        let row = &direct["directedSurfaceFit"][key];
        let lower = row["witness"]["strictLowerMillimetres"]
            .as_u64()
            .ok_or("lower")?;
        let upper = row["fullUpperMillimetres"].as_u64().ok_or("upper")?;
        assert!(lower >= low && upper <= high && upper >= lower)
    }
    for (file, n) in [
        ("ORIGINAL-ENVELOPE-FIT", 177),
        ("CANDIDATE-ENVELOPE-FIT", 169),
    ] {
        let report = expected(file)?;
        assert_eq!(report["groups"], n);
        let pieces = report["pieces"].as_array().ok_or("pieces")?;
        assert_eq!(pieces.len(), n);
        for (key, low, high) in [("detailed", 195, 3500), ("archivedNative", 335, 3470)] {
            let row = &report["summary"][key];
            let upper = row["fullUpperMillimetres"].as_u64().ok_or("upper")?;
            assert!(
                row["largestCertifiedExposedSample"]["certifiedLowerMillimetres"]
                    .as_u64()
                    .ok_or("lower")?
                    >= low
                    && upper <= high
            );
            assert_eq!(
                Some(upper),
                pieces
                    .iter()
                    .map(|p| p["comparisons"][key]["fullUpperMillimetres"].as_u64())
                    .max()
                    .flatten()
            )
        }
    }
    let gap = expected("COVERAGE-GAP")?;
    let gap = &gap["candidateOriginalCoverage"];
    assert_eq!(gap["certifiedOutsideWitness"], true);
    assert!(
        gap["strictLowerMillimetresFromRoundedCandidateUnion"]
            .as_u64()
            .ok_or("lower")?
            >= 120
    );
    let s = expected("SHIELD-BLOCKER")?;
    assert_eq!(s["archivedOriginalCoverage"], false);
    assert_eq!(s["detailedSourceFacesContainedByOwnConvexGroups"], 8272);
    assert!(
        s["certifiedOutsideGlobalRoundedHullVertexCount"]
            .as_u64()
            .ok_or("count")?
            >= 100
            && s["strongestWitness"]["strictOutsideLowerMillimetres"]
                .as_u64()
                .ok_or("strongest")?
                >= 90
    );
    for (i, f) in [1427, 2471].into_iter().enumerate() {
        let row = &s["strictOriginalTriangleInteriorWitnesses"][i];
        assert_eq!(row["nativeFace"], f);
        assert_eq!(row["exactOutsideLowerMillimetres"], 17);
        assert!(
            row["barycentricNumeratorsOver1000"]
                .as_array()
                .ok_or("weights")?
                .iter()
                .all(|w| w.as_u64().is_some_and(|n| n > 0))
        );
    }
    assert_eq!(s["completePanelAdditionWouldExceedCap"], true);
    assert_eq!(s["remainingFaces"], 4);
    Ok(())
}
