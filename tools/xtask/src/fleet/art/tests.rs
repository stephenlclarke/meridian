use super::*;
use sha1::Sha1;

fn check(key: &str, mass: u64) -> Result<()> {
    let profiles = profiles()?;
    let p = &profiles[key];
    let pack = Pack::new(key, p)?;
    if p.get("changed").is_none() {
        restore(key, p, false)?
    }
    let source = prepare::inputs(&pack.base, &pack.dir, p)?;
    let frozen = pack.file("FROZEN-SOURCES.json")?;
    for (name, bytes) in &source {
        let digest = Sha1::new()
            .chain_update(format!("blob {}\0", bytes.len()))
            .chain_update(bytes)
            .finalize();
        assert_eq!(
            frozen["paths"][name]["blob"],
            digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
    }
    let criteria = parse(&fs::read(pack.dir.join("CRITERIA.json"))?)?;
    for (file, hash) in criteria["replayPins"].as_object().ok_or("missing pins")? {
        assert_eq!(*hash, sha(&fs::read(root().join(file))?), "{file}");
    }
    pack.check(false)?;
    let files = pack.build()?;
    let studio = parse(&files[string(&p["studio"])?])?;
    let reference = &pack.finite["emptyDryReference"];
    let engineering = &studio["engineering"];
    assert_eq!(num(&engineering["massKg"])?, mass as f64);
    assert_eq!(engineering["centerOfMass"], reference["centreMetres"]);
    assert_eq!(
        array(&engineering["inertia"])?
            .iter()
            .map(array)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>(),
        *array(&reference["inertiaAboutCentreOfMassKgM2"])?
    );
    assert_eq!(
        studio["faceMaterials"],
        pack.resource["design"]["faceMaterials"]
    );
    assert_eq!(
        array(&studio["clearances"])?.len(),
        if key == "sh061" { 3 } else { 7 }
    );
    assert_eq!(studio["metresPerUnit"], pack.scale);
    for (j, row) in array(&studio["faceTextures"])?.iter().enumerate() {
        assert_eq!(row["uv"], pack.resource["design"]["faceTextures"][j]["uv"])
    }
    let (chunks, extra) = files["source.vertices"][16..].as_chunks::<8>();
    let mut stream = chunks.iter();
    for (which, model) in [
        ("detail", &pack.resource["design"]),
        ("native", &pack.candidate["nativeCandidate"]),
    ] {
        let output = &studio[which];
        if key == "sh048" {
            assert_eq!(
                array(&output["triangles"])?.len(),
                array(&model["faces"])?.len()
            );
            for (tri, original) in array(&output["triangles"])?
                .iter()
                .zip(array(&model["faces"])?)
            {
                for i in 0..3 {
                    assert_eq!(
                        output["vertices"][index(&tri[i])?],
                        model["vertices"][index(&original[i])?]
                    )
                }
            }
        } else {
            assert_eq!(output["triangles"], model["faces"]);
            assert_eq!(output["vertices"], model["vertices"]);
        }
        for row in array(&output["triangles"])? {
            let [a, b, c] = face(row, array(&output["vertices"])?.len())?;
            let groups = &output["groups"];
            assert_eq!(groups[a], groups[b]);
            assert_eq!(groups[a], groups[c]);
        }
        for v in array(&output["vertices"])? {
            for coord in point(v)? {
                assert_eq!(stream.next(), Some(&(coord * pack.scale).to_le_bytes()))
            }
        }
    }
    assert!(stream.next().is_none() && extra.is_empty());
    let observed = routes::report(&pack)?;
    assert_eq!(
        encode_line(&observed)?,
        fs::read(pack.dir.join("CONTACT-RESULT.json"))?
    );
    let (old, new) = if key == "sh061" {
        (
            "archivedOriginalRoutesMillimetres",
            "exportedCandidateRoutesMillimetres",
        )
    } else {
        ("detailedWithArchivedNative", "detailedWithCandidateNative")
    };
    let archive = &observed[old];
    assert_eq!(*archive, observed[new]);
    let mut margins = archive
        .as_object()
        .ok_or("bad margins")?
        .values()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    margins.sort_unstable();
    assert_eq!(json!(margins), p["routes"]);
    let expected = parse(&fs::read(pack.dir.join("candidate-fidelity.json"))?)?;
    for (i, direction) in ["archiveToCandidate", "candidateToArchive"]
        .into_iter()
        .enumerate()
    {
        let values = array(&expected["parts"])?
            .iter()
            .filter_map(|r| r["verifiedUpperMillimetres"].get(direction))
            .map(index)
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(
            *values.iter().max().ok_or("empty fidelity")?,
            index(&p["bounds"][i])?
        );
        if let Some(count) = p["bounds"].get(i + 2) {
            assert_eq!(*count, values.iter().filter(|&&x| x == 0).count())
        }
    }
    assert_eq!(
        parse(&fs::read(pack.dir.join("candidate-fit.json"))?)?["fullUpperMillimetres"],
        criteria["fitUpperMillimetres"]
    );
    Ok(())
}
#[test]
fn hyena() -> Result<()> {
    check("sh049", 58298)
}
#[test]
fn yak() -> Result<()> {
    check("sh050", 74803)
}
#[test]
fn jackal() -> Result<()> {
    check("sh051", 41148)
}
#[test]
fn banteng() -> Result<()> {
    check("sh052", 70185)
}
#[test]
fn caracal_scout() -> Result<()> {
    check("sh053", 40097)
}
#[test]
fn caracal_shared_source() -> Result<()> {
    let criteria = parse(&fs::read(
        root().join("integration/sh053-caracal-scout/CRITERIA.json"),
    )?)?;
    let functions = criteria["sharedBantengDependency"]["importedFunctionSourceSha256"]
        .as_object()
        .ok_or("missing functions")?;
    let src = String::from_utf8(crate::geometry_history::historical_asset(
        "tools/measure_banteng_geometry.py",
    )?)?;
    assert_eq!(functions.len(), 4);
    for key in ["section", "solid", "upper", "adaptive_upper"] {
        let start = src
            .find(&format!("def {key}("))
            .ok_or("missing original function")?;
        let end = start + src[start..].find("\n\n").ok_or("missing boundary")? + 1;
        assert_eq!(functions[key], sha(&src.as_bytes()[start..end]));
    }
    Ok(())
}

mod inspection;

#[test]
fn lanner() -> Result<()> {
    check("sh048", 22321)?;
    let p = profiles()?;
    let pack = Pack::new("sh048", &p["sh048"])?;
    assert_eq!(p["sh048"]["ratio"], json!([5000000, 597893]));
    assert_eq!(
        pack.file("FROZEN-SOURCES.json")?["tree"],
        "68fec574df12ddf74acb14747e0dd6839f478642"
    );
    let outputs = pack.build()?;
    assert_eq!(
        sha(&fs::read(pack.base.join("SH048-candidate.json"))?),
        "23fcbce1da185ab97a296712fc550d10f040130b8e5715936b0331170d3f4b47"
    );
    for (name, n) in [
        ("visual.bin", 2696u32),
        ("archive-native-visual.bin", 936),
        ("candidate-native-visual.bin", 456),
    ] {
        let bytes = &outputs[name];
        assert_eq!(&bytes[..8], b"LANNVIZ1");
        assert_eq!(&bytes[8..12], &(n * 3).to_le_bytes());
        assert_eq!(&bytes[12..16], &56u32.to_le_bytes());
    }
    assert_eq!(
        parse(&fs::read(pack.dir.join("candidate-fit.json"))?)?["fullUpperMillimetres"],
        json!({"detailed":1399,"archiveNative":1395,"candidateNative":1579})
    );
    Ok(())
}

#[test]
fn wombat_and_saiga_source_and_omitted_wells() -> Result<()> {
    let profiles = profiles()?;
    for (key, mass, omitted, magic, fixed, depth, deltas) in [
        (
            "sh060",
            167216,
            json!([12, 15, 18, 19]),
            b"WOMBVIZ1",
            20,
            988,
            [2746, 3957, 1475, 3157],
        ),
        (
            "sh061",
            284291,
            json!([3, 4, 7, 10, 14, 15]),
            b"SAIGVIZ1",
            12,
            1041,
            [2844, 4748, 2222, 2598],
        ),
    ] {
        check(key, mass)?;
        let p = &profiles[key];
        let pack = Pack::new(key, p)?;
        let files = pack.build()?;
        assert_eq!(pack.candidate["omittedBlindWellParts"], omitted);
        for (file, i) in [
            ("archive-native-visual.bin", 1),
            ("candidate-native-visual.bin", 2),
        ] {
            let bytes = &files[file];
            assert_eq!(&bytes[..8], magic);
            assert_eq!(
                bytes[8..12],
                (u32::try_from(index(&p["faces"][i])? * 3)?).to_le_bytes()
            );
            assert_eq!(bytes[12..16], 56u32.to_le_bytes());
        }
        let fit = parse(&fs::read(pack.dir.join("candidate-fidelity.json"))?)?;
        assert_eq!(fit["fixedParts"], fixed);
        assert_eq!(fit["resampledParts"], 8);
        let full = &fit["fullUpperMillimetres"];
        let original = &fit["archivedOriginalComparisonUpperMillimetres"];
        assert_eq!(
            json!([
                full["candidateToDetailed"],
                full["detailedToCandidate"],
                original["archivedNativeToDetailed"],
                original["detailedToArchivedNative"]
            ]),
            json!(deltas)
        );
        assert_eq!(
            fit["silhouette"]["againstArchivedNative"]["axisExtremaAbsoluteDeltaMillimetres"],
            json!([[0, 0], [0, 0], [0, 0]])
        );
        let mut peak = 0;
        for n in array(&omitted)? {
            let values = &fit["omittedWellDepths"][n.to_string()]["mouthToFloorUpperMillimetres"];
            if key == "sh060" {
                assert_eq!(*values, json!([988, 988, 988, 988]));
            }
            for v in array(values)? {
                peak = peak.max(index(v)?);
            }
        }
        assert_eq!(peak, depth);
        if key == "sh060" {
            let creator = parse(&fs::read(pack.dir.join("CREATOR-REPRODUCTION.json"))?)?;
            for model in ["design", "nativeDesign"] {
                assert_eq!(
                    creator[model]["exactArchivedDesignAndPackagedResource"],
                    true
                )
            }
            assert_eq!(creator["angleOnlyLowerBound"]["minimumFaces"], 520);
            assert_eq!(
                fit["silhouette"]["againstArchivedNative"]["maxSampledSilhouetteOffsetMillimetres"],
                json!({"xy":535,"xz":0,"yz":0})
            );
        } else {
            assert_eq!(fit["resampledCollars"], 2);
            let e = parse(&fs::read(pack.base.join("engineering.json"))?)?;
            assert!(string(&e["nativeQualification"])?.starts_with("UNRUN"));
            let hits = routes::report(&pack)?;
            for label in ["detailed", "archivedNative", "candidateNative"] {
                assert_eq!(
                    hits["centralWebBlockedControl"]["hitCountsAboveBelow"][label],
                    json!([1, 1])
                )
            }
        }
    }
    Ok(())
}
#[test]
fn reject_unbound_wombat_and_saiga_fans() -> Result<()> {
    let mut profiles = profiles()?;
    for key in ["sh060", "sh061"] {
        profiles[key]["binding"]["REFERENCE-FANS.json"] = json!("0".repeat(64));
        let pack = Pack::new(key, &profiles[key])?;
        for reduced in [false, true] {
            assert!(fit::report(&pack, reduced).is_err());
        }
    }
    Ok(())
}

#[test]
fn candidate_fidelity_preserves_lanner_wombat_and_rabbit_reports() -> Result<()> {
    let profiles = profiles()?;
    for (key, report) in [
        ("sh048", "candidate-fidelity.json"),
        ("sh060", "candidate-fidelity.json"),
        ("sh066", "CANDIDATE-FIDELITY.json"),
    ] {
        let pack = Pack::new(key, &profiles[key])?;
        let mut bytes = serde_json::to_vec_pretty(&fidelity::report(&pack)?)?;
        bytes.push(b'\n');
        assert!(
            bytes == fs::read(pack.dir.join(report))?,
            "{key} fidelity changed"
        );
    }
    Ok(())
}
