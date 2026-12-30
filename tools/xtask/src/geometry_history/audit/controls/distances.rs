//! Reproduce the cached kernel from the original collector without changing
//! the physical predicates, owner tests or order of source candidates.
use super::*;
const JOINT: &str = "fn joint_section_source_admitted(";
const DISTANCES: &str = "fn joint_section_distances_admitted(";
const SUPPORT: &str = "fn collection_with_support(";
const CACHE: &str = "fn collect_cached_admitted<'a>(";
const SECTION: &str = "pub(in crate::certificate) fn section(";
impl Audit<'_> {
    pub(super) fn distances(&self) -> Result<()> {
        let current = self.at("exact-leaf", SECTIONS)?;
        let dispatch = self.prior("vertex-dispatch", SECTIONS)?;
        for sig in ["fn collection_candidates(", SUPPORT] {
            bodies(&current, &dispatch, &[sig])?;
            check(
                !current.contains(&format!("    #[cfg(test)]\n    {sig}")),
                sig,
            )?;
        }
        bodies(&current, &dispatch, &["fn collect_cached_admitted<"])?;
        let old = self.prior("vertex-distances", SECTIONS)?;
        bodies(
            &current,
            &old,
            &[
                JOINT,
                "pub(super) fn joint_section_source(",
                "fn collect_separating_admitted<",
                "pub(super) fn collect_separating<",
                "fn collect_rows_admitted<",
                "pub(super) fn occupied(",
                "fn crosses(",
                "pub(super) fn fields_visible(",
            ],
        )?;
        let mut kernel = body(&old, JOINT)?.replacen(JOINT, DISTANCES, 1).replacen(
            "    b: &mut Budget,\n",
            "    distances: [&crate::Rational; 3],\n    b: &mut Budget,\n",
            1,
        );
        let start = before(
            from(&kernel, "    let mut distances =")?,
            "    if distances.iter()",
        )?
        .to_owned();
        replace_once(&mut kernel, &start, "")?;
        let kernel = kernel
            .replace(
                "distances.iter().all(Zero::is_zero)",
                "distances.iter().all(|v| v.is_zero())",
            )
            .replace(
                "&distances[i] / (&distances[i] - &distances[j])",
                "distances[i] / (distances[i] - distances[j])",
            );
        same(body(&current, DISTANCES)?, &kernel, "distance kernel")?;
        let mut copied = body(&current, CACHE)?.replacen(
            "fn collect_cached_admitted<",
            "fn collect_rows_admitted<",
            1,
        );
        let expected = body(&old, "fn collect_rows_admitted<'a>(")?;
        swap(
            &mut copied,
            expected,
            "        source:",
            "        originals:",
            "    ) ->",
        )?;
        let init = before(
            from(&copied, "        let originals =")?,
            "        b.retain(24)?;",
        )?
        .to_owned();
        replace_once(&mut copied, &init, "")?;
        replace_once(
            &mut copied,
            "plane.section(ordinal, physical, outward, b)?",
            "joint_section(face, other, physical, outward, b)?",
        )?;
        same(&copied, expected, "cached collector")?;
        let mut rows = self.source(ROWS)?;
        for sig in [
            "    pub(super) fn build(",
            "    fn build_admitted(",
            "    pub(super) fn occupied(",
        ] {
            rows = rows.replacen(sig, &format!("    #[cfg(test)]\n{sig}"), 1);
        }
        eq(&rows, &self.prior("vertex-distances", ROWS)?, "row gates")?;
        let cert = self.source(CERT)?;
        let main = body(&cert, MAIN)?;
        ordered(
            main,
            &[
                "drop(vertex_distances);",
                "drop(interior);",
                "drop(owner_bounds);",
            ],
        )?;
        check(
            !main.contains("FacetBoundsIndex::build_cells("),
            "obsolete cell index",
        )?;
        self.leaf()
    }
    fn leaf(&self) -> Result<()> {
        let old = self.prior("exact-leaf", SECTIONS)?;
        let current = self.source(SECTIONS)?;
        bodies(
            &old,
            &current,
            &["fn collection_candidates(", SUPPORT, DISTANCES, JOINT],
        )?;
        for signature in ["pub(super) fn collect_cached<'a>(", CACHE] {
            let control = signature.replace("collect_cached", "collect_cached_control");
            eq(
                &body(&current, &control)?.replace("collect_cached_control", "collect_cached"),
                body(&old, signature)?,
                signature,
            )?;
        }
        let mut query = body(&old, SUPPORT)?
            .replacen(SUPPORT, "fn collection_cached(", 1)
            .replacen(
                "        certificates: Option<&super::strict_interior::InteriorCertificates<'_>>,",
                "        distances: &mut vertex_distances::Plane<'_, '_, '_>,",
                1,
            )
            .replacen(
                "Self::stack_members(self.facets.len()) + 8",
                "Self::stack_members(self.facets.len()) + 16",
                1,
            );
        let prune = before(
            from(&query, "            // Axis-aligned")?,
            "            // Four fields",
        )?
        .to_owned();
        replace_once(&mut query, &prune, "")?;
        replace_once(
            &mut query,
            "                        if empty_own && owner == face.id().component {
                            false
                        } else {
                            log_cost(owners.len(), b)?;
                            owners.contains_key(&owner)
                        }",
            "log_cost(owners.len(), b)?; owners.contains_key(&owner)",
        )?;
        replace_once(
            &mut query,
            "if outward_possible
                            && !(empty_own
                                && originals[ordinal].id().component == face.id().component)
                        {",
            "if outward_possible {",
        )?;
        replace_once(
            &mut query,
            "owner_allowed && plane.meets(bounds, b)?",
            "owner_allowed && b.with_retained(96, |b| distances.outward(ordinal, b))?",
        )?;
        same(
            body(&current, "fn collection_cached(")?,
            &query,
            "leaf traversal",
        )?;
        same(
            &body(&current, CACHE)?.replace(
                "index.collection_cached(face, finite, &frame.owners, originals, &mut plane, b)?",
                "index.collection_candidates(face, finite, &frame.owners, originals, b)?",
            ),
            body(&old, CACHE)?,
            "leaf candidate order",
        )?;
        let old = self.prior("exact-leaf", "vertex_distances.rs")?;
        let new = self.source("vertex_distances.rs")?;
        let section = body(&old, SECTION)?;
        let init = before(
            from(section, "        let originals:")?,
            "        let face = self.face;",
        )?;
        let prepare = format!(
            "fn prepare(&mut self, ordinal: usize, b: &mut Budget) -> Result<[usize; 3], Failure> {{{init} Ok(ids) }}"
        );
        same(&prepare, body(&new, "fn prepare(")?, "leaf initialisation")?;
        same(&section.replacen(init,"let ids = self.prepare(ordinal, b)?; let originals: &'a [Facet] = self.cache.originals; let other = &originals[ordinal];",1),body(&new,SECTION)?,"leaf section")?;
        bodies(
            &old,
            &new,
            &[
                "pub(in crate::certificate) fn build(",
                "fn build_admitted(",
                "pub(in crate::certificate) fn plane<",
            ],
        )
    }
}
