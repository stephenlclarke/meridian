use super::*;
use std::collections::BTreeSet;
fn axis(n: V) -> [i64; 3] {
    n.map(|x| (x * 1048576.).round_ties_even() as i64)
}
fn bound(axis: [i64; 3], p: &Point, points: &[Point]) -> ResultOf<i64> {
    let n = axis.map(Z::from);
    let maximum = points
        .iter()
        .map(|x| mesh::dot(&n, x))
        .max()
        .ok_or("empty support")?;
    let gap = mesh::dot(&n, p) - maximum;
    let norm = mesh::dot(&n, &n);
    if norm <= Z::from(0) || gap <= Z::from(0) {
        return Err("invalid separating axis".into());
    }
    let lower = ((gap * Z::from(1000)).pow(2) - Z::from(1)) / (scale().pow(2) * norm);
    Ok(lower.sqrt().to_i64().ok_or("gap overflow")? - 20)
}
fn interior(archive: &Body, cloud: &[V], vertex: usize, k: usize, x: i64) -> ResultOf<Value> {
    let face = archive.triangles[k];
    if !face.contains(&vertex) {
        return Err("missing witness vertex".into());
    }
    let weights = face.map(|i| if i == vertex { 998 } else { 1 });
    let point: Point = from_fn(|i| {
        face.iter()
            .zip(weights)
            .map(|(&v, w)| &exact(archive.points[v])[i] * w)
            .sum()
    });
    let max = cloud
        .iter()
        .map(|&v| &exact(v)[0] * x)
        .max()
        .ok_or("empty hull")?;
    if &point[0] * x - max * 1000 <= scale() * 37 {
        return Err("interior witness no longer strictly outside".into());
    }
    let coords = point.map(|n| Q::new(n, scale() * 1000).to_f64());
    Ok(
        json!({"nativeVertex":vertex,"nativeFace":k,"sourceFaceIndices":face,"barycentricNumeratorsOver1000":weights,"pointMetres":coords,"exactOutsideLowerMillimetres":17,"axis":[x,0,0]}),
    )
}
impl Survey {
    pub(super) fn coverage_gap(&self) -> ResultOf<Value> {
        let (_, pieces) = self.supports(true)?;
        let mut best = f64::NEG_INFINITY;
        let mut winner = 0;
        let mut directions = vec![];
        let original = &self.bodies[1];
        for (i, &p) in original.points.iter().enumerate() {
            let mut axes = vec![];
            let mut gap = f64::INFINITY;
            for piece in &pieces {
                let mut d = f64::NEG_INFINITY;
                let mut direction = [0.; 3];
                for &(n, h) in &piece.planes {
                    let margin = dot(n, p) - h;
                    if margin > d {
                        d = margin;
                        direction = n
                    }
                }
                for j in 0..3 {
                    for (sign, limit) in [(1., piece.higher[j]), (-1., piece.lower[j])] {
                        let margin = sign * (p[j] - limit);
                        if margin > d {
                            direction = [0.; 3];
                            direction[j] = sign;
                            d = margin
                        }
                    }
                }
                gap = gap.min(d - RADIUS);
                axes.push(axis(direction));
            }
            if gap > best {
                best = gap;
                winner = i;
                directions = axes
            }
        }
        let lower = (best * 1000.) as i64 - 1;
        let p = original.points[winner];
        if lower <= 0 {
            return Ok(
                json!({"hull":"SH039","candidateOriginalCoverage":{"certifiedOutsideWitness":false,"note":"No positive separating-plane witness found; this is not a containment proof."}}),
            );
        }
        for (a, piece) in directions.into_iter().zip(&pieces) {
            if bound(a, &exact(p), &piece.points)? < lower {
                return Err("unverified outside point".into());
            }
        }
        Ok(
            json!({"hull":"SH039","candidateOriginalCoverage":{"certifiedOutsideWitness":true,"archivedNativeVertex":winner,"pointMetres":p,"strictLowerMillimetresFromRoundedCandidateUnion":lower,"method":"Exact integer separating axes against every candidate support; no inference from viewport."}}),
        )
    }
    pub(super) fn shield(&self) -> ResultOf<Value> {
        let (src, _) = self.supports(true)?;
        let points = &src.cloud;
        let archive = &self.bodies[1];
        let all = points.iter().copied().map(exact).collect::<Vec<_>>();
        let mut planes = vec![];
        for t in &self.topology.exterior {
            if t.iter().any(|&i| i >= points.len()) {
                return Err("invalid exterior facet".into());
            }
            let [a, b, c] = t.map(|i| &all[i]);
            let normal = mesh::cross(&mesh::sub(b, a), &mesh::sub(c, a))
                .map(|v| v.to_f64().unwrap_or_default());
            let len = dot(normal, normal).sqrt();
            if !len.is_finite() || len == 0. {
                return Err("degenerate exterior".into());
            }
            let mut n = normal.map(|v| v / len);
            let mut h = dot(n, points[t[0]]);
            if points.iter().any(|&p| dot(n, p) > h + 1e-8) {
                n = n.map(|v| -v);
                h = -h;
            }
            if points.iter().any(|&p| dot(n, p) > h + 1e-8) {
                return Err("non supporting exterior".into());
            }
            planes.push((n, h))
        }
        let mut witnesses = vec![];
        let mut strongest = Value::Null;
        let mut highest = 0;
        let mut groups = BTreeSet::new();
        for (i, &p) in archive.points.iter().enumerate() {
            let mut gap = 0.001;
            let mut direction = None;
            for &(n, h) in &planes {
                let d = dot(n, p) - h - RADIUS;
                if d > gap {
                    gap = d;
                    direction = Some(axis(n))
                }
            }
            if let Some(a) = direction {
                let mm = bound(a, &exact(p), &all)?;
                if mm <= 0 {
                    return Err("unconfirmed exterior gap".into());
                }
                let name = &self.topology.names[archive.ids[i] as usize];
                groups.insert(name);
                let row = json!({"archivedNativeVertex":i,"sourceGroup":name,"axisIntegerCoefficients":a,"strictOutsideLowerMillimetres":mm});
                if mm > highest {
                    strongest = row.clone();
                    highest = mm;
                }
                witnesses.push(row)
            }
        }
        let missing = groups
            .iter()
            .filter(|s| s.contains("-nacelle-panel-"))
            .copied()
            .collect::<BTreeSet<_>>();
        let total = archive
            .triangles
            .iter()
            .filter(|t| missing.contains(&self.topology.names[archive.ids[t[0]] as usize]))
            .count();
        let faces = self.bodies[2].triangles.len();
        if witnesses.len() < 100 || missing.is_empty() || total <= 512 - faces {
            return Err("expected panel cap blocker".into());
        }
        let inside = [
            interior(archive, points, 787, 1427, 1)?,
            interior(archive, points, 1459, 2471, -1)?,
        ];
        Ok(
            json!({"hull":"SH039","candidate":"SH039-DERIVED-NATIVE-508","state":"NO_GROUP_ONLY_CORRECTION_WITH_UNCHANGED_CANDIDATE_POINTS","detailedSourceFacesContainedByOwnConvexGroups":self.bodies[0].triangles.len(),"archivedOriginalCoverage":false,"method":"Every regrouping of existing points lies inside their full convex hull; exact integer separating-axis witnesses include 20 mm rounding. Whole candidate hull used only as an impossibility bound, never as proposed collision geometry.","previousLocalWitnessNativeVertex":1017,"certifiedOutsideGlobalRoundedHullVertexCount":witnesses.len(),"affectedSourceGroups":groups,"strongestWitness":strongest,"strictOriginalTriangleInteriorWitnesses":inside,"missingClosedNacellePanelGroups":missing.len(),"completeMissingPanelSourceFaces":total,"candidateFaces":faces,"faceCap":512,"remainingFaces":512-faces,"completePanelAdditionWouldExceedCap":total>512-faces,"blockerLimit":"Proves no local regrouping of this candidate point set can work. Does not prove that every possible independently redesigned <=512-face native mesh is infeasible. A new approved topology or separately validated collision support stream is required.","outsideWitnesses":witnesses}),
        )
    }
}
