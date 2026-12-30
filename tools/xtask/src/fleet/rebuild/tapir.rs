//! Reconstruct both Tapir meshes and certify the archived overlap witnesses.
use super::*;
#[path = "tapir/budget.rs"]
mod budget;
use num_traits::{Signed, Zero};
fn metres(row: &Section, scale: f64) -> Result<Vec<Point>> {
    Ok(row
        .points()?
        .into_iter()
        .map(|p| p.map(|x| x * scale))
        .collect())
}
fn parity(section: &Section, scale: f64, query: Point) -> Result<[usize; 2]> {
    let exact = |p: Point| {
        p.into_iter()
            .map(|v| Rational::from_float(v).ok_or("nonfinite Tapir coordinate"))
            .collect::<std::result::Result<Vec<_>, _>>()
    };
    let origin = exact(query)?;
    let mut points = vec![];
    for p in metres(section, scale)? {
        let p = exact(p)?;
        points.push([0, 1, 2].map(|i| &p[i] - &origin[i]));
    }
    let mut hits = [0usize; 2];
    for &f in &section.faces {
        let [a, b, c] = f.map(|i| &points[i]);
        let area = |p: &[Rational; 3], q: &[Rational; 3]| &p[0] * &q[2] - &p[2] * &q[0];
        let w = [area(b, c), area(c, a), area(a, b)];
        let det: Rational = w.iter().sum();
        if det.is_zero()
            || w.iter()
                .any(|x| !x.is_zero() && x.is_negative() != det.is_negative())
        {
            continue;
        }
        let h = &w[0] * &a[1] + &w[1] * &b[1] + &w[2] * &c[1];
        if h.is_zero() || w.iter().any(Zero::is_zero) {
            return Err("ambiguous Tapir parity ray".into());
        }
        hits[usize::from(h.is_negative() != det.is_negative())] += 1;
    }
    if hits.iter().any(|n| n % 2 == 0) {
        return Err("lost Tapir overlap".into());
    }
    Ok(hits)
}
fn rebuild(
    mut row: Section,
    key: &str,
    i: usize,
    name: &str,
    ids: &[usize],
    recipes: &BTreeMap<String, loft::Selection>,
) -> Result<Section> {
    let original = row.chosen(ids)?;
    if key == "sh105" && name == "engine_pair/positive side/propulsion casing" {
        let points = row.points()?;
        let origin = [0, 1, 2].map(|k| {
            let axes = points.iter().map(|v| v[k]);
            (axes.clone().fold(f64::INFINITY, f64::min) + axes.fold(f64::NEG_INFINITY, f64::max))
                / 2.
        });
        row.vertices = points.into_iter().map(|p| json!(sub(p, origin))).collect();
    }
    let mut out = loft::build(&row, ids, key, i, recipes, &mut |_, _, _, _, _| {})?;
    out.vertices = original;
    Ok(out)
}
pub(super) fn build(
    key: &str,
    dir: &Path,
    original: &Value,
    owner: &Value,
    scale: f64,
) -> Result<Value> {
    let archive = read_json(&dir.join("ARCHIVED-OVERLAPS.json"))?;
    let mut witnesses = array(&archive["interiorOverlaps"])?.to_vec();
    let parts = array(&owner["models"]["nativeDesign"]["parts"])?;
    if parts.len() != 14 || witnesses.len() != 7 {
        return Err("incorrect Tapir counts".into());
    }
    let sections = parts
        .iter()
        .map(|part| Section::extract(original, part))
        .collect::<Result<Vec<_>>>()?;
    for (i, row) in sections.iter().enumerate() {
        if Section::solid(&row.points()?, &row.faces, if i == 0 { 0 } else { 2 })? <= 0. {
            return Err("inverted Tapir section".into());
        }
    }
    let collar = sections[0].arc(&(0..192).step_by(2).collect::<Vec<_>>())?;
    let mut required = vec![vec![]; 14];
    for w in &mut witnesses {
        let q = point(&w["pointMetres"])?;
        let mut hits = vec![];
        for i in indices(&w["parts"])? {
            hits.push(parity(sections.get(i).ok_or("invalid overlap")?, scale, q)?);
            if i == 0 {
                parity(&collar, scale, q)?;
            }
            required[i].push(q);
        }
        if hits.len() != 2 {
            return Err("invalid overlap pair".into());
        }
        *w = json!({"parts":w["parts"],"pointMetres":w["pointMetres"],"hitCountsAboveBelow":hits});
    }
    let selected = budget::select(dir, &sections, parts, scale, required)?;
    let recipes = loft::recipes()?;
    let mut model = original.clone();
    for k in ["vertices", "faces", "faceMaterials", "faceTextures"] {
        model[k] = json!([])
    }
    let mut derived = vec![collar];
    for (i, row) in sections.into_iter().enumerate().skip(1) {
        let reduced = if let Some(ids) = selected.get(&i) {
            rebuild(row, key, i, string(&parts[i]["name"])?, ids, &recipes)?
        } else {
            row
        };
        derived.push(reduced);
    }
    for w in &mut witnesses {
        let q = point(&w["pointMetres"])?;
        let hits = indices(&w["parts"])?
            .into_iter()
            .map(|i| parity(&derived[i], scale, q))
            .collect::<Result<Vec<_>>>()?;
        w["candidateHitCountsAboveBelow"] = json!(hits);
    }
    if serde_json::to_string_pretty(&witnesses)? + "\n"
        != fs::read_to_string(dir.join("RETAINED-OVERLAPS.json"))?
    {
        return Err("Tapir overlap replay differs".into());
    }
    let mut bindings = vec![];
    let mut detached = vec![];
    for (i, row) in derived.into_iter().enumerate() {
        let materials = |r: &Section| {
            r.materials
                .iter()
                .map(index)
                .collect::<Result<BTreeSet<_>>>()
        };
        if materials(&row)? != materials(&Section::extract(original, &parts[i])?)? {
            detached.push(i)
        }
        bindings.push(row.append(&mut model, &parts[i], false)?);
    }
    if array(&model["faces"])?.len() != 512 {
        return Err("wrong face budget".into());
    }
    Ok(
        json!({"id":key.to_uppercase(),"role":"derived native inspection candidate",
    "originalSourceSHA256":owner["geometrySHA256"],"r3SHA256":owner["contractSHA256"],
    "selectedSourceVertexIndices":selected,"collars":{"majorIndices":(0..24).collect::<Vec<_>>(),"minorIndices":[0,2,4,6]},"wellMaterialSubsets":detached,
    "nativeCandidate":model,"parts":bindings}),
    )
}
