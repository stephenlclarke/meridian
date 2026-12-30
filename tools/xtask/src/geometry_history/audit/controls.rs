//! Recreate compiled reference publishers, then compare the original bodies,
//! dispatch order and bookkeeping separately from whole-file inversions.
use super::*;
mod distances;
const CERT: &str = "certificate.rs";
const ARR: &str = "section_arrangement.rs";
const SECTIONS: &str = "sections.rs";
const ROWS: &str = "convex_sections.rs";
const SPATIAL: &str = "spatial_index.rs";
const MAIN: &str = "fn reconstruct_records(";
const ACCOUNTED: &str = "pub(crate) fn build_accounted<F>(";
pub(super) fn ordered(mut raw: &str, steps: &[&str]) -> Result<()> {
    for step in steps {
        raw = raw
            .split_once(step)
            .ok_or_else(|| format!("missing or misplaced {step}"))?
            .1;
    }
    Ok(())
}
fn bodies(a: &str, b: &str, signatures: &[&str]) -> Result<()> {
    for sig in signatures {
        eq(body(a, sig)?, body(b, sig)?, sig)?;
    }
    Ok(())
}
fn swap(s: &mut String, old: &str, start: &str, previous: &str, end: &str) -> Result<()> {
    let from_old = before(from(old, previous)?, end)?;
    let replace = before(from(s, start)?, end)?.to_owned();
    replace_once(s, &replace, from_old)
}
impl Audit<'_> {
    pub(super) fn controls(&self) -> Result<()> {
        self.publishers()?;
        self.runs()?;
        self.bookkeeping()?;
        self.indexes()?;
        self.rows()?;
        self.distances()?;
        Ok(())
    }
    fn publishers(&self) -> Result<()> {
        for (stage, new) in [
            ("exact-leaf", "exact_leaf_publisher"),
            ("vertex-distances", "vertex_distance_publisher"),
            ("separated-sections", "separated_section_publisher"),
            ("cell-index", "cell_index_publisher"),
            ("convex-sections", "convex_sections_publisher"),
            ("source-work", "source_work_publisher"),
            ("strict-interior", "reconstruct_records"),
        ] {
            let raw = format!("{}\n", body(&self.prior(stage, CERT)?, MAIN)?);
            let stem = if stage == "strict-interior" {
                "reconstruct"
            } else {
                "publisher"
            };
            eq(
                &self.fixture(stage, &format!("{stem}-control.rs.txt"))?,
                &raw,
                stage,
            )?;
            let mut compiled = raw.replacen(MAIN, &format!("fn reference_{new}("), 1);
            if stage == "exact-leaf" {
                replace_once(
                    &mut compiled,
                    "sections::Frame::collect_cached(",
                    "sections::Frame::collect_cached_control(",
                )?;
            }
            eq(
                &self.fixture(stage, &format!("compiled-{stem}-control.rs"))?,
                &compiled,
                stage,
            )?;
        }
        Ok(())
    }
    fn runs(&self) -> Result<()> {
        let origin = self.prior("live-runs", ARR)?;
        let actual = self.source(ARR)?;
        let clean = origin
            .lines()
            .filter(|s| !s.starts_with("//!"))
            .map(|s| format!("{s}\n"))
            .collect::<String>()
            .replacen(
                "fn build_accounted<F>(",
                "fn build_live_runs_reference<F>(",
                1,
            );
        eq(
            &clean,
            &self.fixture("live-runs", "compiled-arrangement-control.rs")?,
            "arrangement control",
        )?;
        let comments = Regex::new(r"//[^\n]*")?;
        for sig in ["fn extend(", "fn finish("] {
            let mut restored = body(&actual, sig)?
                .replace("    members: &mut usize,\n", "")
                .lines()
                .filter(|s| !matches!(s.trim(), "*members += 1;" | "*members -= 1;"))
                .collect::<Vec<_>>()
                .join("\n");
            if sig == "fn finish(" {
                let prefix = "result.dedup_by";
                let start = restored.find(prefix).ok_or("missing deduplication")?;
                let open = start + prefix.len();
                let end = open + delimiter(&restored[open..], '(', ')')? + 2;
                restored.replace_range(start..end, "result.dedup();");
            }
            same(
                &comments.replace_all(&restored, ""),
                &comments.replace_all(body(&origin, sig)?, ""),
                sig,
            )?;
        }
        for (stage, new) in [
            ("live-overlap", "frozen_collection_candidates"),
            ("proved-visits", "owner_inheritance_reference"),
        ] {
            let old = self.prior(stage, SECTIONS)?;
            let raw = format!(
                "{}\n",
                before(
                    from(
                        &old,
                        "impl FacetBoundsIndex {\n    fn collection_candidates("
                    )?,
                    "type JointSection"
                )?
                .trim()
            );
            eq(
                &raw,
                &self.fixture(stage, "collection-control.rs.txt")?,
                stage,
            )?;
            eq(
                &raw.replacen("fn collection_candidates(", &format!("fn {new}("), 1),
                &self.fixture(stage, "compiled-collection-control.rs")?,
                stage,
            )?;
        }
        let old = self.prior("proved-visits", ARR)?;
        let raw = format!("{}\n{}\n", body(&old, "fn key(")?, body(&old, "fn clip(")?);
        eq(
            &raw,
            &self.fixture("proved-visits", "clip-control.rs.txt")?,
            "clip",
        )?;
        eq(
            &raw.replacen("fn key(", "fn frozen_key(", 1)
                .replacen("fn clip(", "fn frozen_clip(", 1)
                .replacen("Some(key(result))", "Some(frozen_key(result))", 1),
            &self.fixture("proved-visits", "compiled-clip-control.rs")?,
            "clip control",
        )?;
        bodies(
            &self.prior("parity-index", SECTIONS)?,
            &self.source(SECTIONS)?,
            &["pub(super) fn occupied(", "fn crosses("],
        )
    }
    fn bookkeeping(&self) -> Result<()> {
        let mut source = self.at("source-work", "strict_interior.rs")?;
        for (a, b) in [
            (
                "                b.retain(6)?;\n                log_cost(groups.len(), b)?;\n                groups.insert",
                "                b.retain(6)?;\n                groups.insert",
            ),
            (
                "        for (id, (bounds, faces)) in groups {\n            b.step(1)?;\n            let group_members",
                "        for (id, (bounds, faces)) in groups {\n            let group_members",
            ),
            (
                "            // Necessary strict box containment; equality cannot be interior.\n            b.step(1)?;\n            if !(0..3)",
                "            // Necessary strict box containment; equality cannot be interior.\n            if !(0..3)",
            ),
        ] {
            replace_once(&mut source, a, b)?;
        }
        eq(
            &source,
            &self.prior("interior-accounting", "strict_interior.rs")?,
            "interior accounting",
        )?;
        check(
            self.source("strict_interior_tests.rs")?
                .starts_with(&self.prior("interior-accounting", "strict_interior_tests.rs")?),
            "old accounting tests",
        )?;
        let old = self.prior("source-work", ARR)?;
        let current = self.source(ARR)?;
        bodies(&old, &current, &["fn clip("])?;
        let baseline = body(&old, ACCOUNTED)?;
        let mut common = body(&current, "fn build_mode<F>(")?.to_owned();
        swap(
            &mut common,
            baseline,
            "        for (ordinal, segment) in",
            "        for segment in",
            "                b.state([",
        )?;
        eq(
            &common.replacen("fn build_mode<F>(", ACCOUNTED, 1).replacen(
                "        reuse: bool,\n",
                "",
                1,
            ),
            baseline,
            "accounting costs",
        )?;
        for (sig, mode) in [(ACCOUNTED, false), ("pub(crate) fn build_source<F>(", true)] {
            check(
                body(&current, sig)?.contains(&format!(
                    "Self::build_mode(domain, barriers, b, visible, {mode})"
                )),
                sig,
            )?;
        }
        let certificate = self.at("convex-sections", CERT)?;
        let main = body(&certificate, MAIN)?;
        ordered(
            main,
            &[
                "audit_original_sheets(",
                "InteriorCertificates::build(",
                "collect_certified(",
            ],
        )?;
        ordered(main, &["strictly_covers(", "let mut domain ="])?;
        check(
            main.contains("Arrangement::build_source(")
                && !main.contains("build_spatial(")
                && !main.contains("FacetBoundsIndex::spatial_memberships("),
            "spatial withdrawal",
        )?;
        bodies(
            &self.prior("strict-interior", SPATIAL)?,
            &self.at("convex-sections", SPATIAL)?,
            &[
                "fn spatial_memberships(",
                "fn build_spatial(",
                "fn spatial_range(",
                "fn sort_range(",
                "fn source_ordinal(",
                "fn source_order<",
            ],
        )
    }
    fn indexes(&self) -> Result<()> {
        let old = self.prior("spatial-index", CERT)?;
        let current = self.source(CERT)?;
        same(
            &body(&current, "fn build(")?.replace("order: None,", ""),
            body(&old, "fn build(")?,
            "index metadata",
        )?;
        bodies(
            &current,
            &old,
            &[
                "fn build_range(",
                "fn memberships(",
                "fn stack_members(",
                "fn node_limit(",
                "fn meets(",
                "fn ray_may_meet(",
                "fn ray_intersects(",
            ],
        )?;
        let old = self.prior("cell-index", CERT)?;
        let current = self.at("separated-sections", CERT)?;
        let restored = body(&current, MAIN)?
            .replacen(
                "FacetBoundsIndex::cell_memberships(originals.len())",
                "FacetBoundsIndex::memberships(originals.len())",
                1,
            )
            .replacen(
                "FacetBoundsIndex::build_cells(originals, b)",
                "FacetBoundsIndex::build(originals, b)",
                1,
            );
        eq(&restored, body(&old, MAIN)?, "cell constructor")?;
        let base = [
            "fn build(",
            "fn build_range(",
            "fn memberships(",
            "fn query_ray(",
            "fn ray_intersections(",
        ];
        bodies(&current, &old, &base)?;
        bodies(&current, &old, &["fn candidates("])?;
        let ranges = self.prior("cell-index", SPATIAL)?;
        let expected = body(&ranges, "fn spatial_range(")?
            .replacen("fn spatial_range(", "fn cell_range(", 1)
            .replace("        scratch: &mut [usize],\n", "")
            .replace(
                "            self.sort_range(start, end, depth % 3, scratch, b)?;\n",
                "",
            )
            .replace(
                "self.spatial_range(originals, start, middle, depth + 1, scratch, b)?",
                "self.cell_range(originals, start, middle, depth + 1, b)?",
            )
            .replace(
                "self.spatial_range(originals, middle, end, depth + 1, scratch, b)?",
                "self.cell_range(originals, middle, end, depth + 1, b)?",
            );
        eq(
            &expected,
            body(&self.source("cell_index.rs")?, "fn cell_range(")?,
            "cell range",
        )?;
        let prior = self.prior("separated-sections", CERT)?;
        let after = self.at("vertex-distances", CERT)?;
        bodies(&prior, &after, &base)?;
        let main = body(&after, MAIN)?;
        check(
            !main.contains("build_cells(")
                && !main.contains("cell_memberships(")
                && after.contains("#[cfg(test)]\n#[path = \"cell_index.rs\"]"),
            "cell index withdrawal",
        )?;
        let expected = body(&prior, MAIN)?
            .replacen(
                "FacetBoundsIndex::cell_memberships(",
                "FacetBoundsIndex::memberships(",
                1,
            )
            .replacen(
                "FacetBoundsIndex::build_cells(",
                "FacetBoundsIndex::build(",
                1,
            );
        same(
            &main
                .replacen("Rows::build_separating(", "Rows::build(", 1)
                .replacen("Frame::collect_separating(", "Frame::collect_rows(", 1)
                .replacen("rows.occupied_facet(", "rows.occupied(", 1),
            &expected,
            "separated sections",
        )
    }
    fn rows(&self) -> Result<()> {
        let sections = self.source(SECTIONS)?;
        for stage in ["convex-sections", "separated-sections"] {
            bodies(
                &sections,
                &self.prior(stage, SECTIONS)?,
                &[
                    "fn joint_section(",
                    "pub(super) fn occupied(",
                    "fn crosses(",
                    "pub(super) fn fields_visible(",
                    "fn collection_with_support(",
                ],
            )?;
        }
        bodies(
            &sections,
            &self.prior("separated-sections", SECTIONS)?,
            &["fn collect_rows_admitted<", "pub(super) fn collect_rows<"],
        )?;
        let rows = self.source(ROWS)?;
        let old = self.prior("separated-sections", ROWS)?;
        for sig in [
            "pub(super) fn build(",
            "fn build_admitted(",
            "pub(super) fn occupied(",
        ] {
            eq(
                &normal(body(&rows, sig)?).replace("separated:false,", ""),
                &normal(body(&old, sig)?),
                sig,
            )?;
        }
        bodies(
            &self.source(CERT)?,
            &self.prior("convex-sections", CERT)?,
            &["fn candidates("],
        )?;
        let sig = "fn collect_admitted<";
        let old = self.prior("convex-sections", SECTIONS)?;
        bodies(&sections, &old, &[sig])?;
        let old = body(&old, sig)?;
        let mut updated = body(&sections, "fn collect_rows_admitted<")?
            .replacen("fn collect_rows_admitted<", sig, 1)
            .replace(
                "rows: &super::convex_sections::Rows,",
                "certificates: Option<&super::strict_interior::InteriorCertificates<'_>>,",
            )
            .replacen(
                "if finite.meets(&group.bounds, b)? && !rows.contains(*owner, b)? {",
                "if finite.meets(&group.bounds, b)? {",
                1,
            );
        swap(
            &mut updated,
            old,
            "            let candidates =",
            "            let candidates =",
            "            for (ordinal, physical, outward)",
        )?;
        same(&updated, old, "collector prices and rollback")?;
        let cert = self.at("cell-index", CERT)?;
        let main = body(&cert, MAIN)?;
        ordered(
            main,
            &[
                "audit_original_sheets(",
                "InteriorCertificates::build_sections(",
                "Rows::build(",
                "collect_rows(",
            ],
        )?;
        ordered(
            main,
            &["drop(rows);", "let arrangement = arrangement_result?;"],
        )
    }
}
