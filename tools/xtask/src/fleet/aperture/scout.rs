//! Rebuild the Scout in original metres. Only arch seam points are shared
//! between adjacent supports. Triangle ordering and materials stay intact.
use super::*;
use crate::{station_fit::bounds, studio::definition::parse};
pub(crate) mod cli;
pub(crate) use cli::run;
#[cfg(test)]
mod tests;
const DIR: &str = "integration/sh033-panther-scout";
const PACKAGE: &str = "PANTHER-SCOUT-STUDIO.json";
const FIXTURES: &str = "CLEARANCE-FIXTURES.json";
const SOURCE: &str = "fleet-completion-20261019/batch-01-native-lod/SH033-design.toml";
const SHA: &str = "2bdbe5b0f70a0d0316d8288d73457f96364fdad930fd7b746ce311437dacf435";

fn arches(m: &Mesh, native: bool) -> Result<BTreeMap<usize, String>> {
    let (starts, rings, stride, cuts) = if native {
        ([(36, 64), (92, 160)], 5, 4, [1, 2, 3])
    } else {
        ([(388, 768), (1124, 2216)], 28, 12, [5, 14, 22])
    };
    let mut out = BTreeMap::new();
    let count = 2 * stride * (rings - 1) + 2 * (stride - 2);
    for (side, (vertex, first)) in ["left", "right"].into_iter().zip(starts) {
        for i in first..first + count {
            let mut rows = m.triangles[i].map(|v| v.wrapping_sub(vertex) / stride);
            rows.sort_unstable();
            if rows[2] >= rings
                || rows[2] - rows[0] > 1
                || rows[0] == rows[2] && rows[0] != 0 && rows[0] != rings - 1
            {
                return Err("unexpected arch topology".into());
            }
            let band = cuts.partition_point(|&c| c <= rows[0]);
            out.insert(i, format!("{side}-arch-{band}"));
        }
    }
    Ok(out)
}

fn remap(
    source: &Value,
    names: &[&str],
    slots: &[&str],
    textures: &Value,
    native: bool,
) -> Result<Value> {
    let m = Mesh::new(source, 1.)?;
    let levels = if native {
        json!([188, 320, 14])
    } else {
        json!([2672, 5212, 33])
    };
    let labels = prepare::assign(&m, names, names, &levels)?;
    if source["paletteName"] != "forest-ivory"
        || source["license"] != "MIT"
        || source["appearanceLicense"] != "MIT"
        || array(&source["textures"])?.len() != 3
    {
        return Err("wrong Scout appearance".into());
    }
    for (t, name) in array(&source["textures"])?
        .iter()
        .zip(textures.as_object().ok_or("textures")?.keys())
    {
        if t["asset"] != *name || t["license"] != "MIT" {
            return Err("changed texture order or licence".into());
        }
    }
    let bands = arches(&m, native)?;
    let mut map = BTreeMap::new();
    let mut vertices = vec![];
    let mut triangles = vec![];
    let mut groups = vec![];
    for (k, f) in m.triangles.iter().enumerate() {
        if f[0] == f[1] || f[1] == f[2] || f[2] == f[0] {
            return Err("repeated index".into());
        }
        let label = bands
            .get(&k)
            .map_or(names[usize::from(labels[f[0]])], String::as_str);
        let slot = slots
            .binary_search(&label)
            .map_err(|_| "unknown arch group")?;
        let t = f.map(|i| {
            *map.entry((i, slot)).or_insert_with(|| {
                vertices.push(&source["vertices"][i]);
                groups.push(slot);
                vertices.len() - 1
            })
        });
        triangles.push(t);
    }
    if map.keys().map(|k| k.0).collect::<BTreeSet<_>>().len() != m.points.len()
        || vertices.len() != if native { 212 } else { 2744 }
    {
        return Err("wrong seam coverage".into());
    }
    Ok(json!({"vertices":vertices,"triangles":triangles,"groups":groups}))
}

fn package(base: &Path) -> Result<Value> {
    let profile = parse(include_bytes!("scout/data.json"))?;
    let pins = &profile["pins"];
    let read = |name: &str| stream::pin(&base.join(name), string(&pins[name])?);
    let r = model(&read("resource.toml")?)?;
    let c = model(&read("contract.toml")?)?;
    let a = parse(&read("native-export.json")?)?;
    let licence = String::from_utf8(read("LICENSE")?)?;
    if [&r, &c, &a].iter().any(|x| x["id"] != "SH033")
        || r["name"] != "Panther Scout"
        || r["name"] != c["name"]
        || a["sourcePath"] != SOURCE
        || c["source"]["geometryFile"] != SOURCE
        || a["sourceSHA256"] != SHA
        || c["source"]["geometrySHA256"] != SHA
        || a["coordinateUnits"] != "metres"
        || a["nativeDesign"] != r["nativeDesign"]
        || c["geometry"]["nativeFaceLimit"] != 512
    {
        return Err("changed Scout archive".into());
    }
    let textures = &profile["textures"];
    for (name, pin) in textures.as_object().ok_or("missing textures")? {
        stream::pin(
            &root()
                .join("assets/fleet/sh001")
                .join(format!("{name}.rgba")),
            string(pin)?,
        )?;
    }
    let names = array(&profile["detail"])?
        .iter()
        .map(string)
        .collect::<Result<Vec<_>>>()?;
    let native = array(&profile["native"])?
        .iter()
        .map(|i| Ok(names[index(i)?]))
        .collect::<Result<Vec<_>>>()?;
    let mut slots = names
        .iter()
        .filter(|s| !s.ends_with("-arch"))
        .map(|s| s.to_string())
        .collect::<BTreeSet<_>>();
    for side in ["left", "right"] {
        for i in 0..4 {
            slots.insert(format!("{side}-arch-{i}"));
        }
    }
    let slots = slots.iter().map(String::as_str).collect::<Vec<_>>();
    let detail = remap(&r["design"], &names, &slots, textures, false)?;
    let native = remap(&r["nativeDesign"], &native, &slots, textures, true)?;
    let (palette, uv) = prepare::appearance(&r["design"])?;
    Ok(
        json!({"schema":1,"id":"SH033","name":r["name"],"metresPerUnit":1,"roundingMetres":0.02,"detail":detail,"native":native,"materials":palette,"faceMaterials":r["design"]["faceMaterials"],"faceTextures":uv,
 "engineering":null,"flight":{"maxSpeed":r["game"]["speed"]},"clearances":profile["clearances"],
 "provenance":{"sourceId":"SH033","revision":"a11fe16924d87d06021816f9037952afcbac08db","tree":"68fec574df12ddf74acb14747e0dd6839f478642","sourceHashes":pins,"archiveModelSHA256":SHA,
 "familyActivationSHA256":"82e845ba6b66c3340a766079136be3a0136e58f6287e9d9a380017f3414e4ff0","physicalContractSHA256":"2c68d8d51acdd469faa25124bcc19027aec1a8f747eb267da2e84e5a98e3c027",
 "license":licence,"originalMetresPerUnit":1,"groupNames":slots,"textureHashes":textures}}),
    )
}
fn groups(doc: &Value) -> Result<Vec<Vec<Point>>> {
    let mut out = vec![vec![]; 35];
    for domain in ["detail", "native"] {
        let section = &doc[domain];
        let members = array(&section["groups"])?;
        let points = array(&section["vertices"])?;
        if members.len() != points.len() {
            return Err("missing Scout group".into());
        }
        for (v, id) in points.iter().zip(members) {
            out.get_mut(index(id)?)
                .ok_or("invalid Scout group")?
                .push(point(v)?)
        }
    }
    if out.iter().any(Vec::is_empty) {
        return Err("empty Scout group".into());
    }
    Ok(out)
}
fn fixtures(doc: &Value) -> Result<Value> {
    let pieces = groups(doc)?;
    let boxes = pieces.iter().map(|p| bounds(p)).collect::<Vec<_>>();
    let mut open = doc["clearances"].clone();
    for route in open.as_array_mut().ok_or("missing routes")? {
        let path = bounds(&[point(&route["start"])?, point(&route["end"])?]);
        if path.iter().filter(|[a, b]| a != b).count() != 1 {
            return Err("nonaxial route".into());
        }
        let margin = boxes
            .iter()
            .map(|b| {
                let gap: Point =
                    from_fn(|i| (b[i][0] - path[i][1]).max(path[i][0] - b[i][1]).max(0.));
                gap[0].hypot(gap[1]).hypot(gap[2])
            })
            .fold(f64::INFINITY, f64::min)
            - num(&doc["roundingMetres"])?
            - num(&route["radiusMetres"])?;
        if margin <= 0. {
            return Err("blocked path".into());
        }
        route["provedLowerGapMetres"] = json!(margin);
        route["expectedPassed"] = json!(true);
    }
    let mut solid = vec![];
    for name in [
        "keel",
        "scout-survey-spine",
        "left-scout-sail",
        "right-scout-sail",
    ] {
        let k = array(&doc["provenance"]["groupNames"])?
            .iter()
            .position(|s| s == name)
            .ok_or("missing solid")?;
        let mut centre = [0.; 3];
        for (i, x) in centre.iter_mut().enumerate() {
            *x = real(
                pieces[k]
                    .iter()
                    .map(|v| q(v[i]))
                    .collect::<Result<Vec<_>>>()?
                    .into_iter()
                    .sum(),
            )? / pieces[k].len() as f64
        }
        let [x, y, z] = centre;
        solid.push(json!({"name":name,"start":[x-1.,y,z],"end":[x+1.,y,z],"radiusMetres":0.1,"supportInteriorWitness":centre,"expectedPassed":false}));
    }
    let port = stream::pin(
        &root().join("assets/legacy/sh028.port"),
        "31a7ed33803e78ebbe7bb87c0658e47a786e8bba9107d513b2e534ccd30cf71f",
    )?;
    if &port[..8] != b"MPORT001"
        || port[88..92] != 4u32.to_le_bytes()
        || stream::points(&port[92..])?
            != [
                [-62.32, -50.8, 0.],
                [62.32, -50.8, 0.],
                [62.32, 50.8, 0.],
                [-62.32, 50.8, 0.],
            ]
    {
        return Err("wrong station port".into());
    }
    let b = bounds(&pieces.concat());
    let margins: [f64; 2] =
        from_fn(|i| [62.32, 50.8][i] - (b[i][0].abs().max(b[i][1].abs()) + 0.02));
    let excess = 60. - b[0][0] + 0.02 - 62.32;
    if margins.iter().any(|&x| x <= 0.) || excess <= 0. {
        return Err("unexpected aperture".into());
    }
    Ok(
        json!({"hull":"SH033","roundingMetres":0.02,"openRoutes":open,"solidRoutes":solid,"stationAperture":{"sourceSHA256":sha(&port),"widthMetres":124.64,"heightMetres":101.6,"alignedProjectionMarginMetres":margins,"offsetXMetres":60,"offsetProjectionExcessMetres":excess,"scope":"Projection only; physical SH028 station sweep not yet run"},"scope":"Conservative local AABB gap and actual convex support interior witnesses; Rust clearance validation pending"}),
    )
}

fn crossing(doc: &Value) -> Result<Value> {
    let data = stream::pin(&root().join("assets/legacy/sh028.physics"), newt::STATION)?;
    stream::header(&data, "MPHYS001", [272, 488])?;
    let pieces = groups(doc)?
        .into_iter()
        .map(|g| g.into_iter().map(exact).collect())
        .collect::<Vec<Vec<_>>>();
    let keel = &doc["native"];
    let vertex = point(&keel["vertices"][13])?;
    if vertex != [0., -0.524, 17.]
        || doc["provenance"]["groupNames"][index(&keel["groups"][13])?] != "keel"
    {
        return Err("wrong keel".into());
    }
    let dock = json!({"actorX":69.5,"alignedZ":[137.32,135.32],"lipCentreZ":[154.32,152.32],"nativeGlobalVertex":0,"face":482});
    let r = station(&data, &dock, &pieces, &[exact(vertex)])?;
    let hit = &r["sourceLipWitness"];
    if index(&r["alignedMillimetres"])? < 43000 {
        return Err("Scout separation lost".into());
    }
    Ok(
        json!({"hull":"SH033","stationSHA256":newt::STATION,"packageSHA256":sha(&prepare::encode_line(doc)?),"orientation":"inward: basis (-X,+Y,-Z)","guardMillimetres":21,
 "aligned":{"actorX":0,"actorCentreZ":dock["alignedZ"],"minimumSeparationMillimetres":r["alignedMillimetres"],"expectedClear":true},
 "offsetOpening":{"actorX":69.5,"actorCentreZ":[154.32,154.32],"minimumSeparationMillimetres":r["offsetStartMillimetres"],"expectedClear":true},
 "offsetLipContact":{"actorX":69.5,"actorCentreZ":dock["lipCentreZ"],"stationFace":482,"nativeSupportVertex":13,"nativePointMetres":vertex,"crossingFraction":hit["fraction"],"stationPointMetres":hit["pointMetres"],"barycentrics":hit["barycentrics"],"expectedClear":false},
 "scope":"All 488 original station triangles and every rounded local support tested by exact rational separation; strict actual source vertex/triangle crossing proves contact. No World/native admission."}),
    )
}
