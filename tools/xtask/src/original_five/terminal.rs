use super::*;
const NAMES: [&str; 5] = [
    "bound_original_decode",
    "original_construction",
    "source_and_affine_fields",
    "complete_facet_certificates",
    "closed_topology_and_limits",
];
const COUNTS: [&str; 4] = ["bodiesPass", "bodiesRefused", "bodiesFail", "bodiesUnrun"];
fn n(v: &Value, k: &str) -> Result<u128> {
    Ok(v[k]
        .as_u64()
        .ok_or_else(|| format!("missing integer {k}"))? as u128)
}
fn failure(r: &Value, refusal: bool, total: u128) -> Result<()> {
    let f = &r["failure"];
    let kind = string(&f["kind"])?;
    let guard = match kind {
        "Storage" | "Operations" | "TriangleLimit" | "Rational" => true,
        "InvalidInput" | "Degenerate" | "ConflictingFields" | "NonManifold"
        | "UncertifiedContact" | "InvalidWitness" => false,
        _ => return Err("unrecognised failure".into()),
    };
    ensure(
        refusal == guard
            && n(f, "operationsAtRefusal")? == total
            && (total <= 2_000_000 || kind == "Operations"),
        "failure classification",
    )?;
    if !matches!(kind, "Storage" | "Operations") {
        return Ok(());
    }
    let b = &r["budgetRejection"];
    let limits = &b["activeLimits"];
    ensure(
        b["kind"] == kind && b["source"] == f["source"] && b.get("source").is_some(),
        "rejection identity",
    )?;
    let base = n(b, "operationBase")?;
    let offset = n(b, "storageBase")?;
    let before = n(b, "operationsBefore")?;
    let after = n(b, "operationsAfter")?;
    let attempt = n(b, "attemptedOperations")?;
    let retained = n(b, "retainedBeforeCleanup")?;
    let scratch = n(b, "attemptedScratch")?;
    let ops = n(limits, "operations")?;
    let storage = n(limits, "storageMemberships")?;
    ensure(
        base + ops == 2_000_000
            && offset + storage == 100_000
            && base + after == total
            && retained <= storage
            && offset + retained <= n(r, "peakAdmittedReservationMemberships")?,
        "invalid rejection snapshot",
    )?;
    if kind == "Operations" {
        ensure(
            before <= ops && ops < after && after == before + attempt && scratch == 0,
            "invalid operation refusal",
        )
    } else {
        let need = n(b, "requiredMemberships")?;
        ensure(
            need == retained + scratch
                && need > storage
                && before == after
                && attempt == 0
                && before <= ops
                && n(r, "peakStorageMemberships")? >= offset + need,
            "invalid storage refusal",
        )
    }
}
pub(super) fn validate(t: &Value, code: i32) -> Result<()> {
    let rows = array(&t["cases"])?;
    ensure(
        rows.len() == 5
            && t["declaredBodies"] == 25
            && t["all171Accepted"] == false
            && t["nativeAcceptance"] == false,
        "whole-five scope",
    )?;
    let pins = original()?;
    let mut counts = [0u64; 4];
    for (i, r) in rows.iter().enumerate() {
        let bodies = array(&r["bodies"])?;
        ensure(
            r["id"] == IDS[i]
                && bodies.len() == 5
                && r["limits"]
                    == json!({"operations":2000000,"storageMemberships":100000,"rationalBits":4096,"triangles":512}),
            "case scope",
        )?;
        let mut total = 0;
        let mut peak = 0;
        let mut failed = false;
        for (body, name) in bodies.iter().zip(NAMES) {
            ensure(
                body["name"] == name
                    && body["sourceAsset"] == IDS[i]
                    && body["sourceInputSHA256"] == pins[i]["exportSHA256"],
                "body mismatch",
            )?;
            let st = ["PASS", "REFUSED", "FAIL", "UNRUN"]
                .iter()
                .position(|&s| body["status"] == s)
                .ok_or("body status")?;
            counts[st] += 1;
            ensure(failed == (st == 3), "dependency order")?;
            if failed {
                ensure(
                    ["chargedOperationDelta", "peakStorageAtBodyTerminal"]
                        .iter()
                        .all(|k| body.get(*k) == Some(&Value::Null)),
                    "unrun measurements",
                )?;
                continue;
            }
            total += n(body, "chargedOperationDelta")?;
            peak = peak.max(n(body, "peakStorageAtBodyTerminal")?);
            if st == 0 {
                ensure(total <= 2_000_000 && peak <= 100_000, "body resource limit")?
            } else {
                failure(r, st == 1, total)?;
                failed = true
            }
        }
        let admitted = n(r, "peakAdmittedReservationMemberships")?;
        ensure(
            r["failure"].is_null() != failed
                && n(r, "operations")? == total
                && r["completeCandidateReturned"] == (bodies[1]["status"] == "PASS")
                && r["allCandidateChecksPassed"] == !failed
                && r["fleetAdmission"] == false,
            "case summary",
        )?;
        ensure(
            n(r, "retainedBudgetMembershipsAtTerminal")? <= admitted
                && admitted <= peak.min(100_000)
                && peak == n(r, "peakStorageMemberships")?
                && (peak <= 100_000 || r["failure"]["kind"] == "Storage"),
            "storage accounting",
        )?;
    }
    for (k, expected) in COUNTS.into_iter().zip(counts) {
        ensure(t[k] == expected, "body totals")?;
    }
    let complete = counts[0] == 25;
    ensure(
        code == i32::from(!complete)
            && t["status"]
                == if complete {
                    "COMPLETE_RUST_CANDIDATES_CHECKED"
                } else {
                    "ORIGINAL_GEOMETRY_BLOCKERS_RETAINED"
                },
        "terminal status",
    )
}
