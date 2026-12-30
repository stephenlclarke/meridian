//! Three-mesh qualification. The candidate and archive retain their own
//! creators, topology and face numbering, even for coincident triangles.
mod joins;
use super::{
    Face, Manifest, Names, Pieces, Result, Vertex, certify, checked, decode, inputs, upper,
};
use crate::{Index, Q, Z, directed};
pub(super) use joins::verify;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    dir: String,
    targets: [i64; 3],
    fidelity: bool,
    membership: String,
    width: usize,
    ownership: String,
    candidate: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Levels<T> {
    detailed: T,
    archived_native: T,
    candidate_native: T,
}
impl<T> From<[T; 3]> for Levels<T> {
    fn from([detailed, archived_native, candidate_native]: [T; 3]) -> Self {
        Self {
            detailed,
            archived_native,
            candidate_native,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    vertex_start: usize,
    vertex_count: usize,
    creator_method: Option<String>,
    original_material_indices: Option<BTreeSet<usize>>,
    #[serde(rename = "originalVertexIDs")]
    original_vertex_ids: Option<Vec<usize>>,
    index: usize,
    name: String,
    face_start: usize,
    face_count: usize,
}

#[derive(Deserialize)]
struct Owners {
    parts: Vec<Part>,
}
#[derive(Deserialize)]
struct Models {
    design: Owners,
    #[serde(rename = "nativeDesign")]
    archive: Owners,
}
#[derive(Deserialize)]
struct Ownership {
    models: Models,
}

struct Model {
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    parts: Vec<Part>,
}

type Owner<'a> = (usize, &'a str);
impl Model {
    fn owner(&self, face: usize) -> Result<Owner<'_>> {
        self.parts
            .iter()
            .find(|p| face >= p.face_start && face - p.face_start < p.face_count)
            .map(|p| (p.index, p.name.as_str()))
            .ok_or("missing face ownership".into())
    }
    fn grid(&self) -> Result<Index> {
        let points = self
            .vertices
            .iter()
            .copied()
            .map(inputs::grid)
            .collect::<crate::ResultOf<Vec<_>>>()?;
        Ok(Index::new(inputs::indexed(&points, self.faces.clone())?)?)
    }
    fn bound(&self, target: &Index) -> Result<i64> {
        upper(
            target,
            &self.vertices,
            &self.faces,
            1000,
            true,
            Some(&self.vertices),
        )
    }
}

struct Hull {
    meshes: [Model; 3],
    groups: Vec<(String, Vec<usize>)>,
}

fn split_models(
    vertices: Vec<Vertex>,
    faces: &[Face],
    counts: [[usize; 3]; 3],
    parts: [Owners; 3],
) -> Result<[Model; 3]> {
    let (mut v, mut f) = (0, 0);
    let mut result = Vec::new();
    for ([nv, nf, _], owners) in counts.into_iter().zip(parts) {
        let range = v..v + nv;
        let local = &faces[f..f + nf];
        if local.iter().flatten().any(|i| !range.contains(i)) {
            return Err("triangle crosses candidate levels".into());
        }
        result.push(Model {
            vertices: vertices[range].to_vec(),
            faces: local.iter().map(|face| face.map(|i| i - v)).collect(),
            parts: owners.parts,
        });
        v += nv;
        f += nf;
    }
    result
        .try_into()
        .map_err(|_| "expected three meshes".into())
}

fn read(id: &str, p: &Profile) -> Result<Hull> {
    let dir = Path::new("assets/fleet").join(id);
    let source: Manifest<Levels<[usize; 3]>> =
        serde_json::from_slice(&fs::read(dir.join("SOURCE-GEOMETRY.json"))?)?;
    let refs = &source.references;
    let counts = [refs.detailed, refs.archived_native, refs.candidate_native];
    let raw = source.load(&dir, "source.vertices")?;
    let header = raw.get(..20).ok_or("missing candidate vertex counts")?;
    let sizes = decode(&header[8..], 3, |b| u32::from_le_bytes(b) as usize)?;
    if source.id != id.to_ascii_uppercase()
        || header[..8] != *format!("M{}V1", source.id).as_bytes()
        || sizes != counts.map(|c| c[0])
        || counts.iter().flatten().any(|n| *n > 1_000_000)
    {
        return Err("wrong candidate mesh headers".into());
    }
    let nv = sizes.iter().sum::<usize>();
    let nf = counts.iter().map(|v| v[1]).sum::<usize>();
    let points = decode(&raw[20..], nv * 3, f64::from_le_bytes)?;
    if points.iter().any(|x| !x.is_finite()) {
        return Err("non-finite candidate vertex".into());
    }
    let faces = decode(&source.load(&dir, "source-triangles.bin")?, nf * 3, |b| {
        u32::from_le_bytes(b) as usize
    })?;
    let owners: Ownership = serde_json::from_slice(&checked(
        Path::new("integration")
            .join(&p.dir)
            .join("ORIGINAL-OWNERSHIP.json"),
        &p.ownership,
    )?)?;
    let candidate: Owners = serde_json::from_slice(&checked(
        dir.join("GENERATED-COLLISION.json"),
        &p.candidate,
    )?)?;
    let meshes = split_models(
        points.as_chunks::<3>().0.to_vec(),
        faces.as_chunks::<3>().0,
        counts,
        [owners.models.design, owners.models.archive, candidate],
    )?;
    let names: Names = serde_json::from_slice(&source.load(&dir, "PIECES.json")?)?;
    let members = source.load(&dir, &p.membership)?;
    if !(1..=2).contains(&p.width)
        || members.len() != nv * p.width
        || names.pieces.is_empty()
        || names.pieces.len() > 256
    {
        return Err("invalid membership width or count".into());
    }
    let groups = names
        .pieces
        .into_iter()
        .enumerate()
        .map(|(slot, name)| {
            let ids = members
                .chunks_exact(p.width)
                .enumerate()
                .filter_map(|(i, g)| g.contains(&(slot as u8)).then_some(i))
                .collect();
            (name, ids)
        })
        .collect();
    Ok(Hull { meshes, groups })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fit {
    nominal_padding_metres: f64,
    minimum_refinement_targets_millimetres: Levels<i64>,
    full_upper_millimetres: Levels<i64>,
    pieces: Pieces<Levels<i64>>,
}

impl Hull {
    fn fit(&self, p: &Profile) -> Result<Fit> {
        let mut fans: BTreeMap<String, Vec<Face>> = serde_json::from_slice(&fs::read(
            Path::new("integration")
                .join(&p.dir)
                .join("SUPPORT-FAN.json"),
        )?)?;
        let [d, a, c] = &self.meshes;
        let indices = [d.grid()?, a.grid()?, c.grid()?];
        let vertices = self
            .meshes
            .iter()
            .flat_map(|m| m.vertices.iter().copied())
            .collect::<Vec<_>>();
        let mut pieces = Vec::new();
        let mut max = [0; 3];
        for (name, ids) in &self.groups {
            let faces = fans.remove(name).ok_or("missing candidate fan")?;
            certify(&vertices, ids, &faces)?;
            let mut row = [0; 3];
            for (i, index) in indices.iter().enumerate() {
                row[i] = upper(index, &vertices, &faces, p.targets[i], true, None)?;
                max[i] = max[i].max(row[i]);
            }
            pieces.push((name.clone(), row.into()));
        }
        if !fans.is_empty() {
            return Err("unrecognised support fan".into());
        }
        Ok(Fit {
            nominal_padding_metres: 0.02,
            minimum_refinement_targets_millimetres: p.targets.into(),
            full_upper_millimetres: max.into(),
            pieces: Pieces(pieces),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fidelity {
    detailed_to_archived_native: i64,
    archived_native_to_detailed: i64,
    detailed_to_candidate_native: i64,
    candidate_native_to_detailed: i64,
    archived_native_to_candidate_native: i64,
    candidate_native_to_archived_native: i64,
}

fn fidelity([d, a, c]: &[Model; 3]) -> Result<String> {
    #[derive(Serialize)]
    struct Report {
        #[serde(rename = "continuousUpperMillimetres")]
        bounds: Fidelity,
    }
    let (di, ai, ci) = (d.grid()?, a.grid()?, c.grid()?);
    Ok(serde_json::to_string_pretty(&Report {
        bounds: Fidelity {
            detailed_to_archived_native: d.bound(&ai)?,
            archived_native_to_detailed: a.bound(&di)?,
            detailed_to_candidate_native: d.bound(&ci)?,
            candidate_native_to_detailed: c.bound(&di)?,
            archived_native_to_candidate_native: a.bound(&ci)?,
            candidate_native_to_archived_native: c.bound(&ai)?,
        },
    })?)
}
type Bounds = [[f64; 2]; 3];
fn bounds(pts: &[Vertex]) -> Bounds {
    std::array::from_fn(|axis| {
        pts.iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
                [lo.min(v[axis]), hi.max(v[axis])]
            })
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Maximum {
    lower_floor: u64,
    upper_ceiling: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Source<'a> {
    face: usize,
    part: Owner<'a>,
    point_metres: Vertex,
    exact_point_metres: [String; 3],
    squared_distance_metres: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Target<'a> {
    faces: Vec<usize>,
    parts: Vec<Owner<'a>>,
    one_triangle_box_metres: Bounds,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Direction<'a> {
    directed_maximum_millimetres: Maximum,
    source_witness: Source<'a>,
    nearest_target: Target<'a>,
    refined_patches: usize,
}

fn project(point: &crate::Point, scale: &Z) -> Result<Vertex> {
    let [a, b, c] = point.each_ref().map(|v| {
        Q::new(v.clone(), scale.clone())
            .to_f64()
            .ok_or("invalid witness coordinate")
    });
    Ok([a?, b?, c?])
}

fn direction<'a>(a: &'a Model, b: &'a Model) -> Result<Direction<'a>> {
    let vertices = a.vertices.iter().chain(&b.vertices).copied().collect();
    let (points, scale) = inputs::dyadic(vertices, 1., 12)?;
    let (first, last) = points.split_at(a.vertices.len());
    let source = inputs::indexed(first, a.faces.clone())?;
    let index = Index::new(inputs::indexed(last, b.faces.clone())?)?;
    let (w, cap, refined_patches) = directed::measure(&index, source, scale.clone())?;
    let (square, lower, upper) = inputs::limits(w.best, cap, &scale);
    let directed_maximum_millimetres = Maximum {
        lower_floor: lower.to_u64().ok_or("lower overflow")?,
        upper_ceiling: upper.to_u64().ok_or("upper overflow")?,
    };
    let source_witness = Source {
        face: w.face,
        part: a.owner(w.face)?,
        point_metres: project(&w.point, &scale)?,
        exact_point_metres: w.point.map(|v| Q::new(v, scale.clone()).to_string()),
        squared_distance_metres: square.to_string(),
    };
    let [x, y, z] = index.triangles[w.ties[0]]
        .each_ref()
        .map(|p| project(p, &scale));
    let nearest_target = Target {
        parts: w.ties.iter().map(|&f| b.owner(f)).collect::<Result<_>>()?,
        faces: w.ties,
        one_triangle_box_metres: bounds(&[x?, y?, z?]),
    };
    Ok(Direction {
        directed_maximum_millimetres,
        source_witness,
        nearest_target,
        refined_patches,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reference<'a> {
    detailed_to_archive: Direction<'a>,
    archive_to_detailed: Direction<'a>,
}

#[derive(Serialize)]
struct Extrema {
    detailed: Bounds,
    archive: Bounds,
    candidate: Bounds,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Comparison<'a> {
    archive_to_candidate: Direction<'a>,
    candidate_to_archive: Direction<'a>,
    detailed_to_candidate: Direction<'a>,
    candidate_to_detailed: Direction<'a>,
    axis_extrema_metres: Extrema,
}

fn loop_profile(meshes: &[Model; 3], shield: bool) -> Result<String> {
    let counts = if shield {
        [576, 192, 64]
    } else {
        [540, 184, 52]
    };
    let mut rings = vec![];
    let mut volumes = [0.; 3];
    for (i, m) in meshes.iter().enumerate() {
        let p = m.parts.first().ok_or("missing loop")?;
        if p.vertex_count != counts[i] || p.vertex_start != 0 || p.face_start != 0 {
            return Err("invalid loop inventory".into());
        }
        let ring = Model {
            vertices: m.vertices[..counts[i]].to_vec(),
            faces: m.faces[..p.face_count].to_vec(),
            parts: vec![],
        };
        super::contacts::closed(&ring.faces, counts[i], if shield { 0 } else { 2 })?;
        // Integrate x along the outward normals of the closed surface.
        let v = ring
            .faces
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|j| ring.vertices[j]);
                (a[0] + b[0] + c[0])
                    * ((b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]))
            })
            .sum::<f64>()
            / 6.;
        if !v.is_finite() || v <= 0. {
            return Err("invalid loop winding".into());
        }
        volumes[i] = format!("{v:.6}").parse::<f64>()?;
        rings.push(ring)
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ProfileResult {
        #[serde(skip_serializing_if = "Option::is_none")]
        closed_loop_volume_cubic_metres: Option<Levels<f64>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        open_arc_volume_cubic_metres: Option<Levels<f64>>,
        original_to_candidate_upper_millimetres: i64,
        candidate_to_original_upper_millimetres: i64,
    }
    Ok(serde_json::to_string_pretty(&ProfileResult {
        closed_loop_volume_cubic_metres: shield.then(|| volumes.into()),
        open_arc_volume_cubic_metres: (!shield).then(|| volumes.into()),
        original_to_candidate_upper_millimetres: rings[1].bound(&rings[2].grid()?)?,
        candidate_to_original_upper_millimetres: rings[2].bound(&rings[1].grid()?)?,
    })?)
}
pub(super) fn report(args: &[String]) -> Result<String> {
    let profiles: BTreeMap<String, Profile> = serde_json::from_str(include_str!("candidate.json"))?;
    let (id, flags) = args.split_first().ok_or("expected candidate hull")?;
    let profile = profiles.get(id).ok_or("unknown candidate profile")?;
    let hull = read(id, profile)?;
    let [d, a, c] = &hull.meshes;
    match flags {
        [] => Ok(serde_json::to_string_pretty(&hull.fit(profile)?)?),
        [mode] if mode == "--shield" && id == "sh086" => loop_profile(&hull.meshes, true),
        [mode] if mode == "--arc" && matches!(id.as_str(), "sh088" | "sh089") => {
            loop_profile(&hull.meshes, false)
        }
        [mode] if mode == "--fidelity" && profile.fidelity => fidelity(&hull.meshes),
        [mode] if mode == "--reference-directions" => {
            Ok(serde_json::to_string_pretty(&Reference {
                detailed_to_archive: direction(d, a)?,
                archive_to_detailed: direction(a, d)?,
            })?)
        }
        [mode] if mode == "--directions" => Ok(serde_json::to_string_pretty(&Comparison {
            archive_to_candidate: direction(a, c)?,
            candidate_to_archive: direction(c, a)?,
            detailed_to_candidate: direction(d, c)?,
            candidate_to_detailed: direction(c, d)?,
            axis_extrema_metres: Extrema {
                detailed: bounds(&d.vertices),
                archive: bounds(&a.vertices),
                candidate: bounds(&c.vertices),
            },
        })?),
        _ => Err("unsupported candidate measurement".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_candidate_binds_a_witness_and_refuses_empty_input() -> Result<()> {
        let profiles: BTreeMap<String, Profile> =
            serde_json::from_str(include_str!("candidate.json"))?;
        assert_eq!(profiles.len(), 41);
        let full = Model {
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            faces: vec![[0, 1, 2]],
            parts: vec![Part {
                vertex_start: 0,
                vertex_count: 3,
                creator_method: None,
                original_material_indices: None,
                original_vertex_ids: None,
                index: 0,
                name: "panel".into(),
                face_start: 0,
                face_count: 1,
            }],
        };
        let empty = Model {
            vertices: full.vertices.clone(),
            faces: vec![],
            parts: vec![],
        };
        for (id, p) in profiles {
            assert!(p.dir.starts_with(&format!("{id}-")));
            let result = direction(&full, &full)?;
            assert_eq!(result.source_witness.face, 0);
            assert_eq!(result.source_witness.part, (0, "panel"));
            assert_eq!(result.source_witness.squared_distance_metres, "0");
            assert_eq!(result.nearest_target.faces, [0]);
            assert_eq!(
                direction(&empty, &full)
                    .err()
                    .map(|e| e.to_string())
                    .as_deref(),
                Some("empty directed source")
            );
        }
        Ok(())
    }
}
