//! Original metre-scale fleet packages with the first Studio provenance layout.
use super::*;
use crate::station_fit::bounds;
mod classic;
pub(in crate::fleet) mod vulture;

fn document(data: &Value) -> Result<Vec<u8>> {
    let mut buf = serde_json::to_vec_pretty(data)?;
    buf.push(b'\n');
    Ok(buf)
}

fn source_files(key: &str, dir: &Path, base: &Path, p: &Value) -> Result<Outputs> {
    let frozen = read_json(&dir.join("FROZEN-SOURCES.json"))?;
    let paths = frozen["paths"]
        .as_object()
        .ok_or("missing original manifest")?;
    if frozen["revision"] != p["revision"] || paths.len() != 11 {
        return Err("changed original inventory".into());
    }
    let mut files = Outputs::new();
    for (path, pin) in paths {
        let name = path.rsplit('/').next().ok_or("invalid asset")?;
        let input = if name.starts_with("LEGACY-") {
            dir.join(name)
        } else if name.ends_with(".rgba") {
            root().join("assets/fleet/sh001").join(name)
        } else {
            base.join(name)
        };
        if path != name
            && input != root().join(path)
            && !(input.parent() == Some(base) && path == &format!("assets/fleet/{key}/{name}"))
        {
            return Err("wrong source location".into());
        }
        let bytes = fs::read(input)?;
        if pin["bytes"] != bytes.len()
            || pin["sha256"] != sha(&bytes)
            || files.insert(name.into(), bytes).is_some()
        {
            return Err(format!("{key} changed frozen original {path}").into());
        }
    }
    for (name, digest) in p["hashes"].as_object().ok_or("missing source hashes")? {
        if *digest != sha(files.get(name).ok_or("missing original")?) {
            return Err(format!("changed {key} original {name}").into());
        }
    }
    Ok(files)
}
fn authenticate(key: &str, p: &Value, files: &Outputs, resource: &Value) -> Result<Value> {
    let id = key.to_ascii_uppercase();
    let dry = validate(&id, p, files, resource)?;
    let contract = model(&files["contract.toml"])?;
    let archive = parse(&files["native-export.json"])?;
    let finite = parse(&files["finite-dry-source.json"])?;
    let eng = parse(&files["engineering.json"])?;
    if resource["name"] != p["name"]
        || contract["name"] != p["name"]
        || archive["sourcePath"] != p["archive"]
        || contract["source"]["geometryFile"] != p["archive"]
        || archive["sourceSHA256"] != p["digest"]
        || finite["nativeSourceSHA256"] != p["digest"]
        || finite["r3SHA256"] != p["hashes"]["contract.toml"]
        || eng["contractSHA256"] != p["hashes"]["contract.toml"]
        || finite["resourceSHA256"] != p["hashes"]["resource.toml"]
        || finite["engineeringSHA256"] != p["hashes"]["engineering.json"]
        || finite["nativeVertices"] != p["levels"]["native"][0]
        || finite["nativeTriangles"] != p["levels"]["native"][1]
        || finite["emptyStateOnly"] != true
        || [
            "operatingAuthorityGranted",
            "nativeEvidenceQualified",
            "peopleOrFuelCargoEquipmentGranted",
        ]
        .iter()
        .any(|k| finite[k] != false)
    {
        return Err("changed empty engineering authority".into());
    }
    for data in [&finite, &eng] {
        if data["id"] != id
            || data["coordinateUnits"] != "metres"
            || num(&data["metresPerSourceUnit"])? != 1.
        {
            return Err("wrong engineering calibration".into());
        }
    }
    Ok(dry)
}
fn level(mesh: &Mesh, counts: &Value) -> Result<Value> {
    let b = bounds(&mesh.points);
    if array(&mesh.source["textures"])?
        .iter()
        .any(|t| t["repeat"] != true || t["license"] != "MIT")
    {
        return Err("invalid original texture terms".into());
    }
    Ok(
        json!({"vertices":counts[0],"faces":counts[1],"components":counts[2],"bounds":[b.map(|v|v[0]),b.map(|v|v[1])]}),
    )
}
fn contact(key: &str, dir: &Path, p: &Value, pins: &Value) -> Result<(Value, Value)> {
    let layout =
        json!({"count":p["groups"],"levels":[p["levels"]["detailed"],p["levels"]["native"]]});
    let saker = key == "sh042";
    let mut data = read_json(&dir.join(if saker {
        "FIXTURES.json"
    } else {
        "CONTACT-CANDIDATE.json"
    }))?;
    for name in [
        "resource.toml",
        "source.vertices",
        "source-triangles.bin",
        "source-piece-membership.bin",
    ] {
        let path = format!("assets/fleet/{key}/{name}");
        let h = if name == "resource.toml" {
            &p["hashes"][name]
        } else {
            &pins[name]["sha256"]
        };
        if saker && data["sourcePins"][&path] != *h {
            return Err("Saker fixture source mismatch".into());
        }
        data["sourcePins"][path] = h.clone();
    }
    let report = if saker {
        aperture::fixed(key, &layout, &data)?
    } else {
        aperture::eagle(&layout, &data)?
    };
    for r in data["routes"].as_array_mut().ok_or("missing routes")? {
        r["clearanceMillimetres"] = report["clearanceMillimetres"][string(&r["name"])?].clone();
    }
    Ok((report, data["routes"].take()))
}
fn generate(key: &str, p: &Value, base: &Path, dir: &Path) -> Result<(Products, Value)> {
    if p["visual"].is_string() {
        return classic::generate(key, p, base, dir);
    }
    let files = source_files(key, dir, base, p)?;
    let resource = model(&files["resource.toml"])?;
    let dry = authenticate(key, p, &files, &resource)?;
    let detail = Mesh::new(&resource["design"], 1.)?;
    let native = Mesh::new(&resource["nativeDesign"], 1.)?;
    let (slots, a, b) = assign_levels(&detail, &native, p)?;
    let groups = [&a[..], &b[..]].concat();
    check_fan(&read_json(&dir.join("SUPPORT-FAN.json"))?, &slots, &groups)?;
    let mesh = |m: &Mesh, v: &[u8]| json!({"vertices":m.source["vertices"],"triangles":m.source["faces"],"groups":v});
    let (a, b) = (mesh(&detail, &a), mesh(&native, &b));
    let id = key.to_ascii_uppercase();
    let names = slots;
    let mut out = streams(
        key,
        "source-piece-membership.bin",
        groups,
        document(&json!({"pieces":names,"roundingMetres":0.02}))?,
    )?;
    let (report, routes) = contact(key, dir, p, &pins(&out))?;
    let (materials, maps) = appearance(detail.source)?;
    let inertia = array(&dry["inertiaAboutCentreOfMassKgM2"])?;
    if inertia.len() != 9 {
        return Err("wrong inertia size".into());
    }
    let mut studio = json!({
       "schema":1,"id":id,"name":p["name"],"metresPerUnit":1,"roundingMetres":0.02,
       "detail":a,"native":b,"materials":materials,
       "faceMaterials":detail.source["faceMaterials"],"faceTextures":maps,
       "engineering":{"massKg":dry["massKg"],"centerOfMass":dry["centreMetres"],"inertia":inertia.chunks(3).collect::<Vec<_>>()},
       "flight":{"maxSpeed":resource["game"]["speed"]},
       "clearances":probes(&routes)?,
       "provenance":{"sourceId":id,"revision":p["revision"],"sourceHashes":p["hashes"],"derivedHashes":pins(&out),
         "engineeringReference":dry["id"],"license":std::str::from_utf8(&files["LICENSE"])?,"originalMetresPerUnit":1,"scope":"catalogue inspection only"}
    });
    let provenance = studio["provenance"]
        .as_object_mut()
        .ok_or("missing Studio origin")?;
    if key == "sh042" {
        provenance.shift_remove("scope");
        let reference = provenance
            .shift_remove("engineeringReference")
            .ok_or("missing dry reference")?;
        provenance.shift_insert(3, "engineeringReference".into(), reference);
    } else {
        provenance["scope"] = json!("catalogue inspection only; no operating authority");
    }
    let mut low = level(&native, &p["levels"]["native"])?;
    low["faceLimit"] = json!(512);
    low["approvedSourcePath"] = p["archive"].clone();
    low["approvedSourceSha256"] = p["digest"].clone();
    let textures = array(&detail.source["textures"])?
        .iter()
        .map(|t| &t["asset"])
        .collect::<Vec<_>>();
    let summary = json!({"id":id,"name":p["name"],"legacyRevision":p["revision"],"sourceUnits":"metres","metresPerSourceUnit":1,"detail":level(&detail,&p["levels"]["detailed"])?,"native":low,"shapePieces":names.len(),"textures":textures,"unmappedMaterialSlot":u32::MAX,"pins":p["hashes"],"outputs":pins(&out)});
    out.push(("SOURCE-GEOMETRY.json".into(), document(&summary)?));
    out.push((string(&p["studio"])?.into(), encode_line(&studio)?));
    Ok((out, report))
}
pub(crate) fn publish(files: &[(PathBuf, Vec<u8>)], check: bool) -> Result<()> {
    for (path, _) in files {
        validate_path(path)?
    }
    for (path, bytes) in files {
        if check {
            let old = fs::read(path)?;
            if old != *bytes {
                let offset = old
                    .iter()
                    .zip(bytes)
                    .position(|(a, b)| a != b)
                    .unwrap_or(old.len().min(bytes.len()));
                return Err(format!(
                    "{} byte {offset} actual {:?} expected {:?}",
                    path.display(),
                    String::from_utf8_lossy(&bytes[offset..(offset + 60).min(bytes.len())]),
                    String::from_utf8_lossy(&old[offset..(offset + 60).min(old.len())])
                )
                .into());
            }
        } else {
            replace(path, bytes)?
        }
    }
    Ok(())
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (id, flags) = args.split_first().ok_or("expected original hull")?;
    if matches!(id.as_str(), "sh036" | "sh041") {
        return aperture::pair::run(id, flags);
    }
    if id == "sh019" {
        return aperture::gazelle::run(flags);
    }
    if id == "sh038" {
        return aperture::copper::run(flags);
    }
    if id == "sh037" {
        return aperture::russet::run(flags);
    }
    if id == "sh001" {
        return aperture::mule::run(flags);
    }
    if matches!(id.as_str(), "sh016" | "sh018" | "sh020" | "sh023") {
        return aperture::archive::run(id, flags);
    }
    if id == "sh012" {
        return aperture::sable::run(flags);
    }
    if matches!(id.as_str(), "sh013" | "sh014") {
        return aperture::buffalo::run(id, flags);
    }
    if id == "sh039" {
        return vulture::run(flags);
    }
    if id == "sh171" && flags == ["--visual"] {
        let recipes: Value = serde_json::from_str(include_str!("../../../fleet.json"))?;
        std::io::stdout()
            .lock()
            .write_all(&process(id, &recipes[id])?["visual.bin"])?;
        return Ok(());
    }
    if id == "sh171" {
        return aperture::medusa::run(flags);
    }
    let profiles = parse(include_bytes!("early.json"))?;
    let classic = parse(include_bytes!("early/classic.json"))?;
    let p = profiles
        .get(id)
        .or_else(|| classic.get(id))
        .ok_or("unregistered early hull")?;
    let dir = root().join("integration").join(string(&p["folder"])?);
    let base = root().join("assets/fleet").join(id);
    let canonical = dir.join(string(&p["studio"])?);
    if let [flag, path, rest @ ..] = flags
        && flag == "--assets"
        && (rest.is_empty() || rest == ["--check"])
    {
        let dest = std::path::absolute(path)?;
        let (products, _) = generate(id, p, &dest, &dir)?;
        let outputs = products
            .into_iter()
            .filter(|(name, _)| name != &p["studio"])
            .map(|(name, bytes)| (dest.join(name), bytes))
            .collect::<Vec<_>>();
        return publish(&outputs, !rest.is_empty());
    }
    let (check, scratch, report) = match flags {
        [] => (false, None, false),
        [s] if s == "--check" => (true, None, false),
        [s] if s == "--contact" => (true, None, true),
        [s, path, rest @ ..] if s == "--output" && (rest.is_empty() || rest == ["--check"]) => (
            !rest.is_empty(),
            Some(aperture::scout::cli::destination(
                Path::new(path),
                &canonical,
            )?),
            false,
        ),
        _ => return Err("early SHIP [--contact | [--output file.json] [--check]]".into()),
    };
    if check && !report && !scratch.as_ref().unwrap_or(&canonical).is_file() {
        return Err("check requires existing Studio definition".into());
    }
    let (products, data) = generate(id, p, &base, &dir)?;
    let mut files = vec![];
    for (name, bytes) in products {
        if name == p["studio"] {
            if !report {
                files.push((scratch.clone().unwrap_or_else(|| canonical.clone()), bytes))
            }
        } else if scratch.is_none() {
            files.push((base.join(name), bytes))
        }
    }
    publish(&files, check)?;
    if report {
        std::io::stdout().lock().write_all(&document(&data)?)?
    }
    Ok(())
}
#[cfg(test)]
mod tests;
