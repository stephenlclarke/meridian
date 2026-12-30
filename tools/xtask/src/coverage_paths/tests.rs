use super::*;
const SAMPLE: &str = r#"<coverage lines-covered="1" lines-valid="2" branch-rate="0.5"><sources><source>tools</source><source>crates/desktop/tools</source></sources><packages><package><classes><class filename="ordinary.rs" line-rate="1"><lines><line number="1" hits="7" branch="true" condition-coverage="50% (1/2)" /></lines></class><class filename="nested.rs" line-rate="0"><lines><line number="1" hits="0" /></lines></class></classes></package></packages></coverage>"#;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    input: PathBuf,
    output: PathBuf,
}
impl Fixture {
    fn new() -> Result<Self> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        for file in ["tools/ordinary.rs", "crates/desktop/tools/nested.rs"] {
            fs::create_dir_all(root.join(file).parent().ok_or("missing parent")?)?;
            fs::write(root.join(file), "const VALUE: u8 = 1;\n")?;
        }
        let input = root.join("input.xml");
        let output = root.join("coverage/sonar.xml");
        fs::write(&input, SAMPLE)?;
        Ok(Self {
            _dir: temp,
            root,
            input,
            output,
        })
    }
    fn bind(&self) -> Result<Vec<String>> {
        normalize(&self.root, &self.input, &self.output)
    }
}

#[test]
fn preserve_both_module_sources_measurements_and_original() -> Result<()> {
    let f = Fixture::new()?;
    assert_eq!(
        f.bind()?,
        ["tools/ordinary.rs", "crates/desktop/tools/nested.rs"]
    );
    let expected = SAMPLE
        .replace("ordinary.rs", "tools/ordinary.rs")
        .replace("nested.rs", "crates/desktop/tools/nested.rs")
        .replace(
            "tools</source><source>crates/desktop/tools",
            &f.root.display().to_string(),
        );
    assert_eq!(
        fs::read_to_string(&f.output)?,
        format!("<?xml version='1.0' encoding='utf-8'?>\n{expected}")
    );
    assert_eq!(fs::read_to_string(&f.input)?, SAMPLE);
    Ok(())
}
#[test]
fn root_relative_filename_and_missing_sources() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        &f.input,
        r#"<coverage><class filename="tools/ordinary.rs" /><class filename="crates/desktop/tools/nested.rs" /></coverage>"#,
    )?;
    assert_eq!(f.bind()?.len(), 2);
    assert!(
        fs::read_to_string(&f.output)?.contains(&format!("<source>{}</source>", f.root.display()))
    );
    Ok(())
}
#[test]
fn ambiguous_and_absent_sources_refuse_before_publication() -> Result<()> {
    let f = Fixture::new()?;
    let other = f.root.join("crates/desktop/tools/ordinary.rs");
    fs::write(&other, "")?;
    assert!(f.bind().is_err() && !f.output.exists());
    fs::remove_file(other)?;
    fs::remove_file(f.root.join("tools/ordinary.rs"))?;
    assert!(f.bind().is_err() && !f.output.exists());
    Ok(())
}
#[test]
fn outside_source_traversal_and_empty_report_refuse() -> Result<()> {
    let f = Fixture::new()?;
    for xml in [
        SAMPLE.replace("ordinary.rs", ""),
        SAMPLE.replace("ordinary.rs", "../outside.rs"),
        SAMPLE.replace(">tools<", ">..<"),
        "<coverage/>".into(),
        "<coverage>".into(),
    ] {
        fs::write(&f.input, xml)?;
        assert!(f.bind().is_err() && !f.output.exists());
    }
    Ok(())
}
#[test]
fn cannot_overwrite_raw_report() -> Result<()> {
    let f = Fixture::new()?;
    assert!(normalize(&f.root, &f.input, &f.input).is_err());
    assert_eq!(fs::read_to_string(f.input)?, SAMPLE);
    Ok(())
}
#[test]
fn cli_requires_all_paths_and_creates_output() -> Result<()> {
    let f = Fixture::new()?;
    run(&[&f.root, &f.input, &f.output].map(|p| p.display().to_string()))?;
    assert!(f.output.is_file());
    assert!(run(&[]).is_err());
    Ok(())
}
