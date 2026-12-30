use super::*;
use crate::contact;
use num_bigint::BigInt as Z;

pub(super) fn exact(p: Point) -> Result<contact::Point> {
    let [x, y, z] = p.map(|v| Rational::from_float(v).ok_or("non-finite point"));
    Ok([x?, y?, z?])
}
fn measure(pack: &Pack, reduced: bool) -> Result<Value> {
    let mut a = pack.assembly(reduced)?;
    let arc = pack.key == "sh066";
    let collar = pack.key == "sh061";
    if arc || collar {
        rabbit::spans(pack, &mut a, reduced)?;
    }
    let record = pack.file(if collar {
        if reduced {
            "candidate-sector-support.json"
        } else {
            "archive-sector-support.json"
        }
    } else if arc {
        if reduced {
            "CANDIDATE-ROUTES.json"
        } else {
            "ARCHIVE-ROUTES.json"
        }
    } else if reduced {
        "candidate-support.json"
    } else {
        "ARCHIVE-SUPPORT-PREFLIGHT.json"
    })?;
    if collar {
        if record["pieces"] != json!(a.slots.iter().map(|(name, _)| name).collect::<Vec<_>>()) {
            return Err("changed collar support order".into());
        }
    } else if arc {
        if record["supportCount"] != a.slots.len() {
            return Err("wrong arc count".into());
        }
    } else if pack.collision() {
        let labels = a
            .slots
            .iter()
            .enumerate()
            .map(|(i, (name, n))| format!("{i:03} {name}[{n}]"))
            .collect::<Vec<_>>();
        if record["sourceScaleRatio"] != pack.policy["ratio"]
            || record["coordinateUnits"] != "metres"
            || record["groups"] != json!(labels)
        {
            return Err("wrong support calibration or labels".into());
        }
    } else if record[if pack.key == "sh048" {
        "coordinateScale"
    } else {
        "scale"
    }] != pack.policy["ratio"]
    {
        return Err("wrong route scale".into());
    }
    if pack.key == "sh060"
        && record["groups"]
            != json!(
                a.slots
                    .iter()
                    .enumerate()
                    .map(|(i, (name, n))| format!("{i:03} {name}[{n}]"))
                    .collect::<Vec<_>>()
            )
    {
        return Err("changed Wombat route support order".into());
    }
    guards(&a, &record, true)
}
pub(super) fn guards(a: &Assembly, record: &Value, check: bool) -> Result<Value> {
    let points = a
        .points
        .iter()
        .copied()
        .map(exact)
        .collect::<Result<Vec<_>>>()?;
    let mut result = json!({});
    for r in array(&record["routes"])? {
        let mut sweep = array(&r["triangle"])?
            .iter()
            .map(|v| exact(point(v)?))
            .collect::<Result<Vec<_>>>()?;
        let travel = exact(point(&r["travel"])?)?;
        if sweep.len() != 3 || array(&r["axes"])?.len() != a.slots.len() {
            return Err("invalid sweep".into());
        }
        for i in 0..3 {
            sweep.push(std::array::from_fn(|j| &sweep[i][j] - &travel[j]))
        }
        let scale = contact::scale(points.iter().chain(&sweep));
        let obstacle = sweep
            .iter()
            .map(|p| contact::integer(p, &scale))
            .collect::<Vec<_>>();
        let mut worst = i64::MAX;
        for (i, axis) in array(&r["axes"])?.iter().enumerate() {
            let axis: [i64; 3] = serde_json::from_value(axis.clone())?;
            let piece = a
                .members(i)
                .iter()
                .map(|&j| contact::integer(&points[j], &scale))
                .collect::<Vec<_>>();
            let mm = contact::clearance(&piece, &obstacle, &axis.map(Z::from), &scale)?
                .to_i64()
                .ok_or("clearance overflow")?;
            worst = worst.min(mm);
        }
        let name = string(&r["name"])?;
        if worst <= 100
            || (check && r["clearanceMillimetres"] != worst)
            || result.get(name).is_some()
        {
            return Err(format!("changed route {name} ({worst})").into());
        }
        result[name] = json!(worst);
    }
    if result.as_object().is_none_or(|r| r.len() != 7) {
        return Err("incomplete probes".into());
    }
    Ok(result)
}
pub(super) fn report(pack: &Pack) -> Result<Value> {
    if matches!(pack.key, "sh060" | "sh061") {
        pack.check(false)?;
        let old = measure(pack, false)?;
        let new = measure(pack, true)?;
        if old != new {
            return Err("changed guarded routes".into());
        }
        return if pack.key == "sh061" {
            saiga(pack, old, new)
        } else {
            wombat(pack, old, new)
        };
    }
    if pack.key == "sh066" {
        pack.check(false)?;
        return Ok(json!({"archive":measure(pack,false)?,"candidate":measure(pack,true)?}));
    }
    if pack.collision() {
        pack.check(false)?;
        let old = measure(pack, false)?;
        let new = measure(pack, true)?;
        if old != new {
            return Err("changed clearance".into());
        }
        let f = &pack.policy["faces"];
        return Ok(
            json!({"archivedVisibleNativeRoutesMillimetres":old,"exportedCollisionRoutesMillimetres":new,"exportedFacesCovered":{"detailed":f[0],"collision":f[2]},"sourceJoints":joints(pack)?}),
        );
    }
    Ok(
        json!({"detailedWithArchivedNative":measure(pack,false)?,"detailedWithCandidateNative":measure(pack,true)?}),
    )
}

fn seriema_joints() -> Value {
    let mut fixtures = json!({
        "blade-to-main-body":{"pointMetres":[0.09,-1.119,0.871],"parts":[["vertical blade rail",1],["body primary pressure envelope",1]]},
        "cockpit-crossmember-to-glazing":{"pointMetres":[0.193,2.071,5.923],"parts":[["cockpit connected structural crossmember",1],["cockpit glazing envelope",1]]}
    });
    for (side, x, n) in [("port", -1.833, 1), ("starboard", 1.833, 2)] {
        fixtures[format!("{side}-forward-exterior-bracket")] = json!({"pointMetres":[x,-2.806,6.579],"parts":[["explicit military mount upright",n],["explicit military mount longitudinal member",n]]});
    }
    fixtures
}

fn hits(mesh: &Value, parts: &Value, part: &Value, q: &contact::Point) -> Result<[usize; 2]> {
    let owner = array(parts)?
        .iter()
        .filter(|p| p["name"] == part[0])
        .nth(index(&part[1])?.checked_sub(1).ok_or("missing ordinal")?)
        .ok_or("joint has no owner")?;
    let section = prepare::rebuild::Section::extract(mesh, owner)?;
    let points = section
        .points()?
        .into_iter()
        .map(exact)
        .collect::<Result<Vec<_>>>()?;
    let scale = contact::scale(points.iter().chain([q]));
    let vertices = points
        .iter()
        .map(|p| contact::integer(p, &scale))
        .collect::<Vec<_>>();
    let faces = section
        .faces
        .iter()
        .map(|f| f.map(|i| vertices[i].clone()))
        .collect::<Vec<_>>();
    Ok(contact::inside(&contact::integer(q, &scale), &faces)?)
}

fn joints(pack: &Pack) -> Result<Value> {
    let mut rows = if pack.key == "sh063" {
        seriema_joints()
    } else {
        pack.file("ORIGINAL-JOINTS.json")?
    };
    let label = if pack.policy["candidate"] == "GENERATED-COLLISION.json" {
        "generatedCollision"
    } else {
        "archivedCollision"
    };
    let owners = &pack.owners["models"];
    for row in rows.as_object_mut().ok_or("invalid joints")?.values_mut() {
        let q = exact(point(&row["pointMetres"])?)?;
        let mut counts = json!({});
        for (name, mesh, parts) in [
            (
                "detailed",
                &pack.resource["design"],
                &owners["design"]["parts"],
            ),
            (
                "archivedVisibleNative",
                &pack.resource["nativeDesign"],
                &owners["nativeDesign"]["parts"],
            ),
            (
                label,
                &pack.candidate["nativeCandidate"],
                &pack.candidate["parts"],
            ),
        ] {
            counts[name] = json!(
                array(&row["parts"])?
                    .iter()
                    .map(|part| hits(mesh, parts, part, &q))
                    .collect::<Result<Vec<_>>>()?
            );
        }
        if pack.key != "sh063" && encode_line(&counts)? != encode_line(&row["hitCountsAboveBelow"])?
        {
            return Err("changed joint result".into());
        }
        row["hitCountsAboveBelow"] = counts;
    }
    Ok(rows)
}

fn source_hits(pack: &Pack, p: Point, names: &[&str]) -> Result<Value> {
    let mut counts = json!({});
    let q = exact(p)?;
    let models = &pack.owners["models"];
    for (name, model, parts) in [
        (
            "detailed",
            &pack.resource["design"],
            &models["design"]["parts"],
        ),
        (
            "archivedNative",
            &pack.resource["nativeDesign"],
            &models["nativeDesign"]["parts"],
        ),
        (
            "candidateNative",
            &pack.candidate["nativeCandidate"],
            &pack.candidate["parts"],
        ),
    ] {
        let mut result = json!({});
        for part in array(parts)? {
            let label = string(&part["name"])?;
            if names.contains(&label) {
                result[label] = json!(hits(model, parts, &json!([label, 1]), &q)?);
            }
        }
        if result.as_object().is_none_or(|r| r.len() != names.len()) {
            return Err("missing joint".into());
        }
        counts[name] = if names.len() == 1 {
            result.take()[names[0]].clone()
        } else {
            result
        };
    }
    Ok(json!({"pointSourceUnits":p,"hitCountsAboveBelow":counts}))
}
fn wombat(pack: &Pack, old: Value, new: Value) -> Result<Value> {
    let mut rows = json!({});
    rows["cockpit-crossmember-to-glazing"] = source_hits(
        pack,
        [0.021, 0.479, -0.291],
        &[
            "cockpit connected structural crossmember",
            "cockpit glazing envelope",
        ],
    )?;
    for (side, x, n) in [("port", -0.947, 0), ("starboard", 0.947, 1)] {
        for (edge, y, j) in [("lower", -0.463, 0), ("upper", 0.103, 1)] {
            rows[format!("{side}-{edge}-frame-corner")] = source_hits(
                pack,
                [x, y, 0.581],
                &[
                    &format!("dock lateral structural member {n}"),
                    &format!("dock transverse structural member {j}"),
                ],
            )?;
        }
    }
    let f = &pack.policy["faces"];
    Ok(
        json!({"detailedWithArchivedNative":old,"detailedWithCandidateNative":new,"bundledFaceCoverage":{"detailed":f[0],"candidate":f[2]},"sourceJoints":rows}),
    )
}
fn saiga(pack: &Pack, old: Value, new: Value) -> Result<Value> {
    let mut a = pack.assembly(true)?;
    let data = rabbit::spans(pack, &mut a, true)?;
    let pairs = data.as_chunks::<2>().0;
    let mut overlap = 0;
    for &[left, right] in pairs {
        if right != u8::MAX {
            if left < 56
                || left >= right
                || right >= 72
                || (left - 56) / 8 != (right - 56) / 8
                || !matches!(right - left, 1 | 7)
            {
                return Err("invalid sector overlap".into());
            }
            overlap += 1;
        }
    }
    let mut coverage = json!({});
    for (key, source, start, expected) in [
        ("detailed", &pack.resource["design"], 0, 2304),
        (
            "candidateNative",
            &pack.candidate["nativeCandidate"],
            a.split,
            128,
        ),
    ] {
        let mesh = Mesh::new(source, pack.scale)?;
        let total = mesh
            .triangles
            .iter()
            .filter(|face| {
                pairs[face[0] + start].iter().any(|&slot| {
                    (56..72).contains(&slot)
                        && face.iter().all(|&i| pairs[i + start].contains(&slot))
                })
            })
            .count();
        if total != expected || overlap != 256 {
            return Err("wrong collar coverage".into());
        }
        coverage[key] = json!(total);
    }
    let f = &pack.policy["faces"];
    Ok(
        json!({"collisionSupportGroups":a.slots.len(),"overlappingBoundaryVertices":overlap,"exportedFacesCovered":{"detailed":f[0],"candidateNative":f[2]},"exportedCollarFacesCovered":coverage,"archivedOriginalRoutesMillimetres":old,"exportedCandidateRoutesMillimetres":new,"centralWebBlockedControl":source_hits(pack,[0.017,0.037,0.005],&["radial connected support"])?}),
    )
}
