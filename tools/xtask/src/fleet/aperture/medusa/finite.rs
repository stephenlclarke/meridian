use super::*;
const CONTRACT: &str = "f1e1365586a3723bed5a87f1041d086ab7a7dd3c4ce9d665c6fedce1b39eb48f";
const STOCK: &str = "FINITE-STOCK.json";
const PLAN: &str = "FINITE-STOCK-PLAN.json";
const INPUTS: &str = "FINITE-STOCK-INPUTS.json";

pub(super) fn inputs() -> Result<Outputs> {
    let pins: OutputsDigest = serde_json::from_str(include_str!("stock.json"))?;
    let base = root().join(PROOF);
    let dir = root().join(ASSET);
    let mut files = Outputs::new();
    for (name, hash) in pins {
        if name.starts_with("LEGACY-") {
            let data = crate::geometry_history::historical_asset(&format!("{PROOF}/{name}"))?;
            require(sha(&data) == hash, "historical evidence digest")?;
        } else {
            files.insert(name.clone(), stream::pin(&base.join(name), &hash)?);
        }
    }
    let manifest: Vec<Value> = serde_json::from_slice(&files[INPUTS])?;
    require(manifest.len() == 5, "input inventory")?;
    for row in manifest {
        let name = string(&row["file"])?;
        let path = match name {
            "SH171-resource.toml" => dir.join("resource.toml.gz"),
            "SH171-model.json" => dir.join("native-export.json.gz"),
            "SH171-ownership.json" => base.join("original-ownership.json"),
            "SH171-engineering.json" => dir.join("engineering.json"),
            "SH171-R3.toml" => dir.join("contract.toml"),
            _ => return Err("unknown SH171 source".into()),
        };
        require(path.symlink_metadata()?.is_file(), "irregular input")?;
        let mut raw = fs::read(&path)?;
        if path.extension().is_some_and(|x| x == "gz") {
            let mut data = vec![];
            flate2::read::GzDecoder::new(&raw[..])
                .take(index(&row["bytes"])? as u64 + 1)
                .read_to_end(&mut data)?;
            raw = data;
        }
        require(
            raw.len() == index(&row["bytes"])?
                && row["sha256"] == sha(&raw)
                && files.insert(name.into(), raw).is_none(),
            "changed input bytes or duplicate",
        )?;
    }
    Ok(files)
}
type OutputsDigest = BTreeMap<String, String>;
pub(super) fn stage(path: &Path) -> Result<()> {
    let files = inputs()?;
    fs::create_dir(path)?;
    fs::create_dir(path.join("inputs"))?;
    for (name, bytes) in files {
        let dest = match name.as_str() {
            PLAN => path.join("MEDUSA-FINITE-PLAN.json"),
            INPUTS => path.join("INPUTS.json"),
            _ if name.starts_with("SH171-") => path.join("inputs").join(name),
            _ => continue,
        };
        fs::write(dest, bytes)?;
    }
    Ok(())
}

pub(super) fn corners(c: Point, h: Point) -> [Point; 8] {
    from_fn(|n| {
        from_fn(|i| {
            if n & (4 >> i) == 0 {
                c[i] - h[i]
            } else {
                c[i] + h[i]
            }
        })
    })
}
type Tri = [Point; 3];
fn touches(tri: Tri, c: Point, h: Point) -> bool {
    let p = tri.map(|v| sub(v, c));
    let edges = [sub(p[1], p[0]), sub(p[2], p[1]), sub(p[0], p[2])];
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let axes = basis
        .into_iter()
        .chain([cross(edges[0], edges[1])])
        .chain(edges.into_iter().flat_map(|e| basis.map(|v| cross(e, v))));
    for a in axes {
        let len = norm(a);
        if len < 1e-12 {
            continue;
        }
        let n = a.map(|x| x / len);
        let radius = dot(h, n.map(f64::abs)) + 1e-10;
        let proj = p.map(|x| dot(x, n));
        if proj.iter().all(|&x| x > radius) || proj.iter().all(|&x| x < -radius) {
            return false;
        }
    }
    true
}
fn winding(t: Tri, p: Point) -> f64 {
    let [a, b, c] = t.map(|v| sub(v, p));
    let [x, y, z] = [a, b, c].map(norm);
    dot(a, cross(b, c)).atan2(x * y * z + dot(a, b) * z + dot(b, c) * x + dot(c, a) * y)
        / std::f64::consts::TAU
}
pub(super) fn volume(mesh: &Mesh, faces: &[[usize; 3]]) -> Result<Vec<Tri>> {
    closed(faces)?;
    let tris: Vec<_> = faces.iter().map(|f| f.map(|i| mesh.points[i])).collect();
    require(
        tris.iter()
            .map(|&[a, b, c]| dot(a, cross(b, c)))
            .sum::<f64>()
            > 0.,
        "owner signed volume",
    )?;
    Ok(tris)
}
pub(super) fn certify(tris: &[Tri], c: Point, d: Point) -> Result<()> {
    let h = d.map(|x| x / 2.);
    require(
        corners(c, h)
            .iter()
            .all(|&p| (tris.iter().map(|&t| winding(t, p)).sum::<f64>() - 1.).abs() < 1e-8),
        "corner outside owner",
    )?;
    require(!tris.iter().any(|&t| touches(t, c, h)), "box crosses owner")
}
pub(super) fn separate((a, x): (Point, Point), (b, y): (Point, Point)) -> bool {
    (0..3).any(|i| (a[i] - b[i]).abs() - (x[i] + y[i]) / 2. > 1e-10)
}
fn hardware(
    plan: &Value,
    old: &Value,
    record: &Value,
    owners: &Value,
    meshes: [&Mesh; 2],
) -> Result<()> {
    let parts = array(&record["finiteIntrinsicHardware"])?;
    require(
        [
            parts.len(),
            array(&plan["allocations"])?.len(),
            array(&old["intrinsicHardware"])?.len(),
        ] == [14; 3],
        "allocation count",
    )?;
    let mut boxes = vec![];
    let mut total = 0.;
    for (i, p) in parts.iter().enumerate() {
        let a = &old["intrinsicHardware"][i];
        let r = &plan["allocations"][i];
        let mass = num(&a["massKg"])?;
        total += mass;
        let id = index(&a["anchorComponent"])?;
        require(
            a["count"] == 1
                && r["originalAllocationIndex"] == i
                && p["originalHardwareAllocationIndex"] == i
                && r["massKg"] == a["massKg"]
                && num(&p["massKg"])? == mass
                && r["ownerName"] == a["anchorName"]
                && p["owningComponentName"] == a["anchorName"]
                && r["originalAnchorMetres"] == a["anchorMetres"]
                && p["originalAnchorMetres"] == a["anchorMetres"]
                && r["materialAndBiologicalFunctionQualified"] == false
                && string(&p["newEngineeringDimensionBasis"])?.contains("NEW_PROPOSED"),
            "original allocation or authority",
        )?;
        let offset = point(&r["newCentreOffsetMetres"])?;
        let anchor = point(&a["anchorMetres"])?;
        let c = from_fn(|j| anchor[j] + offset[j]);
        let d = point(&r["newDimensionsMetres"])?;
        require(
            (i >= 8 || offset == [0.; 3])
                && d.iter().all(|x| *x > 0.)
                && point(&p["centreMetres"])? == c
                && point(&p["dimensionsMetres"])? == d
                && boxes.iter().all(|&b| separate(b, (c, d))),
            "changed or overlapping distribution",
        )?;
        boxes.push((c, d));
        let g = &p["equivalentDistributionGeometry"];
        let m = Mesh::new(g, 1.)?;
        require(
            m.points == corners(c, d.map(|x| x / 2.))
                && m.triangles.len() == 12
                && g["materialOrBiologicalFunctionQualified"] == false,
            "distribution geometry",
        )?;
        volume(&m, &m.triangles)?;
        for ((key, field, part), mesh) in [
            ("design", "detailedOwnerIndex", "detailedComponentIndex"),
            ("nativeDesign", "nativeOwnerIndex", "nativeComponentIndex"),
        ]
        .into_iter()
        .zip(meshes)
        {
            let owner = &owners["models"][key]["parts"][id];
            require(
                r[field] == id
                    && p[part] == id
                    && owner["name"] == a["anchorName"]
                    && p["certificates"][key]["noBoundaryContact"] == true
                    && array(&p["certificates"][key]["cornerWinding"])?.len() == 8,
                "owner identity",
            )?;
            let start = index(&owner["faceStart"])?;
            let faces = mesh
                .triangles
                .get(start..start + index(&owner["faceCount"])?)
                .ok_or("owner range")?;
            certify(&volume(mesh, faces)?, c, d)?;
        }
    }
    require(
        total == 8640. && num(&old["intrinsicHardwareMassKg"])? == total,
        "hardware mass",
    )
}
pub(super) fn authority(record: &Value, r3: &Value, old: &Value, classes: &Value) -> Result<()> {
    let crew = &r3["accommodation"];
    let conf = &r3["medusaConfigurations"];
    let catalogue = &classes["catalogueBase"]["restoredStockValues"];
    require(
        ["accommodation", "fitting", "acquisition"]
            .iter()
            .all(|&k| record["preservedR3"][k] == r3[k])
            && [
                "nativeCrew",
                "playerConversionCrew",
                "minimumOperatingCrewIncludingCommander",
                "intrinsicCrewPlaces",
            ]
            .iter()
            .all(|&k| crew[k] == 1)
            && crew["nativeAutonomous"] == false
            && r3["fitting"]["roleKitIncludedInBareHull"] == false
            && conf["purchaseGrantsMaximumFit"] == false
            && string(&conf["expansionStatus"])?.starts_with("proposal only")
            && catalogue["energy"] == 410
            && catalogue["shield"] == 300
            && classes["missionInstance"]["fullyUpgraded"] == false
            && classes["plughShowroom"]["freeMaximumFit"] == false,
        "crew or equipment grant",
    )?;
    require(
        record["actualNativePopulation"] == old["actualNativePopulation"]
            && string(&old["actualNativePopulation"])?.starts_with("UNISSUED")
            && old["occupiedPeopleCabinsPaidEquipmentGranted"] == false
            && old["actualPortsProvidersOrServiceRightsGranted"] == false
            && array(&record["actualObservations"])?.is_empty()
            && [
                "operatingAuthorityGranted",
                "materialAndBiologicalFunctionQualified",
                "occupiedPeopleOrPaidEquipmentGranted",
                "stockFuelEnergyAmmunitionServiceOrDeploymentGranted",
            ]
            .iter()
            .all(|&k| record[k] == false)
            && record["nativeAdmissionBlocked"] == true
            && record["nativeFaceLimit"] == 512
            && r3["geometry"]["nativeFaceLimit"] == 512
            && record["nativeSourceTriangles"] == 76228,
        "stock authority",
    )
}
fn reference(mut files: Outputs) -> Result<Value> {
    let read_json = |key: &str| serde_json::from_slice::<Value>(&files[key]);
    let record = read_json(STOCK)?;
    let plan = read_json(PLAN)?;
    let old = read_json("SH171-engineering.json")?;
    let owners = read_json("SH171-ownership.json")?;
    let r3 = model(&files["SH171-R3.toml"])?;
    let pins: Value = serde_json::from_str(include_str!("stock.json"))?;
    require(
        record["generatorSHA256"] == pins["LEGACY-FINITE-BUILDER.py.txt"]
            && record["planSHA256"] == pins[PLAN]
            && record["inputManifestSHA256"] == pins[INPUTS]
            && record["r3SHA256"] == CONTRACT
            && old["contractSHA256"] == CONTRACT
            && sha(&files["SH171-R3.toml"]) == CONTRACT,
        "record identity",
    )?;
    authority(
        &record,
        &r3,
        &old,
        &read_json("MEDUSA-FLAGSHIP.json")?["configurations"],
    )?;
    let ship = resource(
        &files
            .remove("SH171-resource.toml")
            .ok_or("missing resource")?,
    )?;
    let export = exported(&files["SH171-model.json"], &ship["nativeDesign"])?;
    let source = &export["sourceSHA256"];
    require(
        [&ship, &old, &r3, &record, &plan]
            .iter()
            .all(|r| r["id"] == "SH171")
            && [&ship, &r3, &plan].iter().all(|r| r["name"] == "Medusa")
            && *source == owners["geometrySHA256"]
            && *source == r3["source"]["geometrySHA256"]
            && *source == old["detailedSourceSHA256"]
            && export["nativeDesign"] == ship["nativeDesign"],
        "original geometry",
    )?;
    drop(export);
    require(
        old["metresPerSourceUnitExact"] == "5/41"
            && record["sourceScaleExact"] == "5/41"
            && num(&old["metresPerSourceUnit"])? == 5. / 41.
            && num(&old["targetDetailedLengthMetres"])? == 38.
            && old["sourceGeometryNotEdited"] == true
            && old["sourceOriginUnchanged"] == true
            && num(&old["dryMassKilograms"])? == 40712.
            && num(&record["emptyDryReference"]["massKg"])? == 40712.,
        "scale or mass",
    )?;
    let detail = Mesh::new(&ship["design"], 5. / 41.)?;
    let native = Mesh::new(&ship["nativeDesign"], 5. / 41.)?;
    require(
        native.triangles.len() == 76228 && native.points.len() == 39276,
        "original native counts",
    )?;
    hardware(&plan, &old, &record, &owners, [&detail, &native])?;
    moments::verify(&old, &record, &detail)?;
    Ok(record)
}
pub(super) fn stock(check: bool) -> Result<()> {
    let record = reference(inputs()?)?;
    let d = &record["emptyDryReference"];
    let vector = |key: &str| -> Result<String> {
        array(&d[key])?
            .iter()
            .map(|x| Ok(format!("        {:?},\n", num(x)?)))
            .collect()
    };
    let centre = vector("centreMetres")?;
    let tensor = vector("inertiaAboutCentreOfMassKgM2")?;
    // Preserve the historical attribution in the original generated bytes.
    let code = format!(
        "//! Source-bound SH171 empty stock engineering.
//! Prepared by tools/prepare_medusa_stock.py from the reviewed finite-equivalent model.

use crate::mule::MuleEngineering;

/// Empty dry reference for inspection and later hull admission.
pub const STOCK_EMPTY_DRY: MuleEngineering = MuleEngineering {{
    dry_mass_kilograms: 40_712,
    center_of_mass_metres: [
{centre}    ],
    inertia_about_center_kg_m2: [
{tensor}    ],
    scale_numerator: 5,
    scale_denominator: 41,
}};
"
    );
    prepare::early::publish(
        &[(
            root().join("crates/meridian-core/src/medusa.rs"),
            code.into_bytes(),
        )],
        check,
    )
}
