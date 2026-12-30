//! Opposing, flush face pairs. Decimal witness coordinates are exact hundredths
//! of a metre. Keep the winding test independent of the triangle hit counts.
use super::super::{Pair, Pieces};
use super::*;
use num_traits::{Signed, Zero};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Deck {
    point_metres: Vertex,
    source_faces: Pair<Pieces<usize>>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Rail {
    pub(super) point_metres: Vertex,
    pub(super) detailed_faces: Pieces<usize>,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Contacts {
    #[serde(skip_serializing_if = "Option::is_none")]
    source_axis_gap_lower_millimetres: Option<Pieces<i64>>,
    #[serde(flatten)]
    fittings: Option<super::flush_fittings::Fittings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    flush_deck_contacts: Option<Pieces<Deck>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detailed_spine_rail_joints: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detailed_flush_rail_contacts: Option<Pieces<Rail>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_interbay_spacing_millimetres: Option<Pieces<i64>>,
}

impl Mesh<'_> {
    pub(super) fn group(&self, name: &str) -> Result<&[usize]> {
        self.hull
            .groups
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, g)| g.as_slice())
            .ok_or_else(|| format!("no group {name}").into())
    }
    pub(super) fn detailed_only(&self, name: &str) -> Result<()> {
        if self.group(name)?.iter().any(|&i| i >= self.hull.split) {
            return Err("rail in native mesh".into());
        }
        Ok(())
    }
    pub(super) fn flush(
        &self,
        faces: &[Face],
        axis: usize,
        location: [i64; 3],
        parts: [(&str, i64); 2],
    ) -> Result<Pieces<usize>> {
        let p = location.map(|d| &self.scale * d);
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let det = |a: &Point, b: &Point| &a[u] * &b[v] - &a[v] * &b[u];
        let mut matches = vec![];
        for (part, direction) in parts {
            let ids = self.group(part)?;
            let mut found = None;
            for (i, face) in faces.iter().enumerate() {
                if !face.iter().all(|&k| {
                    ids.binary_search(&k).is_ok() && &self.points[k][axis] * 100 == p[axis]
                }) {
                    continue;
                }
                let [a, b, c] =
                    face.map(|k| std::array::from_fn(|j| &self.points[k][j] * 100 - &p[j]));
                let areas = [det(&a, &b), det(&b, &c), det(&c, &a)];
                if areas.iter().any(Zero::is_zero)
                    || areas.iter().any(|x| x.sign() != areas[0].sign())
                {
                    continue;
                }
                if !(&areas[0] * direction).is_positive() || found.replace(i).is_some() {
                    return Err("wrong flush orientation or duplicate hit".into());
                }
            }
            matches.push((part.to_owned(), found.ok_or("missing flush contact")?));
        }
        Ok(Pieces(matches))
    }
    fn decks(&self) -> Result<Pieces<Deck>> {
        let mut decks = vec![];
        for (part, z) in [
            ("aft-compartment", -1520),
            ("centre-compartment", 60),
            ("forward-compartment", 1490),
        ] {
            let p = [37, -350, z];
            let proof = |faces: &[Face]| self.flush(faces, 1, p, [("keel-deck", 1), (part, -1)]);
            decks.push((
                part.into(),
                Deck {
                    point_metres: metres(p),
                    source_faces: Pair {
                        detailed: proof(&self.hull.faces.detailed)?,
                        native: proof(&self.hull.faces.native)?,
                    },
                },
            ));
        }
        Ok(Pieces(decks))
    }
    fn rails(&self, bays: bool) -> Result<Pieces<Rail>> {
        let mut rails = vec![];
        for (side, sign) in [("port", -1), ("starboard", 1)] {
            let rail = format!("{side}-rail");
            self.detailed_only(&rail)?;
            let mut add = |key: &str, part: &str, direction, p| -> Result<()> {
                let axis = usize::from(bays);
                let detailed_faces = self.flush(
                    &self.hull.faces.detailed,
                    axis,
                    p,
                    [(part, direction), (&rail, -direction)],
                )?;
                rails.push((
                    key.to_owned(),
                    Rail {
                        point_metres: metres(p),
                        detailed_faces,
                    },
                ));
                Ok(())
            };
            if bays {
                for (i, z) in [-2430, -730, 970, 2720].into_iter().enumerate() {
                    let name = format!("{side}-bay-{}", i + 1);
                    add(&name, &name, 1, [sign * 1213, 550, z])?;
                }
            } else {
                add(side, "central-hull", sign, [sign * 1350, 79, 37])?;
            }
        }
        Ok(Pieces(rails))
    }
    fn spacing(&self) -> Result<Pieces<i64>> {
        let mut gaps = vec![];
        for side in ["port", "starboard"] {
            for n in 1..4 {
                let first = self.group(&format!("{side}-bay-{n}"))?;
                let second = self.group(&format!("{side}-bay-{}", n + 1))?;
                let z = |&k: &usize| &self.points[k][2];
                let gap = second.iter().map(z).min().ok_or("empty bay")?
                    - first.iter().map(z).max().ok_or("empty bay")?;
                if gap != &self.scale * 4 {
                    return Err("changed interbay spacing".into());
                }
                gaps.push((format!("{side}-interbay-{n}"), 4000));
            }
        }
        Ok(Pieces(gaps))
    }
}
pub(super) fn metres(p: [i64; 3]) -> Vertex {
    p.map(|d| d as f64 / 100.)
}
fn spine(h: &Hull, dir: &Path, names: &[String]) -> Result<Vec<String>> {
    if !names.iter().any(|name| name == "passenger-spine-to-cabin") {
        return Err("missing shared spine".into());
    }
    let joints: Vec<Joint> =
        serde_json::from_slice(&fs::read(dir.join("DETAILED-SPINE-JOINTS.json"))?)?;
    let mesh = Mesh::new(h, joints.iter().map(|j| j.point_metres))?;
    let mut remaining = BTreeSet::from(["port-spine-rail", "starboard-spine-rail"]);
    let mut result = vec![];
    for j in joints {
        let supports = j
            .original_faces
            .get("detailed")
            .ok_or("missing spine detail")?;
        if j.original_faces.len() != 1 || supports.len() != 2 || !remaining.remove(j.name.as_str())
        {
            return Err("wrong spine joint".into());
        }
        mesh.detailed_only(&j.name)?;
        let p = contact::integer(&exact(j.point_metres)?, &mesh.scale);
        for (name, s) in supports {
            mesh.support(&p, &h.faces.detailed, name, s)?;
        }
        result.push(j.name);
    }
    if !remaining.is_empty() {
        return Err("incomplete spine".into());
    }
    Ok(result)
}

pub(super) fn check(id: &str, mesh: &Mesh, dir: &Path, names: &[String]) -> Result<Contacts> {
    let mut result = Contacts::default();
    match id {
        "sh067" | "sh076" => {
            result.source_axis_gap_lower_millimetres = Some(super::decks::service(mesh, id)?)
        }
        "sh070" | "sh081" | "sh083" | "sh084" | "sh085" => {
            result.fittings = Some(super::flush_fittings::verify(id, mesh, dir)?)
        }
        "sh064" => result.flush_deck_contacts = Some(mesh.decks()?),
        "sh077" => result.detailed_flush_rail_contacts = Some(mesh.rails(false)?),
        "sh079" | "sh080" => {
            if id == "sh080" {
                result.detailed_spine_rail_joints = Some(spine(mesh.hull, dir, names)?);
            }
            result.detailed_flush_rail_contacts = Some(mesh.rails(true)?);
            result.original_interbay_spacing_millimetres = Some(mesh.spacing()?);
        }
        _ => {}
    }
    Ok(result)
}
