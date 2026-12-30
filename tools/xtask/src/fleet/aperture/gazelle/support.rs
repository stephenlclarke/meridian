use super::*;
fn map(group: usize, native: bool) -> usize {
    if native {
        [0, 1, 2, 3, 4, 5, 8, 9, 10, 13, 15][group]
    } else {
        group
    }
}
type Partition = (Vec<Value>, Vec<u8>, Vec<BTreeSet<usize>>);
pub(super) fn partition(m: &Mesh, p: &Value, native: bool) -> Result<Partition> {
    let groups = archive::components(m);
    if groups.len() != if native { 11 } else { 30 } {
        return Err("wrong component count".into());
    }
    let (major, tube) = if native { (8, 4) } else { (64, 12) };
    let mut rows = vec![];
    let mut assignments = vec![];
    let mut ids = vec![BTreeSet::new(); 37];
    for (i, group) in groups.iter().enumerate() {
        let start = group[0];
        let limit = start + group.len();
        if group.iter().copied().ne(start..limit) {
            return Err("noncontiguous part".into());
        }
        let j = map(i, native);
        let first = assignments.len();
        let mut pieces = BTreeSet::new();
        for f in &m.triangles[first..] {
            if !(start..limit).contains(&f[0]) {
                break;
            }
            if f.iter().any(|v| !(start..limit).contains(v))
                || f[0] == f[1]
                || f[1] == f[2]
                || f[0] == f[2]
            {
                return Err("invalid component face".into());
            }
            let local = assignments.len() - first;
            let piece = match j {
                0 | 1 => j,
                2 => {
                    let ring = local / (2 * tube);
                    let pt = local / 2 % tube;
                    let v = |r: usize, k: usize| start + (r % major) * tube + k % tube;
                    let a = v(ring, pt);
                    let b = v(ring + 1, pt);
                    let c = v(ring + 1, pt + 1);
                    let d = v(ring, pt + 1);
                    if ring >= major || *f != [[a, b, c], [a, c, d]][local % 2] {
                        return Err("loop adjacency or winding".into());
                    }
                    2 + ring / (major / 8)
                }
                _ => j + 7,
            };
            pieces.insert(piece);
            ids[piece].extend(f.iter().copied());
            assignments.push(piece as u8);
        }
        let count = assignments.len() - first;
        if count == 0 || j == 2 && (group.len() != major * tube || count != 2 * major * tube) {
            return Err("invalid part size".into());
        }
        rows.push(json!({"component":i,"derivedLabel":p["names"][j],"startVertex":start,"vertexCount":group.len(),"startFace":first,"faceCount":count,"pieces":pieces}));
    }
    if assignments.len() != m.triangles.len() {
        return Err("unassigned faces".into());
    }
    let start = groups[2][0];
    let mut times = vec![0; m.points.len()];
    for &i in ids.iter().flatten() {
        times[i] += 1
    }
    for (i, n) in times.into_iter().enumerate() {
        let seam = (start..start + major * tube).contains(&i)
            && ((i - start) / tube).is_multiple_of(major / 8);
        if n != if seam { 2 } else { 1 } {
            return Err("support seam mismatch".into());
        }
    }
    Ok((rows, assignments, ids))
}
fn appearance(m: &Mesh, native: bool) -> Result<()> {
    let mut counts = [0, 0];
    for (i, t) in array(&m.source["faceTextures"])?.iter().enumerate() {
        match t["texture"].as_i64() {
            Some(-1) => match index(&m.source["faceMaterials"][i])? {
                5 => counts[0] += 1,
                6 => counts[1] += 1,
                _ => return Err("unknown unmapped material".into()),
            },
            Some(0..=2) => {}
            _ => return Err("invalid texture".into()),
        }
    }
    if counts != if native { [8, 8] } else { [960, 256] }
        || ["faceMaterials", "faceTextures"]
            .iter()
            .any(|&k| m.source[k].as_array().map(Vec::len) != Some(m.triangles.len()))
    {
        return Err("unmapped inventory changed".into());
    }
    Ok(())
}
pub(super) fn encode(
    p: &Value,
    meshes: [&Mesh; 2],
    out: &mut Vec<(&'static str, Vec<u8>)>,
) -> Result<(Value, Value)> {
    let mut desc = vec![];
    let mut names = array(&p["names"])?.clone();
    names.splice(
        2..3,
        (0..8).map(|i| json!(format!("elliptical service loop sector {i}"))),
    );
    let mut pieces = json!({"labelScope":"Derived geometric labels; no creator-ownership record is present in the frozen source.","pieces":names});
    let config = json!({"detail":[3008,5900,30],"native":[172,304,11],"palette":"ice-cobalt","length":38.29});
    let mut faces = vec![];
    let mut support = b"MSH019S1".to_vec();
    support.extend(3104u32.to_le_bytes());
    support.extend(204u32.to_le_bytes());
    let mut indices = vec![];
    let mut membership = vec![];
    for (i, m) in meshes.into_iter().enumerate() {
        let native = i == 1;
        let stats = archive::measure(m, &config, if native { "native" } else { "detail" })?;
        if stats["bounds"] != json!([[-11.3, -6.9, -16.79], [11.3, 6.9, 21.5]]) {
            return Err("wrong metre bounds".into());
        }
        appearance(m, native)?;
        let (rows, owners, ids) = partition(m, p, native)?;
        let mut d = json!({"vertices":m.points.len(),"faces":m.triangles.len(),"components":rows.len(),"boundsMetres":stats["bounds"]});
        if native {
            d["exactFaceLimit"] = json!(512);
            d["sourceStatus"] = json!(
                "Approved authored metre native LOD; no Meridian native qualification claimed."
            )
        }
        desc.push(d);
        pieces[if native {
            "nativeCandidate"
        } else {
            "detailed"
        }] = json!(rows);
        faces.extend(owners);
        for (k, points) in ids.iter().enumerate() {
            for &j in points {
                for x in m.points[j] {
                    support.extend(x.to_le_bytes())
                }
                indices.extend(u32::try_from(j + 3008 * i)?.to_le_bytes());
                membership.push(k as u8);
            }
        }
        if membership.len() != [3104, 3308][i] {
            return Err("wrong support count".into());
        }
    }
    out.extend([
        ("source-face-membership.bin", faces),
        ("support.vertices", support),
        ("support-source-indices.bin", indices),
        ("support-piece-membership.bin", membership),
        (
            "COMPONENT-PIECES.json",
            format!("{pieces:#}\n").into_bytes(),
        ),
    ]);
    Ok((desc.remove(0), desc.remove(0)))
}
