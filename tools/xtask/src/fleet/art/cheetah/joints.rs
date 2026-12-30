use super::*;
use crate::contact;
use num_bigint::BigInt;
struct Part {
    section: Section,
    points: Vec<Point>,
    lo: Point,
    hi: Point,
}
impl Part {
    fn new(m: &Value, p: &Value) -> Result<Self> {
        let section = Section::extract(m, p)?;
        let points = fidelity::solid(&section, SCALE, true, false)?;
        let lo = std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
        let hi = std::array::from_fn(|i| {
            points
                .iter()
                .map(|p| p[i])
                .fold(f64::NEG_INFINITY, f64::max)
        });
        Ok(Self {
            section,
            points,
            lo,
            hi,
        })
    }
    fn crosses(&self, p: Point) -> Result<[usize; 2]> {
        let coords = self
            .points
            .iter()
            .copied()
            .map(routes::exact)
            .collect::<Result<Vec<_>>>()?;
        let q = routes::exact(p)?;
        let scale = contact::scale(coords.iter().chain([&q]));
        let pts = coords
            .iter()
            .map(|v| contact::integer(v, &scale))
            .collect::<Vec<_>>();
        let tris = self
            .section
            .faces
            .iter()
            .map(|f| f.map(|i| pts[i].clone()))
            .collect::<Vec<_>>();
        Ok(contact::inside(&contact::integer(&q, &scale), &tris)?)
    }
    fn candidate(&self, p: Point) -> bool {
        let mut hits = 0;
        for f in &self.section.faces {
            let [a, b, c] = f.map(|i| sub(self.points[i], p));
            let det = |x: Point, y: Point| x[0] * y[2] - x[2] * y[0];
            let (u, v, w) = (det(b, c), det(c, a), det(a, b));
            if (u > 0. && v > 0. && w > 0. || u < 0. && v < 0. && w < 0.)
                && (u * a[1] + v * b[1] + w * c[1]) * u > 0.
            {
                hits += 1
            }
        }
        hits % 2 == 1
    }
}
// PCG64 state and stream at seed 82. Floating point only nominates candidates.
fn witness(a: &Part, b: &Part) -> Result<Option<Point>> {
    let lo: Point = std::array::from_fn(|i| a.lo[i].max(b.lo[i]));
    let width: Point = std::array::from_fn(|i| a.hi[i].min(b.hi[i]) - lo[i]);
    if width.iter().any(|v| *v <= 0.) {
        return Ok(None);
    }
    let mut s = 44765273721485234437534935451220827610u128;
    for _ in 0..2048 {
        let p = std::array::from_fn(|i| {
            s = s
                .wrapping_mul(47026247687942121848144207491837523525)
                .wrapping_add(34828074146192432236120526407576174879);
            let bits = ((s >> 64) as u64 ^ s as u64).rotate_right((s >> 122) as u32);
            let fraction = (bits >> 11) as f64 / 9007199254740992.;
            ((lo[i] + fraction * width[i]) * 1e7).round_ties_even() / 1e7
        });
        if a.candidate(p) && b.candidate(p) && a.crosses(p).is_ok() && b.crosses(p).is_ok() {
            return Ok(Some(p));
        }
    }
    Ok(None)
}
fn overlap(parts: &[Part], pair: [usize; 2], p: Point) -> Result<Value> {
    let [a, b] = pair.map(|i| parts[i].crosses(p));
    let counts = [a?, b?];
    if counts != [[1, 1]; 2] {
        return Err("ambiguous source joint".into());
    }
    Ok(json!({"pointMetres":p,"hitCountsAboveBelow":counts}))
}
fn clearance(parts: &[Part], row: &Value, axes: &[[i64; 3]]) -> Result<u64> {
    if axes.len() != parts.len() {
        return Err("incomplete separation".into());
    }
    let [x, y, z] = point(&row["start"])?;
    let r = num(&row["radiusMetres"])?;
    let stop = point(&row["end"])?[2];
    let sweep = [z, z + (stop - z)]
        .into_iter()
        .flat_map(|v| [[x - r, y, v], [x + r, y, v], [x, y + 2. * r, v]])
        .map(routes::exact)
        .collect::<Result<Vec<_>>>()?;
    let mut result = u64::MAX;
    for (part, axis) in parts.iter().zip(axes) {
        let cloud = part
            .points
            .iter()
            .copied()
            .map(routes::exact)
            .collect::<Result<Vec<_>>>()?;
        let scale = contact::scale(sweep.iter().chain(&cloud));
        let convert = |pts: &[contact::Point]| {
            pts.iter()
                .map(|p| contact::integer(p, &scale))
                .collect::<Vec<_>>()
        };
        let mm = contact::clearance(
            &convert(&cloud),
            &convert(&sweep),
            &axis.map(BigInt::from),
            &scale,
        )?;
        result = result.min(mm.to_u64().ok_or("insufficient clearance")?);
    }
    Ok(result)
}
pub(super) fn report(s: &Ship) -> Result<Value> {
    let all = audit::parts(s);
    let meshes = all
        .iter()
        .map(|(m, owners)| {
            array(owners)?
                .iter()
                .map(|p| Part::new(m, p))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let (old, new) = (&meshes[1], &meshes[2]);
    let mut retained = vec![];
    let mut lost = BTreeSet::from([[8, 20], [11, 20], [13, 23], [16, 23]]);
    for i in 0..old.len() {
        for j in i + 1..old.len() {
            let pair = [i, j];
            if pair.iter().all(|&k| old[k].section == new[k].section) {
                continue;
            }
            let Some(p) = witness(&old[i], &old[j])? else {
                continue;
            };
            let q = witness(&new[i], &new[j])?.ok_or("unresolved repaired joint")?;
            if lost.remove(&pair) {
                overlap(new, pair, p)?;
            }
            retained.push(json!({"parts":pair,"names":pair.map(|k|&all[1].1[k]["name"]),"archivedOverlap":overlap(old,pair,p)?,"candidateOverlap":overlap(new,pair,q)?}));
        }
    }
    if retained.len() != 24 || !lost.is_empty() {
        return Err("lost required joint".into());
    }
    let axes: Vec<Vec<[i64; 3]>> = serde_json::from_slice(include_bytes!("axes.json"))?;
    let mut planes = json!({});
    for (i, name) in ["detailed", "archivedNative", "candidateNative"]
        .iter()
        .enumerate()
    {
        for (j, row) in array(&s.studio["clearances"])?.iter().enumerate() {
            planes[*name][string(&row["name"])?] = json!(clearance(
                &meshes[i],
                row,
                axes.get(i * 6 + j).ok_or("missing axis")?
            )?);
        }
    }
    Ok(json!({"contacts":{"lost":[],"retained":retained,"unresolved":[]},"clearances":planes}))
}
#[cfg(test)]
#[test]
fn all_contacts_and_recovered_casings() -> Result<()> {
    let report = report(&Ship::load()?)?;
    assert_eq!(
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
        fs::read(root().join(DIR).join("REPAIRED-CONTACTS.json"))?
    );
    Ok(())
}
