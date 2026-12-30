//! Independent Vulture Mk III comparisons. The 508-face design is a proposal.
//! It cannot replace the original archive for collision or shield coverage.
use super::*;
mod shield;
mod union;
const NV: usize = 5132;
const NF: usize = 8272;
const MANIFEST: &str = "5c98a65f9a7a21ed571ed58a6fe7900681fdbc0bfb23c04bcc2fa4ce274f8020";
const LEVELS: [&str; 3] = ["detailed", "archivedNative", "derivedNative"];
type Indices = [usize; 3];
#[derive(Deserialize)]
struct Topology {
    names: Vec<String>,
    original: Vec<Fan>,
    candidate: Vec<Fan>,
    exterior: Fan,
}
struct Body {
    points: Vec<V>,
    triangles: Vec<Indices>,
    ids: Vec<u8>,
}
impl Body {
    fn faces(&self) -> Vec<Face> {
        self.triangles
            .iter()
            .map(|t| t.map(|i| self.points[i]))
            .collect()
    }
    fn validate(&self) -> ResultOf<()> {
        if self.ids.len() != self.points.len()
            || self.triangles.iter().any(|t| {
                t.iter().any(|&i| i >= self.ids.len())
                    || t.iter().any(|&i| self.ids[i] != self.ids[t[0]])
            })
        {
            return Err("invalid local support assignment".into());
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    source_vertex_indices: Vec<usize>,
    triangles: Vec<Indices>,
    groups: Vec<u8>,
}
struct Survey {
    nominations: Nominations,
    bodies: [Body; 3],
    topology: Topology,
}
impl Survey {
    fn load(base: &Path) -> ResultOf<Self> {
        let bytes = fs::read(base.join("SOURCE-GEOMETRY.json"))?;
        check(&bytes, MANIFEST)?;
        let manifest: Value = serde_json::from_slice(&bytes)?;
        let read = |name: &str| -> ResultOf<Vec<u8>> {
            let b = fs::read(base.join(name))?;
            let pin = &manifest["provenance"]["derivedHashes"][name];
            if pin["bytes"] != b.len() {
                return Err("wrong stream length".into());
            }
            check(&b, pin["sha256"].as_str().ok_or("missing fit input")?)?;
            Ok(b)
        };
        let mut cloud = input::stream(&read("source.vertices")?, "MSH039V1", [NV, 1812])?;
        let mut triangles = input::triples(&read("source-triangles.bin")?, |x| {
            u32::from_le_bytes(x) as usize
        })?;
        let mut ids = read("source-piece-membership.bin")?;
        if ids.len() != cloud.len()
            || triangles.len() != NF + 3016
            || cloud.iter().flatten().any(|x| x.abs() >= 32.)
        {
            return Err("wrong SH039 domain".into());
        }
        let mut archived = Body {
            points: cloud.split_off(NV),
            triangles: triangles.split_off(NF),
            ids: ids.split_off(NV),
        };
        for i in archived.triangles.iter_mut().flatten() {
            *i = i.checked_sub(NV).ok_or("crossed detail boundary")?
        }
        let derived: Candidate = serde_json::from_slice(&read("DERIVED-NATIVE.json")?)?;
        let points = derived
            .source_vertex_indices
            .iter()
            .map(|&i| archived.points.get(i).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or("missing native vertex")?;
        let bodies = [
            Body {
                points: cloud,
                triangles,
                ids,
            },
            archived,
            Body {
                points,
                triangles: derived.triangles,
                ids: derived.groups,
            },
        ];
        for b in &bodies {
            b.validate()?;
        }
        if bodies[2].triangles.len() != 508 || bodies[2].points.len() != 274 {
            return Err("wrong candidate dimensions".into());
        }
        let topology = serde_json::from_str(include_str!("vulture/fans.json"))?;
        Ok(Self {
            bodies,
            topology,
            nominations: serde_json::from_str(include_str!("vulture/nominations.json"))?,
        })
    }
    fn direct(&self) -> ResultOf<Value> {
        let mut report = json!({});
        for (i, j) in [(0, 2), (2, 0), (1, 2), (2, 1)] {
            let src = &self.bodies[i];
            let original = src.faces();
            let faces = self.bodies[j].faces();
            let tree = Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>());
            let mut pts = src.points.clone();
            pts.extend(
                original
                    .iter()
                    .map(|[a, b, c]| from_fn(|i| (a[i] + b[i] + c[i]) / 3.)),
            );
            let (k, _) = worst(&tree, &pts)?;
            let (_, _, _, d) = air::farthest(&tree, &faces, &pts, [k, tree.hit(pts[k]).1])?;
            let lower = (d * 1000.) as i64 - 1;
            let mut witness = json!({});
            let (point, den) = if k < src.points.len() {
                witness["vertex"] = json!(k);
                (exact(pts[k]), 1)
            } else {
                let t = k - src.points.len();
                witness["faceCentroid"] = json!(t);
                let tri = original[t].map(exact);
                (from_fn(|i| tri.iter().map(|p| &p[i]).sum::<Z>()), 3)
            };
            let targets = faces
                .iter()
                .map(|t| t.map(|p| exact(p).map(|n| n * den)))
                .collect::<Vec<_>>();
            surface::verify_lower(&point, scale() * den, lower.into(), &targets)?;
            witness["pointMetres"] = json!(pts[k]);
            witness["nearestTargetFace"] = json!(tree.hit(pts[k]).1);
            witness["sampledMetres"] = json!(d);
            witness["strictLowerMillimetres"] = json!(lower);
            let upper = upper::direct(
                &tree,
                &faces,
                (d * 1000.).ceil() as i64 + 25,
                &original,
                if i == 1 {
                    &self.nominations.direct
                } else {
                    &[]
                },
            );
            report[format!("{}To{}", LEVELS[i], LEVELS[j])] =
                json!({"witness":witness,"fullUpperMillimetres":upper});
        }
        Ok(json!({"hull":"SH039","directedSurfaceFit":report}))
    }
}
pub(super) fn run(args: &[String]) -> ResultOf<()> {
    let s = Survey::load(Path::new("assets/fleet/sh039"))?;
    let report =
        match args {
            [] => s.direct()?,
            [v] if v == "--coverage-gap" => s.coverage_gap()?,
            [v] if v == "--shield" => s.shield()?,
            [k, v, tail @ ..]
                if k == "--union"
                    && matches!(v.as_str(), "candidate" | "original")
                    && (tail.is_empty() || tail == ["--samples-only"]) =>
            {
                s.union(v, !tail.is_empty())?
            }
            _ => return Err(
                "expected --coverage-gap, --shield or --union original|candidate [--samples-only]"
                    .into(),
            ),
        };
    println!("{}", air::encode(&report)?);
    Ok(())
}
// Each entry only nominates an exposed sample, a nearest face and any
// equidistant patch choices. Both searches recheck these against the full mesh.
type Choices = Vec<[(Option<[usize; 2]>, Vec<[i64; 5]>); 2]>;
#[derive(Deserialize)]
struct Nominations {
    original: Choices,
    candidate: Choices,
    direct: Vec<[i64; 5]>,
}

#[cfg(test)]
mod tests;
