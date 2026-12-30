//! Reconstruct the original source selections before checking the calibrated
//! mesh. For the recessed wells, rounding after scaling can move a plane.
mod apertures;
mod retained;
use super::super::contacts::{Route, closed, distance};
use super::Levels;
use super::{Face, Hull, Model, Pieces, Profile, Result, Vertex, checked, read};
use crate::{
    Point, Z, contact, inputs,
    mesh::{cross, dot, sub},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type Pair = [usize; 2];
type IndexMap = BTreeMap<usize, Vec<usize>>;
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Shield,
    Split,
    Plain,
    Capsule,
    Shikra,
    Fixed,
    Recessed,
    Arc,
    Hoop,
    Exact,
    Bay,
    Glazing,
    Collar,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    kind: Kind,
    fixed: usize,
    wells: usize,
    lofts: usize,
    archive: String,
    routes: BTreeSet<String>,
    overlaps: BTreeSet<Pair>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    vertices: Vec<Vertex>,
    faces: Vec<Face>,
    face_materials: Vec<usize>,
    face_textures: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Archive {
    native_design: Source,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    native_candidate: Source,
    collars: Option<Collars>,
    #[serde(default)]
    selected_source_vertex_indices: IndexMap,
    #[serde(default)]
    recessed_well_selections: IndexMap,
    #[serde(default)]
    arc_source_vertex_indices: IndexMap,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recipe {
    changed_original_part_indices: BTreeSet<usize>,
}
#[derive(Deserialize)]
struct Provenance {
    sampling: Recipe,
}

#[derive(PartialEq)]
struct Section<'a> {
    points: &'a [Vertex],
    faces: Vec<Face>,
    materials: &'a [usize],
    textures: &'a [Value],
}
impl Source {
    fn section(&self, p: &super::Part, euler: usize) -> Result<Section<'_>> {
        let v = p.vertex_start
            ..p.vertex_start
                .checked_add(p.vertex_count)
                .ok_or("part size")?;
        let f = p.face_start..p.face_start.checked_add(p.face_count).ok_or("face count")?;
        let raw = self.faces.get(f.clone()).ok_or("faces outside model")?;
        if raw.iter().flatten().any(|i| !v.contains(i)) {
            return Err("triangle crosses creator boundary".into());
        }
        let faces: Vec<_> = raw.iter().map(|row| row.map(|i| i - v.start)).collect();
        closed(&faces, p.vertex_count, euler)?;
        Ok(Section {
            points: self.vertices.get(v).ok_or("points outside model")?,
            faces,
            materials: self
                .face_materials
                .get(f.clone())
                .ok_or("missing materials")?,
            textures: self.face_textures.get(f).ok_or("missing textures")?,
        })
    }
}
fn extended(points: &[Point], faces: &[Face], ids: &[usize]) -> Result<()> {
    let rim = BTreeSet::from([[0, 1], [1, 2], [2, 3], [0, 3]]);
    if !matches!(ids, [0, 1, 2, 3, 8..=11, 8..=11, 4..=7])
        || faces.len() != 10
        || faces[..4].iter().any(|t| t[2] != 6)
        || faces[..4]
            .iter()
            .map(|[a, b, _]| {
                let mut e = [*a, *b];
                e.sort();
                e
            })
            .collect::<BTreeSet<_>>()
            != rim
    {
        return Err("changed four-corner opening".into());
    }
    let side = |[a, b, c]: Face, i: usize| {
        let r = |j: usize| sub(&points[j], &points[a]);
        dot(&cross(&r(b), &r(c)), &r(i))
    };
    if faces[4..].iter().any(|&f| side(f, 6) >= Z::from(0))
        || [4, 5]
            .into_iter()
            .any(|i| side([0, 1, 2], i) * side([0, 1, 2], 6) <= Z::from(0))
    {
        return Err("recess leaves opening or backing".into());
    }
    Ok(())
}
fn recess(id: &str, old: &Section<'_>, new: &Section<'_>, ids: &[usize]) -> Result<()> {
    let (pts, _) = inputs::dyadic(new.points.to_vec(), 1., 0)?;
    let rim = match ids {
        [0..=3, 0..=3, 0..=3, 8..=11, 4..=7] if new.faces.len() == 6 => {
            if !contact::tetra(pts.try_into().map_err(|_| "wrong well size")?) {
                return Err("recess outside backing tetrahedron".into());
            }
            3
        }
        [..] if id == "sh150" && ids.len() == 7 => {
            extended(&pts, &new.faces, ids)?;
            4
        }
        _ => return Err("invalid source well".into()),
    };
    if new
        .materials
        .iter()
        .enumerate()
        .any(|(i, m)| Some(m) != old.materials.get(if i < rim { 16 } else { 0 }))
    {
        return Err("recess material changed".into());
    }
    Ok(())
}
fn selection(old: &Section<'_>, new: &Section<'_>, ids: &[usize]) -> Result<()> {
    if ids.is_empty()
        || ids.len() != new.points.len()
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
        || ids
            .iter()
            .zip(new.points)
            .any(|(&i, p)| old.points.get(i) != Some(p))
    {
        return Err("changed or repeated source vertices".into());
    }
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts {
    unchanged_native_parts: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    unchanged_native_wells: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recessed_native_wells: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retained_arcs: Option<usize>,
    #[serde(flatten)]
    collars: Option<CollarCounts>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Collars {
    major_indices: Vec<usize>,
    minor_indices: Vec<usize>,
}
#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum CollarCounts {
    Pair {
        closed_collars: usize,
        candidate_collar_faces: [usize; 2],
    },
    Loop {
        closed_loop_genus: usize,
        candidate_loop_faces: usize,
    },
}
struct Sampling {
    parts: Vec<usize>,
    indices: Vec<usize>,
    faces: usize,
}
impl Sampling {
    fn read(id: &str, c: &Candidate, detail: &Model) -> Result<Self> {
        let (name, parts, step, minor, faces) = if id == "sh098" {
            (
                "radial structural collar",
                vec![24, 25],
                3,
                vec![0, 3, 5],
                48,
            )
        } else {
            ("closed shuttle loop", vec![0], 1, vec![0, 2, 4, 6], 192)
        };
        let collars = c.collars.as_ref().ok_or("missing collar sampling")?;
        let major = (0..24).step_by(step).collect::<Vec<_>>();
        if collars.major_indices != major || collars.minor_indices != minor {
            return Err("changed collar sampling".into());
        }
        let mut found = 0;
        for part in detail.parts.iter().filter(|p| p.name == name) {
            let f = detail
                .faces
                .get(part.face_start..part.face_start + part.face_count)
                .ok_or("missing detailed collar")?;
            if f.len() != 1152 {
                return Err("wrong detailed collar size".into());
            }
            closed(f, part.vertex_count, 0)?;
            found += 1;
        }
        if found != parts.len() {
            return Err("wrong detailed collar count".into());
        }
        let indices = major
            .into_iter()
            .flat_map(|m| minor.iter().map(move |n| m * 8 + n))
            .collect();
        Ok(Self {
            parts,
            indices,
            faces,
        })
    }
    fn counts(self) -> CollarCounts {
        if self.parts.len() == 2 {
            CollarCounts::Pair {
                closed_collars: 2,
                candidate_collar_faces: [self.faces; 2],
            }
        } else {
            CollarCounts::Loop {
                closed_loop_genus: 1,
                candidate_loop_faces: self.faces,
            }
        }
    }
}
fn parts(id: &str, dir: &Path, h: &Hull, r: &Rules, p: &Profile) -> Result<Counts> {
    let assets = Path::new("assets/fleet").join(id);
    let archive: Archive =
        serde_json::from_slice(&checked(assets.join("native-export.json"), &r.archive)?)?;
    let c: Candidate = serde_json::from_slice(&checked(
        assets.join("GENERATED-COLLISION.json"),
        &p.candidate,
    )?)?;
    let recipe = if r.kind == Kind::Hoop {
        Some(
            serde_json::from_slice::<Provenance>(&fs::read(
                dir.join("ARCHIVED-RECIPE-PROVENANCE.json"),
            )?)?
            .sampling,
        )
    } else {
        None
    };
    let [detail, a, b] = &h.meshes;
    let collars = (r.kind == Kind::Collar)
        .then(|| Sampling::read(id, &c, detail))
        .transpose()?;
    if a.parts.len() != b.parts.len()
        || a.faces != archive.native_design.faces
        || b.faces != c.native_candidate.faces
    {
        return Err("candidate faces or part count changed".into());
    }
    let (mut fixed, mut wells, mut arcs, mut lofts) = (0, 0, 0, 0);
    for (i, (old, new)) in a.parts.iter().zip(&b.parts).enumerate() {
        if old.index != i
            || new.index != i
            || old.name != new.name
            || (recipe.is_none() && old.creator_method != new.creator_method)
        {
            return Err("creator part order changed".into());
        }
        let arc = c.arc_source_vertex_indices.get(&i);
        let collar = collars.as_ref().filter(|s| s.parts.contains(&i));
        let euler = if collar.is_some()
            || (recipe.is_some() && i < 2)
            || (arc.is_some() && old.face_count == 2 * old.vertex_count)
        {
            0
        } else {
            2
        };
        let before = archive.native_design.section(old, euler)?;
        let after = c.native_candidate.section(new, euler)?;
        let set = |m: &[usize]| m.iter().copied().collect::<BTreeSet<_>>();
        let materials = set(before.materials);
        if materials != set(after.materials) {
            return Err("candidate materials changed".into());
        }
        if let Some(s) = collar {
            if before.faces.len() != 384 || after.faces.len() != s.faces {
                return Err("wrong native collar size".into());
            }
            selection(&before, &after, &s.indices)?;
            continue;
        }
        let method = old
            .creator_method
            .as_deref()
            .ok_or("missing creator method")?;
        if let Some(recipe) = &recipe {
            if new.original_material_indices.as_ref() != Some(&materials)
                || (before != after) != recipe.changed_original_part_indices.contains(&i)
            {
                return Err("archived sampling changed".into());
            }
            fixed += usize::from(before == after);
            wells += usize::from(method == "Mesh.well");
            continue;
        }
        let well = c.recessed_well_selections.get(&i);
        let loft = c.selected_source_vertex_indices.get(&i);
        if (id == "sh127" && (method == "Mesh.well") != well.is_some())
            || (r.kind == Kind::Fixed && (method == "Hull.loft / Hull.solid") != loft.is_some())
            || (id == "sh150"
                && old.name == "box_detail structural envelope"
                && (well.is_some() || loft.is_some()))
        {
            return Err("wrong part selection method".into());
        }
        match (arc, well, loft) {
            (Some(ids), None, None) if r.kind == Kind::Arc => {
                selection(&before, &after, ids)?;
                arcs += 1;
            }
            (None, Some(ids), None) if r.kind != Kind::Fixed => {
                selection(&before, &after, ids)?;
                recess(id, &before, &after, ids)?;
                wells += 1;
            }
            (None, None, Some(ids)) if ids.is_sorted() => {
                selection(&before, &after, ids)?;
                lofts += 1;
            }
            (None, None, None) if before == after => {
                fixed += 1;
                wells += usize::from(r.kind == Kind::Fixed && method == "Mesh.well");
            }
            _ => return Err(format!("changed selection or fixed part {i}").into()),
        }
    }
    let unchanged = matches!(r.kind, Kind::Fixed | Kind::Hoop);
    if (fixed, wells, lofts) != (r.fixed, r.wells, r.lofts)
        || (recipe.is_none()
            && (lofts != c.selected_source_vertex_indices.len()
                || arcs != c.arc_source_vertex_indices.len()
                || (!unchanged && wells != c.recessed_well_selections.len())))
    {
        return Err("wrong part inventory".into());
    }
    Ok(Counts {
        unchanged_native_parts: fixed,
        unchanged_native_wells: unchanged.then_some(wells),
        recessed_native_wells: (!unchanged && collars.is_none()).then_some(wells),
        collars: collars.map(Sampling::counts),
        retained_arcs: (r.kind == Kind::Arc).then_some(arcs),
    })
}
#[derive(Deserialize)]
struct Bond {
    parts: Pair,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Survey {
    missing_measured_overlaps: Vec<Value>,
    additional_measured_overlaps: Vec<Value>,
    candidate_topology: Topology,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Topology {
    interior_overlaps: Vec<Bond>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Witness {
    #[serde(skip)]
    second: Option<Vertex>,
    parts: Pair,
    point_metres: Vertex,
    hit_counts_above_below: [Pair; 2],
    candidate_hit_counts_above_below: [Pair; 2],
}
fn verify_hit(
    model: &Model,
    points: &[Point],
    w: &Witness,
    q: &Point,
    expected: [Pair; 2],
) -> Result<()> {
    for (i, hits) in w.parts.into_iter().zip(expected) {
        let p = model.parts.get(i).ok_or("missing contact part")?;
        let faces = model
            .faces
            .get(p.face_start..p.face_start + p.face_count)
            .ok_or("missing contact faces")?;
        let triangles = faces
            .iter()
            .map(|f| f.map(|v| points[v].clone()))
            .collect::<Vec<_>>();
        if hits.iter().any(|n| n % 2 == 0) || contact::inside(q, &triangles)? != hits {
            return Err("contact parity or counts changed".into());
        }
    }
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    clearance_millimetres: Pieces<i64>,
    original_overlaps: BTreeSet<Pair>,
    #[serde(flatten)]
    counts: Details,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Details {
    Shield {
        closed_loop_euler_characteristic: Levels<usize>,
        independent_aperture_millimetres: Levels<Pieces<i64>>,
    },
    Split {
        open_arc_euler_characteristic: Levels<usize>,
        independent_aperture_millimetres: Levels<Pieces<i64>>,
    },
    Capsule {
        native_cargo_capsule_vertical_separation_millimetres: i64,
    },
    Shikra {
        unchanged_native_parts: usize,
        casing_recess_longitudinal_gap_millimetres: i64,
    },
    Counts(Counts),
    Exact {},
    Bay {
        unchanged_native_parts: usize,
        cargo_bay_body_lateral_separation_millimetres: i64,
    },
    Glazing {
        unchanged_native_parts: usize,
        archived_proposal_glazing_gap_millimetres: i64,
    },
}
pub(in super::super) fn verify(id: &str) -> Result<String> {
    let profiles: BTreeMap<String, Profile> =
        serde_json::from_str(include_str!("../candidate.json"))?;
    let rules: BTreeMap<String, Rules> = serde_json::from_str(include_str!("joins.json"))?;
    let r = rules.get(id).ok_or("unsupported contact hull")?;
    let p = profiles.get(id).ok_or("missing candidate profile")?;
    let h = read(id, p)?;
    let dir = Path::new("integration").join(&p.dir);
    let counts = match r.kind {
        Kind::Bay | Kind::Glazing => retained::inspect(id, &dir, &h, r, p)?,
        Kind::Shield | Kind::Split => apertures::audit(&dir, &h, id)?,
        Kind::Shikra => retained::shikra(id, &h, p, r)?,
        Kind::Capsule => retained::capsule(&h, &dir)?,
        Kind::Plain | Kind::Exact => Details::Exact {},
        _ => Details::Counts(parts(id, &dir, &h, r, p)?),
    };
    let routes: Vec<Route> =
        serde_json::from_slice(&fs::read(dir.join("CONTACT-CANDIDATE.json"))?)?;
    let (bonds, independent) = if matches!(
        r.kind,
        Kind::Bay | Kind::Exact | Kind::Plain | Kind::Capsule | Kind::Shield | Kind::Split
    ) {
        retained::load(&h, &dir, p, r)?
    } else {
        let bonds: Vec<Witness> =
            serde_json::from_slice(&fs::read(dir.join("RETAINED-OVERLAPS.json"))?)?;
        let survey: Survey =
            serde_json::from_slice(&fs::read(dir.join("CANDIDATE-TOPOLOGY-SURVEY.json"))?)?;
        if !survey.missing_measured_overlaps.is_empty()
            || !survey.additional_measured_overlaps.is_empty()
            || survey
                .candidate_topology
                .interior_overlaps
                .iter()
                .map(|b| b.parts)
                .collect::<BTreeSet<_>>()
                != r.overlaps
        {
            return Err("changed candidate survey".into());
        }
        (bonds, BTreeMap::new())
    };
    let vertices = h.meshes.iter().flat_map(|m| m.vertices.iter().copied());
    let sweeps = routes
        .iter()
        .flat_map(|r| r.triangle.into_iter().chain([r.travel]));
    let (points, scale) = inputs::dyadic(
        vertices
            .chain(sweeps)
            .chain(
                bonds
                    .iter()
                    .flat_map(|w| [w.point_metres, w.second.unwrap_or(w.point_metres)]),
            )
            .collect(),
        1.,
        0,
    )?;
    let [d, a, b] = &h.meshes;
    let archive = &points[d.vertices.len()..];
    let candidate = &archive[a.vertices.len()..];
    let mut original_overlaps = BTreeSet::new();
    for (w, q) in bonds
        .iter()
        .zip(points[points.len() - 2 * bonds.len()..].as_chunks::<2>().0)
    {
        verify_hit(a, archive, w, &q[0], w.hit_counts_above_below)?;
        verify_hit(b, candidate, w, &q[1], w.candidate_hit_counts_above_below)?;
        if !original_overlaps.insert(w.parts) {
            return Err("duplicate overlap".into());
        }
    }
    if original_overlaps != r.overlaps {
        return Err("wrong original overlaps".into());
    }
    if routes.len() != r.routes.len()
        || routes
            .iter()
            .map(|r| r.name.clone())
            .collect::<BTreeSet<_>>()
            != r.routes
    {
        return Err("missing or duplicate route".into());
    }
    let mut gaps = Vec::new();
    for route in routes {
        let gap = distance(&h.groups, &points, &scale, &route)?;
        gaps.push((route.name, gap));
    }
    for proof in independent.values() {
        if proof.len() != gaps.len()
            || gaps.iter().any(|(name, gap)| {
                proof.get(name).is_none_or(|measured| {
                    *measured <= 100
                        || matches!(r.kind, Kind::Bay | Kind::Capsule | Kind::Plain)
                            && measured < gap
                })
            })
        {
            return Err("invalid independent route measurements".into());
        }
    }
    Ok(serde_json::to_string(&Report {
        clearance_millimetres: Pieces(gaps),
        original_overlaps,
        counts,
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chosen_vertices_must_be_distinct_ordered_and_original() {
        let original = [
            [0., 0., 0.],
            [0., 1., 0.],
            [1., 1., 0.],
            [0., 0., 1.],
            [0.2, 0.5, 0.1],
        ];
        let points = Section {
            points: &original,
            faces: vec![],
            materials: &[],
            textures: &[],
        };
        assert!(selection(&points, &points, &[0, 1, 2, 3, 4]).is_ok());
        for order in [
            &[0, 0, 2, 3, 4][..],
            &[0, 1, 3, 2, 4],
            &[0, 1, 2, 3, 5],
            &[0, 1, 2, 3],
        ] {
            assert!(selection(&points, &points, order).is_err());
        }
    }
    #[test]
    fn rim_material_and_inside_point_are_both_required() {
        let materials = [2; 17];
        let mut old = Section {
            points: &[],
            faces: vec![],
            materials: &materials,
            textures: &[],
        };
        let mut part = Section {
            points: &[
                [0., 0., 0.],
                [0., 1., 0.],
                [1., 1., 0.],
                [0., 0., 1.],
                [0.2, 0.5, 0.1],
            ],
            faces: vec![[0, 1, 2]; 6],
            materials: &[2; 6],
            textures: &[],
        };
        let ids = [0, 1, 2, 8, 6];
        assert!(recess("sh168", &old, &part, &ids).is_ok());
        old.materials = &[1; 17];
        assert!(recess("sh168", &old, &part, &ids).is_err());
        old.materials = &materials;
        part.points = &[
            [0., 0., 0.],
            [0., 1., 0.],
            [1., 1., 0.],
            [0., 0., 1.],
            [0.2, 0.5, 0.],
        ];
        assert!(recess("sh168", &old, &part, &ids).is_err());
    }
}
