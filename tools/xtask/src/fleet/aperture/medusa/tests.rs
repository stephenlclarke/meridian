use super::*;
#[test]
fn verified_trial_and_finite_stock() -> Result<()> {
    flight(true)?;
    finite::stock(true)
}
#[test]
fn altered_trial_inputs_and_open_edges_are_rejected() {
    assert!(supports(b"altered").is_err());
    assert!(collision(b"altered").is_err());
    assert!(closed(&[[0, 1, 2]]).is_err());
    assert!(closed(&[[0, 1, 0]]).is_err());
    assert!(closed(&[[0, 1, 2], [0, 1, 2]]).is_err());
}
#[test]
fn independent_box_and_impulse() -> Result<()> {
    let c = [1., 2., 3.];
    let d = [2., 4., 6.];
    let mut raw = moments::Moments::default();
    raw.solid(12., c, d);
    let (centre, t) = raw.properties();
    assert!(norm(sub(centre, c)) < 1e-14);
    assert!(
        t.iter()
            .zip([52., 0., 0., 0., 40., 0., 0., 0., 20.])
            .all(|(&a, b)| (a - b).abs() < 1e-12)
    );
    assert!(
        norm(sub(
            moments::solve([[4., 1., 0.], [1., 3., 0.], [0., 0., 2.]], [1., 0., 0.])?,
            [3. / 11., -1. / 11., 0.]
        )) < 1e-14
    );
    let mut geometry: Value =
        serde_json::from_slice(&fs::read(root().join(PROOF).join("FINITE-STOCK.json"))?)?;
    let g = &mut geometry["finiteIntrinsicHardware"][0]["equivalentDistributionGeometry"];
    g["vertices"] = json!(finite::corners(c, [1., 2., 3.]));
    let m = Mesh::new(g, 1.)?;
    let tris = finite::volume(&m, &m.triangles)?;
    assert!(finite::volume(&m, &m.triangles[1..]).is_err());
    finite::certify(&tris, c, c)?;
    assert!(finite::certify(&tris, [1e6; 3], d).is_err());
    assert!(finite::certify(&tris, c, d).is_err());
    for x in [0., 1.] {
        assert!(!finite::separate(
            ([0.; 3], [1.; 3]),
            ([x, 0., 0.], [1.; 3])
        ));
    }
    Ok(())
}
#[test]
fn studio_preserves_both_meshes_and_materials() -> Result<()> {
    assert_eq!(
        sha(&inspection::definition()?),
        "5e92d658f55a41c7364204b823bce3f6c917edb42eb35e855751601b868c499c"
    );
    Ok(())
}
#[test]
fn wrong_owner_and_service_grants_refused() -> Result<()> {
    let files = finite::inputs()?;
    let r3 = model(&files["SH171-R3.toml"])?;
    let mut record: Value = serde_json::from_slice(&files["FINITE-STOCK.json"])?;
    let old: Value = serde_json::from_slice(&files["SH171-engineering.json"])?;
    let classes: Value = serde_json::from_slice(&files["MEDUSA-FLAGSHIP.json"])?;
    record["operatingAuthorityGranted"] = json!(true);
    assert!(finite::authority(&record, &r3, &old, &classes["configurations"]).is_err());
    let src = resource(&files["SH171-resource.toml"])?;
    let native = Mesh::new(&src["nativeDesign"], 5. / 41.)?;
    let owners: Value = serde_json::from_slice(&files["SH171-ownership.json"])?;
    let opposite = &owners["models"]["nativeDesign"]["parts"][35];
    let start = index(&opposite["faceStart"])?;
    let tris = finite::volume(
        &native,
        &native.triangles[start..start + index(&opposite["faceCount"])?],
    )?;
    let p = &record["finiteIntrinsicHardware"][0];
    assert!(
        finite::certify(
            &tris,
            point(&p["centreMetres"])?,
            point(&p["dimensionsMetres"])?
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn shield_supports_match_the_certified_medusa_mesh() -> Result<()> {
    inspection::build(true)?;
    let actual = inspection::shield()?;
    assert!(actual == fs::read(root().join(PROOF).join("SHIELD-FIT.json"))?);
    Ok(())
}
