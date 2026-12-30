//! Feature-owned entries form a partial order of exact source inverses.
use super::*;
use serde::Deserialize;
use std::collections::BTreeSet;

pub const ENTRY: &str = "PROTECTED-CORE-ENTRY.json";
pub const FROZEN: &str = "integration/sh001-mule/FROZEN-PROTECTED-CORE-ENTRIES.json";
pub const FROZEN_SHA: &str = "5261ff703823d06bce2cd27b1cfe12f7f0e1224bd7454bd25fdd98d098031823";
pub type Pins = BTreeMap<String, String>;
pub fn pins(root: &Path) -> Result<Pins> {
    let bytes = read(root, "integration/sh001-mule/PROTECTED-CORE.json")?;
    ensure!(
        sha(&bytes) == "8a2929218820a8e15536aa554c0f8df56a23981944be85ec1b1947778fd48133",
        "protected core index"
    );
    let pin: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        pin["base"] == "792f4485372ae37d0c1d583ae11229e85932ce2f",
        "protected base"
    );
    Ok(serde_json::from_value(pin["sha256"].clone())?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frozen {
    schema: u32,
    #[serde(deserialize_with = "unique")]
    entries: Pins,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec<T> {
    schema: u32,
    id: String,
    undo_before: Vec<String>,
    undo_after: Vec<String>,
    #[serde(flatten)]
    change: T,
}
// Keep the two wire formats strict, including duplicate key rejection.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "lowercase")]
enum Change {
    Declaration {
        module: String,
        before: String,
        after: String,
    },
    Inverse {
        manifest: String,
        sha256: String,
        base: String,
        label: String,
    },
}

pub struct Entry {
    pub name: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub files: BTreeMap<String, inverse::Record>,
    pub declaration: Option<Declaration>,
}
pub struct Declaration {
    pub line: String,
    pub span: String,
    pub prefix: usize,
}
impl Declaration {
    pub fn new(module: &str, before: &str, after: &str) -> Result<Self> {
        let line = format!("pub mod {module};\n");
        ensure!(
            !format!("{before}{after}").contains(&line),
            "declaration contains target"
        );
        Ok(Self {
            span: format!("{before}{line}{after}"),
            line,
            prefix: before.len(),
        })
    }
    pub fn undo(&self, data: &mut String) -> Result<()> {
        let i = once(data, &self.span)?;
        ensure!(
            once(data, &self.line)? == i + self.prefix
                && (i == 0 || data.as_bytes()[i - 1] == b'\n'),
            "misplaced {}",
            self.line
        );
        data.replace_range(i + self.prefix..i + self.prefix + self.line.len(), "");
        Ok(())
    }
    fn commutes(&self, other: &Self) -> bool {
        if self.span.contains(&other.line) || other.span.contains(&self.line) {
            return false;
        }
        let a: Vec<_> = self.span.split_inclusive('\n').collect();
        let b: Vec<_> = other.span.split_inclusive('\n').collect();
        let shared: BTreeSet<_> = a.iter().filter(|v| b.contains(v)).collect();
        shared.is_empty()
            || (shared.len() == 1
                && a.len() == 3
                && b.len() == 3
                && (a[0] == b[2] || a[2] == b[0])
                && a[0] != b[0]
                && a[2] != b[2])
    }
}
fn once(data: &str, part: &str) -> Result<usize> {
    let mut matches = data.match_indices(part);
    let (i, _) = matches.next().ok_or("missing source span")?;
    ensure!(matches.next().is_none(), "duplicate source span");
    Ok(i)
}
fn owner(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name.split('-').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
impl Entry {
    pub fn parse(root: &Path, pins: &Pins, name: &str, bytes: &[u8], frozen: bool) -> Result<Self> {
        let spec: Spec<Change> = serde_json::from_slice(bytes)?;
        ensure!(
            owner(name) && spec.schema == 1 && spec.id == name,
            "invalid protected entry {name}"
        );
        let mut seen = BTreeSet::new();
        for dep in spec.undo_before.iter().chain(&spec.undo_after) {
            ensure!(
                owner(dep) && dep != name && seen.insert(dep),
                "invalid dependency {dep} for {name}"
            );
        }
        let mut entry = Self {
            name: name.into(),
            before: spec.undo_before,
            after: spec.undo_after,
            files: BTreeMap::new(),
            declaration: None,
        };
        match spec.change {
            Change::Declaration {
                module,
                before,
                after,
            } => {
                ensure!(
                    module
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_lowercase)
                        && module
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                    "invalid module {module}"
                );
                ensure!(
                    before.ends_with('\n')
                        && (after.ends_with('\n') || frozen && after.is_empty())
                        && !before.contains('\r')
                        && !after.contains('\r'),
                    "invalid context {name}"
                );
                if !frozen {
                    let names = [format!("{module}.rs"), format!("{module}/mod.rs")];
                    let mut present = names.iter().filter(|p| root.join(CORE).join(p).is_file());
                    let file = present.next().ok_or("missing module")?;
                    ensure!(
                        present.next().is_none() && !pins.contains_key(file),
                        "ambiguous or protected module {module}"
                    );
                    checked(root, Path::new(CORE).join(file).as_path(), false)?;
                }
                entry.declaration = Some(Declaration::new(&module, &before, &after)?);
            }
            Change::Inverse {
                manifest,
                sha256,
                base,
                label,
            } => {
                ensure!(
                    frozen || manifest == format!("integration/{name}/PROTECTED-CORE-INVERSE.json"),
                    "inverse must be owned by {name}"
                );
                ensure!(
                    hex(&sha256, 64) && hex(&base, 40) && !label.is_empty(),
                    "invalid binding {name}"
                );
                let raw = read(root, &manifest)?;
                ensure!(sha(&raw) == sha256, "{label} inverse manifest");
                let inv: inverse::Inverse = serde_json::from_slice(&raw)?;
                ensure!(inv.base == base, "{label} inverse base");
                ensure!(
                    !inv.files.is_empty() && inv.files.keys().all(|p| pins.contains_key(p)),
                    "{label} inverse paths"
                );
                entry.files = inv.files;
            }
        }
        Ok(entry)
    }
    pub fn undo(&self, path: &str, data: &mut String) -> Result<()> {
        if path == "lib.rs"
            && let Some(d) = &self.declaration
        {
            d.undo(data)?;
        }
        if let Some(r) = self.files.get(path) {
            *data = r.restore(data)?;
        }
        Ok(())
    }
    fn independent(&self, other: &Self) -> bool {
        match (&self.declaration, &other.declaration) {
            (Some(a), Some(b)) => a.commutes(b),
            (Some(_), None) => !other.files.contains_key("lib.rs"),
            (None, Some(_)) => !self.files.contains_key("lib.rs"),
            (None, None) => !self.files.keys().any(|p| other.files.contains_key(p)),
        }
    }
}

pub fn discover(root: &Path, pins: &Pins, expected: &str) -> Result<Vec<Entry>> {
    let bytes = read(root, FROZEN)?;
    ensure!(sha(&bytes) == expected, "frozen protected entry index");
    let mut frozen: Frozen = serde_json::from_slice(&bytes)?;
    ensure!(frozen.schema == 1, "invalid frozen schema");
    let mut entries = Vec::new();
    let mut lines = BTreeSet::new();
    for item in fs::read_dir(root.join("integration"))? {
        let item = item?;
        let path = item.path().join(ENTRY);
        if !path.try_exists()? && !path.is_symlink() {
            continue;
        }
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| "invalid owner")?;
        let raw = read(root, &format!("integration/{name}/{ENTRY}"))?;
        let pin = frozen.entries.remove(&name);
        if let Some(p) = &pin {
            ensure!(&sha(&raw) == p, "{name}: frozen protected entry");
        }
        let entry = Entry::parse(root, pins, &name, &raw, pin.is_some())?;
        if let Some(d) = &entry.declaration {
            ensure!(
                lines.insert(d.line.clone()),
                "duplicate protected declaration {name}"
            );
        }
        entries.push(entry);
    }
    ensure!(
        frozen.entries.is_empty(),
        "missing frozen protected entries {:?}",
        frozen.entries.keys()
    );
    order(entries)
}

pub fn order(entries: Vec<Entry>) -> Result<Vec<Entry>> {
    let mut deps: BTreeMap<String, BTreeSet<String>> = entries
        .iter()
        .map(|e| (e.name.clone(), BTreeSet::new()))
        .collect();
    for e in &entries {
        for name in &e.before {
            deps.get_mut(name)
                .ok_or("missing undo dependency")?
                .insert(e.name.clone());
        }
        for name in &e.after {
            ensure!(deps.contains_key(name), "missing undo dependency {name}");
            deps.get_mut(&e.name)
                .ok_or("unknown owner")?
                .insert(name.clone());
        }
    }
    let mut entries: BTreeMap<_, _> = entries.into_iter().map(|e| (e.name.clone(), e)).collect();
    let mut ancestors = BTreeMap::<String, BTreeSet<String>>::new();
    let mut ordered = Vec::<Entry>::new();
    while !entries.is_empty() {
        let name = entries
            .keys()
            .find(|k| deps[*k].iter().all(|d| ancestors.contains_key(d)))
            .ok_or("cyclic protected undo dependencies")?
            .clone();
        let entry = entries.remove(&name).ok_or("missing owner")?;
        let mut prior = deps[&name].clone();
        for dep in &deps[&name] {
            prior.extend(ancestors[dep].iter().cloned());
        }
        for earlier in &ordered {
            ensure!(
                prior.contains(&earlier.name) || entry.independent(earlier),
                "ambiguous protected undo order: {}, {name}",
                earlier.name
            );
        }
        ancestors.insert(name, prior);
        ordered.push(entry);
    }
    Ok(ordered)
}

// Rules are ordered source literals. A third field pins the entire removed
// region between the two unique anchors, excluding the second anchor.
pub struct Plan {
    pub pins: Pins,
    pub entries: Vec<Entry>,
    history: BTreeMap<String, Vec<Vec<String>>>,
}
impl Plan {
    pub fn load(root: &Path) -> Result<Self> {
        let pins = pins(root)?;
        let entries = discover(root, &pins, FROZEN_SHA)?;
        let history: BTreeMap<String, Vec<Vec<String>>> =
            serde_json::from_str(include_str!("history.json"))?;
        ensure!(
            pins.len() == 115 && history.keys().all(|k| pins.contains_key(k)),
            "protected inventory"
        );
        Ok(Self {
            pins,
            entries,
            history,
        })
    }
    pub fn historical(&self, name: &str, data: &mut String) -> Result<()> {
        if let Some(rules) = self.history.get(name) {
            for rule in rules {
                match rule.as_slice() {
                    [from, to] => {
                        let i = once(data, from)?;
                        data.replace_range(i..i + from.len(), to);
                    }
                    [first, last, digest] => {
                        let i = once(data, first)?;
                        let j = once(data, last)?;
                        ensure!(
                            i + first.len() <= j && sha(&data.as_bytes()[i..j]) == *digest,
                            "historical region {name}"
                        );
                        data.replace_range(i..j, "");
                    }
                    _ => return Err("invalid history rule".into()),
                }
            }
        }
        Ok(())
    }
    pub fn restore(&self, name: &str, source: &str) -> Result<String> {
        let mut data = source.to_owned();
        for entry in &self.entries {
            entry
                .undo(name, &mut data)
                .map_err(|e| format!("{} {name}: {e}", entry.name))?;
        }
        self.historical(name, &mut data)
            .map_err(|e| format!("{name}: {e}"))?;
        ensure!(
            self.pins.get(name) == Some(&sha(data.as_bytes())),
            "changed protected blob {name}"
        );
        Ok(data)
    }
}
