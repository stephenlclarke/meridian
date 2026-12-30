//! Give each group separate LLVM counters. Reconcile every result with libtest.
use crate::*;
use std::{
    collections::BTreeSet,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

fn groups(list: &str) -> Result<Vec<Vec<&str>>> {
    let mut shared: [Vec<_>; 5] = std::array::from_fn(|_| Vec::new());
    let mut flights = Vec::new();
    let mut others = Vec::new();
    let mut unique = BTreeSet::new();
    for line in list.lines() {
        let name = line
            .strip_suffix(": test")
            .filter(|v| !v.is_empty())
            .ok_or("unexpected test inventory")?;
        if !unique.insert(name) {
            return Err("duplicate test".into());
        }
        let family = name
            .strip_prefix("flight::")
            .and_then(|s| s.split("::").next())
            .unwrap_or("");
        if name.ends_with("::original_clinic_ports_require_physical_entry_and_retain_the_current_visit_on_continue") {
            shared[2].push(name);
            continue;
        }
        // Each family shares an earned save through OnceLock. Every test
        // still restores its own World from the immutable bytes.
        match family {
            _ if name.starts_with("flight::modular::evacuation::")
                || name.ends_with(
                    "::earned_custody_rescue_delivers_two_people_and_original_record_once",
                )
                || name.ends_with(
                    "::near_capacity_warrant_relaunch_leaves_room_to_return_and_withdraw",
                ) =>
            {
                shared[3].push(name)
            }
            "missiles" if name.starts_with("flight::missiles::npc::join_tests::") => {
                flights.push(vec![name])
            }
            _ if name.starts_with("app::callback_tests::charter_journey::") => {
                flights.push(vec![name])
            }
            // The two 19409 journeys share a different Cedamar save from 19408.
            "cold_chain"
                if name.contains("::cedamar_donation_") || name.contains("::clinic_deadline_") =>
            {
                shared[4].push(name)
            }
            "cold_chain" => shared[0].push(name),
            "repair_loop" => shared[1].push(name),
            "mutual_contribution" => shared[2].push(name),
            "solar" | "modular" | "emp" | "mining" | "medusa_preview" => flights.push(vec![name]),
            _ => others.push(name),
        }
    }
    if unique.is_empty() {
        return Err("empty test inventory".into());
    }
    let priority = [
        "app::callback_tests::charter_journey::",
        "external_isolation_dry_contact",
        "flight::modular::evacuation::",
        "flight::cold_chain::",
        "flight::missiles::npc::join_tests::",
        "flight::repair_loop::",
        "flight::mutual_contribution::",
        "flight::ecm::local::",
        "flight::goshawk_validation::",
        "senn_permit_binds",
        "flight::mission::",
        // Start long mixed batches before the short, independent flights.
        "flight::navigation_trade::",
        "flight::modular::outlook::",
        "flight::combat::",
        "flight::damage::",
        "flight::xyzzy::",
        "flight::celestial::",
        "flight::ammunition::",
        "mule::tightness_tests::",
        "flight::modular::fuel_history::",
        "flight::modular::fuel_storage_tests::",
    ];
    let mut tasks: Vec<_> = shared
        .into_iter()
        .filter(|v| !v.is_empty())
        .chain(flights)
        .chain(others.chunks(12).map(|v| v.to_vec()))
        .collect();
    tasks.sort_by_key(|g| {
        priority
            .iter()
            .position(|token| g.iter().any(|s| s.contains(token)))
            .unwrap_or(priority.len())
    });
    Ok(tasks)
}

fn outcomes(result: &str, names: &[&str]) -> Result<usize> {
    let mut missing: BTreeSet<_> = names.iter().copied().collect();
    let mut passed = 0;
    let mut lines = result.lines();
    while let Some(line) = lines.next() {
        if let Some((name, status)) = line
            .strip_prefix("test ")
            .and_then(|s| s.split_once(" ... "))
        {
            if !missing.remove(name) {
                return Err("unexpected test result".into());
            }
            // With one test thread the outer test prints its name before
            // launching cold-reopen children and its own verdict afterwards.
            // A child's "test ... ok" cannot satisfy the outer test.
            let status = if status.is_empty() {
                lines
                    .find(|s| matches!(*s, "ok" | "FAILED"))
                    .ok_or("missing parent verdict")?
            } else {
                status
            };
            match status.split(',').next() {
                Some("ok") => passed += 1,
                Some("ignored") => (),
                _ => return Err("unexpected status".into()),
            }
        }
    }
    if !missing.is_empty() {
        return Err(format!("missing test results {missing:?}").into());
    }
    Ok(passed)
}

fn execute(suite: &str, binary: &str, names: &[&str]) -> Result<usize> {
    let start = Instant::now();
    let result = Command::new(binary)
        .args(["--test-threads=1", "--exact"])
        .args(names)
        .output()?;
    let text = String::from_utf8(result.stdout)?;
    println!(
        "{suite} group {:.2}s\n{}",
        start.elapsed().as_secs_f64(),
        text.trim_end()
    );
    if !result.status.success() {
        return Err(format!(
            "{suite} group failed ({}): {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    outcomes(&text, names)
}

pub fn run(args: &[String]) -> Result<()> {
    let (binary, rest) = args.split_first().ok_or("missing binary")?;
    let file = Path::new(binary)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let suite = match file.split_once('-') {
        Some(("meridian_core", _)) if rest.is_empty() => "Core",
        Some(("meridian_desktop", _)) if rest.is_empty() => "Desktop",
        _ => {
            use std::os::unix::process::CommandExt;
            return Err(Command::new(binary).args(rest).exec().into());
        }
    };
    if !env::var("LLVM_PROFILE_FILE")?.contains("%p") {
        return Err("independent profiles require process ID".into());
    }
    let list = Command::new(binary)
        .args(["--list", "--format", "terse"])
        .output()?;
    if !list.status.success() {
        return Err("test inventory failed".into());
    }
    let text = String::from_utf8(list.stdout)?;
    let tasks = groups(&text)?;
    let workers = std::thread::available_parallelism()?
        .get()
        .saturating_sub(2)
        .clamp(1, 16);
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let passed = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| -> Result<usize> {
                    let mut passed = 0;
                    while let Some(group) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
                        passed += execute(suite, binary, group)?;
                    }
                    Ok(passed)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| "test worker panicked")?)
            .sum::<Result<usize>>()
    })?;
    println!(
        "{suite} inventory: {passed} passed, {} ignored in {:.2}s with {workers} processes",
        text.lines().count() - passed,
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inventory() -> Result<()> {
        let tasks = groups(
            "flight::solar::a: test\nother: test\nflight::cold_chain::c: test\nflight::cold_chain::d: test\n",
        )?;
        assert_eq!(
            tasks,
            [
                vec!["flight::cold_chain::c", "flight::cold_chain::d"],
                vec!["flight::solar::a"],
                vec!["other"]
            ]
        );
        for input in ["", "a: test\na: test", "a: bench"] {
            assert!(groups(input).is_err());
        }
        Ok(())
    }
    #[test]
    fn shared_setup_and_long_journeys() -> Result<()> {
        let tasks = groups(
            "flight::modular::evacuation::a: test\nflight::missiles::npc::join_tests::b: test\nflight::modular::evacuation::c: test\nflight::missiles::npc::join_tests::d: test\n",
        )?;
        assert_eq!(
            tasks,
            [
                vec![
                    "flight::modular::evacuation::a",
                    "flight::modular::evacuation::c"
                ],
                vec!["flight::missiles::npc::join_tests::b"],
                vec!["flight::missiles::npc::join_tests::d"],
            ]
        );
        let passengers = groups(concat!(
            "flight::solar::tests::custody_rescue::earned_custody_rescue_delivers_two_people_and_original_record_once: test\n",
            "flight::warrant::tests::near_capacity_warrant_relaunch_leaves_room_to_return_and_withdraw: test\n",
            "flight::modular::evacuation::a: test\n",
        ))?;
        assert_eq!(passengers.len(), 1);
        assert_eq!(passengers[0].len(), 3);
        let desk = groups(
            "other: test\napp::callback_tests::charter_journey::a: test\napp::callback_tests::charter_journey::b: test\n",
        )?;
        assert_eq!(
            desk,
            [
                vec!["app::callback_tests::charter_journey::a"],
                vec!["app::callback_tests::charter_journey::b"],
                vec!["other"]
            ]
        );
        Ok(())
    }

    #[test]
    fn cold_children_do_not_count_as_parent_results() -> Result<()> {
        let child =
            "test parent ... \nrunning 1 test\ntest child ... ok\ntest result: ok. 1 passed\n";
        assert_eq!(
            outcomes(
                &format!("{child}ok\ntest child ... ok"),
                &["parent", "child"]
            )?,
            2
        );
        assert!(outcomes(child, &["parent"]).is_err());
        assert!(outcomes(&format!("{child}FAILED"), &["parent"]).is_err());
        assert!(outcomes(&format!("{child}ok"), &["parent", "child"]).is_err());
        Ok(())
    }

    #[test]
    fn exact_results() -> Result<()> {
        let rows = "test a ... ok\ntest b ... ignored, Metal";
        assert_eq!(outcomes(rows, &["b", "a"])?, 1);
        for names in [vec!["a"], vec!["a", "b", "c"]] {
            assert!(outcomes(rows, &names).is_err())
        }
        assert!(outcomes("test a ... ok\ntest a ... ok", &["a", "b"]).is_err());
        Ok(())
    }
    #[test]
    fn groups_are_disjoint_complete_and_keep_shared_routes_together() -> Result<()> {
        let mut names = [
            "flight::cold_chain::a",
            "flight::solar::b",
            "flight::cold_chain::c",
            "flight::repair_loop::d",
            "flight::cold_chain::tests::cedamar_donation_and_two_service_custodies_share_the_cold_capacity_ledger",
            "flight::cold_chain::tests::clinic_deadline_uses_only_armed_flight_and_spoiled_stock_stays_issued",
            "a",
            "b",
        ];
        let list = names.map(|name| format!("{name}: test\n")).concat();
        let tasks = groups(&list)?;
        assert!(tasks.contains(&vec![names[0], names[2]]));
        assert!(tasks.contains(&vec![names[4], names[5]]));
        let mut actual = tasks.into_iter().flatten().collect::<Vec<_>>();
        actual.sort_unstable();
        names.sort_unstable();
        assert_eq!(actual, names);
        assert!(groups("a: test\nb: benchmark").is_err());
        Ok(())
    }
    #[test]
    fn long_mixed_groups_start_before_short_flights() -> Result<()> {
        for slower in [
            "flight::navigation_trade::journey",
            "flight::ammunition::tests::actual_nine_positions_refuse_tenth_round_with_earned_wallet",
            "mule::tightness_tests::mule_pressure_body_well_partition_clears_the_recorded_convex_bridge",
        ] {
            let names = [
                "flight::solar::short",
                "flight::missiles::npc::join_tests::journey",
                "flight::mining::external_isolation_dry_contact",
                "flight::cold_chain::long",
                "falcon_mk_iii::tests::falcon_mk_iii_aft_and_exterior_routes_clear",
                slower,
            ];
            let list = names.map(|name| format!("{name}: test\n")).concat();
            assert_eq!(
                groups(&list)?,
                [
                    vec![names[2]],
                    vec![names[3]],
                    vec![names[1]],
                    vec![names[4], names[5]],
                    vec![names[0]]
                ]
            );
        }
        Ok(())
    }
    #[test]
    fn a_successful_exit_alone_does_not_satisfy_the_inventory() {
        for bin in ["/usr/bin/true", "/usr/bin/false"] {
            assert!(execute("core", bin, &["a", "b"]).is_err());
        }
    }
}
