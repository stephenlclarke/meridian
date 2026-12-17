//! Ordinary paid auto-work acceptance through the public World command boundary.
use meridian_core::{
    FlightInput, FlightMode, ModuleAction, ModuleKind, ModuleProvenance, ModuleSlot, TargetFilter,
    TargetIdentity, TargetingViewport, World,
    docking::Vec3,
    equipment::{TargetingTier, WorkTargetId},
    mining::{AsteroidSnapshot, OreSnapshot},
    navigation::SystemId,
    station_services::{Command, CommodityId},
};
#[path = "automatic_work_public/salvage.rs"]
mod salvage;

fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|error| panic!("{error:?}"))
}

fn some<T>(value: Option<T>) -> T {
    value.unwrap_or_else(|| panic!("required public World value"))
}

fn dock_at(world: &mut World, destination: SystemId) {
    ok(world.request_launch(world.snapshot().tick));
    ok(world.step(FlightInput::default()));
    jump_and_dock(world, destination);
}

fn jump_and_dock(world: &mut World, destination: SystemId) {
    ok(world.request_jump(destination, world.snapshot().tick));
    let remaining = some(some(world.snapshot().navigation).travel).remaining_ticks;
    for _ in 0..remaining {
        ok(world.step(FlightInput::default()));
    }
    for _ in 0..9000 {
        let snapshot = world.snapshot();
        if snapshot.mode == FlightMode::Docked {
            assert_eq!(some(snapshot.navigation).system, destination);
            return;
        }
        let speed = if snapshot.position[2] > 2500.0 {
            34.3
        } else {
            4.0
        };
        ok(world.step(FlightInput {
            throttle: ((speed - snapshot.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
            ..FlightInput::default()
        }));
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    panic!("native docking did not complete");
}

fn trade(world: &mut World, command: Command, quantity: usize) {
    for _ in 0..quantity {
        ok(world.request_station_service(command, world.snapshot().tick));
    }
}

fn refuel_for_return(world: &mut World) {
    if some(world.snapshot().navigation).fuel_units < 68 {
        ok(world.request_refuel(world.snapshot().tick));
    }
}

fn market_funded(mut world: World) -> World {
    // The same finite public market and journey checkpoints as the existing equipment tests.
    // No test-only state, credit grant, XYZZY action or fabricated item is used.
    for (quantity, expected_cash) in [(29, 11434), (47, 18296), (75, 29042)] {
        if some(world.snapshot().navigation).system != SystemId::AVENOR {
            refuel_for_return(&mut world);
            dock_at(&mut world, SystemId::AVENOR);
        }
        trade(
            &mut world,
            Command::BuyCommodity(CommodityId::Minerals),
            quantity,
        );
        dock_at(&mut world, SystemId::RENAS);
        trade(
            &mut world,
            Command::SellCommodity(CommodityId::Minerals),
            quantity,
        );
        assert_eq!(world.credits_tenths(), Some(expected_cash));
    }
    trade(&mut world, Command::BuyCommodity(CommodityId::Alloys), 48);
    dock_at(&mut world, SystemId::AVENOR);
    trade(&mut world, Command::SellCommodity(CommodityId::Alloys), 48);
    assert_eq!(world.credits_tenths(), Some(33650));
    assert_eq!(ok(world.request_refuel(world.snapshot().tick)), 204);
    trade(
        &mut world,
        Command::BuyCommodity(CommodityId::GemStones),
        37,
    );
    dock_at(&mut world, SystemId::RENAS);
    trade(
        &mut world,
        Command::SellCommodity(CommodityId::GemStones),
        37,
    );
    assert_eq!(world.credits_tenths(), Some(49541));
    trade(&mut world, Command::BuyCommodity(CommodityId::Alloys), 83);
    dock_at(&mut world, SystemId::AVENOR);
    trade(&mut world, Command::SellCommodity(CommodityId::Alloys), 83);
    assert_eq!(world.credits_tenths(), Some(57509));
    trade(
        &mut world,
        Command::BuyCommodity(CommodityId::GemStones),
        64,
    );
    dock_at(&mut world, SystemId::RENAS);
    trade(
        &mut world,
        Command::SellCommodity(CommodityId::GemStones),
        64,
    );
    assert_eq!(world.credits_tenths(), Some(85349));
    refuel_for_return(&mut world);
    dock_at(&mut world, SystemId::AVENOR);
    world
}

fn buy_fitted(world: &mut World, kind: ModuleKind, action: ModuleAction, price: u32) {
    let cash = some(world.credits_tenths());
    let offer = some(if kind == ModuleKind::FuelScoops {
        world
            .fuel_scoops_snapshot()
            .and_then(|scoops| scoops.current_offer)
    } else {
        world
            .module_offers()
            .into_iter()
            .find(|offer| offer.kind == kind)
    });
    assert_eq!(offer.price_tenths, price);
    assert!(offer.available);
    let tick = world.snapshot().tick;
    let review = ok(world.review_module(action, tick));
    let item = ok(world.prepare_module(review, tick)).commit();
    assert_eq!(world.credits_tenths(), Some(cash - price));
    let equipment = some(world.modular_equipment_snapshot());
    let owned = some(equipment.items.iter().find(|entry| entry.id == item));
    assert_eq!(owned.kind, kind);
    assert_eq!(owned.slot, Some(offer.slot));
    assert!(matches!(owned.provenance, ModuleProvenance::Paid { .. }));
}

fn select_rock(world: &mut World, target: WorkTargetId) {
    // Model the public viewport contract with the real body's ID. This tests World
    // admission, not renderer clipping or physical keyboard delivery.
    let viewport = TargetingViewport {
        size: [1280, 720],
        front: Vec::new(),
    };
    assert!(ok(world.cycle_targeting_with_work(
        world.snapshot().tick,
        viewport,
        &[target],
    )));
    assert_eq!(
        some(world.targeting_snapshot()).identity,
        TargetIdentity::Work(target)
    );
    assert!(world.automatic_work_status().is_some());
}

fn select_scanner_work(world: &mut World, target: WorkTargetId) {
    let count = world.scanner_targets().len();
    for _ in 0..count {
        assert!(ok(
            world.cycle_scanner_target(world.snapshot().tick, [1280, 720])
        ));
        if some(world.targeting_snapshot()).identity == TargetIdentity::Work(target) {
            return;
        }
    }
    panic!("real scanner work contact unavailable: {target:?}");
}

fn verify_fresh_scanner_after_depletion(world: &World, rock: AsteroidSnapshot, ore: OreSnapshot) {
    let tombstone = TargetIdentity::Work(WorkTargetId::Asteroid(rock.id));
    let fragment = TargetIdentity::Work(WorkTargetId::Ore(ore.id));
    let contacts = world.scanner_targets();
    assert!(!contacts.iter().any(|(id, _)| *id == tombstone));
    assert!(contacts.contains(&(fragment, ore.position)));
    let belt = some(world.mining_belt_snapshot());
    for body in belt
        .bodies
        .into_iter()
        .filter(|body| body.remaining_units > 0 && body.remaining_energy > 0.0)
    {
        assert!(contacts.contains(&(
            TargetIdentity::Work(WorkTargetId::Asteroid(body.id)),
            body.position
        )));
    }
    // Branch the actual accepted release, not an invented ore fixture. Each fresh
    // controller has no retained selection; the original assisted journey is unchanged.
    let bytes = ok(world.save_bytes());
    for manual in [false, true] {
        let mut fresh = ok(World::from_save_bytes(&bytes));
        assert!(fresh.targeting_snapshot().is_none());
        if manual {
            assert!(!ok(fresh.toggle_scanner_assistance()));
        }
        let opening = fresh.snapshot();
        let cargo = fresh.commodity_quantity(ore.commodity);
        let expected = fresh.scanner_targets();
        assert_eq!(expected, contacts);
        let mut visited = Vec::new();
        for (id, _) in &expected {
            assert!(ok(fresh.cycle_scanner_target(opening.tick, [1280, 720])));
            let selected = some(fresh.targeting_snapshot());
            assert_eq!(selected.identity, *id);
            assert_ne!(selected.identity, tombstone);
            assert_eq!(fresh.manual_scanner_target(), manual);
            if selected.identity == fragment && manual {
                let input = FlightInput {
                    yaw: 0.2,
                    throttle: 0.15,
                    ..FlightInput::default()
                };
                assert_eq!(fresh.targeting_flight_input(input), input);
                assert_eq!(some(fresh.targeting_snapshot()).identity, fragment);
            }
            visited.push(selected.identity);
        }
        assert!(visited.contains(&fragment));
        assert!(ok(fresh.cycle_scanner_target(opening.tick, [1280, 720])));
        assert_eq!(some(fresh.targeting_snapshot()).identity, visited[0]);
        assert_eq!(fresh.snapshot(), opening);
        assert_eq!(fresh.commodity_quantity(ore.commodity), cargo);
        assert_eq!(fresh.mining_collection_target(rock.id), Some(ore));
    }
}

fn launch_mining(world: &mut World) -> AsteroidSnapshot {
    ok(world.request_launch(world.snapshot().tick));
    ok(world.step(FlightInput::default()));
    assert_eq!(ok(world.cycle_target_filter()), TargetFilter::Mining);
    let rock = some(world.mining_belt_snapshot()).bodies[0];
    assert_eq!(rock.initial_units, 1);
    assert_eq!(rock.remaining_units, 1);
    rock
}

fn verify_fragment(world: &World, rock: AsteroidSnapshot, ore: OreSnapshot) {
    assert_eq!(ore.id.asteroid(), rock.id);
    assert_eq!(ore.id.fragment(), 0);
    assert_eq!(ore.commodity, rock.commodity);
    assert_eq!(ore.quantity, 1);
    assert!(ore.released_tick <= world.snapshot().tick);
    assert_eq!(ore.velocity, Vec3::new(0.0, 2.0, 3.0));
    assert_eq!(world.mining_collection_target(rock.id), Some(ore));
    assert_eq!(ore.mass_kg(), 1000.0);
    let p = ore.position;
    assert_eq!(
        ore.vertices(),
        [
            Vec3::new(p.x, p.y + 48.0, p.z),
            Vec3::new(p.x - 45.0, p.y, p.z),
            Vec3::new(p.x, p.y, p.z - 45.0),
            Vec3::new(p.x + 45.0, p.y, p.z),
            Vec3::new(p.x, p.y, p.z + 45.0),
            Vec3::new(p.x, p.y - 40.0, p.z),
        ]
    );
    assert_eq!(
        ore.faces(),
        [
            [0, 2, 1],
            [0, 3, 2],
            [0, 4, 3],
            [0, 1, 4],
            [5, 1, 2],
            [5, 2, 3],
            [5, 3, 4],
            [5, 4, 1],
        ]
    );
}

fn refuse_missing_scoops(mut world: World) {
    let cash = world.credits_tenths();
    let equipment = some(world.modular_equipment_snapshot());
    let scoop = some(
        equipment
            .items
            .into_iter()
            .find(|item| item.kind == ModuleKind::FuelScoops),
    );
    let tick = world.snapshot().tick;
    let reviewed = ok(world.review_module(ModuleAction::Store { item: scoop.id }, tick));
    ok(world.prepare_module(reviewed, tick)).commit();
    assert_eq!(world.credits_tenths(), cash);
    let stored = some(
        some(world.modular_equipment_snapshot())
            .items
            .into_iter()
            .find(|item| item.id == scoop.id),
    );
    assert_eq!(stored.slot, None);
    assert_eq!(stored.provenance, scoop.provenance);

    let rock = launch_mining(&mut world);
    let held = world.commodity_quantity(rock.commodity);
    select_rock(&mut world, WorkTargetId::Asteroid(rock.id));
    let mut refused = false;
    for _ in 0..12000 {
        ok(world.step(FlightInput::default()));
        assert_eq!(world.commodity_quantity(rock.commodity), held);
        assert_eq!(world.credits_tenths(), cash);
        assert_eq!(some(world.mining_belt_snapshot()).bodies[0], rock);
        if world.automatic_work_status() == Some("Fit fuel scoops") {
            refused = true;
            break;
        }
    }
    assert!(
        refused,
        "missing-scoops refusal unavailable: {:?}",
        world.automatic_work_status()
    );
    assert!(world.mining_collection_target(rock.id).is_none());
    let cold = ok(World::from_save_bytes(&ok(world.save_bytes())));
    assert_eq!(cold.commodity_quantity(rock.commodity), held);
    assert_eq!(cold.credits_tenths(), cash);
    assert_eq!(some(cold.mining_belt_snapshot()).bodies[0], rock);
    assert!(cold.mining_collection_target(rock.id).is_none());
}

fn verify_manual_override(mut world: World, mining_item: u64, pulse_item: u64) {
    let rock = launch_mining(&mut world);
    let target = WorkTargetId::Asteroid(rock.id);
    let held = some(world.commodity_quantity(rock.commodity));
    select_rock(&mut world, target);
    ok(world.step(FlightInput::default()));
    assert_eq!(some(world.fitted_mining_tool()).item, mining_item);
    ok(world.step(FlightInput {
        yaw: 0.5,
        ..FlightInput::default()
    }));
    assert!(world.automatic_work_status().is_none());
    assert!(world.targeting_snapshot().is_none());
    assert_eq!(some(world.mining_belt_snapshot()).bodies[0], rock);
    assert_eq!(world.commodity_quantity(rock.commodity), Some(held));
    assert_eq!(
        some(world.pulse_laser_snapshot()).fitted_item_id,
        pulse_item
    );
    assert!(world.fitted_mining_tool().is_none());
}

fn verify_mining_contact_cycle(mut world: World) {
    let item = some(
        some(world.modular_equipment_snapshot())
            .items
            .into_iter()
            .find(|item| item.kind == ModuleKind::MiningTargeting),
    );
    let tick = world.snapshot().tick;
    let store = ok(world.review_module(ModuleAction::Store { item: item.id }, tick));
    ok(world.prepare_module(store, tick)).commit();
    let mut stored = ok(World::from_save_bytes(&ok(world.save_bytes())));
    launch_mining(&mut stored);
    let tick = stored.snapshot().tick;
    let size = [1280, 720];
    assert!(ok(stored.cycle_scanner_target(tick, size)));
    let before = stored.targeting_snapshot();
    assert!(!ok(stored.cycle_mining_contact(tick, size)));
    assert_eq!(stored.targeting_snapshot(), before);

    let tick = world.snapshot().tick;
    let fit = ok(world.review_module(
        ModuleAction::Install {
            item: item.id,
            replacing: None,
        },
        tick,
    ));
    ok(world.prepare_module(fit, tick)).commit();
    let mut restored = ok(World::from_save_bytes(&ok(world.save_bytes())));
    assert!(
        some(restored.modular_equipment_snapshot())
            .items
            .contains(&item)
    );
    launch_mining(&mut restored);
    let expected: Vec<_> = restored
        .scanner_targets()
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| {
            matches!(
                id,
                TargetIdentity::Work(WorkTargetId::Asteroid(_) | WorkTargetId::Ore(_))
            )
        })
        .collect();
    assert!(expected.len() > 1);
    let tick = restored.snapshot().tick;
    for id in expected.iter().cycle().take(expected.len() * 2 + 1) {
        assert!(ok(restored.cycle_mining_contact(tick, size)));
        assert_eq!(some(restored.targeting_snapshot()).identity, *id);
    }
}

fn verify_manual_marks_actual_released_fragment(mut world: World) {
    let rock = launch_mining(&mut world);
    let parent = TargetIdentity::Work(WorkTargetId::Asteroid(rock.id));
    let cargo = world.commodity_quantity(rock.commodity);
    select_scanner_work(&mut world, WorkTargetId::Asteroid(rock.id));
    for _ in 0..12000 {
        ok(world.step(FlightInput::default()));
        let Some(ore) = world.mining_collection_target(rock.id) else {
            continue;
        };
        let assisted = some(world.targeting_snapshot());
        assert_eq!(assisted.identity, parent);
        assert_eq!(assisted.tracked_fragment, Some(ore.id));
        let fragment = TargetIdentity::Work(WorkTargetId::Ore(ore.id));
        let mut cold = ok(World::from_save_bytes(&ok(world.save_bytes())));
        let tick = cold.snapshot().tick;
        assert!((0..cold.scanner_targets().len()).any(|_| {
            ok(cold.cycle_mining_contact(tick, [1280, 720]))
                && some(cold.targeting_snapshot()).identity == fragment
        }));
        assert!(!ok(world.toggle_scanner_assistance()));
        assert!(world.manual_scanner_target());
        assert_eq!(some(world.targeting_snapshot()).identity, fragment);
        let manual = FlightInput {
            yaw: -0.25,
            throttle: 0.2,
            ..FlightInput::default()
        };
        assert_eq!(world.targeting_flight_input(manual), manual);
        assert_eq!(some(world.targeting_snapshot()).identity, fragment);
        assert_eq!(world.commodity_quantity(rock.commodity), cargo);
        assert_eq!(world.mining_collection_target(rock.id), Some(ore));

        // The manual handoff already selected this fragment on the live scanner.
        // The next mining cycle must advance even when the fragment is nearest.
        let mining_contacts: Vec<_> = world
            .scanner_targets()
            .into_iter()
            .map(|(identity, _)| identity)
            .filter(|id| {
                matches!(
                    id,
                    TargetIdentity::Work(WorkTargetId::Asteroid(_) | WorkTargetId::Ore(_))
                )
            })
            .collect();
        assert!(mining_contacts.len() > 1);
        assert_eq!(mining_contacts.first(), Some(&fragment));
        let tick = world.snapshot().tick;
        assert!(ok(world.cycle_mining_contact(tick, [1280, 720])));
        assert_ne!(some(world.targeting_snapshot()).identity, fragment);
        assert!((1..mining_contacts.len()).any(|_| {
            ok(world.cycle_mining_contact(tick, [1280, 720]))
                && some(world.targeting_snapshot()).identity == fragment
        }));

        assert!(ok(world.toggle_scanner_assistance()));
        assert!(!world.manual_scanner_target());
        assert_eq!(some(world.targeting_snapshot()).identity, fragment);
        // The same previously used controller must also discard the old parent when
        // the pilot presses Tab again, not merely a newly loaded controller.
        let contacts = world.scanner_targets();
        assert!(contacts.contains(&(fragment, ore.position)));
        assert!(!contacts.iter().any(|(id, _)| *id == parent));
        let mut selected = Vec::new();
        for _ in 0..contacts.len() {
            assert!(ok(
                world.cycle_scanner_target(world.snapshot().tick, [1280, 720])
            ));
            let identity = some(world.targeting_snapshot()).identity;
            assert_ne!(identity, parent);
            assert!(contacts.iter().any(|(id, _)| *id == identity));
            selected.push(identity);
        }
        assert!(selected.contains(&fragment));
        assert_eq!(world.commodity_quantity(rock.commodity), cargo);
        assert_eq!(world.mining_collection_target(rock.id), Some(ore));
        return;
    }
    panic!("real paid branch never released the ore for manual marker regression");
}

fn paid_mining_fit() -> (World, u64, u64) {
    let mut world = market_funded(ok(World::new_commander(16844)));
    let basic = ModuleKind::Targeting(TargetingTier::Basic);
    buy_fitted(
        &mut world,
        basic,
        ModuleAction::Purchase { kind: basic },
        8000,
    );
    buy_fitted(
        &mut world,
        ModuleKind::MiningTargeting,
        ModuleAction::Purchase {
            kind: ModuleKind::MiningTargeting,
        },
        20000,
    );
    buy_fitted(
        &mut world,
        ModuleKind::MiningLaser,
        ModuleAction::PurchaseMiningLaser,
        33000,
    );
    buy_fitted(
        &mut world,
        ModuleKind::FuelScoops,
        ModuleAction::PurchaseFuelScoops,
        19000,
    );
    // The paid Mining Laser remains owned, but automatic selection must replace and
    // later restore the real born combat laser rather than requiring a manual pre-fit.
    let equipment = some(world.modular_equipment_snapshot());
    let mining = *some(
        equipment
            .items
            .iter()
            .find(|item| item.kind == ModuleKind::MiningLaser),
    );
    let pulse = *some(
        equipment
            .items
            .iter()
            .find(|item| item.kind == ModuleKind::PulseLaser),
    );
    assert_eq!(mining.slot, Some(ModuleSlot::FrontLaser));
    assert_eq!(pulse.slot, None);
    let tick = world.snapshot().tick;
    let review = ok(world.review_module(
        ModuleAction::Install {
            item: pulse.id,
            replacing: Some(mining.id),
        },
        tick,
    ));
    assert_eq!(ok(world.prepare_module(review, tick)).commit(), pulse.id);
    (world, mining.id, pulse.id)
}

/// Explicit evidence-only exporter. It uses the passing public gameplay journey and
/// refuses an existing path; ordinary test runs cannot create or touch profile files.
#[test]
#[ignore = "explicit isolated native verification checkpoint export"]
fn stage_earned_mining_metal_checkpoints() {
    use std::{fs, io::Write, path::PathBuf};
    let root = PathBuf::from(some(std::env::var_os("MERIDIAN_MINING_CHECKPOINT_DIR")));
    assert!(root.is_absolute(), "checkpoint directory must be absolute");
    assert!(!ok(root.try_exists()), "checkpoint directory must be new");

    let (mut world, _, pulse) = paid_mining_fit();
    let cash = some(world.credits_tenths());
    let rock = launch_mining(&mut world);
    let held = some(world.commodity_quantity(rock.commodity));
    let rock_id = WorkTargetId::Asteroid(rock.id);
    select_scanner_work(&mut world, rock_id);
    let mut stages: Vec<(&str, Vec<u8>, WorkTargetId)> = Vec::new();
    for _ in 0..12000 {
        ok(world.step(FlightInput::default()));
        let belt = some(world.mining_belt_snapshot());
        let source = belt.bodies[0];
        if stages.is_empty()
            && source.remaining_energy > 0.0
            && source.remaining_energy < rock.energy
        {
            assert!(belt.pending_ore.is_empty());
            stages.push(("pre-fracture", ok(world.save_bytes()), rock_id));
        }
        if let Some(fragment) = belt
            .physical_ore
            .iter()
            .find(|ore| ore.id.asteroid() == rock.id)
            .copied()
        {
            assert_eq!(stages.len(), 1);
            assert_eq!(source.remaining_energy, 0.0);
            assert_eq!(world.commodity_quantity(rock.commodity), Some(held));
            verify_fragment(&world, rock, fragment);
            stages.push((
                "released-fragment",
                ok(world.save_bytes()),
                WorkTargetId::Ore(fragment.id),
            ));
            break;
        }
    }
    assert_eq!(stages.len(), 2);

    for (name, bytes, target) in &stages {
        let mut cold = ok(World::from_save_bytes(bytes));
        assert_eq!(cold.credits_tenths(), Some(cash));
        assert_eq!(cold.commodity_quantity(rock.commodity), Some(held));
        assert_eq!(cold.target_filter(), TargetFilter::Ships);
        assert!(cold.targeting_snapshot().is_none());
        assert!(cold.automatic_work_status().is_none());
        assert_eq!(ok(cold.cycle_target_filter()), TargetFilter::Mining);
        select_scanner_work(&mut cold, *target);
        for _ in 0..12000 {
            ok(cold.step(FlightInput::default()));
            if cold.commodity_quantity(rock.commodity) == Some(held + 1) {
                break;
            }
        }
        assert_eq!(
            cold.commodity_quantity(rock.commodity),
            Some(held + 1),
            "cold reselect failed for {name}: {:?}",
            cold.automatic_work_status()
        );
        assert_eq!(cold.credits_tenths(), Some(cash));
        assert!(some(cold.mining_belt_snapshot()).pending_ore.is_empty());
        assert_eq!(some(cold.pulse_laser_snapshot()).fitted_item_id, pulse);
    }

    ok(fs::create_dir(&root));
    for (name, bytes, _) in stages {
        let directory = root.join(name);
        ok(fs::create_dir(&directory));
        let path = directory.join("commander.meridian");
        let mut file = ok(fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path));
        ok(file.write_all(&bytes));
        ok(file.sync_all());
        assert_eq!(ok(fs::read(&path)), bytes);
        println!("Earned checkpoint {name}: {}", path.display());
    }
}

#[test]
fn earned_mining_select_once_delivers_one_real_ore_unit_and_retains_it_on_continue() {
    let (mut world, mining, pulse) = paid_mining_fit();
    let paid_cash = world.credits_tenths();
    let paid_equipment = some(world.modular_equipment_snapshot());
    assert_eq!(some(world.pulse_laser_snapshot()).fitted_item_id, pulse);
    assert!(world.fitted_mining_tool().is_none());

    // Refusal and manual cancellation each start from the same paid fit.
    // The delivery journey gets its own first target selection.
    let docked_save = ok(world.save_bytes());
    verify_mining_contact_cycle(ok(World::from_save_bytes(&docked_save)));
    refuse_missing_scoops(ok(World::from_save_bytes(&docked_save)));
    verify_manual_override(ok(World::from_save_bytes(&docked_save)), mining, pulse);
    verify_manual_marks_actual_released_fragment(ok(World::from_save_bytes(&docked_save)));

    let rock = launch_mining(&mut world);
    let target = WorkTargetId::Asteroid(rock.id);
    let identity = TargetIdentity::Work(target);
    let held = some(world.commodity_quantity(rock.commodity));

    // One selection starts extraction and physical intake. No manual fire, scoop,
    // second target selection, test-only movement or direct resource mutation follows.
    select_scanner_work(&mut world, target);
    let mut complete = false;
    let mut witnessed_ore = None;
    let mut witnessed_mining_tool = false;
    for _ in 0..12000 {
        ok(world.step(FlightInput::default()));
        if world.commodity_quantity(rock.commodity) == Some(held + 1) {
            complete = true;
            break;
        }
        assert_eq!(
            world.targeting_snapshot().map(|snapshot| snapshot.identity),
            Some(identity),
            "the original rock lock must survive depletion and ore approach"
        );
        assert_eq!(world.commodity_quantity(rock.commodity), Some(held));
        assert_eq!(world.credits_tenths(), paid_cash);
        if let Some(tool) = world.fitted_mining_tool() {
            assert_eq!(tool.item, mining);
            witnessed_mining_tool = true;
        }
        let belt = some(world.mining_belt_snapshot());
        if let Some(released) = belt
            .pending_ore
            .iter()
            .find(|ore| ore.released_tick == world.snapshot().tick)
        {
            assert_eq!(released.id.asteroid(), rock.id);
            assert!(belt.physical_ore.is_empty());
            assert!(world.mining_collection_target(rock.id).is_none());
            assert_eq!(some(world.targeting_snapshot()).tracked_fragment, None);
        }
        if let Some(ore) = belt
            .physical_ore
            .iter()
            .find(|ore| ore.id.asteroid() == rock.id)
            .copied()
        {
            assert_eq!(belt.bodies[0].remaining_units, 0);
            assert_eq!(belt.bodies[0].extracted_units, 1);
            assert_eq!(
                belt.pending_ore
                    .iter()
                    .filter(|other| other.id.asteroid() == rock.id)
                    .count(),
                1
            );
            assert_eq!(some(world.fitted_mining_tool()).item, mining);
            verify_fragment(&world, rock, ore);
            assert_eq!(
                some(world.targeting_snapshot()).tracked_fragment,
                Some(ore.id)
            );
            if let Some((id, released_tick, released_physical_tick)) = witnessed_ore {
                assert_eq!(
                    (ore.id, ore.released_tick, ore.released_physical_tick),
                    (id, released_tick, released_physical_tick)
                );
            } else {
                witnessed_ore = Some((ore.id, ore.released_tick, ore.released_physical_tick));
                verify_fresh_scanner_after_depletion(&world, rock, ore);
            }
        }
    }
    assert!(
        complete,
        "automatic intake did not complete: {:?}",
        world.automatic_work_status()
    );
    assert!(
        witnessed_ore.is_some(),
        "delivery must follow a real released fragment"
    );
    assert!(witnessed_mining_tool);
    let belt = some(world.mining_belt_snapshot());
    assert_eq!(belt.bodies[0].remaining_units, 0);
    assert_eq!(belt.bodies[0].extracted_units, 1);
    assert!(
        belt.pending_ore
            .iter()
            .all(|ore| ore.id.asteroid() != rock.id)
    );
    assert!(world.mining_collection_target(rock.id).is_none());
    assert!(!world.scanner_targets().iter().any(|(id, _)| matches!(id,
        TargetIdentity::Work(WorkTargetId::Asteroid(asteroid)) if *asteroid == rock.id)
        || matches!(id, TargetIdentity::Work(WorkTargetId::Ore(ore)) if ore.asteroid() == rock.id)));
    assert_eq!(world.credits_tenths(), paid_cash);
    let retained_equipment = some(world.modular_equipment_snapshot());
    assert_eq!(retained_equipment.items, paid_equipment.items);
    assert!(retained_equipment.fit_revision > paid_equipment.fit_revision);
    assert_eq!(some(world.pulse_laser_snapshot()).fitted_item_id, pulse);
    assert!(world.fitted_mining_tool().is_none());

    let saved = ok(world.save_bytes());
    let mut cold = ok(World::from_save_bytes(&saved));
    assert_eq!(cold.commodity_quantity(rock.commodity), Some(held + 1));
    assert_eq!(cold.mining_belt_snapshot(), Some(belt));
    assert!(cold.mining_collection_target(rock.id).is_none());
    assert_eq!(cold.credits_tenths(), paid_cash);
    assert_eq!(cold.modular_equipment_snapshot(), Some(retained_equipment));
    assert!(cold.automatic_work_status().is_none());
    for _ in 0..120 {
        ok(cold.step(FlightInput::default()));
    }
    assert_eq!(cold.commodity_quantity(rock.commodity), Some(held + 1));
    assert_eq!(cold.credits_tenths(), paid_cash);
}
