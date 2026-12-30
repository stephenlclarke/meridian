use super::*;

fn sources(pack: &Pack) -> Result<()> {
    let p = pack.policy;
    let mut inputs = prepare::inputs(&pack.base, &pack.dir, p)?;
    let mut frozen = pack.file("FROZEN-SOURCES.json")?;
    assert_eq!(
        frozen["revision"],
        "a11fe16924d87d06021816f9037952afcbac08db"
    );
    if pack.key == "sh063" {
        assert_eq!(frozen["tree"], "68fec574df12ddf74acb14747e0dd6839f478642");
        let creator = pack.file("CREATOR-PINS.json")?;
        assert_eq!(frozen["revision"], creator["revision"]);
        for (n, v) in creator["paths"].as_object().ok_or("creator pins")? {
            let data = if n.ends_with(".py.txt") {
                crate::geometry_history::historical_asset(&format!(
                    "integration/{}/{n}",
                    string(&p["folder"])?
                ))?
            } else if n == "CREATOR-CANDIDATE.json" {
                fs::read(pack.base.join(n))?
            } else {
                fs::read(pack.dir.join(n))?
            };
            inputs.insert(n.clone(), data);
            frozen["paths"][n] = v.clone();
        }
    }
    for (n, data) in inputs {
        let pin = &frozen["paths"][&n];
        assert_eq!(pin["bytes"], data.len());
        assert_eq!(pin["sha256"], sha(&data));
        let id = Sha1::new()
            .chain_update(format!("blob {}\0", data.len()))
            .chain_update(data)
            .finalize();
        assert_eq!(
            pin["blob"],
            id.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
    }
    let criteria = parse(&fs::read(pack.dir.join("CRITERIA.json"))?)?;
    let pins = criteria["replayPins"].as_object().ok_or("missing pins")?;
    for (n, digest) in pins {
        assert_eq!(*digest, sha(&fs::read(root().join(n))?), "{n}")
    }
    for cmd in array(&criteria["byteReplay"]["commands"])? {
        if let Some((_, target)) = string(cmd)?.split_once(" | cmp - ") {
            assert!(pins.contains_key(target))
        }
    }
    Ok(())
}

fn check(
    key: &str,
    mass: u64,
    guards: [i64; 7],
    counts: [usize; 2],
    limits: [i64; 4],
    fit: Option<[i64; 3]>,
) -> Result<()> {
    let profiles = profiles()?;
    let pack = Pack::new(key, &profiles[key])?;
    sources(&pack)?;
    pack.check(false)?;
    let data = pack.build()?;
    let studio = parse(&data[string(&pack.policy["studio"])?])?;
    let rabbit = key == "sh066";
    for (i, name) in if rabbit {
        vec![
            "visual.bin",
            "archive-native-visual.bin",
            "candidate-native-visual.bin",
        ]
    } else {
        vec!["visual.bin", "native-visual.bin"]
    }
    .iter()
    .enumerate()
    {
        let v = &data[*name];
        let n = index(&pack.policy["faces"][i])? * 3;
        assert_eq!(&v[..8], string(&pack.policy["magic"])?.as_bytes());
        assert_eq!(&v[8..12], &u32::try_from(n)?.to_le_bytes());
        assert_eq!(&v[12..16], &56u32.to_le_bytes());
        assert_eq!(v.len(), 16 + n * 56);
    }
    for (lod, model) in [
        ("native", &pack.candidate["nativeCandidate"]),
        ("detail", &pack.resource["design"]),
    ] {
        assert_eq!(studio[lod]["vertices"], model["vertices"]);
        assert_eq!(studio[lod]["triangles"], model["faces"]);
    }
    let dry = &pack.finite["emptyDryReference"];
    assert_eq!(num(&studio["engineering"]["massKg"])?, mass as f64);
    assert_eq!(studio["engineering"]["centerOfMass"], dry["centreMetres"]);
    assert_eq!(
        array(&studio["engineering"]["inertia"])?
            .iter()
            .map(array)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>(),
        *array(&dry["inertiaAboutCentreOfMassKgM2"])?
    );
    assert_eq!(num(&studio["metresPerUnit"])?, pack.scale);
    assert_eq!(
        studio["faceMaterials"],
        pack.resource["design"]["faceMaterials"]
    );
    for (j, row) in array(&studio["faceTextures"])?.iter().enumerate() {
        assert_eq!(row["uv"], pack.resource["design"]["faceTextures"][j]["uv"])
    }
    assert_eq!(
        array(&studio["clearances"])?.len(),
        if rabbit { 4 } else { 7 }
    );
    let r = routes::report(&pack)?;
    assert_eq!(
        encode_line(&r)?,
        fs::read(pack.dir.join("CONTACT-RESULT.json"))?
    );
    let candidate = if rabbit {
        assert_eq!(
            data["collision-piece-membership.bin"]
                .iter()
                .skip(1)
                .step_by(2)
                .filter(|&&x| x != 255)
                .count(),
            272
        );
        assert_eq!(r["candidate"]["bow-arc-opening"], 1543);
        for side in ["port", "starboard"] {
            assert_eq!(r["archive"][format!("{side}-inner-arc")], 816);
        }
        assert_eq!(dry["id"], "finite-intrinsic-empty-rabbit-explorer");
        assert_eq!(pack.finite["metresPerSourceUnitExact"], "30000000/2547773");
        assert_eq!(
            array(&pack.resource["nativeDesign"]["vertices"])?.len(),
            472
        );
        &r["candidate"]
    } else {
        let joints = r["sourceJoints"].as_object().ok_or("missing joints")?;
        assert_eq!(joints.len(), if key == "sh063" { 4 } else { 7 });
        let actual = &r["exportedCollisionRoutesMillimetres"];
        assert_eq!(actual, &r["archivedVisibleNativeRoutesMillimetres"]);
        if key == "sh063" {
            assert!(joints.contains_key("blade-to-main-body"))
        } else {
            for side in ["port", "starboard"] {
                assert_eq!(actual[format!("{side}-inner-gate")], guards[1]);
            }
        }
        actual
    };
    let mut actual = candidate
        .as_object()
        .ok_or("guards")?
        .values()
        .map(|v| v.as_i64().ok_or("mm"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    actual.sort_unstable();
    assert_eq!(actual, guards);
    let read = |name: &str| {
        parse(&fs::read(pack.dir.join(if rabbit {
            name.to_uppercase() + ".json"
        } else {
            name.to_string() + ".json"
        }))?)
    };
    let report = read("candidate-fidelity")?;
    assert_eq!(report["exactParts"], counts[0]);
    assert_eq!(report["allParts"], counts[1]);
    let [a, b, c, d] = limits;
    assert_eq!(
        report["fullUpperMillimetres"],
        json!({"candidateToArchive":a,"archiveToCandidate":b,"candidateToDetailed":c,"detailedToCandidate":d})
    );
    if let Some([a, b, c]) = fit {
        assert_eq!(
            read("candidate-fit")?["fullUpperMillimetres"],
            json!({"detailed":a,"archiveNative":b,"candidateNative":c})
        );
    }
    if rabbit {
        assert_eq!(
            report["arcEndcapLateralSeparationLowerMillimetres"],
            json!({"detailed":4486,"archiveNative":4486,"candidateNative":4486})
        );
    }
    if key == "sh063" {
        assert_eq!(
            report["silhouette"]["againstArchivedNative"],
            json!({"axisExtremaAbsoluteDeltaMillimetres":[[0,0],[0,0],[0,0]],"maxSampledSilhouetteOffsetMillimetres":{"xy":0,"xz":0,"yz":0}})
        );
    }
    Ok(())
}

#[test]
fn griffon() -> Result<()> {
    check(
        "sh071",
        30998,
        [1009, 1042, 1042, 1154, 1278, 1278, 1288],
        [17, 19],
        [884, 986, 975, 1990],
        Some([1542, 1636, 1946]),
    )
}
#[test]
fn griffon_mk_ii() -> Result<()> {
    check(
        "sh072",
        30031,
        [1002, 1089, 1089, 1216, 1359, 1422, 1422],
        [13, 19],
        [983, 862, 999, 1739],
        Some([1480, 1597, 1597]),
    )
}
#[test]
fn griffon_spectre() -> Result<()> {
    check(
        "sh073",
        28784,
        [995, 1134, 1134, 1316, 1425, 1558, 1558],
        [13, 19],
        [998, 842, 998, 1740],
        Some([1561, 1573, 1573]),
    )
}
#[test]
fn seriema() -> Result<()> {
    check(
        "sh063",
        14539,
        [448, 448, 542, 542, 618, 618, 629],
        [16, 20],
        [934, 900, 984, 1235],
        None,
    )
}
#[test]
fn rabbit_explorer() -> Result<()> {
    check(
        "sh066",
        33268,
        [921, 1096, 1096, 1331, 1543, 1545, 1545],
        [7, 14],
        [1249, 1355, 1249, 2500],
        Some([1975, 2115, 2492]),
    )
}

#[test]
fn seriema_preserves_original_generator_discrepancy() -> Result<()> {
    let p = profiles()?;
    let pack = Pack::new("sh063", &p["sh063"])?;
    let receipt = pack.file("CREATOR-REPLAY.json")?;
    assert_eq!(receipt["matchStatus"], "MISMATCH");
    for (name, n, m) in [
        ("pinnedRecipeOutput", 272, 464),
        ("frozenCollisionArtifact", 296, 512),
    ] {
        assert_eq!(receipt[name]["vertices"], n);
        assert_eq!(receipt[name]["faces"], m);
        assert_eq!(receipt[name]["parts"], 20);
    }
    assert_eq!(receipt["legacyRecipeTests"]["passed"], 2);
    assert_eq!(receipt["countMatchedVariant"]["streamMatch"], false);
    let name = "CREATOR-ARCHIVE-COMPARISON.json";
    assert_eq!(
        receipt["countMatchedVariant"]["sha256"],
        sha(&fs::read(pack.dir.join(name))?)
    );
    assert!(
        array(&pack.file(name)?)?
            .iter()
            .any(|v| v["facesExact"] == false
                || v["uvExact"] == false
                || v["maxVertexDelta"].as_f64().is_some_and(|x| x != 0.))
    );
    Ok(())
}

#[test]
fn changed_reference_fans_refuse_before_fit() -> Result<()> {
    for key in ["sh063", "sh066"] {
        let mut p = profiles()?;
        p[key]["binding"]["REFERENCE-FANS.json"] = json!("0".repeat(64));
        let pack = Pack::new(key, &p[key])?;
        for mode in [false, true] {
            assert!(fit::report(&pack, mode).is_err())
        }
    }
    Ok(())
}

#[test]
fn arc_sweeps_rebuild_without_live_triangulation() -> Result<()> {
    let p = profiles()?;
    let pack = Pack::new("sh066", &p["sh066"])?;
    for (mode, file) in [
        (true, "CANDIDATE-ROUTES.json"),
        (false, "ARCHIVE-ROUTES.json"),
    ] {
        let bytes = format!(
            "{}\n",
            serde_json::to_string_pretty(&rabbit::generate(&pack, mode)?)?
        );
        assert_eq!(bytes.as_bytes(), fs::read(pack.dir.join(file))?);
    }
    Ok(())
}
