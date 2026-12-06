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
    let mut w = crate::flight::equipment::tests::earned_world(seed);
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
fn approach(w: &mut World) {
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
fn paid_scoops_take_one_physical_fragment_once_and_sell_it_after_cold_continue() {
    paid_fragment_journey(false);
}

#[test]
fn manual_scanner_laser_and_scoop_use_actual_hardware_without_computers() {
    paid_fragment_journey(true);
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

fn paid_fragment_journey(manual: bool) {
    use crate::equipment::WorkTargetId;
    let (mut world, _) = paid(12005);
    module(&mut world, ModuleAction::PurchaseFuelScoops);
    approach(&mut world);
    let cash = world.credits_tenths();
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
    if manual {
        let ore = some(world.mining_collection_target(shot.contact.asteroid));
        designate(&mut world, WorkTargetId::Ore(ore.id));
        assert_eq!(
            world.request_manual_ore_collection(),
            Err(MiningError::NoEligibleOreBody)
        );
    }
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
        match if manual {
            world.request_manual_ore_collection()
        } else {
            world.request_collect_mined_ore(tick)
        } {
            Ok(()) => {
                collected = true;
                break;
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
fn actual_lease_scope_and_emission_refuse_cross_continue_stale_pause_and_failed_restore_without_a_stroke()
 {
    let (mut w, _) = paid(12005);
    approach(&mut w);
    let bytes = ok(w.save_bytes());
    let tool = ok(w.mining_tool_authority());
    let mut other = ok(World::from_save_bytes(&bytes));
    let t = other.snapshot().tick;
    assert_eq!(
        other.request_mining(tool, t),
        Err(MiningError::NoCompatibleFittedTool)
    );
    let before = ok(other.save_bytes());
    let tool = ok(other.mining_tool_authority());
    assert_eq!(
        other.request_mining(tool, t - 1),
        Err(MiningError::StaleCommand)
    );
    assert_eq!(ok(other.save_bytes()), before);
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
#[test]
fn actual_jump_expires_uncollected_ore_and_cold_return_never_releases_the_same_body_twice() {
    let (mut w, _) = paid(12005);
    approach(&mut w);
    work(&mut w);
    steps(&mut w, 18);
    work(&mut w);
    let mut w = cold(&w);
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
    approach(&mut w);
    let before = some(w.mining_belt_snapshot()).bodies;
    let tick = w.snapshot().tick;
    let shot = ok(w.request_fire_front_pulse(tick));
    assert!(matches!(shot.contact, PulseContact::AsteroidBlocked { .. }));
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
    candidate.mining = ok(opening.prepare_work(hit)).0;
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
            .prepare_work(hit))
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

fn measured_permit(seed: u64) -> World {
    use crate::{ExtractionAction, ModuleKind, equipment::TargetingTier};
    let (mut w, _) = paid(seed);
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
    let offer = some(w.review_measured_extraction(ExtractionAction::Accept));
    let initial = ok(w.save_bytes());
    assert!(
        w.publish_measured_extraction(offer, |_| Err::<(), _>("disk full"))
            .is_err()
    );
    assert_eq!(ok(w.save_bytes()), initial);
    ok(w.publish_measured_extraction(offer, |_| Ok::<_, String>(())));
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
    let mut w = measured_permit(12005);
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
    assert!(!w.extraction_clue());
    assert!(
        w.review_measured_extraction(ExtractionAction::Return)
            .is_none()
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

fn measured_release() -> World {
    use crate::equipment::WorkTargetId;
    let mut w = measured_permit(12005);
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
    let mut w = measured_release();
    let issued = some(w.mining_belt_snapshot()).pending_ore;
    let cash = w.credits_tenths();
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
            Some(0)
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
    let mut w = measured_release();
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
fn measured_extraction_unselected_terminal_work_releases_the_permit_without_goods() {
    let mut w = measured_permit(12005);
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
    let mut w = measured_release();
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
        assert_eq!(ok(w.save_bytes()), fixture);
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
        assert_eq!(ok(w.save_bytes()), bytes, "{name}");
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
