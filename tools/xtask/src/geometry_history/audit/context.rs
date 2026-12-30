//! Invert accounting instrumentation independently of the recorded edits.
use super::*;

fn remove_calls(mut s: String, pattern: &str) -> Result<String> {
    let re = Regex::new(pattern)?;
    while let Some(m) = re.find(&s) {
        let open = m.end() - 1;
        let close = open + delimiter(&s[open..], '(', ')')?;
        let end = close + s[close..].find(';').ok_or("missing statement terminator")?;
        s.replace_range(m.start()..=end, "");
    }
    Ok(s)
}
fn strip(s: &str) -> Result<String> {
    let mut value = remove_calls(
        s.replace("use crate::BudgetPhase;\n", ""),
        r"\b(?:b|budget)\.(?:state|phase)\(",
    )?;
    let calls = Regex::new(r"\b([a-z_]+)\.with_phase(?:_state)?\(")?;
    let aliases = Regex::new(r"\|([a-z_]+)\|")?;
    while let Some(m) = calls.captures(&value) {
        let whole = m.get(0).ok_or("missing wrapper")?;
        let open = whole.end() - 1;
        let end = open + delimiter(&value[open..], '(', ')')?;
        let closure = aliases
            .captures(&value[open..end])
            .ok_or("missing closure")?;
        let start = open + closure.get(0).ok_or("missing alias")?.end();
        let mut inner = value[start..end].trim().trim_end_matches(',').trim();
        if inner.starts_with('{') {
            check(
                delimiter(inner, '{', '}')? == inner.len() - 1,
                "closure delimiter",
            )?;
            inner = inner[1..inner.len() - 1].trim();
        }
        let raw = Regex::new(&format!(r"\b{}\b", &closure[1]))?
            .replace_all(inner, &m[1])
            .into_owned();
        value.replace_range(whole.start()..=end, &raw);
    }
    Ok(value)
}
fn prefix_tests(old: &str, new: &str) -> Result<()> {
    let marker = "#[cfg(test)]\nmod tests";
    let prefix = from(old, marker)?
        .rsplit_once('}')
        .ok_or("missing test end")?
        .0;
    check(from(new, marker)?.starts_with(prefix), "old tests changed")
}
fn cut(value: &mut String, start: &str, end: &str) -> Result<()> {
    let slice = before(from(value, start)?, end)?.to_owned();
    replace_once(value, &slice, "")
}
const CONTEXT: &str = "adapter-context";
const BASE: &str = "44bb43552432ceb66d8c175e08dc6380ed017273";
const ARR: &str = "section_arrangement.rs";
const CERT: &str = "certificate.rs";
impl Audit<'_> {
    pub(super) fn context(&self) -> Result<()> {
        for name in [
            "adapter.rs",
            "budget.rs",
            CERT,
            ARR,
            "sections.rs",
            "region.rs",
            "bin/original_five.rs",
        ] {
            let old = self.prior(CONTEXT, name)?;
            eq(
                &old,
                &self.original(
                    "41aae99bb2c0e76c21870502349e2bd894aace8f",
                    &format!("src/{name}"),
                )?,
                name,
            )?;
            if matches!(name, "adapter.rs" | "bin/original_five.rs") {
                prefix_tests(&old, &self.source(name)?)?;
                continue;
            }
            if name == "budget.rs" {
                self.budget(&old)?;
                continue;
            }
            let mut clean = strip(&self.at("live-overlap", name)?)?;
            if name == CERT {
                cut(&mut clean, "pub fn reconstruct(", "fn reconstruct_records(")?;
                replace_once(&mut clean, "fn reconstruct_records(", "pub fn reconstruct(")?;
            }
            same(&old, &clean, name)?;
        }
        self.adapter()?;
        self.arrangement()?;
        self.certificate()?;
        println!("PASS_SOURCE_ONLY: adapter, primitive charges, 47 prior tests preserved");
        Ok(())
    }
    fn budget(&self, old: &str) -> Result<()> {
        let new = self.source("budget.rs")?;
        let phases = Regex::new(r"self.phase_operations\[self.phase as usize\]\s*=[^;]*;")?;
        let failure = Regex::new(r"\.ok_or_else\(\|\|\s*\{\s*(self\.fail\([^)]*\))\s*\}\s*\)")?;
        for sig in [
            "pub fn step(",
            "pub fn guard(",
            "pub(crate) fn retain(",
            "pub(crate) fn with_retained<T>(",
            "pub(crate) fn release(",
        ] {
            let updated = remove_calls(body(&new, sig)?.into(), r"\bself\.record_rejection\(")?
                .replace("let before = self.operations;", "")
                .replace("let caller = std::panic::Location::caller();", "");
            let updated = phases.replace_all(&updated, "");
            same(
                body(old, sig)?,
                &failure.replace_all(&updated, ".ok_or_else(||$1)"),
                sig,
            )?;
        }
        eq(
            before(&new, "/// Fixed control state")?,
            before(old, "#[derive(Debug)]\npub struct Budget")?,
            "budget prefix",
        )?;
        let mut init = body(&new, "pub fn new(")?.to_string();
        for field in [
            "phase: BudgetPhase::Other,",
            "state: [0; 8],",
            "state_at_operations: 0,",
            "phase_operations: [0; 18],",
            "rejection: None,",
        ] {
            replace_once(&mut init, field, "")?;
        }
        same(&init, body(old, "pub fn new(")?, "budget constructor")
    }
    fn adapter(&self) -> Result<()> {
        let adapter = self.prior(CONTEXT, "adapter.rs")?;
        let mut compiled = before(&adapter, "#[cfg(test)]")?.to_owned();
        for asset in ["SH010", "SH011", "SH016", "SH017", "SH166"] {
            compiled=compiled.replace(&format!("include_bytes!(\"../fixtures/{asset}.facets\")"),&format!("include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/fixtures/{asset}.facets\"))"));
        }
        check(
            compiled.as_bytes()
                == uncompress(
                    &self
                        .reference(CONTEXT)
                        .join("compiled-before-adapter.rs.gz"),
                )?,
            "compiled adapter",
        )?;
        eq(
            &format!("{}\n", compiled.trim_end()),
            &self.fixture(CONTEXT, "normalized-before-adapter.rs")?,
            "adapter copy",
        )?;
        let mut restored = normal(&strip(&self.source("adapter.rs")?)?);
        for (current, old) in [
            (
                "pubfndecode(self,bytes:&[u8],b:&mutBudget)->Result<Vec<Facet>,Failure>{self.decode_records(bytes,b)}fndecode_records",
                "pubfndecode",
            ),
            ("Vec<(&str,Arc<str>)>", "Vec<Arc<str>>"),
            (
                "style_members+4*styles.len()+line.len()",
                "style_members+styles.len()+line.len()",
            ),
            ("+4*(styles.len()+1)", "+styles.len()+1"),
            (
                "letmutshared_style=None;for(encoded,style)in&styles{",
                "lettext_style=decode_style(fields[2],b)?;letmutshared_style=None;forstylein&styles{",
            ),
            (
                "if*encoded==fields[2]{",
                "ifstyle.as_ref()==text_style.as_str(){",
            ),
            (
                "None=>{lettext_style=decode_style(fields[2],b)?;b.guard(",
                "None=>{b.guard(",
            ),
            (
                "styles.push((fields[2],Arc::clone(&style)));",
                "styles.push(Arc::clone(&style));",
            ),
        ] {
            replace_once(&mut restored, current, old)?;
        }
        eq(&restored, &normal(&adapter), "material adapter")
    }
    fn arrangement(&self) -> Result<()> {
        let mut expected = self.original(BASE, "src/arrangement.rs")?;
        cut(
            &mut expected,
            "pub type Segment =",
            "#[derive(Debug)]\nstruct Run",
        )?;
        replace_once(
            &mut expected,
            "use crate::{Budget, Failure, FailureKind, Point2, Rational, integer};",
            "use crate::{Arrangement, ArrangementWork, Budget, Cell, Failure, FailureKind, Point2, Rational, Segment, integer,};",
        )?;
        replace_once(
            &mut expected,
            "pub fn build<F>(",
            "pub(crate) fn build_accounted<F>(",
        )?;
        replace_once(
            &mut expected,
            "                if !visible(&sample, b)? {\n                    continue;\n                }",
            "let exposed = b.with_retained(base + 16 * (members + levels.len() + following.len() + active.len() + 1), |local| visible(&sample, local), )?; if !exposed { continue; }",
        )?;
        let actual = strip(&self.at("live-runs", ARR)?)?;
        same(
            from(&actual, "use crate::exact")?,
            &expected,
            "accounted arrangement",
        )?;
        let manifest: Value = serde_json::from_str(&self.fixture("section", "FROZEN.json")?)?;
        for rel in crate::array(&manifest["unchangedSharedAuthority"])?
            .iter()
            .map(|v| v.as_str().ok_or("missing authority"))
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .chain([
                "src/pruning.rs",
                "tests/adapter.rs",
                "tests/original_inputs.rs",
            ])
        {
            if !matches!(rel, "src/adapter.rs" | "src/budget.rs") {
                let text = read(&self.base.join(rel))?;
                eq(
                    &restore(
                        self.base,
                        "section-control",
                        rel.rsplit('/').next().ok_or("no name")?,
                        text,
                    )?,
                    &self.original(BASE, rel)?,
                    rel,
                )?;
            }
        }
        Ok(())
    }
    fn certificate(&self) -> Result<()> {
        let baseline = self.original(BASE, "src/certificate.rs")?;
        eq(
            &self.prior("section", CERT)?,
            &format!("{}\n", before(&baseline, "#[cfg(test)]")?.trim_end()),
            "original certificate",
        )?;
        let mut current = self.prior(CONTEXT, CERT)?;
        cut(
            &mut current,
            "// The caller already authenticated the owner set",
            "fn connected_link<const N: usize>",
        )?;
        replace_once(
            &mut current,
            "    audit_original_owner_ranges(originals, &owners, b)?;",
            "    audit_original_components(originals, &owners, b)?;",
        )?;
        for (stage, id, module) in [
            (
                "owner-range",
                "6c9fcb1cf5fa929d0f5d3fe32e8a98331af55235",
                "owner_range_tests",
            ),
            (
                "identity-lifetime",
                "dd7451091fdb3636768a3504caf91c9547f94fad",
                "identity_tests",
            ),
        ] {
            if stage == "identity-lifetime" {
                cut(
                    &mut current,
                    "// These records are part of the unchanged 40N+64",
                    "/// Direct original-component adapter.",
                )?;
                replace_once(
                    &mut current,
                    "    let mut input_members = Facet::input_memberships(originals, b)?;",
                    "    let input_members = Facet::input_memberships(originals, b)?;",
                )?;
                replace_once(
                    &mut current,
                    "    // Both authenticated identity sets have reached their last use. Their\n    // original geometry/style records remain admitted for all later phases.\n    input_members -= InputIdentityMaps { ids, owners }.release(b);\n",
                    "",
                )?;
            }
            let suffix = format!("\n#[cfg(test)]\n#[path = \"{module}.rs\"]\nmod {module};\n");
            current = current
                .strip_suffix(&suffix)
                .ok_or("test module declaration")?
                .to_owned();
            eq(&current, &self.original(id, "src/certificate.rs")?, stage)?;
            eq(&current, &self.prior(stage, CERT)?, stage)?;
        }
        let mut current = current
            .strip_prefix("#[path = \"sections.rs\"]\nmod sections;\n\n")
            .ok_or("section module")?
            .to_string();
        let end = "        drop(barriers);";
        let old = before(
            from(
                &baseline,
                "        let (barriers, coplanar) = b.with_retained(originals.len()",
            )?,
            end,
        )?;
        let new = before(
            from(
                &current,
                "        let (barriers, coplanar, sections) = b.with_retained(16,",
            )?,
            end,
        )?
        .to_owned();
        replace_once(&mut current, &new, old)?;
        eq(
            &current.replace("    #[cfg(test)]\n    fn candidates(", "    fn candidates("),
            &baseline,
            "section collection",
        )?;
        let sections = self.at("spatial-index", "sections.rs")?;
        let winner = "    let mut winner = face.id();";
        same(
            before(from(&sections, winner)?, "\n}\n")?,
            before(from(&baseline, winner)?, "\n}\n")?,
            "tie breaking",
        )?;
        let rev = "9a9f13c9758ab3523f7dde5968daa4f957eacac1";
        let old = self.original(rev, "src/sections.rs")?;
        eq(
            &self.prior("section-collection", "sections.rs")?,
            &format!("{}\n", before(&old, "#[cfg(test)]")?.trim_end()),
            "sections",
        )?;
        prefix_tests(&old, &sections)?;
        eq(
            &self.source("section_tests.rs")?,
            &self.original(rev, "src/section_tests.rs")?,
            "section tests",
        )?;
        same(
            &strip(&self.at("live-runs", ARR)?)?,
            &self.original(rev, "src/section_arrangement.rs")?,
            "section geometry",
        )?;
        for sig in [
            "fn meets_outward_plane(",
            "fn outward_candidates(",
            "fn limiting_segment(",
            "pub(super) fn build(",
            "fn build_admitted(",
            "pub(super) fn occupied(",
            "pub(super) fn memberships(",
            "pub(super) fn fields_visible(",
        ] {
            eq(body(&sections, sig)?, body(&old, sig)?, sig)?;
        }
        Ok(())
    }
}
