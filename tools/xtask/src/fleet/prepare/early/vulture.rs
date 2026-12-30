//! SH039. Reconnect structural rings without manufacturing any new points.
use super::*;
use std::collections::BTreeSet;
pub(in crate::fleet) mod routes;
pub(in crate::fleet) mod station;
mod studio;
const ORIGINAL: &str = "VULTURE-MK3-ORIGINAL-STUDIO.json";
const CANDIDATE: &str = "VULTURE-MK3-CANDIDATE-STUDIO.json";
const WITNESS: &str = "CONTACT-WITNESSES.json";
type Tri = [usize; 3];
fn source(base: &Path, spec: &Value) -> Result<Value> {
    let hashes = &spec["pins"];
    let mut files = Outputs::new();
    for (name, digest) in hashes.as_object().ok_or("missing source pins")? {
        files.insert(
            name.clone(),
            crate::station_fit::mesh::pin(&base.join(name), string(digest)?)?,
        );
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let a = parse(&files["native-export.json"])?;
    let e = parse(&files["engineering-budget.json"])?;
    let o = parse(&files["creator-ownership.json"])?;
    if [&r, &c, &a, &e, &o].iter().any(|s| s["id"] != "SH039")
        || r["name"] != "Vulture Mk III"
        || r["name"] != c["name"]
        || a["sourcePath"] != c["source"]["geometryFile"]
        || a["sourcePath"] != "replacement-hulls/SH039-design.toml"
        || [
            &a["sourceSHA256"],
            &c["source"]["geometrySHA256"],
            &e["detailedSourceSHA256"],
            &o["geometrySHA256"],
        ]
        .iter()
        .any(|h| **h != "2b69475d2bc724889e10506f88e72df522dd054328c486d5cc67a36d209438c2")
        || r["nativeDesign"] != a["nativeDesign"]
        || e["contractSHA256"] != hashes["contract.toml"]
        || o["contractSHA256"] != hashes["contract.toml"]
        || e["metresPerSourceUnitExact"] != "6000/611"
        || e["sourceZSpanExact"] != "611/200"
        || e["targetDetailedLengthMetres"] != 30.0
        || e["dryMassKilograms"] != 64757
        || !string(&e["actualNativePopulation"])?.starts_with("UNISSUED")
        || e["occupiedPeopleCabinsPaidEquipmentGranted"] != false
        || c["geometry"]["nativeFaceLimit"] != 512
        || r["game"]["speed"] != 52.5
        || c["performance"]["maxSpeed"] != 52.5
    {
        return Err("invalid Vulture originals".into());
    }
    Ok(r)
}
fn labels(detail: bool) -> Vec<String> {
    let mut names = "fuselage opaque-cockpit glazing-band aft-glazing-rim fore-glazing-rim"
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<_>>();
    for side in ["starboard", "port"] {
        let repeat = if detail { 4 } else { 1 };
        let (wing, n) = if detail {
            ("wing-detail-panel", 12)
        } else {
            ("wing-native-panel", 4)
        };
        for (name, count, copies) in [
            ("window", 24, 1),
            ("wing", 1, 1),
            (wing, n, repeat),
            ("drive", 1, 2),
            ("nacelle-panel", 27, repeat),
            ("body-panel", 16, repeat),
            ("fore-tube", 1, 1),
        ] {
            for i in 0..count {
                let mut s = format!("{side}-{name}");
                if count > 1 {
                    s.push_str(&format!("-{i}"))
                }
                names.extend(std::iter::repeat_n(s, copies));
            }
        }
    }
    names
}
fn calibrated(v: &Value) -> Result<Mesh<'_>> {
    if v["paletteName"] != "Dark russet / graphite / silver"
        || v["license"] != "MIT"
        || v["appearanceLicense"] != "MIT"
        || v.get("textures").is_some()
    {
        return Err("invalid SH039 materials".into());
    }
    let mut m = Mesh::new(v, 1.)?;
    exact(&mut m, 6000, 611)?;
    Ok(m)
}
fn rings(
    m: &Mesh,
    part: usize,
    ids: Vec<usize>,
    faces: Vec<Tri>,
) -> Result<(Vec<usize>, Vec<Tri>)> {
    if matches!(part, 29 | 104) {
        return Ok((ids, faces));
    }
    let width = if (2..=4).contains(&part) { 24 } else { 12 };
    if !ids.len().is_multiple_of(width) {
        return Err("incomplete ring".into());
    }
    let angles = if part == 0 {
        vec![0, 2, 3, 4, 6, 8, 9, 10]
    } else {
        (0..width).step_by(width / 6).collect()
    };
    let n = angles.len();
    let kept = ids
        .chunks_exact(width)
        .flat_map(|ring| angles.iter().map(|&a| ring[a]))
        .collect::<Vec<_>>();
    let mut strips = Vec::<([usize; 2], Vec<Tri>)>::new();
    let mut caps = Vec::<(usize, Tri)>::new();
    for f in faces {
        let r = f.map(|i| i / width);
        let (a, b) = (r[0].min(r[1]).min(r[2]), r[0].max(r[1]).max(r[2]));
        if a == b {
            if let Some(c) = caps.iter_mut().find(|c| c.0 == a) {
                c.1 = f
            } else {
                caps.push((a, f))
            }
        } else if f.iter().all(|i| i % width < 2) {
            if let Some(t) = strips.iter_mut().find(|t| t.0 == [a, b]) {
                t.1.push(f)
            } else {
                strips.push(([a, b], vec![f]))
            }
        }
    }
    if strips.is_empty() || strips.iter().any(|(_, p)| p.len() != 2) {
        return Err("invalid ring strip".into());
    }
    let mut out = vec![];
    for (_, pattern) in strips {
        for j in 0..n {
            out.extend(
                pattern
                    .iter()
                    .map(|f| f.map(|i| i / width * n + (j + i % width) % n)),
            )
        }
    }
    let winding = |f: Tri| {
        let [a, b, c] = f.map(|i| m.points[i]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    for (r, f) in caps {
        let want = winding(f.map(|i| ids[i]));
        if want == 0. {
            return Err("degenerate cap".into());
        }
        for j in 1..n - 1 {
            let mut tri = [r * n, r * n + j, r * n + j + 1];
            if winding(tri.map(|i| kept[i])) * want < 0. {
                tri.reverse()
            }
            out.push(tri)
        }
    }
    Ok((kept, out))
}
fn proposal(m: &Mesh, groups: &[u8]) -> Result<Value> {
    let labels = (0..155).map(|i| i.to_string()).collect::<Vec<_>>();
    let names = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let components = assign(m, &names, &names, &json!([1812, 3016, 155]))?;
    let mut source_ids = vec![];
    let mut triangles = vec![];
    let mut materials = vec![];
    let mut parts = vec![];
    for part in [0, 1, 2, 3, 4, 29, 34, 35, 79, 104, 109, 110, 154] {
        let ids = (0..components.len())
            .filter(|&i| components[i] == part)
            .collect::<Vec<_>>();
        if ids.is_empty() || ids.windows(2).any(|i| i[1] != i[0] + 1) {
            return Err("non-contiguous structural part".into());
        }
        let mut mats = BTreeSet::new();
        let mut faces = vec![];
        for (i, f) in m
            .triangles
            .iter()
            .enumerate()
            .filter(|(_, f)| components[f[0]] == part)
        {
            mats.insert(index(&m.source["faceMaterials"][i])?);
            faces.push(f.map(|v| v - ids[0]));
        }
        if mats.len() != 1 {
            return Err("mixed structural materials".into());
        }
        let (kept, local) = rings(m, part.into(), ids, faces)?;
        parts.push(json!({"archivedComponent":part,"sourceVertices":kept,"candidateFaceCount":local.len()}));
        materials.extend(std::iter::repeat_n(
            mats.pop_first().ok_or("no material")?,
            local.len(),
        ));
        triangles.extend(local.iter().map(|f| f.map(|i| i + source_ids.len())));
        source_ids.extend(kept)
    }
    let slots = source_ids.iter().map(|&i| groups[i]).collect::<Vec<_>>();
    let mut edges = BTreeSet::new();
    for &[a, b, c] in &triangles {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            if !edges.insert((x, y)) || slots[x] != slots[y] {
                return Err("invalid derived support".into());
            }
        }
    }
    if edges.iter().any(|&(x, y)| !edges.contains(&(y, x)))
        || triangles.len() != 508
        || source_ids.len() != 274
        || source_ids.iter().collect::<BTreeSet<_>>().len() != 274
        || triangles
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .ne(0..274)
    {
        return Err("invalid derived topology".into());
    }
    let vertices = source_ids
        .iter()
        .map(|&i| &m.source["vertices"][i])
        .collect::<Vec<_>>();
    Ok(
        json!({"vertices":vertices,"triangles":triangles,"groups":slots,"faceMaterials":materials,"sourceVertexIndices":source_ids,"parts":parts}),
    )
}
fn extents(m: &Mesh) -> [Point; 2] {
    let b = bounds(&m.points);
    [b.map(|v| v[0]), b.map(|v| v[1])]
}
fn files(base: &Path, dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let spec = parse(include_bytes!("vulture/source.json"))?;
    let r = source(base, &spec)?;
    let (d, n) = (&r["design"], &r["nativeDesign"]);
    let (detail, native) = (calibrated(d)?, calibrated(n)?);
    let (dl, nl) = (labels(true), labels(false));
    fn strings(list: &[String]) -> Vec<&str> {
        list.iter().map(String::as_str).collect()
    }
    let (dl, nl) = (strings(&dl), strings(&nl));
    let mut names = vec![];
    for &name in dl.iter().chain(&nl) {
        if !names.contains(&name) {
            names.push(name)
        }
    }
    if names.len() != 177 || extents(&detail)[1][2] - extents(&detail)[0][2] != 30. {
        return Err("invalid SH039 geometry".into());
    }
    let dg = assign(&detail, &dl, &names, &json!([5132, 8272, 501]))?;
    let ng = assign(&native, &nl, &names, &json!([1812, 3016, 155]))?;
    let mut reduced = proposal(&native, &ng)?;
    let derived_bytes = encode_line(&reduced)?;
    reduced["materials"] = n["materials"].clone();
    let mut candidate = Mesh::new(&reduced, 1.)?;
    exact(&mut candidate, 6000, 611)?;
    let (verts, tris) = geometry(&[&detail, &native], "MSH039V1")?;
    let mut outputs: Products = vec![
        ("source.vertices".into(), verts),
        ("source-triangles.bin".into(), tris),
        (
            "source-piece-membership.bin".into(),
            [dg.as_slice(), ng.as_slice()].concat(),
        ),
        (
            "PIECES.json".into(),
            encode_line(&json!({"pieces":names,"roundingMetres":0.02}))?,
        ),
        ("visual.bin".into(), detail.visual("VUL3VIZ1", true, false)?),
        (
            "native-visual.bin".into(),
            native.visual("VUL3VIZ1", true, false)?,
        ),
        (
            "derived-native-visual.bin".into(),
            candidate.visual("VUL3VIZ1", true, false)?,
        ),
        ("DERIVED-NATIVE.json".into(), derived_bytes),
    ];
    let provenance = json!({"sourceId":"SH039","revision":"0d8cc9ebe0018bf74b0d9fa10ef23b70339dd6b0","originalSourcePath":"replacement-hulls/SH039-design.toml","originalSourceSHA256":"2b69475d2bc724889e10506f88e72df522dd054328c486d5cc67a36d209438c2","sourcePaths":spec["paths"],"sourceHashes":spec["pins"],"derivedHashes":pins(&outputs),"calibrationRatio":"6000/611","sourceCoordinates":"relative original units; exact source ratio applied once","physicalStatus":"unqualified authored empty-dry budget; no operating or acquisition authority","license":fs::read_to_string(base.join("LICENSE"))?});
    let (clearances, witness) = routes::report([&detail, &native, &candidate], &dg, &ng)?;
    let mut original = json!({"schema":1,"id":"SH039","name":"Vulture Mk III","metresPerUnit":6000./611.,"roundingMetres":0.02,
      "detail":{"vertices":d["vertices"],"triangles":d["faces"],"groups":dg},"native":{"vertices":n["vertices"],"triangles":n["faces"],"groups":ng},
      "materials":appearance(&json!({"materials":d["materials"],"faceTextures":[]}))?.0,"faceMaterials":d["faceMaterials"],"engineering":null,"flight":{"maxSpeed":52.5},"clearances":clearances,"provenance":provenance});
    original["provenance"]["nativeVariant"] =
        json!("archived original; above 512 face cap; expected refusal");
    let mut proposal = original.clone();
    proposal["id"] = json!("SH039-DERIVED-NATIVE-508");
    proposal["name"] = json!("Vulture Mk III (derived native candidate)");
    proposal["native"] = json!({"vertices":reduced["vertices"],"triangles":reduced["triangles"],"groups":reduced["groups"]});
    proposal["provenance"]["nativeVariant"] = json!(
        "508-face structural candidate derived only from archived SH039, not the original and not admitted"
    );
    outputs.push(("SOURCE-GEOMETRY.json".into(),encode_line(&json!({"id":"SH039","originalDetailed":{"vertices":5132,"faces":8272,"components":501,"boundsMetres":extents(&detail)},"originalNative":{"vertices":1812,"faces":3016,"components":155,"boundsMetres":extents(&native),"faceLimit":512,"status":"above cap"},"derivedNative":{"vertices":candidate.points.len(),"faces":candidate.triangles.len(),"boundsMetres":extents(&candidate),"status":"candidate only"},"provenance":provenance}))?));
    let mut files = outputs
        .into_iter()
        .map(|(k, v)| (base.join(k), v))
        .collect::<Vec<_>>();
    for (name, data) in [
        (ORIGINAL, original),
        (CANDIDATE, proposal),
        (WITNESS, witness),
    ] {
        files.push((dir.join(name), encode_line(&data)?))
    }
    Ok(files)
}
pub(super) fn run(flags: &[String]) -> Result<()> {
    let base = root().join("assets/fleet/sh039");
    let dir = root().join("integration/sh039-vulture-mk3");
    if flags.is_empty() || flags == ["--check"] {
        return publish(&files(&base, &dir)?, !flags.is_empty());
    }
    let data = if flags == ["--station"] {
        station::verify(&base)?
    } else {
        studio::report(&base, &dir, flags)?
    };
    std::io::stdout().lock().write_all(&document(&data)?)?;
    Ok(())
}
#[cfg(test)]
mod tests;
