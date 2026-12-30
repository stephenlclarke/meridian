//! The Scout has separate Studio vertices along each arch seam. Recover the
//! first matching original point for each support without dropping either side.
use super::*;
use crate::original::Pieces;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct Model {
    vertices: Vec<V>,
    faces: Vec<[usize; 3]>,
}
#[derive(Deserialize)]
struct Resource {
    design: Model,
    #[serde(rename = "nativeDesign")]
    native: Model,
}
pub(super) fn load(p: &Plan) -> ResultOf<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes = fs::read(root.join("assets/fleet/sh033/resource.toml"))?;
    check(&bytes, &p.inputs["resource.toml"])?;
    let r: Resource = toml::from_str(std::str::from_utf8(&bytes)?)?;
    let name = "PANTHER-SCOUT-STUDIO.json";
    let raw = fs::read(root.join("integration").join(&p.folder).join(name))?;
    check(&raw, &p.inputs[name])?;
    let package: Value = serde_json::from_slice(&raw)?;
    let labels: Vec<String> = serde_json::from_value(package["provenance"]["groupNames"].clone())?;
    if labels.len() != p.count {
        return Err("wrong support count".into());
    }
    let mut groups = vec![BTreeSet::new(); labels.len()];
    let mut cloud = vec![];
    let mut faces = vec![];
    for (index, model) in [r.design, r.native].into_iter().enumerate() {
        let offset = cloud.len();
        if [model.vertices.len(), model.faces.len()] != p.levels[index]
            || model
                .faces
                .iter()
                .flatten()
                .any(|&i| i >= model.vertices.len())
            || model
                .vertices
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() >= 32.)
        {
            return Err("invalid Scout mesh".into());
        }
        cloud.extend(model.vertices);
        faces.extend(model.faces.into_iter().map(|f| f.map(|i| i + offset)));
    }
    for key in ["detail", "native"] {
        let slot = &package[key];
        let points: Vec<V> = serde_json::from_value(slot["vertices"].clone())?;
        let membership: Vec<usize> = serde_json::from_value(slot["groups"].clone())?;
        if membership.len() != points.len() {
            return Err("incomplete seam mapping".into());
        }
        for (v, k) in points.into_iter().zip(membership) {
            let i = cloud
                .iter()
                .position(|&x| x == v)
                .ok_or("invented seam point")?;
            groups.get_mut(k).ok_or("bad arch group")?.insert(i);
        }
    }
    Ok(Source {
        revision: Value::Null,
        cloud,
        faces,
        groups: groups
            .into_iter()
            .map(|x| x.into_iter().collect())
            .collect(),
        labels,
    })
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<'a> {
    exposed_lower: Exposed<'a>,
    complete_upper_millimetres: i64,
    piece_upper_millimetres: Pieces<i64>,
    opposite_mesh_witness: Opposite,
}
#[derive(Serialize)]
struct Exposed<'a> {
    group: &'a str,
    millimetres: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Opposite {
    source_vertex: usize,
    nearest_faces: Vec<usize>,
    strict_lower_millimetres: i64,
}
#[derive(Serialize)]
struct Levels<'a> {
    detailed: Report<'a>,
    native: Report<'a>,
}
pub(super) fn certificate(
    p: &Plan,
    s: &Source,
    parts: &[Piece],
    receipt: &Value,
) -> ResultOf<String> {
    let measure = |i: usize| -> ResultOf<Report<'_>> {
        let lod = ["detailed", "native"][i];
        let summary = &receipt["summary"][lod];
        let witness = &summary["largestSample"];
        let target = summary["fullUpperMillimetres"]
            .as_i64()
            .ok_or("missing upper")?;
        let matching = receipt["perGroup"]
            .as_array()
            .ok_or("missing support witnesses")?
            .iter()
            .filter(|r| &r["comparisons"][lod]["largestExposedSample"] == witness)
            .collect::<Vec<_>>();
        let [row] = matching.as_slice() else {
            return Err("ambiguous exposure".into());
        };
        let group = row["group"].as_str().ok_or("missing support")?;
        let faces = measure::triangles(p, s, i);
        let grid = mesh::Index::new(faces.iter().copied().map(measure::grid).collect())?;
        let bounds = s
            .labels
            .iter()
            .zip(parts)
            .map(|(name, part)| -> ResultOf<_> {
                let upper = surface::full_upper(
                    &grid,
                    part.fan.iter().copied().map(measure::grid).collect(),
                    target,
                )
                .to_i64()
                .ok_or("bound overflow")?;
                if upper > target {
                    return Err(format!("{name} exceeds upper").into());
                }
                Ok((name.clone(), upper))
            })
            .collect::<ResultOf<Vec<_>>>()?;
        let triangles = faces.iter().map(|t| t.map(exact)).collect::<Vec<_>>();
        let mm = certified::exposed(
            s,
            parts,
            &triangles,
            serde_json::from_value(witness.clone())?,
            Some(group),
        )?;
        let id: usize = serde_json::from_value(
            receipt["originalCrossSourceDiscrepancy"][lod]["oppositeSourceGlobalVertex"].clone(),
        )?;
        if id >= s.cloud.len() || (id < p.levels[0][0]) != (i == 1) {
            return Err("wrong opposite mesh".into());
        }
        let w = measure::opposite(&s.cloud[id..=id], id, &triangles)?;
        Ok(Report {
            exposed_lower: Exposed {
                group,
                millimetres: mm,
            },
            complete_upper_millimetres: bounds.iter().map(|x| x.1).max().ok_or("no supports")?,
            piece_upper_millimetres: Pieces(bounds),
            opposite_mesh_witness: Opposite {
                source_vertex: id,
                nearest_faces: serde_json::from_value(w["exactNearestFaces"].clone())?,
                strict_lower_millimetres: serde_json::from_value(
                    w["strictLowerMillimetres"].clone(),
                )?,
            },
        })
    };
    Ok(serde_json::to_string_pretty(&Levels {
        detailed: measure(0)?,
        native: measure(1)?,
    })?)
}
