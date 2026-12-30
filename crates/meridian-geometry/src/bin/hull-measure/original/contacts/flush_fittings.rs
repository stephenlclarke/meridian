//! Exact cap contacts and clearance witnesses for housings and appendages.
use super::super::{Pair, Pieces};
use super::flush::{Rail, metres};
use super::*;
use num_traits::Signed;

const SIDES: [(&str, i64); 2] = [("port", -1), ("starboard", 1)];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Nozzle {
    point_metres: Vertex,
    original_faces: Pair<Pieces<usize>>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Separation {
    axis: [i64; 3],
    separation_millimetres: i64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Fins {
    above_arm: i64,
    inboard_of_pod: i64,
    outboard_of_hull: i64,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub(super) enum Fittings {
    Baza {
        original_wing_to_upper_strip_gap_millimetres: Pieces<i64>,
    },
    Jaguar {
        detailed_canopy_joints: Vec<String>,
        flush_nozzle_contacts: Pieces<Nozzle>,
    },
    Hare {
        detailed_only_joint_names: Vec<String>,
        detailed_flush_nozzle_contacts: Pieces<Rail>,
        original_native_hull_separation: Pieces<Separation>,
    },
    Llama {
        detailed_only_joint_names: Vec<String>,
        flush_nozzle_contacts: Pieces<Nozzle>,
        original_crossbeam_hull_separation: Pieces<Separation>,
    },
    Laggar {
        detailed_only_joint_names: Vec<String>,
        original_fin_separations: Pieces<Fins>,
    },
}

pub(super) fn gap<'a>(
    a: impl Iterator<Item = &'a Point>,
    b: impl Iterator<Item = &'a Point>,
    axis: [i64; 3],
    scale: &Z,
    expected: i64,
) -> Result<i64> {
    let v = axis.map(Z::from);
    let dot = |p: &Point| crate::mesh::dot(p, &v);
    let d = b.map(dot).min().ok_or("empty second solid")?
        - a.map(dot).max().ok_or("empty first solid")?;
    if !d.is_positive() {
        return Err("solids no longer strictly separated".into());
    }
    let mm = d * Z::from(1000);
    let distance = ((&mm * &mm) / (dot(&v) * scale * scale)).sqrt();
    if distance != Z::from(expected) {
        return Err("changed separation".into());
    }
    Ok(expected)
}

impl Mesh<'_> {
    fn separation(
        &self,
        native: bool,
        a: &str,
        b: &str,
        axis: [i64; 3],
        expected: i64,
    ) -> Result<Separation> {
        let vertices = |name: &str| -> Result<_> {
            Ok(self
                .group(name)?
                .iter()
                .filter(|&&i| (i >= self.hull.split) == native)
                .map(|&i| &self.points[i]))
        };
        let separation_millimetres = gap(vertices(a)?, vertices(b)?, axis, &self.scale, expected)?;
        Ok(Separation {
            axis,
            separation_millimetres,
        })
    }
    fn nozzles(&self, jaguar: bool) -> Result<Pieces<Nozzle>> {
        let mut result = vec![];
        for (side, sign) in SIDES {
            let mut append = |stem: String, housing: &str, p: [i64; 3]| -> Result<()> {
                let first = format!("{stem}-{housing}");
                let second = format!("{stem}-nozzle");
                let check = |faces: &[Face]| self.flush(faces, 2, p, [(&first, -1), (&second, 1)]);
                result.push((
                    stem,
                    Nozzle {
                        point_metres: metres(p),
                        original_faces: Pair {
                            detailed: check(&self.hull.faces.detailed)?,
                            native: check(&self.hull.faces.native)?,
                        },
                    },
                ));
                Ok(())
            };
            if jaguar {
                for (level, cy) in [("lower", -800), ("upper", 800)] {
                    append(
                        format!("{side}-{level}"),
                        "pod",
                        [sign * 2000 + 20, cy + 7, -4200],
                    )?;
                }
            } else {
                append(side.to_owned(), "hull", [sign * 700 + 20, -193, -2300])?;
            }
        }
        Ok(Pieces(result))
    }
    fn wing_gaps(&self) -> Result<Pieces<i64>> {
        let mut result = vec![];
        for (side, _) in SIDES {
            let y = |name: &str| -> Result<_> {
                Ok(self.group(name)?.iter().map(|&i| &self.points[i][1]))
            };
            let top = y(&format!("{side}-wing"))?.max().ok_or("missing wing")?;
            let bottom = y(&format!("{side}-upper-strip"))?
                .min()
                .ok_or("missing strip")?;
            let decimal = |n: &Z| -> Result<crate::Q> {
                let text = crate::Q::new(n.clone(), self.scale.clone())
                    .to_f64()
                    .ok_or("invalid ordinate")?
                    .to_string();
                let digits = text.split_once('.').map_or(0, |(_, f)| f.len());
                Ok(crate::Q::new(
                    text.replace('.', "").parse()?,
                    Z::from(10).pow(digits.try_into()?),
                ))
            };
            if (bottom - top) * 1000 <= &self.scale * 149
                || decimal(bottom)? - decimal(top)? != crate::Q::new(3.into(), 20.into())
            {
                return Err("wing gap changed".into());
            }
            result.push((side.into(), 150));
        }
        Ok(Pieces(result))
    }
    fn fins(&self) -> Result<Pieces<Fins>> {
        let mut result = vec![];
        for (level, native) in [("detailed", false), ("native", true)] {
            for (side, sign) in SIDES {
                let arm = format!("{side}-outrigger-arm");
                let fin = format!("{side}-dorsal-fin");
                let pod = format!("{side}-pod");
                let mm = |a, b, axis, n| {
                    self.separation(native, a, b, axis, n)
                        .map(|s| s.separation_millimetres)
                };
                result.push((
                    format!("{level}-{side}"),
                    Fins {
                        above_arm: mm(&arm, &fin, [0, 1, 0], 799)?,
                        inboard_of_pod: mm(&fin, &pod, [sign, 0, 0], 849)?,
                        outboard_of_hull: mm("central-hull", &fin, [sign, 0, 0], 1149)?,
                    },
                ))
            }
        }
        Ok(Pieces(result))
    }
    fn hare(&self, detailed_only_joint_names: Vec<String>) -> Result<Fittings> {
        let mut gaps = vec![];
        let mut caps = vec![];
        for (side, sign) in SIDES {
            let p = [sign * 119, 30, -1500];
            let detailed_faces = self.flush(
                &self.hull.faces.detailed,
                2,
                p,
                [("central-hull", -1), (&format!("{side}-nozzle"), 1)],
            )?;
            caps.push((
                side.into(),
                Rail {
                    point_metres: metres(p),
                    detailed_faces,
                },
            ));
            for (part, axis, expected) in [
                ("nozzle", [sign * 687254, -687254, -393543], 800),
                ("forward-boom", [sign * 593280, -844975, 183161], 732),
            ] {
                let name = format!("{side}-{part}");
                let record = self.separation(true, "central-hull", &name, axis, expected)?;
                gaps.push((name, record));
            }
        }
        Ok(Fittings::Hare {
            detailed_only_joint_names,
            detailed_flush_nozzle_contacts: Pieces(caps),
            original_native_hull_separation: Pieces(gaps),
        })
    }
}
pub(super) fn verify(id: &str, mesh: &Mesh, dir: &Path) -> Result<Fittings> {
    if id == "sh070" {
        return Ok(Fittings::Baza {
            original_wing_to_upper_strip_gap_millimetres: mesh.wing_gaps()?,
        });
    }
    let path = if id == "sh081" {
        "DETAILED-CANOPY-JOINTS.json"
    } else {
        "DETAILED-ONLY-JOINTS.json"
    };
    let joints: Vec<Joint> = serde_json::from_slice(&fs::read(dir.join(path))?)?;
    let m = Mesh::new(mesh.hull, joints.iter().map(|j| j.point_metres))?;
    let mut required = BTreeSet::from(["canopy-ridge-to-canopy"]);
    if id == "sh083" {
        required.extend([
            "port-forward-boom-to-hull",
            "starboard-forward-boom-to-hull",
        ])
    }
    let mut names = vec![];
    m.detailed_only("canopy-ridge")?;
    for joint in joints {
        let parts = joint
            .original_faces
            .get("detailed")
            .ok_or("missing detailed support")?;
        if !required.remove(joint.name.as_str())
            || joint.original_faces.len() != 1
            || parts.len() != 2
        {
            return Err("invalid detailed fitting".into());
        }
        let p = contact::integer(&exact(joint.point_metres)?, &m.scale);
        for (name, s) in parts {
            m.support(&p, &m.hull.faces.detailed, name, s)?;
        }
        names.push(joint.name)
    }
    if !required.is_empty() {
        return Err("missing detailed fitting".into());
    }
    match id {
        "sh081" => Ok(Fittings::Jaguar {
            detailed_canopy_joints: names,
            flush_nozzle_contacts: mesh.nozzles(true)?,
        }),
        "sh083" => mesh.hare(names),
        "sh084" => {
            let mut gaps = vec![];
            for (level, native, axis, n) in [
                ("detailed", false, [0, 260485, 29446], 1680),
                ("native", true, [0, 1028791, 202732], 2270),
            ] {
                for (side, _) in SIDES {
                    gaps.push((
                        format!("{level}-{side}"),
                        mesh.separation(native, &format!("{side}-hull"), "crossbeam", axis, n)?,
                    ))
                }
            }
            Ok(Fittings::Llama {
                detailed_only_joint_names: names,
                flush_nozzle_contacts: mesh.nozzles(false)?,
                original_crossbeam_hull_separation: Pieces(gaps),
            })
        }
        "sh085" => Ok(Fittings::Laggar {
            detailed_only_joint_names: names,
            original_fin_separations: mesh.fins()?,
        }),
        _ => Err("unknown fitting".into()),
    }
}
