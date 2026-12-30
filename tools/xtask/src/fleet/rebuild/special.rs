//! Reindeer authored lofts and Magpie's single-vertex glazing repair.
use super::*;

const SELECTIONS: &str = "7da045fdef32ff18c9ffc24d9c75c8e3a6967df6bee3ce9f84c64723ad01c75c";

pub(super) fn selections(dir: &Path, record: &Value) -> Result<Value> {
    let data = read(&dir.join("REBUILD-SELECTIONS.json"), SELECTIONS)?;
    let entries = data["parts"]
        .as_object()
        .ok_or("missing Reindeer selections")?;
    let mut count = 0;
    for key in ["selectedSourceVertexIndices", "recessedWellSelections"] {
        for (idx, v) in record[key].as_object().ok_or("missing sampling indices")? {
            if key == "recessedWellSelections" && array(v)?.len() == 5 {
                continue;
            }
            count += 1;
            if entries.get(idx).is_none_or(|part| &part["indices"] != v) {
                return Err("changed source selection".into());
            }
        }
    }
    if entries.len() != count {
        return Err("extra source selection".into());
    }
    Ok(data["parts"].clone())
}

// Compare the exact signed plane error from the vertex mean, scaled by the L1 diameter.
fn bound(vertices: &[Point], faces: &[Face]) -> Result<()> {
    type V = [Rational; 3];
    let points = vertices
        .iter()
        .map(|p| {
            let [x, y, z] = p.map(|c| Rational::from_float(c).ok_or("invalid coordinate"));
            Ok([x?, y?, z?])
        })
        .collect::<Result<Vec<_>>>()?;
    if Section::solid(vertices, faces, 2)? <= 0. {
        return Err("inverted loft".into());
    }
    let count = Rational::from_integer(points.len().into());
    let mut diameter = Rational::from_integer(0.into());
    for j in 0..3 {
        let values = points.iter().map(|p| &p[j]);
        diameter += values.clone().max().ok_or("empty")? - values.min().ok_or("empty")?;
    }
    let factor = diameter * &count * Rational::from_integer(1_000_000.into());
    for &[i, j, k] in faces {
        let a = &points[i];
        let diff = |v: usize| -> V { std::array::from_fn(|d| &points[v][d] - &a[d]) };
        let (b, c) = (diff(j), diff(k));
        let normal: V = std::array::from_fn(|d| {
            let u = (d + 1) % 3;
            let v = (d + 2) % 3;
            &b[u] * &c[v] - &b[v] * &c[u]
        });
        let offsets = points.iter().map(|p| {
            (0..3)
                .map(|d| &normal[d] * (&p[d] - &a[d]))
                .sum::<Rational>()
        });
        let distance = -offsets.clone().sum::<Rational>();
        if offsets.max().ok_or("no offsets")? * &factor >= distance {
            return Err("loft exceeds radial error limit".into());
        }
    }
    Ok(())
}

pub(super) fn selected(
    row: &Section,
    rec: &Value,
    part: &Value,
    well: bool,
    scale: f64,
) -> Result<Section> {
    if rec["part"] != part["name"] {
        return Err("wrong part".into());
    }
    let ids = indices(&rec["indices"])?;
    let vertices = row.chosen(&ids)?;
    let points = vertices.iter().map(point).collect::<Result<Vec<_>>>()?;
    let physical = points
        .iter()
        .map(|p| p.map(|x| x * scale))
        .collect::<Vec<_>>();
    let faces = array(&rec["faces"])?
        .iter()
        .map(|v| face(v, ids.len()))
        .collect::<Result<Vec<_>>>()?;
    if Section::solid(&points, &faces, 2)? <= 0. {
        return Err("inverted selected mesh".into());
    }
    if well {
        let tip = ids.len() - 1;
        let mut next = [None; 4];
        for &[a, b, c] in faces.get(..4).ok_or("missing rim")? {
            if c != tip || a >= 4 || b >= 4 || next[a].replace(b).is_some() {
                return Err("invalid rim".into());
            }
        }
        let mut rim = vec![];
        let mut i = 0;
        for _ in 0..4 {
            if rim.contains(&i) {
                return Err("short rim".into());
            }
            rim.push(i);
            i = next[i].ok_or("disconnected rim")?;
        }
        if i != 0 {
            return Err("open rim".into());
        }
        let mut solid = faces[4..].to_vec();
        solid.extend([[0, rim[1], rim[2]], [0, rim[2], rim[3]]]);
        bound(&physical[..tip], &solid)?;
        return row.remap(&ids, faces, false, 4);
    }
    bound(&physical, &faces)?;
    let src = row.points()?;
    let tris = row
        .faces
        .iter()
        .map(|f| f.map(|k| src[k]))
        .collect::<Vec<_>>();
    let picks = indices(&rec["sourceFaceIndices"])?;
    if picks.len() != faces.len() {
        return Err("missing source selection".into());
    }
    let mut maps = vec![];
    let mut materials = vec![];
    for (f, i) in faces.iter().zip(picks) {
        let t = f.map(|k| points[k]);
        loft::select(&tris, loft::centroid(t), Some(i))?;
        maps.push(loft::texture(row, tris[i], t, i));
        materials.push(row.materials[i].clone());
    }
    if row.materials.iter().any(|m| !materials.contains(m)) {
        return Err("loft lost a source material".into());
    }
    Ok(Section {
        vertices,
        faces,
        materials,
        maps,
    })
}
pub(super) fn glazing(dir: &Path, original: &Value, owner: &Value) -> Result<Value> {
    let archive = read(
        &dir.join("ARCHIVED-COLLISION.json"),
        "14bd0b0b60ec183d862c9d58707fb78cfe87a5c7dbbc8dedd7dcc8806b048f28",
    )?;
    let baseline = &archive["nativeDesign"];
    let mut output = baseline.clone();
    for key in ["vertices", "faces", "faceMaterials", "faceTextures"] {
        output[key] = json!([]);
    }
    let mut bindings = vec![];
    let parts = array(&owner["models"]["nativeDesign"]["parts"])?;
    let picks = array(&archive["parts"])?;
    if parts.len() != picks.len() {
        return Err("changed Magpie part count".into());
    }
    for (i, (pick, src)) in picks.iter().zip(parts).enumerate() {
        if index(&pick["index"])? != i {
            return Err("changed Magpie order".into());
        }
        let mut ids = indices(&pick["originalVertexIDs"])?;
        let mut section = if i == 19 {
            let base = index(&src["vertexStart"])?;
            if !ids.contains(&411) || ids.contains(&377) {
                return Err("changed glazing swap".into());
            }
            ids.retain(|&i| i != 411);
            ids.push(377);
            ids.sort_unstable();
            let local = ids
                .iter()
                .map(|v| v.checked_sub(base).ok_or("foreign glazing vertex"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            loft::build(
                &Section::extract(original, src)?,
                &local,
                "sh107",
                i,
                &loft::recipes()?,
                &mut |_, _, _, _, _| {},
            )?
        } else {
            Section::extract(baseline, pick)?
        };
        section.vertices = ids
            .iter()
            .map(|&i| original["vertices"][i].clone())
            .collect();
        let mut row = section.append(&mut output, src, false)?;
        row["originalVertexIDs"] = json!(ids);
        bindings.push(row)
    }
    if array(&output["faces"])?.len() != 512 {
        return Err("wrong glazing repair size".into());
    }
    Ok(
        json!({"id":"SH107","role":"derived native inspection candidate","originalSourceSHA256":owner["geometrySHA256"],"r3SHA256":owner["contractSHA256"],"baselineCandidateSource":"ARCHIVED-COLLISION.json","contactRepair":{"part":19,"sourceVertexOut":411,"sourceVertexIn":377},"nativeCandidate":output,"parts":bindings}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reindeer_authored_seam_rejects_unrelated_face_and_unpinned_selection() -> Result<()> {
        let p = &profiles()?["sh150"];
        let dir = root().join("integration").join(string(&p["folder"])?);
        let s = source("sh150", &root().join("assets/fleet/sh150"), &dir, p)?;
        let (owner, record) = s.candidate.ok_or("missing selection")?;
        let part = &owner["models"]["nativeDesign"]["parts"][5];
        let row = Section::extract(&s.resource["nativeDesign"], part)?;
        let mut rec = selections(&dir, &record)?["5"].clone();
        let check = |rec: &Value| selected(&row, rec, part, false, scale(p)?);
        let uv = &row.maps[6]["uv"];
        assert_eq!(check(&rec)?.maps[7]["uv"], json!([uv[1], uv[2], uv[2]]));
        rec["sourceFaceIndices"][7] = json!(0);
        assert!(check(&rec).is_err_and(|e| e.to_string().contains("nearest source surface")));
        assert!(read(&dir.join("REBUILD-SELECTIONS.json"), &"0".repeat(64)).is_err());
        run("sh150", p)
    }
}
