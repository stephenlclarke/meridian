//! Measure both authored meshes directly from the pinned, little-endian fleet streams.
//! Profiles declare the refinement policy. No expected measurements are inputs.
pub(crate) mod air;
mod candidate;
mod contacts;
mod spans;
use super::{Index, Q, Z, inputs, surface};
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize, Serializer, ser::SerializeMap};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Face = [usize; 3];
type Vertex = [f64; 3];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    dir: String,
    targets: [i64; 2],
    adaptive: bool,
    nullable: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub(crate) struct Pair<T> {
    detailed: T,
    native: T,
}

#[derive(Deserialize)]
struct Pin {
    bytes: usize,
    sha256: String,
}

#[derive(Deserialize)]
struct Manifest<T = Pair<[usize; 3]>> {
    id: String,
    references: T,
    outputs: BTreeMap<String, Pin>,
}

fn checked(path: std::path::PathBuf, expected: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(&path)?;
    if expected
        != Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    {
        return Err(format!("changed input {}", path.display()).into());
    }
    Ok(bytes)
}
impl<T> Manifest<T> {
    fn load(&self, dir: &Path, name: &str) -> Result<Vec<u8>> {
        let pin = self.outputs.get(name).ok_or("missing input digest")?;
        let bytes = checked(dir.join(name), &pin.sha256)?;
        if pin.bytes != bytes.len() {
            return Err(format!("{} changed input {name}", self.id).into());
        }
        Ok(bytes)
    }
}

#[derive(Deserialize)]
struct Names {
    pieces: Vec<String>,
}

struct Hull {
    vertices: Vec<Vertex>,
    split: usize,
    faces: Pair<Vec<Face>>,
    groups: Vec<(String, Vec<usize>)>,
}

fn decode<const N: usize, T>(
    bytes: &[u8],
    count: usize,
    parse: impl Fn([u8; N]) -> T,
) -> Result<Vec<T>> {
    let (chunks, extra) = bytes.as_chunks::<N>();
    if !extra.is_empty() || chunks.len() != count {
        return Err("invalid stream length".into());
    }
    Ok(chunks.iter().copied().map(parse).collect())
}

impl Hull {
    fn read(id: &str) -> Result<Self> {
        Self::read_from(&Path::new("assets/fleet").join(id), id)
    }
    fn read_from(dir: &Path, id: &str) -> Result<Self> {
        if air::supported(id) {
            return air::read(dir, id);
        }
        let manifest: Manifest =
            serde_json::from_slice(&fs::read(dir.join("SOURCE-GEOMETRY.json"))?)?;
        Self::streams(dir, id, manifest)
    }
    fn streams(dir: &Path, id: &str, manifest: Manifest) -> Result<Self> {
        let [split, detail_count, _] = manifest.references.detailed;
        let [native, native_count, _] = manifest.references.native;
        let raw = manifest.load(dir, "source.vertices")?;
        let header = raw.get(..16).ok_or("missing vertex stream header")?;
        let counts = decode(&header[8..], 2, |b| u32::from_le_bytes(b) as usize)?;
        if manifest.id != id.to_ascii_uppercase()
            || header[..8] != *format!("M{}V1", manifest.id).as_bytes()
            || counts != [split, native]
        {
            return Err("wrong vertex header or level counts".into());
        }
        let values = decode(&raw[16..], (split + native) * 3, f64::from_le_bytes)?;
        if values.iter().any(|v| !v.is_finite()) {
            return Err("nonfinite original vertex".into());
        }
        let vertices = values.as_chunks::<3>().0.to_vec();
        let ids = decode(
            &manifest.load(dir, "source-triangles.bin")?,
            (detail_count + native_count) * 3,
            |b| u32::from_le_bytes(b) as usize,
        )?;
        let (detailed, native) = ids.as_chunks::<3>().0.split_at(detail_count);
        if detailed.iter().flatten().any(|&x| x >= split)
            || native
                .iter()
                .flatten()
                .any(|&x| !(split..vertices.len()).contains(&x))
        {
            return Err("face outside original mesh".into());
        }
        let names: Names = serde_json::from_slice(&manifest.load(dir, "PIECES.json")?)?;
        let membership = manifest.load(
            dir,
            if id == "sh091" {
                "collision-piece-membership.bin"
            } else {
                "source-piece-membership.bin"
            },
        )?;
        let width = if matches!(id, "sh091" | "sh130" | "sh147") {
            2
        } else {
            1
        };
        if membership.len() != vertices.len() * width
            || names.pieces.is_empty()
            || names.pieces.len() > 256
        {
            return Err("invalid original membership".into());
        }
        let groups = names
            .pieces
            .into_iter()
            .enumerate()
            .map(|(slot, name)| {
                let ids = membership
                    .chunks_exact(width)
                    .enumerate()
                    .filter_map(|(i, row)| row.contains(&(slot as u8)).then_some(i))
                    .collect();
                (name, ids)
            })
            .collect();
        Ok(Self {
            vertices,
            split,
            faces: Pair {
                detailed: detailed.to_vec(),
                native: native.to_vec(),
            },
            groups,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Witness {
    vertex: usize,
    metres: f64,
    faces: Vec<usize>,
    strict_lower_millimetres: Option<i64>,
}

// Round the square root once. Compare against exact squared half-way points
// so rounding the squared distance to f64 first cannot move the last digit.
pub(super) fn metres(square: Q) -> Result<f64> {
    let d = square.to_f64().ok_or("out of range distance")?.sqrt();
    if d == 0. {
        return Ok(d);
    }
    let q = Q::from_float(d).ok_or("invalid distance")?;
    for next in [d.next_down(), d.next_up()] {
        let mid = (&q + Q::from_float(next).ok_or("invalid adjacent distance")?) / Z::from(2);
        let cmp = square.cmp(&mid.pow(2));
        if (next < d && cmp.is_lt())
            || (next > d && cmp.is_gt())
            || (cmp.is_eq() && d.to_bits() % 2 == 1)
        {
            return Ok(next);
        }
    }
    Ok(d)
}

impl Hull {
    fn differences(&self, nullable: bool) -> Result<Pair<Witness>> {
        let (points, scale) = inputs::dyadic(self.vertices.clone(), 1., 0)?;
        let witness = |faces: &[Face], range: std::ops::Range<usize>| -> Result<Witness> {
            let index = Index::new(inputs::indexed(&points, faces.to_vec())?)?;
            let (vertex, hit) = range
                .map(|i| (i, index.nearest(&points[i])))
                .reduce(|best, candidate| {
                    if candidate.1.distance.compare(&best.1.distance).is_gt() {
                        candidate
                    } else {
                        best
                    }
                })
                .ok_or("mesh has no opposite vertices")?;
            let square = Q::new(hit.distance.0, hit.distance.1 * scale.pow(2));
            let lower = (&square * Z::from(1_000_000)).to_integer().sqrt() - Z::from(1);
            let bound = if nullable && lower < Z::from(0) {
                None
            } else {
                surface::verify_lower(
                    &points[vertex],
                    scale.clone(),
                    lower.clone(),
                    &index.triangles,
                )?;
                Some(lower.to_i64().ok_or("bound overflow")?)
            };
            Ok(Witness {
                vertex,
                metres: metres(square)?,
                faces: hit.faces,
                strict_lower_millimetres: bound,
            })
        };
        Ok(Pair {
            detailed: witness(&self.faces.detailed, self.split..points.len())?,
            native: witness(&self.faces.native, 0..self.split)?,
        })
    }
}

#[derive(Serialize)]
#[serde(untagged, rename_all = "camelCase")]
enum Targets {
    Condor {
        wings: Pair<i64>,
        #[serde(rename = "otherPieces")]
        other: Pair<i64>,
    },
    Standard(Pair<i64>),
    Wings {
        #[serde(rename = "outerWing")]
        outer: Pair<i64>,
        #[serde(rename = "otherPieces")]
        other: Pair<i64>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum Refinement {
    Fixed {
        #[serde(rename = "refinementTargetsMillimetres")]
        targets: Targets,
    },
    Adaptive {
        #[serde(rename = "minimumRefinementTargetsMillimetres")]
        targets: Targets,
    },
}

// Use the order of the original piece records, never lexicographic map order.
pub(crate) struct Pieces<T = Pair<i64>>(pub(crate) Vec<(String, T)>);
impl<T: Serialize> Serialize for Pieces<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, bounds) in &self.0 {
            map.serialize_entry(name, bounds)?;
        }
        map.end()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    nominal_padding_metres: f64,
    #[serde(flatten)]
    refinement: Refinement,
    full_upper_millimetres: Pair<i64>,
    pieces: Pieces,
}

fn certify(vertices: &[Vertex], members: &[usize], faces: &[Face]) -> Result<()> {
    let (points, scale) = inputs::dyadic(members.iter().map(|&i| vertices[i]).collect(), 1., 0)?;
    let local = |i| {
        members
            .binary_search(&i)
            .map_err(|_| "fan crosses original groups")
    };
    let mut triangles = Vec::with_capacity(faces.len());
    for &[a, b, c] in faces {
        triangles.push([local(a)?, local(b)?, local(c)?]);
    }
    surface::certify(&points, scale, &triangles)?;
    Ok(())
}

fn upper(
    index: &Index,
    vertices: &[Vertex],
    faces: &[Face],
    minimum: i64,
    adaptive: bool,
    all: Option<&[Vertex]>,
) -> Result<i64> {
    let mut samples = std::collections::BTreeSet::new();
    let mut patches = Vec::with_capacity(faces.len());
    for &ids in faces {
        let tri = ids.map(|i| vertices[i]);
        let patch = inputs::quantise(tri)?;
        if adaptive {
            samples.insert(inputs::centroid(tri)?);
            if all.is_none() {
                samples.extend(patch.iter().cloned());
            }
        }
        patches.push(patch);
    }
    if let Some(all) = all {
        for &v in all {
            samples.insert(inputs::grid(v)?);
        }
    }
    let threshold = if adaptive {
        surface::threshold(index, samples.into_iter().collect(), minimum)?
    } else {
        minimum
    };
    surface::full_upper(index, patches, threshold)
        .to_i64()
        .ok_or("bound overflow".into())
}

impl Hull {
    fn fit(&self, id: &str, p: &Profile) -> Result<Report> {
        let mut fans: BTreeMap<String, Vec<Face>> = serde_json::from_slice(&fs::read(
            Path::new("integration")
                .join(&p.dir)
                .join("SUPPORT-FAN.json"),
        )?)?;
        let collision = id == "sh055-split";
        if collision {
            let extra: BTreeMap<String, Vec<Face>> = serde_json::from_slice(&fs::read(
                Path::new("integration")
                    .join(&p.dir)
                    .join("COLLISION-WING-FAN.json"),
            )?)?;
            let missing = self
                .groups
                .iter()
                .map(|(s, _)| s)
                .filter(|s| !fans.contains_key(*s))
                .collect::<std::collections::BTreeSet<_>>();
            if missing != extra.keys().collect() {
                return Err("wrong split wing fan".into());
            }
            fans.retain(|s, _| !s.ends_with("-wing"));
            fans.extend(extra);
        }
        let grid = self
            .vertices
            .iter()
            .copied()
            .map(inputs::grid)
            .collect::<super::ResultOf<Vec<_>>>()?;
        let detailed = Index::new(inputs::indexed(&grid, self.faces.detailed.clone())?)?;
        let native = Index::new(inputs::indexed(&grid, self.faces.native.clone())?)?;
        let [a, b] = p.targets;
        let standard = Pair {
            detailed: a,
            native: b,
        };
        let targets = if collision || id == "sh055" {
            let bound = if collision { 3600 } else { 6200 };
            Targets::Condor {
                wings: Pair {
                    detailed: bound,
                    native: bound,
                },
                other: standard,
            }
        } else if id == "sh059" {
            Targets::Wings {
                outer: Pair {
                    detailed: 2600,
                    native: 2600,
                },
                other: standard,
            }
        } else {
            Targets::Standard(standard)
        };
        let mut rows = Vec::new();
        let mut max = Pair {
            detailed: 0,
            native: 0,
        };
        for (name, members) in &self.groups {
            let faces = fans.remove(name).ok_or("missing support fan")?;
            certify(&self.vertices, members, &faces)?;
            let limits = match &targets {
                Targets::Condor { wings, other } => {
                    if name.contains("-wing") {
                        wings
                    } else {
                        other
                    }
                }
                Targets::Wings { outer, .. } if name == "outer-wing" => outer,
                Targets::Wings { other, .. } | Targets::Standard(other) => other,
            };
            let measure = |index: &Index, minimum| {
                upper(index, &self.vertices, &faces, minimum, p.adaptive, None)
            };
            let bounds = Pair {
                detailed: measure(&detailed, limits.detailed)?,
                native: measure(&native, limits.native)?,
            };
            max.detailed = max.detailed.max(bounds.detailed);
            max.native = max.native.max(bounds.native);
            rows.push((name.clone(), bounds));
        }
        if !fans.is_empty() {
            return Err("unknown piece in fan".into());
        }
        let refinement = if p.adaptive {
            Refinement::Adaptive { targets }
        } else {
            Refinement::Fixed { targets }
        };
        Ok(Report {
            nominal_padding_metres: 0.02,
            refinement,
            full_upper_millimetres: max,
            pieces: Pieces(rows),
        })
    }
}

pub(super) fn run(args: &[String]) -> Result<()> {
    if let [mode, id, rest @ ..] = args
        && mode == "air"
    {
        println!("{}", air::report(id, rest)?);
        return Ok(());
    }
    if args == ["contacts", "sh055", "--collision"] {
        println!("{}", contacts::condor()?);
        return Ok(());
    }
    if let [mode, id] = args
        && mode == "contacts"
    {
        println!("{}", contacts::verify(id)?);
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "candidate") {
        println!("{}", candidate::report(&args[1..])?);
        return Ok(());
    }
    let (id, mode) = match args {
        [id] => (id, ""),
        [id, mode] => (id, mode.as_str()),
        _ => return Err("expected --original shNNN [--difference]".into()),
    };
    let profiles: BTreeMap<String, Profile> = serde_json::from_str(include_str!("profiles.json"))?;
    let p = profiles.get(id).ok_or("unsupported original mesh")?;
    let hull = Hull::read(id)?;
    let json = if mode == "--difference" {
        serde_json::to_string_pretty(&hull.differences(p.nullable)?)?
    } else {
        match (id.as_str(), mode) {
            (_, "") => serde_json::to_string_pretty(&hull.fit(id, p)?)?,
            ("sh068" | "sh074" | "sh075", "--collar-options") | ("sh078", "--ring-options") => {
                spans::options(&hull, p, id)?
            }
            ("sh055", "--collision") => spans::condor(&hull, p)?,
            _ => return Err("unknown original measurement".into()),
        }
    };
    println!("{json}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ties_round_to_even_and_squares_remain_exact() -> Result<()> {
        for base in [1_f64, 1_f64.next_up(), 5.62] {
            let a = Q::from_float(base).ok_or("invalid test")?;
            let b = Q::from_float(base.next_up()).ok_or("invalid test")?;
            assert_eq!(metres(a.pow(2))?, base);
            let midpoint = (a + b) / Z::from(2);
            assert_eq!(
                metres(midpoint.pow(2))?.to_bits(),
                base.to_bits() + base.to_bits() % 2
            );
        }
        Ok(())
    }
    #[test]
    fn rejects_incomplete_records_and_faces_crossing_groups() {
        assert!(decode(&[0; 5], 1, u32::from_le_bytes).is_err());
        assert!(decode(&[0; 4], 2, u32::from_le_bytes).is_err());
        assert_eq!(
            certify(&[[0.; 3]; 4], &[0, 2, 3], &[[0, 1, 3]])
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("fan crosses original groups")
        );
    }
    #[test]
    fn all_profiles_bind_their_own_streams() -> Result<()> {
        let profiles: BTreeMap<String, Profile> =
            serde_json::from_str(include_str!("profiles.json"))?;
        assert_eq!(profiles.len(), 50);
        for (id, profile) in profiles {
            assert!(profile.dir.starts_with(&format!("{id}-")));
            assert!(profile.targets.into_iter().all(|v| v > 0));
        }
        Ok(())
    }
}
