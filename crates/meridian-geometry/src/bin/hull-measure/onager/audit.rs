//! Independent certification of the original rounded packs. Topology records
//! contain local indices only. Reprove radial coverage from the authenticated
//! points before constructing samples or bounding the outward-rounded patches.
pub(crate) mod air;
mod input;
pub(super) mod samples;
#[cfg(test)]
mod tests;
mod vulture;
use super::*;
use input::Source;
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeMap, path::Path};
type Fan = Vec<[usize; 3]>;
#[derive(Deserialize)]
struct Profile {
    folder: String,
    manifest: String,
    magic: String,
    levels: [[usize; 3]; 2],
    count: usize,
    targets: [i64; 2],
    receipt: String,
    topology: String,
}
fn profiles() -> ResultOf<BTreeMap<String, Profile>> {
    Ok(serde_json::from_str(include_str!("audit/profiles.json"))?)
}
fn check(bytes: &[u8], pin: &str) -> ResultOf<()> {
    use sha2::{Digest, Sha256};
    let actual = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if actual != pin {
        return Err("changed surface audit input".into());
    }
    Ok(())
}
const DOMAINS: [&str; 2] = ["detailed", "nativeCandidate"];
impl Source {
    fn pieces(&self, id: &str, s: &Profile) -> ResultOf<Vec<Piece>> {
        let bytes = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/bin/hull-measure/onager/audit")
                .join(format!("{id}.json")),
        )?;
        check(&bytes, &s.topology)?;
        self.rebuild(&bytes, s.count)
    }
    fn rebuild(&self, bytes: &[u8], count: usize) -> ResultOf<Vec<Piece>> {
        let fans: Vec<Fan> = serde_json::from_slice(bytes)?;
        if fans.len() != count {
            return Err("wrong fan inventory".into());
        }
        self.groups
            .iter()
            .zip(fans)
            .enumerate()
            .map(|(slot, (group, facets))| {
                let mut cloud = group.iter().map(|&i| self.cloud[i]).collect::<Vec<_>>();
                cloud.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                cloud.dedup();
                if facets.iter().flatten().any(|&i| i >= cloud.len()) {
                    return Err("invalid local fan".into());
                }
                let p = piece(0, &cloud, &vec![0; cloud.len()], &facets)
                    .map_err(|e| format!("support {}: {e}", self.labels[slot]))?;
                if p.supports.is_empty() {
                    return Err("missing exact support".into());
                }
                Ok(p)
            })
            .collect()
    }
    fn measure(&self, id: &str, s: &Profile) -> ResultOf<Value> {
        let pieces = self.pieces(id, s)?;
        let samples = (0..pieces.len())
            .map(|i| samples::exposed(&pieces, i))
            .collect::<Vec<_>>();
        let mut rows: Vec<_> = self
            .labels
            .iter()
            .zip(&samples)
            .map(|(name, pts)| json!({"piece":name,"exposedSamples":pts.len(),"comparisons":{}}))
            .collect();
        let mut mandatory = vec![];
        let mut summary = json!({});
        for (level, lod) in DOMAINS.into_iter().enumerate() {
            let [n, f, _] = s.levels[0];
            let (source, other, start) = if level == 0 {
                (&self.faces[..f], &self.cloud[n..], n)
            } else {
                (&self.faces[f..], &self.cloud[..n], 0)
            };
            let faces = source
                .iter()
                .map(|t| t.map(|i| self.cloud[i]))
                .collect::<Vec<_>>();
            let exact_faces = faces.iter().map(|t| t.map(exact)).collect::<Vec<_>>();
            let tree = Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>());
            // Rank the actual projected positions. The squared plane distances
            // alone round to the same value on symmetric source vertices.
            let (i, d) = samples::cross_source(&tree, &faces, other)?;
            let lower = (d * 1000.) as i64 - 1;
            surface::verify_lower(&exact(other[i]), scale(), lower.into(), &exact_faces)?;
            let slot = self
                .groups
                .iter()
                .position(|g| g.contains(&(start + i)))
                .ok_or("missing opposite source")?;
            mandatory.push(json!({"source":DOMAINS[1-level],"comparedTo":lod,"vertex":i,"piece":self.labels[slot],"nearestFace":tree.hit(other[i]).1,"sampleMetres":d,"certifiedLowerMillimetres":lower}));
            let mut largest = vec![];
            let mut bound = 0;
            for (slot, p) in pieces.iter().enumerate() {
                let mut upper = upper::millimetres(&tree, &faces, s.targets[level], &p.fan);
                if id == "sh019"
                    && level == 1
                    && self.labels[slot].starts_with("elliptical service loop sector ")
                {
                    upper = upper.min(upper::millimetres(&tree, &faces, 1200, &p.fan));
                }
                bound = bound.max(upper);
                let mut record = Value::Null;
                if !samples[slot].is_empty() {
                    let pts = samples[slot].iter().map(|v| v.point).collect::<Vec<_>>();
                    let (i, d) = worst(&tree, &pts)?;
                    let face = tree.hit(pts[i]).1;
                    record = json!({"point":pts[i],"face":face,"metres":d,"beyondPaddingMetres":(d-RADIUS).max(0.),"closestPoint":samples::closest(pts[i],faces[face])});
                    largest.push((d, slot, i));
                }
                rows[slot]["comparisons"][lod] =
                    json!({"largestExposedSample":record,"fullRoundedPieceUpperMillimetres":upper});
            }
            largest.sort_by(|a, b| b.0.total_cmp(&a.0));
            for &(d, k, i) in largest.get(..2).ok_or("missing exposed supports")? {
                let rec = &mut rows[k]["comparisons"][lod]["largestExposedSample"];
                let sample = &samples[k][i];
                let lower = (d * 1000.) as i64 - 1;
                sample.certify(&pieces, k, &exact_faces, lower)?;
                rec["certifiedLowerMillimetres"] = json!(lower);
                rec["supportFacetWeightNumeratorsOver12"] = json!(sample.weights);
                let ids = sample
                    .face
                    .iter()
                    .map(|p| {
                        self.groups[k]
                            .iter()
                            .find(|&&v| self.cloud[v] == *p)
                            .ok_or("unbound support vertex")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                rec["supportFacetGlobalVertices"] = json!(ids);
            }
            summary[lod] = json!({"certifiedUpperMillimetres":bound,"largestExposedSample":rows[largest[0].1]["comparisons"][lod]["largestExposedSample"]});
        }
        mandatory.reverse();
        Ok(
            json!({"hull":id.to_uppercase(),"legacyRevision":self.revision,"manifestSha256":s.manifest,"nominalPaddingMetres":RADIUS,"pieceCount":rows.len(),"sourceComparisons":summary,"mandatoryCrossSourceVertices":mandatory,"perPiece":rows,
            "method":"Exact calibrated dyadic hull-fan and outward-rounded patch coverage give a conservative upper bound including occluded piece surfaces. Exact point-to-triangle checks certify the largest nominated source vertices and two largest exposed samples against each distinct source. Sampling alone cannot prove a maximum.",
            "scope":"Source-only directed surface bounds. Actual station/render/native/runtime acceptance remains separate."}),
        )
    }
}
pub(crate) fn run(args: &[String]) -> ResultOf<()> {
    let id = args.first().ok_or("expected hull ID")?;
    if id == "sh039" {
        return vulture::run(&args[1..]);
    }
    let mut folder = Path::new("assets/fleet").join(id);
    let mut write = false;
    let mut iter = args[1..].iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--assets" => folder = iter.next().ok_or("missing assets directory")?.into(),
            "--write" => write = true,
            _ => return Err("unknown surface audit option".into()),
        }
    }
    let all = profiles()?;
    let s = all.get(id).ok_or("unknown audit hull")?;
    let report = Source::load(id, s, &folder)?.measure(id, s)?;
    let out = Path::new("integration")
        .join(&s.folder)
        .join("SURFACE-FIT.json");
    let bytes = fs::read(&out)?;
    check(&bytes, &s.receipt)?;
    let data = serde_json::to_string_pretty(&report)? + "\n";
    if write {
        fs::write(out, data)?
    } else {
        print!("{data}")
    }
    Ok(())
}
