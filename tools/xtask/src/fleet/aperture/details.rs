use super::*;
impl Source {
    pub(super) fn crossmember(&self, j: &Value) -> Result<Value> {
        let mut row = self.joint(j)?;
        let mut gaps = vec![];
        let bodies = array(&j["primaryBodyRanges"])?;
        let faces = array(&j["faceRanges"])?;
        if bodies.len() * 2 != faces.len() {
            return Err("wrong crossmember inventory".into());
        }
        for (a, b) in bodies.iter().zip(faces.iter().step_by(2)) {
            let gap = self.vertical(a, b)?;
            let mm = (gap * Z::from(1000)).floor().to_integer();
            if mm < Z::from(360) {
                return Err("primary body clearance lost".into());
            }
            gaps.push(mm.to_i64().ok_or("spacing overflow")?);
        }
        row["primaryBodyToCrossmemberVerticalGapMillimetres"] = json!(gaps);
        Ok(row)
    }
    fn vertical(&self, bottom: &Value, top: &Value) -> Result<Q> {
        let extreme = |span: &Value, hi: bool| -> Result<Q> {
            let vertices = self.section(span)?.into_iter().flatten().map(|[_, y, _]| y);
            (if hi { vertices.max() } else { vertices.min() }).ok_or("empty surface".into())
        };
        Ok(extreme(top, false)? - extreme(bottom, true)?)
    }
    fn rail(&self, v: &Value) -> Result<f64> {
        self.check(&v[0], &json!(0))?;
        self.check(&v[1], &json!(2))?;
        let gap = self.vertical(&v[0], &v[1])?;
        if !(Q::new(99.into(), 1000.into())..=Q::new(101.into(), 1000.into())).contains(&gap) {
            return Err("pallet rail spacing".into());
        }
        real(gap)
    }
    fn bridge(&self, v: &Value) -> Result<f64> {
        let panel = |r: &Value| -> Result<_> {
            let tris = self
                .section(r)?
                .into_iter()
                .filter(|t| t.iter().all(|p| p[0].is_zero()))
                .collect::<Vec<_>>();
            let [a, b] = tris.as_slice() else {
                return Err("wrong bridge panel".into());
            };
            let points = a.iter().chain(b).cloned().collect::<BTreeSet<_>>();
            let [lo, hi] = contact::bounds(&points.iter().cloned().collect::<Vec<_>>())?;
            if points.len() != 4
                || points
                    .iter()
                    .any(|p| (1..3).any(|i| p[i] != lo[i] && p[i] != hi[i]))
            {
                return Err("invalid bridge rectangle".into());
            }
            let both = a.iter().filter(|p| b.contains(p)).collect::<Vec<_>>();
            if both.len() != 2 || (1..3).any(|k| both[0][k] == both[1][k]) {
                return Err("missing shared diagonal".into());
            }
            let area = |[p, q, r]: &Face| {
                (&q[1] - &p[1]) * (&r[2] - &p[2]) - (&q[2] - &p[2]) * (&r[1] - &p[1])
            };
            let x = area(a);
            if x.is_zero() || x != area(b) || x.abs() != (&hi[1] - &lo[1]) * (&hi[2] - &lo[2]) {
                return Err("invalid bridge orientation".into());
            }
            Ok((points, x))
        };
        let (a, x) = panel(&v[0])?;
        let (b, y) = panel(&v[1])?;
        if a != b || x != -y {
            return Err("bridge faces do not mate".into());
        }
        real(x.abs())
    }
    fn arches(&self, d: &Value) -> Result<Value> {
        let mut expected = BTreeSet::new();
        for side in ["left", "right"] {
            for name in [
                "under-arch-channel",
                "fore-arch-shoulder",
                "mid-arch-shoulder",
                "aft-arch-shoulder",
            ] {
                expected.insert(format!("{side}-{name}"));
            }
        }
        let mut blocked = json!({});
        for a in array(&d["mergedArches"])? {
            let name = string(&a["route"])?;
            if !expected.remove(name) {
                return Err("wrong arch route".into());
            }
            let (tri, delta) = sweep(
                array(&d["routes"])?
                    .iter()
                    .find(|r| r["name"] == name)
                    .ok_or("missing arch route")?,
            )?;
            let slots: Vec<usize> = serde_json::from_value(a["supportSlots"].clone())?;
            if !matches!(slots.len(), 2 | 4)
                || slots.iter().any(|&i| i >= self.pieces.len())
                || slots.windows(2).any(|s| s[1] != s[0] + 1)
            {
                return Err("nonadjacent supports".into());
            }
            let mut pts = BTreeSet::new();
            for id in array(&a["nativeVertices"])? {
                let k = index(id)?;
                if k >= 206 {
                    return Err("unknown original arch point".into());
                }
                let p = &self.points[self.native + k];
                if !slots.iter().any(|&slot| self.pieces[slot].contains(p)) || !pts.insert(p) {
                    return Err("invalid merged support witness".into());
                }
            }
            if !matches!(pts.len(), 2 | 4)
                || !delta[0].is_zero()
                || !delta[1].is_zero()
                || delta[2].is_zero()
                || tri.iter().any(|p| p[2] != tri[0][2])
            {
                return Err("wrong arch sweep".into());
            }
            let pt: P =
                from_fn(|i| pts.iter().map(|v| v[i].clone()).sum::<Q>() / Z::from(pts.len()));
            let weights = contact::weights(tri.each_ref().map(|p| [&p[0], &p[1]]), &pt[0], &pt[1])
                .ok_or("degenerate arch sweep")?;
            let t = (&tri[0][2] - &pt[2]) / &delta[2];
            if weights.iter().any(|x| x <= &Q::zero())
                || t <= Q::zero()
                || t >= Q::from_integer(1.into())
            {
                return Err("witness outside arch sweep".into());
            }
            blocked[name] = json!(floats(pt)?);
        }
        if !expected.is_empty() {
            return Err("missing paired arch controls".into());
        }
        Ok(blocked)
    }
    fn backing(&self, v: &Value) -> Result<Value> {
        let mut rows = vec![];
        let ranges = array(&v["faces"])?;
        if ranges.len() != 4 {
            return Err("wrong glazing faces".into());
        }
        for (i, r) in ranges.iter().enumerate() {
            self.check(r, &json!(3 + i % 2))?
        }
        for ray in array(&v["rays"])? {
            let axis = index(&ray["axis"])?;
            let axes: Vec<_> = (0..3).filter(|&i| i != axis).collect();
            let [u, v] = axes.as_slice() else {
                return Err("wrong glazing axis".into());
            };
            let [x, y]: [f64; 2] = serde_json::from_value(ray["crossSection"].clone())?;
            let hits = |span: &Value| -> Result<Vec<Q>> {
                let mut vals = vec![];
                for f in self.section(span)? {
                    let Some(w) =
                        contact::weights(f.each_ref().map(|p| [&p[*u], &p[*v]]), &q(x)?, &q(y)?)
                    else {
                        continue;
                    };
                    if w.iter().any(Signed::is_negative) {
                        continue;
                    }
                    if w.iter().any(Zero::is_zero) {
                        return Err("ray hit a glazing edge".into());
                    }
                    vals.push(w.iter().zip(f).map(|(n, p)| n * &p[axis]).sum())
                }
                vals.sort();
                Ok(vals)
            };
            for (mesh, spans) in ["detailed", "originalNative"]
                .into_iter()
                .zip(ranges.as_chunks::<2>().0)
            {
                let (a, b) = (hits(&spans[0])?, hits(&spans[1])?);
                if a.len() != 2
                    || b.len() != 4
                    || !(b[0] < b[1] && b[1] < a[0] && a[0] < a[1] && a[1] < b[2] && b[2] < b[3])
                {
                    return Err("missing opaque backing".into());
                }
                rows.push(json!({"mesh":mesh,"axis":axis,"recessMetres":[real(&a[0]-&b[1])?,real(&b[2]-&a[1])?]}))
            }
        }
        if rows.len() != 4 {
            return Err("missing glazing direction".into());
        }
        Ok(Value::Array(rows))
    }
    pub(super) fn details(&self, id: &str, data: &Value, out: &mut Value) -> Result<()> {
        match id {
            "sh027" => {
                out["bridgeMatingAreaSquareMetres"] = json!(
                    array(&data["bridgeSeams"])?
                        .iter()
                        .map(|v| self.bridge(v))
                        .collect::<Result<Vec<_>>>()?
                )
            }
            "sh029" => {
                out["originalTopRailGapsMetres"] = json!(
                    array(&data["palletAndRailRanges"])?
                        .iter()
                        .map(|v| self.rail(v))
                        .collect::<Result<Vec<_>>>()?
                )
            }
            "sh032" => out["mergedArchBlockedPointsMetres"] = self.arches(data)?,
            "sh037" => out["originalGlazingBacking"] = self.backing(&data["glazingBacking"])?,
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_touching_rails_wrong_material_and_non_diagonal_bridge() -> Result<()> {
        let mut s = Source {
            points: [[0., 0., 0.], [0., 0., 1.], [0., 1., 0.], [0., 1., 1.]]
                .map(exact)
                .to_vec(),
            faces: vec![[0, 1, 2], [0, 1, 3]],
            materials: vec![0, 2],
            pieces: vec![],
            membership: vec![],
            native: 0,
        };
        let rails = json!([[0, 1], [1, 2]]);
        assert_eq!(
            s.rail(&rails)
                .err()
                .ok_or("accepted invalid geometry")?
                .to_string(),
            "pallet rail spacing"
        );
        s.materials[1] = 0;
        assert!(s.rail(&rails).is_err());
        assert_eq!(
            s.bridge(&json!([[0, 2], [0, 2]]))
                .err()
                .ok_or("accepted invalid geometry")?
                .to_string(),
            "missing shared diagonal"
        );
        Ok(())
    }
    #[test]
    fn split_arch_needs_a_witness_inside_the_original_sweep() -> Result<()> {
        let plan: Value = serde_json::from_str(include_str!(
            "../../../../../crates/meridian-geometry/src/bin/hull-measure/onager/air/profiles.json"
        ))?;
        let mut data: Value = serde_json::from_slice(&fs::read(
            root().join("integration/sh032-panther-explorer/FIXTURES.json"),
        )?)?;
        let src = Source::load("sh032", &plan["sh032"], &data)?;
        src.arches(&data)?;
        for row in data["routes"].as_array_mut().ok_or("routes")? {
            for point in row["triangle"].as_array_mut().ok_or("corners")? {
                point[0] = json!(num(&point[0])? + 100.);
            }
        }
        assert_eq!(
            src.arches(&data)
                .err()
                .ok_or("accepted invalid geometry")?
                .to_string(),
            "witness outside arch sweep"
        );
        Ok(())
    }
}
