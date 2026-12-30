//! Source and binary contracts shared by the original and candidate fleet.
//! Keep each ship and assertion group separately selectable in libtest.
use crate::{Result, array, fleet, index, num, root, string};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[cfg(feature = "fleet-replay")]
mod air;
pub(crate) mod presentation;
#[cfg(feature = "fleet-replay")]
mod replay;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    folder: String,
    studio: String,
    magic: String,
    faces: Vec<usize>,
    scale: [usize; 2],
    groups: usize,
    routes: usize,
    mass: f64,
    clearance: Vec<usize>,
    surface: Value,
    parts: Option<[usize; 3]>,
    #[serde(default)]
    signed: bool,
    pins: BTreeMap<String, String>,
    counts: BTreeMap<String, usize>,
    native_difference: Option<Value>,
    ceilings: Option<BTreeMap<String, usize>>,
}

struct Ship {
    id: &'static str,
    assets: PathBuf,
    integration: PathBuf,
    spec: &'static Contract,
}

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn json_file(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&read(path)?)?)
}

impl Ship {
    fn new(id: &'static str) -> Self {
        static CASES: LazyLock<BTreeMap<String, Contract>> = LazyLock::new(|| {
            serde_json::from_str(include_str!("contracts.json"))
                .unwrap_or_else(|e| panic!("invalid fleet contracts: {e}"))
        });
        let spec = &CASES[id];
        assert!(spec.folder.starts_with(&format!("{id}-")));
        Self {
            id,
            assets: root().join("assets/fleet").join(id),
            integration: root().join("integration").join(&spec.folder),
            spec,
        }
    }

    fn record(&self, name: &str) -> Result<Value> {
        json_file(&self.integration.join(name))
    }

    fn source(&self) -> Result<Value> {
        fleet::model(&read(&self.assets.join("resource.toml"))?)
    }

    fn candidate(&self) -> Result<Value> {
        json_file(&self.assets.join("GENERATED-COLLISION.json"))
    }

    fn originals(&self) -> Result<()> {
        let manifest = self.record("FROZEN-SOURCES.json")?;
        assert_eq!(manifest["tree"], "68fec574df12ddf74acb14747e0dd6839f478642");
        let geometry = json_file(&self.assets.join("SOURCE-GEOMETRY.json"))?;
        let pins = manifest["paths"].as_object().ok_or("missing provenance")?;
        assert!(!pins.is_empty());
        // Frozen IDs are Git identifiers from the original repository.
        // Keep its object format independent of the checkout. SHA-256
        // authenticates the raw files before we compare those identifiers.
        let archive = tempfile::tempdir()?;
        let legacy_git = || {
            let mut cmd = std::process::Command::new("git");
            cmd.env("GIT_DIR", archive.path())
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_COMMON_DIR")
                .env_remove("GIT_OBJECT_DIRECTORY");
            cmd
        };
        let init = legacy_git()
            .args([
                "init",
                "--quiet",
                "--bare",
                "--template=",
                "--object-format=sha1",
            ])
            .output()?;
        if !init.status.success() {
            return Err(String::from_utf8_lossy(&init.stderr).into_owned().into());
        }
        let mut git = legacy_git();
        git.args(["hash-object", "--no-filters", "--"]);
        for (name, record) in pins {
            let dir = if name.ends_with(".rgba") {
                root().join("assets/fleet/sh001")
            } else if name.starts_with("LEGACY-") || name == "ORIGINAL-OWNERSHIP.json" {
                self.integration.clone()
            } else {
                self.assets.clone()
            };
            let path = dir.join(name);
            let raw = read(&path)?;
            git.arg(path);
            assert_eq!(record["bytes"], raw.len(), "{name}");
            assert_eq!(record["sha256"], fleet::sha(&raw), "{name}");
        }
        let output = git.output()?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
        }
        let mut ids = std::str::from_utf8(&output.stdout)?.lines();
        for (name, record) in pins {
            assert_eq!(
                record["blob"],
                ids.next().ok_or("missing Git object ID")?,
                "{name}"
            );
        }
        assert!(ids.next().is_none());
        let source = self.source()?;
        let native = &source["nativeDesign"];
        assert_eq!(
            native,
            &json_file(&self.assets.join("native-export.json"))?["nativeDesign"]
        );
        let mut faces = vec![
            array(&source["design"]["faces"])?.len(),
            array(&native["faces"])?.len(),
        ];
        if let Some(counts) = self.spec.parts {
            let ownership = self.record("ORIGINAL-OWNERSHIP.json")?;
            let candidate = self.candidate()?;
            let original = &ownership["models"];
            assert_eq!(
                counts,
                [
                    array(&original["design"]["parts"])?.len(),
                    array(&original["nativeDesign"]["parts"])?.len(),
                    array(&candidate["parts"])?.len()
                ]
            );
            faces.push(array(&candidate["nativeCandidate"]["faces"])?.len());
            assert_eq!(candidate["id"], self.id.to_uppercase());
        } else {
            self.access(&source)?;
        }
        assert_eq!(faces, self.spec.faces);
        if self.spec.scale != [1, 1] {
            assert_eq!(
                geometry[if matches!(self.id, "sh067" | "sh076") {
                    "originalScaleRatio"
                } else {
                    "sourceScaleRatio"
                }],
                json!(self.spec.scale)
            );
        }
        if let Some(sibling) = match self.id {
            "sh095" => Some("sh094"),
            "sh097" => Some("sh096"),
            "sh100" => Some("sh099"),
            _ => None,
        } {
            assert!(
                read(&self.assets.join("native-visual.bin"))?
                    != read(
                        &self
                            .assets
                            .with_file_name(sibling)
                            .join("native-visual.bin")
                    )?,
                "identical sibling mesh"
            );
        }
        Ok(())
    }

    fn access(&self, source: &Value) -> Result<()> {
        let catalogue = &source["catalogue"];
        let contract = fleet::model(&read(&self.assets.join("contract.toml"))?)?;
        let access = &contract["access"];
        let criteria = self.record("CRITERIA.json")?;
        let policy = &criteria["originalAccess"];
        assert_eq!(catalogue["playerFlyable"], false);
        assert_eq!(catalogue["normalPurchaseEligible"], false);
        let allowed = self.id != "sh081";
        assert_eq!(access["playerFlyable"], allowed);
        assert_eq!(
            access["purchasePolicy"],
            if allowed {
                "blueprintFabrication"
            } else {
                "never"
            }
        );
        let mut recorded = json!({"playerFlyable":false,"normalPurchaseEligible":false});
        if self.id >= "sh067" {
            assert_eq!(
                catalogue["purchasePolicy"],
                if allowed {
                    "pendingFabrication"
                } else {
                    "never"
                }
            );
            recorded["purchasePolicy"] = catalogue["purchasePolicy"].clone();
        }
        assert_eq!(policy["runtimeCatalogue"], recorded);
        assert_eq!(
            policy["r3DesignContract"],
            json!({"playerFlyable":allowed,"purchasePolicy":access["purchasePolicy"]})
        );
        Ok(())
    }

    fn receipts(&self) -> Result<()> {
        for (name, expected) in &self.spec.pins {
            assert_eq!(
                &fleet::sha(&read(&self.integration.join(name))?),
                expected,
                "{name}"
            );
        }
        let criteria = self.record("CRITERIA.json")?;
        let pins = criteria["replayPins"]
            .as_object()
            .ok_or("missing replay pins")?;
        assert!(!pins.is_empty());
        for (name, digest) in pins {
            assert_eq!(
                fleet::sha(&read(&root().join(name))?),
                string(digest)?,
                "{name}"
            );
        }
        for command in array(&criteria["byteReplay"]["commands"])? {
            if let Some((_, target)) = string(command)?.split_once(" | cmp - ") {
                assert!(pins.contains_key(target), "unbound {target}");
            }
        }
        let source = string(&criteria["source"])?;
        assert_eq!(
            root().join(source),
            self.assets.join("SOURCE-GEOMETRY.json")
        );
        let geometry = json_file(&root().join(source))?;
        assert_eq!(geometry["id"], self.id.to_uppercase());
        if let Some(pin) = pins.get(&format!(
            "assets/fleet/{}/GENERATED-COLLISION.json",
            self.id
        )) {
            assert_eq!(&geometry["pins"]["GENERATED-COLLISION.json"], pin);
        }
        if self.spec.parts.is_some() && self.id != "sh092" {
            assert!(!pins.contains_key("assets/fleet/sh092/GENERATED-COLLISION.json"));
        }
        if let Some(expected) = match self.id {
            "sh074" | "sh075" => Some(512),
            "sh078" => Some(128),
            _ => None,
        } {
            let members = read(&self.assets.join("collision-piece-membership.bin"))?;
            assert_eq!(members.len() % 2, 0);
            assert_eq!(
                members
                    .iter()
                    .skip(1)
                    .step_by(2)
                    .filter(|&&v| v != 255)
                    .count(),
                expected
            );
        }
        if let Some(expected) = match self.id {
            "sh098" => Some(368),
            "sh105" | "sh106" => Some(576),
            "sh130" => Some(384),
            "sh147" => Some(128),
            _ => None,
        } {
            assert_eq!(geometry["dualMembershipVertices"], expected);
        }
        let report = self.record("CONTACT-RESULT.json")?;
        let mut values = report["clearanceMillimetres"]
            .as_object()
            .ok_or("missing routes")?
            .values()
            .map(index)
            .collect::<Result<Vec<_>>>()?;
        values.sort_unstable();
        assert_eq!(values, self.spec.clearance);
        for (key, count) in &self.spec.counts {
            let field = &report[key];
            let actual = match field {
                Value::Array(v) => v.len(),
                Value::Object(m) => m.len(),
                _ => index(field)?,
            };
            assert_eq!(actual, *count, "{key}");
        }
        assert_eq!(
            self.record("SURFACE-FIT.json")?["fullUpperMillimetres"],
            self.spec.surface
        );
        if let Some(native) = &self.spec.native_difference {
            let name = if self.integration.join("LOD-DIFFERENCE.json").exists() {
                "LOD-DIFFERENCE.json"
            } else {
                "ORIGINAL-DIFFERENCE.json"
            };
            assert_eq!(&self.record(name)?["native"], native);
        }
        if let Some(ceilings) = &self.spec.ceilings {
            let locations = self.record("CANDIDATE-FIT-LOCALIZATION.json")?;
            for (key, limit) in ceilings {
                assert_eq!(
                    locations[key]["directedMaximumMillimetres"]["upperCeiling"],
                    *limit
                );
            }
        }
        Ok(())
    }
}

macro_rules! ship {
    ($id:ident,original) => {
        ship!(
            $id,
            original_archive_pins,
            presentation_keeps_both_meshes_and_untextured_faces,
            exact_contact_and_fit_receipts,
            studio_uses_exact_original_engineering_and_meshes,
            check_replays_all_generated_streams_without_writing
        );
    };
    ($id:ident,candidate) => {
        ship!(
            $id,
            studio_preserves_original_detail_and_candidate_triangles,
            candidate
        );
    };
    ($id:ident,remapped) => {
        ship!(
            $id,
            studio_remapping_preserves_original_detail_and_candidate_triangles,
            candidate
        );
    };
    ($id:ident,$studio:ident,candidate) => {
        ship!(
            $id,
            pinned_originals_and_distinct_candidate,
            visual_streams_preserve_both_original_meshes,
            exact_contacts_routes_and_frozen_replay_pins,
            $studio,
            check_replays_without_writing
        );
    };
    ($id:ident,$archive:ident,$visual:ident,$contact:ident,$studio:ident,$check:ident) => {
        mod $id {
            use super::*;
            #[test]
            fn $archive() -> Result<()> {
                Ship::new(stringify!($id)).originals()
            }
            #[test]
            fn $visual() -> Result<()> {
                Ship::new(stringify!($id)).visuals()
            }
            #[test]
            fn $contact() -> Result<()> {
                Ship::new(stringify!($id)).receipts()
            }
            #[test]
            fn $studio() -> Result<()> {
                Ship::new(stringify!($id)).studio()
            }
            #[cfg(feature = "fleet-replay")]
            #[test]
            fn $check() -> Result<()> {
                Ship::new(stringify!($id)).replay()
            }
        }
    };
}

include!("ships.rs");
