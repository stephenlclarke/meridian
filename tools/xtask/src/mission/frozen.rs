use super::*;
use crate::fleet::{model, prepare::early::publish};
mod emit;
#[cfg(test)]
mod tests;
const PREFIX: &str = "Sources/L337Core/Resources/ScriptPacks/";
const TREE: &str = "68fec574df12ddf74acb14747e0dd6839f478642";
type Files = BTreeMap<String, Vec<u8>>;
struct Input {
    policy: Value,
    raw: Files,
    ids: BTreeMap<String, String>,
}
fn list<'a>(v: &'a Value, k: &str) -> Result<&'a [Value]> {
    match v.get(k) {
        Some(a) => Ok(array(a)?),
        None => Ok(&[]),
    }
}
fn policy() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("policy.json"))?)
}
fn check_version(head: &str, tree: &str) -> Result<()> {
    assert_that(head == REV && tree == TREE, "unapproved revision or tree")
}
fn load(path: &Path) -> Result<Input> {
    let dir = path.canonicalize()?;
    if let Some(home) = env::var_os("HOME") {
        assert_that(
            Path::new(&home)
                .join("github/elite")
                .canonicalize()
                .ok()
                .as_ref()
                != Some(&dir),
            "human checkout refused",
        )?
    }
    let db = Repository::open(&dir)?;
    let git = |args: &[&str]| -> Result<String> {
        let mut cmd = std::process::Command::new("git");
        for (k, _) in env::vars_os() {
            if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                cmd.env_remove(k);
            }
        }
        let out = cmd
            .current_dir(&dir)
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1")
            .arg("--no-replace-objects")
            .args(args)
            .output()?;
        assert_that(out.status.success(), "missing Git object")?;
        Ok(String::from_utf8(out.stdout)?)
    };
    let revision = git(&["rev-parse", "HEAD", "HEAD^{tree}"])?;
    let mut lines = revision.lines();
    check_version(
        lines.next().ok_or("no HEAD")?,
        lines.next().ok_or("no tree")?,
    )?;
    let policy = policy()?;
    let mut selected = BTreeSet::from(["LICENSE".to_owned()]);
    for name in array(&policy["REFERENCES"])? {
        selected.insert(string(name)?.into());
    }
    for name in policy["GEOMETRY_PINS"].as_object().ok_or("pins")?.values() {
        selected.insert(format!("Sources/L337Core/{}", string(name)?));
    }
    let mut raw = Files::new();
    let mut ids = BTreeMap::new();
    for entry in git(&[
        "ls-tree",
        "-r",
        "-z",
        REV,
        "--",
        "Sources/L337Core/",
        "LICENSE",
    ])?
    .split_terminator('\0')
    {
        let (header, p) = entry.split_once('\t').ok_or("missing path")?;
        if !p.starts_with(PREFIX) && !selected.contains(p) {
            continue;
        }
        let oid = header
            .strip_prefix("100644 blob ")
            .or_else(|| header.strip_prefix("100755 blob "))
            .ok_or("unexpected mode")?;
        ids.insert(p.to_owned(), oid.into());
        raw.insert(p.to_owned(), db.blob(REV, p)?);
    }
    Ok(Input { policy, raw, ids })
}
fn textures(v: &Value, prop: bool, out: &mut BTreeSet<String>) -> Result<()> {
    let src = string(&v["source"])?;
    assert_that(
        v["license"] == "MIT"
            && (src.starts_with("Original ") || prop && src.starts_with("Same original ")),
        "foreign resource",
    )?;
    for t in list(v, "textures")? {
        out.insert(string(&t["asset"])?.to_string());
    }
    Ok(())
}
fn geometry(m: &Value) -> Result<BTreeSet<String>> {
    let mut refs = BTreeSet::new();
    for model in list(m, "models")? {
        refs.insert(format!("asset:{}", string(&model["id"])?));
    }
    for npc in list(m, "npcs")? {
        for c in std::iter::once(npc).chain(list(npc, "components")?) {
            refs.insert(string(&c["model"])?.into());
        }
    }
    Ok(refs)
}
fn role(
    path: &str,
    b: &[u8],
    hash: &Value,
    m: &Value,
    modules: &BTreeSet<&str>,
    assets: &mut BTreeSet<String>,
) -> Result<&'static str> {
    let limit = match path {
        "native-props/maintenance-cradle.json" => 1 << 20,
        p if p.starts_with("native-props/") => 1 << 22,
        _ => 1 << 18,
    };
    assert_that(
        !b.is_empty() && b.len() <= limit && !b.contains(&0),
        "invalid resource size or NUL",
    )?;
    std::str::from_utf8(b)?;
    if path == "manifest.toml" {
        return Ok("Manifest");
    }
    if path == m["module"] {
        return Ok("LuaEntry");
    }
    if modules.contains(path) {
        return Ok("LuaModule");
    }
    if let Some(d) = list(m, "models")?.iter().find(|d| d["path"] == path) {
        let model: Value = serde_json::from_slice(b)?;
        assert_that(
            d["sha256"] == *hash && d["source"] == model["source"] && d["license"] == "MIT",
            "model declaration differs",
        )?;
        textures(&model, false, assets)?;
        return Ok("Model");
    }
    if path.starts_with("native-props/") && path.ends_with(".json") {
        let prop: Value = serde_json::from_slice(b)?;
        for k in ["design", "nativeDesign"] {
            textures(&prop[k], true, assets)?
        }
        return Ok("NativeProp");
    }
    if path.ends_with(".md") {
        return Ok("Documentation");
    }
    Err(format!("unclassified resource {path}").into())
}
impl Input {
    fn get(&self, p: &str) -> Result<&[u8]> {
        Ok(self.raw.get(p).ok_or_else(|| format!("missing {p}"))?)
    }
    fn pin(&self, p: &str) -> Result<Value> {
        let raw = self.get(p)?;
        Ok(
            json!({"path":p,"gitBlobSHA1":self.ids.get(p).ok_or("missing Git identity")?,"bytes":raw.len(),"sha256":sha(raw)}),
        )
    }
    fn digest(&self, folder: &str, module: &str, modules: &BTreeSet<&str>) -> Result<String> {
        let mut framed = vec![];
        for name in ["manifest.toml", module]
            .into_iter()
            .chain(modules.iter().copied())
        {
            let b = self.get(&format!("{PREFIX}{folder}/{name}"))?;
            framed.push(5);
            framed.extend(u32::try_from(name.len())?.to_le_bytes());
            framed.extend(name.as_bytes());
            framed.push(3);
            framed.extend(i64::try_from(b.len())?.to_le_bytes());
            framed.extend(b);
        }
        let digest = sha(&framed);
        let expected = match folder {
            "l337-flight-reception" => {
                "bc01834e04f87816c8021b76fabe3d9b8f3af394ff8fcd420c4b7c3acf1350d4"
            }
            "l337-safe-gunnery" => {
                "4e55aeba14211b7b064088f1248602161a53c728f5447f1bd29a3f7cec6f81d7"
            }
            _ => &digest,
        };
        assert_that(digest == expected, "unexpected pack text")?;
        Ok(digest)
    }
    fn pack(
        &self,
        folder: &str,
        refs: &mut BTreeSet<String>,
        bindings: &mut Vec<Value>,
        output: &mut Files,
    ) -> Result<Value> {
        let prefix = format!("{PREFIX}{folder}/");
        let m = model(self.get(&format!("{prefix}manifest.toml"))?)?;
        assert_that(
            m["schemaVersion"] == 2
                && m["missionAPI"] == 2
                && m["minimumEngine"] == "2.0.0"
                && m["license"] == "MIT"
                && array(&m["environments"])?
                    .iter()
                    .all(|e| e == "space" || e == "orbital-station"),
            "unsupported pack",
        )?;
        let definition = format!("{}/{}", string(&m["id"])?, string(&m["mission"]["id"])?);
        let modules = list(&m, "modules")?
            .iter()
            .map(|x| string(&x["path"]))
            .collect::<Result<BTreeSet<_>>>()?;
        let mut assets = BTreeSet::new();
        let mut resources = vec![];
        for (p, raw) in &self.raw {
            let Some(f) = p.strip_prefix(&prefix) else {
                continue;
            };
            let dest = format!("packs/{folder}/{f}");
            let mut pin = self.pin(p)?;
            let kind = role(f, raw, &pin["sha256"], &m, &modules, &mut assets)?;
            resources.push(json!({"path":f,"role":kind,"sha256":pin["sha256"]}));
            pin["destination"] = json!(dest);
            bindings.push(pin);
            output.insert(dest, raw.clone());
        }
        let geometry = geometry(&m)?;
        let (digest, basis, source) = if geometry.is_empty() {
            (
                self.digest(folder, string(&m["module"])?, &modules)?,
                "TextResources",
                "Sources/L337Core/ScriptPack.swift + Sources/L337Core/ScriptValue.swift"
                    .to_string(),
            )
        } else {
            let path = format!(
                "Sources/L337Core/{}",
                string(&self.policy["GEOMETRY_PINS"][folder])?
            );
            let src = std::str::from_utf8(self.get(&path)?)?;
            let re = Regex::new(r#"static let digest = "([0-9a-f]{64})""#)?;
            let mut found = re.captures_iter(src);
            let digest = found.next().ok_or("missing digest")?[1].to_owned();
            assert_that(
                found.next().is_none() && src.contains(&definition),
                "ambiguous geometry",
            )?;
            refs.insert(path.clone());
            (digest, "OriginalGeometryRequired", path)
        };
        let scope = match folder {
            "generated-couriers" => "HistoricalReference",
            "guiding-light" => "OriginalOptional",
            _ => "Original",
        };
        Ok(
            json!({"folder":folder,"namespace":m["id"],"mission":m["mission"]["id"],"definition":definition,"version":m["version"],"priority":m["priority"],"schema_version":m["schemaVersion"],"mission_api":m["missionAPI"],"legacy_minimum_engine":m["minimumEngine"],"entry_path":m["module"],"capabilities":m["capabilities"],"resources":resources,"scope":scope,"geometry_references":geometry,"texture_references":assets,"expected_legacy_digest":digest,"digest_basis":basis,"digest_source":source}),
        )
    }
    fn render(&self) -> Result<Files> {
        let mut refs = array(&self.policy["REFERENCES"])?
            .iter()
            .map(|s| Ok(string(s)?.to_owned()))
            .collect::<Result<BTreeSet<String>>>()?;
        let mut bindings = vec![];
        let mut output = Files::new();
        let folders = self
            .raw
            .keys()
            .filter_map(|p| p.strip_prefix(PREFIX)?.split_once('/').map(|v| v.0))
            .collect::<BTreeSet<_>>();
        let packs = folders
            .into_iter()
            .map(|folder| self.pack(folder, &mut refs, &mut bindings, &mut output))
            .collect::<Result<Vec<_>>>()?;
        let defs = packs
            .iter()
            .map(|p| string(&p["definition"]))
            .collect::<Result<BTreeSet<_>>>()?;
        assert_that(
            packs.len() == 43 && defs.len() == 43 && bindings.len() == 95,
            "invalid original pack inventory",
        )?;
        let references = refs
            .into_iter()
            .map(|p| self.pin(&p))
            .collect::<Result<Vec<_>>>()?;
        let provenance = json!({"schemaVersion":1,"sourceRepository":"https://github.com/stephenlclarke/l337","sourceRevision":REV,"sourceTree":TREE,"sourceLicense":self.pin("LICENSE")?,"files":bindings,"referenceDefinitions":references,"packs":packs,"eligibility":self.policy["eligibility"],"digestSemantics":self.policy["digestSemantics"],"rightsScope":self.policy["rightsScope"]});
        output.insert("src/generated.rs".into(), emit::registry(&packs)?);
        output.insert(
            "notices/ORIGINAL-L337-MIT.txt".into(),
            self.get("LICENSE")?.to_vec(),
        );
        output.insert(
            "SOURCE.json".into(),
            format!("{provenance:#}\n").into_bytes(),
        );
        Ok(output)
    }
}
fn formatted(raw: &[u8]) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("generated.rs");
    fs::write(&path, raw)?;
    assert_that(
        std::process::Command::new("rustfmt")
            .args(["--edition", "2024"])
            .arg(&path)
            .status()?
            .success(),
        "registry format",
    )?;
    Ok(fs::read(path)?)
}
pub(super) fn run(root: &Path, repo: &Path, check: bool) -> Result<()> {
    let mut files = load(repo)?.render()?;
    files.insert(
        "src/generated.rs".into(),
        formatted(&files["src/generated.rs"])?,
    );
    let paths = files
        .into_iter()
        .map(|(k, v)| (root.join(MC).join(k), v))
        .collect::<Vec<_>>();
    publish(&paths, check)
}
