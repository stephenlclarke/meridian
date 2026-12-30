use super::*;
use std::process::Command;
const REFUSAL: &str = "ORIGINAL-REFUSAL.json";
const EXPORTED: &str = "CANDIDATE-EXPORTED.hull.json";
const POSITIVE: &str = "CANDIDATE-EXPORT-REPORT.json";
const PROBES: &str = "CANDIDATE-CONTACT-PROBES.json";
const BLOCKED: &str = "CANDIDATE-CONTACT-REPORT.json";

fn controls(dir: &Path) -> Result<(Value, Value, Value)> {
    let candidate = read_json(&dir.join(CANDIDATE))?;
    let witness = read_json(&dir.join(WITNESS))?;
    let mut probes = candidate.clone();
    probes["clearances"]
        .as_array_mut()
        .ok_or("missing routes")?
        .extend(
            array(&witness["contacts"])?
                .iter()
                .map(|c| c["route"].clone()),
        );
    Ok((candidate, witness, probes))
}
fn execute(dir: &Path, out: &Path, studio: &Path, validator: &Path, probes: &Value) -> Result<()> {
    fs::create_dir(out)?;
    fs::write(out.join(PROBES), encode_line(probes)?)?;
    let mut export = Command::new(studio);
    if studio.file_stem().and_then(|v| v.to_str()) == Some("xtask") {
        export.arg("studio").arg("--validator").arg(validator);
    }
    export
        .arg("--definition")
        .arg(dir.join(CANDIDATE))
        .arg("--export")
        .arg(out.join(EXPORTED))
        .arg("--no-browser");
    let validate = |path: PathBuf, report: &str| {
        let mut cmd = Command::new(validator);
        cmd.arg("validate")
            .arg(path)
            .arg("--report")
            .arg(out.join(report));
        cmd
    };
    for (mut cmd, name, exit, log) in [
        (
            validate(dir.join(ORIGINAL), REFUSAL),
            "ORIGINAL",
            1,
            "ORIGINAL-STDOUT.txt",
        ),
        (export, "CANDIDATE", 0, POSITIVE),
        (
            validate(out.join(PROBES), BLOCKED),
            "CONTACT",
            1,
            "CONTACT-STDOUT.txt",
        ),
    ] {
        let result = cmd.output()?;
        fs::write(out.join(log), result.stdout)?;
        fs::write(out.join(format!("{name}-STDERR.txt")), result.stderr)?;
        if result.status.code() != Some(exit) {
            return Err(format!("unexpected {name} exit {}", result.status).into());
        }
    }
    Ok(())
}
fn support(base: &Path, p: &Value) -> Result<(Value, f64, usize)> {
    let vertices =
        crate::station_fit::mesh::points(&fs::read(base.join("source.vertices"))?[16..])?;
    let src = read_json(&base.join("DERIVED-NATIVE.json"))?;
    let indices: Vec<usize> = serde_json::from_value(src["sourceVertexIndices"].clone())?;
    let mut exact = (0..5132).chain(indices.iter().map(|i| i + 5132));
    let mut delta = 0_f64;
    let mut groups = BTreeMap::<usize, Vec<Point>>::new();
    let mut count = 0;
    for k in ["detail", "native"] {
        let mesh = Mesh::new(&p[k], num(&p["metresPerUnit"])?)?;
        let ids = array(&p[k]["groups"])?;
        if ids.len() != mesh.points.len() {
            return Err("membership count".into());
        }
        for (point, id) in mesh.points.into_iter().zip(ids) {
            let raw = vertices
                .get(exact.next().ok_or("extra vertex")?)
                .ok_or("unknown point")?;
            for (&a, b) in raw.iter().zip(point) {
                delta = delta.max((a - b).abs())
            }
            groups.entry(index(id)?).or_default().push(point);
            count += 1;
        }
    }
    if delta >= 1e-12 || exact.next().is_some() || groups.len() != 169 {
        return Err("changed installed scale or piece count".into());
    }
    let rows = groups
        .into_iter()
        .map(|(id, points)| json!({"id":id,"points":points,"roundingMetres":p["roundingMetres"]}))
        .collect();
    Ok((Value::Array(rows), delta, count))
}
fn results(w: &Value, key: &str) -> Result<Vec<Value>> {
    Ok(array(&w[key])?
        .iter()
        .map(|r| json!({"name":r["route"]["name"],"passed":key=="openings"}))
        .collect())
}
fn compare(base: &Path, dir: &Path, out: &Path) -> Result<Value> {
    let (p, w, negative) = controls(dir)?;
    let source = fs::read(dir.join(CANDIDATE))?;
    if source.strip_suffix(b"\n") != Some(fs::read(out.join(EXPORTED))?.as_slice())
        || negative != read_json(&out.join(PROBES))?
    {
        return Err("changed SH039 export or probe inputs".into());
    }
    let original = read_json(&out.join(REFUSAL))?;
    let positive = read_json(&out.join(POSITIVE))?;
    let blocked = read_json(&out.join(BLOCKED))?;
    let (groups, delta, count) = support(base, &p)?;
    let mut expected = results(&w, "openings")?;
    let contacts = results(&w, "contacts")?;
    let diagnostics=contacts.iter().map(|row|Ok(json!({"message":format!("Clearance {} is blocked or indeterminate",string(&row["name"])?) }))).collect::<Result<Vec<Value>>>()?;
    if original["valid"] != false
        || original["supportGroups"] != json!([])
        || original["diagnostics"]
            != json!([{"message":"native: invalid vertex, triangle or group cardinality (face limit 512)"}])
        || positive["valid"] != true
        || positive["supportGroups"] != groups
        || positive["diagnostics"] != json!([])
        || *array(&positive["clearances"])? != expected
        || !fs::read(out.join("CANDIDATE-STDERR.txt"))?.is_empty()
    {
        return Err("changed original refusal or positive result".into());
    }
    expected.extend(contacts);
    if blocked["valid"] != false
        || blocked["supportGroups"] != groups
        || *array(&blocked["diagnostics"])? != diagnostics
        || *array(&blocked["clearances"])? != expected
    {
        return Err("changed negative control".into());
    }
    let files = [REFUSAL, EXPORTED, POSITIVE, PROBES, BLOCKED]
        .into_iter()
        .map(|k| Ok((k.to_owned(), fs::read(out.join(k))?)))
        .collect::<Result<Products>>()?;
    Ok(
        json!({"actualSourcePointCount":count,"maximumMetreDifferenceFromExactRationalCalibration":delta,"files":pins(&files)}),
    )
}
pub(super) fn report(base: &Path, dir: &Path, flags: &[String]) -> Result<Value> {
    let mut args = flags.iter();
    let (mut studio, mut validator, mut output, mut check) = (None, None, None, false);
    while let Some(key) = args.next() {
        let mut path = || -> Result<PathBuf> {
            Ok(std::path::absolute(args.next().ok_or("missing argument")?)?)
        };
        match key.as_str() {
            "--studio" => studio = Some(path()?),
            "--validator" => validator = Some(path()?),
            "--output" => output = Some(path()?),
            "--check" => check = true,
            _ => return Err("invalid Vulture option".into()),
        }
    }
    let out = output.ok_or("expected --output")?;
    if !check {
        execute(
            dir,
            &out,
            &studio.ok_or("missing studio")?,
            &validator.ok_or("missing validator")?,
            &controls(dir)?.2,
        )?
    }
    compare(base, dir, &out)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn dir() -> PathBuf {
        root().join("integration/sh039-vulture-mk3")
    }
    #[test]
    fn probes_only_add_routes() -> Result<()> {
        let (p, w, negative) = controls(&dir())?;
        assert_eq!(negative["native"], p["native"]);
        let mut expected = array(&p["clearances"])?.clone();
        for item in array(&w["contacts"])? {
            expected.push(item["route"].clone())
        }
        assert_eq!(negative["clearances"], Value::Array(expected));
        Ok(())
    }
    #[test]
    fn reject_changed_contact() -> Result<()> {
        let base = root().join("assets/fleet/sh039");
        let dir = dir();
        let tmp = tempfile::tempdir()?;
        let out = tmp.path();
        let (p, w, negative) = controls(&dir)?;
        let (groups, _, _) = support(&base, &p)?;
        let openings = results(&w, "openings")?;
        let contacts = results(&w, "contacts")?;
        let diagnostics=contacts.iter().map(|r|json!({"message":format!("Clearance {} is blocked or indeterminate",r["name"].as_str().unwrap_or_default())})).collect::<Vec<_>>();
        let positive =
            json!({"valid":true,"diagnostics":[],"supportGroups":groups,"clearances":openings});
        let mut blocked = json!({"valid":false,"diagnostics":diagnostics,"supportGroups":groups,"clearances":([openings,contacts].concat())});
        let original = json!({"valid":false,"supportGroups":[],"diagnostics":[{"message":"native: invalid vertex, triangle or group cardinality (face limit 512)"}]});
        for (name, v) in [
            (PROBES, &negative),
            (REFUSAL, &original),
            (POSITIVE, &positive),
            (BLOCKED, &blocked),
        ] {
            fs::write(out.join(name), encode_line(v)?)?;
        }
        let mut source = fs::read(dir.join(CANDIDATE))?;
        source.pop();
        fs::write(out.join(EXPORTED), source)?;
        fs::write(out.join("CANDIDATE-STDERR.txt"), [])?;
        let data = compare(&base, &dir, out)?;
        assert_eq!(data["actualSourcePointCount"], 5406);
        assert!(!document(&data)?.contains(&b'\r'));
        blocked["clearances"][5]["passed"] = json!(true);
        fs::write(out.join(BLOCKED), encode_line(&blocked)?)?;
        assert!(compare(&base, &dir, out).is_err());
        Ok(())
    }
}
