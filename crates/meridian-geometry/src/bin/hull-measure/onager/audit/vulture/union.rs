use super::*;
impl Survey {
    pub(super) fn supports(&self, proposal: bool) -> ResultOf<(Source, Vec<Piece>)> {
        let topo = &self.topology;
        let fans = if proposal {
            &topo.candidate
        } else {
            &topo.original
        };
        let other = &self.bodies[if proposal { 2 } else { 1 }];
        let detail = &self.bodies[0];
        let cloud = [detail.points.as_slice(), other.points.as_slice()].concat();
        let mut slots = BTreeMap::new();
        for (i, &slot) in detail.ids.iter().chain(&other.ids).enumerate() {
            slots.entry(slot).or_insert_with(Vec::new).push(i)
        }
        let count = if proposal { 169 } else { 177 };
        if slots.len() != count || fans.len() != count {
            return Err("invalid support inventory".into());
        }
        let labels = slots
            .keys()
            .map(|&i| topo.names.get(i as usize).cloned())
            .collect::<Option<Vec<_>>>()
            .ok_or("unknown label")?;
        let s = Source {
            cloud,
            groups: slots.into_values().collect(),
            labels,
            revision: Value::Null,
            faces: vec![],
        };
        let pieces = s.rebuild(&serde_json::to_vec(fans)?, count)?;
        Ok((s, pieces))
    }
    pub(super) fn union(&self, name: &str, samples_only: bool) -> ResultOf<Value> {
        let (source, pieces) = self.supports(name == "candidate")?;
        let samples = (0..pieces.len())
            .map(|i| samples::exposed(&pieces, i))
            .collect::<Vec<_>>();
        let mut rows = source
            .labels
            .iter()
            .zip(&samples)
            .map(|(s, pts)| json!({"piece":s,"exposedSamples":pts.len(),"comparisons":{}}))
            .collect::<Vec<_>>();
        let mut bounds = json!({});
        let mut summary = json!({});
        let choices = if name == "candidate" {
            &self.nominations.candidate
        } else {
            &self.nominations.original
        };
        for (level, (body, lod)) in self.bodies.iter().zip(LEVELS).take(2).enumerate() {
            let faces = body.faces();
            let tree = Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>());
            let mut cutoff = 0.0_f64;
            for (p, g) in pieces.iter().zip(&source.groups) {
                let pts = p
                    .fan
                    .iter()
                    .copied()
                    .flat_map(split)
                    .flat_map(split)
                    .map(|[a, b, c]| from_fn(|i| (a[i] + b[i] + c[i]) / 3.))
                    .chain(g.iter().map(|&i| source.cloud[i]))
                    .collect::<Vec<_>>();
                cutoff = cutoff.max(worst(&tree, &pts)?.1);
            }
            let target = (cutoff * 1000.).ceil() as i64 + 45;
            bounds[lod] = json!(target);
            let mut bound = 0;
            let mut largest = None;
            for (k, p) in pieces.iter().enumerate() {
                let pts = samples[k].iter().map(|s| s.point).collect::<Vec<_>>();
                let mut row = json!({"largestSample":null});
                if !pts.is_empty() {
                    let (i, f, closest, d) = air::farthest(
                        &tree,
                        &faces,
                        &pts,
                        choices[k][level].0.ok_or("missing nomination")?,
                    )?;
                    row["largestSample"] = json!({"metres":d,"beyondPaddingMetres":(d-RADIUS).max(0.),"point":pts[i],"closestPoint":closest,"face":f});
                    if largest.is_none_or(|(prev, _, _)| d > prev) {
                        largest = Some((d, k, i))
                    }
                }
                if !samples_only {
                    let upper =
                        upper::replay(&tree, &faces, target, &p.fan, &choices[k][level].1, 6);
                    bound = bound.max(upper);
                    row["fullUpperMillimetres"] = json!(upper)
                }
                rows[k]["comparisons"][lod] = row;
            }
            let (d, k, i) = largest.ok_or("no exposed samples")?;
            let lower = (d * 1000.) as i64 - 1;
            let sample = &samples[k][i];
            let exact_faces = faces.iter().map(|f| f.map(exact)).collect::<Vec<_>>();
            sample.certify(&pieces, k, &exact_faces, lower)?;
            let mut record = rows[k]["comparisons"][lod]["largestSample"].clone();
            let ids = sample
                .face
                .iter()
                .map(|p| source.groups[k].iter().find(|&&v| source.cloud[v] == *p))
                .collect::<Option<Vec<_>>>()
                .ok_or("missing global support corner")?;
            record["certifiedLowerMillimetres"] = json!(lower);
            record["supportFacetGlobalVertices"] = json!(ids);
            record["supportFacetWeightNumeratorsOver12"] = json!(sample.weights);
            rows[k]["comparisons"][lod]["largestSample"] = record.clone();
            summary[lod] = json!({"piece":source.labels[k],"largestCertifiedExposedSample":record});
            if !samples_only {
                summary[lod]["fullUpperMillimetres"] = json!(bound)
            }
        }
        Ok(
            json!({"hull":"SH039","union":name,"samplesOnly":samples_only,"roundingMetres":RADIUS,"groups":pieces.len(),"refinementCutoffMillimetres":bounds,"summary":summary,"pieces":rows}),
        )
    }
}
