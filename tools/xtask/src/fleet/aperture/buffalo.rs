//! Corrected Buffalo hulls share their component layout and support proof.
use super::*;
use crate::station_fit::bounds;
use prepare::{early::publish, pins};
use std::path::PathBuf;
mod plinth;
#[cfg(test)]
mod tests;
fn layout() -> Result<(Vec<String>, Vec<u8>)> {
    let mut names = vec![];
    let mut membership = vec![u8::MAX; 2336];
    let mut piece = |name: String, detail: Range<usize>, native: Range<usize>| -> Result<()> {
        let slot = u8::try_from(names.len())?;
        for i in detail.chain(native.map(|i| 2056 + i)) {
            if std::mem::replace(&mut membership[i], slot) != u8::MAX {
                return Err("duplicate Buffalo support".into());
            }
        }
        names.push(name);
        Ok(())
    };
    for (s, d, n) in [("left", 0, 0), ("middle", 568, 52), ("right", 1136, 92)] {
        piece(format!("{s}-drum"), d..d + 120, n..n + 40)?;
        for i in 0..12 {
            let a = d + 120 + 36 * i;
            piece(format!("{s}-detailed-well-{i}"), a..a + 36, 0..0)?;
        }
        for i in 0..2 {
            let a = d + 552 + 8 * i;
            piece(format!("{s}-strut-{i}"), a..a + 8, 0..0)?;
        }
    }
    piece("left-native-well".into(), 0..0, 40..52)?;
    piece("right-native-well".into(), 0..0, 132..144)?;
    piece("command-deck".into(), 1704..1712, 144..152)?;
    piece("short-cabin".into(), 1712..1832, 152..192)?;
    piece("cabin-front-frame".into(), 1832..1840, 192..200)?;
    for (s, d, n) in [("left", 1840, 200), ("right", 1944, 236)] {
        piece(format!("{s}-thruster-bracket"), d..d + 8, n..n + 8)?;
        piece(format!("{s}-thruster-case"), d + 8..d + 56, n + 8..n + 24)?;
        piece(
            format!("{s}-thruster-recess"),
            d + 56..d + 104,
            n + 24..n + 36,
        )?;
    }
    piece("short-opaque-plinth".into(), 2048..2056, 272..280)?;
    if membership.contains(&u8::MAX) || names.len() != 57 {
        return Err("incomplete support layout".into());
    }
    Ok((names, membership))
}
const MAPS: [&str; 3] = [
    "l337-patrol-diffuse",
    "l337-strike-diffuse",
    "l337-service-details",
];
fn dimensions(
    mesh: &Mesh,
    groups: &[u8],
    [nv, nf, nc]: [usize; 3],
    calibration: f64,
    length: f64,
) -> Result<Value> {
    let s = mesh.source;
    let maps = array(&s["textures"])?
        .iter()
        .map(|v| string(&v["asset"]))
        .collect::<Result<Vec<_>>>()?;
    if mesh.points.len() != nv
        || mesh.triangles.len() != nf
        || s["paletteName"] != "cream-maroon"
        || s["license"] != "MIT"
        || s["appearanceLicense"] != "MIT"
        || maps != MAPS
        || array(&s["faceMaterials"])?.len() != nf
        || array(&s["faceTextures"])?.len() != nf
        || !string(&s["source"])?.contains(&format!("{calibration}metres/sourceunit"))
    {
        return Err("changed corrected geometry".into());
    }
    let mut parent = (0..nv).collect::<Vec<_>>();
    for (i, &[a, b, c]) in mesh.triangles.iter().enumerate() {
        if groups[a] != groups[b]
            || groups[b] != groups[c]
            || index(&s["faceTextures"][i]["texture"])? >= 3
        {
            return Err("split component or invalid texture".into());
        }
        let a = prepare::leader(&parent, a);
        for j in [b, c] {
            let r = prepare::leader(&parent, j);
            parent[r] = a;
        }
    }
    let b = bounds(&mesh.points);
    if b[2][1] - b[2][0] != length
        || parent.iter().enumerate().filter(|&(i, &v)| i == v).count() != nc
    {
        return Err("changed length or connectivity".into());
    }
    Ok(json!({"vertices":nv,"faces":nf,"components":nc,"bounds":[b.map(|v|v[0]),b.map(|v|v[1])]}))
}
fn document(v: &Value) -> Result<Vec<u8>> {
    let mut data = serde_json::to_vec_pretty(v)?;
    data.push(b'\n');
    Ok(data)
}
fn rebuild(id: &str, base: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let spec: Value = serde_json::from_str(include_str!("buffalo/pins.json"))?;
    let hashes = &spec[id];
    let mut raw = Outputs::new();
    for (k, h) in hashes.as_object().ok_or("missing Buffalo source pins")? {
        raw.insert(k.clone(), stream::pin(&base.join(k), string(h)?)?);
    }
    let (label, scale, length, magic) = match id {
        "sh013" => ("Buffalo", 23.75, 76., "BUFLVIZ1"),
        "sh014" => (
            "Buffalo Mk II",
            33.212560386473434,
            110.00000000000001,
            "BM2LVIZ1",
        ),
        _ => return Err("not a Buffalo".into()),
    };
    let hull = id.to_ascii_uppercase();
    let source = model(&raw["resource.toml"])?;
    let contract = model(&raw["contract.toml"])?;
    let archive: Value = serde_json::from_slice(&raw["pre-correction-native-export.json"])?;
    if [&source, &contract, &archive]
        .iter()
        .any(|m| m["id"] != hull)
        || source["name"] != label
        || contract["name"] != label
        || archive["sourceSHA256"] != contract["source"]["geometrySHA256"]
        || array(&archive["nativeDesign"]["faces"])?.len() != 928
        || contract["geometry"]["nativeFaceLimit"] != 512
    {
        return Err("wrong Buffalo originals".into());
    }
    let (names, groups) = layout()?;
    let d = Mesh::new(&source["design"], 1.)?;
    let n = Mesh::new(&source["nativeDesign"], 1.)?;
    let detail = dimensions(&d, &groups[..2056], [2056, 3460, 163], scale, length)?;
    let mut native = dimensions(&n, &groups[2056..], [280, 500, 15], scale, length)?;
    native["faceLimit"] = json!(512);
    let (v, f) = geometry(&[&d, &n], &format!("M{hull}V1"))?;
    let mut files = vec![
        ("source.vertices".into(), v),
        ("source-triangles.bin".into(), f),
        ("source-piece-membership.bin".into(), groups),
        ("visual.bin".into(), d.visual(magic, false, false)?),
    ];
    if id == "sh014" {
        files.push(("native-visual.bin".into(), n.visual(magic, false, false)?))
    }
    files.push((
        "PIECES.json".into(),
        document(&json!({"pieces":names,"roundingMetres":0.02}))?,
    ));
    let info = json!({"id":hull,"name":label,"legacyRevision":"a11fe16924d87d06021816f9037952afcbac08db","source":"Corrected original resource with short opaque plinth and lowered bridge.","authoringMetresPerOriginalUnit":scale,"runtimeScaleForBundledGeometry":1,
       "details":detail,"native":native,"archivedNative":{"file":"pre-correction-native-export.json","faces":928,"role":"provenance"},"textures":MAPS,"pins":hashes,"outputs":pins(&files)});
    files.push(("SOURCE-GEOMETRY.json".into(), document(&info)?));
    Ok(files.into_iter().map(|(k, v)| (base.join(k), v)).collect())
}
pub(crate) fn run(id: &str, args: &[String]) -> Result<()> {
    let (base, flags) = match args {
        [flag, path, rest @ ..] if flag == "--assets" => (std::path::absolute(path)?, rest),
        _ => (root().join("assets/fleet").join(id), args),
    };
    if !flags.is_empty() && flags != ["--check"] {
        return Err("expected --check".into());
    }
    publish(&rebuild(id, &base)?, !flags.is_empty())
}
pub(super) fn contact_report(id: &str, data: &Value) -> Result<Value> {
    let read = |path: &str| stream::pin(&root().join(path), string(&data["sourcePins"][path])?);
    let input = |name: &str| read(&format!("assets/fleet/{id}/{name}"));
    let points = stream::points(&input("source.vertices")?[16..])?
        .into_iter()
        .map(exact)
        .collect::<Vec<_>>();
    let groups = input("source-piece-membership.bin")?;
    if points.len() != 2336 || groups.len() != 2336 || data["paddingMetres"] != 0.021 {
        return Err("wrong point count or guard".into());
    }
    let mut pieces = vec![vec![]; 57];
    for (&g, p) in groups.iter().zip(&points) {
        pieces
            .get_mut(usize::from(g))
            .ok_or("invalid support")?
            .push(p.clone())
    }
    let gaps = array(&data["corridors"])?
        .iter()
        .map(|v| clearance(v, &pieces))
        .collect::<Result<Vec<_>>>()?;
    let (minimum, aligned) = if id == "sh013" {
        (1650, 26900)
    } else {
        (2200, 11800)
    };
    let rim = &data["rim"];
    if gaps.len() != 2
        || gaps.iter().any(|&v| v < minimum)
        || floats(points[index(&rim["sourceVertex"])?].clone())? != point(&rim["metres"])?
    {
        return Err("lost drum or corridor".into());
    }
    let dock = station(
        &read("assets/legacy/sh028.physics")?,
        &data["station"],
        &pieces,
        &points,
    )?;
    if index(&dock["alignedMillimetres"])? < aligned {
        return Err("lost alignment".into());
    }
    let plinth = plinth::verify(
        id,
        &model(&input("resource.toml")?)?,
        &points,
        &data["plinth"],
    )?;
    Ok(
        json!({"corridorClearanceMillimetres":gaps,"lipStartClearanceMillimetres":dock["offsetStartMillimetres"],"alignedClearanceMillimetres":dock["alignedMillimetres"],"sourceLipWitness":dock["sourceLipWitness"],"plinth":plinth}),
    )
}
