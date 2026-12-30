//! Onager's two metre meshes, C03 hatch and source-bound Studio package.
use super::*;
use archive::{MAPS, document, measure};
use std::path::PathBuf;

pub(super) fn contacts(s: &Source, data: &Value, out: &mut Value) -> Result<()> {
    let mut j = data["cockpitJoint"].clone();
    j["materials"] = json!([[0, 2, 3], 5, 0, 5]);
    out["cockpitJoint"] = s.joint(&j)?;
    let h = &data["hatch"];
    let pair = s.section(&json!([6, 8]))?;
    let plane = q(6.5)?;
    let [x, y, z] = exact(point(&h["innerProbeMetres"])?);
    let gap = x - &plane;
    let piece = s
        .pieces
        .get(index(&h["ownerPiece"])?)
        .ok_or("missing chassis")?;
    if h["faceIndices"] != json!([6, 7])
        || pair != s.section(&json!([3870, 3872]))?
        || pair.iter().flatten().any(|v| v[0] != plane)
        || piece.iter().map(|v| &v[0]).max() != Some(&plane)
        || !gap.is_positive()
        || &gap * Z::from(50) >= Q::from_integer(1.into())
        || !pair.iter().any(|f| {
            contact::weights(f.each_ref().map(|p| [&p[1], &p[2]]), &y, &z)
                .is_some_and(|w| w.iter().all(Signed::is_positive))
        })
    {
        return Err("invalid C03 hatch control".into());
    }
    out["hatch"] = json!({"originalFaceIndices":[6,7],"planeXMetres":6.5,"nominalRoundedStandOffMillimetres":20,"innerControlGapMillimetres":real(gap*Z::from(1000))?});
    Ok(())
}

fn original(base: &Path, p: &Value) -> Result<Value> {
    let mut files = Outputs::new();
    for (name, h) in p["pins"].as_object().ok_or("missing source pins")? {
        files.insert(name.clone(), stream::pin(&base.join(name), string(h)?)?);
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let a: Value = serde_json::from_slice(&files["native-export.json"])?;
    if [&r, &c, &a].iter().any(|v| v["id"] != "SH018")
        || r["name"] != "Onager"
        || c["name"] != r["name"]
        || a["sourcePath"] != p["archive"]
        || c["source"]["geometryFile"] != p["archive"]
        || a["sourceSHA256"] != p["digest"]
        || c["source"]["geometrySHA256"] != p["digest"]
        || a["coordinateUnits"] != "metres"
        || a["nativeDesign"] != r["nativeDesign"]
        || c["geometry"]["nativeFaceLimit"] != 512
        || r["design"]["materials"] != r["nativeDesign"]["materials"]
    {
        return Err("invalid Onager source".into());
    }
    for m in [&r["design"], &r["nativeDesign"]] {
        if m["materials"][5]["name"] != "glazing"
            || array(&m["textures"])?
                .iter()
                .any(|v| v["repeat"] != true || v["license"] != "MIT")
            || array(&m["faces"])?.get(6..8)
                != Some(array(&json!([[1, 2, 6], [1, 6, 5]]))?.as_slice())
            || [1, 2, 6, 5].map(|i| &m["vertices"][i])
                != [
                    json!([6.5, -4.5, -12.5]),
                    json!([6.5, 2.5, -12.5]),
                    json!([6.5, 2.5, 12.5]),
                    json!([6.5, -4.5, 12.5]),
                ]
                .each_ref()
        {
            return Err("wrong hatch or maps".into());
        }
    }
    Ok(r)
}

pub(super) fn rebuild(base: &Path, p: &Value) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let r = original(base, p)?;
    let d = Mesh::new(&r["design"], 1.)?;
    let n = Mesh::new(&r["nativeDesign"], 1.)?;
    let detail = measure(&d, p, "detail")?;
    let mut native = measure(&n, p, "low")?;
    for (row, height) in [(&detail, 8.16), (&native, 8.06)] {
        if row["bounds"] != json!([[-10.2, -5.4, -16.59], [10.2, height, 14.5]]) {
            return Err("changed Onager bounds".into());
        }
    }
    native["faceLimit"] = json!(512);
    native["approvedSourcePath"] = p["archive"].clone();
    native["approvedSourceSha256"] = p["digest"].clone();
    let (names, a, b) = prepare::assign_levels(&d, &n, p)?;
    let (points, faces) = geometry(&[&d, &n], "MSH018V1")?;
    let mut assets = vec![
        ("source.vertices".into(), points),
        ("source-triangles.bin".into(), faces),
        (
            "source-piece-membership.bin".into(),
            [a.as_slice(), b.as_slice()].concat(),
        ),
        (
            "PIECES.json".into(),
            document(&json!({"pieces":names,"roundingMetres":0.02}))?,
        ),
        ("visual.bin".into(), d.visual("ONAGVIZ1", false, false)?),
        (
            "native-visual.bin".into(),
            n.visual("ONAGVIZ1", false, false)?,
        ),
    ];
    let outputs = prepare::pins(&assets);
    let revision = "a11fe16924d87d06021816f9037952afcbac08db";
    assets.push(("SOURCE-GEOMETRY.json".into(),document(&json!({
        "id":"SH018","name":"Onager","legacyRevision":revision,"sourceUnits":"metres","metresPerSourceUnit":1,
        "detail":detail,"native":native,"hatch":{"faceIndices":[6,7],"outwardPlaneXMetres":6.5},
        "shapePieces":names.len(),"textures":MAPS,"unmappedMaterialSlot":u32::MAX,"pins":p["pins"],"outputs":outputs
    }))?));
    let mut files = assets
        .into_iter()
        .map(|(k, v)| (base.join(k), v))
        .collect::<Vec<_>>();
    let dir = root().join("integration/sh018-onager");
    let mut data: Value = serde_json::from_slice(&fs::read(dir.join("FIXTURES.json"))?)?;
    let report = compute("sh018")?;
    for route in data["routes"].as_array_mut().ok_or("missing probes")? {
        route["clearanceMillimetres"] =
            report["clearanceMillimetres"][string(&route["name"])?].clone();
    }
    let probes = prepare::sized_probes(&data["routes"], |name| {
        if name == "hatch-outer-strip" {
            0.003
        } else {
            0.1
        }
    })?;
    let (materials, maps) = prepare::appearance(d.source)?;
    let row = |m: &Mesh, g: &[u8]| json!({"vertices":m.source["vertices"],"triangles":m.triangles,"groups":g});
    let studio = json!({"schema":1,"id":"SH018","name":"Onager","metresPerUnit":1,"roundingMetres":0.02,
        "detail":row(&d,&a),"native":row(&n,&b),"materials":materials,"faceMaterials":d.source["faceMaterials"],
        "faceTextures":maps,"engineering":null,"flight":{"maxSpeed":r["game"]["speed"]},"clearances":probes,
        "provenance":{"sourceId":"SH018","revision":revision,"sourceHashes":p["pins"],"derivedHashes":outputs,
        "license":fs::read_to_string(base.join("LICENSE"))?,"originalMetresPerUnit":1},
        "nativeFaceMaterials":n.source["faceMaterials"]});
    files.push((
        if base == root().join("assets/fleet/sh018") {
            dir.join("ONAGER-STUDIO.json")
        } else {
            base.join("ONAGER-STUDIO.json")
        },
        prepare::encode_line(&studio)?,
    ));
    Ok(files)
}
