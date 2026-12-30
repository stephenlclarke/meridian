use super::*;
use std::process::Command;
fn git(base: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").current_dir(base).args(args).output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_string())
}
fn commit(base: &Path) -> Result<String> {
    git(base, &["add", "--all"])?;
    git(
        base,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ],
    )?;
    git(base, &["rev-parse", "HEAD"])
}
#[test]
fn two_real_group_archives_and_independent_sha() -> Result<()> {
    let base = root().canonicalize()?;
    let db = Repository::open(&base)?;
    for (id, digest) in [
        (
            "SH038",
            "79da2b2d38c3f41ce337c8f0f05ae0a55cb301e607d0de74f714f9211697d462",
        ),
        (
            "SH039",
            "2a0c7fee34a90a4b42da8927b1640d5c297e990890ef172aebf0844942f310d9",
        ),
    ] {
        let specs = contracts()?;
        let path = Path::new(string(&specs[id]["path"])?);
        let (_, spec, doc) = selection(&base, path)?;
        let rows = [&doc["detail"]["groups"], &doc["native"]["groups"]];
        assert_eq!(sha(&serde_json::to_vec(&rows)?), digest);
        let archive = groups(&db, id, &spec["pin"])?;
        for lod in ["detail", "native"] {
            let ids = &doc[lod]["groups"];
            assert_eq!(*ids, archive[lod]["groups"]);
            for changed in [
                Value::Bool(false),
                array(ids)?
                    .iter()
                    .find(|&v| v != &ids[0])
                    .ok_or("groups")?
                    .clone(),
            ] {
                let mut m = doc.clone();
                m[lod]["groups"][0] = changed;
                assert!(
                    verify(id, &spec, &m, REVISION, &db, &base)
                        .err()
                        .ok_or("mutation accepted")?
                        .to_string()
                        .contains("membership")
                );
            }
        }
        for key in ["meridianRevision", "path", "sha256"] {
            let mut m = doc.clone();
            m["provenance"]["groupSource"][key] = json!("changed");
            assert!(
                verify(id, &spec, &m, REVISION, &db, &base)
                    .err()
                    .ok_or("mutation accepted")?
                    .to_string()
                    .contains("provenance")
            );
        }
        assert!(groups(&db, "SH000", &spec["pin"]).is_err());
    }
    Ok(())
}
#[test]
fn canonical_selection_only() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().canonicalize()?;
    let name = Path::new(string(&contracts()?["SH038"]["path"])?).to_owned();
    let canonical = base.join(&name);
    fs::create_dir_all(canonical.parent().ok_or("parent")?)?;
    let other = base.join("other.json");
    fs::write(&other, "{}")?;
    for p in [&other, &base.join("dir/..").join(&name), &canonical] {
        assert!(selection(&base, p).is_err())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&other, &canonical)?;
        assert!(selection(&base, &canonical).is_err())
    }
    Ok(())
}
#[test]
fn committed_sources_override_working_files_and_refuse_mutations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let legacy = root.join("legacy repo");
    let archive = root.join("group repo");
    for repo in [&legacy, &archive] {
        fs::create_dir(repo)?;
        git(repo, &["init", "-q", "--object-format=sha1"])?;
        git(repo, &["config", "core.autocrlf", "false"])?;
    }
    let mesh = "vertices=[[0,0,0],[1,0,0],[0,1,0]]\nfaces=[[0,1,2]]\nfaceMaterials=[0]\nlicense='MIT'\nappearanceLicense='MIT'\nmaterials=[{name='paint',colour=305420031,emissive=false}]\n";
    let resource = format!("id='SH038'\nname='Test'\n[design]\n{mesh}[nativeDesign]\n{mesh}");
    let original = model(resource.as_bytes())?;
    let mut spec = contracts()?["SH038"].clone();
    let mut files = json!({});
    for (key, bytes) in [
        ("resource", resource.into_bytes()),
        (
            "contract",
            b"id='SH038'\nname='Test'\n[source]\ngeometrySHA256='geometry'".to_vec(),
        ),
        (
            "native",
            serde_json::to_vec(
                &json!({"id":"SH038","sourceSHA256":"geometry","nativeDesign":original["nativeDesign"]}),
            )?,
        ),
        (
            "engineering",
            serde_json::to_vec(
                &json!({"id":"SH038","detailedSourceSHA256":"geometry","metresPerSourceUnitExact":"3/2"}),
            )?,
        ),
        (
            "ownership",
            serde_json::to_vec(&json!({"id":"SH038","geometrySHA256":"geometry"}))?,
        ),
        ("license", b"notice".to_vec()),
    ] {
        let path = string(&spec["files"][key])?;
        let dest = legacy.join(path);
        fs::create_dir_all(dest.parent().ok_or("parent")?)?;
        fs::write(&dest, &bytes)?;
        files[key] = json!({"path":path,"sha256":sha(&bytes)});
    }
    let rev = commit(&legacy)?;
    let level =
        json!({"vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]],"groups":[0,0,0]});
    let bytes = serde_json::to_vec(&json!({"id":"SH038","detail":level,"native":level}))?;
    fs::write(archive.join("groups"), &bytes)?;
    fs::write(archive.join("other"), "bad")?;
    let history = commit(&archive)?;
    spec["pin"] = json!({"meridianRevision":history,"path":"groups","sha256":sha(&bytes)});
    let doc = json!({"id":"SH038","name":"Test","detail":level,"native":level,"schema":2,"clearances":[],"flight":{"maxSpeed":null},"engineering":null,"metresPerUnit":1.5,"materials":[{"name":"paint","rgb":[18,52,86],"alpha":255,"emissive":false}],"faceMaterials":[0],"nativeFaceMaterials":[0],"provenance":{"license":"notice","legacyRevision":rev,"groupSource":spec["pin"],"sourceFiles":files,"geometrySHA256":"geometry"}});
    let db = Repository::open(&archive)?;
    verify("SH038", &spec, &doc, &rev, &db, &legacy)?;
    let origin = Repository::open(&legacy)?;
    for invalid in [
        &legacy.join("Sources"),
        &legacy.join(".git"),
        &legacy.join(".git/objects"),
        &legacy.join("LICENSE"),
        &root,
    ] {
        assert!(Repository::open(invalid).is_err())
    }
    assert!(origin.blob("--output=bad", "LICENSE").is_err());
    for (repo, file, other) in [
        (&archive, "groups", "other"),
        (&legacy, "LICENSE", string(&spec["files"]["native"])?),
    ] {
        let a = git(repo, &["rev-parse", &format!("HEAD:{file}")])?;
        let b = git(repo, &["rev-parse", &format!("HEAD:{other}")])?;
        git(repo, &["replace", &a, &b])?;
        assert_ne!(
            git(repo, &["cat-file", "blob", &a])?.as_bytes(),
            fs::read(repo.join(file))?
        );
    }
    verify("SH038", &spec, &doc, &rev, &db, &legacy)?;
    let suffixes = if cfg!(unix) {
        vec![" repo", "\r", "\n"]
    } else {
        vec![" repo"]
    };
    for suffix in suffixes {
        for bare in [false, true] {
            let dest = format!("copy-{bare}{suffix}");
            let mut args = vec!["clone", "-q"];
            if bare {
                args.push("--bare")
            }
            args.extend(["legacy repo", &dest]);
            git(&root, &args)?;
            let p = root.join(dest);
            if bare {
                assert!(Repository::open(&p.join("objects")).is_err())
            }
            verify("SH038", &spec, &doc, &rev, &db, &p)?;
        }
    }
    fs::write(archive.join("second"), "second")?;
    commit(&archive)?;
    git(
        &root,
        &[
            "clone",
            "--depth",
            "1",
            "--no-local",
            "-q",
            "group repo",
            "shallow",
        ],
    )?;
    let shallow = root.join("shallow");
    let db = Repository::open(&shallow)?;
    assert!(db.blob(&history, "groups").is_err());
    fs::write(shallow.join("groups"), "corrupt")?;
    verify("SH038", &spec, &doc, &rev, &db, &legacy)?;
    commit(&shallow)?;
    assert!(groups(&db, "SH038", &spec["pin"]).is_err());
    let db = Repository::open(&archive)?;
    for (path, value) in [
        ("/id", json!("SH039")),
        ("/provenance/legacyRevision", json!("wrong")),
        ("/provenance/sourceFiles/license/path", json!("wrong")),
        ("/provenance/sourceFiles/license/sha256", json!("wrong")),
    ] {
        let mut changed = doc.clone();
        *changed.pointer_mut(path).ok_or("field")? = value;
        assert!(verify("SH038", &spec, &changed, &rev, &db, &legacy).is_err());
    }
    let data = originals(&origin, &rev, &spec, &doc["provenance"])?;
    for path in [
        "/name",
        "/provenance/geometrySHA256",
        "/provenance/license",
        "/engineering",
        "/flight/maxSpeed",
        "/clearances",
        "/schema",
        "/metresPerUnit",
        "/detail/vertices",
        "/native/triangles",
        "/faceMaterials",
        "/nativeFaceMaterials",
        "/materials",
    ] {
        let mut changed = doc.clone();
        *changed.pointer_mut(path).ok_or("field")? = json!(1);
        assert!(validate("SH038", &changed, &data).is_err(), "{path}");
    }
    for path in [
        "/native/nativeDesign/vertices/0/0",
        "/resource/design/appearanceLicense",
    ] {
        let mut changed = data.clone();
        *changed.pointer_mut(path).ok_or("source")? = json!(2);
        assert!(validate("SH038", &doc, &changed).is_err());
    }
    Ok(())
}
