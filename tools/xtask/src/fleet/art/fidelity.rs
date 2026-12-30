use super::*;
use prepare::rebuild::Section;

pub(super) fn solid(
    section: &Section,
    scale: f64,
    positive: bool,
    torus: bool,
) -> Result<Vec<Point>> {
    let vertices = section
        .points()?
        .into_iter()
        .map(|v| v.map(|x| x * scale))
        .collect::<Vec<_>>();
    if Section::solid(&vertices, &section.faces, if torus { 0 } else { 2 })? <= 0. && positive {
        return Err("inverted solid".into());
    }
    Ok(vertices)
}
pub(super) fn materials(s: &Section) -> Result<BTreeSet<usize>> {
    s.materials.iter().map(index).collect()
}
pub(super) fn report(pack: &Pack) -> Result<Value> {
    if pack.collision() || pack.key == "sh066" {
        return collision(pack);
    }
    let original = &pack.resource["nativeDesign"];
    let reduced = &pack.candidate["nativeCandidate"];
    let owners = array(&pack.owners["models"]["nativeDesign"]["parts"])?;
    let parts = array(&pack.candidate["parts"])?;
    let faces = &pack.policy["faces"];
    let project = pack.policy.get("changed").is_none();
    let mut retained = BTreeMap::new();
    let mut omitted = BTreeSet::new();
    if project {
        for id in array(&pack.candidate["omittedBlindWellParts"])? {
            if !omitted.insert(index(id)?) {
                return Err("duplicate omitted well".into());
            }
        }
    }
    for (i, part) in parts.iter().enumerate() {
        let id = if project {
            index(&part["originalPartIndex"])?
        } else {
            i
        };
        if omitted.contains(&id) || retained.insert(id, part).is_some() {
            return Err("repeated candidate part".into());
        }
    }
    if pack.policy["partCount"] != owners.len()
        || retained.len() + omitted.len() != owners.len()
        || index(&faces[2])? == 0
        || index(&faces[2])? > 512
    {
        return Err("changed candidate part count or face budget".into());
    }
    let reference = |m: &Value| {
        let v = Mesh::new(m, pack.scale)?;
        fit::tree(&v.points, &v.triangles)
    };
    let old_tree = reference(original)?;
    let new_tree = reference(reduced)?;
    let mut maxima = [0; 2];
    let mut fixed = 0;
    let mut collars = 0;
    let mut depths = json!({});
    let extra = matches!(pack.key, "sh060" | "sh061");
    let mut rows = vec![];
    for (i, owner) in owners.iter().enumerate() {
        let before = Section::extract(original, owner)?;
        let torus = pack.key == "sh061" && owner["creatorMethod"] == "Mesh.torus / Mesh.raw";
        let a = solid(&before, pack.scale, project, torus)?;
        let mut row = json!({"index":i,"name":owner["name"]});
        if omitted.contains(&i) {
            if owner["creatorMethod"] != "Mesh.well" {
                return Err("omitted non-well".into());
            }
            let reverse = fit::upper(&a, &before.faces, &new_tree, 1000, true)?;
            maxima[1] = maxima[1].max(reverse);
            if extra {
                depths[i.to_string()] = well_depth(&before, pack)?;
            }
            row["mode"] = json!(match pack.key {
                "sh060" => "omitted independent inboard pod blind well",
                "sh061" => "omitted independent inboard blind well",
                _ => "omitted independent shallow well",
            });
            row["verifiedUpperMillimetres"] = json!({"archiveToCandidate":reverse});
        } else {
            let part = *retained.get(&i).ok_or("unaccounted part")?;
            let after = Section::extract(reduced, part)?;
            let b = solid(&after, pack.scale, project, torus)?;
            if materials(&after)? != materials(&before)?
                || !project && part["name"] != owner["name"]
            {
                return Err("changed part appearance or identity".into());
            }
            let changed = if project {
                row["mode"] = part["mode"].clone();
                part["mode"] != "original"
            } else {
                row["originalFaces"] = json!(before.faces.len());
                row["candidateFaces"] = json!(after.faces.len());
                array(&pack.policy["changed"])?.iter().any(|v| v == i)
            };
            if changed == (before == after) {
                return Err(format!("invalid resampling declaration {i}").into());
            }
            let (forward, reverse) = if !changed {
                fixed += 1;
                (0, 0)
            } else if project {
                if torus {
                    collars += 1;
                    if part["mode"] != "resampled original toroidal rings"
                        || collar::reduce(&before)? != after
                    {
                        return Err("changed collar projection".into());
                    }
                } else if owner["creatorMethod"] != "Hull.loft / Hull.solid"
                    || part["mode"] != "resampled original longitudinal stations"
                    || !a.len().is_multiple_of(12)
                    || !a.iter().step_by(3).eq(b.iter())
                {
                    return Err("changed ring station".into());
                }
                (
                    fit::upper(&b, &after.faces, &old_tree, 1000, true)?,
                    fit::upper(&a, &before.faces, &new_tree, 1000, true)?,
                )
            } else if pack.key == "sh048" {
                (
                    fit::fixed(&b, &after.faces, &fit::tree(&a, &before.faces)?, 500)?,
                    fit::fixed(&a, &before.faces, &fit::tree(&b, &after.faces)?, 500)?,
                )
            } else {
                (
                    fit::upper(&b, &after.faces, &fit::tree(&a, &before.faces)?, 500, false)?,
                    fit::upper(&a, &before.faces, &fit::tree(&b, &after.faces)?, 500, false)?,
                )
            };
            maxima[0] = maxima[0].max(forward);
            maxima[1] = maxima[1].max(reverse);
            row["verifiedUpperMillimetres"] =
                json!({"candidateToArchive":forward,"archiveToCandidate":reverse});
        }
        rows.push(row);
    }
    let mut result =
        json!({"originalArchivedNativeFaces":faces[1],"candidateNativeFaces":faces[2]});
    if project {
        result["fixedParts"] = json!(fixed);
        result["resampledParts"] = json!(parts.len() - fixed - collars);
        if pack.key == "sh061" {
            result["resampledCollars"] = json!(collars);
        }
        result["omittedBlindWellParts"] = json!(omitted.len());
        if extra {
            result["omittedWellDepths"] = depths;
            detail_bounds(pack, &mut result, maxima)?;
        } else {
            result["fullUpperMillimetres"] =
                json!({"candidateToArchive":maxima[0],"archiveToCandidate":maxima[1]});
        }
    } else {
        result["archiveWithin512FaceBudget"] = json!(false);
        result["nativeCandidateWithin512FaceBudget"] = json!(true);
    }
    result["parts"] = Value::Array(rows);
    Ok(result)
}

pub(super) fn silhouette(reference: &[Point], candidate: &[Point]) -> Result<Value> {
    let pts = reference
        .iter()
        .chain(candidate)
        .copied()
        .map(routes::exact)
        .collect::<Result<Vec<_>>>()?;
    projection(&pts, reference.len())
}
fn projection(pts: &[crate::contact::Point], split: usize) -> Result<Value> {
    use crate::contact;
    use num_bigint::BigInt;
    let scale = contact::scale(pts.iter());
    let vertices = pts
        .iter()
        .map(|p| contact::integer(p, &scale))
        .collect::<Vec<_>>();
    let (a, b) = vertices.split_at(split);
    // Round the exact squared displacement outwards, including sub-millimetre offsets.
    let distance = |i: usize, j: usize, x: i32, y: i32| -> Result<u64> {
        let edge = |points: &[crate::mesh::Point]| {
            points
                .iter()
                .map(|p| &p[i] * x + &p[j] * y)
                .max()
                .ok_or("empty silhouette")
        };
        let delta: BigInt = (edge(a)? - edge(b)?) * 1000;
        let den = &scale * &scale * (x * x + y * y);
        let num = &delta * &delta;
        let lower = (&num / &den).sqrt();
        let more = &lower * &lower * &den < num;
        Ok(lower.to_u64().ok_or("offset overflow")? + u64::from(more))
    };
    let mut views = json!({});
    for (name, i, j) in [("xy", 0, 1), ("xz", 0, 2), ("yz", 1, 2)] {
        let mut peak = 0;
        for (x, y) in [
            (1, 0),
            (2, 1),
            (1, 1),
            (1, 2),
            (0, 1),
            (-1, 2),
            (-1, 1),
            (-2, 1),
        ] {
            peak = peak.max(distance(i, j, x, y)?).max(distance(i, j, -x, -y)?);
        }
        views[name] = json!(peak);
    }
    let mut axes = vec![];
    for i in 0..3 {
        axes.push([distance(i, i, -1, 0)?, distance(i, i, 1, 0)?]);
    }
    Ok(
        json!({"axisExtremaAbsoluteDeltaMillimetres":axes,"maxSampledSilhouetteOffsetMillimetres":views}),
    )
}

fn collision(pack: &Pack) -> Result<Value> {
    let old = &pack.resource["nativeDesign"];
    let new = &pack.candidate["nativeCandidate"];
    let original = array(&pack.owners["models"]["nativeDesign"]["parts"])?;
    let parts = array(&pack.candidate["parts"])?;
    if original.len() != parts.len() {
        return Err("changed part count".into());
    }
    let archive = Mesh::new(old, pack.scale)?;
    let candidate = Mesh::new(new, pack.scale)?;
    let detailed = Mesh::new(&pack.resource["design"], pack.scale)?;
    let high = fit::tree(&detailed.points, &detailed.triangles)?;
    let from = fit::tree(&archive.points, &archive.triangles)?;
    let to = fit::tree(&candidate.points, &candidate.triangles)?;
    let arc = pack.key == "sh066";
    let mut gaps = json!({});
    let mut maxima = [0; 2];
    let mut count = 0;
    let mut rows = vec![];
    for (i, (part, replacement)) in original.iter().zip(parts).enumerate() {
        let a = Section::extract(old, part)?;
        let b = Section::extract(new, replacement)?;
        let before = solid(&a, pack.scale, true, false)?;
        let after = solid(&b, pack.scale, true, false)?;
        if part["name"] != replacement["name"] || materials(&a)? != materials(&b)? {
            return Err("changed part identity or material".into());
        }
        if arc {
            if part["index"] != i
                || replacement["index"] != i
                || (a == b) != matches!(i, 2 | 3 | 4 | 5 | 7 | 8 | 11)
            {
                return Err("changed arc ownership".into());
            }
            if part["name"] == "open curved loop" {
                let detail = Section::extract(
                    &pack.resource["design"],
                    &pack.owners["models"]["design"]["parts"][0],
                )?;
                gaps = json!({"archiveNative":rabbit::gap(&a,8)?,"candidateNative":rabbit::gap(&b,4)?,"detailed":rabbit::gap(&detail,12)?});
                if gaps["archiveNative"] != gaps["candidateNative"] {
                    return Err("cap separation changed".into());
                }
            }
        }
        let (forward, reverse) = if a == b {
            count += 1;
            (0, 0)
        } else if arc {
            (
                fit::upper(&after, &b.faces, &fit::tree(&before, &a.faces)?, 625, true)?,
                fit::upper(&before, &a.faces, &fit::tree(&after, &b.faces)?, 625, true)?,
            )
        } else {
            (
                fit::upper(&after, &b.faces, &from, 1000, true)?,
                fit::upper(&before, &a.faces, &to, 1000, true)?,
            )
        };
        maxima[0] = maxima[0].max(forward);
        maxima[1] = maxima[1].max(reverse);
        rows.push(json!({"partIndex":i,"name":part["name"],"exactVerticesFacesMaterialsAndUV":a==b,"boundsMillimetres":{"candidateToArchive":forward,"archiveToCandidate":reverse}}));
    }
    let bound = |m: &Mesh, t| fit::upper(&m.points, &m.triangles, t, 1000, true);
    let mut result = json!({"exactParts":count,"allParts":rows.len(),
        "silhouette":{"directionsPerOrthographicView":16,"againstArchivedNative":silhouette(&archive.points,&candidate.points)?,"againstDetailed":silhouette(&detailed.points,&candidate.points)?},
        "fullUpperMillimetres":{"candidateToArchive":maxima[0],"archiveToCandidate":maxima[1],"candidateToDetailed":bound(&candidate,&high)?,"detailedToCandidate":bound(&detailed,&to)?},
        "archivedOriginalComparisonUpperMillimetres":{"archiveNativeToDetailed":bound(&archive,&high)?,"detailedToArchivedNative":bound(&detailed,&from)?},"parts":rows});
    if arc {
        result.as_object_mut().ok_or("report")?.shift_insert(
            2,
            "arcEndcapLateralSeparationLowerMillimetres".into(),
            gaps,
        );
    }
    Ok(result)
}

pub(super) fn decimal(v: f64) -> Result<Rational> {
    let s = v.to_string();
    let exp = s.split_once('.').map_or(0, |(_, tail)| tail.len());
    Ok(Rational::new(
        s.replace('.', "").parse()?,
        num_bigint::BigInt::from(10).pow(exp.try_into()?),
    ))
}
fn ratio(pack: &Pack) -> Result<Rational> {
    let r = &pack.policy["ratio"];
    Ok(Rational::new(index(&r[0])?.into(), index(&r[1])?.into()))
}
fn well_depth(section: &Section, pack: &Pack) -> Result<Value> {
    let p = section.points()?;
    if p.len() != 12 {
        return Err("changed well shape".into());
    }
    let scale = ratio(pack)? * num_bigint::BigInt::from(1000);
    let mut depths = vec![];
    for (a, b) in p[..4].iter().zip(&p[8..]) {
        let mut squared = Rational::from_integer(0.into());
        for i in 0..3 {
            let d = (decimal(a[i])? - decimal(b[i])?) * &scale;
            squared += &d * &d;
        }
        if squared.numer() == &0.into() {
            return Err("missing well depth".into());
        }
        let lower = squared.to_integer().sqrt();
        depths.push(
            lower.to_u64().ok_or("well overflow")?
                + u64::from(&lower * &lower * squared.denom() < *squared.numer()),
        );
    }
    Ok(json!({"mouthToFloorUpperMillimetres":depths}))
}
fn detail_bounds(pack: &Pack, result: &mut Value, maxima: [i64; 2]) -> Result<()> {
    let models = [
        &pack.resource["nativeDesign"],
        &pack.candidate["nativeCandidate"],
        &pack.resource["design"],
    ];
    let scale = ratio(pack)?;
    let [archive, candidate, detail] = models.map(|m| Mesh::new(m, pack.scale));
    let (a, b, c) = (archive?, candidate?, detail?);
    let bound = |src: &Mesh, dst: &Mesh| {
        fit::upper(
            &src.points,
            &src.triangles,
            &fit::tree(&dst.points, &dst.triangles)?,
            1000,
            true,
        )
    };
    let compare = |idx: usize| -> Result<Value> {
        let reference = array(&models[idx]["vertices"])?;
        let pts = reference
            .iter()
            .chain(array(&models[1]["vertices"])?)
            .map(|v| {
                let [x, y, z] = point(v)?.map(decimal);
                Ok([x? * &scale, y? * &scale, z? * &scale])
            })
            .collect::<Result<Vec<_>>>()?;
        projection(&pts, reference.len())
    };
    let old = compare(0)?;
    if old["axisExtremaAbsoluteDeltaMillimetres"] != json!([[0, 0], [0, 0], [0, 0]]) {
        return Err("moved archived extrema".into());
    }
    result["silhouette"] = json!({"directionsPerOrthographicView":16,"againstArchivedNative":old,"againstDetailed":compare(2)?});
    result["fullUpperMillimetres"] = json!({"candidateToArchive":maxima[0],"archiveToCandidate":maxima[1],"candidateToDetailed":bound(&b,&c)?,"detailedToCandidate":bound(&c,&b)?});
    result["archivedOriginalComparisonUpperMillimetres"] =
        json!({"archivedNativeToDetailed":bound(&a,&c)?,"detailedToArchivedNative":bound(&c,&a)?});
    Ok(())
}
