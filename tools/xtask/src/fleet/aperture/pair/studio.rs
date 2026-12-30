use super::*;
use std::process::Command;
pub(super) fn file(z: bool) -> &'static str {
    if z {
        "ZEBU-STUDIO.json"
    } else {
        "SERVAL-STUDIO.json"
    }
}
fn exported(z: bool) -> &'static str {
    if z {
        "ZEBU-EXPORTED.hull.json"
    } else {
        "SERVAL-EXPORTED.hull.json"
    }
}
const REPORT: &str = "EXPORT-REPORT.json";
const BLOCKED: &str = "BLOCKED-REPORT.json";
const NEGATIVE: &str = "BLOCKED-PROBES.json";
pub(super) fn report(dir: &Path, z: bool, flags: &[String]) -> Result<Value> {
    let mut args = flags.iter();
    let (mut output, mut studio, mut validator, mut check) = (None, None, None, false);
    while let Some(arg) = args.next() {
        let mut path =
            || -> Result<PathBuf> { Ok(std::path::absolute(args.next().ok_or("missing path")?)?) };
        match arg.as_str() {
            "--output" => output = Some(path()?),
            "--studio" => studio = Some(path()?),
            "--validator" => validator = Some(path()?),
            "--check" => check = true,
            _ => return Err("unknown Studio argument".into()),
        }
    }
    let out = output.ok_or("missing output")?;
    let raw = fs::read(dir.join(file(z)))?;
    let def: Value = serde_json::from_slice(&raw)?;
    let witness: Value = serde_json::from_slice(&fs::read(dir.join("CONTACT-WITNESSES.json"))?)?;
    let mut negative = def.clone();
    negative["clearances"]
        .as_array_mut()
        .ok_or("routes")?
        .extend(
            array(&witness["contacts"])?
                .iter()
                .map(|c| c["route"].clone()),
        );
    if !check {
        let studio = studio.ok_or("missing Studio")?;
        let validator = validator.ok_or("missing validator")?;
        fs::create_dir(&out)?;
        fs::write(out.join(NEGATIVE), encode_line(&negative)?)?;
        let mut cmd = Command::new(&studio);
        if studio.file_stem().is_some_and(|s| s == "xtask") {
            cmd.arg("studio").arg("--validator").arg(&validator);
        }
        let positive = cmd
            .arg("--definition")
            .arg(dir.join(file(z)))
            .arg("--export")
            .arg(out.join(exported(z)))
            .arg("--no-browser")
            .output()?;
        fs::write(out.join(REPORT), positive.stdout)?;
        fs::write(out.join("EXPORT-STDERR.txt"), positive.stderr)?;
        ensure(positive.status.success(), "export failed")?;
        let result = Command::new(validator)
            .arg("validate")
            .arg(out.join(NEGATIVE))
            .arg("--report")
            .arg(out.join(BLOCKED))
            .output()?;
        fs::write(out.join("BLOCKED-STDOUT.txt"), result.stdout)?;
        fs::write(out.join("BLOCKED-STDERR.txt"), result.stderr)?;
        ensure(result.status.code() == Some(1), "expected refusal")?;
    }
    let read =
        |key: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(out.join(key))?)?) };
    ensure(
        fs::read(out.join(exported(z)))? == raw.strip_suffix(b"\n").ok_or("missing line feed")?
            && read(NEGATIVE)? == negative
            && fs::read(out.join("EXPORT-STDERR.txt"))?.is_empty(),
        "export or negative input changed",
    )?;
    verify(&def, &witness, &read(REPORT)?, &read(BLOCKED)?, z)?;
    let files = [exported(z), REPORT, NEGATIVE, BLOCKED]
        .into_iter()
        .map(|k| Ok((k.into(), fs::read(out.join(k))?)))
        .collect::<Result<Vec<_>>>()?;
    Ok(prepare::pins(&files))
}
pub(super) fn verify(d: &Value, w: &Value, ok: &Value, bad: &Value, z: bool) -> Result<()> {
    let mut groups = BTreeMap::<usize, Vec<&Value>>::new();
    for k in ["detail", "native"] {
        let m = &d[k];
        let verts = array(&m["vertices"])?;
        let ids = array(&m["groups"])?;
        ensure(verts.len() == ids.len(), "support count")?;
        for (p, i) in verts.iter().zip(ids) {
            groups.entry(index(i)?).or_default().push(p);
        }
    }
    ensure(groups.len() == if z { 24 } else { 23 }, "support groups")?;
    let support=Value::Array(groups.iter().map(|(id,points)|json!({"id":id,"points":points,"roundingMetres":d["roundingMetres"]})).collect());
    let mut routes: Vec<_> = array(&w[if z { "clearances" } else { "openings" }])?
        .iter()
        .map(|r| json!({"name":r["route"]["name"],"passed":true}))
        .collect();
    ensure(
        ok["valid"] == true
            && ok["diagnostics"] == json!([])
            && ok["supportGroups"] == support
            && array(&ok["clearances"])? == &routes,
        "opening report",
    )?;
    let mut errors = vec![];
    for c in array(&w["contacts"])? {
        let name = string(&c["route"]["name"])?;
        routes.push(json!({"name":name,"passed":false}));
        errors.push(json!({"message":format!("Clearance {name} is blocked or indeterminate")}));
    }
    ensure(
        bad["valid"] == false
            && bad["supportGroups"] == support
            && array(&bad["clearances"])? == &routes
            && array(&bad["diagnostics"])? == &errors,
        "blocked route report",
    )
}
