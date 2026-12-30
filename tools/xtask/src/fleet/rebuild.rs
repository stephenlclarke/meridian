//! Reconstruct inspection meshes from original creator ranges and authored sampling choices.
#[path = "rebuild/loft.rs"]
mod loft;
#[path = "rebuild/special.rs"]
mod special;
#[path = "rebuild/tapir.rs"]
mod tapir;
use super::*;
use std::collections::BTreeSet;

type Face = [usize; 3];

#[derive(PartialEq)]
pub(in crate::fleet) struct Section {
    pub(in crate::fleet) vertices: Vec<Value>,
    pub(in crate::fleet) faces: Vec<Face>,
    pub(in crate::fleet) materials: Vec<Value>,
    pub(in crate::fleet) maps: Vec<Value>,
}

fn indices(v: &Value) -> Result<Vec<usize>> {
    array(v)?.iter().map(index).collect()
}

impl Section {
    pub(in crate::fleet) fn extract(model: &Value, part: &Value) -> Result<Self> {
        let v = index(&part["vertexStart"])?;
        let n = index(&part["vertexCount"])?;
        let f = index(&part["faceStart"])?;
        let m = index(&part["faceCount"])?;
        let slice = |k: &str, i, l| -> Result<Vec<Value>> {
            Ok(array(&model[k])?
                .get(i..i + l)
                .ok_or("part outside mesh")?
                .to_vec())
        };
        let vertices = slice("vertices", v, n)?;
        let mut faces = vec![];
        for row in slice("faces", f, m)? {
            let mut tri = face(&row, v + n)?;
            for i in &mut tri {
                *i = i.checked_sub(v).ok_or("part has foreign vertex")?;
            }
            faces.push(tri);
        }
        Ok(Self {
            vertices,
            faces,
            materials: slice("faceMaterials", f, m)?,
            maps: slice("faceTextures", f, m)?,
        })
    }
    pub(in crate::fleet) fn points(&self) -> Result<Vec<Point>> {
        self.vertices.iter().map(point).collect()
    }
    fn chosen(&self, ids: &[usize]) -> Result<Vec<Value>> {
        ids.iter()
            .map(|&i| {
                self.vertices
                    .get(i)
                    .cloned()
                    .ok_or_else(|| "selected vertex outside source".into())
            })
            .collect()
    }
    pub(in crate::fleet) fn solid(points: &[Point], faces: &[Face], euler: usize) -> Result<f64> {
        let mut used = BTreeSet::new();
        let mut edges = BTreeSet::new();
        let mut volume = 0.;
        for &[a, b, c] in faces {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                used.insert(i);
                if i >= points.len() || i == j || !edges.insert((i, j)) {
                    return Err("invalid section edge".into());
                }
            }
            let normal = cross(sub(points[b], points[a]), sub(points[c], points[a]));
            if norm(normal) <= 0. {
                return Err("degenerate section".into());
            }
            volume += dot(points[a], normal);
        }
        if used.len() != points.len()
            || edges.iter().any(|&(i, j)| !edges.contains(&(j, i)))
            || used.len() + faces.len() != edges.len() / 2 + euler
            || !volume.is_finite()
            || volume == 0.
        {
            return Err("invalid section topology or volume".into());
        }
        Ok(volume)
    }
    fn remap(&self, ids: &[usize], mut faces: Vec<Face>, closed: bool, rim: usize) -> Result<Self> {
        let vertices = self.chosen(ids)?;
        let points = vertices.iter().map(point).collect::<Result<Vec<_>>>()?;
        if Self::solid(&points, &faces, if closed { 0 } else { 2 })? < 0. {
            for f in &mut faces {
                f.reverse()
            }
        }
        let mut uv = BTreeMap::new();
        for (face, map) in self.faces.iter().zip(&self.maps) {
            for (i, &v) in face.iter().enumerate() {
                uv.entry(v).or_insert(&map["uv"][i]);
            }
        }
        let mut materials = vec![];
        let mut maps = vec![];
        for (i, face) in faces.iter().enumerate() {
            let slot = if i < rim { 16 } else { 0 };
            materials.push(self.materials.get(slot).ok_or("missing material")?.clone());
            let coords = face
                .iter()
                .map(|&k| uv.get(&ids[k]).ok_or("no source UV"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            maps.push(json!({"texture":self.maps[slot]["texture"],"uv":coords}));
        }
        Ok(Self {
            vertices,
            faces,
            materials,
            maps,
        })
    }
    fn arc(&self, ids: &[usize]) -> Result<Self> {
        let rows: BTreeSet<_> = ids.iter().map(|v| v / 8).collect();
        let sides: BTreeSet<_> = ids.iter().map(|v| v % 8).collect();
        let n = sides.len();
        if n < 3
            || rows.len() < 2
            || rows
                .iter()
                .flat_map(|i| sides.iter().map(move |j| i * 8 + j))
                .ne(ids.iter().copied())
            || self.materials.iter().any(|m| m != &self.materials[0])
            || self
                .maps
                .iter()
                .any(|m| m["texture"] != self.maps[0]["texture"])
        {
            return Err("changed original arc crown, material or seam".into());
        }
        let closed = self.faces.len() == 2 * self.vertices.len();
        let mut faces = vec![];
        for row in 0..rows.len() - usize::from(!closed) {
            let next = (row + 1) % rows.len();
            for j in 0..n {
                let (a, b) = (row * n + j, next * n + j);
                let c = next * n + (j + 1) % n;
                faces.extend([[a, b, c], [a, c, row * n + (j + 1) % n]])
            }
        }
        if !closed {
            let last = (rows.len() - 1) * n;
            for k in 1..n - 1 {
                faces.extend([[0, k, k + 1], [last, last + k + 1, last + k]])
            }
        }
        self.remap(ids, faces, closed, 0)
    }
    pub(in crate::fleet) fn append(
        self,
        model: &mut Value,
        part: &Value,
        buzzard: bool,
    ) -> Result<Value> {
        let v = array(&model["vertices"])?.len();
        let f = array(&model["faces"])?.len();
        let mut row = json!({"index":part["index"],"name":part["name"]});
        if !buzzard {
            row["creatorMethod"] = part["creatorMethod"].clone()
        }
        row["vertexStart"] = json!(v);
        row["vertexCount"] = json!(self.vertices.len());
        row["faceStart"] = json!(f);
        row["faceCount"] = json!(self.faces.len());
        if buzzard {
            row["originalMaterialIndices"] = json!(
                self.materials
                    .iter()
                    .map(index)
                    .collect::<Result<BTreeSet<_>>>()?
            );
        }
        let faces = self
            .faces
            .into_iter()
            .map(|face| json!(face.map(|i| i + v)))
            .collect();
        for (key, items) in [
            ("vertices", self.vertices),
            ("faces", faces),
            ("faceMaterials", self.materials),
            ("faceTextures", self.maps),
        ] {
            model[key]
                .as_array_mut()
                .ok_or("missing target stream")?
                .extend(items)
        }
        Ok(row)
    }
}

fn archived(dir: &Path) -> Result<Value> {
    let recipe = read_json(&dir.join("ARCHIVED-RECIPE-PROVENANCE.json"))?;
    let fixture = read_json(&dir.join("ARCHIVED-CANDIDATE-SECTIONS.json"))?;
    let parts = &fixture["sections"];
    let keys = parts
        .as_object()
        .ok_or("missing archived sections")?
        .keys()
        .map(|k| k.parse::<usize>())
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    if fixture["id"] != "SH142"
        || fixture["calibrated"] != false
        || fixture["archivedGeneratorSHA256"] != recipe["recipe"]["sha256"]
        || keys
            != indices(&recipe["sampling"]["changedOriginalPartIndices"])?
                .into_iter()
                .collect()
    {
        return Err("archived section provenance mismatch".into());
    }
    Ok(parts.clone())
}

pub(super) fn run(key: &str, p: &Value) -> Result<()> {
    replay(key, p, &mut |_, _, _, _, _| {})
}
type Observer<'a> = dyn FnMut(usize, [usize; 2], &mut usize, &mut Point, Point) + 'a;
fn replay(key: &str, p: &Value, observe: &mut Observer<'_>) -> Result<()> {
    if !matches!(
        key,
        "sh105"
            | "sh106"
            | "sh107"
            | "sh127"
            | "sh128"
            | "sh136"
            | "sh137"
            | "sh138"
            | "sh139"
            | "sh142"
            | "sh143"
            | "sh148"
            | "sh149"
            | "sh150"
            | "sh151"
            | "sh152"
            | "sh153"
            | "sh154"
            | "sh155"
            | "sh157"
            | "sh158"
            | "sh159"
            | "sh160"
            | "sh163"
            | "sh165"
            | "sh166"
            | "sh167"
            | "sh168"
            | "sh169"
            | "sh170"
    ) {
        return Err("unsupported collision reconstruction".into());
    }
    let recipes = loft::recipes()?;
    let base = root().join("assets/fleet").join(key);
    let dir = root().join("integration").join(string(&p["folder"])?);
    let s = source(key, &base, &dir, p)?;
    let (owner, mut record) = s.candidate.ok_or("no collision selection")?;
    let original = &s.resource["nativeDesign"];
    if matches!(key, "sh105" | "sh106") {
        return compare(
            key,
            &base,
            &tapir::build(key, &dir, original, &owner, scale(p)?)?,
        );
    }
    if key == "sh107" {
        return compare(key, &base, &special::glazing(&dir, original, &owner)?);
    }
    let selected = if key == "sh150" {
        special::selections(&dir, &record)?
    } else {
        Value::Null
    };
    let parts = array(&owner["models"]["nativeDesign"]["parts"])?;
    let mut model = original.clone();
    for k in ["vertices", "faces", "faceMaterials", "faceTextures"] {
        model[k] = json!([]);
    }
    let mut bindings = vec![];
    let buzzard = key == "sh142";
    let sections = if buzzard {
        archived(&dir)?
    } else {
        Value::Null
    };
    for (i, part) in parts.iter().enumerate() {
        if index(&part["index"])? != i {
            return Err("part index changed".into());
        }
        let k = i.to_string();
        let row = Section::extract(original, part)?;
        let selection = |name: &str| record[name].get(&k).map(indices).transpose();
        let section = if let Some(rec) = selected.get(&k) {
            special::selected(
                &row,
                rec,
                part,
                record["recessedWellSelections"].get(&k).is_some(),
                scale(p)?,
            )?
        } else if let Some(raw) = sections.get(&k) {
            let vertices = array(&raw[0])?.to_vec();
            let faces = array(&raw[1])?
                .iter()
                .map(|v| face(v, vertices.len()))
                .collect::<Result<_>>()?;
            Section {
                vertices,
                faces,
                materials: array(&raw[2])?.to_vec(),
                maps: array(&raw[3])?.to_vec(),
            }
        } else if let Some(ids) = selection("arcSourceVertexIndices")? {
            row.arc(&ids)?
        } else if let Some(ids) = selection("recessedWellSelections")? {
            if ids.len() != 5 {
                return Err("unexpected well size".into());
            }
            row.remap(
                &ids,
                vec![
                    [0, 1, 4],
                    [1, 2, 4],
                    [2, 0, 4],
                    [0, 3, 1],
                    [1, 3, 2],
                    [2, 3, 0],
                ],
                false,
                3,
            )?
        } else if let Some(ids) = selection("selectedSourceVertexIndices")? {
            loft::build(&row, &ids, key, i, &recipes, observe)?
        } else {
            row
        };
        bindings.push(section.append(&mut model, part, buzzard)?)
    }
    record["nativeCandidate"] = model;
    record["parts"] = Value::Array(bindings);
    compare(key, &base, &record)
}
fn compare(key: &str, base: &Path, record: &Value) -> Result<()> {
    let bytes = encode_line(record)?;
    let old = fs::read(base.join("GENERATED-COLLISION.json"))?;
    if bytes != old {
        let n = bytes
            .iter()
            .zip(old)
            .position(|(a, b)| *a != b)
            .unwrap_or(bytes.len());
        return Err(format!("{key}: collision reconstruction differs at byte {n}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn either_adjacent_triangle_rebuilds_identical_bytes_and_foreign_faces_fail() -> Result<()> {
        let all = profiles()?;
        for (key, expected) in [
            ("sh151", vec![(52, [110, 111]), (53, [111, 110])]),
            ("sh153", vec![(45, [110, 111]), (0, [11, 10])]),
            (
                "sh154",
                vec![(45, [110, 111]), (25, [111, 110]), (0, [11, 10])],
            ),
            ("sh155", vec![(1, [4, 5]), (45, [111, 110])]),
        ] {
            for side in [0, 1] {
                let mut seen = vec![];
                replay(key, &all[key], &mut |i, pair, pick, _, _| {
                    seen.push((i, pair));
                    *pick = pair[side];
                })?;
                seen.sort_unstable();
                let mut order = expected.clone();
                order.sort_unstable();
                assert_eq!(seen, order, "{key}");
            }
            for projection in [false, true] {
                let outcome = replay(key, &all[key], &mut |i, _, pick, p, centroid| {
                    if i == expected[0].0 {
                        if projection {
                            *p = centroid
                        } else {
                            *pick = if key == "sh155" { 3 } else { 109 }
                        }
                    }
                });
                let reason = if projection {
                    "projection off texture seam"
                } else {
                    "unexpected source face"
                };
                assert!(
                    outcome.is_err_and(|e| e.to_string() == reason),
                    "{key} {reason}"
                );
            }
        }
        Ok(())
    }
}
