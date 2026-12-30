//! Independently bound the fixed fans of the early split-support hulls.
//! The published fit supplies a target and candidate witness only. Recheck
//! its supporting plane, separation and distance using the original mesh.
use super::*;
use crate::original::{Pieces, air::Fans};
use serde::Serialize;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bounds {
    strict_exposed_lower_millimetres: i64,
    complete_upper_millimetres: i64,
    piece_upper_millimetres: Pieces<i64>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Distance {
    opposite_source_vertex: usize,
    nearest_faces: Vec<usize>,
    strict_lower_millimetres: i64,
}
#[derive(Serialize)]
struct Levels<T> {
    detailed: T,
    native: T,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Candidate {
    point: V,
    metres: f64,
    support_facet_global_vertices: [usize; 3],
    support_facet_weight_numerators_over12: [i64; 3],
}
fn upper(tree: &mesh::Index, fan: &[Face], target: i64) -> ResultOf<i64> {
    let bound = |ts: Vec<_>, t| {
        surface::full_upper(tree, ts, t)
            .to_i64()
            .ok_or("bound overflow")
    };
    let coarse = bound(fan.iter().copied().map(measure::grid).collect(), target)?;
    if coarse <= target {
        return Ok(coarse);
    }
    // Two binary midpoint splits need a further millimetre of rounding allowance.
    let patches = fan
        .iter()
        .copied()
        .flat_map(split)
        .flat_map(split)
        .map(measure::grid)
        .collect();
    Ok(coarse.min(bound(patches, target - 1)? + 1))
}
pub(super) fn exposed(
    s: &Source,
    parts: &[Piece],
    triangles: &[crate::Triangle],
    w: Candidate,
    label: Option<&str>,
) -> ResultOf<i64> {
    let ids = w.support_facet_global_vertices;
    let slot = if let Some(name) = label {
        s.labels.iter().position(|x| x == name)
    } else {
        s.groups.iter().position(|g| g.contains(&ids[0]))
    }
    .ok_or("missing witness")?;
    if label.is_some_and(|name| name != s.labels[slot])
        || ids.iter().any(|i| !s.groups[slot].contains(i))
    {
        return Err("witness crosses groups".into());
    }
    let face = ids.map(|i| s.cloud[i]);
    let [a, b, c] = face.map(exact);
    let n = mesh::cross(&mesh::sub(&b, &a), &mesh::sub(&c, &a));
    let h = mesh::dot(&n, &a);
    if n.iter().all(|d| d == &Z::from(0)) || parts[slot].points.iter().any(|v| mesh::dot(&n, v) > h)
    {
        return Err("witness plane cuts support".into());
    }
    let lower = (w.metres * 1000.) as i64 - 1;
    samples::Sample {
        point: w.point,
        weights: w.support_facet_weight_numerators_over12,
        face,
    }
    .certify(parts, slot, triangles, lower)?;
    Ok(lower)
}
fn join(s: &mut Source) {
    for (mut label, group) in std::mem::take(&mut s.labels)
        .into_iter()
        .zip(std::mem::take(&mut s.groups))
    {
        if let Some((stem, _)) = label.split_once("-curved-support-") {
            label = format!("{stem}-curved-support")
        }
        if let Some(k) = s.labels.iter().position(|x| *x == label) {
            s.groups[k].extend(group);
            s.groups[k].sort_unstable()
        } else {
            s.labels.push(label);
            s.groups.push(group)
        }
    }
}
pub(super) fn run(p: &Plan, mut s: Source, mode: &str) -> ResultOf<String> {
    let pins = p
        .certificates
        .as_ref()
        .ok_or("no independent certificate")?;
    if s.cloud.iter().flatten().any(|x| x.abs() >= 32.) {
        return Err("coordinate beyond midpoint guard".into());
    }
    if mode == "--certified-difference" {
        let distances = |level: usize| -> ResultOf<Distance> {
            let start = if level == 0 { p.levels[0][0] } else { 0 };
            let len = if p.folder.starts_with("sh032-") {
                [206, 2866][level]
            } else {
                p.levels[1 - level][0]
            };
            let faces = measure::triangles(p, &s, level)
                .into_iter()
                .map(|f| f.map(exact))
                .collect::<Vec<_>>();
            let v = measure::opposite(&s.cloud[start..start + len], start, &faces)?;
            Ok(Distance {
                opposite_source_vertex: serde_json::from_value(
                    v["mandatoryOppositeSourceVertex"].clone(),
                )?,
                nearest_faces: serde_json::from_value(v["exactNearestFaces"].clone())?,
                strict_lower_millimetres: serde_json::from_value(
                    v["strictLowerMillimetres"].clone(),
                )?,
            })
        };
        return Ok(serde_json::to_string_pretty(&Levels {
            detailed: distances(0)?,
            native: distances(1)?,
        })?);
    }
    let read = |name: &str| -> ResultOf<Vec<u8>> {
        let raw = fs::read(Path::new("integration").join(&p.folder).join(name))?;
        check(&raw, pins.get(name).ok_or("unknown certificate")?)?;
        Ok(raw)
    };
    let whole = mode == "--unsplit";
    let raw = read("SUPPORT-FAN.json")?;
    let fans: Fans = if pins.contains_key("UNSPLIT-FIT.json") {
        let mut variants: BTreeMap<String, Fans> = serde_json::from_slice(&raw)?;
        if whole {
            join(&mut s)
        }
        variants
            .remove(if whole { "whole" } else { "split" })
            .ok_or("missing fan variant")?
    } else {
        serde_json::from_slice(&raw)?
    };
    if fans.0.iter().map(|v| &v.0).ne(&s.labels) {
        return Err("wrong fan order".into());
    }
    let parts = fans
        .0
        .into_iter()
        .zip(&s.groups)
        .map(|((name, fan), group)| {
            let mut vertices = group.iter().map(|&i| s.cloud[i]).collect::<Vec<_>>();
            vertices.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            vertices.dedup();
            let local = |id: usize| -> ResultOf<usize> {
                if !group.contains(&id) {
                    return Err("fan crosses support".into());
                }
                vertices
                    .iter()
                    .position(|v| *v == s.cloud[id])
                    .ok_or("missing vertex".into())
            };
            let faces = fan
                .into_iter()
                .map(|[a, b, c]| -> ResultOf<_> { Ok([local(a)?, local(b)?, local(c)?]) })
                .collect::<ResultOf<Vec<_>>>()?;
            piece(0, &vertices, &vec![0; vertices.len()], &faces)
                .map_err(|e| format!("support {name}: {e}").into())
        })
        .collect::<ResultOf<Vec<_>>>()?;
    let receipt: Value = serde_json::from_slice(&read(if whole {
        "UNSPLIT-FIT.json"
    } else {
        "SURFACE-FIT.json"
    })?)?;
    if p.folder.starts_with("sh033-") {
        return scout::certificate(p, &s, &parts, &receipt);
    }
    let measure = |i: usize| -> ResultOf<Bounds> {
        let summary = &receipt["summary"][["detailed", "native"][i]];
        let target = summary["fullUpperMillimetres"]
            .as_i64()
            .ok_or("missing refinement target")?;
        let faces = measure::triangles(p, &s, i);
        let index = mesh::Index::new(faces.iter().copied().map(measure::grid).collect())?;
        let bounds = s
            .labels
            .iter()
            .zip(&parts)
            .map(|(label, part)| -> ResultOf<_> {
                Ok((label.clone(), upper(&index, &part.fan, target)?))
            })
            .collect::<ResultOf<Vec<_>>>()?;
        let largest = bounds
            .iter()
            .map(|row| row.1)
            .max()
            .ok_or("empty certificate")?;
        if largest > target {
            return Err("uncertified upper".into());
        }
        let triangles = faces.into_iter().map(|f| f.map(exact)).collect::<Vec<_>>();
        let (sample, label) = if p.folder.starts_with("sh041-") {
            (
                "largestCertifiedExposedSample",
                Some(summary["piece"].as_str().ok_or("missing piece")?),
            )
        } else {
            ("largestSample", None)
        };
        let low = exposed(
            &s,
            &parts,
            &triangles,
            serde_json::from_value(summary[sample].clone())?,
            label,
        )?;
        Ok(Bounds {
            strict_exposed_lower_millimetres: low,
            complete_upper_millimetres: largest,
            piece_upper_millimetres: Pieces(bounds),
        })
    };
    Ok(serde_json::to_string_pretty(&Levels {
        detailed: measure(0)?,
        native: measure(1)?,
    })?)
}
