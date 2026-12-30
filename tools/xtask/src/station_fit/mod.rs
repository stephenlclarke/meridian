//! Reproduce the independent SH028 aperture, opening, contact and launch
//! evidence from the original meshes. No gameplay collision code is used.
use crate::{Result, Value, array, fleet::sha, root, string, vectors::Point};
use serde_json::json;
use std::{fs, path::Path};
pub(crate) mod mesh;
mod projection;
pub(crate) use projection::bounds;
type Triangle = [Point; 3];
const STATION: &str = "cd54d30cab638f6b33feacf1fa78c9136f8ce346e8cc6133259bfc0472c259d5";
const PORT: &str = "31a7ed33803e78ebbe7bb87c0658e47a786e8bba9107d513b2e534ccd30cf71f";
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    hull: String,
    manifest_sha: String,
    counts: [[usize; 2]; 2],
    piece_count: usize,
    aligned_minimum: f64,
    off_minimum: f64,
    full_off_minimum: Option<f64>,
    rail_vertex: usize,
    channel: String,
    triangles: Vec<Value>,
    travel: u32,
    minimum: f64,
    path: String,
    witness: String,
    launch: String,
}
fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.to_owned().into())
    }
}
struct Station {
    points: Vec<Point>,
    boxes: Vec<projection::Bounds>,
    lip: Triangle,
    aperture: Vec<Point>,
    z: f64,
}
impl Station {
    fn load(root: &Path) -> Result<Self> {
        let dir = root.join("assets/legacy");
        let data = mesh::pin(&dir.join("sh028.physics"), STATION)?;
        mesh::header(&data, "MPHYS001", [272, 488])?;
        let points = mesh::points(&data[16..16 + 272 * 24])?;
        let faces = mesh::faces(&data[16 + 272 * 24..], 272)?;
        require(
            faces.len() == 488 && faces[482] == [265, 266, 270],
            "station lip face",
        )?;
        let lip = faces[482].map(|i| points[i]);
        let boxes = faces
            .iter()
            .map(|f| projection::bounds(&f.map(|i| points[i])))
            .collect();
        let port = mesh::pin(&dir.join("sh028.port"), PORT)?;
        let frame = mesh::points(&port[8..80])?;
        require(
            port.starts_with(b"MPORT001")
                && frame == [[0., 0., 136.32], [0., 0., 1.], [0., 1., 0.]],
            "aligned port frame",
        )?;
        let aperture = mesh::points(&port[92..])?;
        require(
            port[88..92] == 4u32.to_le_bytes() && aperture.len() == 4,
            "port aperture",
        )?;
        let z = frame[0][2];
        require(lip.iter().all(|p| p[2] == z), "station lip plane")?;
        Ok(Self {
            points,
            boxes,
            lip,
            aperture,
            z,
        })
    }
    fn contact(&self, c: &Case, hull: &mesh::Hull, groups: &[projection::Bounds]) -> Result<Value> {
        let rail = hull.points[c.rail_vertex];
        let x = 69.4 + rail[0];
        let z = self.z + rail[2];
        let q = [69.4, rail[1], self.z];
        let [a, b, d] = self.lip;
        let w3 = (q[1] - a[1]) / (d[1] - a[1]);
        let w1 = (b[0] - q[0]) / (b[0] - a[0]);
        let weights = [w1, 1. - w1 - w3, w3];
        require(
            weights.iter().all(|&w| w > 0.) && z - 1. > self.z,
            "lip witness misses triangle interior",
        )?;
        let gap = projection::sweep(groups, &self.boxes, x, z + 1., z + 1.);
        require(gap > 0.9, "initial lip obstruction")?;
        Ok(
            json!({"sourceVertex":c.rail_vertex,"sourceVertexMetres":rail,"stationFace":482,
 "stationTriangleMetres":self.lip,"centreXMetres":x,"centreZAtContactMetres":z,"centreZSweepMetres":[z+1.,z-1.],
 "contactMetres":q,"barycentric":weights,"initialSeparatingGapMetres":gap}),
        )
    }
    fn launch(&self, c: &Case, hull: &mesh::Hull) -> Result<Value> {
        let (aft, p) = hull
            .points
            .iter()
            .enumerate()
            .min_by(|a, b| a.1[2].total_cmp(&b.1[2]))
            .ok_or("empty hull")?;
        let target = self
            .points
            .iter()
            .map(|p| p[2])
            .fold(f64::NEG_INFINITY, f64::max)
            - p[2]
            + 0.02
            + 1000.;
        let mut rounded = target as f32;
        if f64::from(rounded) < target {
            rounded = rounded.next_up();
        }
        let bits = format!("0x{:08x}", rounded.to_bits());
        require(
            f64::from(rounded) >= target
                && f64::from(rounded.next_down()) < target
                && bits == c.launch,
            "outward f32 launch",
        )?;
        Ok(
            json!({"rearSourceVertex":aft,"unroundedZMetres":target,"outwardF32ZMetres":f64::from(rounded),"outwardF32Bits":bits}),
        )
    }
}

fn calculate(root: &Path, c: &Case) -> Result<Value> {
    let hull = mesh::read(root, c)?;
    let station = Station::load(root)?;
    let groups: Vec<_> = hull
        .pieces
        .iter()
        .map(|p| projection::bounds(&p.points))
        .collect();
    let slack = |x| projection::aperture(&hull.points, &station.aperture, x);
    let gap = |x, a, b| projection::sweep(&groups, &station.boxes, x, a, b);
    let (a, b) = (station.z + 0.5, station.z - 0.5);
    let (aligned, off) = (gap(0., a, b), gap(100., a, b));
    let (inside, outside) = (slack(0.), slack(100.));
    require(
        inside > c.aligned_minimum && outside < 0.,
        "aperture controls",
    )?;
    require(
        aligned > c.aligned_minimum && off > c.off_minimum,
        "swept controls",
    )?;
    let mut report = json!({"hull":c.hull,"sourceVerticesSha256":hull.digest,"stationSha256":STATION,"portSha256":PORT,
 "guardedPaddingMetres":0.021,"sourceTriangles":hull.triangles,"alignedApertureSlackMetres":inside,"offApertureSlackMetres":outside,
 "alignedStationSweepGapMetres":aligned,"offApertureStationSweepGapMetres":off});
    if let Some(minimum) = c.full_off_minimum {
        let (centre, offset) = (gap(0., 220., 135.), gap(100., 220., 135.));
        require(
            centre > c.aligned_minimum && offset > minimum,
            "full controlled sweep",
        )?;
        report["completeControlledSweep"] = json!({"centreZSweepMetres":[220.,135.],"alignedGapMetres":centre,"offApertureGapMetres":offset});
    }
    report[&c.channel] = projection::channels(c, &hull)?;
    report["lip"] = station.contact(c, &hull, &groups)?;
    report["launch"] = station.launch(c, &hull)?;
    let n = hull.triangles;
    let count = format!("{},{:03}", n / 1000, n % 1000);
    report["scope"] = json!(format!(
        "Original metre vertices and strict projection bounds; all {count} triangles are enclosed by local convexity. No claim of continuous whole-surface tightness, native execution, or fleet admission."
    ));
    Ok(report)
}
fn encode(report: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(report)?;
    bytes.push(b'\n');
    Ok(bytes)
}
fn case(id: &str) -> Result<Case> {
    let cases: Vec<Case> = serde_json::from_str(include_str!("cases.json"))?;
    cases
        .into_iter()
        .find(|c| c.hull == id)
        .ok_or_else(|| format!("unknown station-fit hull {id}").into())
}
fn check(root: &Path, c: &Case, bytes: &[u8]) -> Result<()> {
    let expected = mesh::pin(&root.join(&c.path), &c.witness)?;
    if bytes != expected {
        let at = bytes
            .iter()
            .zip(&expected)
            .position(|(a, b)| a != b)
            .unwrap_or(bytes.len().min(expected.len()));
        return Err(format!("{} station witness changed at byte {at}", c.hull).into());
    }
    Ok(())
}
pub fn run(args: &[String]) -> Result<()> {
    let Some((id, options)) = args.split_first() else {
        return Err("station-fit SHxxx [--write]".into());
    };
    let root = root();
    let c = case(id)?;
    let bytes = encode(&calculate(&root, &c)?)?;
    match options {
        [] => check(&root, &c, &bytes)?,
        [opt] if opt == "--write" => {
            require(sha(&bytes) == c.witness, "unverified witness")?;
            fs::write(root.join(&c.path), bytes)?;
        }
        [opt] if opt == "--stdout" => {
            use std::io::Write;
            std::io::stdout().write_all(&bytes)?;
            return Ok(());
        }
        _ => return Err("station-fit SHxxx [--write | --stdout]".into()),
    }
    println!("{id} source fit, opening, lip contact and launch independently verified");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn replay(id: &str) -> Result<()> {
        let root = root();
        let c = case(id)?;
        let mut report = calculate(&root, &c)?;
        check(&root, &c, &encode(&report)?)?;
        let entry = &mut report[&c.channel];
        let first = if entry.is_array() {
            assert_eq!(
                entry.as_array().map(Vec::len),
                Some(if id == "SH019" { 3 } else { 2 })
            );
            &mut entry[0]
        } else {
            entry
        };
        let gap = &mut first["minimumSeparatingGapMetres"];
        *gap = json!(crate::num(gap)? + 1.);
        assert!(check(&root, &c, &encode(&report)?).is_err());
        Ok(())
    }
    #[test]
    fn goshawk_custom() -> Result<()> {
        replay("SH010")
    }
    #[test]
    fn raven() -> Result<()> {
        replay("SH015")
    }
    #[test]
    fn mole_prospector() -> Result<()> {
        replay("SH017")
    }
    #[test]
    fn gazelle() -> Result<()> {
        replay("SH019")
    }
    #[test]
    fn zebra() -> Result<()> {
        replay("SH021")
    }
    #[test]
    fn peregrine_mk_i() -> Result<()> {
        replay("SH022")
    }
}
