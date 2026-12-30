use super::*;
pub(super) fn triangles(p: &Plan, s: &Source, level: usize) -> Vec<Face> {
    let [[_, f], [_, g]] = p.levels;
    (if level == 0 {
        &s.faces[..f]
    } else {
        &s.faces[f..f + g]
    })
    .iter()
    .map(|t| t.map(|i| s.cloud[i]))
    .collect()
}
pub(super) fn index(faces: &[Face]) -> Node {
    Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>())
}
pub(in crate::onager::audit) fn farthest(
    tree: &Node,
    faces: &[Face],
    samples: &[V],
    nominee: [usize; 2],
) -> ResultOf<(usize, usize, V, f64)> {
    let mut best = None;
    for (i, &pt) in samples.iter().enumerate() {
        let f = tree.hit(pt).1;
        let nearest = samples::closest(pt, faces[f]);
        let v = search::difference(pt, nearest);
        let distance = dot(v, v).sqrt();
        if best.is_none_or(|(_, _, _, d)| distance > d) {
            best = Some((i, f, nearest, distance))
        }
    }
    let best = best.ok_or("no witness")?;
    let [i, face] = nominee;
    let point = *samples.get(i).ok_or("invalid exposed sample index")?;
    let triangle = *faces.get(face).ok_or("invalid nominated face")?;
    let q = samples::closest(point, triangle);
    let r = search::difference(point, q);
    let square = dot(r, r);
    if (square - tree.hit(point).0).abs() > 1e-8 || (square - best.3 * best.3).abs() > 1e-8 {
        return Err(format!(
            "unverified nearest tie {i}/{face} {square} vs {}",
            best.3 * best.3
        )
        .into());
    }
    Ok((i, face, q, square.sqrt()))
}
pub(super) fn opposite(
    points: &[V],
    start: usize,
    exact_faces: &[crate::Triangle],
) -> ResultOf<Value> {
    let tree = mesh::Index::new(exact_faces.to_vec())?;
    let (i, hit) = points
        .iter()
        .enumerate()
        .map(|(i, &p)| (i, tree.nearest(&exact(p))))
        .reduce(|a, b| {
            if a.1.distance.compare(&b.1.distance).is_lt() {
                b
            } else {
                a
            }
        })
        .ok_or("no opposite vertices")?;
    let distance = Q::new(hit.distance.0, hit.distance.1 * scale() * scale());
    let lower: Z = (distance.numer() * Z::from(1000000) / distance.denom()).sqrt() - 1;
    surface::verify_lower(&exact(points[i]), scale(), lower.clone(), exact_faces)?;
    let d = crate::original::metres(distance)?;
    Ok(
        json!({"mandatoryOppositeSourceVertex":start+i,"nearestFace":hit.faces[0],"exactNearestFaces":hit.faces,"sampledMetres":d,"strictLowerMillimetres":lower.to_i64()}),
    )
}
pub(super) fn difference(id: &str, p: &Plan, s: &Source) -> ResultOf<Value> {
    if id == "sh012" {
        return sable(p, s);
    }
    let mut result = json!({});
    for (level, lod) in ["detailed", p.domain.as_str()].into_iter().enumerate() {
        let [[n, _], [m, _]] = p.levels;
        let lengths = if id == "sh032" { [2866, 206] } else { [n, m] };
        let start = if level == 0 { n } else { 0 };
        let other = &s.cloud[start..start + lengths[1 - level]];
        let faces = triangles(p, s, level);
        let exact_faces = faces.iter().map(|f| f.map(exact)).collect::<Vec<_>>();
        if id == "sh037" {
            result[lod] = opposite(other, start, &exact_faces)?;
            continue;
        }
        let nominee = match id {
            "sh013" | "sh014" => [[43, 96], [1581, 193]][level],
            _ => *p
                .opposite
                .get(level)
                .ok_or("no opposite mesh measurement")?,
        };
        let (i, face, _, d) = if id == "sh013" {
            let [i, f] = nominee;
            let (_, face, q, d) = farthest(&index(&faces), &faces, &other[i..=i], [0, f])?;
            (i, face, q, d)
        } else {
            farthest(&index(&faces), &faces, other, nominee)?
        };
        let lod = if level == 1 && matches!(id, "sh013" | "sh014") {
            "native"
        } else {
            lod
        };
        if id == "sh018" || id == "sh020" {
            let d2 = mesh::distance(&exact(other[i]), &exact_faces[face]);
            let m = crate::original::metres(Q::new(d2.0, d2.1 * scale() * scale()))?;
            if (d - m).abs() > 1e-12 {
                return Err("incorrect distance to reported face".into());
            }
        }
        let lower = (d * 1000.) as i64 - 1;
        surface::verify_lower(&exact(other[i]), scale(), lower.into(), &exact_faces)?;
        result[lod] = json!({"mandatoryOppositeSourceVertex":start+i,"nearestFace":face,"sampledMetres":d,"strictLowerMillimetres":lower});
    }
    if id == "sh041" {
        for key in ["detailed", "native"] {
            let v = &mut result[key];
            v["oppositeSourceVertex"] = v
                .as_object_mut()
                .ok_or("missing distance")?
                .remove("mandatoryOppositeSourceVertex")
                .ok_or("missing vertex")?;
        }
    }
    Ok(result)
}
pub(super) fn grid(face: Face) -> crate::Triangle {
    face.map(|p| p.map(|x| Z::from((x * 1048576.).round_ties_even() as i64)))
}
pub(super) fn authored(
    s: &Source,
    start: usize,
    k: usize,
    tree: &mesh::Index,
    target: i64,
) -> ResultOf<i64> {
    let ids = &s.groups[k];
    let mut fan = vec![];
    let mut local = vec![];
    for t in &s.faces[start..] {
        if ids.binary_search(&t[0]).is_err() {
            continue;
        }
        let [a, b, c] = t.map(|i| {
            ids.binary_search(&i)
                .map_err(|_| "crossing authored support")
        });
        local.push([a?, b?, c?]);
        fan.push(grid(t.map(|v| s.cloud[v])));
    }
    surface::certify(
        &ids.iter().map(|&i| exact(s.cloud[i])).collect::<Vec<_>>(),
        scale(),
        &local,
    )?;
    surface::full_upper(tree, fan, target)
        .to_i64()
        .ok_or("bad upper".into())
}
pub(super) fn fit(
    id: &str,
    p: &Plan,
    s: &Source,
    pieces: &[Piece],
    samples_only: bool,
) -> ResultOf<Value> {
    let mut targets = json!({});
    let adaptive = matches!(id, "sh036" | "sh041");
    let samples = (0..pieces.len())
        .map(|k| samples::exposed(pieces, k))
        .collect::<Vec<_>>();
    let mut rows = s
        .labels
        .iter()
        .zip(&samples)
        .map(
            |(label, pts)| json!({"piece":label,"exposedSamples":pts.len(),"sourceComparisons":{}}),
        )
        .collect::<Vec<_>>();
    let mut summary = json!({});
    for (level, lod) in ["detailed", p.domain.as_str()].into_iter().enumerate() {
        let faces = triangles(p, s, level);
        let exact_faces = faces.iter().map(|t| t.map(exact)).collect::<Vec<_>>();
        let tree = index(&faces);
        let depth = if adaptive { 8 } else { 6 };
        let target = if adaptive {
            let mut estimate = 0_f64;
            for part in pieces {
                for &face in &part.fan {
                    let samples = split(face)
                        .into_iter()
                        .flat_map(split)
                        .map(|[a, b, c]| from_fn(|i| (a[i] + b[i] + c[i]) / 3.));
                    for v in samples {
                        estimate = estimate.max(tree.hit(v).0)
                    }
                }
                for v in &part.points {
                    let mut q = [0.; 3];
                    for (axis, component) in v.iter().enumerate() {
                        q[axis] = Q::new(component.clone(), scale())
                            .to_f64()
                            .ok_or("invalid coordinate")?
                    }
                    estimate = estimate.max(tree.hit(q).0)
                }
            }
            (estimate.sqrt() * 1000.).ceil() as i64 + 45
        } else {
            p.targets[level]
        };
        targets[lod] = json!(target);
        let strict = if id == "sh037" {
            Some(mesh::Index::new(faces.iter().copied().map(grid).collect())?)
        } else {
            None
        };
        let mut ranked = vec![];
        let mut upper = 0;
        for (k, part) in pieces.iter().enumerate() {
            let mm = if samples_only {
                0
            } else if let Some(t) = &strict {
                authored(s, p.levels[0][1] + p.levels[1][1], k, t, p.targets[level])?
            } else {
                upper::replay(
                    &tree,
                    &faces,
                    target,
                    &part.fan,
                    p.facets.get(&(2 * k + level)).map_or(&[], Vec::as_slice),
                    depth,
                )
            };
            upper = upper.max(mm);
            let mut row = Value::Null;
            if !samples[k].is_empty() {
                let pts = samples[k].iter().map(|s| s.point).collect::<Vec<_>>();
                let (i, face, q, d) = farthest(
                    &tree,
                    &faces,
                    &pts,
                    p.nominees[2 * k + level].ok_or("missing surface nomination")?,
                )?;
                row = json!({"metres":d,"beyondPaddingMetres":(d-RADIUS).max(0.),"point":pts[i],"closestPoint":q,"face":face});
                ranked.push((d, k, i));
            }
            rows[k]["sourceComparisons"][lod] =
                json!({"largestExposedSample":row,"fullPieceSurfaceUpperMillimetres":mm});
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut proof = vec![];
        let sable = id == "sh012";
        for &(d, k, i) in ranked.iter().take(if sable { 6 } else { 2 }) {
            let sample = &samples[k][i];
            let lower = (d * 1000.) as i64 - 1;
            if let Err(e) = sample.certify(pieces, k, &exact_faces, lower) {
                if sable {
                    continue;
                }
                return Err(e);
            }
            let row = &mut rows[k]["sourceComparisons"][lod]["largestExposedSample"];
            let ids = sample
                .face
                .iter()
                .map(|pt| {
                    s.groups[k]
                        .iter()
                        .find(|&&v| s.cloud[v] == *pt)
                        .ok_or("missing support vertex")
                })
                .collect::<Result<Vec<_>, _>>()?;
            row["certifiedLowerMillimetres"] = json!(lower);
            row["supportFacetGlobalVertices"] = json!(ids);
            row["supportFacetWeightNumeratorsOver12"] = json!(sample.weights);
            proof.push(json!({"piece":s.labels[k],"value":row}));
            if proof.len() == if id == "sh041" { 1 } else { 2 } {
                break;
            }
        }
        if proof.len() != if id == "sh041" { 1 } else { 2 } {
            return Err("too few witnesses".into());
        }
        let k = ranked[0].1;
        let first = &rows[k]["sourceComparisons"][lod]["largestExposedSample"];
        summary[lod] = if id == "sh041" {
            json!({"piece":s.labels[k],"largestCertifiedExposedSample":first,"fullUpperMillimetres":upper})
        } else if samples_only {
            json!({"largestSample":first})
        } else if sable {
            json!({"largestSample":{"piece":s.labels[k],"value":first},"independentExposedWitnesses":proof,"fullUpperMillimetres":upper})
        } else {
            json!({"largestSample":first,"fullUpperMillimetres":upper})
        };
    }
    if id == "sh041" || samples_only {
        for r in &mut rows {
            let old = r
                .as_object_mut()
                .ok_or("bad row")?
                .remove("sourceComparisons")
                .ok_or("missing comparisons")?;
            for key in ["detailed", "native"] {
                let a = &old[key];
                if samples_only {
                    r["sourceComparisons"][key] =
                        json!({"largestExposedSample":a["largestExposedSample"]})
                } else {
                    r["comparisons"][key] = json!({"largestSample":a["largestExposedSample"],"fullUpperMillimetres":a["fullPieceSurfaceUpperMillimetres"]})
                }
            }
        }
    }
    if id == "sh041" {
        return Ok(
            json!({"hull":"SH041","roundingMetres":RADIUS,"refinementDepth":8,"refinementCutoffMillimetres":targets,"summary":summary,"pieces":rows}),
        );
    }
    if id == "sh036" {
        return Ok(
            json!({"hull":"SH036","nominalPaddingMetres":RADIUS,"refinementDepth":8,"refinementCutoffMillimetres":targets,"samplesOnly":samples_only,"summary":summary,"pieces":rows}),
        );
    }
    Ok(
        json!({"hull":id.to_uppercase(),"nominalPaddingMetres":RADIUS,"summary":summary,"pieces":rows}),
    )
}
fn sable(p: &Plan, s: &Source) -> ResultOf<Value> {
    let mut result = json!({});
    for (level, lod) in ["detailed", "native"].into_iter().enumerate() {
        let (faces, weights) = if level == 0 {
            (&s.faces[..4496], vec![[12, 0, 0], [0, 12, 0], [0, 0, 12]])
        } else {
            (
                &s.faces[4496..],
                (0..=12)
                    .flat_map(|a| (0..=12 - a).map(move |b| [a, b, 12 - a - b]))
                    .collect(),
            )
        };
        let target = triangles(p, s, 1 - level);
        let mut points = Vec::with_capacity(faces.len() * weights.len());
        for f in faces {
            for w in &weights {
                points.push(std::array::from_fn(|j| {
                    (0..3)
                        .map(|i| s.cloud[f[i]][j] * f64::from(w[i]))
                        .sum::<f64>()
                        / 12.
                }))
            }
        }
        // Preserve the first published witness when symmetric faces tie.
        let nominated = if level == 0 {
            [4403 * 3 + 2, 15]
        } else {
            [22 * 91 + 37, 310]
        };
        let (i, nearest, _, distance) = farthest(&index(&target), &target, &points, nominated)?;
        let face = i / weights.len();
        let ids = faces[face];
        let w = weights[i % weights.len()];
        let num =
            std::array::from_fn(|j| (0..3).map(|k| &exact(s.cloud[ids[k]])[j] * w[k]).sum::<Z>());
        let lower = (distance * 1000.) as i64 - 1;
        let scaled = target
            .iter()
            .map(|f| f.map(|v| exact(v).map(|x| x * 12)))
            .collect::<Vec<_>>();
        surface::verify_lower(&num, scale() * 12, lower.into(), &scaled)?;
        result[lod] = json!({"sourceFace":face,"globalVertexIds":ids,"weightNumeratorsOver12":w,"oppositeNearestFace":nearest,"sampledMetres":distance,"strictLowerMillimetres":lower});
    }
    Ok(result)
}
