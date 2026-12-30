//! Rebuild SH001's original inspection and rendering streams.
use super::*;
use prepare::{early::publish, encode_line};
const MANIFEST: &str = "c246a0d1fb93f61a0d8bf824124ef9584ea250b7d8594096a618fae9ff1ec451";
const RESOURCE: &str = "1c8cce7fb8130c12780fb522592249805cb06e6b22fcffb169ae651556f47c82";
const SCALE: f64 = 40000. / 3411.;
fn visual(raw: &[u8]) -> Result<Vec<u8>> {
    if sha(raw) != RESOURCE {
        return Err("changed Mule resource".into());
    }
    let source = model(raw)?;
    let m = Mesh::new(&source["design"], SCALE)?;
    if (m.points.len(), m.triangles.len()) != (4360, 7236)
        || array(&m.source["faceTextures"])?
            .iter()
            .any(|v| !matches!(v["texture"].as_u64(), Some(0..=2)))
    {
        return Err("wrong Mule face set".into());
    }
    m.visual("MULEVIS1", false, false)
}
fn definition(base: &Path, pin: &str) -> Result<Value> {
    let m: Value = serde_json::from_slice(&stream::pin(&base.join("MANIFEST.json"), pin)?)?;
    let files = &m["files"];
    let source = |name: &str| stream::pin(&base.join(name), string(&files[name]["sha256"])?);
    let r = model(&source("resource.toml")?)?;
    let artwork = model(&source("original-design.toml")?)?;
    let d = &r["design"];
    let n = &r["nativeDesign"];
    if *d != artwork["design"] || *n != artwork["nativeDesign"] || d["materials"] != n["materials"]
    {
        return Err("Mule artwork disagrees with registration".into());
    }
    let groups = source("source-piece-membership.bin")?;
    let split = array(&d["vertices"])?.len();
    if groups.len() != split + array(&n["vertices"])?.len() {
        return Err("incomplete Mule membership".into());
    }
    let scale = Rational::new(
        index(&m["scaleNumerator"])?.into(),
        index(&m["scaleDenominator"])?.into(),
    );
    let physical: Value = serde_json::from_slice(&source("physical.json")?)?;
    if string(&physical["metresPerSourceUnitExact"])?.parse::<Rational>()? != scale {
        return Err("Mule calibration differs".into());
    }
    let (materials, mut maps) = prepare::appearance(d)?;
    for m in &mut maps {
        *m = json!({"texture":m["texture"],"uv":m["uv"]});
    }
    let row = |v: &Value, slots: &[u8]| json!({"vertices":v["vertices"],"triangles":v["faces"],"groups":slots});
    Ok(
        json!({"schema":2,"id":r["id"],"name":r["name"],"metresPerUnit":scale.to_f64().ok_or("invalid scale")?,
        "roundingMetres":0.02,"detail":row(d,&groups[..split]),"native":row(n,&groups[split..]),"materials":materials,
        "faceMaterials":d["faceMaterials"],"nativeFaceMaterials":n["faceMaterials"],"faceTextures":maps,
        "engineering":null,"flight":{"maxSpeed":null},"clearances":[],
        "provenance":{"sourceManifest":"assets/fleet/sh001/MANIFEST.json","manifestSHA256":pin,
          "revision":m["sourceRevision"],"metresPerUnitExact":scale.to_string(),"originalDesignSHA256":files["original-design.toml"]["sha256"],
          "sourceResourceSHA256":files["resource.toml"]["sha256"],"license":String::from_utf8(source("LICENSE")?)?}}),
    )
}
fn base() -> std::path::PathBuf {
    root().join("assets/fleet/sh001")
}
pub(crate) fn run(flags: &[String]) -> Result<()> {
    if !flags.is_empty() && flags != ["--check"] {
        return Err("expected --check".into());
    }
    let dir = base();
    let raw = visual(&fs::read(dir.join("resource.toml"))?)?;
    let data = encode_line(&definition(&dir, MANIFEST)?)?;
    publish(
        &[
            (dir.join("visual.bin"), raw),
            (root().join("integration/sh001-mule/MULE-STUDIO.json"), data),
        ],
        !flags.is_empty(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mule_package_and_visual() -> Result<()> {
        run(&["--check".into()])
    }
    #[test]
    fn original_corners() -> Result<()> {
        let raw = fs::read(base().join("resource.toml"))?;
        let data = visual(&raw)?;
        let mut model = model(&raw)?["design"].take();
        assert_eq!(
            array(&model["textures"])?
                .iter()
                .map(|v| string(&v["asset"]))
                .collect::<Result<Vec<_>>>()?,
            archive::MAPS
        );
        model["vertices"] = json!(Mesh::new(&model, SCALE)?.points);
        assert_eq!(visuals::verify(&data, &model)?, [452, 0, 6784, 0]);
        assert!(visual(&raw[1..]).is_err());
        Ok(())
    }
    #[test]
    fn opaque_licensed_maps() -> Result<()> {
        let raw = stream::pin(
            &base().join("TEXTURE-SOURCE.json"),
            "96c4c9699b81f50be5a8aefeeca74a6e4870e0bb981d1cd33a9ff2921cd2bd3c",
        )?;
        let m: Value = serde_json::from_slice(&raw)?;
        let assets = array(&m["assets"])?;
        assert_eq!(assets.len(), 3);
        for a in assets {
            let pixels = stream::pin(
                &base().join(string(&a["rgbaFile"])?),
                string(&a["rgbaSHA256"])?,
            )?;
            assert_eq!(pixels.len(), 4194304);
            assert!(pixels.iter().skip(3).step_by(4).all(|&a| a == 255));
            assert_eq!(a["license"], "MIT");
        }
        assert!(base().join("LICENSE").is_file());
        Ok(())
    }
    #[test]
    fn stale_package() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().canonicalize()?.join("package.json");
        let files = [(path.clone(), encode_line(&definition(&base(), MANIFEST)?)?)];
        fs::write(&path, b"stale")?;
        assert!(publish(&files, true).is_err());
        assert_eq!(fs::read(&path)?, b"stale");
        publish(&files, false)?;
        assert_eq!(
            fs::read(&path)?,
            fs::read(root().join("integration/sh001-mule/MULE-STUDIO.json"))?
        );
        Ok(())
    }
    fn fixture(
        name: &str,
        mutate: impl FnOnce(Vec<u8>) -> Result<Vec<u8>>,
    ) -> Result<Result<Value>> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        for f in [
            "resource.toml",
            "original-design.toml",
            "physical.json",
            "source-piece-membership.bin",
            "LICENSE",
            "MANIFEST.json",
        ] {
            fs::copy(base().join(f), dir.join(f))?;
        }
        let target = dir.join(name);
        let new = mutate(fs::read(&target)?)?;
        fs::write(target, &new)?;
        assert!(definition(dir, MANIFEST).is_err());
        if name == "MANIFEST.json" {
            return Ok(definition(dir, MANIFEST));
        }
        let mut m: Value = serde_json::from_slice(&fs::read(dir.join("MANIFEST.json"))?)?;
        m["files"][name]["sha256"] = json!(sha(&new));
        let bytes = encode_line(&m)?;
        fs::write(dir.join("MANIFEST.json"), &bytes)?;
        Ok(definition(dir, &sha(&bytes)))
    }
    #[test]
    fn changed_sources() -> Result<()> {
        for name in [
            "resource.toml",
            "MANIFEST.json",
            "source-piece-membership.bin",
        ] {
            assert!(
                fixture(name, |mut v| {
                    v.truncate(v.len() / 2);
                    Ok(v)
                })?
                .is_err()
            );
        }
        assert!(
            fixture("original-design.toml", |v| Ok(String::from_utf8(v)?
                .replacen("emissive = false", "emissive = true", 1)
                .into_bytes()))?
            .is_err()
        );
        Ok(())
    }
    fn calibration(scale: &str) -> Result<Result<Value>> {
        fixture("physical.json", |v| {
            let mut p: Value = serde_json::from_slice(&v)?;
            p["metresPerSourceUnitExact"] = json!(scale);
            encode_line(&p)
        })
    }
    #[test]
    fn equivalent_ratio() -> Result<()> {
        assert_eq!(
            calibration("80000/6822")??["provenance"]["metresPerUnitExact"],
            "40000/3411"
        );
        Ok(())
    }
    #[test]
    fn distinct_scale_same_float() -> Result<()> {
        let different = Rational::new(40000.into(), 3411.into())
            + Rational::new(1.into(), Z::from(10).pow(100));
        assert_eq!(different.to_f64(), Some(SCALE));
        assert!(calibration(&different.to_string())?.is_err());
        Ok(())
    }
}
