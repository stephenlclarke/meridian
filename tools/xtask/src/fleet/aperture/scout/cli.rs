use super::*;
use std::path::{Component, PathBuf};

pub(crate) fn destination(selected: &Path, canonical: &Path) -> Result<PathBuf> {
    if selected.components().any(|v| v == Component::ParentDir) {
        return Err("parent component in output".into());
    }
    let path = std::path::absolute(selected)?;
    let temp = env::temp_dir();
    let path = if let Ok(rest) = path.strip_prefix(&temp) {
        temp.canonicalize()?.join(rest)
    } else {
        path
    };
    if path != canonical
        && (path.extension().is_none_or(|x| x != "json")
            || !path.starts_with(temp.canonicalize()?)
            || path.starts_with(root().canonicalize()?))
    {
        return Err("use the canonical outputs or temporary JSON files".into());
    }
    prepare::validate_path(&path)?;
    Ok(path)
}

pub(super) fn destinations(a: &Path, b: &Path, check: bool) -> Result<[PathBuf; 2]> {
    let dir = root().join(DIR);
    let a = destination(a, &dir.join(PACKAGE))?;
    let b = destination(b, &dir.join(FIXTURES))?;
    if check && !(a.is_file() && b.is_file()) {
        return Err("check requires both generated files".into());
    }
    if a.parent() == b.parent() {
        // Avoid two names aliasing on case- or normalisation-insensitive volumes.
        let name = |p: &Path| -> Result<String> {
            let text = p
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| s.is_ascii())
                .ok_or("use ASCII scratch file names")?;
            Ok(text.to_ascii_lowercase())
        };
        if name(&a)? == name(&b)? {
            return Err("outputs must be distinct".into());
        }
    }
    Ok([a, b])
}

fn validation(tool: &Path, doc: &Value, fixtures: &Value) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("package.json");
    let mut cases = vec![];
    for i in 0..=4 {
        let valid = i == 0;
        let mut data = doc.clone();
        let mut label = "original Scout open paths";
        if !valid {
            let r = &fixtures["solidRoutes"][i - 1];
            label = string(&r["name"])?;
            data["clearances"] = json!([{"name":label,"start":r["start"],"end":r["end"],"radiusMetres":r["radiusMetres"]}])
        }
        let file = dir.path().join(format!("report-{i}.json"));
        fs::write(&input, crate::studio::definition::encode(&data)?)?;
        let code = newt::validator::invoke(tool, &input, &file)?;
        let report = parse(&fs::read(file)?)?;
        let checks = array(&data["clearances"])?
            .iter()
            .map(|r| json!({"name":r["name"],"passed":valid}))
            .collect::<Vec<_>>();
        if code != i32::from(!valid)
            || report["valid"] != valid
            || report["clearances"] != json!(checks)
            || array(&report["supportGroups"])?.len() != 35
        {
            return Err(format!("changed validation {label}").into());
        }
        cases.push(json!({"label":label,"exitCode":code,"clearances":checks,"diagnostics":report["diagnostics"]}))
    }
    let first = cases.remove(0);
    Ok(json!({"validatorSHA256":sha(&fs::read(tool)?),"positive":first,"negative":cases}))
}
pub(super) fn pretty(v: &Value) -> Result<Vec<u8>> {
    let mut data = serde_json::to_vec_pretty(v)?;
    data.push(b'\n');
    Ok(data)
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let dir = root().join(DIR);
    let (mut a, mut b) = (dir.join(PACKAGE), dir.join(FIXTURES));
    let (mut check, mut contact, mut validator) = (true, false, None);
    let mut args = args.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        match flag {
            "--output" => a = args.next().ok_or("missing output")?.into(),
            "--fixtures" => b = args.next().ok_or("missing fixtures")?.into(),
            "--validator" => validator = Some(Path::new(args.next().ok_or("missing validator")?)),
            "--write" => check = false,
            "--check" => check = true,
            "--station" => contact = true,
            _ => return Err(format!("unexpected Scout option {flag}").into()),
        }
    }
    if contact && (!check || validator.is_some()) {
        return Err("station check requires read-only inputs".into());
    }
    let paths = destinations(&a, &b, check)?;
    let doc = package(&root().join("assets/fleet/sh033"))?;
    let evidence = fixtures(&doc)?;
    let bytes = [prepare::encode_line(&doc)?, pretty(&evidence)?];
    for (path, data) in paths.iter().zip(&bytes) {
        if !check {
            prepare::replace(path, data)?
        }
        if fs::read(path)? != *data {
            return Err(format!("changed Scout output {}", path.display()).into());
        }
    }
    if let Some(tool) = validator {
        let mut result = validation(tool, &doc, &evidence)?;
        result["sourcePackageSHA256"] = json!(sha(&bytes[0]));
        result["fixtureSHA256"] = json!(sha(&bytes[1]));
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else if contact {
        println!("{}", serde_json::to_string_pretty(&crossing(&doc)?)?);
    }
    Ok(())
}
