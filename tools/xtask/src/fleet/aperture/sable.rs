//! SH012. A face has one support, but adjacent crescent spans share a seam ring.
use super::*;
use prepare::{early::publish, pins};
use std::path::PathBuf;
mod contact_proof;
pub(in crate::fleet::aperture) use contact_proof::report;
#[cfg(test)]
mod tests;
const MAPS: [&str; 3] = [
    "l337-patrol-diffuse",
    "l337-strike-diffuse",
    "l337-service-details",
];
const PATH: &str = "fleet-completion-20261019/batch-02-native-lod/SH012-design.toml";
const DIGEST: &str = "980854a3c77366b6c0e1d8f559ffcbdad7bbf2fe510988fdd86a380477f6e297";
fn original(base: &Path, hashes: &Value) -> Result<Value> {
    let mut files = Outputs::new();
    for (name, h) in hashes.as_object().ok_or("missing Sable pins")? {
        files.insert(name.clone(), stream::pin(&base.join(name), string(h)?)?);
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let data = &files["native-export.json"];
    let a: Value = serde_json::from_slice(data)?;
    let manifest: Value = serde_json::from_slice(&files["native-export-manifest.json"])?;
    if [&r, &c, &a].iter().any(|m| m["id"] != "SH012")
        || c["name"] != "Sable Liner"
        || r["name"] != c["name"]
        || a["coordinateUnits"] != "metres"
        || c["source"]["geometryFile"] != PATH
        || a["sourcePath"] != PATH
        || c["source"]["geometrySHA256"] != DIGEST
        || a["sourceSHA256"] != DIGEST
        || c["geometry"]["nativeFaceLimit"] != 512
        || a["nativeDesign"] != r["nativeDesign"]
    {
        return Err("invalid Sable originals".into());
    }
    let expected = json!({"bytes":data.len(),"sha256":sha(data),"id":"SH012","file":"SH012.json","sourcePath":PATH,"sourceSHA256":DIGEST});
    let rows = array(&manifest["models"])?
        .iter()
        .filter(|v| v["id"] == "SH012")
        .collect::<Vec<_>>();
    if rows != [&expected] {
        return Err("changed native export manifest".into());
    }
    Ok(r)
}
fn groups(m: &Mesh, [nv, nf, nc]: [usize; 3]) -> Result<Vec<(usize, Vec<usize>)>> {
    let v = m.source;
    if m.points.len() != nv
        || m.triangles.len() != nf
        || v["paletteName"] != "plum-gold"
        || v["license"] != "MIT"
        || v["appearanceLicense"] != "MIT"
        || array(&v["textures"])?
            .iter()
            .map(|v| string(&v["asset"]))
            .collect::<Result<Vec<_>>>()?
            != MAPS
    {
        return Err("invalid Sable topology or presentation".into());
    }
    let mut ids = (0..nv).collect::<Vec<_>>();
    for f in &m.triangles {
        let roots = f.map(|i| prepare::leader(&ids, i));
        let first = roots[0].min(roots[1]).min(roots[2]);
        for i in roots {
            ids[i] = first
        }
    }
    let mut rows = Vec::<(usize, Vec<usize>)>::new();
    for (i, f) in m.triangles.iter().enumerate() {
        let group = prepare::leader(&ids, f[0]);
        if let Some(row) = rows.iter_mut().find(|r| r.0 == group) {
            row.1.push(i)
        } else {
            rows.push((group, vec![i]))
        }
    }
    if rows.len() != nc {
        return Err("wrong Sable connectivity".into());
    }
    Ok(rows)
}
fn segments(
    m: &Mesh,
    indices: &[usize],
    start: usize,
    stride: usize,
    step: usize,
    count: usize,
) -> Result<Vec<Vec<usize>>> {
    let mut parts = vec![vec![]; (count - 1).div_ceil(step)];
    for &i in indices {
        let r = m.triangles[i].map(|j| (j - start) / stride);
        let a = r[0].min(r[1]).min(r[2]);
        let b = r[0].max(r[1]).max(r[2]);
        if b >= count || b - a > 1 {
            return Err("triangle crossed crescent rings".into());
        }
        parts[a.min(count - 2) / step].push(i)
    }
    Ok(parts)
}
fn encode(d: &Mesh, n: &Mesh) -> Result<(Vec<u8>, Vec<Value>)> {
    let paired = BTreeMap::from([
        (0, 0),
        (890, 54),
        (1092, 72),
        (1100, 80),
        (1298, 90),
        (1500, 108),
        (1508, 116),
        (1706, 126),
    ]);
    let mut native = groups(n, [132, 228, 9])?
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    let mut rows = vec![];
    let mut spans = vec![];
    for (start, faces) in groups(d, [2308, 4496, 30])? {
        if start == 194 {
            spans = segments(d, &faces, start, 12, 6, 58)?
        } else {
            rows.push((
                format!("assembly-{start}"),
                faces,
                paired
                    .get(&start)
                    .and_then(|p| native.remove(p))
                    .unwrap_or_default(),
            ))
        }
    }
    let low = segments(n, native.get(&18).ok_or("missing crescent")?, 18, 4, 1, 9)?;
    rows.extend(
        spans
            .into_iter()
            .enumerate()
            .map(|(i, f)| (format!("detailed-crescent-{i}"), f, vec![])),
    );
    rows.extend(
        low.into_iter()
            .enumerate()
            .map(|(i, f)| (format!("native-crescent-{i}"), vec![], f)),
    );
    if rows.len() != 47 {
        return Err("wrong Sable supports".into());
    }
    let mut out = b"MSH12PC1".to_vec();
    out.extend(47u32.to_le_bytes());
    let mut records = vec![];
    let mut assigned = [vec![], vec![]];
    for (name, high, low) in rows {
        let mut ids = BTreeSet::new();
        for (level, indices, m, offset) in [(0, &high, d, 0), (1, &low, n, 2308)] {
            for &i in indices {
                assigned[level].push(i);
                ids.extend(m.triangles[i].map(|j| j + offset))
            }
        }
        if ids.len() < 4 {
            return Err("insufficient points".into());
        }
        records
            .push(json!({"piece":name,"points":ids.len(),"detailedFaces":high,"nativeFaces":low}));
        for i in std::iter::once(ids.len()).chain(ids) {
            out.extend(u32::try_from(i)?.to_le_bytes())
        }
    }
    for (mut ids, m) in assigned.into_iter().zip([d, n]) {
        ids.sort_unstable();
        if ids.into_iter().ne(0..m.triangles.len()) {
            return Err("incomplete face assignment".into());
        }
    }
    Ok((out, records))
}
fn document(v: &Value) -> Result<Vec<u8>> {
    let mut b = serde_json::to_vec_pretty(v)?;
    b.push(b'\n');
    Ok(b)
}
fn rebuild(base: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let hashes = serde_json::from_str(include_str!("sable/pins.json"))?;
    let r = original(base, &hashes)?;
    let (d, n) = (
        Mesh::new(&r["design"], 1.)?,
        Mesh::new(&r["nativeDesign"], 1.)?,
    );
    if ["faceMaterials", "faceTextures"]
        .iter()
        .any(|k| d.source[k].as_array().map(Vec::len) != Some(4496))
    {
        return Err("missing appearance".into());
    }
    let (pieces, records) = encode(&d, &n)?;
    let (points, faces) = geometry(&[&d, &n], "MSH012V1")?;
    let mut files = vec![
        ("source.vertices".into(), points),
        ("source-triangles.bin".into(), faces),
        ("piece-indices.bin".into(), pieces),
        ("PIECES.json".into(), document(&json!(records))?),
        ("visual.bin".into(), d.visual("SBLRVIZ1", false, false)?),
    ];
    let info = json!({"id":"SH012","name":"Sable Liner","legacyRevision":"a11fe16924d87d06021816f9037952afcbac08db","scaleMetresPerSourceUnit":1,"originalNativeFaceLimit":512,
        "detailed":{"vertices":2308,"faces":4496,"components":30},"native":{"vertices":132,"faces":228,"components":9},"pieces":records.len(),"roundingMetres":0.02,"palette":"plum-gold","textures":MAPS,"visualUntexturedSlot":u32::MAX,"inputs":hashes,"outputs":pins(&files)});
    files.push(("SOURCE-GEOMETRY.json".into(), document(&info)?));
    Ok(files.into_iter().map(|(k, v)| (base.join(k), v)).collect())
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (base, flags) = match args {
        [flag, path, rest @ ..] if flag == "--assets" => (std::path::absolute(path)?, rest),
        _ => (root().join("assets/fleet/sh012"), args),
    };
    if !flags.is_empty() && flags != ["--check"] {
        return Err("expected --check".into());
    }
    publish(&rebuild(&base)?, !flags.is_empty())
}
