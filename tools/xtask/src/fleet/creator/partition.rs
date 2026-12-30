use super::*;
use prepare::leader;
const SHOULDER: &str = "broken spar raised shoulder";
const BRIDGE: &str = "keel cross bridge";
const COLLAR: &str = "boring head collar";
const SUPPORT: &str = "boring-head structural support";
const HEAD: &str = "boring head";
const FORK: &str = "fork longitudinal envelope";

#[derive(Default)]
struct Labels {
    unique: BTreeSet<String>,
    collars: [Vec<f64>; 2],
}
impl Labels {
    fn label(&mut self, part: &Value, points: &[Point], p: &Value, k: usize) -> Result<String> {
        if let Some(ranges) = p.get("ranges") {
            let start = index(&part["vertexStart"])?;
            let mut selected = None;
            for row in array(&ranges[k])? {
                let at = index(&row[0])?;
                if at <= start {
                    selected = Some(string(&row[1])?)
                } else if at < start + points.len() {
                    return Err("split local component".into());
                }
            }
            return Ok(selected.ok_or("unassigned range")?.into());
        }
        let raw = string(&part["name"])?;
        if raw.contains("/service-well-") {
            let parent = raw
                .split("/recess-service-strut-")
                .next()
                .ok_or("missing parent")?;
            return Ok(format!("{}: {parent}", ["detailed", "nativeCandidate"][k]));
        }
        let mut label = raw.to_string();
        if matches!(raw, SHOULDER | BRIDGE | FORK | HEAD | SUPPORT | COLLAR) {
            let axis = if raw == BRIDGE { 2 } else { 0 };
            let side = if points.iter().all(|v| v[axis] < 0.) {
                0
            } else if points.iter().all(|v| v[axis] > 0.) {
                1
            } else {
                return Err("part crosses centre".into());
            };
            let suffix = if raw == BRIDGE {
                ["aft", "forward"]
            } else {
                ["negative X", "positive X"]
            };
            label = format!("{raw} ({})", suffix[side]);
            if raw == SHOULDER && side == 1 && !self.unique.contains(&format!("{raw} (negative X)"))
            {
                return Err("changed shoulder order".into());
            }
            if raw == COLLAR {
                let z = points
                    .iter()
                    .map(|v| v[2])
                    .reduce(f64::min)
                    .ok_or("empty collar")?;
                let list = &mut self.collars[side];
                if list.last().is_some_and(|&prior| prior >= z) {
                    return Err("changed axial order".into());
                }
                label = format!("{label} axial {}", list.len());
                list.push(z);
            }
        }
        if !self.unique.insert(label.clone()) {
            return Err("duplicate creator label".into());
        }
        Ok(label)
    }
    fn check(&self, p: &Value, k: usize) -> Result<()> {
        let required: &[&str] = match string(&p["slug"])? {
            "raven" => &[SHOULDER],
            "zebra" => &[BRIDGE],
            "peregrine_mk_i" => &[FORK],
            "mole_prospector" => {
                if self.collars.iter().any(|c| c.len() != [4, 0][k]) {
                    return Err("changed collar count".into());
                }
                &[HEAD, SUPPORT]
            }
            "goshawk_custom" => &[],
            _ => return Err("unknown creator".into()),
        };
        for &name in required {
            for side in if name == BRIDGE {
                ["aft", "forward"]
            } else {
                ["negative X", "positive X"]
            } {
                if !self.unique.contains(&format!("{name} ({side})")) {
                    return Err("missing side".into());
                }
            }
        }
        Ok(())
    }
}

fn connected(mesh: &Mesh) -> Result<Vec<usize>> {
    let mut parent: Vec<_> = (0..mesh.points.len()).collect();
    for &[a, b, c] in &mesh.triangles {
        if a == b || b == c || a == c || a.max(b).max(c) >= parent.len() {
            return Err("invalid triangle".into());
        }
        let x = leader(&parent, a);
        for vertex in [b, c] {
            let y = leader(&parent, vertex);
            parent[y] = x
        }
    }
    Ok((0..parent.len()).map(|i| leader(&parent, i)).collect())
}

fn runs(mut materials: &[Value]) -> Value {
    let mut result = Vec::new();
    while let Some(first) = materials.first() {
        let n = materials.iter().take_while(|&x| x == first).count();
        result.push(json!({"material":first,"faces":n}));
        materials = &materials[n..];
    }
    Value::Array(result)
}

pub(super) fn stage(
    mesh: &Mesh,
    parts: &[Value],
    p: &Value,
    k: usize,
    names: &mut Vec<String>,
) -> Result<(Value, Vec<u8>)> {
    let model = mesh.source;
    let materials = array(&model["faceMaterials"])?;
    if json!([mesh.points.len(), mesh.triangles.len(), parts.len()]) != p["levels"][k]
        || materials.len() != mesh.triangles.len()
        || model["paletteName"] != p["palette"]
        || model["license"] != "MIT"
        || model["appearanceLicense"] != "MIT"
    {
        return Err("changed creator mesh".into());
    }
    let groups = connected(mesh)?;
    let mut seen = BTreeSet::new();
    let mut records = vec![];
    let mut slots = vec![];
    let mut labels = Labels::default();
    let mut cursor = 0usize;
    for (i, part) in parts.iter().enumerate() {
        let start = index(&part["vertexStart"])?;
        let count = index(&part["vertexCount"])?;
        let n = index(&part["faceCount"])?;
        let end = start.checked_add(count).ok_or("vertex overflow")?;
        let stop = cursor.checked_add(n).ok_or("face overflow")?;
        if part["index"] != i
            || start != slots.len()
            || part["faceStart"] != cursor
            || count == 0
            || end > groups.len()
            || stop > materials.len()
            || !seen.insert(groups[start])
            || groups[start..end].iter().any(|&v| v != groups[start])
            || mesh.triangles[cursor..stop]
                .iter()
                .flatten()
                .any(|v| !(start..end).contains(v))
            || runs(&materials[cursor..stop]) != part["exactMaterialRuns"]
        {
            return Err(format!("creator partition mismatch {i}").into());
        }
        let name = labels.label(part, &mesh.points[start..end], p, k)?;
        let slot = names.iter().position(|v| v == &name).unwrap_or_else(|| {
            names.push(name);
            names.len() - 1
        });
        slots.resize(end, u8::try_from(slot)?);
        records.push(json!({"component":i,"name":part["name"],"startVertex":start,"vertexCount":count,"startFace":cursor,"faceCount":n,"piece":slot}));
        cursor = stop;
    }
    if slots.len() != groups.len() || cursor != materials.len() {
        return Err("incomplete partition".into());
    }
    labels.check(p, k)?;
    Ok((Value::Array(records), slots))
}
