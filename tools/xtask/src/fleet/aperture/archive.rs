//! Engineering-bound Mole Miner and Crow Prototype source meshes.
use super::*;
use crate::station_fit::bounds;
use prepare::{early::publish, pins};
use std::path::PathBuf;
#[cfg(test)]
mod tests;
pub(super) const MAPS: [&str; 3] = [
    "l337-patrol-diffuse",
    "l337-strike-diffuse",
    "l337-service-details",
];
fn spec(id: &str) -> Result<Value> {
    if id == "sh018" {
        return Ok(serde_json::from_str(include_str!("onager/spec.json"))?);
    }
    let data: Value = serde_json::from_str(include_str!("archive/spec.json"))?;
    Ok(data.get(id).ok_or("unknown archived hull")?.clone())
}
fn original(id: &str, dir: &Path, p: &Value) -> Result<(Value, Value)> {
    let mut files = Outputs::new();
    for (name, h) in p["pins"].as_object().ok_or("missing pins")? {
        files.insert(name.clone(), stream::pin(&dir.join(name), string(h)?)?);
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let a: Value = serde_json::from_slice(&files["native-export.json"])?;
    let e: Value = serde_json::from_slice(&files["engineering.json"])?;
    let digest = if id == "sh023" {
        let next: Value = serde_json::from_slice(&files["native-successor.json"])?;
        if next["id"] != "SH023"
            || next["ownershipSHA256"] != e["componentSourceSHA256"]
            || a["sourcePath"] != p["successor"]
            || a["sourceSHA256"] != p["pins"]["native-successor.json"]
            || r["nativeDesign"] != next["nativeDesign"]
            || a["nativeDesign"] != next["nativeDesign"]
            || array(&a["nativeDesign"]["faces"])?.len() != 512
        {
            return Err("wrong Peregrine successor".into());
        }
        validate_successor(&Mesh::new(&r["nativeDesign"], 1.)?, array(&next["parts"])?)?;
        next["originalSourceSHA256"].clone()
    } else {
        a["sourceSHA256"].clone()
    };
    if [&r, &c, &a, &e]
        .iter()
        .any(|v| v["id"] != id.to_ascii_uppercase())
        || r["name"] != p["name"]
        || c["name"] != r["name"]
        || e["contractSHA256"] != p["pins"]["contract.toml"]
        || c["source"]["geometrySHA256"] != digest
        || e["detailedSourceSHA256"] != digest
        || e["metresPerSourceUnitExact"] != p["scale"]
        || e["metresPerSourceUnit"] != p["ratio"]
        || num(&e["targetDetailedLengthMetres"])? != num(&p["length"])?
        || e["sourceOriginUnchanged"] != true
        || c["geometry"]["nativeFaceLimit"] != 512
        || (id != "sh023" && array(&a["nativeDesign"]["faces"])?.len() <= 512)
        || [
            "vertices",
            "faces",
            "faceMaterials",
            "materials",
            "faceTextures",
            "textures",
        ]
        .iter()
        .any(|&k| a["nativeDesign"][k] != r["nativeDesign"][k])
    {
        return Err("wrong original lineage or calibration".into());
    }
    Ok((r, e))
}
pub(super) fn measure(m: &Mesh, p: &Value, lod: &str) -> Result<Value> {
    let s = m.source;
    let counts = &p[lod];
    let b = bounds(&m.points);
    if counts[0] != m.points.len()
        || counts[1] != m.triangles.len()
        || s["paletteName"] != p["palette"]
        || s["license"] != "MIT"
        || s["appearanceLicense"] != "MIT"
        || array(&s["textures"])?
            .iter()
            .map(|t| string(&t["asset"]))
            .collect::<Result<Vec<_>>>()?
            != MAPS
        || (b[2][1] - b[2][0] - num(&p["length"])?).abs() > 1e-12
    {
        return Err("wrong archived dimensions or appearance".into());
    }
    Ok(
        json!({"vertices":counts[0],"faces":counts[1],"components":counts[2],"bounds":[b.map(|v|v[0]),b.map(|v|v[1])]}),
    )
}
pub(super) fn components(m: &Mesh) -> Vec<Vec<usize>> {
    let mut parent = (0..m.points.len()).collect::<Vec<_>>();
    for &[a, b, c] in &m.triangles {
        let first = prepare::leader(&parent, a);
        for i in [b, c] {
            let k = prepare::leader(&parent, i);
            parent[k] = first;
        }
    }
    let mut slots = BTreeMap::new();
    let mut parts = vec![];
    for i in 0..parent.len() {
        let slot = *slots.entry(prepare::leader(&parent, i)).or_insert_with(|| {
            parts.push(Vec::new());
            parts.len() - 1
        });
        parts[slot].push(i);
    }
    parts
}
type Groups = Vec<(String, Vec<usize>)>;
fn partition(d: &Mesh, n: &Mesh, p: &Value, engineering: &Value) -> Result<Groups> {
    let detail = components(d);
    let native = components(n);
    let stock = array(&engineering["stockComponents"])?;
    if p["detail"][2] != detail.len()
        || p["native"][2] != native.len()
        || stock.len() != detail.len()
    {
        return Err("changed component inventory".into());
    }
    let mut named = BTreeMap::new();
    let mut primary = BTreeMap::new();
    let mut parts = Groups::new();
    let mut first = 0;
    for (i, (ids, row)) in detail.iter().zip(stock).enumerate() {
        let count = index(&row["faceCount"])?;
        let end = first + count;
        if row["index"] != i
            || row["faceStart"] != first
            || d.triangles
                .get(first..end)
                .ok_or("invalid span")?
                .iter()
                .flatten()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .ne(ids.iter().copied())
        {
            return Err("changed engineering component range".into());
        }
        first = end;
        let name = string(&row["name"])?;
        if name == "boring head collar" {
            if ids.len() != 576 || ids.windows(2).any(|pair| pair[1] != pair[0] + 1) {
                return Err("changed angular grid".into());
            }
            let mut start = 0;
            for (s, step) in array(&p["steps"])?.iter().enumerate() {
                let end = start + index(step)?;
                let group = (start..=end)
                    .flat_map(|angle| ids[angle % 48 * 12..angle % 48 * 12 + 12].iter().copied())
                    .collect();
                parts.push((format!("boring-head-collar-{i}-sector-{s}"), group));
                start = end
            }
            if start != 48 {
                return Err("incomplete collar".into());
            }
        } else if let Some((parent, _)) = name.rsplit_once("/recess-service-strut-") {
            let j: usize = *named.get(parent).ok_or("unknown strut parent")?;
            parts[j].1.extend(ids);
        } else {
            named.insert(name, parts.len());
            primary.insert(i, parts.len());
            parts.push((format!("{i}:{name}"), ids.clone()))
        }
    }
    if first != d.triangles.len() {
        return Err("unbound detailed faces".into());
    }
    for (i, ids) in native.iter().enumerate() {
        let slot = if let Some(value) = p["paired"].get(i.to_string()) {
            let pair = index(value)?;
            if ids
                .iter()
                .any(|&j| !detail[pair].iter().any(|&k| d.points[k] == n.points[j]))
            {
                return Err("changed coarse source".into());
            }
            *primary.get(&pair).ok_or("unknown assembly")?
        } else {
            parts.push((format!("native-service-well-{i}"), vec![]));
            parts.len() - 1
        };
        parts[slot].1.extend(ids.iter().map(|v| v + d.points.len()));
    }
    if parts.len() != index(&p["count"])? {
        return Err("wrong number of supports".into());
    }
    for (_, ids) in &mut parts {
        ids.sort_unstable()
    }
    Ok(parts)
}
fn membership(
    groups: &Groups,
    faces: impl Iterator<Item = [usize; 3]>,
    len: usize,
    overlap: bool,
) -> Result<Vec<u8>> {
    let mut owners = vec![BTreeSet::new(); len];
    let mut data = vec![];
    for (i, (_, ids)) in groups.iter().enumerate() {
        if overlap && ids.len() < 4 {
            return Err("small support".into());
        }
        for &v in ids {
            let slots = owners.get_mut(v).ok_or("invalid support id")?;
            if !slots.insert(u8::try_from(i)?) || (!overlap && slots.len() != 1) {
                return Err("duplicate assignment".into());
            }
        }
        if overlap {
            for &v in std::iter::once(&ids.len()).chain(ids) {
                data.extend(u16::try_from(v)?.to_le_bytes())
            }
        }
    }
    if owners.iter().any(BTreeSet::is_empty) {
        return Err("unassigned vertex".into());
    }
    for [a, b, c] in faces {
        if !owners[a]
            .iter()
            .any(|i| owners[b].contains(i) && owners[c].contains(i))
        {
            return Err("face crosses support seam".into());
        }
    }
    if !overlap {
        data.extend(owners.into_iter().flatten())
    }
    Ok(data)
}
pub(super) fn document(data: &Value) -> Result<Vec<u8>> {
    let mut out = serde_json::to_vec_pretty(data)?;
    out.push(b'\n');
    Ok(out)
}
fn rebuild(id: &str, base: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    if id == "sh018" {
        return onager::rebuild(base, &spec(id)?);
    }
    let p = spec(id)?;
    let (r, e) = original(id, base, &p)?;
    let scale = num(&p["ratio"])?;
    let d = Mesh::new(&r["design"], scale)?;
    let n = Mesh::new(&r["nativeDesign"], scale)?;
    let detail = measure(&d, &p, "detail")?;
    let mut native = measure(&n, &p, "native")?;
    native["faceLimit"] = json!(512);
    if id == "sh023" {
        native["faceLimitStatus"] = json!("ORIGINAL_AT_LIMIT");
        native["successor"] = p["successor"].clone()
    } else {
        native["faceLimitStatus"] = json!("ORIGINAL_EXCEEDS_LIMIT");
    }
    let groups = partition(&d, &n, &p, &e)?;
    let names = groups.iter().map(|(name, _)| name).collect::<Vec<_>>();
    let overlap = id == "sh016";
    let hull = id.to_ascii_uppercase();
    let members = membership(
        &groups,
        d.triangles
            .iter()
            .copied()
            .chain(n.triangles.iter().map(|f| f.map(|i| i + d.points.len()))),
        d.points.len() + n.points.len(),
        overlap,
    )?;
    let (points, faces) = geometry(&[&d, &n], &format!("M{hull}V1"))?;
    let magic = string(&p["visual"])?;
    let mut outputs = vec![
        ("source.vertices".into(), points),
        ("source-triangles.bin".into(), faces),
        ("source-piece-membership.bin".into(), members),
        (
            "PIECES.json".into(),
            document(&json!({"pieces":names,"roundingMetres":0.02}))?,
        ),
        ("visual.bin".into(), d.visual(magic, false, false)?),
        ("native-visual.bin".into(), n.visual(magic, false, false)?),
    ];
    let encoding = if overlap {
        "u16 little endian count, then source ids per support"
    } else {
        "one u8 support index per source vertex"
    };
    let info = json!({"id":hull,"name":p["name"],"legacyRevision":"a11fe16924d87d06021816f9037952afcbac08db","metresPerSourceUnit":p["scale"],"sourceOriginUnchanged":true,"detail":detail,"native":native,
        "shapePieces":groups.len(),"membershipEncoding":encoding,"textures":MAPS,"pins":p["pins"],"outputs":pins(&outputs)});
    outputs.push(("SOURCE-GEOMETRY.json".into(), document(&info)?));
    Ok(outputs
        .into_iter()
        .map(|(k, v)| (base.join(k), v))
        .collect())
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
// The collar overlaps at sector boundaries. Keep every point in each
// support, and a representative owner for the two solid contact probes.
pub(super) fn collars(raw: &[u8], points: &[P], pieces: &mut [Vec<P>]) -> Result<Vec<u8>> {
    if !raw.len().is_multiple_of(2) {
        return Err("odd support length".into());
    }
    let mut words = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&w| usize::from(u16::from_le_bytes(w)));
    let mut owners = vec![u8::MAX; points.len()];
    for (slot, piece) in pieces.iter_mut().enumerate() {
        let count = words.next().ok_or("missing collar sector")?;
        let mut seen = BTreeSet::new();
        for i in words.by_ref().take(count) {
            piece.push(points.get(i).ok_or("missing collar vertex")?.clone());
            owners[i] = u8::try_from(slot)?;
            seen.insert(i);
        }
        if count < 4 || seen.len() != count {
            return Err("invalid sector".into());
        }
    }
    if words.next().is_some() || owners.contains(&u8::MAX) {
        return Err("invalid collar inventory".into());
    }
    Ok(owners)
}
fn validate_successor(mesh: &Mesh, rows: &[Value]) -> Result<()> {
    let groups = components(mesh);
    if groups.len() != rows.len() {
        return Err("wrong native part count".into());
    }
    let mut first = 0;
    for (i, (row, ids)) in rows.iter().zip(groups).enumerate() {
        let start = index(&row["vertexStart"])?;
        let end = first + index(&row["faceCount"])?;
        if row["index"] != i
            || row["faceStart"] != first
            || ids
                .iter()
                .copied()
                .ne(start..start + index(&row["vertexCount"])?)
            || mesh
                .triangles
                .get(first..end)
                .ok_or("invalid native span")?
                .iter()
                .flatten()
                .copied()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .ne(ids)
        {
            return Err("changed native successor face range".into());
        }
        first = end;
    }
    if first != mesh.triangles.len() {
        return Err("unbound native faces".into());
    }
    Ok(())
}
