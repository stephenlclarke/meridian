//! Replay opening sweeps, SH028 contact and structural joints on the early fleet.
//! Use the source dyadics throughout, even for sweeps through merged supports.
use super::*;
use crate::{
    contact::{self, Face, Point as P},
    station_fit::mesh as stream,
};
use Rational as Q;
use num_bigint::BigInt as Z;
use num_traits::{Signed, Zero};
use serde_json::json;
use std::{array::from_fn, collections::BTreeSet, ops::Range};
pub(crate) mod archive;
pub(crate) mod buffalo;
pub(crate) mod copper;
mod details;
pub(crate) mod gazelle;
pub(crate) mod goshawk;
pub(crate) mod inspection;
pub(crate) mod medusa;
pub(crate) mod mule;
pub(crate) mod newt;
mod onager;
pub(crate) mod pair;
pub(crate) mod russet;
pub(crate) mod sable;
pub(crate) mod scout;
#[cfg(test)]
mod visuals;
fn q(x: f64) -> Result<Q> {
    Q::from_float(x).ok_or("nonfinite coordinate".into())
}
fn exact(p: Point) -> P {
    p.map(|x| Q::from_float(x).unwrap_or_default())
}
fn real(x: Q) -> Result<f64> {
    x.to_f64().ok_or("distance overflow".into())
}
fn floats([a, b, c]: P) -> Result<Point> {
    Ok([real(a)?, real(b)?, real(c)?])
}
fn limits(v: &Value) -> Result<Range<usize>> {
    let [a, b]: [usize; 2] = serde_json::from_value(v.clone())?;
    if a >= b {
        return Err("empty face range".into());
    }
    Ok(a..b)
}
fn station(data: &[u8], dock: &Value, pieces: &[Vec<P>], vertices: &[P]) -> Result<Value> {
    let count = u32::from_le_bytes(data.get(8..12).ok_or("short station")?.try_into()?) as usize;
    stream::header(data, "MPHYS001", [count, 488])?;
    let (bytes, indices) = data[16..]
        .split_at_checked(24 * count)
        .ok_or("truncated station")?;
    let points = stream::points(bytes)?
        .into_iter()
        .map(exact)
        .collect::<Vec<_>>();
    let faces = stream::faces(indices, count)?
        .into_iter()
        .map(|f| f.map(|i| points[i].clone()))
        .collect::<Vec<_>>();
    if faces.len() != 488 {
        return Err("wrong SH028 face inventory".into());
    }
    let boxes = faces
        .iter()
        .map(|f| contact::bounds(f))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let hull = pieces
        .iter()
        .map(|p| contact::bounds(p))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let x = q(num(&dock["actorX"])?)?;
    let pair = |key: &str| -> Result<[Q; 2]> {
        let [a, b]: [f64; 2] = serde_json::from_value(dock[key].clone())?;
        Ok([q(a)?, q(b)?])
    };
    let travel = pair("lipCentreZ")?;
    let aligned = contact::station(&hull, &boxes, Q::zero(), pair("alignedZ")?)?;
    let before = contact::station(
        &hull,
        &boxes,
        x.clone(),
        [travel[0].clone(), travel[0].clone()],
    )?;
    if aligned < Z::from(978) || before < Z::from(978) {
        return Err("station clearance lost".into());
    }
    let (t, hit, weights) = contact::lip(
        faces.get(index(&dock["face"])?).ok_or("lip face")?,
        vertices
            .get(index(&dock["nativeGlobalVertex"])?)
            .ok_or("lip vertex")?,
        x,
        travel,
    )?;
    Ok(
        json!({"alignedMillimetres":aligned.to_i64(),"offsetStartMillimetres":before.to_i64(),"sourceLipWitness":{"fraction":real(t)?,"pointMetres":floats(hit)?,"barycentrics":floats(weights)?}}),
    )
}
fn sweep(route: &Value) -> Result<(Face, P)> {
    let tri: [Point; 3] = serde_json::from_value(route["triangle"].clone())?;
    let delta = if let Some(z) = route.get("translationZ") {
        [0., 0., num(z)?]
    } else {
        point(&route["travel"])?
    };
    Ok((tri.map(exact), exact(delta)))
}
fn clearance(route: &Value, pieces: &[Vec<P>]) -> Result<i64> {
    let (tri, delta) = sweep(route)?;
    let end: Face = tri.each_ref().map(|v| from_fn(|i| &v[i] - &delta[i]));
    let axes: Vec<[i64; 3]> = serde_json::from_value(route["axes"].clone())?;
    if axes.len() != pieces.len() {
        return Err("missing separating axes".into());
    }
    let scale = contact::scale(pieces.iter().flatten().chain(&tri).chain(&end));
    let convert = |p: &P| contact::integer(p, &scale);
    let obstacle = tri.iter().chain(&end).map(convert).collect::<Vec<_>>();
    let mut least = i64::MAX;
    for (piece, axis) in pieces.iter().zip(axes) {
        let cloud = piece.iter().map(convert).collect::<Vec<_>>();
        least = least.min(
            contact::clearance(&cloud, &obstacle, &axis.map(Z::from), &scale)?
                .to_i64()
                .ok_or("gap overflow")?,
        );
    }
    Ok(least)
}
struct Source {
    points: Vec<P>,
    faces: Vec<[usize; 3]>,
    materials: Vec<usize>,
    pieces: Vec<Vec<P>>,
    membership: Vec<u8>,
    native: usize,
}
impl Source {
    fn load(id: &str, p: &Value, data: &Value) -> Result<Self> {
        let read = |name: &str| -> Result<Vec<u8>> {
            let path = format!("assets/fleet/{id}/{name}");
            stream::pin(&root().join(&path), string(&data["sourcePins"][&path])?)
        };
        let bytes = read("source.vertices")?;
        let membership = read("source-piece-membership.bin")?;
        let start = if id == "sh037" { 20 } else { 16 };
        let points = stream::points(bytes.get(start..).ok_or("missing vertices")?)?
            .into_iter()
            .map(exact)
            .collect::<Vec<_>>();
        let native = index(&p["levels"][0][0])?;
        let count = native + index(&p["levels"][1][0])?;
        let mut pieces = vec![vec![]; index(&p["count"])?];
        let membership = if id == "sh016" {
            if points.len() != count {
                return Err("wrong Mole point count".into());
            }
            archive::collars(&membership, &points, &mut pieces)?
        } else {
            if membership.len() != points.len()
                || points.len() != count + if id == "sh037" { 272 } else { 0 }
            {
                return Err("wrong source count".into());
            }
            for (&slot, v) in
                membership
                    .iter()
                    .zip(&points)
                    .skip(if id == "sh037" { count } else { 0 })
            {
                pieces
                    .get_mut(usize::from(slot))
                    .ok_or("invalid support")?
                    .push(v.clone());
            }
            membership
        };
        let faces = stream::faces(&read("source-triangles.bin")?, points.len())?;
        let resource = model(&read("resource.toml")?)?;
        let opaque: &[usize] = match id {
            "sh016" | "sh020" => &[0, 2],
            "sh018" => &[0, 2, 3],
            "sh023" => &[2],
            "sh037" => &[0, 3],
            "sh042" | "sh043" => &[0, 1, 2, 3],
            _ => &[0, 1, 2],
        };
        let mut materials = vec![];
        for model in [&resource["design"], &resource["nativeDesign"]] {
            for &k in opaque {
                if index(&model["materials"][k]["colour"])? & 255 != 255 {
                    return Err("translucent joint material".into());
                }
            }
            for v in array(&model["faceMaterials"])? {
                materials.push(index(v)?)
            }
        }
        Ok(Self {
            points,
            faces,
            materials,
            pieces,
            membership,
            native,
        })
    }
    fn section(&self, v: &Value) -> Result<Vec<Face>> {
        Ok(self
            .faces
            .get(limits(v)?)
            .ok_or("face span out of bounds")?
            .iter()
            .map(|f| f.map(|i| self.points[i].clone()))
            .collect())
    }
    fn check(&self, v: &Value, m: &Value) -> Result<()> {
        let actual = self
            .materials
            .get(limits(v)?)
            .ok_or("material span out of bounds")?
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        let required = if m.is_array() {
            array(m)?.iter().map(index).collect::<Result<_>>()?
        } else {
            BTreeSet::from([index(m)?])
        };
        if actual != required {
            return Err("changed source joint material".into());
        }
        Ok(())
    }
    fn joint(&self, j: &Value) -> Result<Value> {
        let mut hits = vec![];
        let pos = exact(point(&j["pointMetres"])?);
        let ranges = array(&j["faceRanges"])?;
        let materials = array(&j["materials"])?;
        if ranges.len() != materials.len() || ranges.is_empty() {
            return Err("missing joint limits".into());
        }
        for (r, m) in ranges.iter().zip(materials) {
            self.check(r, m)?;
            let faces = self.section(r)?;
            let scale = contact::scale(faces.iter().flatten().chain([&pos]));
            let tris = faces
                .iter()
                .map(|f| f.each_ref().map(|p| contact::integer(p, &scale)))
                .collect::<Vec<_>>();
            hits.push(contact::inside(&contact::integer(&pos, &scale), &tris)?);
        }
        let mut out = json!({});
        if let Some(name) = j.get("name") {
            out["name"] = name.clone()
        }
        out["pointMetres"] = j["pointMetres"].clone();
        out["sourceFaceHitCountsAboveBelow"] = json!(hits);
        Ok(out)
    }
}
pub(crate) fn compute(id: &str) -> Result<Value> {
    let plans: Value = serde_json::from_str(include_str!(
        "../../../../crates/meridian-geometry/src/bin/hull-measure/onager/air/profiles.json"
    ))?;
    let p = &plans[id];
    let data: Value = serde_json::from_slice(&fs::read(
        root()
            .join("integration")
            .join(string(&p["folder"])?)
            .join("FIXTURES.json"),
    )?)?;
    fixed(id, p, &data)
}
pub(crate) fn fixed(id: &str, p: &Value, data: &Value) -> Result<Value> {
    if id == "sh012" {
        return sable::report(data);
    }
    if matches!(id, "sh013" | "sh014") {
        return buffalo::contact_report(id, data);
    }
    let (routes, gap, solid, count, joint_count) = match id {
        "sh016" => (5, 2, "Head", 2, 2),
        "sh018" => (6, 4, "Pod", 2, 1),
        "sh020" => (4, 1000, "Arm", 2, 2),
        "sh023" => (4, 1000, "Solid", 3, 1),
        "sh026" => (4, 95, "Rail", 2, 14),
        "sh027" => (4, 220, "Keel", 2, 3),
        "sh029" => (7, 28, "Rail", 3, 5),
        "sh030" => (6, 450, "Solid", 3, 5),
        "sh031" => (6, 300, "Solid", 3, 5),
        "sh032" => (14, 200, "Solid", 4, 10),
        "sh035" => (7, 250, "Solid", 3, 8),
        "sh037" => (6, 100, "Solid", 3, 5),
        "sh042" => (7, 125, "Solid", 3, 7),
        _ => return Err("unknown contact profile".into()),
    };
    if data["guardMillimetres"] != 21 {
        return Err("wrong contact guard".into());
    }
    let s = Source::load(id, p, data)?;
    let mut clear = json!({});
    for r in array(&data["routes"])? {
        let mm = clearance(r, &s.pieces)?;
        if mm < gap {
            return Err("closed channel".into());
        }
        clear[string(&r["name"])?] = json!(mm);
    }
    if clear.as_object().map(|m| m.len()) != Some(routes) {
        return Err("missing route".into());
    }
    let mut out = json!({"clearanceMillimetres":clear});
    let path = "assets/legacy/sh028.physics";
    let mesh = stream::pin(&root().join(path), string(&data["sourcePins"][path])?)?;
    let dock = station(&mesh, &data["station"], &s.pieces, &s.points)?;
    for (k, v) in dock.as_object().ok_or("missing station result")? {
        out[k] = v.clone()
    }
    let key = format!("source{solid}Contacts");
    let ids = array(&data[if id == "sh016" { "headContacts" } else { &key }])?
        .iter()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    if ids.len() != count
        || ids
            .iter()
            .map(|&i| s.membership.get(i).ok_or("invalid source control"))
            .collect::<std::result::Result<BTreeSet<_>, _>>()?
            .len()
            != count
    {
        return Err("missing separate solid controls".into());
    }
    out[format!("{key}Metres")] = json!(
        ids.into_iter()
            .map(|i| floats(s.points[i].clone()))
            .collect::<Result<Vec<_>>>()?
    );
    if id == "sh018" {
        onager::contacts(&s, data, &mut out)?;
        return Ok(out);
    }
    if id == "sh023" {
        out["cockpitCrossmemberJoint"] = s.crossmember(&data["crossmemberJoint"])?
    } else {
        let key = if id == "sh016" {
            "glazingJoints"
        } else if id == "sh020" {
            "cockpitJoints"
        } else {
            "originalJoints"
        };
        let joints = array(&data[key])?;
        if joints.len() != joint_count {
            return Err("missing joint".into());
        }
        out[key] = Value::Array(joints.iter().map(|j| s.joint(j)).collect::<Result<_>>()?);
    }
    s.details(id, data, &mut out)?;
    Ok(out)
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let [id] = args else {
        return Err("expected aperture hull ID".into());
    };
    println!("{}", serde_json::to_string_pretty(&compute(id)?)?);
    Ok(())
}

pub(crate) fn eagle(p: &Value, data: &Value) -> Result<Value> {
    let s = Source::load("sh043", p, data)?;
    let mut clear = json!({});
    for r in array(&data["routes"])? {
        let mm = clearance(r, &s.pieces)?;
        if mm < 950 || r["clearanceMillimetres"] != mm {
            return Err("changed Eagle witness".into());
        }
        clear[string(&r["name"])?] = json!(mm);
    }
    let joints = array(&data["originalJoints"])?;
    if clear.as_object().map(|m| m.len()) != Some(7) || joints.len() != 5 {
        return Err("wrong Eagle trench or joint count".into());
    }
    for (i, j) in joints.iter().enumerate() {
        let mut sample = j.clone();
        sample["materials"] = match i {
            0 | 2 => json!([[1, 2, 3], 0, 1, 0]),
            1 | 3 => json!([[1, 2, 3], 2, 1, 2]),
            _ => json!([[0, 2, 3], 5, 0, 5]),
        };
        if s.joint(&sample)?["sourceFaceHitCountsAboveBelow"] != j["faceHitCountsAboveBelow"] {
            return Err("changed Eagle joint witness".into());
        }
    }
    Ok(json!({"clearanceMillimetres":clear,"originalJoints":joints}))
}
