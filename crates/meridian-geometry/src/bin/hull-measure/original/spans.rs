//! Alternative collision supports retain the original drawing and its triangle order.
use super::*;
type Fans = BTreeMap<String, BTreeMap<usize, Vec<Vec<Face>>>>;
type Scores = Pair<i64>;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    intact_upper_millimetres: Scores,
    #[serde(rename = "4SpansUpperMillimetres")]
    four: Scores,
    #[serde(rename = "8SpansUpperMillimetres")]
    eight: Scores,
}

fn certify_spans(h: &Hull, ids: &[usize], count: usize, fans: &[Vec<Face>]) -> Result<()> {
    if !matches!(count, 4 | 8) || fans.len() != count {
        return Err("wrong span count".into());
    }
    let mut spans = vec![Vec::new(); count];
    let split = ids.partition_point(|&i| i < h.split);
    for (rings, w, n, faces) in [
        (&ids[..split], 12, 64, &h.faces.detailed),
        (&ids[split..], 4, 8, &h.faces.native),
    ] {
        if rings.len() != w * n {
            return Err("wrong ring sampling".into());
        }
        let step = n / count;
        for (i, span) in spans.iter_mut().enumerate() {
            for row in i * step..=(i + 1) * step {
                let j = (row % n) * w;
                span.extend_from_slice(&rings[j..j + w])
            }
            span.sort_unstable()
        }
        let mut seen = 0;
        for tri in faces
            .iter()
            .filter(|tri| tri.iter().all(|v| rings.binary_search(v).is_ok()))
        {
            seen += 1;
            if !spans
                .iter()
                .any(|s| tri.iter().all(|v| s.binary_search(v).is_ok()))
            {
                return Err("uncovered collar face".into());
            }
        }
        if seen != w * n * 2 {
            return Err("changed collar faces".into());
        }
    }
    for (span, fan) in spans.iter().zip(fans) {
        certify(&h.vertices, span, fan)?;
    }
    Ok(())
}
fn names(id: &str) -> &'static [&'static str] {
    match id {
        "sh068" => &["port-forward-collar", "starboard-forward-collar"],
        "sh078" => &["ring-wing"],
        _ => &[
            "port-aft-collar",
            "port-forward-collar",
            "starboard-aft-collar",
            "starboard-forward-collar",
        ],
    }
}
fn checked_fans(h: &Hull, dir: &Path, id: &str) -> Result<Fans> {
    let mut fans: Fans = serde_json::from_slice(&fs::read(dir.join("OPTION-SUPPORT-FANS.json"))?)?;
    if fans.len() != names(id).len() {
        return Err("incorrect collar inventory".into());
    }
    for &name in names(id) {
        let rows = fans.get_mut(name).ok_or("missing collar")?;
        let ids = &h
            .groups
            .iter()
            .find(|g| g.0 == name)
            .ok_or("missing source group")?
            .1;
        if rows.len() != 2 {
            return Err("invalid refinement count".into());
        }
        for (&count, faces) in rows.iter() {
            certify_spans(h, ids, count, faces)?
        }
    }
    Ok(fans)
}

pub(super) fn options(h: &Hull, p: &Profile, id: &str) -> Result<String> {
    let dir = Path::new("integration").join(&p.dir);
    let fans = checked_fans(h, &dir, id)?;
    // Recompute the intact bounds so the report does not depend on a previous run.
    let baseline = h.fit(id, p)?;
    let mut unchanged = Pair {
        detailed: 0,
        native: 0,
    };
    for (name, row) in &baseline.pieces.0 {
        if !fans.contains_key(name) {
            unchanged.detailed = unchanged.detailed.max(row.detailed);
            unchanged.native = unchanged.native.max(row.native);
        }
    }
    let grid = h
        .vertices
        .iter()
        .copied()
        .map(inputs::grid)
        .collect::<crate::ResultOf<Vec<_>>>()?;
    let a = Index::new(inputs::indexed(&grid, h.faces.detailed.clone())?)?;
    let b = Index::new(inputs::indexed(&grid, h.faces.native.clone())?)?;
    let mut rows = vec![];
    for &name in names(id) {
        let intact = baseline
            .pieces
            .0
            .iter()
            .find(|row| row.0 == name)
            .ok_or("missing whole ring")?
            .1;
        let measure = |count| -> Result<Scores> {
            let mut max = Pair {
                detailed: 0,
                native: 0,
            };
            for faces in &fans[name][&count] {
                max.detailed =
                    max.detailed
                        .max(upper(&a, &h.vertices, faces, p.targets[0], true, None)?);
                max.native =
                    max.native
                        .max(upper(&b, &h.vertices, faces, p.targets[1], true, None)?);
            }
            Ok(max)
        };
        rows.push((
            name.to_owned(),
            Options {
                intact_upper_millimetres: intact,
                four: measure(4)?,
                eight: measure(8)?,
            },
        ));
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Report<T> {
        unchanged_other_supports_upper_millimetres: Scores,
        #[serde(flatten)]
        values: T,
    }
    if id == "sh078" {
        #[derive(Serialize)]
        struct Ring {
            ring: Options,
        }
        Ok(serde_json::to_string_pretty(&Report {
            unchanged_other_supports_upper_millimetres: unchanged,
            values: Ring {
                ring: rows.remove(0).1,
            },
        })?)
    } else {
        #[derive(Serialize)]
        struct Collars {
            collars: Pieces<Options>,
        }
        Ok(serde_json::to_string_pretty(&Report {
            unchanged_other_supports_upper_millimetres: unchanged,
            values: Collars {
                collars: Pieces(rows),
            },
        })?)
    }
}

pub(super) fn split(h: &Hull, id: &str) -> Result<Hull> {
    let dir = Path::new("assets/fleet").join(id);
    let m: Manifest = serde_json::from_slice(&fs::read(dir.join("SOURCE-GEOMETRY.json"))?)?;
    let names: Names = serde_json::from_slice(&m.load(&dir, "COLLISION-PIECES.json")?)?;
    let raw = m.load(&dir, "collision-piece-membership.bin")?;
    let (len, seams) = match id {
        "sh055" => (26, 56),
        "sh074" => (55, 512),
        "sh075" => (56, 512),
        "sh078" => (31, 128),
        _ => return Err("unknown split support".into()),
    };
    let mut groups = names
        .pieces
        .into_iter()
        .map(|name| (name, vec![]))
        .collect::<Vec<_>>();
    let rows = raw.as_chunks::<2>().0;
    if groups.len() != len
        || raw.len() != 2 * h.vertices.len()
        || rows.iter().filter(|r| r[1] != 255).count() != seams
    {
        return Err("changed local supports".into());
    }
    for (v, &[a, b]) in rows.iter().enumerate() {
        if a >= b || a as usize >= len || b != 255 && b as usize >= len {
            return Err("invalid dual assignment".into());
        }
        groups[a as usize].1.push(v);
        if b != 255 {
            if id == "sh055" {
                let name = groups[a as usize]
                    .0
                    .strip_suffix("-wing-1")
                    .ok_or("wing seam")?;
                if groups[b as usize].0 != format!("{name}-wing-2") {
                    return Err("wing seam crosses sides".into());
                }
            }
            groups[b as usize].1.push(v)
        }
    }
    for (faces, expected) in [(&h.faces.detailed, 1432), (&h.faces.native, 72)] {
        let mut wings = 0;
        for &[a, b, c] in faces {
            let mut shared = rows[a]
                .into_iter()
                .filter(|i| *i != 255 && rows[b].contains(i) && rows[c].contains(i))
                .peekable();
            if shared.peek().is_none() {
                return Err("triangle crosses local supports".into());
            }
            wings += usize::from(shared.any(|s| groups[s as usize].0.contains("-wing-")))
        }
        if id == "sh055" && wings != expected {
            return Err("uncovered wing".into());
        }
    }
    Ok(Hull {
        vertices: h.vertices.clone(),
        faces: h.faces.clone(),
        split: h.split,
        groups,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StandOff {
    wing: String,
    support_vertices: Face,
    weights_over_five: Face,
    nearest_triangles: Vec<usize>,
    strict_lower_millimetres: i64,
}
pub(super) fn condor(h: &Hull, p: &Profile) -> Result<String> {
    let dir = Path::new("integration").join(&p.dir);
    let fans: BTreeMap<String, Vec<Face>> =
        serde_json::from_slice(&fs::read(dir.join("SUPPORT-FAN.json"))?)?;
    let w: Pair<StandOff> =
        serde_json::from_slice(&fs::read(dir.join("WING-STANDOFF-WITNESSES.json"))?)?;
    let (points, scale) = inputs::dyadic(h.vertices.clone(), 1., 0)?;
    let measure = |s: StandOff, faces: &[Face]| -> Result<i64> {
        let group = &h
            .groups
            .iter()
            .find(|g| g.0 == s.wing)
            .ok_or("missing wing")?
            .1;
        if !s.wing.ends_with("-wing")
            || !fans
                .get(&s.wing)
                .is_some_and(|f| f.contains(&s.support_vertices))
            || !s.support_vertices.iter().all(|i| group.contains(i))
            || s.weights_over_five.iter().sum::<usize>() != 5
        {
            return Err("wrong prior wing support".into());
        }
        let q = std::array::from_fn(|axis| {
            s.support_vertices
                .iter()
                .zip(s.weights_over_five)
                .map(|(&v, k)| &points[v][axis] * k)
                .sum()
        });
        let scaled = points
            .iter()
            .map(|v| v.each_ref().map(|x| x * 5))
            .collect::<Vec<_>>();
        let index = Index::new(inputs::indexed(&scaled, faces.to_vec())?)?;
        let hit = index.nearest(&q);
        let factor = &scale * Z::from(5);
        let mm = (hit.distance.0 * Z::from(1_000_000) / (hit.distance.1 * factor.pow(2))).sqrt()
            - Z::from(1);
        if mm.to_i64() != Some(s.strict_lower_millimetres) || hit.faces != s.nearest_triangles {
            return Err("wrong wing stand-off".into());
        }
        surface::verify_lower(&q, factor, mm, &index.triangles)?;
        Ok(s.strict_lower_millimetres)
    };
    #[derive(Serialize)]
    struct Collision {
        #[serde(flatten)]
        fit: Report,
        #[serde(rename = "priorWingStrictLowerMillimetres")]
        prior: Scores,
    }
    let prior = Pair {
        detailed: measure(w.detailed, &h.faces.detailed)?,
        native: measure(w.native, &h.faces.native)?,
    };
    let fit = split(h, "sh055")?.fit("sh055-split", p)?;
    Ok(serde_json::to_string_pretty(&Collision { fit, prior })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(folder: &str) -> Result<std::path::PathBuf> {
        Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../integration")
            .join(folder)
            .canonicalize()?)
    }
    // Load the same digested streams without changing the process-wide working directory.
    #[test]
    fn published_fans_cover_every_span() -> Result<()> {
        for name in [
            "sh068-badger",
            "sh074-dzo",
            "sh075-dzo-mk-ii",
            "sh078-oryx-voyager",
        ] {
            let id = &name[..5];
            let folder = dir(name)?;
            let h = Hull::read_from(&folder.join("../../assets/fleet").join(id), id)?;
            checked_fans(&h, &folder, id)?;
        }
        Ok(())
    }
    #[test]
    fn foreign_vertex_missing_span_and_reversed_winding_fail() -> Result<()> {
        let folder = dir("sh074-dzo")?;
        let h = Hull::read_from(&folder.join("../../assets/fleet/sh074"), "sh074")?;
        let fans: Fans =
            serde_json::from_slice(&fs::read(folder.join("OPTION-SUPPORT-FANS.json"))?)?;
        let name = names("sh074")[0];
        let rows = &fans[name][&4];
        let ids = &h
            .groups
            .iter()
            .find(|g| g.0 == name)
            .ok_or("missing collar")?
            .1;
        certify_spans(&h, ids, 4, rows)?;
        let mut changed = rows.clone();
        changed[0][0][0] = h.vertices.len();
        assert!(certify_spans(&h, ids, 4, &changed).is_err());
        assert!(certify_spans(&h, ids, 4, &rows[..3]).is_err());
        let mut changed = rows.clone();
        changed[0][0].swap(1, 2);
        assert!(certify_spans(&h, ids, 4, &changed).is_err());
        Ok(())
    }
}
