//! Read the authenticated section archive straight from Git. Nothing from an
//! old tree is executed. Keep shallow CI checkouts usable after garbage collection.
use super::*;
use std::process::{Command, Stdio};

pub(super) const EVIDENCE: &str = "dd91969d64977dc973d51c28f882ad7f24d0f17f";
const UPSTREAM: &str = "https://github.com/stephenlclarke/meridian.git";
const TAGS: [&str; 2] = [
    "refs/tags/archive/meridian-2026-12-17/feat/rust-geometry-join",
    "refs/tags/archive/meridian-geometry/section-source-parents-ca17759f",
];
pub(super) const TREE: &str = "f1d806ed23fc4061086be3f1609942c0f4892de6";
pub(super) const CRATE: &str = "crates/meridian-geometry";
pub(super) const IDS: [&str; 25] = [
    "a92cbd4ff2726db421f6774e4737fed8aab60f0d",
    "ca17759fccc176f79b594ce99fb2fbb1ed374c0c",
    "116aaee6aca0783cd7e6ce150dbdca1644b7b0dd",
    "332a602d572706ab1d2b17df44ec47bb7b60a8d4",
    "41aae99bb2c0e76c21870502349e2bd894aace8f",
    "44bb43552432ceb66d8c175e08dc6380ed017273",
    "4f05cc94cb6a569204d6f6e819d2622e977dc5a1",
    "4fb8005923a04d4a47b6fe2005c093f9f64fdf62",
    "5602aee7fe4074eb75acd8ef92e618e6229f7b80",
    "5aa0bf9c7bfbd1b52bee2f6ea09c21d385032990",
    "692d43dc5c513df07d619d574a4db5efaafe8e2e",
    "6c9fcb1cf5fa929d0f5d3fe32e8a98331af55235",
    "82a79090e3c4d2160e0046f72d3fa8a01c6a46fe",
    "98470c1d4a6d926c4ff51215b28d93ae339f5d20",
    "9a9f13c9758ab3523f7dde5968daa4f957eacac1",
    "a52c225749a78996702f5691eaeb74284369ac5a",
    "a91b9157ba9a539bac92585f9fd1fae36760ce16",
    "c0e1b4b62bc0a64f35fe5a7ab9a061ecde869f27",
    "c776846ed1a7969a8a69f430869f413882cbd1de",
    "cd0a0c3364881462c76f249bf0d15b99c1c074c2",
    "da8c31603b1377ca6b5a22928c1d8c7dcae61766",
    "dd7451091fdb3636768a3504caf91c9547f94fad",
    "e2341aa5dac054524ebae9175d8498ee1f3450cc",
    "f501cc296fec087508e12761d5957ad71e49acfc",
    "fef66ce291b2f1ea5c063cf329e143774e8870e1",
];

pub(super) struct Repository<'a>(pub &'a Path);
impl Repository<'_> {
    fn cmd(&self) -> Command {
        let mut c = Command::new("git");
        c.current_dir(self.0).arg("--no-replace-objects");
        for key in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_SHALLOW_FILE",
        ] {
            c.env_remove(key);
        }
        c
    }
    pub(super) fn query(&self, args: &[&str], data: &[u8]) -> Result<Vec<u8>> {
        let mut child = self
            .cmd()
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().ok_or("no git stdin")?;
        // An archive batch can exceed both Windows and Unix pipe buffers.
        let output = if data.is_empty() {
            drop(input);
            child.wait_with_output()?
        } else {
            std::thread::scope(|scope| -> Result<_> {
                let writer = scope.spawn(move || input.write_all(data));
                let output = child.wait_with_output()?;
                writer.join().map_err(|_| "git batch writer failed")??;
                Ok(output)
            })?
        };
        if !output.status.success() {
            return Err(format!("git {args:?} failed").into());
        }
        Ok(output.stdout)
    }
    pub(super) fn text(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8(self.query(args, &[])?)?
            .trim_end()
            .to_string())
    }
    fn present(&self, ids: &[&str]) -> Result<bool> {
        let request = ids
            .iter()
            .map(|id| format!("{id}^{{commit}}\n"))
            .collect::<String>();
        let result = self.query(
            &["cat-file", "--batch-check=%(objecttype)"],
            request.as_bytes(),
        )?;
        Ok(result == b"commit\n".repeat(ids.len()))
    }
    fn fetch(&self, ref_name: &str, required: &[&str], upstream: &str) -> Result<()> {
        let temp = tempfile::Builder::new().prefix("meridian-").tempdir()?;
        let incoming = format!(
            "refs/meridian/geometry/incoming/{}",
            temp.path()
                .file_name()
                .ok_or("no reference name")?
                .to_string_lossy()
        );
        let shallow = self.text(&["rev-parse", "--is-shallow-repository"])? == "true";
        let attempt = || -> Result<()> {
            for remote in ["origin", upstream] {
                let mut fetch = self.cmd();
                fetch.args([
                    "fetch",
                    "--no-tags",
                    "--no-write-fetch-head",
                    "--no-recurse-submodules",
                ]);
                if shallow {
                    fetch.arg("--depth=192");
                }
                if !fetch
                    .arg(remote)
                    .arg(format!("{ref_name}:{incoming}"))
                    .status()?
                    .success()
                {
                    continue;
                }
                if self.text(&["rev-parse", &format!("{incoming}^{{commit}}")])? != required[0] {
                    return Err(format!("unexpected archive revision for {ref_name}").into());
                }
                if self.present(required)? {
                    return self.retain(required);
                }
            }
            Err(format!("missing historical geometry source for {ref_name}").into())
        };
        let result = attempt();
        self.query(&["update-ref", "-d", &incoming], &[])?;
        result
    }
    fn retain(&self, required: &[&str]) -> Result<()> {
        let refs = required
            .iter()
            .map(|id| format!("update refs/meridian/geometry/source/{id} {id}\n"))
            .collect::<String>();
        self.query(&["update-ref", "--stdin"], refs.as_bytes())?;
        Ok(())
    }
    fn prepare(&self, ids: &[&str], tags: [&str; 2], upstream: &str) -> Result<()> {
        for (tag, required) in tags.iter().zip([&ids[..1], &ids[1..]]) {
            if self.present(required)? {
                self.retain(required)?
            } else {
                self.fetch(tag, required, upstream)?
            }
        }
        Ok(())
    }
    pub(super) fn history(&self) -> Result<()> {
        self.prepare(&IDS, TAGS, UPSTREAM)?;
        if !self.present(&[EVIDENCE])? {
            self.fetch("refs/tags/v0.14.0-preview.1", &[EVIDENCE], UPSTREAM)?;
        }
        self.retain(&[EVIDENCE])
    }
    fn check_file(&self, path: &str, original: &[u8]) -> Result<()> {
        let bytes = if path.ends_with(".py")
            && path.starts_with("crates/meridian-geometry/fixtures/reference/")
        {
            self.query(
                &["cat-file", "blob", "--", &format!("{EVIDENCE}:{path}")],
                &[],
            )?
        } else {
            fs::read(self.0.join(path))?
        };
        if bytes == original {
            return Ok(());
        }
        if !original.contains(&b'\r')
            && bytes.len() == original.len() + original.iter().filter(|&&b| b == b'\n').count()
            && bytes
                .iter()
                .filter(|&&b| b != b'\r')
                .copied()
                .eq(original.iter().copied())
            && bytes.iter().enumerate().all(|(i, &b)| match b {
                b'\r' => bytes.get(i + 1) == Some(&b'\n'),
                b'\n' => i > 0 && bytes[i - 1] == b'\r',
                _ => true,
            })
        {
            let actual = self.text(&["hash-object", &format!("--path={path}"), path])?;
            let expected = String::from_utf8(
                self.query(&["hash-object", "--no-filters", "--stdin"], original)?,
            )?;
            if actual == expected.trim() {
                return Ok(());
            }
        }
        Err(format!("historical fixture bytes changed: {path}").into())
    }
    pub(super) fn checkout(&self, base: &Path) -> Result<()> {
        if !self.present(&IDS)? {
            return Err("missing source history, run make geometry-source-history".into());
        }
        let revision = IDS[0];
        if self.text(&["rev-parse", &format!("{revision}:{CRATE}")])? != TREE {
            return Err("wrong historical geometry crate tree".into());
        }
        let archive = self.query(
            &[
                "-c",
                "core.autocrlf=false",
                "-c",
                "core.eol=lf",
                "archive",
                revision,
                CRATE,
            ],
            &[],
        )?;
        let mut tar = Command::new("tar")
            .args(["-xf", "-", "-C"])
            .arg(base)
            .stdin(Stdio::piped())
            .spawn()?;
        tar.stdin
            .take()
            .ok_or("missing tar pipe")?
            .write_all(&archive)?;
        if !tar.wait()?.success() {
            return Err("cannot export geometry history".into());
        }
        for path in self
            .text(&[
                "ls-tree",
                "-r",
                "--name-only",
                revision,
                "--",
                &format!("{CRATE}/fixtures"),
            ])?
            .lines()
        {
            self.check_file(path, &fs::read(base.join(path))?)?;
        }
        Ok(())
    }
}

impl Repository<'_> {
    pub(super) fn sources(&self, revision: &str, paths: &[&str]) -> Result<Vec<String>> {
        let request = paths
            .iter()
            .map(|p| format!("{revision}:{CRATE}/{p}\n"))
            .collect::<String>();
        let raw = self.query(&["cat-file", "--batch"], request.as_bytes())?;
        let mut rest = raw.as_slice();
        let mut result = vec![];
        for path in paths {
            let (header, after) = rest.split_at(
                rest.iter()
                    .position(|&x| x == b'\n')
                    .ok_or("missing batch header")?,
            );
            let (_, len) = std::str::from_utf8(header)?
                .split_once(" blob ")
                .ok_or_else(|| format!("missing original {path}"))?;
            let (data, tail) = after[1..]
                .split_at_checked(len.parse()?)
                .ok_or("invalid batch length")?;
            result.push(String::from_utf8(data.to_vec())?);
            rest = tail.strip_prefix(b"\n").ok_or("invalid git delimiter")?;
        }
        if !rest.is_empty() {
            return Err("extra git output".into());
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn git(dir: &Path, args: &[&str]) -> Result<String> {
        Repository(dir).text(args)
    }
    #[test]
    fn checkout_only_accepts_git_expanded_crlf() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        git(dir, &["init", "-q"])?;
        git(dir, &["config", "core.autocrlf", "true"])?;
        let repo = Repository(dir);
        let original = "{\n  \"files\": {}\n}\n";
        let name = "FROZEN.json";
        let current = dir.join(name);
        let expanded = original.replace('\n', "\r\n");
        fs::write(&current, &expanded)?;
        repo.check_file(name, original.as_bytes())?;
        for bad in [
            expanded.replace("files", "other"),
            expanded.replacen("\r\n", "\n", 1),
        ] {
            fs::write(&current, bad)?;
            assert!(repo.check_file(name, original.as_bytes()).is_err());
        }
        fs::write(current, &expanded)?;
        fs::write(dir.join(".gitattributes"), "FROZEN.json -text\n")?;
        assert!(repo.check_file(name, original.as_bytes()).is_err());
        Ok(())
    }
    fn url(path: &Path) -> String {
        let name = path.to_string_lossy().replace('\\', "/");
        format!("file:///{}", name.trim_start_matches('/'))
    }
    #[test]
    fn shallow_archive_repair_preserves_fetch_head_and_pins_parents() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let src = dir.join("original");
        git(dir, &["init", "-q", "original"])?;
        let mut ids = vec![];
        for message in ["parent", "first archive", "second archive"] {
            git(
                &src,
                &[
                    "-c",
                    "user.name=Geometry test",
                    "-c",
                    "user.email=geometry@example.test",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    message,
                ],
            )?;
            ids.push(git(&src, &["rev-parse", "HEAD"])?);
        }
        let ids = [ids[1].as_str(), ids[2].as_str(), ids[0].as_str()];
        let tags = ["refs/tags/section", "refs/tags/parents"];
        for (tag, id) in ["section", "parents", "source-parent"].iter().zip(ids) {
            git(&src, &["-c", "tag.gpgSign=false", "tag", tag, id])?;
        }
        let upstream = url(&src);
        git(
            dir,
            &["clone", "-q", "--bare", "--no-tags", &upstream, "fork"],
        )?;
        assert!(git(&dir.join("fork"), &["tag", "--list"])?.is_empty());
        git(
            dir,
            &[
                "clone",
                "-q",
                "--bare",
                "--depth=1",
                "--no-tags",
                &upstream,
                "partial",
            ],
        )?;
        git(
            &dir.join("partial"),
            &["-c", "tag.gpgSign=false", "tag", "parents", ids[1]],
        )?;
        assert_eq!(
            git(
                &dir.join("partial"),
                &["rev-parse", "--is-shallow-repository"]
            )?,
            "true"
        );
        for remote in ["original", "fork", "partial", "disconnected"] {
            let name = format!("checkout-{remote}");
            let path = dir.join(&name);
            let repo = Repository(&path);
            if remote == "disconnected" {
                git(dir, &["init", "-q", &name])?;
                repo.text(&["remote", "add", "origin", &upstream])?;
                for tag in [tags[0], tags[1], "refs/tags/source-parent"] {
                    repo.text(&["fetch", "-q", "--depth=1", "--no-tags", "origin", tag])?;
                }
                assert!(repo.present(&ids)?);
                assert_eq!(
                    repo.cmd()
                        .args(["merge-base", "--is-ancestor", ids[2], ids[1]])
                        .status()?
                        .code(),
                    Some(1)
                );
            } else {
                git(
                    dir,
                    &[
                        "clone",
                        "-q",
                        "--depth=1",
                        "--no-tags",
                        &url(&dir.join(remote)),
                        &name,
                    ],
                )?;
                repo.text(&["fetch", "-q", "--depth=1", "--no-tags", &upstream, tags[0]])?;
                assert!(repo.present(&ids[..2])?);
                assert!(!repo.present(&ids[2..])?);
                if remote == "partial" {
                    repo.text(&[
                        "fetch",
                        "-q",
                        "--depth=192",
                        "--no-write-fetch-head",
                        "origin",
                        "refs/tags/parents:refs/probe",
                    ])?;
                    assert_eq!(repo.text(&["rev-parse", "refs/probe"])?, ids[1]);
                    assert!(!repo.present(&ids[2..])?);
                    repo.text(&["update-ref", "-d", "refs/probe"])?;
                }
            }
            let fetch_head = path.join(".git/FETCH_HEAD");
            let before = fs::read(&fetch_head)?;
            repo.prepare(&ids, tags, &upstream)?;
            assert_eq!(fs::read(fetch_head)?, before);
            for id in ids {
                assert_eq!(
                    repo.text(&["rev-parse", &format!("refs/meridian/geometry/source/{id}")])?,
                    id
                );
            }
            assert!(
                repo.text(&["for-each-ref", "refs/meridian/geometry/incoming"])?
                    .is_empty()
            );
            repo.text(&["gc", "--prune=now"])?;
            assert!(repo.present(&ids)?);
        }
        Ok(())
    }
    #[test]
    fn missing_archive_is_rejected_before_export() -> Result<()> {
        let temp = tempfile::tempdir()?;
        git(temp.path(), &["init", "-q"])?;
        let repo = Repository(temp.path());
        assert!(!repo.present(&IDS)?);
        assert!(repo.checkout(temp.path()).is_err());
        Ok(())
    }
}
