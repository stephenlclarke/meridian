//! Cheetah uses separate ownership for the inspection surface and repaired casings.
use super::*;
use prepare::rebuild::Section;
mod audit;
mod joints;
const SCALE: f64 = 7500. / 1081.;
const DIR: &str = "integration/sh082-cheetah";
struct Ship {
    source: Value,
    owners: Value,
    repair: Value,
    studio: Value,
}
fn casing(section: &mut Section, original: Section) -> Result<()> {
    if original.vertices.len() != 24 {
        return Err("wrong casing ring count".into());
    }
    section.vertices = [1, 4, 7, 10, 13, 16, 19, 22]
        .map(|i: usize| original.vertices[i].clone())
        .to_vec();
    section.faces = vec![[3, 2, 1], [3, 1, 0]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        section.faces.extend([[i, j, j + 4], [i, j + 4, i + 4]])
    }
    section.faces.extend([[4, 5, 6], [4, 6, 7]]);
    section.materials = vec![json!(1); 12];
    section.maps.clear();
    let p = section.points()?;
    for f in &section.faces {
        let [a, b, c] = f.map(|i| p[i]);
        let n = cross(sub(b, a), sub(c, a)).map(f64::abs);
        let k = (1..3).fold(0, |i, j| if n[j] > n[i] { j } else { i });
        let uv = [a, b, c]
            .map(|v| {
                [[2, 1], [0, 2], [0, 1]][k].map(|i| format!("{:.6}", v[i] * 0.85).parse::<f64>())
            })
            .into_iter()
            .map(|[u, v]| Ok([u?, v?]))
            .collect::<Result<Vec<_>>>()?;
        section.maps.push(json!({"texture":2,"uv":uv}));
    }
    Ok(())
}
fn rebuild(plan: &Value, source: &Value, owners: &Value) -> Result<Value> {
    let mut model = plan["nativeCandidate"].clone();
    for k in ["vertices", "faces", "faceTextures", "faceMaterials"] {
        model[k] = json!([])
    }
    let mut parts = vec![];
    if array(owners)?.len() != 29 || array(&plan["parts"])?.len() != 29 {
        return Err("wrong casing catalogue".into());
    }
    for (part, original) in array(&plan["parts"])?.iter().zip(array(owners)?) {
        let mut s = Section::extract(&plan["nativeCandidate"], part)?;
        if part["name"] != original["name"] {
            return Err("different part name".into());
        }
        if string(&part["name"])?.ends_with("/propulsion casing") {
            casing(&mut s, Section::extract(source, original)?)?
        }
        parts.push(s.append(&mut model, part, true)?);
    }
    if array(&model["faces"])?.len() != 512 {
        return Err("wrong repaired hull size".into());
    }
    Ok(json!({"nativeCandidate":model,"parts":parts}))
}
fn group(model: &Value, parts: &Value, first: &mut usize) -> Result<Value> {
    let (mut vs, mut fs, mut groups) = (vec![], vec![], vec![]);
    for part in array(parts)? {
        if part["faceStart"] != fs.len() {
            return Err("missing creator faces".into());
        }
        let s = Section::extract(model, part)?;
        let well = string(&part["name"])?.contains("/service-well-")
            && s.faces.len() == 20
            && s.vertices.len() == 12;
        let mut map = BTreeMap::new();
        for (i, f) in s.faces.iter().enumerate() {
            let g = *first + if well { i / 4 } else { 0 };
            fs.push(f.map(|v| {
                *map.entry((g, v)).or_insert_with(|| {
                    groups.push(g);
                    vs.push(s.vertices[v].clone());
                    vs.len() - 1
                })
            }));
        }
        *first += if well { 5 } else { 1 };
    }
    if fs.len() != array(&model["faces"])?.len() {
        return Err("incomplete coverage".into());
    }
    Ok(json!({"vertices":vs,"triangles":fs,"groups":groups}))
}
fn coverage(domains: [&Value; 2], resource: &Value) -> Result<()> {
    let key =
        |p: &Value| -> Result<_> { Ok(point(p)?.map(|v| if v == 0. { 0 } else { v.to_bits() })) };
    let mut memberships = BTreeMap::new();
    for m in domains {
        for (p, g) in array(&m["vertices"])?.iter().zip(array(&m["groups"])?) {
            memberships
                .entry(key(p)?)
                .or_insert_with(BTreeSet::new)
                .insert(index(g)?);
        }
    }
    for lod in ["design", "nativeDesign"] {
        let m = Mesh::new(&resource[lod], 1.)?;
        let sets = array(&resource[lod]["vertices"])?
            .iter()
            .map(|p| memberships.get(&key(p)?).ok_or("uncovered corner".into()))
            .collect::<Result<Vec<_>>>()?;
        for [a, b, c] in m.triangles {
            if !sets[a]
                .iter()
                .any(|g| sets[b].contains(g) && sets[c].contains(g))
            {
                return Err("triangle spans supports".into());
            }
        }
    }
    Ok(())
}
impl Ship {
    fn load() -> Result<Self> {
        let base = root().join("assets/fleet/sh082");
        let frozen = read(
            &root().join(DIR).join("FROZEN-SOURCES.json"),
            "8175c28674bd07538639d4201eb3e8b7aa5dc3435f5d132996936b8ce049fb5f",
        )?;
        let load = |k: &str| -> Result<Vec<u8>> {
            let bytes = fs::read(base.join(k))?;
            if frozen["paths"][k]["sha256"] != sha(&bytes) {
                return Err(format!("changed Cheetah {k}").into());
            }
            Ok(bytes)
        };
        let source = model(&load("resource.toml")?)?;
        let archive = parse(&load("native-export.json")?)?;
        load("contract.toml")?;
        let budget = parse(&load("finite-dry-source.json")?)?;
        let owners = read(
            &base.join("ownership.json"),
            string(&budget["ownershipSHA256"])?,
        )?["models"]
            .take();
        if source["nativeDesign"] != archive["nativeDesign"]
            || archive["id"] != "SH082"
            || budget["metresPerSourceUnitExact"] != "7500/1081"
            || array(&archive["nativeDesign"]["faces"])?.len() != 988
        {
            return Err("wrong Cheetah archive".into());
        }
        let plan = read(
            &base.join("historical-504.json"),
            "360a51940b58c726301ba4398166405b5c2d78291f8d653f68dd3ab170f452bf",
        )?;
        let repair = rebuild(
            &plan,
            &archive["nativeDesign"],
            &owners["nativeDesign"]["parts"],
        )?;
        let d = &source["design"];
        let mut first = 0;
        let high = group(d, &owners["design"]["parts"], &mut first)?;
        let low = group(&repair["nativeCandidate"], &repair["parts"], &mut first)?;
        coverage([&high, &low], &source)?;
        let (materials, maps) = prepare::appearance(d)?;
        let textures = maps
            .iter()
            .map(|m| json!({"texture":m["texture"],"uv":m["uv"]}))
            .collect::<Vec<_>>();
        let dry = &budget["emptyDryReference"];
        let tensor = array(&dry["inertiaAboutCentreOfMassKgM2"])?
            .as_chunks::<3>()
            .0;
        let mut probes = vec![];
        for (name, x, y, a, b) in [
            ("dorsal", json!(0), json!(4.2), json!(-15.5), 15.5),
            ("ventral", json!(0), json!(-4.1), json!(-15.5), 15.5),
            ("port-outboard", json!(-8.2), json!(0), json!(-15.5), 15.5),
            (
                "port-forward-inner",
                json!(-0.7),
                json!(-2.25),
                json!(6),
                14.9,
            ),
            (
                "starboard-outboard",
                json!(8.2),
                json!(0),
                json!(-15.5),
                15.5,
            ),
            (
                "starboard-forward-inner",
                json!(0.7),
                json!(-2.25),
                json!(6),
                14.9,
            ),
        ] {
            probes.push(json!({"name":name,"start":[x,y,a],"end":[x,y,b],"radiusMetres":0.03}));
        }
        let studio = json!({"schema":1,"id":"SH082","name":"Cheetah","metresPerUnit":SCALE,"roundingMetres":0.02,
 "detail":high,"native":low,"materials":materials,"faceMaterials":d["faceMaterials"],"nativeFaceMaterials":repair["nativeCandidate"]["faceMaterials"],"faceTextures":textures,
 "engineering":{"massKg":dry["massKg"],"centerOfMass":dry["centreMetres"],"inertia":tensor},"flight":{"maxSpeed":source["game"]["speed"]},"clearances":probes,
 "provenance":{"sourceId":"SH082","revision":frozen["revision"],"originalGeometrySHA256":"1588cff096e99efafd72688aeb3f764080c36517658a682c296f0b872ca33f49","nativeVariant":"512-face casing repair of the 504-face historical candidate","license":String::from_utf8(load("LICENSE")?)?}});
        Ok(Self {
            source,
            owners,
            repair,
            studio,
        })
    }
    fn verify(&self, write: bool) -> Result<()> {
        for (file, value) in [
            (
                root().join("assets/fleet/sh082/repaired-native.json"),
                &self.repair,
            ),
            (root().join(DIR).join("CHEETAH-STUDIO.json"), &self.studio),
        ] {
            let data = encode_line(value)?;
            prepare::validate_path(&file)?;
            if write {
                prepare::replace(&file, &data)?
            }
            let prev = fs::read(&file)?;
            if data != prev {
                return Err(format!(
                    "{} differs at {:?}",
                    file.display(),
                    data.iter().zip(prev).position(|(x, y)| *x != y)
                )
                .into());
            }
        }
        Ok(())
    }
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let [mode] = args else {
        return Err("expected Cheetah operation".into());
    };
    let s = Ship::load()?;
    let value = match mode.as_str() {
        "--check" | "--write" => return s.verify(mode == "--write"),
        "contacts" => joints::report(&s)?,
        "fidelity" => audit::fidelity(&s)?,
        "rounded" => audit::rounded(&s)?,
        _ => return Err("unknown Cheetah operation".into()),
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}
#[cfg(test)]
#[test]
fn repaired_native_and_shield() -> Result<()> {
    let s = Ship::load()?;
    assert_eq!(array(&s.studio["detail"]["triangles"])?.len(), 3508);
    assert_eq!(array(&s.studio["clearances"])?.len(), 6);
    s.verify(false)
}
