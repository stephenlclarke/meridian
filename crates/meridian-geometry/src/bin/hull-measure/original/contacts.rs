//! Verify original joint witnesses and separating axes against the exact dyadic streams.
//! Connected components are assigned in vertex order. Coordinates are never welded.
mod collars;
mod split;
pub(super) use split::condor;
mod decks;
mod flush;
mod flush_fittings;
mod galleries;
use super::{Face, Hull, Result, Vertex};
use crate::{Point, Triangle, Z, contact, inputs};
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
    order: Option<[Vec<String>; 2]>,
    drive: Option<Drive>,
    folder: String,
    levels: [[usize; 2]; 2],
    routes: usize,
    joints: Option<usize>,
    required: Option<BTreeSet<String>>,
    names: Option<Vec<String>>,
    components: Option<[usize; 2]>,
    native: Option<Vec<usize>>,
    expected: Option<[Option<BTreeSet<[usize; 2]>>; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Route {
    pub(super) name: String,
    pub(super) triangle: [Vertex; 3],
    pub(super) travel: Vertex,
    axes: Vec<[i64; 3]>,
    clearance_millimetres: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Joint {
    name: String,
    point_metres: Vertex,
    original_faces: BTreeMap<String, BTreeMap<String, Support>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Support {
    face_range: [usize; 2],
    hit_counts_above_below: [usize; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Overlap {
    parts: [usize; 2],
    point_metres: Vertex,
    hit_counts_above_below: [[usize; 2]; 2],
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inventory {
    component_count: usize,
    surface_triangles: usize,
    interior_overlaps: Vec<Overlap>,
}

struct Mesh<'a> {
    hull: &'a Hull,
    points: Vec<Point>,
    scale: Z,
}

fn exact(x: Vertex) -> Result<contact::Point> {
    let [a, b, c] = x.map(|v| crate::Q::from_float(v).ok_or("invalid witness"));
    Ok([a?, b?, c?])
}

impl<'a> Mesh<'a> {
    fn new(hull: &'a Hull, witnesses: impl Iterator<Item = Vertex>) -> Result<Self> {
        let vertices = hull.vertices.iter().copied().chain(witnesses).collect();
        let (points, scale) = inputs::dyadic(vertices, 1., 0)?;
        Ok(Self {
            hull,
            points,
            scale,
        })
    }

    fn triangle(&self, face: Face) -> Triangle {
        face.map(|v| self.points[v].clone())
    }

    fn distance(&self, r: &Route) -> Result<i64> {
        distance(&self.hull.groups, &self.points, &self.scale, r)
    }

    fn support(&self, point: &Point, faces: &[Face], name: &str, s: &Support) -> Result<()> {
        let [start, end] = s.face_range;
        let range = faces.get(start..end).ok_or("joint range leaves mesh")?;
        let (_, ids) = self
            .hull
            .groups
            .iter()
            .find(|(group, _)| group == name)
            .ok_or("unknown joint group")?;
        if range.is_empty()
            || range
                .iter()
                .flatten()
                .any(|v| ids.binary_search(v).is_err())
        {
            return Err("joint faces leave original solid".into());
        }
        let triangles = range
            .iter()
            .map(|&face| self.triangle(face))
            .collect::<Vec<_>>();
        if contact::inside(point, &triangles)? != s.hit_counts_above_below {
            return Err("changed joint parity".into());
        }
        Ok(())
    }

    fn check_joint(&self, joint: &Joint) -> Result<()> {
        let levels = &joint.original_faces;
        let d = levels.get("detailed").ok_or("missing detail")?;
        let n = levels.get("native").ok_or("missing native")?;
        if levels.len() != 2 || d.len() != 2 || !d.keys().eq(n.keys()) {
            return Err("joint must bind the same two solids at both levels".into());
        }
        let point = contact::integer(&exact(joint.point_metres)?, &self.scale);
        for (parts, faces) in [(d, &self.hull.faces.detailed), (n, &self.hull.faces.native)] {
            for (name, s) in parts {
                self.support(&point, faces, name, s)?;
            }
        }
        Ok(())
    }
}

fn root(parents: &[usize], mut n: usize) -> usize {
    while parents[n] != n {
        n = parents[n];
    }
    n
}

pub(super) fn distance(
    groups: &[(String, Vec<usize>)],
    points: &[Point],
    scale: &Z,
    r: &Route,
) -> Result<i64> {
    if r.axes.len() != groups.len() {
        return Err("wrong separating axis count".into());
    }
    let axes = r.axes.iter().map(|a| a.map(Z::from));
    let mut sweep = Vec::with_capacity(6);
    let travel = contact::integer(&exact(r.travel)?, scale);
    for point in r.triangle {
        let v = contact::integer(&exact(point)?, scale);
        sweep.push(crate::mesh::sub(&v, &travel));
        sweep.push(v);
    }
    let mut shortest = i64::MAX;
    for ((_, ids), axis) in groups.iter().zip(axes) {
        let piece = ids.iter().map(|&i| points[i].clone()).collect::<Vec<_>>();
        let gap = contact::clearance(&piece, &sweep, &axis, scale)?;
        shortest = shortest.min(gap.to_i64().ok_or("invalid clearance")?);
    }
    if shortest <= 100 || shortest != r.clearance_millimetres {
        return Err(format!("changed sweep {}", r.name).into());
    }
    Ok(shortest)
}

pub(super) fn closed(faces: &[Face], vertices: usize, euler: usize) -> Result<()> {
    let mut edges = BTreeSet::new();
    for &[a, b, c] in faces {
        for edge in [(a, b), (b, c), (c, a)] {
            if !edges.insert(edge) {
                return Err("duplicate directed edge".into());
            }
        }
    }
    if vertices + faces.len() != euler + edges.len() / 2
        || edges.iter().any(|&(x, y)| !edges.contains(&(y, x)))
    {
        return Err("wrong closure or Euler characteristic".into());
    }
    Ok(())
}

fn components(range: std::ops::Range<usize>, faces: &[Face]) -> Result<Vec<Vec<Face>>> {
    solids(range, faces, &[])
}
fn solids(
    range: std::ops::Range<usize>,
    faces: &[Face],
    rings: &[usize],
) -> Result<Vec<Vec<Face>>> {
    let mut parents: Vec<_> = (0..range.end).collect();
    for &[a, b, c] in faces {
        let (p, q, r) = (root(&parents, a), root(&parents, b), root(&parents, c));
        parents[q] = p;
        parents[r] = p;
    }
    let mut groups = BTreeMap::new();
    let mut counts = Vec::new();
    for i in range {
        let slot = groups.entry(root(&parents, i)).or_insert_with(|| {
            counts.push(0);
            counts.len() - 1
        });
        counts[*slot] += 1;
    }
    let mut pieces = vec![Vec::new(); counts.len()];
    for face in faces {
        pieces[groups[&root(&parents, face[0])]].push(*face);
    }
    for (i, (piece, count)) in pieces.iter().zip(counts).enumerate() {
        closed(piece, count, if rings.contains(&i) { 0 } else { 2 })?;
    }
    Ok(pieces)
}

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
enum Drive {
    Boom,
    Nacelle,
}
impl Drive {
    fn gap(self) -> i64 {
        match self {
            Self::Boom => 2,
            Self::Nacelle => 1,
        }
    }
    fn check(self, mesh: &Mesh, pieces: &[Vec<Face>], native: bool) -> Result<()> {
        let z = |id: usize| pieces[id].iter().flatten().map(|&i| &mesh.points[i][2]);
        for side in [2, if native { 4 } else { 6 }] {
            if side + 1 >= pieces.len() {
                return Err("missing drive".into());
            }
            let separation = z(side).min().ok_or("missing assembly")?
                - z(side + 1).max().ok_or("missing motor")?;
            if separation != &mesh.scale * self.gap() {
                return Err("changed original drive separation".into());
            }
        }
        Ok(())
    }
}

type Pairs = BTreeSet<[usize; 2]>;
fn check_level(
    mesh: &Mesh,
    range: std::ops::Range<usize>,
    faces: &[Face],
    inventory: &Inventory,
    count: usize,
    drive: Option<Drive>,
    rings: &[usize],
) -> Result<Pairs> {
    let native = range.start != 0;
    let pieces = solids(range, faces, rings)?;
    if let Some(d) = drive {
        d.check(mesh, &pieces, native)?;
    }
    if pieces.len() != count
        || count != inventory.component_count
        || faces.len() != inventory.surface_triangles
    {
        return Err("changed source inventory".into());
    }
    let mut pairs = Pairs::new();
    for row in &inventory.interior_overlaps {
        let witness = contact::integer(&exact(row.point_metres)?, &mesh.scale);
        for (slot, counts) in row.parts.into_iter().zip(row.hit_counts_above_below) {
            let tris = pieces
                .get(slot)
                .ok_or("invalid overlap pair")?
                .iter()
                .map(|&f| mesh.triangle(f))
                .collect::<Vec<_>>();
            if contact::inside(&witness, &tris)? != counts {
                return Err("changed overlap".into());
            }
        }
        if !pairs.insert(row.parts) {
            return Err("duplicate overlap".into());
        }
    }
    Ok(pairs)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PairsByLevel {
    design: Pairs,
    native_design: Pairs,
}
#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Proof {
    Decks {
        source_overlap_pairs: PairsByLevel,
        structural_separations_millimetres: super::Pieces<i64>,
    },
    Galleries {
        source_overlap_pairs: PairsByLevel,
        source_separations_millimetres: super::Pieces<super::Pieces<i64>>,
        native_drive_cap_lateral_gaps_millimetres: super::Pieces<i64>,
    },
    Frame {
        roll_frame_euler_characteristic: super::Pair<usize>,
        pressure_hull_centre_parity: super::Pair<[usize; 2]>,
        original_overlaps: super::Pair<Vec<String>>,
    },
    Overlaps {
        source_overlap_pairs: PairsByLevel,
        shared_overlap_count: usize,
        detailed_only_overlap_count: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        boom_to_drive_separation_millimetres: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        nacelle_to_drive_separation_millimetres: Option<i64>,
        #[serde(flatten)]
        bores: Option<collars::Bores>,
    },
    Joints {
        source_joint_names: Vec<String>,
        #[serde(flatten)]
        flush: flush::Contacts,
    },
}

fn overlaps(mesh: &Mesh, p: &Profile, records: &BTreeMap<String, Inventory>) -> Result<Proof> {
    let [nd, nn] = p.components.ok_or("missing component counts")?;
    let h = mesh.hull;
    let rings: &[usize] = match p.folder.as_str() {
        "sh130-marmot-prospector" => &[4, 7, 10],
        "sh147-hawk" => &[1],
        _ => &[],
    };
    let d = check_level(
        mesh,
        0..h.split,
        &h.faces.detailed,
        records.get("design").ok_or("missing design")?,
        nd,
        p.drive,
        rings,
    )?;
    let n = check_level(
        mesh,
        h.split..h.vertices.len(),
        &h.faces.native,
        records.get("nativeDesign").ok_or("missing native design")?,
        nn,
        p.drive,
        rings,
    )?;
    if matches!(p.folder.as_str(), "sh099-ox" | "sh100-ox-mk-ii") {
        return decks::ox(mesh, p, d, n);
    }
    if p.folder == "sh093-giraffe-liner" {
        return galleries::verify(mesh, &Path::new("integration").join(&p.folder), d, n);
    }
    let [detail, native] = p.expected.as_ref().ok_or("missing original pair profile")?;
    if detail.as_ref().map_or(d.len() != 39, |v| v != &d) || native.as_ref() != Some(&n) {
        return Err("changed original overlap sets".into());
    }
    let shared = if let Some(indices) = &p.native {
        let mut shared = Pairs::new();
        for [x, y] in &n {
            let map = |i: usize| indices.get(i).copied().ok_or("invalid component index");
            shared.insert([map(*x)?, map(*y)?]);
        }
        if !shared.is_subset(&d) {
            return Err("missing shared overlap".into());
        }
        shared.len()
    } else {
        n.intersection(&d).count()
    };
    Ok(Proof::Overlaps {
        bores: if rings.is_empty() {
            None
        } else {
            Some(collars::bores(mesh, rings)?)
        },
        shared_overlap_count: shared,
        boom_to_drive_separation_millimetres: p
            .drive
            .filter(|d| matches!(d, Drive::Boom))
            .map(|d| d.gap() * 1000),
        nacelle_to_drive_separation_millimetres: p
            .drive
            .filter(|d| matches!(d, Drive::Nacelle))
            .map(|d| d.gap() * 1000),
        detailed_only_overlap_count: d.len() - shared,
        source_overlap_pairs: PairsByLevel {
            design: d,
            native_design: n,
        },
    })
}

#[derive(Serialize)]
struct Report {
    #[serde(rename = "clearanceMillimetres")]
    clearances: super::Pieces<i64>,
    #[serde(flatten)]
    proof: Proof,
}

pub(super) fn verify(id: &str) -> Result<String> {
    let profiles: BTreeMap<String, Profile> = serde_json::from_str(include_str!("contacts.json"))?;
    let Some(profile) = profiles.get(id) else {
        return super::candidate::verify(id);
    };
    let h = Hull::read(id)?;
    let actual = [
        [h.split, h.faces.detailed.len()],
        [h.vertices.len() - h.split, h.faces.native.len()],
    ];
    if actual != profile.levels {
        return Err("changed mesh counts".into());
    }
    let dir = Path::new("integration").join(&profile.folder);
    let routes: Vec<Route> =
        serde_json::from_slice(&fs::read(dir.join("CONTACT-CANDIDATE.json"))?)?;
    let names: BTreeSet<_> = routes.iter().map(|v| v.name.as_str()).collect();
    if routes.len() != profile.routes
        || names.len() != profile.routes
        || profile
            .names
            .as_ref()
            .is_some_and(|list| list.iter().map(String::as_str).collect::<BTreeSet<_>>() != names)
    {
        return Err("changed original routes".into());
    }
    let sweep = routes
        .iter()
        .flat_map(|r| r.triangle.into_iter().chain([r.travel]));
    let (mesh, proof) = if let Some(order) = &profile.order {
        collars::frame(&h, &dir, order, sweep)?
    } else if let Some(n) = profile.joints {
        let joints: Vec<Joint> =
            serde_json::from_slice(&fs::read(dir.join("ORIGINAL-JOINTS.json"))?)?;
        let mesh = Mesh::new(&h, sweep.chain(joints.iter().map(|j| j.point_metres)))?;
        let mut names = Vec::new();
        for joint in joints {
            mesh.check_joint(&joint)?;
            names.push(joint.name);
        }
        if names.len() != n || names.iter().collect::<BTreeSet<_>>().len() != n {
            return Err("unexpected original joints".into());
        }
        if profile
            .required
            .as_ref()
            .is_some_and(|expected| names.iter().cloned().collect::<BTreeSet<_>>() != *expected)
        {
            return Err("changed source joint names".into());
        }
        if matches!(id, "sh068" | "sh074" | "sh075" | "sh078") {
            return split::verify(id, &h, &dir, &routes, names);
        }
        let flush = flush::check(id, &mesh, &dir, &names)?;
        (
            mesh,
            Proof::Joints {
                flush,
                source_joint_names: names,
            },
        )
    } else {
        let records: BTreeMap<String, Inventory> =
            serde_json::from_slice(&fs::read(dir.join("ORIGINAL-OVERLAPS.json"))?)?;
        let pts = records
            .values()
            .flat_map(|r| r.interior_overlaps.iter().map(|v| v.point_metres));
        let mesh = Mesh::new(&h, sweep.chain(pts))?;
        let proof = overlaps(&mesh, profile, &records)?;
        (mesh, proof)
    };
    let mut clearances = Vec::new();
    for r in routes {
        let mm = mesh.distance(&r)?;
        clearances.push((r.name, mm));
    }
    Ok(serde_json::to_string(&Report {
        clearances: super::Pieces(clearances),
        proof,
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connected_components_preserve_indices_and_refuse_duplicate_or_missing_edges() -> Result<()> {
        let tetra = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        let mut two = tetra.to_vec();
        two.extend(tetra.map(|face| face.map(|i| i + 4)));
        let result = components(0..8, &two)?;
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], tetra);
        assert!(components(0..4, &tetra[..3]).is_err());
        two.push(tetra[0]);
        assert!(components(0..8, &two).is_err());
        Ok(())
    }
}
