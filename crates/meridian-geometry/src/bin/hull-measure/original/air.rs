//! Early source packs describe the two mesh levels as objects. Keep their
//! piece order and report format when replaying the fixed support fans.
use super::*;
pub(super) fn supported(id: &str) -> bool {
    matches!(id, "sh042" | "sh043")
}
#[derive(Deserialize)]
struct Level {
    vertices: usize,
    faces: usize,
    components: usize,
}
impl Level {
    fn counts(self) -> [usize; 3] {
        [self.vertices, self.faces, self.components]
    }
}
#[derive(Deserialize)]
struct Source {
    id: String,
    detail: Level,
    native: Level,
    outputs: BTreeMap<String, Pin>,
}
pub(super) fn read(dir: &Path, id: &str) -> Result<Hull> {
    let s: Source = serde_json::from_slice(&fs::read(dir.join("SOURCE-GEOMETRY.json"))?)?;
    let references = Pair {
        detailed: s.detail.counts(),
        native: s.native.counts(),
    };
    let (detail, native, count) = match id {
        "sh042" => ([1996, 3864, 32], [132, 220, 11], 26),
        "sh043" => ([2000, 3876, 31], [148, 248, 12], 27),
        _ => return Err("unknown original hull".into()),
    };
    if references.detailed != detail || references.native != native {
        return Err("changed source levels".into());
    }
    let hull = Hull::streams(
        dir,
        id,
        Manifest {
            id: s.id,
            references,
            outputs: s.outputs,
        },
    )?;
    if hull.groups.len() != count
        || hull.groups.iter().any(|(_, g)| g.is_empty())
        || hull.groups.iter().map(|g| g.1.len()).sum::<usize>() != hull.vertices.len()
    {
        return Err("wrong original support stream".into());
    }
    Ok(hull)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Difference {
    mandatory_opposite_source_vertex: usize,
    nearest_face: usize,
    exact_nearest_faces: Vec<usize>,
    sampled_metres: f64,
    strict_lower_millimetres: i64,
}
fn difference(w: Witness) -> Result<Difference> {
    Ok(Difference {
        mandatory_opposite_source_vertex: w.vertex,
        nearest_face: *w.faces.first().ok_or("missing nearest face")?,
        exact_nearest_faces: w.faces,
        sampled_metres: w.metres,
        strict_lower_millimetres: w
            .strict_lower_millimetres
            .ok_or("absent strict lower bound")?,
    })
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    piece: String,
    fan_triangles: usize,
    upper_millimetres: Pair<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fit {
    hull: String,
    nominal_padding_metres: f64,
    refinement_targets_millimetres: Pair<i64>,
    full_upper_millimetres: Pair<i64>,
    pieces: Vec<Row>,
}
pub(crate) struct Fans(pub(crate) Vec<(String, Vec<Face>)>);
impl<'de> Deserialize<'de> for Fans {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Ordered;
        impl<'de> serde::de::Visitor<'de> for Ordered {
            type Value = Fans;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("ordered source fans")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut m: A,
            ) -> std::result::Result<Fans, A::Error> {
                let mut rows = vec![];
                while let Some(entry) = m.next_entry()? {
                    rows.push(entry)
                }
                Ok(Fans(rows))
            }
        }
        d.deserialize_map(Ordered)
    }
}
pub(super) fn report(id: &str, flags: &[String]) -> Result<String> {
    let (dir, targets) = match id {
        "sh042" => ("sh042-saker", [450, 1600]),
        "sh043" => ("sh043-eagle-cruiser", [1800, 5250]),
        _ => return Err("unknown original hull".into()),
    };
    let hull = Hull::read(id)?;
    if flags == ["--difference"] {
        let d = hull.differences(false)?;
        return Ok(serde_json::to_string_pretty(&Pair {
            detailed: difference(d.detailed)?,
            native: difference(d.native)?,
        })?);
    }
    if !flags.is_empty() {
        return Err("invalid air replay mode".into());
    }
    let fans: Fans = serde_json::from_slice(&fs::read(
        Path::new("integration").join(dir).join("SUPPORT-FAN.json"),
    )?)?;
    if fans
        .0
        .iter()
        .map(|r| &r.0)
        .ne(hull.groups.iter().map(|r| &r.0))
    {
        return Err("wrong support fan order".into());
    }
    let fit = hull.fit(
        id,
        &Profile {
            dir: dir.into(),
            targets,
            adaptive: false,
            nullable: false,
        },
    )?;
    let pieces = fit
        .pieces
        .0
        .into_iter()
        .zip(fans.0)
        .map(|((piece, upper_millimetres), (_, f))| Row {
            piece,
            fan_triangles: f.len(),
            upper_millimetres,
        })
        .collect();
    Ok(serde_json::to_string_pretty(&Fit {
        hull: id.to_uppercase(),
        nominal_padding_metres: fit.nominal_padding_metres,
        refinement_targets_millimetres: Pair {
            detailed: targets[0],
            native: targets[1],
        },
        full_upper_millimetres: fit.full_upper_millimetres,
        pieces,
    })?)
}
