//! Rebuild the little-endian geometry and textured corner streams from pinned source meshes.
pub(crate) mod aperture;
pub(crate) mod art;
pub(crate) mod creator;
pub(crate) mod materials;
pub(crate) mod prepare;
use super::{vectors::*, *};
use num_rational::BigRational as Rational;
use num_traits::ToPrimitive;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read};

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn model(raw: &[u8]) -> Result<Value> {
    Ok(serde_json::to_value(toml::from_str::<toml::Value>(
        std::str::from_utf8(raw)?,
    )?)?)
}
struct Mesh<'a> {
    points: Vec<Point>,
    triangles: Vec<[usize; 3]>,
    source: &'a Value,
}

impl<'a> Mesh<'a> {
    fn new(source: &'a Value, scale: f64) -> Result<Self> {
        let mut points = Vec::new();
        for v in array(&source["vertices"])? {
            points.push(point(v)?.map(|x| x * scale))
        }
        let faces = source.get("faces").unwrap_or(&source["triangles"]);
        let triangles = array(faces)?
            .iter()
            .map(|f| face(f, points.len()))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            points,
            triangles,
            source,
        })
    }

    fn visual(&self, magic: &str, plain: bool, gazelle: bool) -> Result<Vec<u8>> {
        let mut buf = magic.as_bytes().to_vec();
        let m = self.source;
        buf.extend(u32::try_from(3 * self.triangles.len())?.to_le_bytes());
        buf.extend(56u32.to_le_bytes());
        for (i, tri) in self.triangles.iter().enumerate() {
            let p = tri.map(|j| self.points[j]);
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let length = norm(n);
            if length == 0. || !length.is_finite() {
                return Err("degenerate visual face".into());
            }
            let normal = n.map(|x| x / length);
            let material = &m["materials"][index(&m["faceMaterials"][i])?];
            let colour = index(&material["colour"])?;
            let rgba = [24, 16, 8, 0].map(|s| ((colour >> s) & 255usize) as f64 / 255.);
            let glow = material["emissive"].as_bool().ok_or("invalid emissive")?;
            let tex = &m["faceTextures"][i];
            let slot = if plain {
                -1
            } else {
                tex["texture"].as_i64().ok_or("invalid texture slot")?
            };
            if slot < -1 || slot >= 0 && slot >= array(&m["textures"])?.len() as i64 {
                return Err("invalid texture index".into());
            }
            for (j, vertex) in p.into_iter().enumerate() {
                let uv = &tex["uv"][j];
                let coords =
                    if plain || (slot == -1 && tex["uv"].as_array().is_some_and(Vec::is_empty)) {
                        [0., 0.]
                    } else {
                        [num(&uv[0])?, num(&uv[1])?]
                    };
                for x in vertex.into_iter().chain(normal).chain(rgba).chain(coords) {
                    buf.extend((x as f32).to_le_bytes());
                }
                let slot = if gazelle && slot == -1 { 3 } else { slot };
                buf.extend((slot as u32).to_le_bytes());
                buf.extend(u32::from(glow).to_le_bytes());
            }
        }
        Ok(buf)
    }
}

fn geometry(meshes: &[&Mesh], magic: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut vertices = magic.as_bytes().to_vec();
    let mut triangles = Vec::new();
    for mesh in meshes {
        vertices.extend(u32::try_from(mesh.points.len())?.to_le_bytes());
    }
    let mut offset = 0;
    for mesh in meshes {
        for p in mesh.points.iter().flatten() {
            vertices.extend(p.to_le_bytes());
        }
        for &i in mesh.triangles.iter().flatten() {
            triangles.extend(u32::try_from(i + offset)?.to_le_bytes());
        }
        offset += mesh.points.len();
    }
    Ok((vertices, triangles))
}

fn read(path: &Path, digest: &str) -> Result<Value> {
    let mut raw = fs::read(path)?;
    if sha(&raw) != digest {
        return Err(format!("source digest changed {}", path.display()).into());
    }
    if path.extension().is_some_and(|ext| ext == "json") {
        return Ok(serde_json::from_slice(&raw)?);
    }
    if path.extension().is_some_and(|ext| ext == "gz") {
        let mut buf = Vec::new();
        flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut buf)?;
        raw = buf;
    }
    model(&raw)
}

type Outputs = BTreeMap<String, Vec<u8>>;
// The early creator models specify decimal coordinates. Round only after scaling.
fn exact(mesh: &mut Mesh, numerator: i64, denominator: i64) -> Result<()> {
    let scale = Rational::new(numerator.into(), denominator.into());
    for v in mesh.points.iter_mut().flatten() {
        if *v == 0. && denominator == 1028273 {
            continue;
        }
        let s = v.to_string();
        let decimals = s.split_once('.').map_or(0, |(_, b)| b.len());
        let value = Rational::new(s.replace('.', "").parse()?, 1.into());
        *v = (value * &scale / Rational::from_integer(10.into()).pow(decimals as i32))
            .to_f64()
            .ok_or("invalid scale")?;
    }
    Ok(())
}
fn process(id: &str, recipe: &Value) -> Result<Outputs> {
    let dir = root().join("assets/fleet").join(id);
    let mut inputs = recipe["inputs"]
        .as_object()
        .ok_or("invalid source")?
        .iter()
        .map(|(name, pin)| read(&dir.join(name), string(pin)?));
    let source = inputs.next().ok_or("missing model")??;
    if !string(&source["id"])?.eq_ignore_ascii_case(id) {
        return Err("mismatched ship".into());
    }
    let mut extra = inputs.next().transpose()?.unwrap_or_default();
    if recipe["outputs"]
        .as_object()
        .is_some_and(|outputs| outputs.is_empty())
    {
        if array(&source["design"]["vertices"])?.is_empty() {
            return Err("empty design".into());
        }
        return Ok(Outputs::new());
    }
    if id == "sh039" {
        extra["materials"] = source["nativeDesign"]["materials"].clone();
    }
    let scale = num(&recipe["scale"][0])? / num(&recipe["scale"][1])?;
    let calibrated = matches!(
        id,
        "sh010" | "sh015" | "sh017" | "sh021" | "sh022" | "sh039"
    );
    let units = if calibrated { 1. } else { scale };
    let mut detail = Mesh::new(&source["design"], units)?;
    let native = source.get("nativeDesign").unwrap_or(&extra["nativeDesign"]);
    let mut native = Mesh::new(native, units)?;
    if calibrated {
        for mesh in [&mut detail, &mut native] {
            exact(
                mesh,
                index(&recipe["scale"][0])? as i64,
                index(&recipe["scale"][1])? as i64,
            )?;
        }
    }
    match id {
        "sh008" => exact(&mut native, 10000000, 1028273)?,
        "sh009" => exact(&mut native, 30000000, 3186991)?,
        _ => {}
    }
    let mut result = Outputs::new();
    let outputs = recipe["outputs"]
        .as_object()
        .ok_or("missing output manifest")?;
    if outputs.is_empty() {
        return Ok(result);
    }
    let candidate = extra
        .get("nativeCandidate")
        .or_else(|| extra.get("nativeDesign"))
        .unwrap_or(&extra);
    let mut proxy = if candidate["vertices"].is_array() {
        Some(Mesh::new(
            candidate,
            if matches!(id, "sh063" | "sh071" | "sh039") {
                1.
            } else {
                scale
            },
        )?)
    } else {
        None
    };
    if id == "sh039" {
        let indices = array(&extra["sourceVertexIndices"])?;
        if let Some(p) = &mut proxy {
            p.points = indices
                .iter()
                .map(|v| {
                    native
                        .points
                        .get(index(v)?)
                        .copied()
                        .ok_or_else(|| "invalid proxy index".into())
                })
                .collect::<Result<_>>()?;
        }
    }
    let mut meshes = vec![&detail, &native];
    if let Some(extra) = &proxy {
        match id {
            "sh008" | "sh009" | "sh010" | "sh015" | "sh017" | "sh019" | "sh021" | "sh039" => {}
            "sh048" | "sh049" | "sh050" | "sh051" | "sh052" | "sh053" => meshes[1] = extra,
            "sh060" | "sh061" | "sh063" | "sh066" | "sh071" | "sh072" | "sh073" => {
                meshes[1] = extra
            }
            _ => meshes.push(extra),
        }
    }
    if outputs.contains_key("source.vertices") || outputs.contains_key("source-triangles.bin") {
        let split: Vec<_> = meshes
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let (points, triangles) = match id {
                    "sh032" => parts::explorer(&m.points, &m.triangles, i != 0),
                    "sh048" => parts::lanner(&m.points, &m.triangles, i != 0),
                    _ => return None,
                };
                Some(Mesh {
                    points,
                    triangles,
                    source: m.source,
                })
            })
            .collect();
        let (v, t) = geometry(
            if split.is_empty() {
                &meshes
            } else {
                meshes = split.iter().collect();
                &meshes
            },
            recipe["outputs"]["source.vertices"][0]
                .as_str()
                .unwrap_or_default(),
        )?;
        if outputs.contains_key("source.vertices") {
            result.insert("source.vertices".into(), v);
        }
        if outputs.contains_key("source-triangles.bin") {
            result.insert("source-triangles.bin".into(), t);
        }
    }
    for (name, spec) in outputs {
        if !name.ends_with("visual.bin") {
            continue;
        }
        let mesh = match name.as_str() {
            "visual.bin" => &detail,
            "native-visual.bin" | "archive-native-visual.bin" | "original-native-visual.bin" => {
                &native
            }
            _ => proxy.as_ref().ok_or("missing candidate")?,
        };
        result.insert(
            name.clone(),
            mesh.visual(
                string(&spec[0])?,
                matches!(id, "sh037" | "sh039"),
                id == "sh019",
            )?,
        );
    }
    Ok(result)
}

fn verify(id: &str, recipe: &Value, out: Option<&Path>) -> Result<usize> {
    let products = process(id, recipe)?;
    let mut failed = Vec::new();
    if products.len() != recipe["outputs"].as_object().ok_or("outputs")?.len() {
        return Err("missing streams".into());
    }
    for (name, bytes) in &products {
        let pin = string(&recipe["outputs"][name][1])?;
        let expected = fs::read(root().join("assets/fleet").join(id).join(name))?;
        if sha(bytes) != pin || bytes != &expected {
            let pos = bytes
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap_or(bytes.len().min(expected.len()));
            failed.push(format!("{name}@{pos}"));
        }
    }
    if !failed.is_empty() {
        return Err(failed.join(", ").into());
    }
    if let Some(out) = out {
        let dir = out.join(id);
        fs::create_dir(&dir)?;
        for (name, bytes) in &products {
            fs::write(dir.join(name), bytes)?;
        }
    }
    Ok(products.len())
}

pub fn run(args: &[String]) -> Result<()> {
    let doc: Value = serde_json::from_slice(&fs::read(root().join("tools/xtask/fleet.json"))?)?;
    let recipes = doc.as_object().ok_or("invalid manifest")?;
    let (id, out) = match args {
        [] => (None, None),
        [id] => (Some(id.to_lowercase()), None),
        [id, dir] => (Some(id.to_lowercase()), Some(Path::new(dir))),
        _ => return Err("fleet [SHxxx [directory]]".into()),
    };
    let mut count = 0;
    let mut total = 0;
    let mut bad = 0;
    for (name, recipe) in recipes {
        if id.as_ref().is_some_and(|s| s != name) {
            continue;
        }
        count += 1;
        match verify(name, recipe, out) {
            Ok(n) => total += n,
            Err(e) => {
                eprintln!("{name} {e}");
                bad += 1
            }
        }
    }
    println!("{count} resources, {total} streams verified, {bad} failed");
    if count == 0 || bad > 0 {
        return Err("incomplete fleet".into());
    }
    Ok(())
}

// Cache only successful byte comparisons. Recheck all file pins before reuse.
fn fingerprint(id: &str, recipe: &Value, common: &str) -> Result<String> {
    let path = root().join("assets/fleet").join(id);
    for group in ["inputs", "outputs"] {
        for (name, spec) in recipe[group].as_object().ok_or("invalid recipe")? {
            if Path::new(name).file_name().and_then(|f| f.to_str()) != Some(name) {
                return Err("invalid stream name".into());
            }
            let pin = if group == "inputs" { spec } else { &spec[1] };
            let file = path.join(name);
            if !file.symlink_metadata()?.is_file() || sha(&fs::read(&file)?) != string(pin)? {
                return Err(format!("pin mismatch for {id}/{name}").into());
            }
        }
    }
    Ok(sha(&serde_json::to_vec(&(id, recipe, common))?))
}

pub fn cached(path: &Path) -> Result<()> {
    let doc: Value = serde_json::from_slice(&fs::read(root().join("tools/xtask/fleet.json"))?)?;
    let recipes = doc.as_object().ok_or("invalid manifest")?;
    let mut ids = Vec::new();
    for entry in fs::read_dir(root().join("assets/fleet"))? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            ids.push(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "invalid resource")?,
            );
        }
    }
    ids.sort();
    if ids.is_empty() || ids.iter().ne(recipes.keys()) {
        return Err("fleet recipe inventory differs from assets".into());
    }
    let common = sha(concat!(
        include_str!("main.rs"),
        include_str!("fleet.rs"),
        include_str!("parts.rs"),
        include_str!("vectors.rs"),
        include_str!("../Cargo.toml"),
        include_str!("../Cargo.lock"),
        include_str!("../../../rust-toolchain.toml")
    )
    .as_bytes());
    let prior: BTreeMap<String, String> = fs::read(path)
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    let mut current = BTreeMap::new();
    let mut ran = 0;
    let mut streams = 0;
    for (id, recipe) in recipes {
        let key = fingerprint(id, recipe, &common)?;
        if prior.get(id) != Some(&key) {
            streams += verify(id, recipe, None)?;
            ran += 1;
        }
        current.insert(id, key);
    }
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("missing cache directory")?)?;
    serde_json::to_writer(&mut file, &current)?;
    file.persist(path)?;
    println!(
        "Fleet rebuilt {ran} resources ({streams} streams), reused {} after checking pins",
        ids.len() - ran
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_and_tampered_streams() -> Result<()> {
        let mut doc: Value = serde_json::from_slice(include_bytes!("../fleet.json"))?;
        let ship = &mut doc["sh001"];
        assert_eq!(verify("sh001", ship, None)?, 2);
        assert_ne!(
            fingerprint("sh001", ship, "a")?,
            fingerprint("sh001", ship, "b")?
        );
        ship["outputs"]["visual.bin"][1] = "broken".into();
        assert!(fingerprint("sh001", ship, "a").is_err());
        assert!(verify("sh001", ship, None).is_err());
        Ok(())
    }
}
