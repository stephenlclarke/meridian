use super::*;
use import::{ARCHIVE, MEMBER, SOURCES, approved, execute};

// A one-member stored ZIP. Keep the test independent of local archive writers.
fn zip(data: &[u8]) -> Vec<u8> {
    let mut fields = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    fields.extend(crc32fast::hash(data).to_le_bytes());
    fields.extend((data.len() as u32).to_le_bytes().repeat(2));
    fields.extend((MEMBER.len() as u16).to_le_bytes());
    fields.extend([0; 2]);
    let mut buf = b"PK\x03\x04".to_vec();
    buf.extend(&fields);
    buf.extend(MEMBER.as_bytes());
    buf.extend(data);
    let start = buf.len() as u32;
    buf.extend(b"PK\x01\x02\x14\x00");
    buf.extend(fields);
    buf.extend([0; 14]);
    buf.extend(MEMBER.as_bytes());
    let length = buf.len() as u32 - start;
    buf.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    buf.extend(length.to_le_bytes());
    buf.extend(start.to_le_bytes());
    buf.extend([0; 2]);
    buf
}
struct Fixture {
    temp: tempfile::TempDir,
    base: PathBuf,
    archive: PathBuf,
    dest: PathBuf,
    args: Vec<String>,
    pin: String,
}
impl Fixture {
    fn new() -> Result<Self> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("approved");
        let dest = temp.path().join(ASSET);
        fs::create_dir_all(&dest)?;
        for (i, path) in SOURCES.iter().enumerate() {
            let folder = base.join(if i == 1 { "proposal" } else { "snapshot" });
            write(
                &folder,
                path,
                read(&root().join(ASSET), geometry::INPUTS[i])?,
            )?;
        }
        let data = zip(&read(&root().join(ASSET), "contract.toml")?);
        let archive = write(&base, "r3.zip", &data)?;
        let args = [
            "--snapshot",
            "snapshot",
            "--proposal",
            "proposal",
            "--archive",
            "r3.zip",
        ]
        .map(String::from)
        .to_vec();
        Ok(Self {
            temp,
            base,
            archive,
            dest,
            args,
            pin: sha(&data),
        })
    }
    fn run(&self, check: bool) -> Result<Value> {
        let mut args = self.args.clone();
        if check {
            args.push("--check".into());
        }
        execute(self.temp.path(), &self.base, &args, &self.pin, |p| {
            Ok(fs::read(p)?)
        })
    }
}
#[test]
fn generation_matches_every_packaged_output_and_check_writes_nothing() -> Result<()> {
    let f = Fixture::new()?;
    let status = f.run(false)?;
    assert_eq!(fs::read_dir(&f.dest)?.count(), 11);
    for file in fs::read_dir(&f.dest)? {
        let file = file?;
        assert_eq!(
            fs::read(file.path())?,
            fs::read(root().join(ASSET).join(file.file_name()))?
        );
        #[cfg(unix)]
        fs::set_permissions(file.path(), readonly(file.path())?)?;
    }
    assert_eq!(status, f.run(true)?);
    let license = f.dest.join("LICENSE");
    fs::remove_file(&license)?;
    fs::write(&license, "changed")?;
    assert!(f.run(true).is_err());
    assert_eq!(fs::read(license)?, b"changed");
    Ok(())
}
#[cfg(unix)]
fn readonly(path: PathBuf) -> Result<fs::Permissions> {
    let mut perm = fs::metadata(path)?.permissions();
    perm.set_readonly(true);
    Ok(perm)
}
#[test]
fn legitimate_cli_check_reads_the_selected_zip_once_and_emits_result() -> Result<()> {
    let mut f = Fixture::new()?;
    f.run(false)?;
    f.args[1] = f.base.join("snapshot").display().to_string();
    f.args.push("--check".into());
    let mut reads = vec![];
    let value = execute(f.temp.path(), &f.base, &f.args, &f.pin, |path| {
        reads.push(path.to_owned());
        Ok(fs::read(path)?)
    })?;
    assert_eq!(reads, [f.archive]);
    assert_eq!(
        value,
        json!({"status":"SOURCE_BYTES_AND_VERTEX_ENCODING_ONLY","vertices":{"detailed":4360,"native":984},"envelopeOrConstructorExecuted":false})
    );
    Ok(())
}
#[test]
fn real_archive_pin_refuses_the_test_zip_before_parsing_or_writing() -> Result<()> {
    let mut f = Fixture::new()?;
    f.pin = ARCHIVE.into();
    assert!(
        f.run(false)
            .is_err_and(|e| e.to_string().contains("changed R3 archive"))
    );
    assert_eq!(fs::read_dir(&f.dest)?.count(), 0);
    Ok(())
}
#[test]
fn archive_gate_and_pinned_member_are_independent() -> Result<()> {
    let mut f = Fixture::new()?;
    let bad = zip(b"other contract");
    f.pin = sha(&bad);
    fs::write(&f.archive, bad)?;
    assert!(
        f.run(false)
            .is_err_and(|e| e.to_string().contains("contract.toml"))
    );
    assert_eq!(fs::read_dir(&f.dest)?.count(), 0);
    Ok(())
}
#[test]
fn changed_input_and_notice_leave_existing_outputs_intact() -> Result<()> {
    let f = Fixture::new()?;
    f.run(false)?;
    for (i, name) in SOURCES.iter().enumerate() {
        let file = f
            .base
            .join(if i == 1 { "proposal" } else { "snapshot" })
            .join(name);
        let bytes = fs::read(&file)?;
        fs::write(&file, "bad")?;
        assert!(
            f.run(false)
                .is_err_and(|e| e.to_string().contains(geometry::INPUTS[i]))
        );
        fs::write(file, bytes)?;
    }
    f.run(true)?;
    Ok(())
}
#[test]
fn missing_or_non_directory_source_root_refuses() -> Result<()> {
    let f = Fixture::new()?;
    assert!(approved(None).is_err());
    assert!(approved(Some(f.archive)).is_err());
    assert_eq!(approved(Some(f.base.clone()))?, f.base.canonicalize()?);
    Ok(())
}
#[test]
fn paths_outside_the_approved_directory_and_wrong_types_refuse_without_reading() -> Result<()> {
    let mut f = Fixture::new()?;
    for path in [
        "../approved/snapshot".into(),
        f.dest.display().to_string(),
        "r3.zip".into(),
    ] {
        f.args[1] = path;
        assert!(
            execute(f.temp.path(), &f.base, &f.args, &f.pin, |_| panic!(
                "read archive"
            ))
            .is_err()
        );
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn source_redirect_is_refused_before_reading() -> Result<()> {
    let mut f = Fixture::new()?;
    std::os::unix::fs::symlink(&f.archive, f.base.join("redirect"))?;
    f.args[5] = "redirect".into();
    assert!(
        execute(f.temp.path(), &f.base, &f.args, &f.pin, |_| panic!(
            "read archive"
        ))
        .is_err()
    );
    Ok(())
}
#[test]
fn output_file_type_preflight_preserves_existing_files() -> Result<()> {
    let f = Fixture::new()?;
    write(&f.dest, "resource.toml", "sentinel")?;
    fs::create_dir(f.dest.join("MANIFEST.json"))?;
    assert!(f.run(false).is_err());
    assert_eq!(read(&f.dest, "resource.toml")?, b"sentinel");
    Ok(())
}
#[test]
fn comparison_cardinalities_and_source_licenses_refuse() -> Result<()> {
    let mut model = json!({"vertices":[],"faces":[],"license":"MIT","appearanceLicense":"MIT"});
    geometry::validate(&model, &model, 0, 0)?;
    assert!(geometry::validate(&model, &json!({}), 0, 0).is_err());
    assert!(geometry::validate(&model, &model, 1, 0).is_err());
    for key in ["appearanceLicense", "license"] {
        model[key] = json!("changed");
        assert!(geometry::validate(&model, &model, 0, 0).is_err());
        model[key] = json!("MIT");
    }
    Ok(())
}
#[test]
fn component_order_membership_and_coordinate_arity_refuse() {
    let part = json!({"faceStart":1,"faceCount":1,"vertexStart":0,"vertexCount":3});
    assert!(geometry::ranges(&[part], 3, 1).is_err());
    assert!(geometry::ranges(&[], 3, 1).is_err());
    assert!(geometry::point(&json!([1, 2]), &mut vec![]).is_err());
}
#[test]
fn component_group_counts_and_triangle_indices_refuse() {
    assert!(geometry::Pieces::default().finish().is_err());
    assert!(geometry::membership(&Default::default(), &[]).is_err());
    assert!(geometry::triangles(&[json!([0, 1, 3])], 0..3, 0, &mut vec![]).is_err());
}
#[test]
fn script_entry_point_exposes_existing_flags_and_approved_root() -> Result<()> {
    for word in [
        "--snapshot",
        "--proposal",
        "--archive",
        "--check",
        "MERIDIAN_MULE_SOURCE_ROOT",
    ] {
        assert!(import::HELP.contains(word));
    }
    import::run(&root(), &["--help".into()])
}
