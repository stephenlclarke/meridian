//! Keep the full SH037 archive independent of the 512-face Studio proxy.
//! Strict containment is evaluated on the exact scaled binary64 points.
use super::*;
use crate::{mesh, station_fit::bounds};
use archive::document;
use prepare::{early::publish, validate_path};
use std::path::PathBuf;
#[cfg(test)]
mod tests;
const SCALE: f64 = 6000. / 611.;
const REV: &str = "a11fe16924d87d06021816f9037952afcbac08db";
fn folder() -> PathBuf {
    root().join("integration/sh037-vulture-mk-i")
}
fn base() -> PathBuf {
    root().join("assets/fleet/sh037")
}
fn plan() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("russet/spec.json"))?)
}
fn original(dir: &Path, p: &Value) -> Result<(Value, Value)> {
    let mut files = Outputs::new();
    for (k, v) in p["pins"].as_object().ok_or("missing inputs")? {
        let path = dir.join(k);
        validate_path(&path)?;
        files.insert(k.clone(), stream::pin(&path, string(v)?)?);
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let a: Value = serde_json::from_slice(&files["native-export.json"])?;
    let e: Value = serde_json::from_slice(&files["engineering.json"])?;
    if [&r, &c, &a, &e].iter().any(|v| v["id"] != "SH037")
        || r["name"] != "Vulture Mk I"
        || c["name"] != r["name"]
        || a["sourcePath"] != p["archive"]
        || c["source"]["geometryFile"] != p["archive"]
        || a["sourceSHA256"] != p["digest"]
        || c["source"]["geometrySHA256"] != p["digest"]
        || e["detailedSourceSHA256"] != p["digest"]
        || !a["coordinateUnits"].is_null()
        || e["contractSHA256"] != p["pins"]["contract.toml"]
        || a["nativeDesign"] != r["nativeDesign"]
        || c["geometry"]["nativeFaceLimit"] != 512
    {
        return Err("wrong Vulture archive".into());
    }
    engineering(&e)?;
    Ok((r, e))
}
fn engineering(e: &Value) -> Result<()> {
    if string(&e["metresPerSourceUnitExact"])?.parse::<Q>()? != Q::new(6000.into(), 611.into())
        || num(&e["metresPerSourceUnit"])? != SCALE
        || num(&e["targetDetailedLengthMetres"])? != 30.
        || e["dryMassKilograms"] != 51330
    {
        return Err("wrong adopted SH037 engineering".into());
    }
    Ok(())
}
fn groups(
    m: &Mesh,
    p: &Value,
    lod: &str,
    [per, drive, body, sensor]: [usize; 4],
) -> Result<Vec<u8>> {
    if m.source["paletteName"] != "Russet / graphite / bronze"
        || m.source["license"] != "MIT"
        || m.source["appearanceLicense"] != "MIT"
        || m.source.get("faceTextures").is_some()
    {
        return Err("wrong Vulture appearance".into());
    }
    let slots = array(&p["labels"])?
        .iter()
        .map(string)
        .collect::<Result<Vec<_>>>()?;
    let labels = (0..index(&p[lod][2])?)
        .map(|i| {
            if i < 5 {
                return slots[usize::from(i != 0)];
            }
            let side = (i - 5) / per;
            let j = (i - 5) % per + 5;
            slots[if j < 29 {
                1
            } else if j < drive {
                2 + 3 * side
            } else if j < body {
                3 + 3 * side
            } else if j < sensor {
                0
            } else {
                4 + 3 * side
            }]
        })
        .collect::<Vec<_>>();
    prepare::assign(m, &labels, &slots, &p[lod])
}
fn certify(proxy: &Mesh, originals: [(&Mesh, &[u8]); 2], p: &Value) -> Result<Vec<u8>> {
    let v = proxy.source;
    let slots = array(&v["groups"])?
        .iter()
        .map(|v| Ok(u8::try_from(index(v)?)?))
        .collect::<Result<Vec<_>>>()?;
    if v["id"] != "SH037"
        || v["kind"] != "authored-conservative-native-proxy"
        || v["sourcePins"] != p["pins"]
        || !(1..=512).contains(&proxy.triangles.len())
        || slots.len() != proxy.points.len()
        || slots.iter().copied().collect::<BTreeSet<_>>() != (0..8).collect()
        || proxy
            .triangles
            .iter()
            .flatten()
            .collect::<BTreeSet<_>>()
            .len()
            != slots.len()
    {
        return Err("wrong proxy identity or counts".into());
    }
    let mut groups: [Vec<_>; 8] = from_fn(|_| Vec::new());
    let points = proxy.points.iter().copied().map(exact).collect::<Vec<_>>();
    let mut scale = contact::scale(points.iter());
    for (m, owners) in originals {
        let cloud = m.points.iter().copied().map(exact).collect::<Vec<_>>();
        scale = scale.max(contact::scale(cloud.iter()));
        for (q, &i) in cloud.into_iter().zip(owners) {
            groups[usize::from(i)].push(q)
        }
    }
    let clouds = groups.map(|g| {
        g.iter()
            .map(|v| contact::integer(v, &scale))
            .collect::<Vec<_>>()
    });
    let vertices = points
        .iter()
        .map(|v| contact::integer(v, &scale))
        .collect::<Vec<_>>();
    let mut edges = BTreeSet::new();
    for &[i, j, k] in &proxy.triangles {
        let [a, b, c] = [i, j, k].map(|id| &vertices[id]);
        let normal = mesh::cross(&mesh::sub(b, a), &mesh::sub(c, a));
        let boundary = mesh::dot(&normal, a);
        if slots[i] != slots[j]
            || slots[i] != slots[k]
            || normal.iter().all(Zero::is_zero)
            || clouds[usize::from(slots[i])]
                .iter()
                .any(|q| mesh::dot(&normal, q) >= boundary)
        {
            return Err("failed strict original containment".into());
        }
        for edge in [(i, j), (j, k), (k, i)] {
            if !edges.insert(edge) {
                return Err("duplicate edge".into());
            }
        }
    }
    if edges.iter().any(|&(a, b)| !edges.contains(&(b, a))) {
        return Err("open proxy".into());
    }
    Ok(slots)
}
fn extents(m: &Mesh) -> [Point; 2] {
    let b = bounds(&m.points);
    [b.map(|a| a[0]), b.map(|a| a[1])]
}
fn rebuild(dir: &Path, studio: Option<&Path>) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let p = plan()?;
    let (r, e) = original(dir, &p)?;
    let d = Mesh::new(&r["design"], SCALE)?;
    let n = Mesh::new(&r["nativeDesign"], SCALE)?;
    let a = groups(&d, &p, "detail", [248, 78, 188, 252])?;
    let b = groups(&n, &p, "native", [75, 34, 63, 79])?;
    let path = dir.join("native-proxy.json");
    validate_path(&path)?;
    let raw = fs::read(path)?;
    let v: Value = serde_json::from_slice(&raw)?;
    let low = Mesh::new(&v, SCALE)?;
    let c = certify(&low, [(&d, &a), (&n, &b)], &p)?;
    let (points, triangles) = geometry(&[&d, &n, &low], "MSH037V1")?;
    let mut assets = vec![
        ("source.vertices".into(), points),
        ("source-triangles.bin".into(), triangles),
        (
            "source-piece-membership.bin".into(),
            [a.as_slice(), &b, &c].concat(),
        ),
        (
            "PIECES.json".into(),
            document(&json!({"pieces":p["labels"],"roundingMetres":0.02}))?,
        ),
        ("visual.bin".into(), d.visual("VUL1VIZ1", true, false)?),
        (
            "original-native-visual.bin".into(),
            n.visual("VUL1VIZ1", true, false)?,
        ),
    ];
    let outputs = prepare::pins(&assets);
    let row = |m: &Mesh, key: &str| json!({"vertices":m.points.len(),"faces":m.triangles.len(),"components":p[key][2],"bounds":extents(m)});
    let input = json!({"bytes":raw.len(),"sha256":sha(&raw)});
    assets.push(("SOURCE-GEOMETRY.json".into(),document(&json!({"id":"SH037","name":r["name"],"legacyRevision":REV,
        "sourceUnits":"relative","metresPerSourceUnit":SCALE,"metresPerSourceUnitExact":"6000/611","scaleBasis":"Adopted original engineering scale",
        "detail":row(&d,"detail"),"originalNative":row(&n,"native"),
        "studioNativeProxy":{"vertices":low.points.len(),"faces":low.triangles.len(),"faceLimit":512,"bounds":extents(&low),"input":input},
        "shapePieces":8,"pins":p["pins"],"outputs":outputs}))?));
    let mut files = assets
        .into_iter()
        .map(|(k, v)| (dir.join(k), v))
        .collect::<Vec<_>>();
    if let Some(path) = studio {
        let mut f: Value = serde_json::from_slice(&fs::read(folder().join("FIXTURES.json"))?)?;
        let report = compute("sh037")?;
        for route in f["routes"].as_array_mut().ok_or("missing routes")? {
            route["clearanceMillimetres"] =
                report["clearanceMillimetres"][string(&route["name"])?].clone();
        }
        let mut plain = d.source.clone();
        plain["faceTextures"] = json!([]);
        let materials = prepare::appearance(&plain)?.0;
        let inertia = array(&e["inertiaAboutCentreOfMassKgM2"])?
            .chunks(3)
            .collect::<Vec<_>>();
        let package = json!({"schema":1,"id":"SH037","name":r["name"],"metresPerUnit":SCALE,"roundingMetres":0.02,
            "detail":{"vertices":d.source["vertices"],"triangles":d.triangles,"groups":a},
            "native":{"vertices":v["vertices"],"triangles":v["triangles"],"groups":c},
            "materials":materials,"faceMaterials":d.source["faceMaterials"],
            "engineering":{"massKg":e["dryMassKilograms"],"centerOfMass":e["centreOfMassMetres"],"inertia":inertia},
            "flight":{"maxSpeed":r["game"]["speed"]},"clearances":prepare::probes(&f["routes"])?,
            "provenance":{"sourceId":"SH037","revision":REV,"sourceHashes":p["pins"],"derivedHashes":outputs,
            "nativeProxy":input,"license":fs::read_to_string(dir.join("LICENSE"))?,"originalMetresPerUnit":SCALE,"adoptedMetresPerSourceUnitExact":"6000/611"}});
        files.push((path.into(), prepare::encode_line(&package)?));
    }
    Ok(files)
}
fn output(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
        || (path != folder().join("VULTURE-MK-I-STUDIO.json")
            && (path.extension().is_none_or(|s| s != "json")
                || !path.starts_with(std::env::temp_dir().canonicalize()?)
                || path.starts_with(root())))
    {
        return Err("expected canonical package or temporary JSON".into());
    }
    validate_path(&path)?;
    Ok(path)
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let mut path = folder().join("VULTURE-MK-I-STUDIO.json");
    let (base, studio, flags) = match args {
        [key, v, rest @ ..] if key == "--assets" => (std::path::absolute(v)?, None, rest),
        [key, v, rest @ ..] if key == "--output" => {
            path = output(Path::new(v))?;
            (base(), Some(path.as_path()), rest)
        }
        _ => (base(), Some(path.as_path()), args),
    };
    if !flags.is_empty() && flags != ["--check"] {
        return Err("expected --check".into());
    }
    let mut files = rebuild(&base, studio)?;
    if args.first().is_some_and(|k| k == "--output") {
        files.drain(..files.len() - 1);
    }
    publish(&files, !flags.is_empty())
}
