//! Recreate both Newt packages from the original cryostasis design.
//! The second changes only an off-diagonal inertia pair and records its delta.
use super::*;
use crate::studio::definition::parse;
use prepare::encode_line;
pub(super) mod validator;
const FOLDER: &str = "integration/sh040-newt-escape-pod";
const ORIGINAL: &str = "NEWT-ORIGINAL-TENSOR.json";
const NORMAL: &str = "NEWT-STUDIO.json";
pub(super) const STATION: &str = "cd54d30cab638f6b33feacf1fa78c9136f8ce346e8cc6133259bfc0472c259d5";
const SHA: &str = "5b52208ecf64228a843dc792ff4614af3ff9109034de4bedb6ddb0b7918072d9";
const SOURCE: &str = "docs/fleet-design-v2/successors/SH040-cryostasis.toml";

fn triangulate(m: &Value, n: usize, t: usize) -> Result<(Value, Vec<usize>)> {
    let mut faces = vec![];
    let mut mats = vec![];
    let polygons = array(&m["faces"])?;
    let materials = array(&m["faceMaterials"])?;
    if polygons.len() != t
        || materials.len() != t
        || array(&m["vertices"])?.len() != n
        || m["license"] != "MIT"
        || m["appearanceLicense"] != "MIT"
        || m["paletteName"] != "newt-cryostasis"
    {
        return Err("wrong Newt source".into());
    }
    for (poly, mat) in polygons.iter().zip(materials) {
        let f = array(poly)?.iter().map(index).collect::<Result<Vec<_>>>()?;
        if !matches!(f.len(), 3 | 4)
            || f.iter().any(|&i| i >= n)
            || f.iter().collect::<BTreeSet<_>>().len() != f.len()
        {
            return Err("invalid glass polygon".into());
        }
        for side in f[1..].windows(2) {
            faces.push([f[0], side[0], side[1]]);
            mats.push(index(mat)?)
        }
    }
    Ok((
        json!({"vertices":m["vertices"],"triangles":faces,"groups":vec![0;n]}),
        mats,
    ))
}
fn routes(solid: bool) -> Value {
    let lines = if solid {
        json!([
            ["Through closed vessel from port", [-0.8, 0, 0], [0.8, 0, 0]],
            ["Through closed lid", [0, 0.7, 0], [0, 0, 0]],
            ["Through forward end", [0, 0, 1.5], [0, 0, 0]],
            ["Through aft end", [0, 0, -1.5], [0, 0, 0]]
        ])
    } else {
        json!([
            ["Port exterior", [-0.8, 0, -1.5], [-0.8, 0, 1.5]],
            ["Starboard exterior", [0.8, 0, -1.5], [0.8, 0, 1.5]],
            ["Above closed lid", [0, 0.7, -1.5], [0, 0.7, 1.5]],
            ["Below vessel", [0, -0.75, -1.5], [0, -0.75, 1.5]]
        ])
    };
    Value::Array(
        lines
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| json!({"name":v[0],"start":v[1],"end":v[2],"radiusMetres":0.1}))
            .collect(),
    )
}

fn packages(base: &Path) -> Result<[Value; 2]> {
    let hashes = parse(include_bytes!("newt/inputs.json"))?;
    let bytes = |name: &str| stream::pin(&base.join(name), string(&hashes[name])?);
    let source = model(&bytes("resource.toml")?)?;
    let contract = model(&bytes("contract.toml")?)?;
    let native = parse(&bytes("native-export.json")?)?;
    let engineering = parse(&bytes("engineering.json")?)?;
    let licence = String::from_utf8(bytes("LICENSE")?)?;
    if [&source, &contract, &native, &engineering]
        .iter()
        .any(|v| v["id"] != "SH040")
        || source["name"] != "Newt Escape Pod"
        || source["name"] != contract["name"]
        || contract["objectKind"] != "capsule"
        || contract["access"]["purchasePolicy"] != "never"
        || contract["access"]["playerFlyable"] != true
        || contract["geometry"]["nativeFaceLimit"] != 512
        || native["sourcePath"] != SOURCE
        || native["sourceSHA256"] != SHA
        || contract["source"]["geometryFile"] != SOURCE
        || contract["source"]["geometrySHA256"] != SHA
        || native["nativeDesign"] != source["nativeDesign"]
        || engineering["contractSHA256"] != hashes["contract.toml"]
        || engineering["metresPerSourceUnitExact"] != "60/19"
    {
        return Err("changed capsule authority".into());
    }
    let (detail, materials) = triangulate(&source["design"], 256, 415)?;
    let (native, _) = triangulate(&source["nativeDesign"], 48, 92)?;
    if array(&detail["triangles"])?.len() != 416
        || array(&native["triangles"])?.len() != 92
        || array(&detail["vertices"])?[..48] != *array(&native["vertices"])?
        || array(&detail["triangles"])?[..92] != *array(&native["triangles"])?
    {
        return Err("inconsistent Newt shell".into());
    }
    let mut palette = vec![];
    for m in array(&source["design"]["materials"])? {
        let c = index(&m["colour"])?;
        let alpha = match m.get("opticalOpacity") {
            Some(o) => (255. * num(o)?).round_ties_even() as usize,
            None => c & 255,
        };
        palette.push(json!({"name":m["name"],"rgb":[c>>24&255,c>>16&255,c>>8&255],"alpha":alpha,"emissive":m["emissive"]}));
    }
    let inertia: [f64; 9] =
        serde_json::from_value(engineering["inertiaAboutCentreOfMassKgM2"].clone())?;
    let raw = json!({"schema":1,"id":"SH040","name":source["name"],"metresPerUnit":60./19.,"roundingMetres":0.02,"detail":detail,"native":native,"materials":palette,"faceMaterials":materials,
 "engineering":{"massKg":engineering["dryMassKilograms"],"centerOfMass":engineering["centreOfMassMetres"],"inertia":inertia.as_chunks::<3>().0},
 "flight":{"maxSpeed":source["game"]["speed"]},"clearances":routes(false),
 "provenance":{"sourceId":"SH040","revision":"a11fe16924d87d06021816f9037952afcbac08db","tree":"68fec574df12ddf74acb14747e0dd6839f478642","sourceHashes":hashes,
 "sourceGeometrySHA256":SHA,"sourceGeometryPath":SOURCE,"license":licence,"originalMetresPerSourceUnitExact":"60/19","objectKind":"capsule","purchasePolicy":"never","originalGlassOpticalOpacity":0.25,
 "inertiaRepresentation":{"mode":"exact archived tensor","corrections":[]},"scope":"Closed cryostasis vessel; exact native shell, one triangulated visible glass quad, no acquisition or actual occupant authority"}});
    let mut normal = raw.clone();
    let mut changes = vec![];
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let (a, b) = (inertia[3 * i + j], inertia[3 * j + i]);
        if a == b {
            continue;
        }
        if (a - b).abs() >= 1e-12 {
            return Err("tensor asymmetry exceeds tolerance".into());
        }
        let mean = (a + b) / 2.;
        changes.push(json!({"indices":[[i,j],[j,i]],"sourceValues":[a,b],"symmetricMean":mean,"changesKgM2":[mean-a,mean-b]}));
        normal["engineering"]["inertia"][i][j] = json!(mean);
        normal["engineering"]["inertia"][j][i] = json!(mean);
    }
    normal["provenance"]["inertiaRepresentation"] =
        json!({"mode":"round-off symmetry normalization","corrections":changes});
    Ok([raw, normal])
}
pub(super) fn gap(a: &contact::Bounds, b: &contact::Bounds) -> Result<Q> {
    (0..3)
        .map(|i| (&a[0][i] - &b[1][i]).max(&b[0][i] - &a[1][i]))
        .max()
        .ok_or("empty axis".into())
}
fn vertices(p: &Value) -> Result<Vec<Point>> {
    let scale = num(&p["metresPerUnit"])?;
    Ok(["detail", "native"]
        .into_iter()
        .map(|k| Mesh::new(&p[k], scale).map(|m| m.points))
        .collect::<Result<Vec<_>>>()?
        .concat())
}
fn geometry(p: &Value) -> Result<Value> {
    let points = vertices(p)?.into_iter().map(exact).collect::<Vec<_>>();
    let hull = contact::bounds(&points)?;
    let mut routes_open = p["clearances"].clone();
    for line in routes_open.as_array_mut().ok_or("no routes")? {
        let bounds =
            contact::bounds(&[exact(point(&line["start"])?), exact(point(&line["end"])?)])?;
        let lower = gap(&hull, &bounds)? - Q::new(12.into(), 100.into());
        if lower <= Q::zero() {
            return Err("obstructed exterior".into());
        }
        line["lowerBoundMetres"] = json!(real(lower)?);
    }
    if point(&p["native"]["vertices"][36])? != [0.144, 0., 0.38] {
        return Err("changed lip witness".into());
    }
    let data = stream::pin(&root().join("assets/legacy/sh028.physics"), STATION)?;
    stream::header(&data, "MPHYS001", [272, 488])?;
    let xyz = stream::points(&data[16..16 + 272 * 24])?;
    let face = stream::faces(&data[16 + 272 * 24..], 272)?[482];
    let witness = &points[256 + 36];
    let x = real(q(69.5)? + &witness[0])?;
    let z = real(q(xyz[face[0]][2])? + &witness[2])?;
    let dock = json!({"actorX":x,"alignedZ":[137.32,135.32],"lipCentreZ":[z+1.,z-1.],"nativeGlobalVertex":292,"face":482});
    let r = station(&data, &dock, std::slice::from_ref(&points), &points)?;
    let hit = &r["sourceLipWitness"];
    if index(&r["alignedMillimetres"])? <= 47000 {
        return Err("Newt separation lost".into());
    }
    Ok(
        json!({"hull":"SH040","packageSHA256":sha(&encode_line(p)?),"openRoutes":routes_open,"solidRoutes":routes(true),
 "station":{"stationSHA256":STATION,"aligned":{"actorX":0,"actorZ":dock["alignedZ"],"lowerGapMillimetres":r["alignedMillimetres"]},
 "offsetOpening":{"actorX":x,"actorZ":z+1.,"lowerGapMillimetres":r["offsetStartMillimetres"]},
 "offsetContact":{"actorX":x,"actorZ":dock["lipCentreZ"],"nativeVertex":36,"stationFace":482,"fraction":hit["fraction"],"barycentrics":hit["barycentrics"],"stationPointMetres":hit["pointMetres"]},
 "scope":"Exact original station triangle separation with 21 mm outward guard, exact source vertex crossing (not first contact)."},
 "scope":"Closed capsule; external bypasses only; no through-opening or actual gameplay admission."}),
    )
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let docs = packages(&root().join("assets/fleet/sh040"))?;
    let folder = root().join(FOLDER);
    for (name, p) in [ORIGINAL, NORMAL].into_iter().zip(&docs) {
        let data = encode_line(p)?;
        let path = folder.join(name);
        if args == ["--write"] {
            prepare::replace(&path, &data)?
        }
        if fs::read(path)? != data {
            return Err(format!("changed {name}").into());
        }
    }
    let mut result = geometry(&docs[1])?;
    match args {
        [] | [_] if args.is_empty() || args == ["--check"] || args == ["--write"] => {}
        [mode, path, rest @ ..]
            if mode == "--validator" && (rest.is_empty() || rest == ["--write-receipts"]) =>
        {
            result["validator"] = validator::validate(&docs, Path::new(path), !rest.is_empty())?
        }
        _ => {
            return Err(
                "expected newt [--check|--write|--validator PATH [--write-receipts]]".into(),
            );
        }
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
