use super::*;
pub(super) fn parts(s: &Ship) -> [(&Value, &Value); 3] {
    [
        (&s.source["design"], &s.owners["design"]["parts"]),
        (
            &s.source["nativeDesign"],
            &s.owners["nativeDesign"]["parts"],
        ),
        (&s.repair["nativeCandidate"], &s.repair["parts"]),
    ]
}
pub(super) fn fidelity(s: &Ship) -> Result<Value> {
    let all = parts(s);
    let meshes = all
        .iter()
        .map(|(m, _)| Mesh::new(m, SCALE))
        .collect::<Result<Vec<_>>>()?;
    let trees = meshes
        .iter()
        .map(|m| fit::tree(&m.points, &m.triangles))
        .collect::<Result<Vec<_>>>()?;
    let mut changes = vec![];
    for (old, new) in array(all[1].1)?.iter().zip(array(all[2].1)?) {
        let a = Section::extract(all[1].0, old)?;
        let b = Section::extract(all[2].0, new)?;
        if old["name"] != new["name"] || fidelity::materials(&a)? != fidelity::materials(&b)? {
            return Err("invalid section".into());
        }
        if a != b {
            changes.push(json!({"index":new["index"],"name":new["name"],
 "candidateToArchivedUpperMm":fit::upper(&fidelity::solid(&b,SCALE,true,false)?,&b.faces,&trees[1],1000,true)?,
 "archivedToCandidateUpperMm":fit::upper(&fidelity::solid(&a,SCALE,true,false)?,&a.faces,&trees[2],1000,true)?}));
        }
    }
    let mut bounds = json!({});
    for (i, j, name) in [
        (1, 2, "archivedNativeToCandidateNative"),
        (2, 1, "candidateNativeToArchivedNative"),
        (0, 2, "detailedToCandidateNative"),
        (2, 0, "candidateNativeToDetailed"),
        (0, 1, "detailedToArchivedNative"),
        (1, 0, "archivedNativeToDetailed"),
    ] {
        bounds[name] = json!(fit::upper(
            &meshes[i].points,
            &meshes[i].triangles,
            &trees[j],
            1000,
            true
        )?);
    }
    Ok(
        json!({"unchangedParts":29-changes.len(),"resampledParts":changes,"silhouetteOffsetsMm":{"detailed":fidelity::silhouette(&meshes[0].points,&meshes[2].points)?["maxSampledSilhouetteOffsetMillimetres"],"archivedNative":fidelity::silhouette(&meshes[1].points,&meshes[2].points)?["maxSampledSilhouetteOffsetMillimetres"]},"wholeSurfaceUpperMm":bounds}),
    )
}
pub(super) fn rounded(s: &Ship) -> Result<Value> {
    let [a, b] = ["design", "nativeDesign"].map(|k| {
        let m = Mesh::new(&s.source[k], SCALE)?;
        fit::tree(&m.points, &m.triangles)
    });
    let (a, b) = (a?, b?);
    let topology: Vec<Vec<Face>> = serde_json::from_slice(include_bytes!("topology.json"))?;
    let mut groups = vec![vec![]; topology.len()];
    for k in ["detail", "native"] {
        let m = &s.studio[k];
        for (p, g) in array(&m["vertices"])?.iter().zip(array(&m["groups"])?) {
            groups
                .get_mut(index(g)?)
                .ok_or("unknown support")?
                .push(point(p)?.map(|v| v * SCALE));
        }
    }
    let mut rows = vec![];
    let mut maxima = [0; 2];
    for (i, (pts, faces)) in groups.iter().zip(&topology).enumerate() {
        fit::certify(pts, faces)?;
        let d = 20 + fit::upper(pts, faces, &a, 1000, true)?;
        let n = 20 + fit::upper(pts, faces, &b, 1000, true)?;
        maxima = [maxima[0].max(d), maxima[1].max(n)];
        rows.push(json!({"group":i,"design":d,"nativeDesign":n}));
    }
    Ok(
        json!({"units":"mm","includesBuriedFaces":true,"groups":rows.len(),"roundedSurfaceUpper":{"design":maxima[0],"nativeDesign":maxima[1]},"perGroupUpper":rows}),
    )
}

#[cfg(test)]
#[test]
fn every_rounded_support_and_both_source_surfaces() -> Result<()> {
    let s = Ship::load()?;
    for (path, value) in [
        ("REPAIRED-FIDELITY.json", fidelity(&s)?),
        ("ROUNDED-FIT.json", rounded(&s)?),
    ] {
        let data = format!("{}\n", serde_json::to_string_pretty(&value)?);
        assert_eq!(data, fs::read_to_string(root().join(DIR).join(path))?);
    }
    Ok(())
}
