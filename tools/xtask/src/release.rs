//! Local package verification and guarded preview/stable publication.
use crate::{Result, array, fleet::sha, index, string};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    process::Command,
};
mod archives;
mod checks;
mod legacy;
mod mac;
mod notices;
mod publish;
#[cfg(test)]
mod tests;
mod windows;

const REPO: &str = "stephenlclarke/meridian";
const ZIPS: [&str; 2] = ["Meridian-macos-arm64.zip", "Meridian-windows-x64.zip"];
const INVENTORY: &str = "SOURCE-NOTICE-INVENTORY.json";
const LIMIT: usize = 10 * 1024 * 1024;
fn require(ok: bool, reason: &str) -> Result<()> {
    if !ok {
        return Err(reason.to_owned().into());
    }
    Ok(())
}
fn commit(s: &str) -> Result<&str> {
    require(
        s.len() == 40
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "expected full lower-case commit id",
    )?;
    Ok(s)
}
fn channel(s: &str) -> Result<&str> {
    require(matches!(s, "preview" | "stable"), "invalid release channel")?;
    Ok(s)
}
fn number(v: &Value) -> Result<usize> {
    let n = index(v)?;
    require(n > 0, "positive id required")?;
    Ok(n)
}
fn run_tool(tool: &str, args: &[&str]) -> Result<String> {
    require(
        matches!(
            tool,
            "gh" | "git"
                | "/usr/bin/codesign"
                | "/usr/bin/ditto"
                | "/usr/bin/lipo"
                | "/usr/bin/xcrun"
                | "/usr/sbin/spctl"
                | "/usr/bin/clang"
        ),
        "unsupported release command",
    )?;
    let output = Command::new(tool).args(args).output()?;
    require(
        output.status.success(),
        &format!("{tool} failed: {}", String::from_utf8_lossy(&output.stderr)),
    )?;
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
#[cfg(not(test))]
fn gh(args: &[&str]) -> Result<String> {
    run_tool("gh", args)
}
#[cfg(test)]
fn gh(args: &[&str]) -> Result<String> {
    tests::mock(args)
}
fn git(args: &[&str]) -> Result<String> {
    run_tool("git", args)
}
fn api(path: &str) -> Result<Value> {
    request(path, &[])
}
fn request(path: &str, fields: &[&str]) -> Result<Value> {
    let url = format!("repos/{REPO}/{path}");
    let mut args = vec!["api", &url];
    args.extend_from_slice(fields);
    Ok(serde_json::from_str(&gh(&args)?)?)
}
fn text(p: &Path) -> Result<&str> {
    p.to_str().ok_or_else(|| "non-UTF8 release path".into())
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    require(
        meta.is_file() && meta.len() <= limit as u64,
        "invalid or oversized release input",
    )?;
    let mut b = vec![];
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut b)?;
    require(b.len() <= limit, "release input grew during verification")?;
    Ok(b)
}
// Reject duplicate keys at every level, including in objects inside arrays.
fn parse(raw: &[u8]) -> Result<Value> {
    struct Strict(Value);
    impl<'de> serde::Deserialize<'de> for Strict {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            struct Visitor;
            impl<'de> serde::de::Visitor<'de> for Visitor {
                type Value = Strict;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("unambiguous JSON")
                }
                fn visit_unit<E>(self) -> std::result::Result<Strict, E> {
                    Ok(Strict(Value::Null))
                }
                fn visit_bool<E>(self, v: bool) -> std::result::Result<Strict, E> {
                    Ok(Strict(v.into()))
                }
                fn visit_str<E>(self, v: &str) -> std::result::Result<Strict, E> {
                    Ok(Strict(v.into()))
                }
                fn visit_u64<E>(self, v: u64) -> std::result::Result<Strict, E> {
                    Ok(Strict(v.into()))
                }
                fn visit_i64<E>(self, v: i64) -> std::result::Result<Strict, E> {
                    Ok(Strict(v.into()))
                }
                fn visit_f64<E>(self, v: f64) -> std::result::Result<Strict, E> {
                    Ok(Strict(v.into()))
                }
                fn visit_seq<S: serde::de::SeqAccess<'de>>(
                    self,
                    mut seq: S,
                ) -> std::result::Result<Strict, S::Error> {
                    let mut out = vec![];
                    while let Some(Strict(v)) = seq.next_element()? {
                        out.push(v)
                    }
                    Ok(Strict(Value::Array(out)))
                }
                fn visit_map<S: serde::de::MapAccess<'de>>(
                    self,
                    mut m: S,
                ) -> std::result::Result<Strict, S::Error> {
                    let mut out = serde_json::Map::new();
                    while let Some((key, Strict(v))) = m.next_entry::<String, Strict>()? {
                        if out.insert(key, v).is_some() {
                            return Err(serde::de::Error::custom("duplicate release key"));
                        }
                    }
                    Ok(Strict(Value::Object(out)))
                }
            }
            d.deserialize_any(Visitor)
        }
    }
    Ok(serde_json::from_slice::<Strict>(raw)?.0)
}
pub fn run(args: &[String]) -> Result<()> {
    match args {
        [cmd, sha] if cmd == "verify-main" => checks::main_ci(commit(sha)?),
        [cmd, sha, ch] if cmd == "find-reuse" => {
            if let Some((run, artifact)) = checks::provider(commit(sha)?, channel(ch)?)? {
                writeln!(
                    File::options()
                        .append(true)
                        .open(std::env::var("GITHUB_OUTPUT")?)?,
                    "run={run}\nartifact={artifact}"
                )?;
            }
            Ok(())
        }
        [cmd, path] if cmd == "audit-12" => legacy::audit(Path::new(path), false),
        [cmd, sha, dir, tag] if cmd == "audit" => {
            commit(sha)?;
            publish::version(tag, tag.contains("-preview."))?;
            publish::verify(Path::new(dir), sha, tag).map(|_| ())
        }
        _ => publish::run(args),
    }
}
