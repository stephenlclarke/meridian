//! Undo the historical geometry edits in reverse integration order. Each
//! intermediate file must match the original fixture before another edit runs.
mod archive;
mod audit;
use crate::{Result, root};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::Path,
};

const CHAIN: &[&str] = &[
    "exact-leaf",
    "vertex-dispatch",
    "vertex-distances",
    "section-control",
    "separated-sections",
    "cell-index",
    "convex-sections",
    "source-work",
    "strict-interior",
    "spatial-index",
    "parity-index",
    "proved-visits",
    "incremental-run",
    "live-runs",
    "live-overlap",
];
const TESTS: &str = "exact-leaf-tests";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    after_start: usize,
    after_end: usize,
    before: String,
    after: String,
}

fn invert(text: &str, edits: &[Edit]) -> Result<String> {
    let mut lines: Vec<_> = text.split_inclusive('\n').collect();
    for edit in edits.iter().rev() {
        let range = edit.after_start..edit.after_end;
        if lines
            .get(range.clone())
            .ok_or("geometry edit outside file")?
            .concat()
            != edit.after
        {
            return Err(format!(
                "geometry edit at line {} no longer matches",
                edit.after_start
            )
            .into());
        }
        lines.splice(range, edit.before.split_inclusive('\n'));
    }
    Ok(lines.concat())
}

fn replace_once(source: &mut String, old: &str, new: &str) -> Result<()> {
    if source.matches(old).count() != 1 {
        return Err(format!("expected one occurrence of {old:?}").into());
    }
    *source = source.replacen(old, new, 1);
    Ok(())
}

fn restore_dispatch(source: &mut String) -> Result<()> {
    for method in ["collection_candidates", "collection_with_support"] {
        let signature = format!("    fn {method}(");
        let gated = format!("    #[cfg(test)]\n{signature}");
        if source.contains(&gated) {
            return Err("test gate already present".into());
        }
        replace_once(source, &signature, &gated)?;
    }
    Ok(())
}

fn restore_section(source: &mut String) -> Result<()> {
    replace_once(
        source,
        "#[cfg(test)]\nuse crate::exact::{add, scale};\n",
        "",
    )?;
    replace_once(
        source,
        "use crate::exact::{axis, checked, cross, dot, orient, point, project, sub};",
        "use crate::exact::{add, axis, checked, cross, dot, orient, point, project, scale, sub};",
    )?;
    replace_once(
        source,
        "    #[cfg(test)]\n    pub(crate) fn section(",
        "    pub(crate) fn section(",
    )
}

fn edits_dir(stage: &str) -> &str {
    if stage == TESTS {
        "exact-leaf-test-correction"
    } else {
        stage
    }
}

fn fixture_dir(stage: &str) -> &str {
    match stage {
        TESTS => "exact-leaf-test",
        "vertex-distances" => "vertex-distance",
        "separated-sections" => "separated-section",
        "convex-sections" => "convex-section",
        _ => stage,
    }
}

fn edit_file(base: &Path, stage: &str) -> Result<Vec<u8>> {
    Ok(fs::read(
        base.join("integration")
            .join(edits_dir(stage))
            .join("INVERSE-EDITS.json"),
    )?)
}

fn restore(base: &Path, stage: &str, name: &str, mut text: String) -> Result<String> {
    if name.is_empty() || name.contains(['/', '\\']) || matches!(name, "." | "..") {
        return Err("expected a geometry file name".into());
    }
    let stages = if stage == TESTS {
        if name != "exact_leaf_tests.rs" {
            return Err("wrong leaf test source".into());
        }
        &[TESTS][..]
    } else {
        let end = CHAIN
            .iter()
            .position(|s| *s == stage)
            .ok_or("unknown geometry revision")?;
        &CHAIN[..=end]
    };
    for &step in stages {
        match step {
            "vertex-dispatch" if name == "sections.rs" => restore_dispatch(&mut text)?,
            "section-control" if name == "source.rs" => restore_section(&mut text)?,
            "vertex-dispatch" | "section-control" => continue,
            TESTS => {
                text = invert(
                    &text,
                    &serde_json::from_slice::<Vec<Edit>>(&edit_file(base, step)?)?,
                )?
            }
            _ => {
                let files: BTreeMap<String, Vec<Edit>> =
                    serde_json::from_slice(&edit_file(base, step)?)?;
                let Some(edits) = files.get(name) else {
                    continue;
                };
                text = invert(&text, edits)?;
            }
        }
        let reference = base
            .join("fixtures")
            .join(format!("{}-reference/before-{name}", fixture_dir(step)));
        if text != fs::read_to_string(&reference)?.replace("\r\n", "\n") {
            return Err(format!("historical source differs at {}", reference.display()).into());
        }
    }
    Ok(text)
}

pub fn run(args: &[String]) -> Result<()> {
    match args {
        [flag] if flag == "--verify-history" => return audit::run(&root()),
        [flag] if flag == "--fetch-history" => return archive::Repository(&root()).history(),
        _ => (),
    }
    let [stage, name] = args else {
        return Err("geometry-restore STAGE NAME | --verify-history | --fetch-history".into());
    };
    let mut source = String::new();
    io::stdin().read_to_string(&mut source)?;
    let restored = restore(
        &root().join("crates/meridian-geometry"),
        stage,
        name,
        source,
    )?;
    io::stdout().write_all(restored.as_bytes())?;
    Ok(())
}

// Historical evidence is read as bytes and never executed or installed.
pub(crate) fn historical_asset(path: &str) -> Result<Vec<u8>> {
    archive::Repository(&root()).query(
        &[
            "cat-file",
            "blob",
            "--",
            &format!("{}:{path}", archive::EVIDENCE),
        ],
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_keep_line_endings_and_refuse_unexpected_after_text() -> Result<()> {
        let mut edit = Edit {
            after_start: 1,
            after_end: 2,
            before: "prior\n".into(),
            after: "after".into(),
        };
        assert_eq!(
            invert("one\nafter", std::slice::from_ref(&edit))?,
            "one\nprior\n"
        );
        assert!(invert("one\nafter\n", std::slice::from_ref(&edit)).is_err());
        edit.after_end = 99;
        assert!(invert("one\nafter", &[edit]).is_err());
        Ok(())
    }

    #[test]
    fn gates_must_be_unique_and_in_the_correct_state() {
        let mut text = "    fn collection_candidates(\n    fn collection_with_support(".to_owned();
        assert!(restore_dispatch(&mut text).is_ok());
        assert!(restore_dispatch(&mut text).is_err());
        assert!(restore_section(&mut String::new()).is_err());
        assert!(replace_once(&mut text, "fn ", "").is_err());
        assert!(restore(Path::new("."), "unknown", "test.rs", text).is_err());
    }

    // Run only after the history preflight. This test reads immutable Git
    // objects, never the current geometry implementation or a network URL.
    #[cfg(feature = "fleet-replay")]
    #[test]
    fn all_source_edits_invert_to_their_original_bytes() -> Result<()> {
        use std::process::Command;
        const SOURCE: &str = "a92cbd4ff2726db421f6774e4737fed8aab60f0d:crates/meridian-geometry";
        let base = root().join("crates/meridian-geometry");
        let git = |arg: &str, object: &str| -> Result<String> {
            let out = Command::new("git")
                .current_dir(root())
                .args([arg, object])
                .output()?;
            if !out.status.success() {
                return Err(format!("missing historical geometry {object}").into());
            }
            Ok(String::from_utf8(out.stdout)?)
        };
        assert_eq!(
            git("rev-parse", SOURCE)?.trim(),
            "f1d806ed23fc4061086be3f1609942c0f4892de6"
        );
        let mut count = 0;
        let mut inputs = BTreeMap::new();
        for &stage in CHAIN.iter().chain([&TESTS]) {
            let names = match stage {
                TESTS => vec!["exact_leaf_tests.rs".to_owned()],
                "vertex-dispatch" => vec!["sections.rs".to_owned()],
                "section-control" => vec!["source.rs".to_owned()],
                _ => serde_json::from_slice::<BTreeMap<String, Vec<Edit>>>(&edit_file(
                    &base, stage,
                )?)?
                .into_keys()
                .collect(),
            };
            for name in names {
                if !inputs.contains_key(&name) {
                    inputs.insert(name.clone(), git("show", &format!("{SOURCE}/src/{name}"))?);
                }
                let source = &inputs[&name];
                let before = restore(&base, stage, &name, source.clone())?;
                assert_ne!(&before, source);
                assert!(restore(&base, stage, &name, format!("{source}// changed")).is_err());
                count += 1;
            }
        }
        assert_eq!(count, 36);
        Ok(())
    }
}
