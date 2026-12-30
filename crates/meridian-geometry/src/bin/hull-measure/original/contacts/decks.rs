//! Preserve the authored ordinate gaps across both source meshes.
use super::super::Pieces;
use super::*;
use num_traits::Signed;

pub(super) fn service(mesh: &Mesh, id: &str) -> Result<Pieces<i64>> {
    let checks = if id == "sh067" {
        vec![
            (
                "port-rail-above-deck",
                1,
                "low freight deck[1]",
                "longitudinal low deck support[1]",
            ),
            (
                "center-rail-above-deck",
                1,
                "low freight deck[1]",
                "longitudinal low deck support[2]",
            ),
            (
                "starboard-rail-above-deck",
                1,
                "low freight deck[1]",
                "longitudinal low deck support[3]",
            ),
            (
                "port-casing-ahead-of-luminous-recess",
                2,
                "engine_pair/negative side/propulsion luminous recess[1]",
                "engine_pair/negative side/propulsion casing[1]",
            ),
            (
                "starboard-casing-ahead-of-luminous-recess",
                2,
                "engine_pair/positive side/propulsion luminous recess[1]",
                "engine_pair/positive side/propulsion casing[1]",
            ),
        ]
    } else {
        vec![
            (
                "lower-interdeck-service-well",
                1,
                "lower-service-well",
                "middle-platform",
            ),
            (
                "upper-interdeck-service-well",
                1,
                "middle-service-well",
                "upper-platform",
            ),
            (
                "port-engine-casing-to-recess",
                2,
                "port-engine-recess",
                "port-engine-casing",
            ),
            (
                "starboard-engine-casing-to-recess",
                2,
                "starboard-engine-recess",
                "starboard-engine-casing",
            ),
            (
                "port-stack-brace-to-platform",
                0,
                "port-stack-brace",
                "lower-platform",
            ),
            (
                "starboard-platform-to-stack-brace",
                0,
                "lower-platform",
                "starboard-stack-brace",
            ),
        ]
    };
    let mut out = vec![];
    for (name, axis, a, b) in checks {
        let end = mesh
            .group(a)?
            .iter()
            .map(|&k| &mesh.points[k][axis])
            .max()
            .ok_or("no lower support")?;
        let start = mesh
            .group(b)?
            .iter()
            .map(|&k| &mesh.points[k][axis])
            .min()
            .ok_or("no upper support")?;
        if start <= end {
            return Err("closed source gap".into());
        }
        out.push((
            name.to_owned(),
            ((start - end) * Z::from(1000) / &mesh.scale)
                .to_i64()
                .ok_or("gap overflow")?,
        ))
    }
    Ok(Pieces(out))
}

pub(super) fn ox(mesh: &Mesh, p: &Profile, design: Pairs, native_design: Pairs) -> Result<Proof> {
    let expected = Pairs::from([
        [0, 2],
        [0, 3],
        [0, 7],
        [0, 10],
        [1, 2],
        [1, 3],
        [1, 6],
        [1, 7],
        [1, 9],
        [1, 10],
        [4, 5],
        [6, 7],
        [9, 10],
    ]);
    if design != expected || native_design != expected {
        return Err("changed deck contacts".into());
    }
    let (key, n, d, targets) = if p.folder == "sh099-ox" {
        ("sh099", 27500, 997, [7723, 441, 137, 137])
    } else {
        ("sh100", 2200000, 82469, [7469, 426, 133, 133])
    };
    let ratio = crate::Q::new(n.into(), d.into());
    let factor = ratio.to_f64().ok_or("invalid scale")?;
    // Each original vertex list is a single JSON-compatible array in the pinned resource.
    // Measure the unscaled dyadics before converting to metres with the exact ratio.
    let raw = fs::read_to_string(Path::new("assets/fleet").join(key).join("resource.toml"))?;
    let points = raw
        .lines()
        .filter_map(|s| s.strip_prefix("vertices = "))
        .map(serde_json::from_str::<Vec<Vertex>>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let h = mesh.hull;
    if points.len() != 2
        || points[0].len() != h.split
        || points
            .iter()
            .flatten()
            .map(|v| v.map(|x| x * factor))
            .ne(h.vertices.iter().copied())
    {
        return Err("wrong scaled deck vertices".into());
    }
    let raw = points
        .into_iter()
        .flatten()
        .map(exact)
        .collect::<Result<Vec<_>>>()?;
    let mut out = vec![];
    for (i, parts) in [
        components(0..h.split, &h.faces.detailed)?,
        components(h.split..h.vertices.len(), &h.faces.native)?,
    ]
    .iter()
    .enumerate()
    {
        for ((name, a, b, axis), expected) in [
            ("betweenDeckBodies", 0, 1, 1),
            ("betweenUpperDeckAndGlazing", 1, 4, 1),
            ("portDriveRecess", 8, 7, 2),
            ("starboardDriveRecess", 11, 10, 2),
        ]
        .into_iter()
        .zip(targets)
        {
            let values = |index: usize| parts[index].iter().flatten().map(|&j| &raw[j][axis]);
            let delta =
                values(b).min().ok_or("empty deck")? - values(a).max().ok_or("empty deck")?;
            let mm = delta * &ratio * Z::from(1000);
            if !mm.is_positive() || mm.to_integer() != Z::from(expected) {
                return Err("changed structural gap".into());
            }
            if i == 0 {
                out.push((name.to_owned(), expected))
            }
        }
    }
    Ok(Proof::Decks {
        source_overlap_pairs: PairsByLevel {
            design,
            native_design,
        },
        structural_separations_millimetres: Pieces(out),
    })
}
