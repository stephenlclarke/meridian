//! Check the three test-only corrections independently of the source inverses.
use super::*;

fn names(text: &str) -> Vec<&str> {
    TEST.captures_iter(text)
        .filter_map(|m| m.get(1).map(|name| name.as_str()))
        .collect()
}
fn assertions(value: &str) -> Result<Vec<String>> {
    Regex::new(r"\bassert(?:_eq|_ne)?!\(")?
        .find_iter(value)
        .map(|m| {
            let open = m.end() - 1;
            let end = open + delimiter(&value[open..], '(', ')')?;
            Ok(normal(&value[m.start()..=end]))
        })
        .collect()
}
fn requires(value: &str, terms: &[&str]) -> Result<()> {
    for term in terms {
        check(value.contains(term), term)?;
    }
    Ok(())
}
impl Audit<'_> {
    pub(super) fn assertions(&self) -> Result<()> {
        self.convex()?;
        self.refusals()?;
        self.leaf_assertions()?;
        let current = self.source("source.rs")?;
        let old = self.prior("section-control", "source.rs")?;
        eq(
            body(&current, "pub(crate) fn section(")?,
            body(&old, "pub(crate) fn section(")?,
            "section price and guard",
        )?;
        let prod = before(&current, "    #[cfg(test)]\n    pub(crate) fn section(")?;
        for re in [r"\badd\b", r"\bscale\b"] {
            check(Regex::new(re)?.find_iter(&current).count() == 2, re)?;
        }
        requires(
            prod,
            &[
                "use crate::exact::{axis, checked, cross, dot, orient, point, project, sub};",
                "&sub(",
            ],
        )?;
        check(
            !current.contains("#[allow") && !current.contains("#[expect"),
            "suppressed section guard",
        )
    }
    fn convex(&self) -> Result<()> {
        let stage = "face-contact";
        let inverse: BTreeMap<String, Vec<Edit>> =
            serde_json::from_slice(&edit_file(self.base, "face-contact-correction")?)?;
        check(inverse.len() == 2, "face contact edit set")?;
        for file in ["convex_sections.rs", "convex_section_tests.rs"] {
            let corrected = self.at("separated-sections", file)?;
            let expected = self.prior(stage, file)?;
            eq(
                &invert(&corrected, inverse.get(file).ok_or("missing correction")?)?,
                &expected,
                "face contact inverse",
            )?;
            if file == "convex_sections.rs" {
                check(expected.matches("integer").count() == 1, "integer import")?;
                eq(
                    &corrected,
                    &expected.replacen("Rational, integer", "Rational", 1),
                    "production contact geometry",
                )?;
            }
        }
        let old = self.prior(stage, "convex_section_tests.rs")?;
        let current = self.source("convex_section_tests.rs")?;
        check(
            names(&current).len() == 5 && names(&current).get(..4) == Some(names(&old).as_slice()),
            "original contact tests",
        )?;
        for name in names(&old) {
            let sig = format!("fn {name}(");
            let new = body(&current, &sig)?;
            check(assertions(body(&old, &sig)?)? == assertions(new)?, name)?;
            requires(new, &["failure_context(", "\"case-return\""])?;
        }
        let helper = body(&current, "fn failure_context<T>(")?;
        requires(
            helper,
            &[
                "run: impl FnOnce() -> Result<T, Failure>",
                "match run()",
                "Err(failure)",
                "Ok(value) => Ok(value)",
                "CONVEX_SECTION_FAILURE fixture={fixture} lane={lane}",
            ],
        )?;
        check(
            helper.matches("Err(failure)").count() == 2,
            "error propagation",
        )?;
        let neighbour = normal(body(&current, "fn face_neighbour(")?);
        requires(
            &neighbour,
            &[
                "cube(0,8,1,0)?",
                "vertex.point[0]+=integer(8);",
                "vertex.uv[0]+=integer(8);",
            ],
        )?;
        check(
            neighbour.matches("vertex.point[").count() == 1
                && neighbour.matches("vertex.uv[").count() == 1,
            "neighbour translations",
        )?;
        requires(
            &normal(body(
                &current,
                "fn convex_section_rows_preserve_complete_publisher_fields_contacts_and_volume(",
            )?),
            &[
                "_=>face_neighbour()?,",
                "failure_context(label,\"reference-publisher\",||{",
                "failure_context(label,\"candidate-publisher\",||{",
            ],
        )?;
        requires(
            &normal(body(
                &current,
                "fn corner_touch_retains_independent_reference_and_candidate_contact_star_refusals(",
            )?),
            &[
                "letmutoriginals=cube(0,8,0,0)?;originals.extend(cube(8,16,1,0)?);",
                "corner_refusal(\"reference-publisher\",reference)",
                "corner_refusal(\"candidate-publisher\",candidate)",
                "failure.kind,FailureKind::UncertifiedContact",
                "failure.source,Some(SourceId{component:1,facet:11})",
                "failure.detail,\"disconnectedcontact-starlink\"",
            ],
        )?;
        requires(
            &normal(body(&current, "fn corner_refusal<T>(")?),
            &["Err(failure)=>failure", "Ok(_)=>panic!"],
        )?;
        check(
            ![".unwrap", ".expect", "#[allow"]
                .iter()
                .any(|s| current.contains(s)),
            "suppressed contact failure",
        )
    }
    fn refusals(&self) -> Result<()> {
        let old = self.prior("source-work-refusal", "source_work_tests.rs")?;
        let new = self.source("source_work_tests.rs")?;
        let helper = body(&new, "fn checked_failure<T>(")?;
        same(
            helper,
            "fn checked_failure<T>(result: Result<T, Failure>) -> Failure { match result { Err(failure) => failure, Ok(_) => panic!(\"unexpected success in refusal assertion\"), } }",
            "failure must refuse every success",
        )?;
        check(
            ![".unwrap_err(", ".expect_err(", "#[allow"]
                .iter()
                .any(|s| new.contains(s)),
            "invalid refusal wrapper",
        )?;
        check(
            names(&new) == names(&old) && names(&new).len() == 4,
            "refusal tests",
        )?;
        let mut text = new.replacen(helper, "", 1);
        let mut calls = Regex::new(r"\bchecked_failure\(")?
            .find_iter(&text)
            .map(|m| m.start())
            .collect::<Vec<_>>();
        check(
            calls.len() == 7 && old.matches(".unwrap_err()").count() == 7,
            "seven refusal checks",
        )?;
        while let Some(at) = calls.pop() {
            let open = at + "checked_failure".len();
            let end = open + delimiter(&text[open..], '(', ')')?;
            let expr = format!("{}.unwrap_err()", &text[open + 1..end]);
            text.replace_range(at..=end, &expr);
        }
        same(&old, &text, "source work refusal assertions")
    }
    fn leaf_assertions(&self) -> Result<()> {
        let source = self.source("exact_leaf_tests.rs")?;
        eq(
            &self.prior("exact-leaf", "vertex_distances.rs")?,
            &self.original(
                "82a79090e3c4d2160e0046f72d3fa8a01c6a46fe",
                "src/vertex_distances.rs",
            )?,
            "parent cache",
        )?;
        check(source.contains("#[path = \"../fixtures/exact-leaf-reference/before-vertex_distances.rs\"]\nmod parent_distance_cache;"),"independent vertex distances")?;
        let batch = body(
            &source,
            "fn exact_leaf_eligibility_preserves_joint_results_and_reduces_complete_batch_work(",
        )?;
        check(
            batch.matches("Facet::input_memberships(").count() == 2
                && batch.matches("Bounds::for_facet(").count() == 2,
            "independent memberships and bounds",
        )?;
        super::controls::ordered(
            batch,
            &[
                "drop(parent_cache);",
                "assert!(new.operations() < old.operations());",
            ],
        )?;
        let cavity = body(
            &source,
            "fn exact_leaf_uncertified_cavity_publisher_exercises_joint_dispatch_and_preserves_all_outputs(",
        )?;
        requires(
            &normal(batch),
            &[
                "parent_distance_cache::VertexDistances::build(",
                "parent_cache.plane(",
                "parent_plane.section(",
                "old_index.collection_candidates(",
                "new_index.collection_cached(",
                "letmutoracle=Budget::new",
                "joint_section_source(",
                "assert_eq!(actual,expected);",
                "assert_eq!(expected,uncached);",
                "assert!(new.operations()<old.operations());",
                "drop(parent_cache);",
                "drop_cache(cache,&mutnew);",
                "old.release(3*originals.len());",
                "new.release(3*originals.len());",
            ],
        )?;
        requires(
            &normal(cavity),
            &[
                "shell_cube(0,8)?",
                "shell_cube(2,6)?",
                "vertices.swap(1,2);",
                "assert_eq!(originals.len(),280);",
                "vec![1,2,3,4]",
                "assert!(!rows.contains(0,&mutprecondition)?);",
                "assert!(finite.meets(&cavity.bounds,&mutprecondition)?);",
                "reference_exact_leaf_publisher(",
                "assert_eq!(actual.triangles(),expected.triangles());",
                "assert_eq!(actual.witnesses(),expected.witnesses());",
                "integer(1360)/integer(3)",
                "assert_eq!(new.retained_memberships(),old.retained_memberships());",
            ],
        )?;
        Ok(())
    }
}
