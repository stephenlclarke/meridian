use super::*;
#[test]
fn rejects_short_and_unaccounted_supports() {
    assert!(counted(&[2, 0], 1).is_err());
    assert!(counted(&[1, 0, 3], 1).is_err());
    assert!(counted(&[], 1).is_err());
}
#[test]
fn invalid_nominations_cannot_replace_the_geometric_maximum() {
    let faces = [
        [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        [[0., 0., 3.], [1., 0., 3.], [0., 1., 3.]],
    ];
    let tree = measure::index(&faces);
    let points = [[0., 0., 1.], [0., 0., 0.]];
    assert!(measure::farthest(&tree, &faces, &points, [0, 0]).is_ok());
    for nominee in [[1, 0], [0, 1], [2, 0], [0, 2]] {
        assert!(measure::farthest(&tree, &faces, &points, nominee).is_err())
    }
}
#[test]
fn exact_source_ties_and_independent_sensor_bound() -> ResultOf<()> {
    let plans: BTreeMap<String, Plan> =
        serde_json::from_str(include_str!("../../air/profiles.json"))?;
    assert_eq!(plans.len(), 19);
    let p = &plans["sh037"];
    let s = load("sh037", p)?;
    let f = measure::triangles(p, &s, 0);
    let faces = f.iter().map(|t| t.map(exact)).collect::<Vec<_>>();
    let v = exact(s.cloud[6038]);
    let tree = mesh::Index::new(faces)?;
    let hit = tree.nearest(&v);
    assert_eq!(hit.faces, [3654, 3655, 3658, 3659, 3661]);
    let shared = tree.triangles[3654]
        .iter()
        .filter(|p| hit.faces.iter().all(|&i| tree.triangles[i].contains(p)))
        .collect::<Vec<_>>();
    assert_eq!(shared.len(), 1);
    let d = mesh::sub(&v, shared[0]);
    assert_eq!(mesh::dot(&d, &d) * hit.distance.1, hit.distance.0);
    let slot = s
        .labels
        .iter()
        .position(|s| s == "positive-sensor")
        .ok_or("missing positive sensor")?;
    let grid = mesh::Index::new(f.into_iter().map(measure::grid).collect())?;
    assert!(measure::authored(&s, p.levels[0][1] + p.levels[1][1], slot, &grid, 905)? <= 905);
    Ok(())
}

#[test]
fn depth_eight_profiles_require_original_meshes_and_non_degenerate_fans() -> ResultOf<()> {
    let plans: BTreeMap<String, Plan> =
        serde_json::from_str(include_str!("../../air/profiles.json"))?;
    for (id, levels, count) in [
        ("sh036", [[1790, 3468], [114, 192]], 24),
        ("sh041", [[2172, 4236], [128, 224]], 23),
    ] {
        let p = &plans[id];
        assert_eq!(p.levels, levels);
        let mut s = load(id, p)?;
        assert_eq!(s.cloud.len(), levels[0][0] + levels[1][0]);
        assert_eq!(s.labels.len(), count);
        assert_eq!(s.groups.len(), count);
        let mut ids = s.groups.iter().flatten().copied().collect::<Vec<_>>();
        ids.sort_unstable();
        assert!(ids.into_iter().eq(0..s.cloud.len()));
        for changed in ["SOURCE-GEOMETRY.json", "source-triangles.bin"] {
            let result = load_from(id, p, |name| {
                let mut bytes = fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../assets/fleet")
                        .join(id)
                        .join(name),
                )?;
                if name == changed {
                    if name.ends_with(".json") {
                        bytes.push(b' ')
                    } else if let Some(b) = bytes.last_mut() {
                        *b ^= 1
                    }
                }
                Ok(bytes)
            });
            assert!(result.is_err());
        }
        let data = fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/bin/hull-measure/onager/air")
                .join(format!("{id}.json")),
        )?;
        check(&data, &p.topology)?;
        s.cloud.fill([0.; 3]);
        assert!(s.rebuild(&data, count).is_err());
    }
    Ok(())
}

#[test]
fn goshawk_invalid_coordinates_assignments_and_hashes() -> ResultOf<()> {
    use sha2::{Digest, Sha256};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fleet/sh008");
    for (key, offset, replacement) in [
        ("source.vertices", 0, b"BADMAGIC".to_vec()),
        ("source.vertices", 16, f64::NAN.to_le_bytes().to_vec()),
        ("source-triangles.bin", 0, 2072_u32.to_le_bytes().to_vec()),
        ("source-piece-membership.bin", 0, vec![1]),
    ] {
        let mut p: Plan = serde_json::from_str(include_str!("goshawk-plan.json"))?;
        let mut data = fs::read(dir.join(key))?;
        data[offset..offset + replacement.len()].copy_from_slice(&replacement);
        let read = |name: &str| {
            if name == key {
                Ok(data.clone())
            } else {
                Ok(fs::read(dir.join(name))?)
            }
        };
        assert!(load_from("sh008", &p, read).is_err());
        p.inputs.insert(
            key.into(),
            Sha256::digest(&data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        );
        assert!(load_from("sh008", &p, read).is_err());
    }
    Ok(())
}
#[test]
fn goshawk_tetrahedron_proofs_require_exposure_and_actual_support() -> ResultOf<()> {
    let points = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let fan = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let p = piece(0, &points, &[0; 4], &fan)?;
    let outer = piece(0, &points.map(|p| p.map(|x| 10. * x - 2.)), &[0; 4], &fan)?;
    let all = [p, outer];
    let pts = samples::exposed(&all[..1], 0);
    assert_eq!(pts.len(), 76);
    assert!(samples::exposed(&all, 0).is_empty());
    let plane = |z| [[-2., -2., z], [6., -2., z], [-2., 6., z]];
    let tree = measure::index(&[plane(0.)]);
    for target in [1200, 0] {
        assert!((1020..=1021).contains(&upper::replay(
            &tree,
            &[plane(0.)],
            target,
            &all[0].fan,
            &[],
            2
        )))
    }
    let mut witness = pts
        .into_iter()
        .find(|p| p.point[2] < 0. && p.weights.iter().all(|&x| x > 0))
        .ok_or("no rounded witness")?;
    let surface = [plane(-1.).map(exact)];
    witness.certify(&all[..1], 0, &surface, 979)?;
    assert!(witness.certify(&all, 0, &surface, 979).is_err());
    assert!(witness.certify(&all[..1], 0, &surface, 1099).is_err());
    witness.point[2] -= 0.001;
    assert!(witness.certify(&all[..1], 0, &surface, 979).is_err());
    let mut bad = points.to_vec();
    bad.push([1., 1., 1.]);
    assert!(piece(0, &bad, &[0; 5], &fan).is_err());
    Ok(())
}
