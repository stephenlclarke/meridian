//! Exercise the real validator. A refusal must have the correct diagnostics,
//! exact support cloud and route decisions, as well as the expected exit code.
use super::*;
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(in crate::fleet::aperture) fn invoke(tool: &Path, input: &Path, output: &Path) -> Result<i32> {
    let mut child = Command::new(tool)
        .arg("validate")
        .arg(input)
        .arg("--report")
        .arg(output)
        .stdout(Stdio::null())
        .spawn()?;
    let now = Instant::now();
    loop {
        if let Some(code) = child.try_wait()? {
            return code.code().ok_or("validator interrupted".into());
        }
        if now.elapsed() > Duration::from_secs(180) {
            let _ = child.kill();
            child.wait()?;
            return Err("Newt validator timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10))
    }
}

fn group(report: &Value, doc: &Value) -> Result<()> {
    let [s] = array(&report["supportGroups"])?.as_slice() else {
        return Err("wrong support count".into());
    };
    if s["id"] != 0 || s["roundingMetres"].as_f64() != Some(0.02) {
        return Err("wrong physical support group".into());
    }
    let expected = vertices(doc)?;
    let observed = array(&s["points"])?;
    if expected.len() != 304 || observed.len() != 304 {
        return Err("incomplete support".into());
    }
    for (v, x) in expected.into_iter().zip(observed) {
        if v.into_iter()
            .zip(point(x)?)
            .any(|(a, b)| (a - b).abs() > 1e-14 * a.abs().max(b.abs()).max(1.))
        {
            return Err("runtime support changed".into());
        }
    }
    Ok(())
}

fn compare(path: &Path, data: &[u8], write: bool) -> Result<()> {
    if write && !path.try_exists()? {
        use std::io::Write;
        fs::File::create_new(path)?.write_all(data)?;
    }
    if fs::read(path)? != data {
        return Err(format!("{} differs", path.display()).into());
    }
    Ok(())
}
fn replay(docs: &[Value; 2], tool: Option<&Path>, write: bool) -> Result<Vec<Value>> {
    let dir = root().join(FOLDER);
    let scratch = tempfile::tempdir()?;
    let mut cases = vec![];
    for i in 0..6 {
        let mut doc = docs[usize::from(i > 0)].clone();
        let (label, input, saved) = match i {
            0 => (
                "original-tensor".into(),
                ORIGINAL.to_owned(),
                "ORIGINAL-TENSOR-REFUSAL.json".into(),
            ),
            1 => (
                "normalized".into(),
                NORMAL.to_owned(),
                "NORMALIZED-VALIDATOR-REPORT.json".into(),
            ),
            _ => {
                let k = i - 1;
                doc["clearances"] = json!([routes(true)[k - 1]]);
                (
                    format!("solid-{k}"),
                    format!("SOLID-{k}-INPUT.json"),
                    format!("SOLID-{k}-REPORT.json"),
                )
            }
        };
        let path = dir.join(&input);
        let bytes = encode_line(&doc)?;
        compare(&path, &bytes, write)?;
        let file = dir.join(&saved);
        let exit = i32::from(i != 1);
        let result = if let Some(binary) = tool {
            let out = scratch.path().join(&saved);
            if invoke(binary, &path, &out)? != exit {
                return Err(format!("unexpected validator status for {label}").into());
            }
            let data = fs::read(out)?;
            compare(&file, &data, write)?;
            data
        } else {
            fs::read(file)?
        };
        let report = parse(&result)?;
        let checks = array(&doc["clearances"])?
            .iter()
            .map(|r| json!({"name":r["name"],"passed":i<=1}))
            .collect::<Vec<_>>();
        if report["valid"] != (exit == 0) || report["clearances"] != json!(checks) {
            return Err(format!("unexpected route result for {label}").into());
        }
        group(&report, &doc)?;
        if i == 0
            && !array(&report["diagnostics"])?.iter().any(|d| {
                d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("symmetric"))
            })
        {
            return Err("missing inertia refusal".into());
        }
        cases.push(json!({"case":label,"input":input,"inputSHA256":sha(&bytes),"report":saved,"reportSHA256":sha(&result),"exitCode":exit}));
    }
    Ok(cases)
}
pub(super) fn validate(docs: &[Value; 2], tool: &Path, write: bool) -> Result<Value> {
    let cases = replay(docs, Some(tool), write)?;
    Ok(
        json!({"validatorSHA256":sha(&fs::read(tool)?),"cases":cases,"supportMembership":"Exact single group id 0 and all 304 original scaled inputs verified"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> Result<[Value; 2]> {
        packages(&root().join("assets/fleet/sh040"))
    }
    #[test]
    fn shell_and_glass_keep_original_topology() -> Result<()> {
        let [raw, doc] = data()?;
        let dir = root().join(FOLDER);
        assert_eq!(encode_line(&raw)?, fs::read(dir.join(ORIGINAL))?);
        assert_eq!(encode_line(&doc)?, fs::read(dir.join(NORMAL))?);
        assert_eq!(
            array(&doc["detail"]["triangles"])?[38..40],
            [json!([14, 15, 27]), json!([14, 27, 26])]
        );
        assert_eq!(array(&doc["faceMaterials"])?[38..40], [json!(3), json!(3)]);
        assert_eq!(doc["materials"][3]["alpha"], 64);
        assert_eq!(doc["provenance"]["originalGlassOpticalOpacity"], 0.25);
        Ok(())
    }
    #[test]
    fn only_one_mirrored_pair_is_normalised() -> Result<()> {
        let [mut raw, doc] = data()?;
        assert_eq!(raw["engineering"]["massKg"], 248);
        let r = &doc["provenance"]["inertiaRepresentation"];
        let mean = -0.4166111063290541;
        assert_eq!(
            r["corrections"],
            json!([{"indices":[[1,2],[2,1]],"sourceValues":[-0.41661110632905385,-0.4166111063290544],"symmetricMean":mean,"changesKgM2":[-2.7755575615628914e-16,2.7755575615628914e-16]}])
        );
        raw["provenance"]["inertiaRepresentation"] = r.clone();
        raw["engineering"]["inertia"][1][2] = json!(mean);
        raw["engineering"]["inertia"][2][1] = json!(mean);
        assert_eq!(raw, doc);
        Ok(())
    }
    #[test]
    fn verify_crossing_and_six_raw_receipts() -> Result<()> {
        let docs = data()?;
        let mut saved = parse(&fs::read(root().join(FOLDER).join("CONTACT-RESULT.json"))?)?;
        let receipt = saved
            .as_object_mut()
            .and_then(|m| m.remove("validator"))
            .ok_or("missing archived receipts")?;
        assert_eq!(receipt["cases"], json!(replay(&docs, None, false)?));
        let actual = geometry(&docs[1])?;
        assert_eq!(actual, saved);
        assert_eq!(actual["station"]["aligned"]["lowerGapMillimetres"], 50273);
        assert_eq!(
            actual["station"]["offsetOpening"]["lowerGapMillimetres"],
            978
        );
        Ok(())
    }
    #[test]
    fn reject_changed_radius_and_coordinates() -> Result<()> {
        let doc = &data()?[1];
        let mut report = parse(&fs::read(
            root().join(FOLDER).join("NORMALIZED-VALIDATOR-REPORT.json"),
        )?)?;
        group(&report, doc)?;
        for bad in [
            json!(0.02_f64.next_up()),
            json!(0.02_f64.next_down()),
            json!(0),
            json!(1),
            json!(true),
            json!("0.02"),
            Value::Null,
            json!(f64::INFINITY),
            json!(f64::NAN),
        ] {
            report["supportGroups"][0]["roundingMetres"] = bad;
            assert!(group(&report, doc).is_err());
        }
        report["supportGroups"][0]["roundingMetres"] = json!(0.02);
        report["supportGroups"][0]["points"][0][1] = json!(0.5);
        assert!(group(&report, doc).is_err());
        Ok(())
    }
    #[test]
    fn refuse_changed_archive() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let pins = parse(include_bytes!("inputs.json"))?;
        for name in pins.as_object().ok_or("missing hashes")?.keys() {
            fs::copy(
                root().join("assets/fleet/sh040").join(name),
                temp.path().join(name),
            )?;
        }
        packages(temp.path())?;
        let file = temp.path().join("native-export.json");
        fs::write(&file, fs::read_to_string(&file)?.replace("SH040", "SH041"))?;
        assert!(packages(temp.path()).is_err());
        Ok(())
    }
}
