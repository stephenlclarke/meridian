//! Reconstruct the metre-calibrated Zebu and Serval packages from the two original meshes.
use super::*;
use prepare::{
    appearance,
    early::{publish, vulture::routes::hit},
    encode_line,
};
use std::io::Write;
use std::path::PathBuf;
mod station;
mod studio;
#[cfg(test)]
mod tests;

fn ensure(ok: bool, why: &str) -> Result<()> {
    if !ok {
        return Err(why.to_owned().into());
    }
    Ok(())
}
fn speed(resource: &[u8], contract: &[u8], serval: bool) -> Result<()> {
    let desired = if serval { "43.6" } else { "33" };
    for (bytes, key) in [(resource, "speed"), (contract, "maxSpeed")] {
        let value = std::str::from_utf8(bytes)?
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(name, _)| name.trim() == key)
            .ok_or("missing authored speed")?
            .1
            .trim();
        let canonical = if value.contains('.') {
            value.trim_end_matches('0').trim_end_matches('.')
        } else {
            value
        };
        ensure(canonical == desired, "changed authored decimal speed")?;
    }
    ensure(
        model(contract)?["geometry"]["nativeFaceLimit"] == 512,
        "native budget",
    )
}
fn authenticated(base: &Path, s: &Value, z: bool) -> Result<(Value, String)> {
    let pins = &s["pins"];
    let mut raw = Outputs::new();
    for (k, v) in pins.as_object().ok_or("input pins")? {
        raw.insert(k.clone(), stream::pin(&base.join(k), string(v)?)?);
    }
    for (k, v) in s["texture_pins"].as_object().ok_or("map pins")? {
        let path = root().join("assets/fleet/sh001").join(format!("{k}.rgba"));
        ensure(
            stream::pin(&path, string(v)?)?.len() == 4194304,
            "shared map size",
        )?;
    }
    speed(&raw["resource.toml"], &raw["contract.toml"], !z)?;
    let resource = model(&raw["resource.toml"])?;
    let contract = model(&raw["contract.toml"])?;
    let [export, physical, dry] = [
        "native-export.json",
        "engineering-budget.json",
        "finite-dry-reference.json",
    ]
    .map(|k| serde_json::from_slice::<Value>(&raw[k]));
    let (e, p, d) = (export?, physical?, dry?);
    ensure(
        [&e, &p, &d, &resource, &contract]
            .iter()
            .all(|v| v["id"] == s["id"])
            && [&d, &resource, &contract]
                .iter()
                .all(|v| v["name"] == s["name"])
            && [&e, &p, &d]
                .iter()
                .all(|v| v["coordinateUnits"] == "metres")
            && num(&p["metresPerSourceUnit"])? == 1.
            && num(&d["metresPerSourceUnit"])? == 1.,
        "identity or scale",
    )?;
    ensure(
        e["sourcePath"] == s["native_path"]
            && e["sourcePath"] == contract["source"]["geometryFile"]
            && e["sourceSHA256"] == s["native_sha"]
            && e["sourceSHA256"] == contract["source"]["geometrySHA256"]
            && e["sourceSHA256"] == d["nativeSourceSHA256"]
            && e["nativeDesign"] == resource["nativeDesign"]
            && (z || (d["nativeVertices"] == 128 && d["nativeTriangles"] == 224)),
        "original native mesh",
    )?;
    let mass = if z { 64051. } else { 23775. };
    ensure(
        d["emptyStateOnly"] == true
            && [
                "operatingAuthorityGranted",
                "nativeEvidenceQualified",
                "peopleOrFuelCargoEquipmentGranted",
            ]
            .iter()
            .all(|&k| d[k] == false)
            && num(&d["emptyDryReference"]["massKg"])? == mass
            && num(&p["dryMassKilograms"])? == mass
            && d["r3SHA256"] == pins["contract.toml"]
            && d["resourceSHA256"] == pins["resource.toml"]
            && d["engineeringSHA256"] == pins["engineering-budget.json"],
        "finite dry authority",
    )?;
    Ok((
        resource,
        String::from_utf8(raw.remove("LICENSE").ok_or("missing licence")?)?,
    ))
}
fn labels(m: &Mesh, s: &Value, lod: usize, z: bool) -> Result<Vec<u8>> {
    let groups = archive::components(m);
    let mesh = m.source;
    ensure(
        s["counts"][lod] == json!([m.points.len(), m.triangles.len(), groups.len()])
            && groups.len() == array(&s["parts"][lod])?.len(),
        "source counts",
    )?;
    ensure(
        mesh["paletteName"] == if z { "sand-maroon" } else { "slate-orange" }
            && mesh["license"] == "MIT"
            && mesh["appearanceLicense"] == "MIT"
            && array(&mesh["textures"])?
                .iter()
                .all(|t| t["repeat"] == true && t["license"] == "MIT")
            && array(&mesh["textures"])?
                .iter()
                .map(|t| &t["asset"])
                .eq(array(&s["texture_names"])?)
            && array(&mesh["faceMaterials"])?.len() == m.triangles.len()
            && array(&mesh["faceTextures"])?.len() == m.triangles.len(),
        "source appearance",
    )?;
    let mut out = vec![u8::MAX; m.points.len()];
    for (i, ids) in groups.into_iter().enumerate() {
        let label = array(&s["names"])?
            .iter()
            .position(|n| *n == s["parts"][lod][i])
            .ok_or("unknown support")?;
        for j in ids {
            out[j] = u8::try_from(label)?;
        }
    }
    ensure(
        m.triangles
            .iter()
            .all(|&[a, b, c]| a != b && b != c && c != a && out[a] == out[b] && out[b] == out[c]),
        "triangle crosses supports",
    )?;
    Ok(out)
}
fn bounds(pts: &[Point]) -> [Point; 2] {
    [
        from_fn(|i| pts.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)),
        from_fn(|i| pts.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max)),
    ]
}
fn witnesses(s: &Value, z: bool, d: &Mesh, n: &Mesh, ids: &[u8]) -> Result<Value> {
    let mut groups = vec![vec![]; if z { 24 } else { 23 }];
    for (&i, &p) in ids.iter().zip(d.points.iter().chain(&n.points)) {
        groups.get_mut(i as usize).ok_or("invalid support")?.push(p)
    }
    ensure(groups.iter().all(|g| !g.is_empty()), "missing support")?;
    let boxes = groups.iter().map(|g| bounds(g)).collect::<Vec<_>>();
    let path = |r: &Value| -> Result<[Point; 2]> { Ok([point(&r["start"])?, point(&r["end"])?]) };
    let mut opens = vec![];
    let mut contacts = vec![];
    for r in array(&s["opens"])? {
        let [a, b] = bounds(&path(r)?);
        let radius = num(&r["radiusMetres"])?;
        let gap = boxes
            .iter()
            .map(|[lo, hi]| {
                (0..3)
                    .map(|i| (lo[i] - b[i]).max(a[i] - hi[i]))
                    .fold(0., f64::max)
                    - 0.02
                    - radius
            })
            .fold(f64::INFINITY, f64::min);
        let net = format!("{:.6}", gap - 0.001).parse::<f64>()?;
        ensure(net > 0., "obstructed channel")?;
        opens.push(json!({"route":r,"conservativeNetClearanceMetres":net}));
    }
    for r in array(&s["contacts"])? {
        let mut row = json!({"route":r});
        for (key, m) in [
            (if z { "detailFirstHit" } else { "detailed" }, d),
            (
                if z {
                    "nativeFirstHit"
                } else {
                    "archivedNative"
                },
                n,
            ),
        ] {
            let v = hit(m, path(r)?)?;
            let t = num(&v["fraction"])?;
            ensure(
                t.min(1. - t) > 0.01 && point(&v["barycentric"])?.iter().all(|&x| x > 0.01),
                "grazing contact",
            )?;
            row[key] = v;
        }
        contacts.push(row);
    }
    Ok(if z {
        json!({"schema":1,"id":"SH036","roundingMetres":0.02,"method":"Axis support separation, including sphere radius, rounding and 1 mm guard; contact centreline crosses interior of original triangles in each LOD.","clearances":opens,"contacts":contacts})
    } else {
        json!({"openings":opens,"contacts":contacts})
    })
}
fn rebuild(base: &Path, dir: &Path, s: &Value, z: bool) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let (r, licence) = authenticated(base, s, z)?;
    let d = Mesh::new(&r["design"], 1.)?;
    let n = Mesh::new(&r["nativeDesign"], 1.)?;
    let dg = labels(&d, s, 0, z)?;
    let ng = labels(&n, s, 1, z)?;
    let ids = [dg.as_slice(), ng.as_slice()].concat();
    let (points, faces) = geometry(&[&d, &n], if z { "MSH036V1" } else { "MSH041V1" })?;
    let magic = if z { "ZEBUVIZ1" } else { "SERVVIZ1" };
    let streams = vec![
        ("source.vertices".to_owned(), points),
        ("source-triangles.bin".into(), faces),
        ("source-piece-membership.bin".into(), ids.clone()),
        (
            "PIECES.json".into(),
            encode_line(&json!({"pieces":s["names"],"roundingMetres":0.02}))?,
        ),
        ("visual.bin".into(), d.visual(magic, false, false)?),
        ("native-visual.bin".into(), n.visual(magic, false, false)?),
    ];
    let mut info = json!({"sourceId":s["id"],"revision":s["revision"],"sourcePaths":s["paths"],"sourceHashes":s["pins"],"derivedHashes":prepare::pins(&streams),"originalMetresPerUnit":1,"approvedNativeSource":s["native_path"],"approvedNativeSHA256":s["native_sha"]});
    if z {
        info["license"] = json!(licence);
        info["physicalStatus"] =
            json!("authored empty-dry references only; no operational qualification");
    } else {
        info["physicalStatus"] =
            json!("authored empty-dry references only; no operating authority");
        info["license"] = json!(licence);
    }
    let level = |mesh: &Mesh, g: &[u8]| json!({"vertices":mesh.source["vertices"],"triangles":mesh.source["faces"],"groups":g});
    let (mats, maps) = appearance(d.source)?;
    let def = json!({"schema":1,"id":s["id"],"name":s["name"],"metresPerUnit":1,"roundingMetres":0.02,"detail":level(&d,&dg),"native":level(&n,&ng),"materials":mats,"faceMaterials":d.source["faceMaterials"],"faceTextures":maps,"engineering":null,"flight":{"maxSpeed":r["game"]["speed"]},"clearances":s["opens"],"provenance":info});
    let mut summary = json!({"id":s["id"],"name":s["name"]});
    for (i, m) in [&d, &n].into_iter().enumerate() {
        let mut level = json!({"vertices":m.points.len(),"faces":m.triangles.len(),"components":s["counts"][i][2]});
        level[if z { "bounds" } else { "boundsMetres" }] = json!(bounds(&m.points));
        if i == 1 {
            level["faceLimit"] = json!(512);
        }
        summary[if i == 1 {
            "native"
        } else if z {
            "detail"
        } else {
            "detailed"
        }] = level;
    }
    summary[if z { "pieces" } else { "supportGroups" }] = json!(array(&s["names"])?.len());
    summary["provenance"] = info;
    let mut files = streams
        .into_iter()
        .map(|(k, v)| (base.join(k), v))
        .collect::<Vec<_>>();
    files.push((base.join("SOURCE-GEOMETRY.json"), encode_line(&summary)?));
    files.push((dir.join(studio::file(z)), encode_line(&def)?));
    files.push((
        dir.join("CONTACT-WITNESSES.json"),
        encode_line(&witnesses(s, z, &d, &n, &ids)?)?,
    ));
    Ok(files)
}
fn spec(id: &str) -> Result<Value> {
    let specs: Value = serde_json::from_str(include_str!("pair/spec.json"))?;
    Ok(specs[id].clone())
}
pub(crate) fn run(id: &str, flags: &[String]) -> Result<()> {
    let s = spec(id)?;
    let z = id == "sh036";
    let base = root().join("assets/fleet").join(id);
    let dir = root().join("integration").join(string(&s["folder"])?);
    if flags == ["--station"] {
        let row = station::verify(&base, &dir, z)?;
        return Ok(std::io::stdout()
            .lock()
            .write_all(&archive::document(&row)?)?);
    }
    let files = rebuild(&base, &dir, &s, z)?;
    if flags.is_empty() || flags == ["--check"] {
        return publish(&files, !flags.is_empty());
    }
    publish(&files, true)?;
    let report = studio::report(&dir, z, flags)?;
    Ok(std::io::stdout()
        .lock()
        .write_all(&archive::document(&report)?)?)
}
