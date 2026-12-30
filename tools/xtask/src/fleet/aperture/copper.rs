//! SH038, two separate packages. Never substitute the experimental reduction
//! for the authored mesh when checking archive identity or the face limit.
use super::*;
mod checks;
mod reduction;
use std::path::PathBuf;
type Slot = (usize, usize);
type Tri = [usize; 3];
const ORIGINAL: &str = "ORIGINAL-ARCHIVE-CANDIDATE.json";
const CANDIDATE: &str = "DERIVED-NATIVE-CANDIDATE.json";
const SCALE: f64 = 6000. / 611.;
fn folder() -> PathBuf {
    root().join("integration/sh038-vulture-mk2")
}
fn assets() -> PathBuf {
    root().join("assets/fleet/sh038")
}
fn plan() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("copper/spec.json"))?)
}

fn archive_mesh(m: &Mesh, start: usize, expected: [usize; 3]) -> Result<Value> {
    let parts = archive::components(m);
    if [m.points.len(), m.triangles.len(), parts.len()] != expected
        || m.source["paletteName"] != "Copper / graphite / sand"
        || m.source["license"] != "MIT"
        || m.source["appearanceLicense"] != "MIT"
    {
        return Err("invalid SH038 topology or palette".into());
    }
    let mut slots = vec![None; m.points.len()];
    for (i, row) in parts.into_iter().enumerate() {
        for j in row {
            slots[j] = Some(i + start)
        }
    }
    if slots.contains(&None)
        || m.triangles
            .iter()
            .any(|&[a, b, c]| slots[a] != slots[b] || slots[b] != slots[c])
    {
        return Err("crossed original component".into());
    }
    Ok(json!({"vertices":m.source["vertices"],"triangles":m.triangles,"groups":slots}))
}
fn archive(dir: &Path, p: &Value) -> Result<Value> {
    let mut files = Outputs::new();
    for (k, h) in p["pins"].as_object().ok_or("missing inputs")? {
        files.insert(k.clone(), stream::pin(&dir.join(k), string(h)?)?);
    }
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let a: Value = serde_json::from_slice(&files["native-export.json"])?;
    let e: Value = serde_json::from_slice(&files["engineering.json"])?;
    if [&r, &c, &a, &e].iter().any(|v| v["id"] != "SH038")
        || r["name"] != "Vulture Mk II"
        || c["name"] != r["name"]
        || a["sourcePath"] != p["archive"]
        || c["source"]["geometryFile"] != p["archive"]
        || a["sourceSHA256"] != p["digest"]
        || c["source"]["geometrySHA256"] != p["digest"]
        || e["detailedSourceSHA256"] != p["digest"]
        || e["metresPerSourceUnitExact"] != "6000/611"
        || e["contractSHA256"] != p["pins"]["contract.toml"]
        || a["nativeDesign"] != r["nativeDesign"]
        || c["geometry"]["nativeFaceLimit"] != 512
    {
        return Err("wrong SH038 archive".into());
    }
    let mut d = r["design"].clone();
    d["faceTextures"] = json!([]);
    let materials = prepare::appearance(&d)?.0;
    let inertia = array(&e["inertiaAboutCentreOfMassKgM2"])?
        .chunks(3)
        .collect::<Vec<_>>();
    Ok(
        json!({"schema":1,"id":"SH038","name":r["name"],"metresPerUnit":SCALE,"roundingMetres":0.02,
        "detail":archive_mesh(&Mesh::new(&d,1.)?,0,[5132,8272,501])?,
        "native":archive_mesh(&Mesh::new(&r["nativeDesign"],1.)?,501,[1812,3016,155])?,
        "materials":materials,"faceMaterials":d["faceMaterials"],
        "engineering":{"massKg":e["dryMassKilograms"],"centerOfMass":e["centreOfMassMetres"],"inertia":inertia},
        "flight":{"maxSpeed":r["game"]["speed"]},"clearances":[],
        "provenance":{"sourceId":"SH038","revision":"a11fe16924d87d06021816f9037952afcbac08db","sourceHashes":p["pins"],
            "archiveModelSHA256":p["digest"],"sourceUnits":"relative original","metresPerSourceUnitExact":"6000/611",
            "nativeFacePolicy":512,"archivalCandidateOnly":true,"license":std::str::from_utf8(&files["LICENSE"])?}}),
    )
}
fn group(part: usize, tri: [Point; 3]) -> Slot {
    if !(2..=4).contains(&part) {
        return (part, 0);
    }
    let [x, y] = [0, 1].map(|i| tri.iter().map(|p| p[i]).sum::<f64>() / 3.);
    let angle = (y - 0.09).atan2(x);
    use std::f64::consts::{PI, TAU};
    (part, (((angle + PI) / TAU * 8.) as usize).min(7))
}
#[derive(Default)]
struct Draft {
    vertices: Vec<Point>,
    triangles: Vec<Tri>,
    groups: Vec<Slot>,
}
impl Draft {
    fn detail(m: &Mesh) -> Result<Self> {
        let mut draft = Self::default();
        let mut remap = BTreeMap::new();
        for &face in &m.triangles {
            let part = index(&m.source["groups"][face[0]])?;
            let slot = group(part, face.map(|i| m.points[i]));
            let f = face.map(|i| {
                *remap.entry((i, slot)).or_insert_with(|| {
                    let k = draft.vertices.len();
                    draft.vertices.push(m.points[i]);
                    draft.groups.push(slot);
                    k
                })
            });
            draft.triangles.push(f)
        }
        if remap.keys().map(|v| v.0).collect::<BTreeSet<_>>().len() != m.points.len() {
            return Err("lost original vertex".into());
        }
        Ok(draft)
    }
    fn package(self, slots: &BTreeMap<Slot, usize>) -> Value {
        json!({"vertices":self.vertices,"triangles":self.triangles,"groups":self.groups.iter().map(|g|slots[g]).collect::<Vec<_>>()})
    }
}
fn derive(mut package: Value, p: &Value, digest: &str) -> Result<Value> {
    let detail = Draft::detail(&Mesh::new(&package["detail"], 1.)?)?;
    let native = reduction::reduce(&Mesh::new(&package["native"], 1.)?, p)?;
    let slots = detail
        .groups
        .iter()
        .chain(&native.groups)
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(i, key)| (key, i))
        .collect::<BTreeMap<_, _>>();
    package["detail"] = detail.package(&slots);
    package["native"] = native.package(&slots);
    package["clearances"] = p["routes"].clone();
    let v = &mut package["provenance"];
    v["archivalCandidateOnly"] = json!(false);
    v["derivedNativeApproximation"] = json!(true);
    v["originalNativeFaces"] = json!(3016);
    v["derivedNativeFaces"] = json!(512);
    v["groupNames"] = json!(
        slots
            .keys()
            .map(|(part, k)| format!("part-{part:03}-{k}"))
            .collect::<Vec<_>>()
    );
    v["originalArchiveSHA256"] = json!(digest);
    v["scope"] = json!(
        "Derived candidate; native is a new inscribed approximation of separate original major components; not exact native approval"
    );
    Ok(package)
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (check, rest) = match args.split_first() {
        Some((v, r)) if v == "--check" => (true, r),
        _ => (false, args),
    };
    let validator = match rest {
        [] => None,
        [key, path] if key == "--validator" => Some(Path::new(path)),
        _ => return Err("expected [--check] [--validator FILE]".into()),
    };
    let p = plan()?;
    let original = archive(&assets(), &p)?;
    let a = prepare::encode_line(&original)?;
    let candidate = derive(original.clone(), &p, &sha(&a))?;
    let b = prepare::encode_line(&candidate)?;
    checks::verify(&original, &candidate, &a, &b, validator)?;
    prepare::early::publish(
        &[(folder().join(ORIGINAL), a), (folder().join(CANDIDATE), b)],
        check,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(name: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&fs::read(folder().join(name))?)?)
    }
    #[test]
    fn archives_and_reports() -> Result<()> {
        run(&["--check".into()])?;
        let o = read(ORIGINAL)?;
        assert_eq!(array(&o["native"]["triangles"])?.len(), 3016);
        assert_eq!(o["engineering"]["massKg"], 57625);
        let c = read("CONTACT-RESULT.json")?;
        assert_eq!(array(&c["openRoutes"])?.len(), 4);
        assert_eq!(
            c["station"]["aligned"]["minimumSeparationMillimetres"],
            43865
        );
        assert_eq!(
            c["station"]["offsetOpening"]["minimumSeparationMillimetres"],
            979
        );
        assert_eq!(
            array(&c["validator"]["cases"])?
                .iter()
                .map(|v| index(&v["exitCode"]))
                .collect::<Result<Vec<_>>>()?,
            [0, 1, 1, 1, 1]
        );
        Ok(())
    }
    #[test]
    fn reduced_vertices_and_seams() -> Result<()> {
        let a = read(ORIGINAL)?;
        let b = read(CANDIDATE)?;
        assert_eq!(b["engineering"], a["engineering"]);
        assert_eq!(b["faceMaterials"], a["faceMaterials"]);
        assert_eq!(b["provenance"]["derivedNativeApproximation"], true);
        assert_eq!(
            b["provenance"]["originalArchiveSHA256"],
            sha(&fs::read(folder().join(ORIGINAL))?)
        );
        assert_eq!(array(&b["provenance"]["groupNames"])?.len(), 522);
        for lod in ["detail", "native"] {
            let src = Mesh::new(&a[lod], 1.)?;
            let proxy = Mesh::new(&b[lod], 1.)?;
            let slots = array(&b[lod]["groups"])?;
            for &[i, j, k] in &proxy.triangles {
                assert!(slots[i] == slots[j] && slots[j] == slots[k])
            }
            if lod == "detail" {
                assert_eq!(proxy.triangles.len(), 8272);
                for (f, g) in src.triangles.iter().zip(&proxy.triangles) {
                    assert_eq!(f.map(|i| src.points[i]), g.map(|i| proxy.points[i]));
                }
            } else {
                assert_eq!((proxy.points.len(), proxy.triangles.len()), (324, 512));
                assert!(proxy.points.iter().all(|p| src.points.contains(p)));
            }
        }
        Ok(())
    }
    #[test]
    fn original_mutation() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let p = plan()?;
        for k in p["pins"].as_object().ok_or("missing sources")?.keys() {
            fs::copy(assets().join(k), tmp.path().join(k))?;
        }
        let file = tmp.path().join("native-export.json");
        fs::write(
            &file,
            fs::read_to_string(&file)?.replacen("SH038", "SH037", 1),
        )?;
        assert!(archive(tmp.path(), &p).is_err());
        Ok(())
    }
    #[test]
    fn independent_two_way_bounds() -> Result<()> {
        let report = read("SURFACE-FIT.json")?;
        assert_eq!(
            report["candidateSHA256"],
            sha(&fs::read(folder().join(CANDIDATE))?)
        );
        assert_eq!(array(&report["perGroup"])?.len(), 522);
        for k in ["detailed", "native"] {
            let s = &report["summary"][k];
            assert!(
                index(&s["largestSample"]["certifiedLowerMillimetres"])?
                    < index(&s["fullUpperMillimetres"])?
            );
            for d in ["derivedNativeToOriginal", "originalToDerivedNative"] {
                let row = &report["derivedNativeComparison"][k][d];
                assert!(
                    index(&row["certifiedLowerMillimetres"])?
                        <= index(&row["fullSurfaceUpperMillimetres"])?
                );
            }
        }
        Ok(())
    }
}
