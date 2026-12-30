//! Author the registered Showroom packages from their source, never from the displayed model.
use super::*;
use std::path::PathBuf;
mod rings;
pub(crate) mod stock;
#[cfg(test)]
mod tests;

fn pinned(folder: &Path, file: &str, digest: &Value) -> Result<Vec<u8>> {
    let path = folder.join(file);
    prepare::validate_path(&path)?;
    stream::pin(&path, string(digest)?)
}

fn labels(mesh: &Mesh, start: usize) -> (Vec<usize>, usize) {
    let parts = archive::components(mesh);
    let mut labels = vec![0; mesh.points.len()];
    for (i, part) in parts.iter().enumerate() {
        for &v in part {
            labels[v] = start + i
        }
    }
    (labels, start + parts.len())
}
fn component_mesh(source: &Value, start: usize) -> Result<(Value, usize)> {
    let (groups, end) = labels(&Mesh::new(source, 1.)?, start);
    Ok((
        json!({"vertices":source["vertices"],"triangles":source["faces"],"groups":groups}),
        end,
    ))
}
fn units(exact: &Value) -> Result<f64> {
    let value = real(string(exact)?.parse::<Rational>()?)?;
    if value <= 0. || !value.is_finite() {
        return Err("invalid scale".into());
    }
    Ok(value)
}
struct Artwork {
    source: Value,
    scale: Value,
    provenance: Value,
}
fn load(folder: &Path, id: &str, registration: &Value, receipt: &Value) -> Result<Artwork> {
    let bespoke = registration["pins"].is_object();
    let digest = |file: &str| {
        if bespoke {
            &registration["pins"][file]
        } else {
            &receipt["inputs"][file]["sha256"]
        }
    };
    let source = model(&pinned(folder, "resource.toml", digest("resource.toml"))?)?;
    let contract = model(&pinned(folder, "contract.toml", digest("contract.toml"))?)?;
    let archive: Value = serde_json::from_slice(&pinned(
        folder,
        "native-export.json",
        digest("native-export.json"),
    )?)?;
    let licence = String::from_utf8(pinned(folder, "LICENSE", digest("LICENSE"))?)?;
    let geometry = &archive["sourceSHA256"];
    if [
        source["id"].clone(),
        contract["id"].clone(),
        archive["id"].clone(),
    ]
    .iter()
    .any(|v| v != id)
        || source["name"] != contract["name"]
        || source["name"] != registration["name"]
        || geometry != &contract["source"]["geometrySHA256"]
        || archive["sourcePath"] != contract["source"]["geometryFile"]
    {
        return Err("original registration or geometry changed".into());
    }
    if id == "SH141" {
        rings::entrance(&source, &archive)?
    } else if source["nativeDesign"] != archive["nativeDesign"] {
        return Err("original native design changed".into());
    }
    let physical = if receipt["inputs"]["engineering.json"].is_object() {
        Some(serde_json::from_slice::<Value>(&pinned(
            folder,
            "engineering.json",
            digest("engineering.json"),
        )?)?)
    } else {
        None
    };
    let scale = if archive["coordinateUnits"] == "metres" {
        json!(1)
    } else {
        let p = physical.ok_or("missing calibration")?;
        let metres = units(&p["metresPerSourceUnitExact"])?;
        if p["id"] != id
            || num(&p["metresPerSourceUnit"])? != metres
            || &p["contractSHA256"] != digest("contract.toml")
            || &p["detailedSourceSHA256"] != geometry
        {
            return Err("calibration does not match this geometry".into());
        }
        json!(metres)
    };
    let pins = &registration["pins"];
    let revision = &registration["revision"];
    let provenance = match id {
        "SH103" => {
            if source["design"]["textures"] != source["nativeDesign"]["textures"] {
                return Err("Redtail textures changed".into());
            }
            json!({"sourceId":id,"revision":revision,"originalSource":archive["sourcePath"],"geometrySHA256":geometry,"inputSHA256":pins,"scaleSource":"OriginalHullPhysicalContract.calibrationCase12; archived native authored in metres","license":licence})
        }
        "SH108" => {
            if geometry != "ef7d78789eed53b721c6f9417abe5f79a0394613540ff901d8af1fd9c76e13f1" {
                return Err("Besra geometry changed".into());
            }
            json!({"sourceId":id,"revision":revision,"originalGeometrySHA256":geometry,"sourceFiles":pins,"calibration":"OriginalHullPhysicalContract.calibrationCase13","license":licence})
        }
        _ => {
            json!({"sourceId":id,"revision":receipt["revision"],"sourceInputs":receipt["inputs"],"geometrySHA256":geometry,"license":licence})
        }
    };
    Ok(Artwork {
        source,
        scale,
        provenance,
    })
}
fn registered(folder: &Path, id: &str, r: &Value, receipt: &Value) -> Result<Artwork> {
    let source = model(&pinned(
        folder,
        "resource.toml",
        &receipt["resourceSHA256"],
    )?)?;
    if source["id"] != id || source["name"] != r["name"] {
        return Err("crossed catalogue identity".into());
    }
    if !r["archive"].is_null() {
        let archive: Value = serde_json::from_slice(&pinned(
            folder,
            "archived-native.json",
            &receipt["archivedNativeSHA256"],
        )?)?;
        if receipt["registeredNativeMatchesOriginalArchive"] != false
            || archive["id"] != id
            || array(&archive["nativeDesign"]["faces"])?.len() != index(&r["archive"])?
        {
            return Err("earlier native archive changed".into());
        }
    }
    Ok(Artwork {
        source,
        scale: json!(units(&receipt["metresPerUnitExact"])?),
        provenance: receipt.clone(),
    })
}
fn package(id: &str, r: &Value, art: Artwork) -> Result<Value> {
    let source = art.source;
    let mut high = source["design"].clone();
    let low = &source["nativeDesign"];
    if high["materials"] != low["materials"]
        || [&high, low]
            .iter()
            .any(|m| m["license"] != "MIT" || m["appearanceLicense"] != "MIT")
    {
        return Err("original palette or licence changed".into());
    }
    let mesh = if id == "SH141" {
        rings::split
    } else {
        component_mesh
    };
    let (detail, first) = mesh(&high, 0)?;
    let (native, end) = mesh(low, first)?;
    let faces = [array(&high["faces"])?.len(), array(&low["faces"])?.len()];
    if r["faces"].is_array() && json!(faces) != r["faces"]
        || id == "SH103" && (faces != [2328, 140] || (first, end) != (26, 33))
        || id == "SH108" && (first, end) != (28, 37)
    {
        return Err("inspection topology changed".into());
    }
    let textures = high["faceTextures"].is_array();
    if !textures {
        high["faceTextures"] = json!([])
    }
    let (palette, mut maps) = prepare::appearance(&high)?;
    let name = &source["name"];
    let mut doc = if id == "SH103" || r["catalogue"] == true {
        json!({"id":id,"name":name,"schema":2})
    } else {
        json!({"schema":2,"id":id,"name":name})
    };
    doc["metresPerUnit"] = art.scale;
    doc["roundingMetres"] = json!(0.02);
    doc["detail"] = detail;
    doc["native"] = native;
    doc["materials"] = json!(palette);
    doc["faceMaterials"] = high["faceMaterials"].clone();
    doc["nativeFaceMaterials"] = low["faceMaterials"].clone();
    let bespoke = r["pins"].is_object();
    if bespoke {
        doc["schema"] = json!(1);
        if id == "SH103" {
            for row in &mut maps {
                *row = json!({"texture":row["texture"],"uv":row["uv"]})
            }
        }
        doc["faceTextures"] = json!(maps);
    }
    doc["engineering"] = Value::Null;
    doc["flight"] =
        json!({"maxSpeed":if bespoke{source["game"]["speed"].clone()}else{Value::Null}});
    doc["clearances"] = json!([]);
    doc["provenance"] = art.provenance;
    if textures && !bespoke {
        doc["faceTextures"] = json!(maps)
    }
    if id == "SH141" {
        rings::clearance(&mut doc)?
    }
    Ok(doc)
}
fn registry() -> Result<Value> {
    Ok(serde_json::from_str(include_str!(
        "inspection/registrations.json"
    ))?)
}
fn rebuild(base: &Path, selection: &Path) -> Result<(PathBuf, Vec<u8>)> {
    let catalogue = registry()?;
    let (id, r) = catalogue
        .as_object()
        .ok_or("invalid registry")?
        .iter()
        .find(|(id, r)| {
            let path = base
                .join("integration")
                .join(r["folder"].as_str().unwrap_or_default())
                .join("SOURCE.json");
            selection == Path::new(&id.to_ascii_lowercase())
                || (!r["pins"].is_object() && (selection == path || base.join(selection) == path))
        })
        .ok_or("select a registered inspection hull or canonical SOURCE.json")?;
    let dir = base.join("integration").join(string(&r["folder"])?);
    let folder = base.join("assets/fleet").join(id.to_ascii_lowercase());
    let (output, art) = if r["pins"].is_object() {
        (
            string(&r["output"])?.to_owned(),
            load(&folder, id, r, &Value::Null)?,
        )
    } else {
        let manifest = dir.join("SOURCE.json");
        prepare::validate_path(&manifest)?;
        let receipt: Value = serde_json::from_slice(&fs::read(manifest)?)?;
        if receipt["id"] != *id || receipt["name"] != r["name"] {
            return Err("receipt identity differs from registry".into());
        }
        if r["catalogue"] == true {
            (
                (if id == "SH141" {
                    "SALAMANDER-STUDIO.json"
                } else {
                    "ORIGINAL-INSPECTION.json"
                })
                .to_owned(),
                load(&folder, id, r, &receipt)?,
            )
        } else {
            (
                format!("{id}-STUDIO.json"),
                registered(&folder, id, r, &receipt)?,
            )
        }
    };
    Ok((
        dir.join(output),
        prepare::encode_line(&package(id, r, art)?)?,
    ))
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (selection, flags) = args.split_first().ok_or("inspection shNNN [--check]")?;
    if !flags.is_empty() && flags != ["--check"] {
        return Err("invalid inspection option".into());
    }
    prepare::early::publish(
        &[rebuild(&root().canonicalize()?, Path::new(selection))?],
        !flags.is_empty(),
    )
}
