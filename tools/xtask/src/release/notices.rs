use super::{archives::*, *};
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
};
const REQUIRED: [(&str, &str); 4] = [
    (
        "crates/meridian-desktop/src/audio/source-provenance.json",
        "Original audio provenance/SOURCE-PROVENANCE.json",
    ),
    (
        "crates/meridian-desktop/src/audio/fixtures/manifest.json",
        "Original audio provenance/REFERENCE-WAVEFORMS.json",
    ),
    (
        "crates/meridian-missions/SOURCE.json",
        "Mission provenance/meridian-missions/SOURCE.json",
    ),
    (
        "crates/meridian-mission-content/SOURCE.json",
        "Mission provenance/meridian-mission-content/SOURCE.json",
    ),
];
pub fn location(path: &str, modern: bool) -> Option<String> {
    for &(src, dst) in &REQUIRED[..if modern { 4 } else { 2 }] {
        if src == path {
            return Some(dst.to_owned());
        }
    }
    let parts = path.split('/').collect::<Vec<_>>();
    Some(match parts.as_slice() {
        ["assets", "fleet", h, name]
            if *name == "LICENSE"
                || [".json", ".json.gz", ".toml", ".toml.gz"]
                    .iter()
                    .any(|s| name.ends_with(s)) =>
        {
            format!("Fleet provenance/{}/{name}", h.to_uppercase())
        }
        ["assets", "legacy", "Elite-L337-MIT.txt"] => "Elite-L337-MIT.txt".into(),
        ["assets", "legacy", f] if f.ends_with(".json") => format!("Asset provenance/{f}"),
        ["LICENSE"] => "LICENSE".into(),
        ["docs", "LEGACY-REUSE.md"] => "LEGACY-REUSE.md".into(),
        [
            "integration",
            "unwritten-route",
            f @ ("LICENSE" | "SOURCE.json"),
        ] => format!("Original Unwritten Route provenance/{f}"),
        [
            "crates",
            "meridian-missions" | "meridian-mission-content",
            "notices",
            ..,
            leaf,
        ] if modern => format!(
            "Dependency provenance/{}-{leaf}",
            &sha(path.as_bytes())[..16]
        ),
        _ => return None,
    })
}
pub struct Pins {
    pub source: String,
    pub tree: String,
    pub files: BTreeMap<String, Value>,
    hulls: BTreeSet<String>,
    extra: BTreeMap<String, String>,
}
impl Pins {
    pub fn load(source: &str, modern: bool) -> Result<Self> {
        commit(source)?;
        let tree = git(&["rev-parse", &format!("{source}^{{tree}}")])?;
        commit(&tree)?;
        let output = Command::new("git")
            .args(["ls-tree", "-r", "-z", source])
            .output()?;
        require(output.status.success(), "Git tree missing")?;
        let mut files = BTreeMap::new();
        let mut hulls = BTreeSet::new();
        let mut extra = BTreeMap::new();
        for line in std::str::from_utf8(&output.stdout)?.split_terminator('\0') {
            let (header, path) = line.split_once('\t').ok_or("tree record")?;
            let Some(dest) = location(path, modern) else {
                if let Some(blob) = header.strip_prefix("100644 blob ") {
                    extra.insert(path.to_owned(), blob.to_owned());
                }
                continue;
            };
            let blob = commit(
                header
                    .strip_prefix("100644 blob ")
                    .ok_or("invalid Git notice mode")?,
            )?;
            if let Some(v) = dest.strip_prefix("Fleet provenance/") {
                hulls.insert(v.split_once('/').ok_or("fleet path")?.0.to_owned());
            }
            require(
                files
                    .insert(
                        dest,
                        json!({"sourcePath":path,"commit":source,"blob":blob,"mode":420}),
                    )
                    .is_none(),
                "duplicate source notice",
            )?;
        }
        require(
            !files.is_empty()
                && hulls
                    .iter()
                    .all(|h| files.contains_key(&format!("Fleet provenance/{h}/LICENSE"))),
            "missing fleet licence",
        )?;
        for &(_, dst) in &REQUIRED[..if modern { 4 } else { 2 }] {
            require(files.contains_key(dst), &format!("missing {dst}"))?
        }
        let mut proc = Command::new("git")
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut input = proc.stdin.take().ok_or("no batch input")?;
        let mut output = BufReader::new(proc.stdout.take().ok_or("no batch output")?);
        for pin in files.values_mut() {
            let hash = string(&pin["blob"])?;
            writeln!(input, "{hash}")?;
            let mut line = String::new();
            output.read_line(&mut line)?;
            let n = line
                .trim()
                .strip_prefix(&format!("{hash} blob "))
                .ok_or("source notice unavailable")?
                .parse::<usize>()?;
            require(n <= 512 << 20, "excessive notice size")?;
            let mut data = vec![0; n + 1];
            output.read_exact(&mut data)?;
            require(data[n] == b'\n', "missing blob terminator")?;
            pin["bytes"] = n.into();
            pin["sha256"] = sha(&data[..n]).into();
        }
        drop(input);
        require(proc.wait()?.success(), "failed Git notice lookup")?;
        Ok(Self {
            source: source.into(),
            tree,
            files,
            hulls,
            extra,
        })
    }
    pub fn verify(&self, m: &Members, root: &str, prefixes: &[&str], mode: bool) -> Result<()> {
        let v = inventory(m, &format!("{root}{INVENTORY}"))?;
        require(
            v["status"] == "EXACT_SOURCE_INVENTORY"
                && v["sourceTrees"] == json!({(self.source.as_str()):self.tree})
                && v["noticeCount"] == self.files.len()
                && v["files"] == json!(self.files)
                && v["fleetHulls"] == json!(self.hulls)
                && v["fleetHullCount"] == self.hulls.len(),
            "source notice manifest differs from Git",
        )?;
        for (path, pin) in &self.files {
            for prefix in prefixes {
                let name = format!("{root}{prefix}{path}");
                let bytes = file(m, &name)?;
                require(
                    pin["sha256"] == sha(bytes)
                        && pin["bytes"] == bytes.len()
                        && (!mode || m[&name].mode & 0o7777 == 420),
                    &format!("invalid notice {path}"),
                )?;
            }
        }
        Ok(())
    }
    fn required(&self) -> Result<BTreeSet<&str>> {
        let mut set = BTreeSet::from(["Cargo.lock"]);
        let mut primary = BTreeMap::<_, Vec<_>>::new();
        let mut fallback = BTreeMap::<_, Vec<_>>::new();
        for (name, pin) in &self.files {
            let path = string(&pin["sourcePath"])?;
            if let Some(h) = name.strip_prefix("Fleet provenance/") {
                let (id, base) = h.split_once('/').ok_or("fleet path")?;
                match base {
                    "LICENSE" => {
                        set.insert(path);
                    }
                    "resource.toml" | "resource.toml.gz" => {
                        fallback.entry(id).or_default().push(path)
                    }
                    "MANIFEST.json"
                    | "SOURCE.json"
                    | "SOURCE-GEOMETRY.json"
                    | "TEXTURE-SOURCE.json" => primary.entry(id).or_default().push(path),
                    _ if base.ends_with("-PROVENANCE.json") => {
                        primary.entry(id).or_default().push(path)
                    }
                    _ => {}
                }
            } else {
                set.insert(path);
            }
        }
        for h in &self.hulls {
            set.extend(
                primary
                    .get(h.as_str())
                    .or_else(|| fallback.get(h.as_str()))
                    .ok_or("missing provenance")?,
            );
        }
        Ok(set)
    }
    pub fn mac(&self, m: &Members, app: &str) -> Result<()> {
        let root = format!("{app}/Contents/Resources/");
        let inv = inventory(m, &format!("{root}{INVENTORY}"))?;
        require(
            inv["source"] == self.source && inv["tree"] == self.tree,
            "signed inventory has wrong source",
        )?;
        let pins = self
            .files
            .values()
            .map(|p| Ok((string(&p["sourcePath"])?, p)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mut required = self.required()?;
        let mut seen = BTreeSet::new();
        for row in array(&inv["files"])? {
            let source = string(&row["source"])?;
            safe(source)?;
            let path = format!("{root}Notices/{source}");
            let bytes = file(m, &path)?;
            let hash = sha(bytes);
            let relative = path
                .strip_prefix(
                    app.rsplit_once('/')
                        .map_or("", |(parent, _)| &app[..parent.len() + 1]),
                )
                .ok_or("invalid app root")?;
            require(
                seen.insert(source)
                    && row["path"] == relative
                    && row["bytes"] == bytes.len()
                    && row["sha256"] == hash,
                "invalid signed notice",
            )?;
            if let Some(pin) = pins.get(source) {
                require(
                    pin["sha256"] == hash && pin["bytes"] == bytes.len(),
                    "different notice bytes",
                )?;
            } else {
                let id = self.extra.get(source).ok_or("notice absent from git")?;
                let blob = Command::new("git")
                    .args(["cat-file", "blob", id])
                    .output()?;
                require(
                    blob.status.success() && blob.stdout == bytes,
                    "additional signed notice differs from Git",
                )?;
            }
            required.remove(source);
        }
        require(
            required.is_empty(),
            &format!(
                "incomplete signed notice inventory, missing {} including {:?}",
                required.len(),
                required.first()
            ),
        )
    }
}
