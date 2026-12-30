use super::*;
const TEXTURES: [&str; 3] = [
    "l337-patrol-diffuse",
    "l337-strike-diffuse",
    "l337-service-details",
];
const MANIFEST: &str = "96c4c9699b81f50be5a8aefeeca74a6e4870e0bb981d1cd33a9ff2921cd2bd3c";
fn textures(dir: &Path, ii: bool) -> Result<Value> {
    let rows = read(&dir.join("TEXTURE-SOURCE.json"), MANIFEST)?;
    let mut result = json!({});
    for id in TEXTURES {
        let row = array(&rows["assets"])?
            .iter()
            .find(|r| r["id"] == id)
            .ok_or("missing texture")?;
        let k = string(&row["rgbaFile"])?;
        let raw = fs::read(dir.join(k))?;
        if raw.len() != index(&row["width"])? * index(&row["height"])? * 4
            || row["rgbaSHA256"] != sha(&raw)
            || row["license"] != "MIT"
        {
            return Err(format!("changed texture {k}").into());
        }
        let mut data = pin(&raw);
        data["source"] = json!(format!(
            "Sources/L337Core/Resources/OriginalShipTextures/{k}"
        ));
        data["license"] = json!("MIT");
        if ii {
            for field in ["width", "height", "authorship"] {
                data[field] = row[field].clone()
            }
        }
        result[format!("assets/fleet/sh001/{k}")] = data;
    }
    Ok(result)
}
pub(super) fn append(
    id: &str,
    dir: &Path,
    d: &Mesh,
    resource: &[u8],
    out: &mut Outputs,
) -> Result<()> {
    let ii = id == "sh009";
    let recipe = &parse(include_bytes!("../../../../fleet.json"))?[id];
    let magic = string(&recipe["outputs"]["visual.bin"][0])?;
    let visual = d.visual(magic, false, false)?;
    for (key, data) in [
        (VERT, &out[VERT]),
        (TRI, &out[TRI]),
        ("visual.bin", &visual),
    ] {
        if sha(data) != recipe["outputs"][key][1] {
            return Err(format!("changed stream {key}").into());
        }
    }
    let tx = textures(dir, ii)?;
    let v = d.source;
    let report = if ii {
        let mut counts = json!({});
        for (i, name) in TEXTURES.iter().enumerate() {
            counts[*name] = json!(
                array(&v["faceTextures"])?
                    .iter()
                    .filter(|m| m["texture"] == i)
                    .count()
            );
        }
        let emissive = array(&v["faceMaterials"])?
            .iter()
            .map(index)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .filter(|&i| v["materials"][i]["emissive"] == true)
            .count();
        let hash = visual.iter().fold(0xcbf29ce484222325u64, |v, x| {
            (v ^ u64::from(*x)).wrapping_mul(0x100000001b3)
        });
        json!({"id":"SH009","sourceRevision":REV,"stagedSourceCommit":"06c2649da4bac073445f3e8e116c5b9a4850e1d5","resource":{"bytes":resource.len(),"sha256":sha(resource),"source":"Sources/L337Core/Resources/Ships/SH009.toml"},"geometry":{"source.vertices":pin(&out[VERT]),"source-triangles.bin":pin(&out[TRI])},"geometryReceipt":pin(&out["SOURCE-GEOMETRY.json"]),"visual":{"bytes":visual.len(),"sha256":sha(&visual),"path":"assets/fleet/sh009/visual.bin","fnv1a64":format!("{hash:016x}"),"magic":magic,"strideBytes":56,"faces":d.triangles.len(),"vertices":d.triangles.len()*3,"textureFaceCounts":counts,"emissiveFaces":emissive,"encoder":"tools/encode_goshawk_mk2_visual.py","format":"SH008 Showroom record layout; SH009-specific header. Calibrated detailed positions, ordered flat normals, per-face RGBA, original corner UV, texture index and emissive bit."},"sharedOriginalTextureManifestSHA256":MANIFEST,"sharedOriginalTextures":tx,"license":"MIT; see assets/fleet/sh009/LICENSE and the original shared texture manifest.","presentation":"Opaque detailed Showroom asset only. Collision envelope, shimmer, registration and ordinary gameplay placement require separate integration and qualification."})
    } else {
        json!({"sourceRevision":REV,"collisionPacketBase":"6422079ccd3936224668641f106afdff12a584d7","resourceSHA256":sha(resource),"sourceVerticesSHA256":sha(&out[VERT]),"sourceTrianglesSHA256":sha(&out[TRI]),"sourcePieceMembershipSHA256":sha(&out[SLOTS]),"visual":{"path":"assets/fleet/sh008/visual.bin","bytes":visual.len(),"sha256":sha(&visual),"faces":3484,"vertices":10452,"encoder":"tools/encode_goshawk_visual.py","transform":"Staged once-calibrated detailed metre positions and face order. Packed f32 positions, derived flat normals, original per-face RGBA, UV, texture and emissive fields."},"sharedOriginalTextures":tx,"presentation":"Meridian station Showroom. Source-authenticated local 69-piece rounded shimmer. No actor, placement or hull service."})
    };
    out.insert("visual.bin".into(), visual);
    out.insert("VISUAL-PROVENANCE.json".into(), pretty(&report)?);
    Ok(())
}
