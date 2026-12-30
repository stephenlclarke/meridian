//! Rebuild both original Goshawk variants from the pinned source domains.
use super::*;
use crate::studio::definition::parse;
use std::path::Path;
mod station;
#[cfg(test)]
mod tests;
mod visual;
const REV: &str = "a11fe16924d87d06021816f9037952afcbac08db";
const COMPONENTS: &str = "COMPONENT-PIECES.json";
const VERT: &str = "source.vertices";
const TRI: &str = "source-triangles.bin";
const SLOTS: &str = "source-piece-membership.bin";
fn pretty(v: &Value) -> Result<Vec<u8>> {
    Ok(format!("{}\n", serde_json::to_string_pretty(v)?).into_bytes())
}
fn pin(bytes: &[u8]) -> Value {
    json!({"bytes":bytes.len(),"sha256":sha(bytes)})
}
fn partition(policy: &Value, ii: bool) -> Result<(Vec<String>, Vec<u8>)> {
    let (mut names, mut d, mut n) = (vec![], vec![], vec![]);
    for row in array(&policy["ranges"])?
        .iter()
        .take(if ii { 73 } else { 69 })
    {
        let name = string(&row[0])?;
        let slot = u8::try_from(names.len())?;
        names.push(if ii {
            name.replace("candidate", "native")
        } else {
            name.to_owned()
        });
        d.extend(std::iter::repeat_n(slot, index(&row[1])?));
        n.extend(std::iter::repeat_n(slot, index(&row[2])?));
    }
    d.extend(n);
    Ok((names, d))
}
fn domain(m: &Mesh, slots: &[u8], expected: [usize; 3], ii: bool) -> Result<(Value, Value)> {
    let groups = archive::components(m);
    let v = m.source;
    if [m.points.len(), m.triangles.len(), groups.len()] != expected
        || slots.len() != expected[0]
        || v["license"] != "MIT"
        || v["appearanceLicense"] != "MIT"
        || ii && v["paletteName"] != "forest-silver"
        || array(&v["faceMaterials"])?.len() != expected[1]
        || array(&v["faceTextures"])?.len() != expected[1]
    {
        return Err("wrong mesh".into());
    }
    let mut rows = vec![];
    for g in groups {
        let a = g[0];
        let b = a + g.len();
        if g.iter().copied().ne(a..b) || g.iter().any(|&i| slots[i] != slots[a]) {
            return Err("split component".into());
        }
        let mut row = json!({"startVertex":a,"vertexCount":g.len()});
        if ii {
            let ids = m
                .triangles
                .iter()
                .enumerate()
                .filter_map(|(i, f)| (a..b).contains(&f[0]).then_some(i))
                .collect::<Vec<_>>();
            if ids.is_empty() || ids.iter().copied().ne(ids[0]..ids[0] + ids.len()) {
                return Err("non-contiguous faces".into());
            }
            row["startFace"] = json!(ids[0]);
            row["faceCount"] = json!(ids.len());
        } else {
            row["piece"] = json!(slots[a]);
        }
        rows.push(row);
    }
    let bounds = [true, false].map(|lower| -> Point {
        from_fn(|i| {
            m.points.iter().map(|v| v[i]).fold(
                if lower {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                },
                if lower { f64::min } else { f64::max },
            )
        })
    });
    let textures = array(&v["textures"])?
        .iter()
        .map(|t| &t["asset"])
        .collect::<Vec<_>>();
    Ok((
        json!(rows),
        json!({"vertices":expected[0],"faces":expected[1],"components":expected[2],"boundsMetres":bounds,"palette":v["paletteName"],"textureIds":textures}),
    ))
}
fn rebuild(id: &str, dir: &Path, textures: &Path) -> Result<Outputs> {
    let ii = id == "sh009";
    let policy = parse(include_bytes!("goshawk/sources.json"))?;
    let mut input = json!({});
    let mut files = Outputs::new();
    for (k, spec) in policy[id].as_object().ok_or("unknown Goshawk")? {
        let data = fs::read(dir.join(k))?;
        if sha(&data)
            != if ii { &spec[1] } else { spec }
                .as_str()
                .ok_or("missing source pin")?
        {
            return Err(format!("changed {k}").into());
        }
        input[k] = pin(&data);
        if ii {
            input[k]["path"] = spec[0].clone()
        }
        files.insert(k.clone(), data);
    }
    let staged = model(&files["resource.toml"])?;
    let contract = model(&files["contract.toml"])?;
    let source = if ii {
        parse(&files["native-source.json"])?
    } else {
        model(&files["original-design.toml"])?
    };
    let detail = Mesh::new(&staged["design"], 1.)?;
    let mut native = Mesh::new(&source["nativeDesign"], 1.)?;
    if staged.get("nativeDesign").is_some() || staged["id"] != id.to_ascii_uppercase() {
        return Err("wrong staged identity".into());
    }
    let proposal = json!({"path":"replacement-hulls/SH009-design.toml","sha256":"41cda75d40e41e4de1a745de9f5c8770618fe5de2f0df0568a49a8c72ba92722"});
    if ii {
        let export = parse(&files["native-export-manifest.json"])?;
        let rows = array(&export["models"])?
            .iter()
            .filter(|r| r["id"] == "SH009")
            .collect::<Vec<_>>();
        let mut expected = pin(&files["native-source.json"]);
        expected["id"] = json!("SH009");
        expected["file"] = json!("SH009.json");
        expected["sourcePath"] = proposal["path"].clone();
        expected["sourceSHA256"] = proposal["sha256"].clone();
        if rows != [&expected]
            || source["id"] != "SH009"
            || source["sourcePath"] != proposal["path"]
            || source["sourceSHA256"] != proposal["sha256"]
            || contract["id"] != "SH009"
            || contract["name"] != "Goshawk Mk II"
            || contract["name"] != staged["name"]
            || contract["source"]["geometryFile"] != proposal["path"]
            || contract["source"]["geometrySHA256"] != proposal["sha256"]
            || contract["geometry"]["nativeFaceLimit"] != 512
            || !string(&staged["geometryContext"])?.contains("30000000/3186991")
        {
            return Err("changed proposal".into());
        }
        super::super::exact(&mut native, 30000000, 3186991)?;
    } else {
        let mut original = Mesh::new(&source["design"], 1.)?;
        super::super::exact(&mut original, 10000000, 1028273)?;
        super::super::exact(&mut native, 10000000, 1028273)?;
        let mut expected = source["design"].clone();
        expected["vertices"] = staged["design"]["vertices"].clone();
        let code = fs::read_to_string(root().join("crates/meridian-core/src/goshawk.rs"))?;
        let speed = code
            .lines()
            .find_map(|s| s.strip_prefix("pub(crate) const GOSHAWK_MAX_SPEED_UNITS: f32 = "))
            .and_then(|v| v.strip_suffix(';'))
            .ok_or("missing speed")?
            .parse::<f64>()?;
        if expected != staged["design"]
            || original.points != detail.points
            || speed != num(&contract["performance"]["maxSpeed"])?
        {
            return Err("changed display calibration or speed".into());
        }
    }
    let (names, membership) = partition(&policy, ii)?;
    let (d, n) = membership
        .split_at_checked(detail.points.len())
        .ok_or("short partition")?;
    let (dc, ds) = domain(
        &detail,
        d,
        if ii {
            [2104, 3532, 169]
        } else {
            [2072, 3484, 165]
        },
        ii,
    )?;
    let (nc, mut ns) = domain(
        &native,
        n,
        if ii { [568, 1012, 31] } else { [536, 964, 27] },
        ii,
    )?;
    let (vertices, triangles) = geometry(
        &[&detail, &native],
        if ii { "MSH009V1" } else { "MSH008V1" },
    )?;
    let mut enc = json!({"source.vertices":pin(&vertices),"source-triangles.bin":pin(&triangles)});
    let mut out = Outputs::from([
        (VERT.into(), vertices),
        (TRI.into(), triangles),
        (SLOTS.into(), membership),
    ]);
    if ii {
        if ds["boundsMetres"] != ns["boundsMetres"] {
            return Err("extent disagreement".into());
        }
        let extent = sub(
            point(&ds["boundsMetres"][1])?,
            point(&ds["boundsMetres"][0])?,
        );
        if (extent[2] - 30.).abs() >= 1e-12 {
            return Err("wrong length".into());
        }
        ns["exactNativeFaceLimit"] = json!(512);
        let components = pretty(&json!({"detailed":dc,"nativeCandidate":nc}))?;
        enc["COMPONENTS.json"] = pin(&components);
        let manifest = pretty(
            &json!({"id":"SH009","name":"Goshawk Mk II","legacyRevision":REV,"mode":"SOURCE_PREPARATION_ONLY;RUNTIME_ADMISSION_PENDING","calibration":{"detailed":"Already calibrated by original stage, retained as supplied","native":"30000000/3186991 m per original source unit, rounded once to binary64","orientation":"+Z forward, +Y up","extentMetres":extent},"detailed":ds,"nativeCandidate":ns,"legacyInputs":input,"originalNativeProposal":proposal,"encodings":enc}),
        )?;
        out.insert("COMPONENTS.json".into(), components);
        out.insert("SHIELD-PARTITION.json".into(),pretty(&json!({"id":"SH009","pieces":names,"roundingMetres":0.02,"originalGeometry":pin(&manifest),"membership":pin(&out[SLOTS])}))?);
        out.insert("SOURCE-GEOMETRY.json".into(), manifest);
    } else {
        out.insert(
            COMPONENTS.into(),
            pretty(&json!({"pieces":names,"detailed":dc,"nativeCandidate":nc}))?,
        );
        for k in [VERT, TRI, SLOTS, COMPONENTS] {
            input[k] = pin(&out[k])
        }
        out.insert("MANIFEST.json".into(),pretty(&json!({"id":"SH008","sourceRevision":REV,"calibration":"10000000/1028273 m per source unit; exact staged display f64 and original native candidate rounded once","detailed":{"vertices":2072,"faces":3484},"nativeCandidate":{"vertices":536,"faces":964},"envelope":"69 source-local convex supports plus a 0.02 m sphere; candidate only","authority":"Detailed asset staged. Native candidate and engineering/runtime qualification pending.","files":input}))?);
    }
    visual::append(id, textures, &detail, &files["resource.toml"], &mut out)?;
    Ok(out)
}
fn compare(dir: &Path, outputs: &Outputs, write: bool) -> Result<()> {
    for (name, data) in outputs {
        let path = dir.join(name);
        if write {
            prepare::replace(&path, data)?
        }
        let raw = fs::read(path)?;
        if raw != *data {
            return Err(format!(
                "changed {name} at {:?}",
                raw.iter().zip(data).position(|(a, b)| a != b)
            )
            .into());
        }
    }
    Ok(())
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let [id, mode, rest @ ..] = args else {
        return Err("expected sh008 or sh009 and --check, --write or station".into());
    };
    let fleet = root().join("assets/fleet");
    let (dir, textures) = match rest {
        [] if matches!(id.as_str(), "sh008" | "sh009") => (fleet.join(id), fleet.join("sh001")),
        [a, b] => (Path::new(a).canonicalize()?, Path::new(b).canonicalize()?),
        _ => return Err("invalid source directory".into()),
    };
    let out = rebuild(id, &dir, &textures)?;
    match mode.as_str() {
        "--check" | "--write" => compare(&dir, &out, mode == "--write"),
        "station" if id == "sh009" => {
            compare(&dir, &out, false)?;
            println!("{}", serde_json::to_string_pretty(&station::report(&out)?)?);
            Ok(())
        }
        _ => Err("unknown Goshawk operation".into()),
    }
}
