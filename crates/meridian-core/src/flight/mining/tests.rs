//! Real paid/public command journeys. No pose, balance, tool or save injection supplies success.
use super::*;
use crate::flight::missiles::tests::{dock, fly_axis, stop};
use crate::flight::practice::tests::{aim_at, launch};
use crate::{FlightInput, ModuleAction, MotionRefusal, PulseContact};
fn ok<T, E: core::fmt::Debug>(v: Result<T, E>) -> T {
    v.unwrap_or_else(|e| panic!("{e:?}"))
}
fn some<T>(v: Option<T>) -> T {
    v.unwrap_or_else(|| panic!("missing actual state"))
}
fn steps(w: &mut World, n: usize) {
    for _ in 0..n {
        ok(w.step(FlightInput::default()));
    }
}
fn module(w: &mut World, action: ModuleAction) -> u64 {
    let tick = w.snapshot().tick;
    let review = ok(w.review_module(action, tick));
    ok(w.prepare_module(review, tick)).commit()
}
fn paid(seed: u64) -> (World, u64) {
    fit_paid_mining_laser(crate::flight::equipment::tests::earned_world(seed))
}
fn fit_paid_mining_laser(mut w: World) -> (World, u64) {
    if some(w.snapshot().navigation).fuel_units < 68 {
        let t = w.snapshot().tick;
        ok(w.request_refuel(t));
    }
    crate::flight::equipment::tests::journey(&mut w, SystemId::AVENOR);
    let cash = some(w.credits_tenths());
    let item = module(&mut w, ModuleAction::PurchaseMiningLaser);
    assert_eq!(some(w.credits_tenths()), cash - 33000);
    let fit = some(w.fitted_mining_tool());
    assert_eq!((fit.item, fit.damage, fit.range), (item, 50, 6000));
    if some(w.snapshot().navigation).fuel_units < 68 {
        let t = w.snapshot().tick;
        ok(w.request_refuel(t));
    }
    (w, item)
}
fn paid_with_full_hold_budget(seed: u64) -> World {
    use crate::flight::equipment::tests::journey;
    use crate::station_services::{CommodityId, CommodityTrade, TradeSide};

    let mut w = crate::flight::equipment::tests::earned_world(seed);
    for quantity in [18, 20] {
        let tick = w.snapshot().tick;
        ok(w.request_refuel(tick));
        journey(&mut w, SystemId::AVENOR);
        let tick = w.snapshot().tick;
        ok(w.request_commodity_trade(
            CommodityTrade {
                side: TradeSide::Buy,
                commodity: CommodityId::Gold,
                quantity,
            },
            tick,
        ));
        journey(&mut w, SystemId::RENAS);
        let tick = w.snapshot().tick;
        ok(w.request_commodity_trade(
            CommodityTrade {
                side: TradeSide::Sell,
                commodity: CommodityId::Gold,
                quantity,
            },
            tick,
        ));
    }
    fit_paid_mining_laser(w).0
}
pub(in crate::flight) fn approach(w: &mut World) {
    launch(w);
    stop(w);
    let body = some(w.mining_belt_snapshot()).bodies[0];
    aim_at(w, body.position);
    for _ in 0..1800 {
        let p = some(flight_pose(w.snapshot().position, w.snapshot().orientation)).position;
        let d = crate::docking::Vec3::new(
            body.position.x - p.x,
            body.position.y - p.y,
            body.position.z - p.z,
        );
        if d.dot(d).sqrt() < 4200.0 {
            stop(w);
            assert_eq!(
                some(some(w.mining_belt_snapshot()).front_contact).asteroid,
                body.id
            );
            return;
        }
        ok(w.step(FlightInput {
            throttle: 1.0,
            ..FlightInput::default()
        }));
        assert_eq!(w.snapshot().motion_refusal, None);
    }
    panic!("paid pilot never reached native work surface");
}
fn work(w: &mut World) -> MiningShot {
    let tool = ok(w.mining_tool_authority());
    let t = w.snapshot().tick;
    ok(w.request_mining(tool, t))
}
pub(in crate::flight) fn earn_ore_fragment() -> crate::mining::OreSnapshot {
    let (mut w, _) = paid(12005);
    approach(&mut w);
    assert_eq!(work(&mut w).extracted_units, 0);
    steps(&mut w, 18);
    assert_eq!(work(&mut w).extracted_units, 1);
    some(w.mining_belt_snapshot()).pending_ore[0]
}
fn cold(w: &World) -> World {
    let loaded = ok(World::from_save_bytes(&ok(w.save_bytes())));
    assert_eq!(loaded.mining_belt_snapshot(), w.mining_belt_snapshot());
    assert_eq!(
        loaded.flight_resources_snapshot(),
        w.flight_resources_snapshot()
    );
    assert_eq!(loaded.credits_tenths(), w.credits_tenths());
    assert_eq!(loaded.service_snapshot(), w.service_snapshot());
    assert_eq!(
        loaded
            .fitted_mining_tool()
            .map(|t| (t.owner, t.hull, t.item, t.account_revision)),
        w.fitted_mining_tool()
            .map(|t| (t.owner, t.hull, t.item, t.account_revision))
    );
    loaded
}

#[test]
fn paid_native_ore_admits_after_a_real_tick_and_retains_terminal_beam_loss() {
    let (mut world, _) = paid(12005);
    approach(&mut world);
    work(&mut world);
    steps(&mut world, 18);
    let terminal = work(&mut world);
    let belt = some(world.mining_belt_snapshot());
    let ore = belt.pending_ore[0];
    // Replay a real release at the boundary. Only the padding is synthetic.
    let mut limited = cold(&world);
    let reserve = crate::flight::warrant::RETURN_SAVE_HEADROOM;
    crate::flight::damage::tests::pad_shared_record(&mut limited, reserve);
    steps(&mut limited, 1);
    assert!(limited.mining_ore_target(ore.id).is_none());
    assert_eq!(
        ok(limited.encoded_current_size()) + reserve,
        crate::save::MAX_SAVE_BYTES
    );
    assert_eq!(ore.mass_kg(), 1000.0);
    assert!(belt.physical_ore.is_empty());
    assert!(world.mining_ore_target(ore.id).is_none());
    let tick = world.snapshot().tick;
    ok(world.request_pause(true, tick));
    assert_eq!(
        world.step(FlightInput::default()),
        Err(crate::StepError::Paused)
    );
    assert!(world.mining_ore_target(ore.id).is_none());
    ok(world.request_pause(false, tick));
    steps(&mut world, 1);
    assert!(world.mining_ore_target(ore.id).is_some());
    steps(&mut world, 17);

    let cash = world.credits_tenths();
    for index in 0..2 {
        let ore = some(world.mining_ore_target(ore.id));
        aim_at(&mut world, ore.position);
        let shot = ok(world.request_fire_front_ore(world.snapshot().tick));
        let PulseContact::Ore(contact) = shot.contact else {
            panic!(
                "the fitted beam did not hit original ore: {:?}",
                shot.contact
            );
        };
        assert_eq!(contact.ore, ore.id);
        assert!(contact.face < 8);
        assert_eq!(world.mining.ore_strikes().len(), index + 1);
        assert_eq!(world.credits_tenths(), cash);
        assert_eq!(world.commodity_quantity(terminal.commodity), Some(0));
        let strike = some(world.mining.ore_strikes().last()).clone();
        assert!(world.mining.prepare_ore_strike(strike).is_err());
        world = cold(&world);
        if index == 0 {
            assert!(world.mining_ore_target(ore.id).is_some());
            steps(&mut world, 18);
        }
    }
    assert!(world.mining_ore_target(ore.id).is_none());
    assert!(some(world.mining_belt_snapshot()).pending_ore.is_empty());
    assert!(some(world.mining_belt_snapshot()).physical_ore.is_empty());
    let source = ok(world.save_bytes());
    world.mining = world.mining.without_last_ore_strike_for_test();
    assert!(world.save_bytes().is_err());
    ok(world.restore_bytes(&source));
    assert!(world.mining_ore_target(ore.id).is_none());
}

#[test]
fn paid_scoops_take_one_physical_fragment_once_and_sell_it_after_cold_continue() {
    paid_fragment_journey(FragmentCase::Automatic);
}

#[test]
fn manual_scanner_laser_and_scoop_use_actual_hardware_without_computers() {
    paid_fragment_journey(FragmentCase::Manual);
}

#[test]
fn full_hold_refuses_physical_scoop_without_consuming_ore() {
    paid_fragment_journey(FragmentCase::FullHold);
}

fn designate(world: &mut World, id: crate::equipment::WorkTargetId) {
    for _ in world.scanner_targets() {
        assert!(ok(
            world.cycle_scanner_target(world.snapshot().tick, [1280, 720])
        ));
        if world
            .selected_work_target()
            .is_some_and(|work| work.id == id)
        {
            return;
        }
    }
    panic!("scanner did not offer {id:?}");
}

#[test]
fn manual_mining_accepts_basic_alignment_without_mining_targeting() {
    use crate::{
        ModuleKind,
        equipment::{TargetingTier, WorkTargetId},
    };
    let (mut world, _) = paid(12005);
    module(
        &mut world,
        ModuleAction::Purchase {
            kind: ModuleKind::Targeting(TargetingTier::Basic),
        },
    );
    approach(&mut world);
    let contact = some(some(world.mining_belt_snapshot()).front_contact);
    designate(&mut world, WorkTargetId::Asteroid(contact.asteroid));
    assert!(!world.manual_scanner_target());
    assert!(!world.work_targeting_fit().mining);
    assert!(world.pilot_operates_selected_tool());
    assert_eq!(
        ok(world.request_manual_mining()).contact.asteroid,
        contact.asteroid
    );
}

enum FragmentCase {
    Automatic,
    Manual,
    FullHold,
}

fn buy_ordinary_cargo_leaving_space(world: &mut World, space: u16) {
    use crate::station_services::{CargoUnit, Command, CommodityId};
    let service = some(world.service_snapshot());
    let ordinary_cargo_limit = service.hold_capacity_tonnes - space;
    assert!(service.used_tonnes <= ordinary_cargo_limit);
    for _ in service.used_tonnes..ordinary_cargo_limit {
        let cheapest_legal_tonne = some(
            CommodityId::ALL
                .into_iter()
                .filter(|id| id.unit() == CargoUnit::Tonne && id.departure_legal_weight() == 0)
                .filter_map(|id| world.commodity_quote(id))
                .filter(|quote| quote.stock > 0)
                .min_by_key(|quote| quote.ask_tenths),
        );
        ok(world.request_station_service(
            Command::BuyCommodity(cheapest_legal_tonne.commodity),
            world.snapshot().tick,
        ));
    }
    assert_eq!(
        some(world.service_snapshot()).used_tonnes,
        ordinary_cargo_limit
    );
}

fn paid_fragment_journey(case: FragmentCase) {
    use crate::equipment::WorkTargetId;
    let manual = matches!(case, FragmentCase::Manual);
    let full_hold = matches!(case, FragmentCase::FullHold);
    let (mut world, _) = paid(12005);
    module(&mut world, ModuleAction::PurchaseFuelScoops);
    if full_hold {
        buy_ordinary_cargo_leaving_space(&mut world, 0);
    }
    approach(&mut world);
    let cash = world.credits_tenths();
    let cargo = world.service_snapshot();
    if manual {
        assert_eq!(world.targeting_tier(), None);
        let belt = some(world.mining_belt_snapshot());
        let rock = some(belt.front_contact).asteroid;
        let other = some(belt.bodies.iter().find(|body| body.id != rock)).id;
        designate(&mut world, WorkTargetId::Asteroid(other));
        let before = ok(world.save_bytes());
        assert!(matches!(
            world.request_manual_mining(),
            Err(MiningError::NoTarget)
        ));
        assert_eq!(ok(world.save_bytes()), before);
        designate(&mut world, WorkTargetId::Asteroid(rock));
        ok(world.request_manual_mining());
    } else {
        work(&mut world);
    }
    steps(&mut world, 18);
    let shot = if manual {
        ok(world.request_manual_mining())
    } else {
        work(&mut world)
    };
    let t = world.snapshot().tick;
    let before = ok(world.save_bytes());
    assert_eq!(
        world.request_collect_mined_ore(t - 1),
        Err(MiningError::StaleCommand)
    );
    assert_eq!(
        world.request_collect_mined_ore(t),
        Err(MiningError::NoEligibleOreBody)
    );
    assert_eq!(ok(world.save_bytes()), before);

    assert!(
        world
            .mining_collection_target(shot.contact.asteroid)
            .is_none()
    );
    steps(&mut world, 1);
    if manual {
        let ore = some(world.mining_collection_target(shot.contact.asteroid));
        designate(&mut world, WorkTargetId::Ore(ore.id));
        assert_eq!(
            world.request_manual_ore_collection(),
            Err(MiningError::NoEligibleOreBody)
        );
    }

    // Real flight controls only. Approach the drifting source horizontally, then rotate
    // the lower-forward aperture towards the fragment while stopped.
    for _ in 0..2200 {
        let ore = some(world.mining_collection_target(shot.contact.asteroid));
        let player = some(flight_pose(
            world.snapshot().position,
            world.snapshot().orientation,
        ));
        let horizontal =
            (ore.position.x - player.position.x).hypot(ore.position.z - player.position.z);
        let speed = world.snapshot().speed;
        // The source never stops moving. Waiting for both exact zero ship speed and a
        // moving projected standoff can chase it forever while it climbs beyond the aperture.
        // Brake as soon as the real player is inside the standoff at a low closing speed.
        if horizontal < 70.0 && speed <= 0.7 {
            break;
        }
        let desired = ((2.0 * 9.1 * (horizontal - 58.0).max(0.0) / 18.0).sqrt() as f32).min(30.0);
        ok(world.step(FlightInput {
            throttle: ((desired - speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
            ..FlightInput::default()
        }));
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    stop(&mut world);
    let ore = some(world.mining_collection_target(shot.contact.asteroid));
    let player = some(flight_pose(
        world.snapshot().position,
        world.snapshot().orientation,
    ));
    let delta = crate::docking::Vec3::new(
        ore.position.x - player.position.x,
        ore.position.y - player.position.y,
        ore.position.z - player.position.z,
    );
    assert!(
        delta.dot(delta).sqrt() < 85.0,
        "public approach failed to enter aperture range: player={player:?} ore={ore:?} delta={delta:?}"
    );
    let mut collected = false;
    let mut pitch_ticks = 0;
    for _ in 0..100 {
        let tick = world.snapshot().tick;
        let full_save = full_hold.then(|| ok(world.save_bytes()));
        match if manual {
            let before = ok(world.save_bytes());
            match world.publish_manual_ore_collection(|_| Err::<(), _>("fixture writer refusal")) {
                Ok(Err("fixture writer refusal")) => {
                    assert_eq!(ok(world.save_bytes()), before);
                    let published =
                        ok(ok(world.publish_manual_ore_collection(|bytes| {
                            Ok::<_, ()>(bytes.to_vec())
                        })));
                    assert_eq!(ok(world.save_bytes()), published);
                    Ok(())
                }
                Ok(_) => panic!("refused writer was treated as successful"),
                Err(error) => Err(error),
            }
        } else {
            world.request_collect_mined_ore(tick)
        } {
            Ok(()) => {
                assert!(!full_hold, "a full hold accepted a tonne of ore");
                collected = true;
                break;
            }
            Err(MiningError::HoldFull) if full_hold => {
                assert_eq!(ok(world.save_bytes()), some(full_save));
                assert_eq!(world.service_snapshot(), cargo);
                assert_eq!(world.credits_tenths(), cash);
                let ore = some(world.mining_collection_target(shot.contact.asteroid));
                assert_eq!(ore.quantity, 1);
                let continued = cold(&world);
                assert_eq!(
                    continued.mining_collection_target(shot.contact.asteroid),
                    Some(ore)
                );
                return;
            }
            Err(MiningError::NoEligibleOreBody) => {}
            Err(error) => panic!("unexpected actual scoop refusal: {error:?}"),
        }
        ok(world.step(FlightInput {
            pitch: 1.0,
            ..FlightInput::default()
        }));
        pitch_ticks += 1;
    }
    assert!(
        collected,
        "physical controls never reached the lower-forward fragment: final player={:?} ore={:?}",
        flight_pose(world.snapshot().position, world.snapshot().orientation),
        world.mining_collection_target(shot.contact.asteroid)
    );
    assert_eq!(world.credits_tenths(), cash);
    assert_eq!(world.commodity_quantity(shot.commodity), Some(1));
    assert!(some(world.mining_belt_snapshot()).pending_ore.is_empty());
    let mut loaded = cold(&world);
    assert_eq!(loaded.commodity_quantity(shot.commodity), Some(1));
    let before = ok(loaded.save_bytes());
    let tick = loaded.snapshot().tick;
    assert_eq!(
        loaded.request_collect_mined_ore(tick),
        Err(MiningError::NoEligibleOreBody)
    );
    assert_eq!(ok(loaded.save_bytes()), before);
    // Route away from the empty source with public controls before a normal station sale.
    // Returning the pitch to horizontal avoids a vertical drift on the dock helper.
    for _ in 0..pitch_ticks {
        ok(loaded.step(FlightInput {
            pitch: -1.0,
            ..FlightInput::default()
        }));
    }
    fly_axis(&mut loaded, 0, 0.0, 10.0);
    dock(&mut loaded);
    let tick = loaded.snapshot().tick;
    ok(loaded.request_station_service(
        crate::station_services::Command::SellCommodity(shot.commodity),
        tick,
    ));
    assert_eq!(loaded.commodity_quantity(shot.commodity), Some(0));
    assert!(some(loaded.credits_tenths()) > some(cash));
    let _ = cold(&loaded);
}

#[test]
fn active_trade_lesson_refuses_paid_mining_and_collection_after_continue() {
    use crate::{NavigationTradeAction, station_services::CommodityId};

    let (mut world, _) = paid(12005);
    module(&mut world, ModuleAction::PurchaseFuelScoops);
    for action in [
        NavigationTradeAction::Accept,
        NavigationTradeAction::Plan {
            destination: SystemId::RENAS,
            commodity: CommodityId::Minerals,
        },
    ] {
        let tick = world.snapshot().tick;
        let review = ok(world.review_navigation_trade(action, tick));
        ok(world.prepare_navigation_trade(review, tick)).commit();
    }
    let accepted = some(world.navigation_trade_snapshot());
    assert!(accepted.active.is_some());
    assert_eq!(accepted.reserved_capacity_tonnes, 1);
    let route = some(accepted.attempts[0].plan);
    assert_eq!(route.destination, SystemId::RENAS);
    assert_eq!(route.commodity, CommodityId::Minerals);
    let mut world = cold(&world);
    launch(&mut world);
    let mut world = cold(&world);
    assert_eq!(world.navigation_trade.occupancy().1, 1);
    let restored = some(world.navigation_trade_snapshot());
    assert_eq!(restored.active, accepted.active);
    assert_eq!(restored.reserved_capacity_tonnes, 1);
    assert_eq!(restored.attempts[0].plan, Some(route));
    assert!(
        world
            .prepare_mining_intake_account(CommodityId::Alloys)
            .is_ok()
    );
    let before = ok(world.save_bytes());
    let tick = world.snapshot().tick;
    let tool = ok(world.mining_tool_authority());
    assert_eq!(
        world.request_mining(tool, tick),
        Err(MiningError::ProtectedActivity)
    );
    assert_eq!(
        world.request_collect_mined_ore(tick),
        Err(MiningError::ProtectedActivity)
    );
    assert_eq!(ok(world.save_bytes()), before);
}

#[test]
fn explicit_max_owns_stored_mining_tool_and_reversible_exchange_preserves_shared_pools() {
    use crate::{ModuleKind, ModuleSlot, XyzzyAction};
    let mut world = ok(World::new_commander(12005));
    let review = ok(world.review_xyzzy(XyzzyAction::Enter, 0));
    ok(world.prepare_xyzzy(review, 0)).commit();
    let items = some(world.modular_equipment_snapshot()).items;
    let mining = some(
        items
            .iter()
            .find(|i| i.kind == ModuleKind::MiningLaser)
            .copied(),
    );
    let naval = some(
        items
            .iter()
            .find(|i| i.kind == ModuleKind::NavalLaser)
            .copied(),
    );
    assert_eq!(mining.slot, None);
    assert_eq!(naval.slot, Some(ModuleSlot::FrontLaser));
    use crate::station_services::{CargoUnit, Command, CommodityId};
    for commodity in CommodityId::ALL
        .into_iter()
        .filter(|id| id.unit() == CargoUnit::Tonne && id.departure_legal_weight() == 0)
    {
        loop {
            let service = some(world.service_snapshot());
            if service.used_tonnes == service.hold_capacity_tonnes
                || some(world.commodity_quote(commodity)).stock == 0
            {
                break;
            }
            let tick = world.snapshot().tick;
            ok(world.request_station_service(Command::BuyCommodity(commodity), tick));
        }
    }
    let full = some(world.service_snapshot());
    assert_eq!(full.used_tonnes, full.hold_capacity_tonnes);
    let unchanged = ok(world.save_bytes());
    assert_eq!(
        world.prepare_mining_intake_account(CommodityId::Alloys),
        Err(MiningError::HoldFull)
    );
    assert!(
        world
            .prepare_mining_intake_account(CommodityId::Gold)
            .is_ok()
    );
    assert_eq!(ok(world.save_bytes()), unchanged);
    launch(&mut world);
    stop(&mut world);
    let target = some(world.mining_belt_snapshot()).bodies[0].id;
    ok(world.cycle_target_filter());
    let tick = world.snapshot().tick;
    ok(world.cycle_targeting_with_work(
        tick,
        crate::TargetingViewport {
            size: [800, 600],
            front: Vec::new(),
        },
        &[crate::equipment::WorkTargetId::Asteroid(target)],
    ));
    let cash = world.credits_tenths();
    let pools = world.flight_resources_snapshot();
    ok(world.select_auto_mining_tool());
    assert_eq!(some(world.fitted_mining_tool()).item, mining.id);
    assert_eq!(world.credits_tenths(), cash);
    assert_eq!(world.flight_resources_snapshot(), pools);
    let before = ok(world.save_bytes());
    assert_eq!(world.auto_mine_tick(target), "Cargo hold full");
    assert_eq!(ok(world.save_bytes()), before);
    let mut cold_world = cold(&world);
    world.cancel_targeting();
    assert_eq!(world.auto_mine_tick(target), "Target released");
    assert_eq!(ok(world.save_bytes()), before);
    ok(world.restore_auto_mining_tool());
    ok(cold_world.restore_auto_mining_tool());
    for restored in [&mut world, &mut cold_world] {
        let fit = some(restored.modular_equipment_snapshot());
        assert_eq!(
            some(fit.items.iter().find(|item| item.id == naval.id)).slot,
            Some(ModuleSlot::FrontLaser)
        );
        assert_eq!(
            some(fit.items.iter().find(|item| item.id == mining.id)).slot,
            None
        );
        let before = ok(restored.save_bytes());
        ok(restored.restore_auto_mining_tool());
        assert_eq!(ok(restored.save_bytes()), before);
        assert_eq!(restored.flight_resources_snapshot(), pools);
        assert_eq!(restored.credits_tenths(), cash);
    }
    let _ = cold(&world);
}
#[test]
fn genuinely_paid_tool_applies_original_partial_damage_then_releases_pending_ore_without_cargo_or_cash_credit()
 {
    let (mut w, item) = paid(12005);
    approach(&mut w);
    let cash = w.credits_tenths();
    let cargo = w.service_snapshot();
    let opening = w.raw_service_projection().map(|s| s.revision);
    let first = work(&mut w);
    assert_eq!(
        (first.item_id, first.extracted_units, first.remaining_energy),
        (item, 0, 50.0)
    );
    assert!(some(w.mining_belt_snapshot()).pending_ore.is_empty());
    let fresh = ok(w.mining_tool_authority());
    let tick = w.snapshot().tick;
    let before = ok(w.save_bytes());
    assert_eq!(w.request_mining(fresh, tick), Err(MiningError::Resources));
    assert_eq!(ok(w.save_bytes()), before);
    let resources = some(w.flight_resources_snapshot());
    assert_eq!(
        (
            resources.energy_hundredths,
            resources.heat_fifths,
            resources.cooldown_ticks
        ),
        (37900, 50, 18)
    );
    let mut loaded = cold(&w);
    steps(&mut w, 18);
    steps(&mut loaded, 18);
    let second = work(&mut w);
    let copy = work(&mut loaded);
    assert_eq!(second, copy);
    assert_eq!((second.extracted_units, second.remaining_energy), (1, 0.0));
    let pending = some(w.mining_belt_snapshot()).pending_ore;
    assert_eq!(pending.len(), 1);
    assert_eq!(
        (
            pending[0].id.asteroid(),
            pending[0].id.fragment(),
            pending[0].quantity
        ),
        (first.contact.asteroid, 0, 1)
    );
    assert_eq!(w.service_snapshot(), cargo);
    assert_eq!(w.credits_tenths(), cash);
    assert_eq!(w.raw_service_projection().map(|s| s.revision), opening);
    assert_eq!(some(w.flight_resources_snapshot()).heat_fifths, 82);
    let _continued = cold(&w);
}
#[test]
fn retained_mining_depletion_without_the_matching_discharge_refuses_save_and_restore() {
    let (mut world, _) = paid(12005);
    approach(&mut world);
    work(&mut world);
    steps(&mut world, 18);
    let terminal = work(&mut world);
    assert!(terminal.extracted_units > 0);
    assert!(!some(world.mining_belt_snapshot()).pending_ore.is_empty());
    let mut continued = cold(&world);
    assert_eq!(
        continued.mining_belt_snapshot(),
        world.mining_belt_snapshot()
    );
    assert_eq!(continued.combat.emissions, world.combat.emissions);
    let accepted = ok(continued.save_bytes());

    // Keep the actual paid work, ore and exact contact. Remove only the
    // terminal command from the saved discharge high-water mark.
    let mut missing_discharge = cold(&world);
    let last = some(missing_discharge.mining.strokes().last());
    assert_eq!(last.emission, missing_discharge.combat.emissions);
    missing_discharge.combat.emissions -= 1;
    assert_eq!(
        missing_discharge.validate_mining_work(&missing_discharge.modular),
        Err(crate::save::SaveError::InvalidState(
            "mining source, contact or discharge provenance",
        ))
    );
    assert!(missing_discharge.save_bytes().is_err());
    let malformed = ok(missing_discharge.unchecked_test_save());
    assert!(continued.restore_bytes(&malformed).is_err());
    assert_eq!(ok(continued.save_bytes()), accepted);
}

#[test]
fn paid_terminal_depletion_without_its_discharge_refuses_save_and_cold_restore() {
    use crate::save::SaveError;

    let (mut world, _) = paid(12005);
    approach(&mut world);
    work(&mut world);
    steps(&mut world, 18);
    assert_eq!(work(&mut world).extracted_units, 1);
    let mut candidate = cold(&world);
    let terminal = some(candidate.mining.strokes().last());
    let clock = terminal.physical_tick;
    let body = terminal.contact.asteroid.ordinal();
    let emissions = candidate.combat.emissions;
    assert!(candidate.damage.remove_mining_spend_for_test(clock, body));
    assert_eq!(candidate.combat.emissions, emissions);
    ok(candidate.validate_mining_work(&candidate.modular));
    assert_eq!(
        candidate.mining_belt_snapshot(),
        world.mining_belt_snapshot()
    );
    assert_eq!(
        candidate.flight_resources_snapshot(),
        world.flight_resources_snapshot()
    );

    let invalid = SaveError::InvalidState("player resource replay");
    assert_eq!(candidate.save_bytes(), Err(invalid));
    let invalid_save = ok(candidate.unchecked_test_save());
    assert_eq!(World::from_save_bytes(&invalid_save).err(), Some(invalid));
    let before = ok(world.save_bytes());
    assert_eq!(world.restore_bytes(&invalid_save), Err(invalid));
    assert_eq!(ok(world.save_bytes()), before);
}
#[test]
fn actual_lease_scope_and_emission_refuse_cross_continue_stale_pause_and_failed_restore_without_a_stroke()
 {
    let (mut w, _) = paid(12005);
    approach(&mut w);
    let bytes = ok(w.save_bytes());
    let mut w = ok(World::from_save_bytes(&bytes));
    let tool = ok(w.mining_tool_authority());
    let mut other = ok(World::from_save_bytes(&bytes));
    let other_tool = ok(other.mining_tool_authority());
    assert_eq!(tool.epoch, other_tool.epoch);
    assert_eq!(tool.item_id, other_tool.item_id);
    assert_eq!(tool.account_revision, other_tool.account_revision);
    assert_eq!(tool.opening_emission, other_tool.opening_emission);
    let before = ok(other.save_bytes());
    let t = other.snapshot().tick;
    assert_eq!(
        other.request_mining(tool, t),
        Err(MiningError::NoCompatibleFittedTool)
    );
    assert_eq!(ok(other.save_bytes()), before);
    let tool = ok(other.mining_tool_authority());
    assert_eq!(
        other.request_mining(tool, t - 1),
        Err(MiningError::StaleCommand)
    );
    assert_eq!(ok(other.save_bytes()), before);
    ok(other.restore_bytes(&bytes));
    let t = other.snapshot().tick;
    assert_eq!(
        other.request_mining(other_tool, t),
        Err(MiningError::NoCompatibleFittedTool)
    );
    let own = ok(other.mining_tool_authority());
    let before = ok(other.save_bytes());
    assert!(other.restore_bytes(&bytes[..bytes.len() - 1]).is_err());
    assert_eq!(ok(other.save_bytes()), before);
    assert_eq!(ok(other.request_mining(own, t)).extracted_units, 0);
    let stale = ok(w.mining_tool_authority());
    work(&mut w);
    steps(&mut w, 18);
    let before = ok(w.save_bytes());
    let t = w.snapshot().tick;
    assert_eq!(
        w.request_mining(stale, t),
        Err(MiningError::NoCompatibleFittedTool)
    );
    assert_eq!(ok(w.save_bytes()), before);
    let tool = ok(w.mining_tool_authority());
    ok(w.request_pause(true, t));
    let paused = ok(w.save_bytes());
    assert_eq!(w.request_mining(tool, t), Err(MiningError::Paused));
    assert_eq!(ok(w.save_bytes()), paused);
    assert!(w.restore_bytes(&bytes[..bytes.len() - 1]).is_err());
    assert_eq!(ok(w.save_bytes()), paused);
}
#[test]
fn no_scoops_is_an_honest_no_transfer_and_no_market_sale_source_after_actual_paid_depletion() {
    let (mut w, item) = paid(12005);
    approach(&mut w);
    work(&mut w);
    steps(&mut w, 18);
    let shot = work(&mut w);
    let before = ok(w.save_bytes());
    let t = w.snapshot().tick;
    assert_eq!(w.request_collect_mined_ore(t), Err(MiningError::NoScoops));
    assert_eq!(ok(w.save_bytes()), before);
    fly_axis(&mut w, 0, 0.0, 10.0);
    dock(&mut w);
    assert_eq!(w.commodity_quantity(shot.commodity), Some(0));
    let before = ok(w.save_bytes());
    let t = w.snapshot().tick;
    assert_eq!(
        w.request_station_service(
            crate::station_services::Command::SellCommodity(shot.commodity),
            t
        ),
        Err(crate::MissionError::Service(
            crate::station_services::Error::NoSellableCargo
        ))
    );
    assert_eq!(ok(w.save_bytes()), before);
    assert_eq!(some(w.fitted_mining_tool()).item, item);
    let _continued = cold(&w);
}
#[test]
fn paid_store_refit_invalidates_capability_but_never_resets_retained_work_or_shared_energy() {
    let (mut w, item) = paid(12005);
    approach(&mut w);
    work(&mut w);
    fly_axis(&mut w, 0, 0.0, 10.0);
    dock(&mut w);
    let old = ok(w.mining_tool_authority());
    let before = some(w.mining_belt_snapshot()).bodies;
    module(&mut w, ModuleAction::Store { item });
    assert!(w.mining_tool_authority().is_err());
    module(
        &mut w,
        ModuleAction::Install {
            item,
            replacing: None,
        },
    );
    assert_eq!(some(w.mining_belt_snapshot()).bodies, before);
    approach(&mut w);
    let t = w.snapshot().tick;
    let bytes = ok(w.save_bytes());
    assert_eq!(
        w.request_mining(old, t),
        Err(MiningError::NoCompatibleFittedTool)
    );
    assert_eq!(ok(w.save_bytes()), bytes);
    assert_eq!(work(&mut w).extracted_units, 1);
    let _continued = cold(&w);
}
pub(in crate::flight) fn with_depleted_asteroid() -> World {
    let (mut world, _) = paid(12005);
    approach(&mut world);
    work(&mut world);
    steps(&mut world, 18);
    work(&mut world);
    cold(&world)
}

#[test]
fn actual_jump_expires_uncollected_ore_and_cold_return_never_releases_the_same_body_twice() {
    let mut w = with_depleted_asteroid();
    assert_eq!(some(w.mining_belt_snapshot()).pending_ore.len(), 1);
    let tick = w.snapshot().tick;
    ok(w.request_jump(SystemId::RENAS, tick));
    steps(&mut w, crate::navigation::BASIC_SPOOL_TICKS as usize);
    assert!(w.mining_belt_snapshot().is_none());
    let mut w = cold(&w);
    dock(&mut w);
    if some(w.snapshot().navigation).fuel_units < 34 {
        let t = w.snapshot().tick;
        ok(w.request_refuel(t));
    }
    crate::flight::equipment::tests::journey(&mut w, SystemId::AVENOR);
    let belt = some(w.mining_belt_snapshot());
    assert_eq!(belt.bodies[0].remaining_energy, 0.0);
    assert!(belt.pending_ore.is_empty());
    assert_eq!(w.mining.work_count(), 2);
    let _continued = cold(&w);
}
#[test]
fn unchanged_pulse_and_real_swept_hull_obey_the_visible_source_rock_without_mining_it() {
    let mut w = ok(World::new_commander(12005));
    launch(&mut w);
    stop(&mut w);
    let rock = some(w.mining_belt_snapshot()).bodies[0];
    aim_at(&mut w, rock.position);
    let mut outside = None;
    for _ in 0..12000 {
        let pose = some(flight_pose(w.snapshot().position, w.snapshot().orientation));
        if let Some(contact) = w.mining_beam_contact(pose, MINING_RANGE + 2.0) {
            assert_eq!(contact.asteroid, rock.id);
            if contact.distance <= MINING_RANGE {
                break;
            }
            outside = Some(ok(w.save_bytes()));
        }
        let speed = w.snapshot().speed;
        // At 3 m/s in cockpit speed units, the simulation advances at most 0.9 world metres per tick.
        ok(w.step(FlightInput {
            throttle: ((3.0 - speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
            ..FlightInput::default()
        }));
        assert_eq!(w.snapshot().motion_refusal, None);
    }
    let mut outside = ok(World::from_save_bytes(&some(outside)));
    assert!(some(outside.mining_belt_snapshot()).front_contact.is_none());
    let tick = outside.snapshot().tick;
    assert!(!matches!(
        ok(outside.request_fire_front_pulse(tick)).contact,
        PulseContact::AsteroidBlocked { .. }
    ));
    let belt = some(w.mining_belt_snapshot());
    let mining_contact = some(belt.front_contact);
    assert!(((MINING_RANGE - 1.0)..=MINING_RANGE).contains(&mining_contact.distance));
    let before = belt.bodies;
    let tick = w.snapshot().tick;
    let shot = ok(w.request_fire_front_pulse(tick));
    let PulseContact::AsteroidBlocked { id, distance } = shot.contact else {
        panic!("pulse missed the same visible asteroid: {:?}", shot.contact);
    };
    assert_eq!(id, mining_contact.asteroid);
    assert_eq!(distance.to_bits(), mining_contact.distance.to_bits());
    assert_eq!(some(w.mining_belt_snapshot()).bodies, before);
    assert_eq!(w.mining.work_count(), 0);
    let mut collided = false;
    for _ in 0..900 {
        let before = w.snapshot();
        ok(w.step(FlightInput {
            throttle: 1.0,
            ..FlightInput::default()
        }));
        if w.snapshot().motion_refusal == Some(MotionRefusal::AsteroidContact) {
            assert_eq!(w.snapshot().position, before.position);
            assert_eq!(w.snapshot().speed, 0.0);
            collided = true;
            break;
        }
    }
    assert!(collided);
    let _continued = cold(&w);
}
#[test]
fn all_provider_rock_envelopes_clear_the_actual_celestial_scene() {
    let w = ok(World::new_commander(12005));
    let scene = some(w.celestial_snapshot());
    for rock in some(w.mining_belt_snapshot()).bodies {
        let p = [
            rock.position.x as f32,
            rock.position.y as f32,
            rock.position.z as f32,
        ];
        for body in [scene.planet, scene.sun] {
            assert!(!body.blocks_motion(p, p, rock.bounding_radius()));
        }
    }
}
#[test]
fn explicit_old_fifteen_save_refuses_before_mining_state_changes() {
    // Codec compatibility fixture only; no gameplay yield, item, pose or money is injected.
    let mut fresh = ok(World::new_commander(12005));
    let old = ok(crate::flight::persistence::unsupported_version_test_input(
        &fresh, 15,
    ));
    assert_eq!(u16::from_le_bytes([old[8], old[9]]), 15);
    assert!(matches!(
        World::from_save_bytes(&old),
        Err(crate::save::SaveError::UnsupportedVersion)
    ));
    let before = ok(fresh.save_bytes());
    assert_eq!(
        fresh.restore_bytes(&old),
        Err(crate::save::SaveError::UnsupportedVersion)
    );
    assert_eq!(ok(fresh.save_bytes()), before);
}
fn reject_historical_stroke_speed(world: &World, speed: f32) {
    let mut candidate = cold(world);
    let mut hit = candidate.mining.strokes()[0].clone();
    assert!(hit.world_tick < candidate.snapshot().tick);
    hit.speed = speed;
    let opening = candidate.mining.before_emission(hit.emission);
    candidate.mining = ok(opening.prepare_work(hit, OreGeometry::Authored)).0;
    let bytes = ok(candidate.unchecked_test_save());
    assert!(World::from_save_bytes(&bytes).is_err());
}

#[test]
fn original_work_has_no_invented_slow_speed_gate_and_never_changes_player_motion() {
    let (mut w, _) = paid(12005);
    approach(&mut w);
    for _ in 0..90 {
        ok(w.step(FlightInput {
            throttle: 1.0,
            ..FlightInput::default()
        }));
    }
    let motion = w.snapshot();
    assert!(motion.speed > 2.0);
    let shot = work(&mut w);
    assert_eq!(shot.remaining_energy, 50.0);
    assert_eq!(w.snapshot(), motion);
    steps(&mut w, 1);
    reject_historical_stroke_speed(&w, 40.0);
    let _continued = cold(&w);
}

#[test]
fn paid_mining_round_trips_after_a_public_change_to_born_energy_fit() {
    let (mut world, tool) = paid(12005);
    let inventory = some(world.modular_equipment_snapshot());
    let energy = inventory
        .items
        .iter()
        .find(|item| item.kind == crate::ModuleKind::BasicEnergySystem)
        .unwrap_or_else(|| panic!("missing born energy system"));
    let energy = energy.id;
    assert_eq!(
        module(&mut world, ModuleAction::Store { item: energy }),
        energy
    );
    approach(&mut world);
    assert_eq!(work(&mut world).item_id, tool);
    let loaded = cold(&world);
    assert_eq!(
        loaded.modular_equipment_snapshot(),
        world.modular_equipment_snapshot()
    );
}

#[test]
fn secret_outfit_preserves_paid_mining_work_custody_and_refuses_inflight_reactivation() {
    let (mut w, item) = paid(15603);
    let tick = w.snapshot().tick;
    let review = ok(w.review_xyzzy(crate::XyzzyAction::Enter, tick));
    ok(w.prepare_xyzzy(review, tick)).commit();
    let naval = some(w.front_laser_snapshot()).fitted_item_id;
    module(
        &mut w,
        ModuleAction::Install {
            item,
            replacing: Some(naval),
        },
    );
    approach(&mut w);
    work(&mut w);
    steps(&mut w, 18);
    assert_eq!(work(&mut w).extracted_units, 1);
    let before = ok(w.save_bytes());
    let belt = w.mining_belt_snapshot();
    let cargo = w.service_snapshot();
    assert_eq!(
        w.review_xyzzy(crate::XyzzyAction::Enter, w.snapshot().tick),
        Err(crate::XyzzyError::BerthRequired)
    );
    assert_eq!(ok(w.save_bytes()), before);
    let continued = cold(&w);
    assert_eq!(continued.mining_belt_snapshot(), belt);
    assert_eq!(continued.service_snapshot(), cargo);
    assert_eq!(some(continued.fitted_mining_tool()).item, item);
    assert_eq!(some(continued.mining_belt_snapshot()).pending_ore.len(), 1);
}

#[test]
fn peregrine_stroke_cannot_be_relabelled_as_a_later_medusa_visit() {
    let (mut world, _) = paid(12005);
    approach(&mut world);
    work(&mut world);
    crate::flight::missiles::tests::issue_medusa_at_renas(&mut world);
    crate::flight::equipment::tests::journey(&mut world, SystemId::AVENOR);
    launch(&mut world);
    let mut continued = cold(&world);
    let original = continued.mining.strokes()[0].clone();
    let later = some(continued.combat_identity());
    assert_eq!(later.system, original.owner.system);
    assert!(later.visit > original.owner.visit);
    assert!(world.xyzzy_medusa_active());
    let bytes = ok(continued.save_bytes());
    for (world_tick, physical_tick) in [
        (original.world_tick, original.physical_tick),
        (continued.snapshot().tick, original.physical_tick),
        (original.world_tick, continued.combat.physical_tick()),
    ] {
        let mut forged = cold(&continued);
        let mut hit = original.clone();
        hit.owner.visit = later.visit;
        hit.world_tick = world_tick;
        hit.peers.world_tick = world_tick;
        hit.physical_tick = physical_tick;
        assert!(
            continued
                .validate_mining_visit(hit.owner, world_tick, physical_tick)
                .is_err()
        );
        forged.mining = ok(forged
            .mining
            .before_emission(hit.emission)
            .prepare_work(hit, OreGeometry::Authored))
        .0;
        assert!(
            continued
                .restore_bytes(&ok(forged.unchecked_test_save()))
                .is_err()
        );
        assert_eq!(ok(continued.save_bytes()), bytes);
    }
}

#[test]
fn medusa_mining_above_peregrine_speed_repeats_and_replays_cold() {
    let mut world = ok(World::new_commander(12005));
    let issue = ok(world.review_xyzzy(crate::XyzzyAction::ActivateMedusa, 0));
    ok(world.prepare_xyzzy(issue, 0)).commit();
    let items = some(world.modular_equipment_snapshot()).items;
    let mining = some(
        items
            .iter()
            .find(|item| item.kind == crate::ModuleKind::MiningLaser),
    );
    let front = some(
        items
            .iter()
            .find(|item| item.slot == Some(crate::ModuleSlot::FrontLaser)),
    );
    module(
        &mut world,
        ModuleAction::Install {
            item: mining.id,
            replacing: Some(front.id),
        },
    );
    launch(&mut world);
    stop(&mut world);
    let rock = some(world.mining_belt_snapshot()).bodies[0];
    aim_at(&mut world, rock.position);
    for _ in 0..1800 {
        let snapshot = some(world.mining_belt_snapshot());
        if world.snapshot().speed > 40.0
            && snapshot
                .front_contact
                .is_some_and(|hit| hit.asteroid == rock.id)
        {
            let first = work(&mut world);
            assert_eq!(first.contact.asteroid, rock.id);
            world = cold(&world);
            steps(&mut world, 20);
            reject_historical_stroke_speed(&world, 50.4);
            assert!(world.snapshot().speed > 40.0);
            assert_eq!(work(&mut world).contact.asteroid, rock.id);
            stop(&mut world);
            assert_eq!(cold(&world).mining.strokes().len(), 2);
            return;
        }
        ok(world.step(FlightInput {
            throttle: 1.0,
            ..Default::default()
        }));
    }
    panic!("Medusa did not reach a native mining contact at speed");
}

fn measured_permit(seed: u64, fill_unreserved_hold: bool) -> World {
    use crate::{ExtractionAction, ModuleKind, equipment::TargetingTier};
    let mut w = if fill_unreserved_hold {
        paid_with_full_hold_budget(seed)
    } else {
        paid(seed).0
    };
    assert!(
        w.review_measured_extraction(ExtractionAction::Accept)
            .is_none()
    );
    for kind in [
        ModuleKind::Targeting(TargetingTier::Basic),
        ModuleKind::MiningTargeting,
        ModuleKind::FuelScoops,
    ] {
        module(&mut w, ModuleAction::Purchase { kind });
    }
    if fill_unreserved_hold {
        buy_ordinary_cargo_leaving_space(&mut w, 12);
    }
    let offer = some(w.review_measured_extraction(ExtractionAction::Accept));
    let initial = ok(w.save_bytes());
    assert!(
        w.publish_measured_extraction(offer, |_| Err::<(), _>("disk full"))
            .is_err()
    );
    assert_eq!(ok(w.save_bytes()), initial);
    ok(w.publish_measured_extraction(offer, |_| Ok::<_, String>(())));
    if fill_unreserved_hold {
        let service = some(w.service_snapshot());
        assert_eq!(service.used_tonnes, service.hold_capacity_tonnes);
    }
    assert_eq!(w.measured_extraction_counts(), Some((0, 0)));
    assert!(
        w.review_measured_extraction(ExtractionAction::Accept)
            .is_none()
    );
    cold(&w)
}

#[test]
fn measured_extraction_reserved_permit_can_be_returned_unpaid_after_cold_continue() {
    use crate::ExtractionAction;
    let mut w = measured_permit(12005, false);
    assert!(w.manager_entry("G12").objective.contains("field 5, rock 0"));
    let cash = w.credits_tenths();
    let held = some(w.service_snapshot()).used_tonnes;
    assert!(
        w.review_measured_extraction(ExtractionAction::Receive)
            .is_none()
    );
    let review = some(w.review_measured_extraction(ExtractionAction::Return));
    ok(w.publish_measured_extraction(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), cash);
    assert_eq!(some(w.service_snapshot()).used_tonnes + 12, held);
    assert_eq!(w.manager_entry("G12").state, crate::MissionState::Closed);
    assert!(!w.extraction_clue());
    assert!(
        w.review_measured_extraction(ExtractionAction::Return)
            .is_none()
    );
}

#[test]
fn returning_measured_extraction_keeps_the_independent_field_relief_cargo_after_continue() {
    use crate::ExtractionAction;
    let mut world = measured_permit(12005, false);
    let tick = world.snapshot().tick;
    ok(world.request_refuel(tick));
    let relief = ok(world.review_field_relief_desk());
    ok(world.prepare_field_relief(relief)).commit();
    let mut world = cold(&world);
    let held = some(world.service_snapshot()).used_tonnes;
    let cash = world.credits_tenths();
    let extraction = some(world.review_measured_extraction(ExtractionAction::Return));
    ok(world.publish_measured_extraction(extraction, |_| Ok::<_, String>(())));
    let world = cold(&world);
    assert_eq!(some(world.service_snapshot()).used_tonnes + 12, held);
    assert_eq!(world.credits_tenths(), cash);
    assert!(!world.extraction_clue());
    assert_eq!(
        ok(world.review_field_relief_desk()).action,
        crate::flight::ReliefAction::Return
    );
}

#[test]
fn measured_extraction_and_three_wayfarer_families_share_one_earned_hold() {
    use crate::flight::solar::tests::{journey_by_clinic_corridor, journey_to_orbital};
    use crate::{ClinicAction, ExtractionAction, RepairAction};

    let bytes = include_bytes!(
        "../../../../../integration/g12-measured-extraction/renas-before-grading.meridian"
    );
    let mut world = ok(World::from_save_bytes(bytes));
    let process = some(world.review_measured_extraction(ExtractionAction::Process));
    ok(world.publish_measured_extraction(process, |_| Ok::<_, String>(())));
    let opening_hold = some(world.service_snapshot()).used_tonnes;
    assert_eq!(world.measured_extraction_products().len(), 12);
    ok(world.request_refuel(world.snapshot().tick));
    for system in [91, 109, 61, 152, 98, 85] {
        journey_by_clinic_corridor(&mut world, SystemId { galaxy: 0, system });
    }

    let repair = ok(world.review_repair(RepairAction::Collect));
    ok(world.prepare_repair(repair)).commit();
    let clinic = ok(world.review_clinic(ClinicAction::Collect));
    ok(world.prepare_clinic(clinic)).commit();
    assert_eq!(some(world.service_snapshot()).used_tonnes, opening_hold + 3);
    assert_eq!(world.original_service_occupancy().1, 3);
    assert!(world.review_clinic(ClinicAction::Collect).is_err());

    let relief = some(world.review_mutual_contribution());
    let cash = world.credits_tenths();
    let saved = ok(world.save_bytes());
    assert!(
        world
            .publish_mutual_contribution(relief, true, |_| -> Result<(), String> {
                panic!("a fourth service cannot publish a contribution")
            })
            .is_err()
    );
    assert_eq!(ok(world.save_bytes()), saved);
    ok(world.publish_mutual_contribution(relief, false, |_| Ok::<_, String>(())));
    let mut world = cold(&world);
    assert_eq!(world.credits_tenths(), cash);
    assert_eq!(world.mutual_contribution_count(), 0);
    assert!(world.review_mutual_contribution().is_none());

    journey_to_orbital(&mut world, SystemId::CELALEN, true);
    for _ in 0..2 {
        let handover = ok(world.review_clinic_desk());
        ok(world.prepare_clinic(handover)).commit();
    }
    let seed = ok(world.review_seed_transfer(ClinicAction::Collect));
    ok(world.prepare_clinic(seed)).commit();
    let world = cold(&world);
    assert_eq!(some(world.service_snapshot()).used_tonnes, opening_hold + 5);
    assert_eq!(world.original_service_occupancy().1, 3);
    let products = world.measured_extraction_products();
    assert_eq!(products.len(), 12);
    assert!(
        products
            .iter()
            .all(|p| p.custody == crate::ExtractionCustody::Held)
    );
}

fn measured_approach(w: &mut World, point: impl Fn(&World) -> crate::docking::Vec3, scoop: bool) {
    measured_approach_at(w, point, scoop, if scoop { 50.0 } else { 1100.0 });
}

fn measured_approach_at(
    w: &mut World,
    point: impl Fn(&World) -> crate::docking::Vec3,
    scoop: bool,
    stop_at: f64,
) {
    use crate::docking::Vec3;
    for _ in 0..32000 {
        let s = w.snapshot();
        let p = some(flight_pose(s.position, s.orientation));
        let q = point(w);
        let delta = Vec3::new(q.x - p.position.x, q.y - p.position.y, q.z - p.position.z);
        let d = delta.dot(delta).sqrt();
        let local = p.orientation.inverse_coordinates(delta);
        let pitch = local.y.atan2(local.x.hypot(local.z));
        let yaw = local.x.atan2(local.z);
        let aperture = scoop && d < 73.;
        let angle = if aperture { 0.68 } else { 0.0 };

        let speed = if yaw.abs() > 0.08 || pitch.abs() > 0.09 || aperture {
            0.
        } else {
            ((d - stop_at).max(0.) * 0.65).sqrt().min(32.) as f32
        };
        if s.speed == 0.0
            && if scoop {
                aperture && (pitch + angle).abs() < 0.02 && yaw.abs() < 0.02
            } else {
                d < stop_at + 1. && local.x.hypot(local.y) < 0.5 && local.z > 0.
            }
        {
            if scoop {
                ok(w.step(FlightInput::default()));
            }
            return;
        }
        ok(w.step(FlightInput {
            pitch: ((pitch + angle) / (0.7 / 60.)).clamp(-1., 1.) as f32,
            yaw: (yaw / (0.65 / 60.)).clamp(-1., 1.) as f32,
            throttle: ((speed - s.speed) / (9.1 / 60.)).clamp(-1., 1.),
            ..FlightInput::default()
        }));
        assert_eq!(
            w.snapshot().motion_refusal,
            None,
            "distance {d}, scoop {scoop}"
        );
    }
    panic!(
        "could not approach actual target {:?} from {:?}",
        point(w),
        w.snapshot().position
    );
}

fn measured_release(fill_unreserved_hold: bool) -> World {
    use crate::equipment::WorkTargetId;
    let mut w = measured_permit(12005, fill_unreserved_hold);
    launch(&mut w);
    stop(&mut w);
    let body = some(w.mining_belt_snapshot()).bodies[4];
    measured_approach(&mut w, |_| body.position, false);
    designate(&mut w, WorkTargetId::Asteroid(body.id));
    for _ in 0..5000 {
        if some(w.mining_belt_snapshot()).bodies[4].extracted_units == 20 {
            break;
        }
        ok(w.step(FlightInput::default()));
    }
    assert_eq!(
        some(w.mining_belt_snapshot()).bodies[4].extracted_units,
        20,
        "{:?}",
        w.automatic_work_status()
    );
    w.cancel_targeting();
    w
}

#[test]
fn measured_extraction_collects_twelve_originals_and_settles_once_at_renas() {
    use crate::ExtractionAction;
    let mut w = measured_release(true);
    let issued = some(w.mining_belt_snapshot()).pending_ore;
    let cash = w.credits_tenths();
    let ordinary_minerals = w.commodity_quantity(crate::station_services::CommodityId::Minerals);
    for ore in issued.iter().take(12) {
        measured_approach(&mut w, |w| some(w.mining_ore_target(ore.id)).position, true);
        designate(&mut w, crate::equipment::WorkTargetId::Ore(ore.id));
        if !w.pilot_operates_selected_tool() {
            ok(w.toggle_scanner_assistance());
        }
        ok(w.request_manual_ore_collection());
        w.cancel_targeting();
        assert_eq!(
            w.measured_extraction_counts(),
            Some((u16::from(ore.id.fragment()) + 1, 0))
        );
        assert_eq!(
            w.commodity_quantity(crate::station_services::CommodityId::Minerals),
            ordinary_minerals
        );
    }
    let mut w = cold(&w);
    ok(w.request_jump(SystemId::RENAS, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    for _ in 0..ticks {
        ok(w.step(FlightInput::default()));
    }
    dock(&mut w);
    let process = some(w.review_measured_extraction(ExtractionAction::Process));
    ok(w.publish_measured_extraction(process, |_| Ok::<_, String>(())));
    let mut w = cold(&w);
    assert_eq!(w.measured_extraction_counts(), Some((12, 12)));
    let products = w.measured_extraction_products();
    assert_eq!(products.len(), 12);
    for (i, p) in products.iter().enumerate() {
        assert_eq!(usize::from(p.input.fragment()), i);
        assert_eq!(p.mass_kg, 1000);
        assert_eq!(p.custody, crate::ExtractionCustody::Held);
        assert!(
            p.permission_revision < p.intake_revision && p.intake_revision < p.processing_revision
        );
    }
    assert_eq!(w.credits_tenths(), cash);
    let receive = some(w.review_measured_extraction(ExtractionAction::Receive));
    ok(w.publish_measured_extraction(receive, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), cash.map(|v| v + 8900));
    assert!(w.extraction_clue());
    assert!(
        w.review_measured_extraction(ExtractionAction::Receive)
            .is_none()
    );
}

#[test]
fn measured_extraction_partial_departure_preserves_raw_for_unpaid_return() {
    use crate::ExtractionAction;
    let mut w = measured_release(false);
    let ore = some(w.mining_belt_snapshot()).pending_ore[0];
    measured_approach(&mut w, |w| some(w.mining_ore_target(ore.id)).position, true);
    ok(w.request_collect_mined_ore(w.snapshot().tick));
    let full = some(w.service_snapshot()).used_tonnes;
    ok(w.request_jump(SystemId::RENAS, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    for _ in 0..ticks {
        ok(w.step(FlightInput::default()));
    }
    dock(&mut w);
    let mut w = cold(&w);
    assert_eq!(some(w.service_snapshot()).used_tonnes + 11, full);
    assert!(w.extraction_return_due());
    assert!(w.manager_entry("G12").objective.contains("without payment"));
    assert!(
        w.review_measured_extraction(ExtractionAction::Process)
            .is_none()
    );
    crate::flight::equipment::tests::journey(&mut w, SystemId::AVENOR);
    let cash = w.credits_tenths();
    let review = some(w.review_measured_extraction(ExtractionAction::Return));
    ok(w.publish_measured_extraction(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(some(w.service_snapshot()).used_tonnes + 12, full);
    assert_eq!(w.credits_tenths(), cash);
    assert!(!w.extraction_clue());
}

#[test]
fn ordinary_work_on_the_original_rock_closes_the_extraction_offer() {
    let (mut w, _) = paid(12005);
    launch(&mut w);
    stop(&mut w);
    let source = some(w.mining_belt_snapshot()).bodies[4];
    measured_approach(&mut w, |_| source.position, false);
    assert_eq!(w.manager_entry("G12").state, crate::MissionState::Guide);
    work(&mut w);
    assert_eq!(
        cold(&w).manager_entry("G12").state,
        crate::MissionState::Closed
    );
}

#[test]
fn measured_extraction_unselected_terminal_work_releases_the_permit_without_goods() {
    let mut w = measured_permit(12005, false);
    let reserved = some(w.service_snapshot()).used_tonnes;
    launch(&mut w);
    stop(&mut w);
    let source = some(w.mining_belt_snapshot()).bodies[4];
    measured_approach(&mut w, |_| source.position, false);
    while work(&mut w).extracted_units == 0 {
        steps(&mut w, 18);
    }
    let w = cold(&w);
    assert_eq!(some(w.service_snapshot()).used_tonnes + 12, reserved);
    assert_eq!(w.measured_extraction_counts(), Some((0, 0)));
    assert!(w.measured_extraction_products().is_empty());
    assert_eq!(w.extraction_occupancy(), (1, 0));
    assert!(!w.extraction_clue());
}

#[test]
fn measured_extraction_collector_can_redock_and_relaunch_in_the_source_system() {
    use crate::docking::Vec3;
    let mut w = measured_release(false);
    let ore = some(w.mining_belt_snapshot()).pending_ore[0];
    measured_approach_at(&mut w, |_| Vec3::new(0., 0., 4200.), false, 3.);
    // Align with the port before handing over to the physical docking controls.
    let distance = some(flight_pose(w.snapshot().position, w.snapshot().orientation)).position;
    measured_approach_at(
        &mut w,
        |_| Vec3::new(0., 0., 0.),
        false,
        distance.dot(distance).sqrt(),
    );
    for _ in 0..400 {
        let axes = some(flight_pose(w.snapshot().position, w.snapshot().orientation)).orientation;
        if axes.y.y > 0.99999 {
            break;
        }
        let roll = (-axes.x.y).atan2(axes.y.y);
        ok(w.step(FlightInput {
            roll: (roll * 60.).clamp(-1., 1.) as f32,
            ..FlightInput::default()
        }));
    }
    dock(&mut w);
    launch(&mut w);
    stop(&mut w);
    measured_approach(&mut w, |w| some(w.mining_ore_target(ore.id)).position, true);
    designate(&mut w, crate::equipment::WorkTargetId::Ore(ore.id));
    if !w.pilot_operates_selected_tool() {
        ok(w.toggle_scanner_assistance());
    }
    ok(w.request_manual_ore_collection());
    assert_eq!(cold(&w).measured_extraction_counts(), Some((1, 0)));
}

fn pell_departure() -> World {
    use crate::{ModuleKind, PellAction, equipment::TargetingTier};
    let mut w = crate::flight::equipment::tests::earned_world(12005);
    if some(w.snapshot().navigation).fuel_units < 68 {
        let tick = w.snapshot().tick;
        ok(w.request_refuel(tick));
    }
    crate::flight::equipment::tests::journey(&mut w, SystemId::AVENOR);
    if some(w.snapshot().navigation).fuel_units < 68 {
        let tick = w.snapshot().tick;
        ok(w.request_refuel(tick));
    }
    assert!(w.review_pell(PellAction::Accept).is_none());
    for kind in [
        ModuleKind::Targeting(TargetingTier::Basic),
        ModuleKind::SalvageTargeting,
        ModuleKind::FuelScoops,
    ] {
        module(&mut w, ModuleAction::Purchase { kind });
    }
    let review = some(w.review_pell(PellAction::Accept));
    let before = ok(w.save_bytes());
    assert_eq!(
        before,
        include_bytes!(
            "../../../../../integration/g09-identified-salvage/avenor-before-permission.meridian"
        )
    );
    assert!(
        w.publish_pell(review, |_| Err::<(), _>("disk full"))
            .is_err()
    );
    assert_eq!(before, ok(w.save_bytes()));
    ok(w.publish_pell(review, |_| Ok::<_, String>(())));
    let mut w = cold(&w);
    launch(&mut w);
    ok(w.request_jump(SystemId::RENAS, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, ticks as usize);
    stop(&mut w);
    assert_eq!(w.pell_actors().len(), 3);
    w
}
#[test]
fn identified_salvage_receives_both_earned_originals_once() {
    use crate::{PellAction, PellBody, equipment::WorkTargetId};
    let mut w = pell_departure();
    let cash = w.credits_tenths();
    for body in [PellBody::Controller, PellBody::Regulator] {
        let actor = some(w.pell_actors().into_iter().find(|a| a.id.body == body));
        if body == PellBody::Regulator {
            // Fly around the solid wreck cradle on the line between the two packages.
            measured_approach_at(
                &mut w,
                |_| crate::docking::Vec3::new(0., 1600., 22000.),
                false,
                55.,
            );
        }
        let q = actor.pose.position;
        measured_approach_at(
            &mut w,
            |_| crate::docking::Vec3::new(q.x, 50., q.z - 850.),
            false,
            15.,
        );
        let forward = crate::docking::Vec3::new(q.x, 50., q.z + 60.);
        let opening = some(flight_pose(w.snapshot().position, w.snapshot().orientation)).position;
        let diff = crate::docking::Vec3::new(
            forward.x - opening.x,
            forward.y - opening.y,
            forward.z - opening.z,
        );
        measured_approach_at(&mut w, |_| forward, false, diff.dot(diff).sqrt());
        for _ in 0..400 {
            let axes =
                some(flight_pose(w.snapshot().position, w.snapshot().orientation)).orientation;
            let roll = (-axes.x.y).atan2(axes.y.y);
            if roll.abs() < 0.001 {
                break;
            }
            ok(w.step(FlightInput {
                roll: (roll * 60.).clamp(-1., 1.) as f32,
                ..Default::default()
            }));
        }
        measured_approach_at(&mut w, |_| forward, false, 115.);
        // Orient the lower aperture at the package without translation.
        for _ in 0..600 {
            let p = some(flight_pose(w.snapshot().position, w.snapshot().orientation));
            let local = p.orientation.inverse_coordinates(crate::docking::Vec3::new(
                q.x - p.position.x,
                q.y - p.position.y,
                q.z - p.position.z,
            ));
            let pitch = local.y.atan2(local.x.hypot(local.z)) + 45_f64.atan2(55.);
            let yaw = local.x.atan2(local.z);
            if pitch.abs() < 0.004 && yaw.abs() < 0.004 {
                steps(&mut w, 1);
                break;
            }
            ok(w.step(FlightInput {
                pitch: (pitch * 60. / 0.7).clamp(-1., 1.) as f32,
                yaw: (yaw * 60. / 0.65).clamp(-1., 1.) as f32,
                ..Default::default()
            }));
            assert_eq!(
                w.snapshot().motion_refusal,
                None,
                "final scoop orientation {local:?}"
            );
        }
        let fixture: &[u8] = match body {
            PellBody::Controller => include_bytes!(
                "../../../../../integration/g09-identified-salvage/renas-controller-approach.meridian"
            ),
            PellBody::Regulator => include_bytes!(
                "../../../../../integration/g09-identified-salvage/renas-regulator-approach.meridian"
            ),
            PellBody::Cradle => unreachable!(),
        };
        let recorded = ok(World::decode_saved_world(fixture));
        assert_eq!(ok(w.save_bytes()), ok(recorded.save_bytes()));
        designate(&mut w, WorkTargetId::Pell(actor.id));
        let before = ok(w.save_bytes());
        assert!(
            w.publish_selected_pell_intake(|_| Err::<(), _>("disk full"))
                .is_err()
        );
        assert_eq!(before, ok(w.save_bytes()));
        ok(w.publish_selected_pell_intake(|_| Ok::<_, String>(())));
        w.cancel_targeting();
        w = cold(&w);
        assert!(!w.pell_actors().iter().any(|a| a.id.body == body));
    }
    ok(w.request_jump(SystemId::AVENOR, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, ticks as usize);
    dock(&mut w);
    let receive = some(w.review_pell(PellAction::Receive));
    ok(w.publish_pell(receive, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), cash.map(|c| c + 8800));
    assert!(w.pell_clue());
    assert!(w.review_pell(PellAction::Receive).is_none());
}

#[test]
fn identified_salvage_failed_batch_returns_surviving_original_without_payment() {
    use crate::{PellAction, PellBody};
    let mut w = ok(World::from_save_bytes(include_bytes!(
        "../../../../../integration/g09-identified-salvage/renas-regulator-approach.meridian"
    )));
    let actor = some(
        w.pell_actors()
            .into_iter()
            .find(|a| a.id.body == PellBody::Regulator),
    );
    let cash = w.credits_tenths();
    assert_eq!(w.pell_custody(), Some([true, false]));
    // Starting at the earned lower scoop approach, fly clear and turn back towards the source.
    let p = some(flight_pose(w.snapshot().position, w.snapshot().orientation));
    let far = crate::docking::Vec3::new(
        p.position.x + p.orientation.z.x * 700.,
        p.position.y + p.orientation.z.y * 700.,
        p.position.z + p.orientation.z.z * 700.,
    );
    measured_approach_at(&mut w, |_| far, false, 35.);
    let p = some(flight_pose(w.snapshot().position, w.snapshot().orientation));
    let d = crate::docking::Vec3::new(
        actor.pose.position.x - p.position.x,
        actor.pose.position.y - p.position.y,
        actor.pose.position.z - p.position.z,
    );
    measured_approach_at(&mut w, |_| actor.pose.position, false, d.dot(d).sqrt());
    for _ in 0..7 {
        if !w.pell_actors().iter().any(|a| a.id == actor.id) {
            break;
        }
        let shot = ok(w.request_fire_front_laser(w.snapshot().tick));
        assert!(matches!(shot.contact, PulseContact::Pell{id,..} if id==actor.id));
        steps(&mut w, 120);
    }
    assert!(!w.pell_actors().iter().any(|a| a.id == actor.id));
    ok(crate::flight::identified_salvage::assert_loss_history_is_authenticated(&w));
    assert!(w.manager_entry("G09").objective.contains("without payment"));
    let mut w = cold(&w);
    ok(w.request_jump(SystemId::AVENOR, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, ticks as usize);
    dock(&mut w);
    let review = some(w.review_pell(PellAction::Receive));
    ok(w.publish_pell(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), cash);
    assert!(!w.pell_clue());
    assert!(w.review_pell(PellAction::Accept).is_none());
    assert_eq!(w.manager_entry("G09").state, crate::MissionState::Closed);
}

#[test]
fn external_isolation_opens_both_contacts_and_returns_the_same_programmer() {
    use crate::{Feeder, IsolationAction, equipment::WorkTargetId};
    let mut w = ok(World::new_commander(11105));
    let credits = w.credits_tenths();
    let before = ok(w.save_bytes());
    let checkpoint = |name: &str, w: &World| {
        let bytes: &[u8] = match name {
            "avenor-before-loan.meridian" => include_bytes!(
                "../../../../../integration/g11-external-isolation/avenor-before-loan.meridian"
            ),
            "renas-primary-approach.meridian" => include_bytes!(
                "../../../../../integration/g11-external-isolation/renas-primary-approach.meridian"
            ),
            "renas-reserve-approach.meridian" => include_bytes!(
                "../../../../../integration/g11-external-isolation/renas-reserve-approach.meridian"
            ),
            "avenor-before-return.meridian" => include_bytes!(
                "../../../../../integration/g11-external-isolation/avenor-before-return.meridian"
            ),
            _ => panic!("unknown earned checkpoint"),
        };
        let recorded = ok(World::decode_saved_world(bytes));
        macro_rules! captured {
            ($directory:literal; $($name:literal),+) => {
                match name {
                    $($name => include_bytes!(concat!(
                        "../../../../../integration/g11-external-isolation/",
                        $directory, "/", $name
                    )).as_slice(),)+
                    _ => panic!("Unknown native checkpoint {name}"),
                }
            };
        }
        macro_rules! platform_checkpoints {
            ($directory:literal) => {
                captured!(
                    $directory;
                    "avenor-before-loan.meridian",
                    "renas-primary-approach.meridian",
                    "renas-reserve-approach.meridian",
                    "avenor-before-return.meridian"
                )
            };
        }
        let native = if cfg!(all(
            target_os = "windows",
            target_arch = "x86_64",
            target_env = "msvc"
        )) {
            Some(platform_checkpoints!("windows-x86_64-msvc"))
        } else if cfg!(all(target_os = "linux", target_env = "gnu")) {
            match std::env::consts::ARCH {
                "aarch64" => Some(platform_checkpoints!("linux-aarch64-gnu")),
                "x86_64" => Some(platform_checkpoints!("linux-x86_64-gnu")),
                _ => None,
            }
        } else {
            None
        };
        let expected = native.map_or(recorded, |native| ok(World::decode_saved_world(native)));
        assert_eq!(ok(w.save_bytes()), ok(expected.save_bytes()), "{name}");
    };
    checkpoint("avenor-before-loan.meridian", &w);
    let accept = some(w.review_isolation(IsolationAction::Borrow));
    assert_eq!(ok(w.save_bytes()), before);
    assert!(
        w.publish_isolation(accept, |_| Err::<(), _>("disk full"))
            .is_err()
    );
    assert_eq!(ok(w.save_bytes()), before);
    ok(w.publish_isolation(accept, |_| Ok::<_, String>(())));
    let mut w = cold(&w);
    assert_eq!(w.isolation_cargo(), 1);
    launch(&mut w);
    ok(w.request_jump(SystemId::RENAS, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, ticks as usize);
    stop(&mut w);
    steps(&mut w, 126);
    for role in [Feeder::Primary, Feeder::Reserve] {
        let actor = some(w.feeder_actors().into_iter().find(|a| a.id.role == role));
        let target = WorkTargetId::Feeder(actor.id);
        let normal = actor.pose.orientation.z;
        let q = actor.pose.position;
        let staging = crate::docking::Vec3::new(
            q.x - normal.x * 1300.,
            q.y - normal.y * 1300.,
            q.z - normal.z * 1300.,
        );
        measured_approach_at(&mut w, |_| staging, false, 20.);
        measured_approach_at(&mut w, |_| actor.pose.position, false, 103.);
        checkpoint(
            match role {
                Feeder::Primary => "renas-primary-approach.meridian",
                Feeder::Reserve => "renas-reserve-approach.meridian",
            },
            &w,
        );
        let select = |w: &mut World| {
            for _ in 0..128 {
                if w.selected_work_target().is_some_and(|t| t.id == target) {
                    return;
                }
                ok(w.cycle_scanner_target(w.snapshot().tick, [1280, 720]));
            }
            panic!("Missing original feeder in native scanner");
        };
        select(&mut w);
        ok(w.operate_isolation_programmer());
        steps(&mut w, 10);
        assert_eq!(some(w.feeder_meter(role)).work_ticks, 0);
        ok(w.operate_isolation_programmer());
        steps(&mut w, 600);
        assert_eq!(some(w.feeder_meter(role)).work_ticks, 600);
        w = cold(&w);
        steps(&mut w, 60);
        assert_eq!(some(w.feeder_meter(role)).work_ticks, 600);
        select(&mut w);
        ok(w.operate_isolation_programmer());
        ok(w.operate_isolation_programmer());
        steps(&mut w, 600);
        assert!(w.isolation_transition_ready());
        assert!(
            w.publish_isolation_transition(|_| Err::<(), _>("disk full"))
                .is_err()
        );
        let prior = some(w.feeder_meter(role));
        assert!(!prior.open);
        steps(&mut w, 1);
        assert_eq!(some(w.feeder_meter(role)).load, prior.load + 1);
        ok(w.publish_isolation_transition(|_| Ok::<_, String>(())));
        let opened = some(w.feeder_meter(role));
        assert!(opened.open);
        assert_eq!(opened.verification_ticks, 0);
        steps(&mut w, 59);
        assert!(!w.isolation_transition_ready());
        steps(&mut w, 1);
        assert!(w.isolation_transition_ready());
        ok(w.publish_isolation_transition(|_| Ok::<_, String>(())));
        let m = some(w.feeder_meter(role));
        assert_eq!(m.load, opened.load);
        assert_eq!(m.supply + m.load, 600000);
        assert!(m.verified);
        w = cold(&w);
    }
    assert!(w.review_isolation(IsolationAction::Return).is_none());
    ok(w.request_jump(SystemId::AVENOR, w.snapshot().tick));
    let ticks = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, ticks as usize);
    dock(&mut w);
    checkpoint("avenor-before-return.meridian", &w);
    let review = some(w.review_isolation(IsolationAction::Return));
    ok(w.publish_isolation(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), credits.map(|n| n + 9700));
    assert!(w.isolation_clue());
    assert_eq!(
        some(w.unwritten_route_clue_progress())
            .earned
            .iter()
            .filter(|c| c.clue_id == "isolation-work-family-trace")
            .count(),
        1
    );
    assert_eq!(w.isolation_cargo(), 0);
    assert!(w.review_isolation(IsolationAction::Return).is_none());
}

fn primary_feeder_approach() -> World {
    let mut world = ok(World::from_save_bytes(include_bytes!(
        "../../../../../integration/g11-external-isolation/renas-primary-approach.meridian"
    )));
    for _ in world.scanner_targets() {
        ok(world.cycle_scanner_target(world.snapshot().tick, [1280, 720]));
        if world.selected_work_target().is_some_and(|t|matches!(t.id,crate::equipment::WorkTargetId::Feeder(id) if id.role==crate::Feeder::Primary)){return world;}
    }
    panic!("No original primary feeder at the earned Renas approach");
}

#[test]
fn local_jump_advances_renas_feeder_time_without_programmer_credit() {
    use crate::Feeder;
    let mut world = primary_feeder_approach();
    world.cancel_targeting();
    let pitch = world.flight_dynamics().flight_rates().2;
    let turn_ticks =
        (core::f32::consts::FRAC_PI_2 / (pitch * crate::FIXED_DELTA_SECONDS)).ceil() as u16;
    for _ in 0..turn_ticks {
        ok(world.step(FlightInput {
            pitch: 1.0,
            ..FlightInput::default()
        }));
    }
    let before = some((0..1800).find_map(|_| {
        ok(world.step(FlightInput {
            throttle: 0.12,
            ..FlightInput::default()
        }));
        let meter = some(world.feeder_meter(Feeder::Primary));
        world
            .request_local_jump(world.snapshot().tick)
            .ok()
            .map(|()| meter)
    }));
    let after = some(world.feeder_meter(Feeder::Primary));
    assert_eq!(after.supply + 1, before.supply);
    assert_eq!(after.work_ticks, before.work_ticks);
    assert_eq!(after.verification_ticks, before.verification_ticks);
    assert!(
        world
            .feeder_actors()
            .iter()
            .any(|actor| actor.id.role == Feeder::Primary)
    );
    assert!(!world.isolation_transition_ready());
}

#[test]
fn external_isolation_dry_contact_needs_mechanical_opening_and_later_meter() {
    use crate::Feeder;
    let mut w = primary_feeder_approach();
    // A real pilot can wait 10,000 local seconds near an unarmed feeder. The
    // production World test above verifies that one admitted tick calls this same meter.
    // Run the real flight producer over physical steps, including the independent reserve.
    let remaining = some(w.feeder_meter(Feeder::Primary)).supply;
    steps(&mut w, remaining as usize);
    for role in [Feeder::Primary, Feeder::Reserve] {
        let m = some(w.feeder_meter(role));
        assert_eq!((m.supply, m.load), (0, 600000));
        assert!(!m.open && !m.verified);
    }
    assert!(!w.isolation_transition_ready());
    ok(w.operate_isolation_programmer());
    ok(w.operate_isolation_programmer());
    steps(&mut w, 1200);
    ok(w.publish_isolation_transition(|_| Ok::<_, String>(())));
    assert_eq!(some(w.feeder_meter(Feeder::Primary)).verification_ticks, 0);
    steps(&mut w, 60);
    ok(w.publish_isolation_transition(|_| Ok::<_, String>(())));
    let w = cold(&w);
    assert!(some(w.feeder_meter(Feeder::Primary)).verified);
    assert!(!some(w.feeder_meter(Feeder::Reserve)).verified);
    assert!(!w.isolation_clue());
}

#[test]
fn external_isolation_direct_hit_and_unpaid_return_preserve_actual_loan() {
    use crate::{Feeder, IsolationAction};
    let mut w = primary_feeder_approach();
    let credits = w.credits_tenths();
    for _ in 0..7 {
        let shot = ok(w.request_fire_front_laser(w.snapshot().tick));
        assert!(matches!(shot.contact,PulseContact::Feeder{id,..} if id.role==Feeder::Primary));
        steps(&mut w, 120);
    }
    let mut w = cold(&w);
    assert_eq!(w.isolation_cargo(), 1);
    assert!(w.feeder_actors().is_empty());
    assert!(!w.isolation_clue());
    ok(w.request_jump(SystemId::AVENOR, w.snapshot().tick));
    let t = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, t as usize);
    dock(&mut w);
    let review = some(w.review_isolation(IsolationAction::Return));
    ok(w.publish_isolation(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert_eq!(w.isolation_cargo(), 0);
    assert_eq!(w.credits_tenths(), credits);
    assert!(!w.isolation_clue());
}

#[test]
fn external_isolation_ending_away_preserves_the_named_loan_until_lerr_receives_it() {
    use crate::IsolationAction;
    let mut w = primary_feeder_approach();
    let loan = some(w.isolation_programmer());
    assert_eq!(loan.definition, "g11-isolation-programmer");
    let credits = w.credits_tenths();
    let end = some(w.review_isolation(IsolationAction::EndUnpaid));
    ok(w.publish_isolation(end, |_| Ok::<_, String>(())));
    assert!(w.manager_entry("G11").objective.contains("without payment"));
    let mut w = cold(&w);
    assert_eq!(w.isolation_programmer(), Some(loan));
    assert!(w.review_isolation(IsolationAction::Return).is_none());
    ok(w.request_jump(SystemId::AVENOR, w.snapshot().tick));
    let remaining = some(some(w.snapshot().navigation).travel).remaining_ticks;
    steps(&mut w, remaining as usize);
    dock(&mut w);
    assert_eq!(w.isolation_programmer(), Some(loan));
    let review = some(w.review_isolation(IsolationAction::Return));
    ok(w.publish_isolation(review, |_| Ok::<_, String>(())));
    let w = cold(&w);
    assert!(w.isolation_programmer().is_none());
    assert_eq!(w.credits_tenths(), credits);
    assert!(!w.isolation_clue());
}

#[test]
fn planned_trade_reservation_blocks_tonne_ore_intake_across_continue() {
    use crate::NavigationTradeAction;
    use crate::flight::equipment::tests::{earned_world, journey};
    use crate::station_services::{CommodityId, CommodityTrade, TradeSide};

    let mut world = earned_world(15601);
    if some(world.snapshot().navigation).fuel_units < 34 {
        let tick = world.snapshot().tick;
        ok(world.request_refuel(tick));
    }
    journey(&mut world, SystemId::AVENOR);
    let tick = world.snapshot().tick;
    ok(world.request_commodity_trade(
        CommodityTrade {
            side: TradeSide::Buy,
            commodity: CommodityId::Food,
            quantity: 91,
        },
        tick,
    ));
    let free = some(world.service_snapshot());
    assert_eq!(free.used_tonnes + 1, free.hold_capacity_tonnes);
    assert!(
        world
            .prepare_mining_intake_account(CommodityId::Alloys)
            .is_ok()
    );

    for action in [
        NavigationTradeAction::Accept,
        NavigationTradeAction::Plan {
            destination: SystemId::RENAS,
            commodity: CommodityId::Minerals,
        },
    ] {
        let tick = world.snapshot().tick;
        let review = ok(world.review_navigation_trade(action, tick));
        ok(world.prepare_navigation_trade(review, tick)).commit();
    }

    for candidate in [&world, &cold(&world)] {
        let saved = ok(candidate.save_bytes());
        let trade = some(candidate.navigation_trade_snapshot());
        assert_eq!(trade.reserved_capacity_tonnes, 1);
        assert_eq!(
            candidate.prepare_mining_intake_account(CommodityId::Alloys),
            Err(MiningError::HoldFull)
        );
        assert!(
            candidate
                .prepare_mining_intake_account(CommodityId::Gold)
                .is_ok()
        );
        assert_eq!(ok(candidate.save_bytes()), saved);
    }
}

#[test]
fn external_isolation_saves_only_the_used_loan_and_rejects_bad_lengths() {
    let mut world = ok(World::new_commander(11105));
    let before = ok(world.save_bytes()).len();
    let ordinary = ok(world.encoded_current_size());
    let action = some(world.review_isolation(crate::IsolationAction::Borrow));
    ok(world.publish_isolation(action, |_| Ok::<_, String>(())));
    let bytes = ok(world.save_bytes());
    let offset = some(bytes.windows(8).position(|p| p == b"MG110003")) + 8;
    let used = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
    assert_eq!(used, 98);
    assert_eq!(ok(world.encoded_current_size()), ordinary);
    assert_eq!(bytes.len() - before, 8 + 2 + 98 + 2);
    assert!(bytes.len() < before + 512);
    assert_eq!(ok(World::from_save_bytes(&bytes)).isolation_cargo(), 1);
    for bad in [0, used - 1, used + 1, u16::MAX] {
        let mut corrupt = bytes.clone();
        corrupt[offset..offset + 2].copy_from_slice(&bad.to_le_bytes());
        let end = corrupt.len() - 8;
        let checksum = crate::save::checksum(&corrupt[..end]);
        corrupt[end..].copy_from_slice(&checksum.to_le_bytes());
        assert!(World::from_save_bytes(&corrupt).is_err());
    }
}
