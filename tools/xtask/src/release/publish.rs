use super::*;
use regex::Regex;
type Assets = BTreeMap<String, String>;
pub fn version(tag: &str, preview: bool) -> Result<[u64; 4]> {
    let re = if preview {
        r"^v([0-9]+)\.([0-9]+)\.([0-9]+)-preview\.([1-9][0-9]*)$"
    } else {
        r"^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$"
    };
    let caps = Regex::new(re)?
        .captures(tag)
        .ok_or("invalid release version")?;
    let mut v = [0; 4];
    for (i, field) in caps.iter().skip(1).enumerate() {
        v[i] = field.ok_or("version field missing")?.as_str().parse()?
    }
    Ok(v)
}
pub(super) fn bump(previous: Option<&str>, messages: &str, initial: &str) -> Result<String> {
    let Some(tag) = previous else {
        let [a, b, c, _] = version(&format!("v{initial}"), false)?;
        return Ok(format!("v{a}.{b}.{c}-preview.1"));
    };
    let mut v = version(tag, true)?;
    let header = Regex::new(r"^([a-z]+)(?:\([^\n)]+\))?(!)?: ")?;
    let breaking = Regex::new("(?m)^BREAKING[ -]CHANGE: ")?;
    let mut pos = 3;
    for msg in messages.split('\0').map(str::trim) {
        let caps = header.captures(msg);
        if breaking.is_match(msg) || caps.as_ref().is_some_and(|m| m.get(2).is_some()) {
            pos = 0;
            break;
        }
        if let Some(m) = caps {
            pos = pos.min(match &m[1] {
                "feat" => 1,
                "fix" | "perf" => 2,
                _ => 3,
            })
        }
    }
    v[pos] = v[pos].checked_add(1).ok_or("version overflow")?;
    for (i, value) in v.iter_mut().enumerate().skip(pos + 1) {
        *value = u64::from(i == 3)
    }
    let [a, b, c, n] = v;
    Ok(format!("v{a}.{b}.{c}-preview.{n}"))
}
fn releases() -> Result<Vec<Value>> {
    let pages: Vec<Vec<Value>> = serde_json::from_str(&gh(&[
        "api",
        "--paginate",
        "--slurp",
        &format!("repos/{REPO}/releases?per_page=100"),
    ])?)?;
    Ok(pages.into_iter().flatten().collect())
}
pub(super) fn previews(all: &[Value]) -> Vec<&str> {
    let mut rows = all
        .iter()
        .filter(|v| {
            v["draft"] == false
                && v["prerelease"] == true
                && v["tag_name"]
                    .as_str()
                    .is_some_and(|tag| version(tag, true).is_ok())
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|r| std::cmp::Reverse((r["published_at"].as_str(), r["id"].as_u64())));
    rows.into_iter()
        .filter_map(|r| r["tag_name"].as_str())
        .collect()
}
fn plan(
    sha: &str,
    ch: &str,
    tag: Option<&str>,
    recover: bool,
) -> Result<(String, Vec<String>, bool)> {
    require(
        matches!(
            api(&format!("compare/{sha}...main"))?["status"].as_str(),
            Some("ahead" | "identical")
        ),
        "source is not on main",
    )?;
    let all = releases()?;
    if ch == "stable" {
        let tag = tag.ok_or("stable tag required")?;
        let target = version(tag, false)?;
        let stable = all
            .iter()
            .filter(|r| r["draft"] == false && r["prerelease"] == false);
        let published = recover && stable.clone().any(|r| r["tag_name"] == tag);
        if !published {
            for item in stable {
                if let Ok(old) = version(string(&item["tag_name"])?, false) {
                    require(old < target, "stable version must increase")?
                }
            }
        }
        return Ok((tag.to_owned(), vec![], published));
    }
    require(tag.is_none(), "preview tag is automatic")?;
    let previews = previews(&all);
    let previous = previews.first().copied();
    let range = if let Some(prev) = previous {
        let record = api(&format!("commits/{prev}"))?;
        let base = commit(string(&record["sha"])?)?;
        require(base != sha, "preview already published")?;
        git(&["merge-base", "--is-ancestor", base, sha])?;
        format!("{base}..{sha}")
    } else {
        sha.to_owned()
    };
    let messages = git(&["log", "--format=%B%x00", &range])?;
    let cargo: toml::Value = toml::from_str(&git(&["show", &format!("{sha}:Cargo.toml")])?)?;
    let initial = cargo["workspace"]["package"]["version"]
        .as_str()
        .ok_or("missing initial version")?;
    Ok((
        bump(previous, &messages, initial)?,
        previews.into_iter().skip(2).map(str::to_owned).collect(),
        false,
    ))
}
pub fn verify(root: &Path, source: &str, tag: &str) -> Result<Assets> {
    let frozen = tag == legacy::TAG;
    if frozen {
        require(source == legacy::SOURCE, "wrong frozen tag")?;
        legacy::audit(root, true)?;
    }
    let pins = if frozen {
        None
    } else {
        Some(notices::Pins::load(source, true)?)
    };
    let mut assets = Assets::new();
    for (platform, name) in ["windows", "macos"].into_iter().zip(ZIPS.into_iter().rev()) {
        let path = root.join(name);
        let bytes = read(&path, 2 << 30)?;
        let digest = sha(&bytes);
        if let Some(pins) = &pins {
            let receipt = parse(&read(&root.join(format!("{platform}-build.json")), LIMIT)?)?;
            require(
                receipt
                    == json!({"schema":1,"platform":platform,"source":source,"tree":pins.tree,"archiveSha256":digest}),
                "invalid build receipt",
            )?;
            if platform == "macos" {
                mac::verify(&path, &bytes, pins, tag)?;
            } else {
                windows::verify(&bytes, pins)?;
            }
        }
        assets.insert(name.into(), digest);
    }
    Ok(assets)
}
const RECEIPT: &str = "release-receipt.json";
pub(super) fn open(path: &Path, lock: bool) -> Result<File> {
    let mut opts = File::options();
    opts.read(true).write(lock).create(lock);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
    }
    if !lock || path.try_exists()? {
        require(path.symlink_metadata()?.is_file(), "expected regular file")?;
    }
    let file = opts.open(path)?;
    require(file.metadata()?.is_file(), "release input type changed")?;
    if lock {
        file.try_lock()?;
    }
    Ok(file)
}
pub(super) fn stage(root: &Path, name: &str, tag: &str, out: &Path) -> Result<std::path::PathBuf> {
    require(
        Regex::new("^[a-z0-9][a-z0-9-]{0,63}$")?.is_match(name),
        "bad package identifier",
    )?;
    let dir = root.join(name);
    require(
        root.symlink_metadata()?.is_dir() && dir.symlink_metadata()?.is_dir(),
        "unsafe staging directory",
    )?;
    let receipt = dir.join(RECEIPT);
    require(
        matches!(receipt.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound),
        "receipt exists",
    )?;
    let mut names = vec![ZIPS[0], ZIPS[1], "RELEASE-NOTES.md"];
    if tag == legacy::TAG {
        names.push(legacy::APPROVAL)
    } else {
        names.extend(["macos-build.json", "windows-build.json"])
    }
    for n in names {
        let mut input = open(&dir.join(n), false)?;
        let mut dest = File::create_new(out.join(n))?;
        std::io::copy(&mut input, &mut dest)?;
    }
    Ok(receipt)
}
pub(super) fn metadata(
    out: &Path,
    tag: &str,
    sha1: &str,
    assets: &mut Assets,
    notes: &str,
) -> Result<String> {
    let file = if tag.contains("-preview.") {
        "preview.json"
    } else {
        "release.json"
    };
    let sums = ZIPS
        .iter()
        .map(|name| format!("{}  {name}\n", assets[*name]))
        .collect::<String>();
    let data =
        serde_json::to_string_pretty(&json!({"version":&tag[1..],"source":sha1,"assets":assets}))?;
    for (name, body) in [("SHA256SUMS.txt", sums), (file, data)] {
        File::create_new(out.join(name))?.write_all(body.as_bytes())?;
        assets.insert(name.into(), sha(body.as_bytes()));
    }
    let body = format!("{notes}\n\nVersion: `{tag}`. Source: `{sha1}`.\n");
    File::create_new(out.join("release-notes.md"))?.write_all(body.as_bytes())?;
    Ok(body)
}
pub(super) struct Package<'a> {
    source: &'a str,
    ch: &'a str,
    tag: &'a str,
    assets: Assets,
    notes: String,
    root: &'a Path,
}
impl Package<'_> {
    fn tag(&self, create: bool) -> Result<()> {
        let tag = self.tag;
        let source = self.source;
        let path = format!("refs/tags/{tag}");
        let refs = api(&format!("git/matching-refs/tags/{tag}"))?;
        let entry = array(&refs)?.iter().find(|r| r["ref"] == path);
        if entry.is_none() && create {
            let object = request(
                "git/tags",
                &[
                    "-f",
                    &format!("tag={tag}"),
                    "-f",
                    &format!("message=Meridian {tag}\nSource: {source}"),
                    "-f",
                    &format!("object={source}"),
                    "-f",
                    "type=commit",
                ],
            )?;
            request(
                "git/refs",
                &[
                    "-f",
                    &format!("ref={path}"),
                    "-f",
                    &format!("sha={}", commit(string(&object["sha"])?)?),
                ],
            )?;
            return self.tag(false);
        }
        let obj = &entry.ok_or("missing tag")?["object"];
        require(obj["type"] == "tag", "annotated tag required")?;
        let record = api(&format!("git/tags/{}", commit(string(&obj["sha"])?)?))?;
        require(
            record["tag"] == tag
                && record["object"]["type"] == "commit"
                && record["object"]["sha"] == source,
            "tag target changed",
        )
    }
    fn existing(&self) -> Result<Option<Value>> {
        let mut all = releases()?
            .into_iter()
            .filter(|r| r["tag_name"] == self.tag);
        let item = all.next();
        require(all.next().is_none(), "duplicate release")?;
        Ok(item)
    }
    pub(super) fn validate(
        &self,
        r: &Value,
        draft: bool,
        resume: bool,
    ) -> Result<(BTreeSet<&str>, Vec<usize>)> {
        require(
            r["tag_name"] == self.tag
                && r["draft"] == draft
                && r["prerelease"] == (self.ch == "preview")
                && string(&r["body"])?.trim_end_matches('\n') == self.notes.trim_end_matches('\n'),
            "release metadata changed",
        )?;
        let mut missing = self
            .assets
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let mut seen = BTreeSet::new();
        let mut clean = vec![];
        let rows = array(&r["assets"])?;
        for asset in rows {
            let name = string(&asset["name"])?;
            require(
                seen.insert(name) && self.assets.contains_key(name),
                "unexpected or repeated asset",
            )?;
            if draft
                && resume
                && asset["state"] == "starter"
                && asset["size"] == 0
                && asset["digest"].is_null()
            {
                let id = number(&asset["id"])?;
                require(
                    rows.iter().filter(|a| a["id"] == id).count() == 1,
                    "ambiguous upload id",
                )?;
                clean.push(id);
            } else {
                require(
                    asset["state"] == "uploaded"
                        && asset["digest"] == format!("sha256:{}", self.assets[name]),
                    "asset changed",
                )?;
                missing.remove(name);
            }
        }
        require(missing.is_empty() || draft && resume, "incomplete release")?;
        Ok((missing, clean))
    }
    fn draft(&self) -> Result<()> {
        let notes = self.root.join("release-notes.md");
        let mut args = vec![
            "release",
            "create",
            self.tag,
            "--repo",
            REPO,
            "--verify-tag",
            "--draft",
        ];
        let title = format!("Meridian {}", self.tag);
        let existing = self.existing()?;
        self.tag(existing.is_none())?;
        let missing = if let Some(item) = existing {
            let (missing, starters) = self.validate(&item, true, true)?;
            if missing.is_empty() {
                return Ok(());
            }
            for id in starters {
                gh(&[
                    "api",
                    "--method",
                    "DELETE",
                    &format!("repos/{REPO}/releases/assets/{id}"),
                ])?;
            }
            args = vec!["release", "upload", self.tag, "--repo", REPO];
            missing
        } else {
            if self.ch == "preview" {
                args.push("--prerelease")
            }
            args.extend(["--title", &title, "--notes-file", text(&notes)?]);
            self.assets.keys().map(String::as_str).collect()
        };
        let paths = missing
            .iter()
            .map(|n| self.root.join(n))
            .collect::<Vec<_>>();
        for p in &paths {
            args.push(text(p)?);
        }
        gh(&args)?;
        self.verify_draft()
    }
    fn verify_draft(&self) -> Result<()> {
        self.validate(&self.existing()?.ok_or("draft missing")?, true, false)?;
        self.tag(false)
    }
    fn downloads(&self) -> Result<()> {
        let dir = tempfile::tempdir()?;
        gh(&[
            "release",
            "download",
            self.tag,
            "--repo",
            REPO,
            "--dir",
            text(dir.path())?,
        ])?;
        for (name, digest) in &self.assets {
            require(
                ZIPS.contains(&name.as_str())
                    || matches!(
                        name.as_str(),
                        "SHA256SUMS.txt" | "release.json" | "preview.json"
                    ),
                "invalid download path",
            )?;
            require(
                sha(&read(&dir.path().join(name), 2 << 30)?) == *digest,
                "release download differs",
            )?;
        }
        Ok(())
    }
    fn guard(&self) -> Result<()> {
        checks::promotion(self.source, self.ch)?;
        let input = (self.ch == "stable").then_some(self.tag);
        require(
            plan(self.source, self.ch, input, false)?.0 == self.tag,
            "release plan changed",
        )?;
        checks::main_ci(self.source)
    }
    fn publish(&self) -> Result<()> {
        self.guard()?;
        self.draft()?;
        self.downloads()?;
        self.guard()?;
        self.verify_draft()?;
        checks::tip(self.source, self.ch)?;
        let mut flags = vec!["release", "edit", self.tag, "--repo", REPO, "--draft=false"];
        if self.ch == "stable" {
            flags.push("--latest=true")
        } else {
            flags.extend(["--prerelease", "--latest=false"])
        }
        gh(&flags)?;
        Ok(())
    }
    fn finish(&self, path: &Path) -> Result<()> {
        self.downloads()?;
        let receipt = api(&format!("releases/tags/{}", self.tag))?;
        self.validate(&receipt, false, false)?;
        self.tag(false)?;
        let mut evidence = json!({"release":receipt,"verifiedDownloads":self.assets});
        if self.tag == legacy::TAG {
            evidence["preview12ApprovalSHA256"] = legacy::DIGEST.into();
        }
        let mut dest = tempfile::NamedTempFile::new_in(path.parent().ok_or("receipt parent")?)?;
        writeln!(dest, "{}", serde_json::to_string_pretty(&evidence)?)?;
        dest.as_file().sync_all()?;
        dest.persist_noclobber(path)?;
        if self.ch == "preview" {
            let all = releases()?;
            let recent = previews(&all);
            require(
                recent.iter().take(3).any(|&tag| tag == self.tag),
                "new preview not visible for retention",
            )?;
            for tag in recent.into_iter().skip(3) {
                gh(&[
                    "release",
                    "delete",
                    tag,
                    "--repo",
                    REPO,
                    "--yes",
                    "--cleanup-tag",
                ])?;
            }
        }
        println!("{}", string(&receipt["html_url"])?);
        Ok(())
    }
}
pub fn run(args: &[String]) -> Result<()> {
    let mut options = BTreeMap::new();
    let mut it = args.iter().map(String::as_str);
    while let Some(flag) = it.next() {
        let value = match flag {
            "--plan" => "",
            "--commit" | "--channel" | "--package" | "--tag" => {
                it.next().ok_or("missing option")?
            }
            _ => return Err("unknown release flag".into()),
        };
        require(options.insert(flag, value).is_none(), "repeated flag")?;
    }
    let source = commit(options.get("--commit").ok_or("commit required")?)?;
    let ch = channel(options.get("--channel").copied().unwrap_or("preview"))?;
    let only = options.contains_key("--plan");
    let (tag, remove, recovery) = plan(source, ch, options.get("--tag").copied(), !only)?;
    println!(
        "{}",
        json!({"tag":tag,"source":source,"remove_after_verified_publication":remove})
    );
    if only {
        return Ok(());
    }
    let name = options.get("--package").ok_or("package required")?;
    let base = std::env::home_dir()
        .ok_or("home unavailable")?
        .join(format!(".local/share/meridian-{ch}-releases"));
    require(base.symlink_metadata()?.is_dir(), "invalid staging root")?;
    let _lock = open(&base.join(".publication-lock"), true)?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let dir = root.join("package");
    fs::create_dir(&dir)?;
    let receipt = stage(&base, name, &tag, &dir)?;
    let mut assets = verify(&dir, source, &tag)?;
    let notes = metadata(
        root,
        &tag,
        source,
        &mut assets,
        &fs::read_to_string(dir.join("RELEASE-NOTES.md"))?,
    )?;
    for zip in ZIPS {
        fs::rename(dir.join(zip), root.join(zip))?;
    }
    let package = Package {
        source,
        ch,
        tag: &tag,
        root,
        assets,
        notes,
    };
    if !recovery {
        package.publish()?
    }
    package.finish(&receipt)
}
#[cfg(test)]
pub(super) fn exercise(
    tag: &str,
    source: &str,
    root: &Path,
    assets: Assets,
    notes: String,
    recover: bool,
) -> Result<()> {
    let ch = if tag.contains("-preview.") {
        "preview"
    } else {
        "stable"
    };
    let p = Package {
        tag,
        source,
        root,
        ch,
        assets,
        notes,
    };
    if !recover {
        p.publish()?
    }
    p.finish(&root.join(RECEIPT))
}
