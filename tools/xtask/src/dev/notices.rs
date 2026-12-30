//! Dev builds include staged and unstaged notices. A staged deletion must
//! never silently remove a required notice from the committed inventory.
use super::*;
use crate::{array, fleet, string};
use std::collections::BTreeMap;

pub(super) const MANDATORY: [&str; 5] = [
    "Cargo.lock",
    "crates/meridian-desktop/src/audio/source-provenance.json",
    "crates/meridian-desktop/src/audio/fixtures/manifest.json",
    "crates/meridian-mission-content/SOURCE.json",
    "crates/meridian-missions/SOURCE.json",
];

fn read(root: &Path, name: &Path) -> Result<Vec<u8>> {
    let p = root.join(name);
    if !p.is_file() || p.canonicalize()? != p || !p.starts_with(root) {
        return Err(format!("missing or unsafe Dev source notice: {}", name.display()).into());
    }
    Ok(fs::read(p)?)
}

fn declared(root: &Path, required: &mut BTreeSet<PathBuf>) -> Result<()> {
    for dir in [
        "crates/meridian-missions",
        "crates/meridian-mission-content",
    ] {
        let prefix = Path::new(dir).join("notices");
        let manifest = prefix.join("DEPENDENCIES.json");
        if !root.join(&manifest).try_exists()? {
            continue;
        }
        let data: serde_json::Value = serde_json::from_slice(&read(root, &manifest)?)?;
        required.insert(manifest);
        for dep in array(&data["dependencies"])? {
            for item in array(&dep["notices"])? {
                let file = Path::new(string(&item["file"])?);
                let name = Path::new(dir).join(file);
                if file.is_absolute()
                    || !name.starts_with(&prefix)
                    || file
                        .components()
                        .any(|c| c == std::path::Component::ParentDir)
                    || fleet::sha(&read(root, &name)?) != string(&item["sha256"])?
                {
                    return Err(format!(
                        "dependency notice differs from inventory: {}",
                        name.display()
                    )
                    .into());
                }
                required.insert(name);
            }
        }
    }
    Ok(())
}

fn required(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut tracked = git(root, &["ls-files", "-z", "--cached"])?;
    tracked.extend(git(root, &["ls-tree", "-rz", "--name-only", "HEAD"])?);
    tracked.extend(git(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            "assets/fleet",
        ],
    )?);
    let mut required = BTreeSet::from(MANDATORY.map(PathBuf::from));
    let mut fleet = BTreeMap::<&str, BTreeSet<&str>>::new();
    for path in &tracked {
        let Some(s) = path.to_str() else { continue };
        let parts = s.split('/').collect::<Vec<_>>();
        match parts.as_slice() {
            ["assets", "fleet", id, name]
                if *name == "LICENSE"
                    || [".json", ".toml", ".json.gz", ".toml.gz"]
                        .iter()
                        .any(|ext| name.ends_with(ext)) =>
            {
                fleet.entry(id).or_default().insert(name);
            }
            ["assets", "legacy", name]
                if *name == "Elite-L337-MIT.txt" || name.ends_with(".json") =>
            {
                required.insert(path.clone());
            }
            _ if matches!(
                s,
                "LICENSE"
                    | "docs/LEGACY-REUSE.md"
                    | "integration/unwritten-route/LICENSE"
                    | "integration/unwritten-route/SOURCE.json"
            ) || s.starts_with("crates/") && s.contains("/notices/") =>
            {
                required.insert(path.clone());
            }
            _ => (),
        }
    }
    for (id, names) in fleet {
        let dir = Path::new("assets/fleet").join(id);
        if !names.contains("LICENSE") {
            return Err(format!("{id} lacks a licence").into());
        }
        required.insert(dir.join("LICENSE"));
        let mut files: Vec<_> = names
            .iter()
            .copied()
            .filter(|n| {
                matches!(
                    *n,
                    "MANIFEST.json"
                        | "SOURCE.json"
                        | "SOURCE-GEOMETRY.json"
                        | "TEXTURE-SOURCE.json"
                ) || n.ends_with("-PROVENANCE.json")
            })
            .collect();
        if files.is_empty() {
            files.extend(
                ["resource.toml", "resource.toml.gz"]
                    .into_iter()
                    .filter(|n| names.contains(n)),
            );
        }
        if files.is_empty() {
            return Err(format!("{id} lacks provenance").into());
        }
        required.extend(files.into_iter().map(|n| dir.join(n)));
    }
    declared(root, &mut required)?;
    Ok(required)
}

pub(super) fn stage(root: &Path, dest: &Path) -> Result<()> {
    let files = required(root)?
        .into_iter()
        .map(|name| Ok((read(root, &name)?, name)))
        .collect::<Result<Vec<_>>>()?;
    if dest.try_exists()? {
        return Err("notice destination already exists".into());
    }
    for (data, name) in files {
        let path = dest.join(name);
        fs::create_dir_all(path.parent().ok_or("invalid notice")?)?;
        fs::write(path, data)?;
    }
    Ok(())
}
