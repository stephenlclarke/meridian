//! Exercise the actual remaining producers through their public CLI. Keep
//! output comparisons and no-write checks in Rust as each tool is replaced.
use super::*;
use std::{env, process::Command, time::SystemTime};

#[derive(Debug, PartialEq)]
struct Snapshot {
    modified: SystemTime,
    #[cfg(unix)]
    inode: u64,
    digest: String,
}

impl Ship {
    fn snapshot(&self) -> Result<BTreeMap<PathBuf, Snapshot>> {
        let mut files = BTreeMap::new();
        for dir in [&self.assets, &self.integration] {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                let metadata = entry.metadata()?;
                if !metadata.is_file() {
                    return Err(format!("unexpected asset type {}", path.display()).into());
                }
                files.insert(
                    path.clone(),
                    Snapshot {
                        modified: metadata.modified()?,
                        #[cfg(unix)]
                        inode: std::os::unix::fs::MetadataExt::ino(&metadata),
                        digest: fleet::sha(&read(&path)?),
                    },
                );
            }
        }
        Ok(files)
    }

    fn verify(&self) -> Result<Vec<u8>> {
        if !crate::quality::contact_profiles()?.contains_key(self.id) {
            return Err("missing contact profile".into());
        }
        let mut command = measurement();
        let out = command
            .current_dir(root())
            .args(["--original", "contacts", self.id])
            .output()?;
        if !out.status.success() {
            return Err(format!(
                "contact proof {}: {}",
                self.id,
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        if self.id == "sh055" {
            let split = command.arg("--collision").output()?;
            assert!(split.status.success());
            assert_eq!(
                split.stdout,
                read(&self.integration.join("COLLISION-CONTACT-RESULT.json"))?
            );
            let collision: Value = serde_json::from_slice(&split.stdout)?;
            assert_eq!(collision["supportGroups"], 26);
            assert_eq!(collision["overlappingVertices"], 56);
            assert_eq!(
                collision["sourceFacesCovered"],
                serde_json::json!({"detailed":4504,"native":244})
            );
            assert_eq!(
                collision["wingFacesCovered"],
                serde_json::json!({"detailed":1432,"native":72})
            );
            let base = self.record("SURFACE-FIT.json")?;
            let fit = self.record("COLLISION-FIT.json")?;
            for key in ["detailed", "native"] {
                assert_eq!(fit["fullUpperMillimetres"][key], 3596);
                assert!(
                    base["fullUpperMillimetres"][key]
                        .as_i64()
                        .ok_or("missing prior bound")?
                        - 3596
                        > 2400
                );
            }
            assert_eq!(
                fit["priorWingStrictLowerMillimetres"],
                serde_json::json!({"detailed":5083,"native":5126})
            );
            let original: Value = serde_json::from_slice(&out.stdout)?;
            assert_eq!(
                original["clearanceMillimetres"],
                collision["clearanceMillimetres"]
            );
        }
        Ok(out.stdout)
    }

    pub(super) fn replay(&self) -> Result<()> {
        let before = self.snapshot()?;
        fleet::prepare::run(&[self.id.into(), "--check".into()])?;
        assert_eq!(
            before,
            self.snapshot()?,
            "check modified the source or an output"
        );
        if self
            .record("CRITERIA.json")?
            .get("candidateRebuild")
            .is_some_and(|value| value == "tools/xtask/src/fleet/rebuild.rs")
        {
            fleet::prepare::run(&[self.id.into(), "--rebuild".into()])?;
            assert_eq!(
                before,
                self.snapshot()?,
                "reconstruction changed its inputs"
            );
        }
        let measured = self.verify()?;
        assert_eq!(
            measured,
            read(&self.integration.join("CONTACT-RESULT.json"))?
        );
        assert_eq!(before, self.snapshot()?, "verification changed the inputs");
        Ok(())
    }
}

pub(super) fn measurement() -> Command {
    if let Some(bin) = env::var_os("MERIDIAN_CONTACTS_EXE") {
        Command::new(bin)
    } else {
        let mut cargo = Command::new(env!("CARGO"));
        cargo.args([
            "run",
            "--quiet",
            "--locked",
            "--release",
            "-p",
            "meridian-geometry",
            "--bin",
            "hull-measure",
            "--",
        ]);
        cargo
    }
}
