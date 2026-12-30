//! Generate and replay byte-offset edits. Repeated lines are never discarded.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, process::Command};

pub const DEFAULT_BASE: &str = "fcec61d182b66478846b92390ad17805b0dfc7e0";
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inverse {
    pub base: String,
    #[serde(deserialize_with = "unique")]
    pub files: BTreeMap<String, Record>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Record {
    #[serde(rename = "beforeSHA256")]
    pub before: String,
    #[serde(rename = "afterSHA256")]
    pub after: String,
    pub hunks: Vec<Hunk>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Hunk {
    pub offset: usize,
    pub before: String,
    pub after: String,
}

impl Record {
    pub fn restore(&self, data: &str) -> Result<String> {
        ensure!(
            !self.hunks.is_empty() && sha(data.as_bytes()) == self.after,
            "inverse postimage mismatch"
        );
        let mut result = String::new();
        let mut cursor = 0;
        for h in &self.hunks {
            result.push_str(
                data.get(cursor..h.offset)
                    .ok_or("unordered or invalid offset")?,
            );
            ensure!(
                h.before != h.after && data[h.offset..].starts_with(&h.after),
                "incorrect inverse span"
            );
            cursor = h.offset + h.after.len();
            result.push_str(&h.before);
        }
        result.push_str(&data[cursor..]);
        ensure!(
            sha(result.as_bytes()) == self.before,
            "inverse preimage mismatch"
        );
        Ok(result)
    }
}

// Match bytes.splitlines(keepends=True) including a lone CR and no final newline.
fn lines(text: &str) -> Vec<&str> {
    let mut start = 0;
    let mut lines = Vec::new();
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' || (b == b'\r' && text.as_bytes().get(i + 1) != Some(&b'\n')) {
            lines.push(&text[start..=i]);
            start = i + 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}
pub fn diff(before: &str, after: &str) -> Result<Record> {
    let a = lines(before);
    let b = lines(after);
    let mut positions = HashMap::<&str, Vec<usize>>::new();
    let mut offsets = vec![0];
    for (j, line) in b.iter().enumerate() {
        positions.entry(line).or_default().push(j);
        offsets.push(offsets[j] + line.len());
    }
    // Longest common run, then earliest old and new positions, recursively
    // on both sides. This preserves the historical SequenceMatcher tie break.
    let mut pending = vec![(0..a.len(), 0..b.len())];
    let mut hunks = Vec::new();
    while let Some((old, new)) = pending.pop() {
        let mut best = (0, 0, 0);
        let mut lengths = HashMap::new();
        for i in old.clone() {
            let mut next = HashMap::new();
            if let Some(js) = positions.get(a[i]) {
                for &j in &js[js.partition_point(|&j| j < new.start)..] {
                    if j >= new.end {
                        break;
                    }
                    let len = lengths.get(&j).copied().unwrap_or(0) + 1;
                    next.insert(j + 1, len);
                    if len > best.2 {
                        best = (i + 1 - len, j + 1 - len, len);
                    }
                }
            }
            lengths = next;
        }
        let (i, j, n) = best;
        if n == 0 {
            if !old.is_empty() || !new.is_empty() {
                hunks.push(Hunk {
                    offset: offsets[new.start],
                    before: a[old].concat(),
                    after: b[new].concat(),
                });
            }
        } else {
            pending.push((i + n..old.end, j + n..new.end));
            pending.push((old.start..i, new.start..j));
        }
    }
    let record = Record {
        before: sha(before.as_bytes()),
        after: sha(after.as_bytes()),
        hunks,
    };
    if before != after {
        ensure!(record.restore(after)? == before, "inverse round trip");
    }
    Ok(record)
}

pub fn generate(root: &Path, base: &str) -> Result<Inverse> {
    ensure!(hex(base, 40), "expected an exact lowercase commit SHA");
    let pins = registry::pins(root)?;
    generate_files(root, base, pins.keys(), |spec| {
        let output = Command::new("git")
            .args(["cat-file", "blob", "--", spec])
            .current_dir(root)
            .output()?;
        ensure!(
            output.status.success(),
            "cannot read {spec}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?)
    })
}

pub fn generate_files<'a>(
    root: &Path,
    base: &str,
    paths: impl Iterator<Item = &'a String>,
    mut blob: impl FnMut(&str) -> Result<String>,
) -> Result<Inverse> {
    let mut files = BTreeMap::new();
    for name in paths {
        let path = format!("{CORE}/{name}");
        let before = blob(&format!("{base}:{path}"))?;
        let after = fs::read_to_string(root.join(&path))?;
        if before != after {
            files.insert(name.clone(), diff(&before, &after)?);
        }
    }
    ensure!(!files.is_empty(), "no protected delta");
    Ok(Inverse {
        base: base.into(),
        files,
    })
}
