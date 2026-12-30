//! SH090 has a shared witness on each pair. SH096 and SH097 have separate
//! points on the original and reduced surfaces. Keep both ray tests.
use super::*;
use crate::Q;

#[derive(Deserialize)]
struct Record {
    contacts: Contacts,
    #[serde(rename = "routeClearanceMillimetres")]
    routes: Option<Independent>,
}
#[derive(Deserialize)]
struct Contacts {
    lost: Vec<Value>,
    unresolved: Vec<Value>,
    retained: Vec<Value>,
}
#[derive(Deserialize)]
struct Exact {
    #[serde(rename = "candidateSHA256")]
    candidate: String,
    #[serde(rename = "sourceMeshSHA256")]
    source: String,
    #[serde(rename = "retainedOriginalWitnesses")]
    witnesses: Vec<Shared>,
    #[serde(rename = "routeClearanceMillimetres")]
    routes: Independent,
}
#[derive(Deserialize)]
struct Shared {
    parts: Pair,
    names: [String; 2],
    #[serde(rename = "pointMetres")]
    point: Vertex,
    #[serde(rename = "exactRayHits")]
    hits: Hits,
}
#[derive(Deserialize)]
struct Hits {
    original: [Pair; 2],
    candidate: [Pair; 2],
}
#[derive(Deserialize)]
struct Distinct {
    parts: Pair,
    names: [String; 2],
    #[serde(rename = "archivedOverlap", alias = "archiveOverlap")]
    old: Ray,
    #[serde(rename = "candidateOverlap")]
    new: Ray,
}
#[derive(Deserialize)]
struct Ray {
    #[serde(rename = "pointMetres")]
    point: Vertex,
    #[serde(rename = "hitCountsAboveBelow")]
    hits: [Pair; 2],
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Measured {
    missing_measured_overlaps: Vec<Value>,
    additional_measured_overlaps: Vec<Value>,
    measured_candidate_overlaps: Vec<Bond>,
}
pub(super) type Independent = BTreeMap<String, BTreeMap<String, i64>>;
fn names(m: &Model, ids: Pair, expected: &[String; 2]) -> Result<()> {
    for (i, name) in ids.into_iter().zip(expected) {
        if m.parts.get(i).map(|p| &p.name) != Some(name) {
            return Err("changed creator pair identity".into());
        }
    }
    Ok(())
}
pub(super) fn load(
    h: &Hull,
    dir: &Path,
    p: &Profile,
    r: &Rules,
) -> Result<(Vec<Witness>, Independent)> {
    let record: Record = serde_json::from_slice(&fs::read(dir.join(
        if matches!(r.kind, Kind::Split | Kind::Shield) {
            "CANDIDATE-CONTACTS-AND-APERTURE.json"
        } else {
            "CANDIDATE-CONTACTS-AND-CLEARANCE.json"
        },
    ))?)?;
    let c = record.contacts;
    if !c.lost.is_empty() || !c.unresolved.is_empty() || c.retained.len() != r.overlaps.len() {
        return Err("lost or unresolved overlap".into());
    }
    let mut out = Vec::new();
    if r.kind == Kind::Exact {
        let exact: Exact = serde_json::from_slice(&fs::read(dir.join("EXACT-WITNESSES.json"))?)?;
        if exact.candidate != p.candidate
            || exact.source != "9a117e4f23f1ea6e7022cd4b3c8bb783c3745159ab117450683a7ed46f3299d5"
            || exact.witnesses.len() != 22
        {
            return Err("changed Elephant evidence".into());
        }
        for w in exact.witnesses {
            for model in &h.meshes[1..] {
                names(model, w.parts, &w.names)?
            }
            out.push(Witness {
                parts: w.parts,
                point_metres: w.point,
                second: None,
                hit_counts_above_below: w.hits.original,
                candidate_hit_counts_above_below: w.hits.candidate,
            });
        }
        return Ok((out, exact.routes));
    }
    if r.kind == Kind::Bay {
        let survey: Measured =
            serde_json::from_slice(&fs::read(dir.join("CANDIDATE-TOPOLOGY-SURVEY.json"))?)?;
        if !survey.missing_measured_overlaps.is_empty()
            || !survey.additional_measured_overlaps.is_empty()
            || survey
                .measured_candidate_overlaps
                .iter()
                .map(|row| row.parts)
                .collect::<BTreeSet<_>>()
                != r.overlaps
        {
            return Err("candidate overlap survey changed".into());
        }
    }
    for row in c.retained {
        let w: Distinct = serde_json::from_value(row)?;
        names(&h.meshes[2], w.parts, &w.names)?;
        names(&h.meshes[1], w.parts, &w.names)?;
        out.push(Witness {
            parts: w.parts,
            point_metres: w.old.point,
            second: Some(w.new.point),
            hit_counts_above_below: w.old.hits,
            candidate_hit_counts_above_below: w.new.hits,
        })
    }
    if matches!(r.kind, Kind::Shield | Kind::Split) {
        return Ok((out, BTreeMap::new()));
    }
    let routes = record.routes.ok_or("missing independent results")?;
    if routes.len() != 3
        || ["detailed", "archivedNative", "candidateNative"]
            .iter()
            .any(|k| !routes.contains_key(*k))
    {
        return Err("missing independent route level".into());
    }
    Ok((out, routes))
}

fn gap(left: &[Vertex], right: &[Vertex], axis: usize, scale: Q) -> Result<i64> {
    let edge = |points: &[Vertex], cmp: fn(&f64, &f64) -> std::cmp::Ordering| -> Result<Q> {
        let x = points
            .iter()
            .map(|v| v[axis])
            .min_by(cmp)
            .ok_or("empty part")?;
        Q::from_float(x).ok_or("non-finite bay edge".into())
    };
    let delta = edge(right, f64::total_cmp)? - edge(left, |a, b| b.total_cmp(a))?;
    Ok((delta * scale * Z::from(1000)).to_integer().try_into()?)
}

fn wisent(id: &str, h: &Hull, old: &Source, new: &Source) -> Result<i64> {
    let [_, a, b] = &h.meshes;
    let (num, den, expected) = if id == "sh096" {
        (152, 9, 7836)
    } else {
        (30400, 1863, 7760)
    };
    for (model, source) in [(a, old), (b, new)] {
        if model.parts.len() != 26 {
            return Err("changed Wisent body inventory".into());
        }
        let left = source.section(&model.parts[0], 2)?;
        let right = source.section(&model.parts[5], 2)?;
        if gap(
            left.points,
            right.points,
            0,
            Q::new(Z::from(num), Z::from(den)),
        )? != expected
        {
            return Err("changed bay separation".into());
        }
    }
    let mut changed = BTreeSet::new();
    for (i, (x, y)) in a.parts.iter().zip(&b.parts).enumerate() {
        let before = old.section(x, 2)?;
        let after = new.section(y, 2)?;
        let mats = |p: &Section<'_>| p.materials.iter().copied().collect::<BTreeSet<_>>();
        if x.name != y.name || mats(&before) != mats(&after) {
            return Err("changed Wisent creator or material".into());
        }
        if before != after {
            changed.insert(i);
        }
        let count = match i {
            0 | 5 => 5,
            21 | 22 | 24 | 25 => 2,
            _ => continue,
        };
        let stations = |s: &Section<'_>| {
            s.points
                .iter()
                .map(|p| p[2].to_bits())
                .collect::<BTreeSet<_>>()
        };
        if stations(&before).len() != count || stations(&before) != stations(&after) {
            return Err("changed longitudinal stations".into());
        }
    }
    if changed != BTreeSet::from([0, 5, 18, 21, 22, 24, 25]) {
        return Err("changed fixed Wisent part".into());
    }
    Ok(expected)
}

#[derive(Deserialize)]
struct Proposal {
    #[serde(rename = "catalogueID")]
    id: String,
    calibration: String,
    #[serde(rename = "coordinateUnits")]
    units: String,
    #[serde(rename = "originalSourceSHA256")]
    source: String,
    #[serde(rename = "nativeDesign")]
    design: Source,
    parts: Vec<super::super::Part>,
}

fn magpie(dir: &Path, h: &Hull, old: &Source, new: &Source, bytes: &[u8]) -> Result<i64> {
    let prop: Proposal = serde_json::from_slice(&checked(
        dir.join("ARCHIVED-COLLISION.json"),
        "14bd0b0b60ec183d862c9d58707fb78cfe87a5c7dbbc8dedd7dcc8806b048f28",
    )?)?;
    let record: Value = serde_json::from_slice(bytes)?;
    let [_, a, b] = &h.meshes;
    if prop.id != "SH107"
        || prop.calibration != "1875/152"
        || prop.units != "metres"
        || record["originalSourceSHA256"] != prop.source
        || record["baselineCandidateSource"] != "ARCHIVED-COLLISION.json"
        || record["contactRepair"]
            != serde_json::json!({"part":19,"sourceVertexOut":411,"sourceVertexIn":377})
        || a.parts.len() != 27
        || b.parts.len() != 27
        || prop.parts.len() != 27
    {
        return Err("changed archived Magpie proposal".into());
    }
    let mut fixed = 0;
    for (i, base) in prop.parts.iter().enumerate() {
        let (x, y) = (&a.parts[i], &b.parts[i]);
        if [x, base, y]
            .iter()
            .any(|p| p.index != i || p.name != base.name)
        {
            return Err("changed Magpie creator".into());
        }
        let before = old.section(x, 2)?;
        let after = new.section(y, 2)?;
        let archived = prop.design.section(base, 2)?;
        let ids = y
            .original_vertex_ids
            .as_deref()
            .ok_or("missing repair IDs")?;
        let prior = base
            .original_vertex_ids
            .as_deref()
            .ok_or("missing proposal IDs")?;
        let range = x.vertex_start..x.vertex_start + x.vertex_count;
        if ids.iter().chain(prior).any(|i| !range.contains(i))
            || prior.len() != archived.points.len()
            || prior
                .iter()
                .zip(archived.points)
                .any(|(&i, q)| old.vertices[i].map(|x| x * (1875. / 152.)) != *q)
        {
            return Err("invalid Magpie proposal source".into());
        }
        selection(
            &before,
            &after,
            &ids.iter().map(|v| v - x.vertex_start).collect::<Vec<_>>(),
        )?;
        let set = |v: &[usize]| v.iter().copied().collect::<BTreeSet<_>>();
        if set(before.materials) != set(after.materials) {
            return Err("changed Magpie material set".into());
        }
        if i == 19 {
            if &set(prior) - &set(ids) != BTreeSet::from([411])
                || &set(ids) - &set(prior) != BTreeSet::from([377])
                || archived.faces.len() != 30
                || after.faces.len() != 30
            {
                return Err("changed glazing repair".into());
            }
        } else if ids != prior
            || after.faces != archived.faces
            || after.materials != archived.materials
            || after.textures != archived.textures
        {
            return Err("edit outside glazing".into());
        }
        fixed += usize::from(before == after)
    }
    let mm = gap(
        prop.design.section(&prop.parts[0], 2)?.points,
        prop.design.section(&prop.parts[19], 2)?.points,
        1,
        Q::from_integer(Z::from(1)),
    )?;
    if fixed != 19 || mm != 117 {
        return Err("changed Magpie glazing gap or part count".into());
    }
    Ok(mm)
}

pub(super) fn inspect(id: &str, dir: &Path, h: &Hull, r: &Rules, p: &Profile) -> Result<Details> {
    let assets = Path::new("assets/fleet").join(id);
    let old: Archive =
        serde_json::from_slice(&checked(assets.join("native-export.json"), &r.archive)?)?;
    let bytes = checked(assets.join("GENERATED-COLLISION.json"), &p.candidate)?;
    let new: Candidate = serde_json::from_slice(&bytes)?;
    let old = &old.native_design;
    let new = &new.native_candidate;
    if r.kind == Kind::Bay {
        Ok(Details::Bay {
            unchanged_native_parts: 19,
            cargo_bay_body_lateral_separation_millimetres: wisent(id, h, old, new)?,
        })
    } else {
        Ok(Details::Glazing {
            unchanged_native_parts: 19,
            archived_proposal_glazing_gap_millimetres: magpie(dir, h, old, new, &bytes)?,
        })
    }
}

pub(super) fn capsule(h: &Hull, dir: &Path) -> Result<Details> {
    let data: Value = serde_json::from_slice(&fs::read(
        dir.join("CANDIDATE-CONTACTS-AND-CLEARANCE.json"),
    )?)?;
    let measure = |m: &Model| -> Result<i64> {
        let part = |i: usize| {
            let p = &m.parts[i];
            &m.vertices[p.vertex_start..p.vertex_start + p.vertex_count]
        };
        gap(part(0), part(5), 1, Q::from_integer(Z::from(1)))
    };
    if data["nativeCargoCapsuleVerticalSeparationMillimetres"] != 284
        || measure(&h.meshes[1])? != 284
        || measure(&h.meshes[2])? < 284
    {
        return Err("changed cargo capsule spacing".into());
    }
    Ok(Details::Capsule {
        native_cargo_capsule_vertical_separation_millimetres: 284,
    })
}

pub(super) fn shikra(id: &str, h: &Hull, p: &Profile, r: &Rules) -> Result<Details> {
    let (n, d, mm) = if id == "sh094" {
        (1250, 131, 47)
    } else {
        (3_000_000, 324_991, 46)
    };
    let assets = Path::new("assets/fleet").join(id);
    let a: Archive =
        serde_json::from_slice(&checked(assets.join("native-export.json"), &r.archive)?)?;
    let b: Candidate = serde_json::from_slice(&checked(
        assets.join("GENERATED-COLLISION.json"),
        &p.candidate,
    )?)?;
    let [_, before, after] = &h.meshes;
    let (old, new) = (&a.native_design, &b.native_candidate);
    let selections = &b.selected_source_vertex_indices;
    if selections.len() != r.lofts
        || before.parts.len() != r.fixed + r.lofts
        || before.parts.len() != after.parts.len()
        || super::super::bounds(&old.vertices) != super::super::bounds(&new.vertices)
    {
        return Err("changed Shikra inventory or extrema".into());
    }
    let mut fixed = 0;
    for (i, (x, y)) in before.parts.iter().zip(&after.parts).enumerate() {
        let (left, right) = (old.section(x, 2)?, new.section(y, 2)?);
        let materials = |s: &Section<'_>| s.materials.iter().copied().collect::<BTreeSet<_>>();
        if x.name != y.name || materials(&left) != materials(&right) {
            return Err("changed creator or material".into());
        }
        if let Some(indices) = selections.get(&i) {
            if !indices.is_sorted() {
                return Err("unordered selection".into());
            }
            selection(&left, &right, indices)?;
        } else if left == right {
            fixed += 1
        } else {
            return Err("changed fixed Shikra part".into());
        }
    }
    if fixed != r.fixed {
        return Err("missing fixed Shikra parts".into());
    }
    for (model, source) in [(before, old), (after, new)] {
        for i in [32, 35] {
            if gap(
                source.section(&model.parts[i + 1], 2)?.points,
                source.section(&model.parts[i], 2)?.points,
                2,
                Q::new(Z::from(n), Z::from(d)),
            )? != mm
            {
                return Err("changed Shikra casing gap".into());
            }
        }
    }
    Ok(Details::Shikra {
        unchanged_native_parts: fixed,
        casing_recess_longitudinal_gap_millimetres: mm,
    })
}
