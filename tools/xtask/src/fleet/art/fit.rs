use super::*;
use crate::{contact, mesh, surface};
use num_bigint::BigInt as Z;
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fans {
    schema: u8,
    derived_from_diagnostic_sha256: String,
    modes: Modes,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Modes {
    archive: Record,
    candidate: Record,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    scaled_sha256: String,
    group_sha256: String,
    supports: Vec<Support>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Support {
    part: String,
    occurrence: usize,
    source_indices: Vec<usize>,
    points_sha256: String,
    pub(super) triangles: Vec<Face>,
}

fn points_hash(v: &[Point]) -> String {
    sha(&v
        .iter()
        .flatten()
        .flat_map(|x| x.to_le_bytes())
        .collect::<Vec<_>>())
}
pub(in crate::fleet) fn certify(pts: &[Point], faces: &[Face]) -> Result<()> {
    let mut parents = (0..pts.len()).collect::<Vec<_>>();
    let mut used = BTreeSet::new();
    let mut edges = BTreeSet::new();
    for &[a, b, c] in faces {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            if x == y || x.max(y) >= pts.len() {
                return Err("out-of-support vertex".into());
            }
            edges.insert((x.min(y), x.max(y)));
            used.insert(x);
            let i = prepare::leader(&parents, x);
            parents[i] = prepare::leader(&parents, y);
        }
    }
    let mut unique = BTreeSet::new();
    for (i, p) in pts.iter().enumerate() {
        if !unique.insert(p.map(|x| if x == 0. { 0 } else { x.to_bits() })) && used.contains(&i) {
            return Err("non-primary point representative".into());
        }
    }
    let first = *used.first().ok_or("empty fan")?;
    for i in &used {
        if prepare::leader(&parents, *i) != prepare::leader(&parents, first) {
            return Err("disconnected or duplicate fan".into());
        }
    }
    if used.len() + faces.len() != 2 + edges.len() {
        return Err("non-spherical fan".into());
    }
    let exact = pts
        .iter()
        .copied()
        .map(routes::exact)
        .collect::<Result<Vec<_>>>()?;
    let scale = contact::scale(exact.iter());
    let cloud = exact
        .iter()
        .map(|v| contact::integer(v, &scale))
        .collect::<Vec<_>>();
    surface::certify(&cloud, scale, faces)?;
    Ok(())
}
fn grid(p: Point) -> mesh::Point {
    p.map(|x| Z::from((x * 1048576.).round_ties_even() as i64))
}
fn triangles(vertices: &[Point], faces: &[Face]) -> Vec<mesh::Triangle> {
    faces.iter().map(|f| f.map(|i| grid(vertices[i]))).collect()
}
pub(super) fn tree(vertices: &[Point], faces: &[Face]) -> Result<mesh::Index> {
    Ok(mesh::Index::new(triangles(vertices, faces))?)
}
pub(super) fn fixed(pts: &[Point], faces: &[Face], tree: &mesh::Index, min: i64) -> Result<i64> {
    surface::full_upper(tree, triangles(pts, faces), min)
        .to_i64()
        .ok_or("upper overflow".into())
}
pub(super) fn upper(
    pts: &[Point],
    faces: &[Face],
    tree: &mesh::Index,
    minimum: i64,
    centroids: bool,
) -> Result<i64> {
    let tris = triangles(pts, faces);
    let target = if centroids {
        let mut samples = tris.iter().flatten().cloned().collect::<BTreeSet<_>>();
        for &[a, b, c] in faces {
            samples.insert(grid(std::array::from_fn(|i| {
                (pts[a][i] + pts[b][i] + pts[c][i]) / 3.
            })));
        }
        surface::threshold(tree, samples.into_iter().collect(), minimum)?
    } else {
        let mut max = minimum;
        for p in pts {
            let d = tree.nearest(&grid(*p)).distance;
            let mm: Z = d.0 * 1_000_000 / (d.1 * 1048576 * 1048576);
            max = max.max((mm.sqrt().to_i64().ok_or("distance overflow")? / 250 + 2) * 250);
        }
        max
    };
    surface::full_upper(tree, tris, target)
        .to_i64()
        .ok_or("upper overflow".into())
}
impl Support {
    pub(super) fn points(&self, a: &Assembly, i: usize) -> Result<Vec<Point>> {
        if (&self.part, self.occurrence) != (&a.slots[i].0, a.slots[i].1)
            || self.source_indices != a.members(i)
        {
            return Err("changed support name or vertex list".into());
        }
        let pts = self
            .source_indices
            .iter()
            .map(|&n| a.points[n])
            .collect::<Vec<_>>();
        if points_hash(&pts) != self.points_sha256 {
            return Err("changed support coordinates".into());
        }
        if !self.triangles.is_sorted() || self.triangles.iter().any(|&[x, y, z]| x >= y || x >= z) {
            return Err("noncanonical reference face".into());
        }
        certify(&pts, &self.triangles)?;
        Ok(pts)
    }
}
pub(super) fn report(pack: &Pack, reduced: bool) -> Result<Value> {
    let mut a = pack.assembly(reduced)?;
    let arc = matches!(pack.key, "sh066" | "sh061");
    if arc {
        rabbit::spans(pack, &mut a, reduced)?;
    }
    if reduced && pack.collision() {
        pack.check(false)?;
    }
    let supports = if pack.policy.get("diagnostic").is_none() {
        authored(pack, &a, reduced)?
    } else {
        references(pack, &a, reduced)?
    };
    let mut targets = json!({});
    let mut peaks = json!({});
    let mut indices = vec![];
    for (key, model, minimum) in [
        ("detailed", &pack.resource["design"], 1800),
        ("archiveNative", &pack.resource["nativeDesign"], 1800),
        ("candidateNative", &pack.candidate["nativeCandidate"], 2300),
    ] {
        if !reduced && key == "candidateNative" {
            continue;
        }
        let m = Mesh::new(model, pack.scale)?;
        let minimum = if pack.key == "sh048" {
            if key == "candidateNative" { 1600 } else { 1400 }
        } else if arc {
            match key {
                "archiveNative" => 2000,
                "candidateNative" if pack.key == "sh061" => 2400,
                "candidateNative" => 2200,
                _ => 1800,
            }
        } else if pack.collision() {
            1600
        } else {
            minimum
        };
        indices.push((key, tree(&m.points, &m.triangles)?, minimum));
        targets[key] = json!(minimum);
        peaks[key] = json!(0);
    }
    let mut rows = vec![];
    let mut pieces = json!({});
    for (i, s) in supports.into_iter().enumerate() {
        let pts = s.points(&a, i)?;
        let mut values = json!({});
        for (key, target, min) in &indices {
            let value = if pack.key == "sh048" {
                fixed(&pts, &s.triangles, target, *min)?
            } else {
                upper(&pts, &s.triangles, target, *min, true)?
            };
            peaks[*key] = json!(value.max(peaks[*key].as_i64().ok_or("peak")?));
            values[*key] = json!(value);
        }
        if arc {
            pieces[s.part] = values;
            continue;
        }
        if pack.collision() {
            pieces[format!("{}[{}]", s.part, s.occurrence)] = values;
            continue;
        }
        rows.push(json!({"part":s.part,"occurrence":s.occurrence,"upperMillimetres":values}));
    }
    if arc {
        return Ok(
            json!({(if pack.key=="sh061"{"roundingMetres"}else{"nominalPaddingMetres"}):0.02,"minimumRefinementTargetsMillimetres":targets,"fullUpperMillimetres":peaks,"pieces":pieces}),
        );
    }
    if pack.collision() {
        return Ok(json!({"roundingMetres":0.02,"fullUpperMillimetres":peaks,"pieces":pieces}));
    }
    let scope = if reduced {
        "Candidate supports against both native references".to_owned()
    } else {
        format!(
            "Frozen {}-face native archive for comparison",
            pack.policy["faces"][1]
        )
    };
    let name = if pack.key == "sh048" {
        "refinementTargetsMillimetres"
    } else {
        "minimumRefinementTargetsMillimetres"
    };
    Ok(
        json!({"scope":scope,"roundingMetres":0.02,(name):targets,"fullUpperMillimetres":peaks,"pieces":rows}),
    )
}

#[cfg(test)]
#[test]
fn reject_out_of_support_and_disconnected_topology() -> Result<()> {
    for (key, counts) in [
        ("sh048", None),
        ("sh049", None),
        ("sh050", None),
        ("sh051", Some([3316, 3316])),
        ("sh052", None),
        ("sh053", Some([2972, 2804])),
    ] {
        let profiles = profiles()?;
        let pack = Pack::new(key, &profiles[key])?;
        let fans: Fans = serde_json::from_value(pack.file("REFERENCE-FANS.json")?)?;
        for (i, mut mode) in [fans.modes.archive, fans.modes.candidate]
            .into_iter()
            .enumerate()
        {
            let a = pack.assembly(i == 1)?;
            assert_eq!(mode.supports.len(), a.slots.len());
            let n = mode
                .supports
                .iter()
                .map(|s| s.source_indices.len())
                .sum::<usize>();
            assert_eq!(n, a.points.len());
            if key == "sh053" {
                assert_eq!(n, [3992, 3520][i])
            }
            if let Some(c) = counts {
                assert_eq!(
                    mode.supports
                        .iter()
                        .map(|s| s.triangles.len())
                        .sum::<usize>(),
                    c[i]
                )
            }
            for (j, s) in mode.supports.iter().enumerate() {
                s.points(&a, j)?;
            }
            let s = &mut mode.supports[0];
            s.triangles[0][0] = s.source_indices.len();
            assert!(s.points(&a, 0).is_err());
        }
    }
    let mut faces = vec![];
    for a in [0, 4] {
        faces.extend([
            [a, a + 1, a + 2],
            [a, a + 2, a + 3],
            [a, a + 3, a + 1],
            [a + 1, a + 3, a + 2],
        ])
    }
    assert!(certify(&std::array::from_fn::<_, 8, _>(|i| [i as f64; 3]), &faces).is_err());
    Ok(())
}

fn authored(pack: &Pack, a: &Assembly, reduced: bool) -> Result<Vec<Support>> {
    let names = pack.file(if reduced {
        "CANDIDATE-FIT-SUPPORT-FANS.json"
    } else {
        "ARCHIVE-FIT-SUPPORT-FANS.json"
    })?;
    if names.as_object().is_none_or(|v| v.len() != a.slots.len()) {
        return Err("changed fan inventory".into());
    }
    a.slots
        .iter()
        .enumerate()
        .map(|(i, (part, n))| {
            let ids = a.members(i);
            let mut triangles: Vec<Face> =
                serde_json::from_value(names[format!("{part}[{n}]")].clone())?;
            for v in triangles.iter_mut().flatten() {
                *v = ids.binary_search(v).map_err(|_| "cross-piece face")?;
            }
            let points = ids.iter().map(|&j| a.points[j]).collect::<Vec<_>>();
            Ok(Support {
                part: part.clone(),
                occurrence: *n,
                points_sha256: points_hash(&points),
                source_indices: ids,
                triangles,
            })
        })
        .collect()
}

pub(super) fn references(pack: &Pack, a: &Assembly, reduced: bool) -> Result<Vec<Support>> {
    validate(pack, a, reduced, pack.file("REFERENCE-FANS.json")?)
}
fn validate(pack: &Pack, a: &Assembly, reduced: bool, document: Value) -> Result<Vec<Support>> {
    let groups = if !a.spans.is_empty() {
        a.spans
            .iter()
            .flatten()
            .map(|i| *i as i64)
            .collect::<Vec<_>>()
    } else {
        a.groups.iter().copied().map(i64::from).collect()
    };
    let fans: Fans = serde_json::from_value(document)?;
    if fans.schema != 1
        || fans.derived_from_diagnostic_sha256 != pack.policy["diagnostic"]
        || [&fans.modes.archive, &fans.modes.candidate]
            .iter()
            .any(|m| m.supports.len() != a.slots.len())
    {
        return Err("changed reference inventory".into());
    }
    let record = if reduced {
        fans.modes.candidate
    } else {
        fans.modes.archive
    };
    if record.scaled_sha256 != points_hash(&a.points)
        || record.group_sha256
            != sha(&groups
                .iter()
                .flat_map(|&x| x.to_le_bytes())
                .collect::<Vec<_>>())
    {
        return Err("changed reference point stream".into());
    }
    Ok(record.supports)
}

#[cfg(test)]
mod rejection {
    use super::*;

    #[test]
    fn certificate_stream_and_provenance() -> Result<()> {
        let mut p = profiles()?;
        let pack = Pack::new("sh048", &p["sh048"])?;
        let a = pack.assembly(false)?;
        let doc = pack.file("REFERENCE-FANS.json")?;
        for i in 0..8 {
            let mut v = doc.clone();
            match i {
                0 => v["schema"] = json!(2),
                1 => v["derivedFromDiagnosticSha256"] = json!("0".repeat(64)),
                2 => {
                    v["modes"]
                        .as_object_mut()
                        .ok_or("modes")?
                        .shift_remove("candidate");
                }
                3 => v["modes"]["extra"] = json!({}),
                4 => {
                    v["modes"]["archive"]["supports"]
                        .as_array_mut()
                        .ok_or("supports")?
                        .pop();
                }
                5 => v["modes"]["candidate"]["supports"]
                    .as_array_mut()
                    .ok_or("supports")?
                    .push(json!({})),
                6 => v["modes"]["archive"]["scaledSha256"] = json!("0".repeat(64)),
                _ => v["modes"]["archive"]["groupSha256"] = json!("0".repeat(64)),
            }
            assert!(validate(&pack, &a, false, v).is_err(), "{i}");
        }
        p["sh048"]["binding"]["REFERENCE-FANS.json"] = json!("0".repeat(64));
        assert!(references(&Pack::new("sh048", &p["sh048"])?, &a, false).is_err());
        Ok(())
    }

    #[test]
    fn malformed_support_and_inverted_face() -> Result<()> {
        let p = profiles()?;
        let pack = Pack::new("sh048", &p["sh048"])?;
        let a = pack.assembly(false)?;
        let original = &pack.file("REFERENCE-FANS.json")?["modes"]["archive"]["supports"][53];
        for i in 0..11 {
            let mut r = original.clone();
            match i {
                0 => r["part"] = json!("wrong part"),
                1 => r["occurrence"] = json!(true),
                2 => r["extra"] = json!(1),
                3 => r["sourceIndices"].as_array_mut().ok_or("ids")?.reverse(),
                4 => r["pointsSha256"] = json!("0".repeat(64)),
                5 => r["triangles"][0][0] = json!(-1),
                6 => r["triangles"][0][0] = json!(a.members(53).len()),
                7 => r["triangles"][0][0] = json!(true),
                8 => r["triangles"]
                    .as_array_mut()
                    .ok_or("faces")?
                    .push(original["triangles"][0].clone()),
                9 => {
                    r["triangles"].as_array_mut().ok_or("faces")?.pop();
                }
                _ => {
                    let mut s: Support = serde_json::from_value(r)?;
                    s.triangles[0].swap(1, 2);
                    s.triangles.sort_unstable();
                    assert!(s.points(&a, 53).is_err());
                    continue;
                }
            }
            assert!(
                !serde_json::from_value::<Support>(r).is_ok_and(|s| s.points(&a, 53).is_ok()),
                "{i}"
            );
        }
        Ok(())
    }
    #[test]
    fn only_first_occurrence_of_coordinate_is_eligible() -> Result<()> {
        let pts = [
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [0., 0., 0.],
        ];
        let faces = [[0, 1, 3], [0, 2, 1], [0, 3, 2], [1, 2, 3]];
        certify(&pts, &faces)?;
        assert!(certify(&pts, &faces.map(|f| f.map(|i| if i == 0 { 4 } else { i }))).is_err());
        let twice = std::array::from_fn::<_, 8, _>(|i| pts[i % 4].map(|v| v + 3. * (i / 4) as f64));
        assert!(certify(&twice, &[faces, faces.map(|f| f.map(|i| i + 4))].concat()).is_err());
        Ok(())
    }
}
