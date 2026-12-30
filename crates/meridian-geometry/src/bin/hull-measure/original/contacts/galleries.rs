//! Structural gaps use the authored part axes, without the swept probe guard.
use super::super::Pieces;
use super::*;
use flush_fittings::gap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Axis {
    parts: [usize; 2],
    axis: [i64; 3],
    separation_millimetres: i64,
}

fn vertices<'a>(pieces: &[Vec<Face>], mesh: &'a Mesh, index: usize) -> Result<Vec<&'a Point>> {
    let mut indices: BTreeSet<usize> = BTreeSet::new();
    indices.extend(
        pieces
            .get(index)
            .ok_or("unknown gallery component")?
            .iter()
            .flatten(),
    );
    Ok(indices.into_iter().map(|i| &mesh.points[i]).collect())
}

fn gaps(
    mesh: &Mesh,
    pieces: &[Vec<Face>],
    checks: &[Axis],
    expected: &[(&str, i64)],
) -> Result<Pieces<i64>> {
    let mut out = vec![];
    for row in checks {
        let [a, b] = row.parts;
        let first = vertices(pieces, mesh, a)?;
        let second = vertices(pieces, mesh, b)?;
        let distance = gap(
            first.into_iter(),
            second.into_iter(),
            row.axis,
            &mesh.scale,
            row.separation_millimetres,
        )?;
        out.push((format!("{a}-{b}"), distance));
    }
    for &(name, value) in expected {
        if !out.contains(&(name.to_owned(), value)) {
            return Err("gallery gap missing".into());
        }
    }
    Ok(Pieces(out))
}
pub(super) fn verify(
    mesh: &Mesh,
    dir: &Path,
    design: Pairs,
    native_design: Pairs,
) -> Result<Proof> {
    if design.len() != 36
        || !Pairs::from([[0, 2], [0, 8], [1, 3], [7, 9], [13, 14]]).is_subset(&design)
        || native_design != Pairs::from([[1, 3], [5, 7], [9, 10]])
    {
        return Err("original gallery contacts changed".into());
    }
    let axes: BTreeMap<String, Vec<Axis>> =
        serde_json::from_slice(&fs::read(dir.join("ORIGINAL-SEPARATIONS.json"))?)?;
    let h = mesh.hull;
    let detail = components(0..h.split, &h.faces.detailed)?;
    let native = components(h.split..h.vertices.len(), &h.faces.native)?;
    let high = gaps(
        mesh,
        &detail,
        axes.get("design").ok_or("missing detailed axes")?,
        &[("1-2", 450), ("7-8", 450), ("1-7", 5400)],
    )?;
    let low = gaps(
        mesh,
        &native,
        axes.get("nativeDesign").ok_or("missing native axes")?,
        &[
            ("0-2", 878),
            ("0-6", 878),
            ("1-2", 450),
            ("5-6", 450),
            ("1-5", 5400),
        ],
    )?;
    let plane = &mesh.scale * Z::from(-28);
    let hull = vertices(&native, mesh, 0)?;
    let cap = |p: &&Point| p[2] == plane;
    if hull.iter().map(|p| &p[2]).min() != Some(&plane) {
        return Err("wrong hull cap".into());
    }
    let mut caps = vec![];
    for (side, index, sign) in [("port", 4, -1), ("starboard", 8, 1)] {
        let drive = vertices(&native, mesh, index)?;
        if drive.iter().map(|p| &p[2]).max() != Some(&plane) {
            return Err("wrong drive cap".into());
        }
        caps.push((
            side.to_owned(),
            gap(
                hull.iter().copied().filter(cap),
                drive.into_iter().filter(cap),
                [sign, 0, 0],
                &mesh.scale,
                551,
            )?,
        ));
    }
    Ok(Proof::Galleries {
        source_overlap_pairs: PairsByLevel {
            design,
            native_design,
        },
        source_separations_millimetres: Pieces(vec![
            ("design".into(), high),
            ("nativeDesign".into(), low),
        ]),
        native_drive_cap_lateral_gaps_millimetres: Pieces(caps),
    })
}
