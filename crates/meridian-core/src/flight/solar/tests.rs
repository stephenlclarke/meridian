#![allow(clippy::unwrap_used)]
use super::*;
use crate::docking::Vec3;
use crate::flight::equipment::tests::{earned_world, journey};
use crate::flight::missiles::tests::stop;
use crate::flight::practice::tests::launch;
use crate::{ModuleAction, ModuleKind, ModuleProvenance, XyzzyAction};

fn advance_policy(speed: f64, ticks: u16) -> (SolarSnapshot, u16) {
    let mut state = SolarSnapshot::default();
    let mut fuel = 0;
    for _ in 0..ticks {
        let (next, gain) = accepted_exposure(state, 2.7, 1.0, speed, true, fuel, 130);
        state = next;
        fuel += gain;
    }
    (state, fuel)
}

#[test]
fn original_corona_threshold_fraction_rate_nose_and_independent_thermal_policy() {
    let (fast, fuel) = advance_policy(8.0, 60);
    assert_eq!(fuel, 7);
    assert_eq!(fast.status, SolarScoopStatus::Collecting);
    assert!(fast.fuel_remainder.abs() < 1e-9);
    let (slow, fuel) = advance_policy(4.0, 60);
    assert_eq!(fuel, 3);
    assert!((slow.fuel_remainder - 0.5).abs() < 1e-9);
    let (next, gain) = accepted_exposure(slow, 3.0, 0.79, 8.0, true, 3, 130);
    assert_eq!(
        (next.status, next.fuel_remainder, gain),
        (SolarScoopStatus::TurnTowardSun, 0.0, 0)
    );
    let (next, gain) = accepted_exposure(slow, 3.01, 1.0, 8.0, true, 3, 130);
    assert_eq!((next.status, gain), (SolarScoopStatus::Inactive, 0));
    let (next, gain) = accepted_exposure(slow, 3.0, 1.0, 8.0, false, 3, 130);
    assert_eq!((next.status, gain), (SolarScoopStatus::NoScoops, 0));
    let (next, gain) = accepted_exposure(
        SolarSnapshot {
            fuel_remainder: 0.99,
            ..slow
        },
        2.7,
        1.0,
        8.0,
        true,
        199,
        200,
    );
    assert_eq!(
        (next.status, next.fuel_remainder, gain),
        (SolarScoopStatus::TankFull, 0.0, 1)
    );
    let (next, gain) = accepted_exposure(slow, 1.1, 1.0, 8.0, true, 3, 130);
    assert!(next.cabin_temperature > slow.cabin_temperature);
    assert_eq!(gain, 0);
    let mut temp = SolarSnapshot::default();
    for _ in 0..300 {
        temp = accepted_exposure(temp, 1.35, -1.0, 0.0, false, 130, 130).0;
    }
    assert_eq!(temp.cabin_temperature, 1.0);
    assert!(cool(0.9, 300) < 0.5);
}

pub(in crate::flight) fn aim_3d(world: &mut World, target: Vec3) {
    stop(world);
    let local = |world: &World| {
        let state = world.snapshot();
        let pose = crate::station::flight_pose(state.position, state.orientation).unwrap();
        pose.orientation.inverse_coordinates(Vec3::new(
            target.x - pose.position.x,
            target.y - pose.position.y,
            target.z - pose.position.z,
        ))
    };
    let initial = local(world);
    let yaw = initial.x.atan2(initial.z) as f32;
    let yaw_ticks =
        (yaw.abs() / (super::super::YAW_RATE * super::super::FIXED_DELTA_SECONDS)).ceil() as u16;
    for _ in 0..yaw_ticks {
        world
            .step(FlightInput {
                yaw: yaw
                    / (super::super::YAW_RATE * super::super::FIXED_DELTA_SECONDS)
                    / f32::from(yaw_ticks),
                ..FlightInput::default()
            })
            .unwrap();
    }
    let aimed = local(world);
    let pitch = aimed.y.atan2(aimed.x.hypot(aimed.z)) as f32;
    let pitch_ticks = (pitch.abs() / (super::super::PITCH_RATE * super::super::FIXED_DELTA_SECONDS))
        .ceil() as u16;
    for _ in 0..pitch_ticks {
        world
            .step(FlightInput {
                pitch: pitch
                    / (super::super::PITCH_RATE * super::super::FIXED_DELTA_SECONDS)
                    / f32::from(pitch_ticks),
                ..FlightInput::default()
            })
            .unwrap();
    }
}

fn ratio(world: &World) -> f64 {
    MotionFrame::from(world.snapshot())
        .ratio_and_nose(world.celestial_snapshot().unwrap().sun)
        .0
}
fn cruise(world: &mut World, speed: f32) {
    let current = world.snapshot().speed;
    world
        .step(FlightInput {
            throttle: ((speed - current)
                / (super::super::ACCELERATION * super::super::FIXED_DELTA_SECONDS))
                .clamp(-1.0, 1.0),
            ..FlightInput::default()
        })
        .unwrap();
}
pub(in crate::flight) fn solar_approach(world: &mut World) {
    launch(world);
    approach_sun_in_flight(world);
}

fn approach_sun_in_flight(world: &mut World) {
    let sun = world.celestial_snapshot().unwrap().sun;
    aim_3d(world, sun.position);
    assert!(MotionFrame::from(world.snapshot()).ratio_and_nose(sun).1 > 0.999);
    for _ in 0..6000 {
        if ratio(world) <= 4.0 {
            return;
        }
        cruise(world, 34.3);
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    panic!("actual flight did not reach local solar exposure");
}
fn fuel(world: &World) -> u16 {
    world.snapshot().navigation.unwrap().fuel_units
}
fn refill_solar(world: &mut World, added: u16) {
    let opening = fuel(world);
    for _ in 0..1000 {
        cruise(world, 8.0);
        assert!(!world.combat_snapshot().unwrap().player.destroyed);
        if fuel(world) >= opening + added && world.solar_snapshot().unwrap().fuel_remainder > 0.0001
        {
            return;
        }
    }
    panic!("actual fitted scoop did not collect");
}
fn module(world: &mut World, kind: ModuleKind) -> u64 {
    let tick = world.snapshot().tick;
    let review = world
        .review_module(ModuleAction::Purchase { kind }, tick)
        .unwrap();
    world.prepare_module(review, tick).unwrap().commit()
}
fn secret(world: &mut World, action: XyzzyAction) {
    let tick = world.snapshot().tick;
    let review = world.review_xyzzy(action, tick).unwrap();
    world.prepare_xyzzy(review, tick).unwrap().commit();
}

#[test]
fn paid_solar_cabin_and_ecm_share_the_exact_combined_save() {
    let mut world = earned_world(18294);
    let tank = module(&mut world, ModuleKind::FuelStorage);
    let scoop = module(&mut world, ModuleKind::FuelScoops);
    let ecm = module(&mut world, ModuleKind::Ecm);
    let cabin = module(
        &mut world,
        ModuleKind::Cabin(crate::CabinGrade::PackedStasis),
    );
    let fit = world.modular_equipment_snapshot().unwrap();
    assert_eq!((fit.utility_mounts_used, fit.equipment_units_used), (3, 3));
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, 5);
    for id in [tank, scoop, ecm, cabin] {
        assert!(
            fit.items
                .iter()
                .any(|item| item.id == id && item.slot.is_some())
        );
    }
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    solar_approach(&mut world);
    refill_solar(&mut world, 8);
    let solar = world.solar_snapshot().unwrap();
    let fuel = fuel(&world);
    let cabins = world.passenger_cabins();
    let cash = world.credits_tenths();
    let activation = world.request_ecm(world.snapshot().tick).unwrap();
    assert_eq!(world.solar_snapshot(), Some(solar));
    let bytes = world.save_bytes().unwrap();
    assert!(bytes.windows(8).any(|tag| tag == b"MSOL0003"));
    assert!(bytes.windows(8).any(|tag| tag == b"MECM0003"));
    let restored = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.solar_snapshot(), Some(solar));
    assert_eq!(restored.snapshot().navigation.unwrap().fuel_units, fuel);
    assert_eq!(restored.credits_tenths(), cash);
    assert_eq!(restored.passenger_cabins(), cabins);
    assert_eq!(restored.fitted_ecm().unwrap().id, ecm);
    assert_eq!(
        restored.ecm_snapshot().unwrap().last_activation,
        Some(activation)
    );
    assert_eq!(restored.ecm_snapshot().unwrap().active, None);
    assert_eq!(restored.ecm_snapshot().unwrap().remaining_ticks, 32);
}

#[test]
fn real_earned_paid_scoops_add_unbought_fuel_to_the_extended_tank_and_resume_mid_fraction() {
    let mut world = earned_world(18291);
    module(&mut world, ModuleKind::FuelStorage);
    let item = module(&mut world, ModuleKind::FuelScoops);
    assert!(
        world
            .fuel_scoops_snapshot()
            .unwrap()
            .owned
            .is_some_and(|owned| owned.id == item
                && matches!(
                    owned.provenance,
                    ModuleProvenance::Paid {
                        paid_tenths: 19_000,
                        ..
                    }
                ))
    );
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    assert_eq!(fuel(&world), 166);
    let cash = world.credits_tenths();
    solar_approach(&mut world);
    refill_solar(&mut world, 8);
    assert_eq!(
        world.solar_snapshot().unwrap().status,
        SolarScoopStatus::Collecting
    );
    assert!(fuel(&world) > 166);
    assert_eq!(world.credits_tenths(), cash);
    assert_eq!(
        world.snapshot().navigation.unwrap().fuel_capacity_units,
        200
    );
    assert!(world.solar.runs.len() < 50);
    let mut encoded = Writer::new();
    world.solar.encode(&mut encoded).unwrap();
    assert_eq!(world.solar.encoded_len(), encoded.bytes.len() + 12);
    let previous = world.solar_snapshot().unwrap();
    world.request_pause(true, world.snapshot().tick).unwrap();
    assert!(world.step(FlightInput::default()).is_err());
    assert_eq!(world.solar_snapshot(), Some(previous));
    world.request_pause(false, world.snapshot().tick).unwrap();
    let bytes = world.save_bytes().unwrap();
    let mut cold = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(cold.solar_snapshot(), Some(previous));
    for _ in 0..30 {
        cruise(&mut world, 8.0);
        cruise(&mut cold, 8.0);
    }
    assert_eq!(world.solar_snapshot(), cold.solar_snapshot());
    assert_eq!(fuel(&world), fuel(&cold));
    let before = world.save_bytes().unwrap();
    let mut forged = World::from_save_bytes(&before).unwrap();
    forged.solar.receipts.get_mut(0).unwrap().added += 1;
    assert!(forged.save_bytes().is_err());
    assert!(
        world
            .restore_bytes(&forged.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
}

#[test]
fn explicit_fitted_test_scoops_collect_without_a_purchase_or_unlimited_fuel() {
    let mut world = World::new_commander(18292).unwrap();
    secret(&mut world, XyzzyAction::Enter);
    secret(&mut world, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut world, SystemId::RENAS);
    assert_eq!(fuel(&world), 96);
    let item = world.fuel_scoops_snapshot().unwrap().owned.unwrap();
    assert!(matches!(item.provenance, ModuleProvenance::XYZzy { .. }));
    let cash = world.credits_tenths();
    solar_approach(&mut world);
    refill_solar(&mut world, 4);
    assert!(fuel(&world) > 96);
    assert_eq!(world.credits_tenths(), cash);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.solar_snapshot(), world.solar_snapshot());
    assert_eq!(cold.fuel_scoops_snapshot().unwrap().owned, Some(item));
}

#[test]
fn dedicated_scoop_test_refits_same_item_without_refill_and_refuses_full_ordinary_mounts() {
    let mut world = World::new_commander(18294).unwrap();
    assert_eq!(
        world.review_xyzzy(XyzzyAction::FitFuelScoops, 0),
        Err(crate::XyzzyError::Inactive)
    );
    secret(&mut world, XyzzyAction::Enter);
    let item = world.fuel_scoops_snapshot().unwrap().owned.unwrap();
    let store = |world: &mut World| {
        let tick = world.snapshot().tick;
        let review = world
            .review_module(ModuleAction::Store { item: item.id }, tick)
            .unwrap();
        world.prepare_module(review, tick).unwrap().commit();
    };
    store(&mut world);
    let fuel_before = fuel(&world);
    let cash = world.credits_tenths();
    secret(&mut world, XyzzyAction::FitFuelScoops);
    assert_eq!(world.fuel_scoops_snapshot().unwrap().owned, Some(item));
    assert_eq!(fuel(&world), fuel_before);
    assert_eq!(world.credits_tenths(), cash);
    secret(&mut world, XyzzyAction::FitFuelScoops);
    store(&mut world);
    module(&mut world, ModuleKind::FuelStorage);
    let before = world.save_bytes().unwrap();
    assert_eq!(
        world.review_xyzzy(XyzzyAction::FitFuelScoops, world.snapshot().tick),
        Err(crate::XyzzyError::UtilityFitConflict)
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    let cold = World::from_save_bytes(&before).unwrap();
    assert_eq!(cold.fuel_scoops_snapshot(), world.fuel_scoops_snapshot());
}

#[test]
fn real_unfitted_approach_overheats_and_destroys_without_granting_fuel() {
    let mut world = World::new_commander(18293).unwrap();
    let before = fuel(&world);
    solar_approach(&mut world);
    world
        .request_missile_arm(true, world.snapshot().tick)
        .unwrap();
    assert!(world.missile_snapshot().unwrap().armed);
    assert!(advance_to_fatal_heat(&mut world));
    assert_eq!(fuel(&world), before);
    assert_eq!(world.solar_snapshot().unwrap().cabin_temperature, 1.0);
    assert!(world.combat_snapshot().unwrap().player.destroyed);
    assert!(!world.missile_snapshot().unwrap().armed);
    assert_eq!(
        world.solar.fatal_clock(),
        Some(world.combat.physical_tick())
    );
    assert!(world.step(FlightInput::default()).is_err());
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.solar_snapshot(), world.solar_snapshot());
    assert_eq!(cold.combat_snapshot(), world.combat_snapshot());
}

pub(in crate::flight) fn advance_to_fatal_heat(world: &mut World) -> bool {
    let mut seen = false;
    for _ in 0..1500 {
        if world.combat_snapshot().unwrap().player.destroyed {
            break;
        }
        let speed = if ratio(world) > 1.95 { 34.3 } else { 0.0 };
        cruise(world, speed);
        seen |= world.solar_snapshot().unwrap().status == SolarScoopStatus::NoScoops;
    }
    seen
}

fn overheat_unfitted_ship(world: &mut World) {
    assert!(advance_to_fatal_heat(world));
}

#[test]
fn sealed_dispatch_fatal_solar_loss_survives_cold_without_payment_or_clue() {
    use crate::freight::{DispatchAction, DispatchTerminal};
    let mut world = World::new_commander(18293).unwrap();
    let cash = world.credits_tenths();
    let tick = world.snapshot().tick;
    let review = world
        .review_module(ModuleAction::Dispatch(DispatchAction::Collect(1)), tick)
        .unwrap();
    world.prepare_module(review, tick).unwrap().commit();
    let record = world.dispatch_records().pop().unwrap();
    let custody = world.original_service_occupancy();
    assert_eq!(world.contract_hold_tonnes(), Ok(1));
    solar_approach(&mut world);
    overheat_unfitted_ship(&mut world);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(cold.combat_snapshot().unwrap().player.destroyed);
    let lost = cold.dispatch_records().pop().unwrap();
    assert_eq!(lost.issue_revision, record.issue_revision);
    assert_eq!(lost.offer, record.offer);
    assert_eq!(
        lost.terminal,
        Some(DispatchTerminal::CarrierLost {
            carrier: cold.combat_identity().unwrap(),
            tick: cold.snapshot().tick,
            physical_tick: cold.combat.physical_tick(),
        })
    );
    assert_eq!(
        cold.original_service_occupancy(),
        (custody.0, custody.1 - 1)
    );
    assert_eq!(cold.contract_hold_tonnes(), Ok(0));
    let reopened = World::from_save_bytes(&cold.save_bytes().unwrap()).unwrap();
    assert_eq!(reopened.dispatch_records(), [lost]);
    assert_eq!(
        reopened.original_service_occupancy(),
        cold.original_service_occupancy()
    );
    assert_eq!(cold.credits_tenths(), cash);
    assert!(
        cold.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .is_empty()
    );
    assert!(
        cold.review_module(
            ModuleAction::Dispatch(DispatchAction::Receive),
            cold.snapshot().tick
        )
        .is_err()
    );
}

#[test]
fn bonded_freight_fatal_solar_loss_keeps_workshop_stamp_and_frees_remaining_tonnes() {
    use crate::flight::equipment::tests::journey;
    use crate::freight::{BondedAction, BondedUnit};
    let mut world = World::new_commander(18293).unwrap();
    for action in [BondedAction::Accept(0), BondedAction::ReceiveOne] {
        if action == BondedAction::ReceiveOne {
            journey(&mut world, SystemId::RENAS);
        }
        let tick = world.snapshot().tick;
        let review = world
            .review_module(ModuleAction::Bonded(action), tick)
            .unwrap();
        world.prepare_module(review, tick).unwrap().commit();
    }
    let cash = world.credits_tenths();
    let original = world.bonded_records().pop().unwrap();
    assert!(matches!(original.units[0], BondedUnit::Received(_)));
    assert_eq!(world.contract_hold_tonnes(), Ok(2));
    let active = world.original_service_occupancy();
    solar_approach(&mut world);
    overheat_unfitted_ship(&mut world);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    let lost = cold.bonded_records().pop().unwrap();
    assert_eq!(lost.issue_revision, original.issue_revision);
    assert_eq!(
        lost.units,
        [original.units[0], BondedUnit::Lost, BondedUnit::Lost]
    );
    assert_eq!(cold.credits_tenths(), cash);
    assert_eq!(cold.contract_hold_tonnes(), Ok(0));
    assert_eq!(cold.original_service_occupancy(), (active.0, active.1 - 1));
    assert!(
        cold.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .is_empty()
    );
}

fn outward_target(world: &World) -> Vec3 {
    let p = world.snapshot().position;
    let sun = world.celestial_snapshot().unwrap().sun.position;
    Vec3::new(
        2.0 * f64::from(p[0]) - sun.x,
        2.0 * f64::from(p[1]) - sun.y,
        2.0 * f64::from(p[2]) - sun.z,
    )
}

#[test]
fn current_heat_only_trailer_removal_refuses_but_exact_legacy_airborne_continues() {
    let mut world = World::new_commander(18301).unwrap();
    solar_approach(&mut world);
    assert!(world.solar_snapshot().unwrap().cabin_temperature > 0.0);
    assert!(world.solar.receipts.is_empty());
    let before = world.save_bytes().unwrap();
    let removed =
        super::super::persistence::solar_trailer_removed_test_input(&world, false).unwrap();
    assert!(World::from_save_bytes(&removed).is_err());
    assert!(world.restore_bytes(&removed).is_err());
    assert_eq!(world.save_bytes().unwrap(), before);
    let genuine_legacy =
        super::super::persistence::solar_trailer_removed_test_input(&world, true).unwrap();
    let mut legacy = World::from_save_bytes(&genuine_legacy).unwrap();
    assert_eq!(legacy.snapshot(), world.snapshot());
    assert_eq!(legacy.solar_snapshot(), Some(SolarSnapshot::default()));
    assert!(legacy.solar.legacy_origin.is_some());
    legacy.step(FlightInput::default()).unwrap();
    assert!(legacy.solar_snapshot().unwrap().cabin_temperature > 0.0);
    assert!(World::from_save_bytes(&legacy.save_bytes().unwrap()).is_ok());
}

#[test]
fn removing_even_exterior_steps_from_a_same_visit_trace_refuses() {
    let mut world = World::new_commander(18302).unwrap();
    solar_approach(&mut world);
    let outward = outward_target(&world);
    aim_3d(&mut world, outward);
    for _ in 0..1200 {
        cruise(&mut world, 34.3);
        if ratio(&world) > 4.05 {
            break;
        }
    }
    assert!(ratio(&world) > 4.05);
    for yaw in [0.2, -0.2, 0.3, -0.3] {
        world
            .step(FlightInput {
                yaw,
                ..FlightInput::default()
            })
            .unwrap();
    }
    let bytes = world.save_bytes().unwrap();
    let mut forged = World::from_save_bytes(&bytes).unwrap();
    let sun = world.celestial_snapshot().unwrap().sun;
    let remove = forged
        .solar
        .runs
        .iter()
        .enumerate()
        .find(|(i, run)| {
            *i > 0
                && *i + 1 < forged.solar.runs.len()
                && run.opening.frame.ratio_and_nose(sun).0 > THERMAL_LIMIT
        })
        .map(|(i, _)| i)
        .unwrap();
    forged.solar.runs.remove(remove);
    assert!(forged.save_bytes().is_err());
    assert!(
        world
            .restore_bytes(&forged.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), bytes);
}

fn leave_corona(world: &mut World) {
    let outward = outward_target(world);
    aim_3d(world, outward);
    for _ in 0..1500 {
        cruise(world, 34.3);
        if ratio(world) > 4.05 {
            break;
        }
    }
    assert!(ratio(world) > 4.05);
    stop(world);
}

fn return_to_corona(world: &mut World) {
    let sun = world.celestial_snapshot().unwrap().sun.position;
    aim_3d(world, sun);
    for _ in 0..1500 {
        cruise(world, 34.3);
        if ratio(world) <= 4.0 {
            return;
        }
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    panic!("same commander could not return to the solar region");
}

#[test]
fn local_jump_after_solar_exposure_requires_its_traffic_witness_on_continue() {
    let mut world = World::new_commander(18319).unwrap();
    solar_approach(&mut world);
    leave_corona(&mut world);
    assert!(ratio(&world) > THERMAL_LIMIT);
    let before = world.snapshot();
    world.request_local_jump(before.tick).unwrap();
    let after = world.snapshot();
    assert_eq!(world.solar.runs.last().unwrap().motion, Motion::LocalJump);
    let saved = world.save_bytes().unwrap();
    assert_eq!(World::from_save_bytes(&saved).unwrap().snapshot(), after);

    let mut forged = World::from_save_bytes(&saved).unwrap();
    let witness_count = forged.solar.traffic_witnesses.iter().count();
    forged.solar.traffic_witnesses.remove(witness_count - 1);
    assert!(
        world
            .restore_bytes(&forged.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), saved);
}

#[test]
fn chunked_history_crosses_old_limit_and_repeated_same_commander_scooping_remains_live() {
    let mut world = World::new_commander(18303).unwrap();
    secret(&mut world, XyzzyAction::Enter);
    secret(&mut world, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut world, SystemId::RENAS);
    let identity = world.commander_id();
    let initial_fuel = fuel(&world);
    let initial_cash = world.credits_tenths();
    solar_approach(&mut world);
    let mut first_disk = Vec::new();
    let mut forced_limit = 0;
    for cycle in 0..3 {
        let opening = fuel(&world);
        refill_solar(&mut world, 4);
        assert!(fuel(&world) >= opening + 4);
        leave_corona(&mut world);
        // Distinct accepted controls deliberately cross many independently bounded chunks,
        // including the former whole-file cap, without forcing flight or dropping evidence.
        for index in 0..720 {
            let yaw = if index % 2 == 0 { 0.1 } else { -0.1 };
            world
                .step(FlightInput {
                    yaw,
                    ..FlightInput::default()
                })
                .unwrap();
        }
        let current = world.save_bytes().unwrap();
        assert!(current.len() > crate::save::MAX_SAVE_BYTES);
        assert!(world.solar.runs.completed.len() > 1);
        assert!(
            world
                .solar
                .runs
                .chunks()
                .all(|chunk| chunk.len() <= RUNS_PER_CHUNK)
        );
        assert_eq!(world.commander_id(), identity);
        let cold = World::from_save_bytes(&current).unwrap();
        assert_eq!(cold.snapshot(), world.snapshot());
        assert_eq!(cold.solar_snapshot(), world.solar_snapshot());
        assert_eq!(cold.solar, world.solar);
        if cycle == 0 {
            forced_limit = world.solar.encoded_len();
            first_disk = current;
        } else {
            world.solar.file_limit = Some(forced_limit);
            assert!(world.solar_save_limit_reached(forced_limit));
            assert_eq!(world.save_bytes(), Err(SaveError::TooLarge));
            let previous = World::from_save_bytes(&first_disk).unwrap();
            assert_eq!(previous.commander_id(), identity);
            assert!(fuel(&previous) < fuel(&world));
        }
        world = cold;
        if cycle < 2 {
            return_to_corona(&mut world);
        }
    }
    assert!(fuel(&world) >= initial_fuel + 12);
    assert_eq!(world.credits_tenths(), initial_cash);
    assert!(!world.solar_save_limit_reached(crate::save::MAX_SOLAR_HISTORY_BYTES));
    world.solar.file_limit = Some(forced_limit);
    assert!(world.solar_save_limit_reached(forced_limit));
    assert_eq!(world.save_bytes(), Err(SaveError::TooLarge));
    return_to_corona(&mut world);
    // Even after the forced outer refusal, the exact same pilot can still steer and scoop.
    refill_solar(&mut world, 2);
    assert!(world.solar_save_limit_reached(forced_limit));
    assert_eq!(world.save_bytes(), Err(SaveError::TooLarge));
    assert!(fuel(&world) >= initial_fuel + 14);
}

#[test]
fn malformed_chunk_size_and_truncated_history_refuse_without_live_replacement() {
    let mut world = World::new_commander(18306).unwrap();
    solar_approach(&mut world);
    stop(&mut world);
    for i in 0..(RUNS_PER_CHUNK + 4) {
        world
            .step(FlightInput {
                yaw: if i % 2 == 0 { 0.1 } else { -0.1 },
                ..FlightInput::default()
            })
            .unwrap();
    }
    let before = world.save_bytes().unwrap();
    let start = before.len() - 8 - world.solar.encoded_len();
    let count_at = start + 8 + 1;
    let length_at = count_at + 4;
    let reseal = |bytes: &mut [u8]| {
        let end = bytes.len() - 8;
        let digest = crate::save::checksum(&bytes[..end]);
        bytes[end..].copy_from_slice(&digest.to_le_bytes());
    };
    let mut oversized = before.clone();
    oversized[count_at..count_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    reseal(&mut oversized);
    let mut wrong_chunk = before.clone();
    wrong_chunk[length_at..length_at + 2].copy_from_slice(&1_u16.to_le_bytes());
    reseal(&mut wrong_chunk);
    let mut truncated = before.clone();
    truncated.remove(length_at + 2);
    reseal(&mut truncated);
    for bad in [oversized, wrong_chunk, truncated] {
        assert!(World::from_save_bytes(&bad).is_err());
        assert!(world.restore_bytes(&bad).is_err());
        assert_eq!(world.save_bytes().unwrap(), before);
    }
}

#[test]
fn genuine_planet_refusal_replays_attempted_input_and_rejects_forged_clear_stop_or_crossing() {
    let mut world = World::new_commander(18307).unwrap();
    let initial_fuel = fuel(&world);
    solar_approach(&mut world);
    leave_corona(&mut world);
    let planet = world.celestial_snapshot().unwrap().planet;
    aim_3d(&mut world, planet.position);
    for _ in 0..6000 {
        cruise(&mut world, 34.3);
        if world.snapshot().motion_refusal == Some(crate::MotionRefusal::CelestialContact) {
            break;
        }
    }
    assert_eq!(
        world.snapshot().motion_refusal,
        Some(crate::MotionRefusal::CelestialContact)
    );
    assert_eq!(world.snapshot().speed, 0.0);
    let last = world.solar.runs.last().unwrap();
    let Motion::Stopped {
        kind: StopKind::Celestial,
        input,
    } = last.motion
    else {
        panic!("actual stop lost its attempted control");
    };
    let scene = State::scene(
        &world,
        last.opening.system,
        last.opening.visit,
        last.opening.tick,
    )
    .unwrap();
    let hull = world.station_data.as_ref().unwrap().player_radius();
    let attempted = last
        .opening
        .frame
        .advance(Motion::Active(input), crate::PlayerHullKind::Peregrine)
        .unwrap();
    assert!(
        scene
            .planet
            .blocks_motion(last.opening.frame.position, attempted.position, hull)
    );
    assert!(
        !scene
            .sun
            .blocks_motion(last.opening.frame.position, attempted.position, hull)
    );
    assert!(
        super::history::replay_motion(
            &world,
            last.opening,
            Motion::Active(input),
            &scene,
            None,
            &mut std::iter::empty()
        )
        .is_err()
    );
    let bytes = world.save_bytes().unwrap();
    let cold = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(cold.snapshot(), world.snapshot());
    assert_eq!(cold.solar_snapshot(), world.solar_snapshot());
    assert_eq!(fuel(&cold), initial_fuel);
    let mut crossing = World::from_save_bytes(&bytes).unwrap();
    let index = crossing.solar.runs.len() - 1;
    crossing.solar.runs.get_mut(index).unwrap().motion = Motion::Active(input);
    assert!(crossing.save_bytes().is_err());
    assert!(
        world
            .restore_bytes(&crossing.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), bytes);

    // A stationary turn near the genuine obstacle is legal, and must not be replaced
    // by a made-up stop merely because a stop occurred on the preceding tick.
    let orientation = world.snapshot().orientation;
    world
        .step(FlightInput {
            yaw: 0.25,
            ..FlightInput::default()
        })
        .unwrap();
    assert_eq!(world.snapshot().motion_refusal, None);
    assert_ne!(world.snapshot().orientation, orientation);
    let genuine = world.save_bytes().unwrap();
    let mut forged = World::from_save_bytes(&genuine).unwrap();
    let index = forged.solar.runs.len() - 1;
    let run = forged.solar.runs.last().unwrap();
    let Motion::Active(input) = run.motion else {
        panic!("expected clear movement");
    };
    let clear_scene = State::scene(
        &world,
        run.opening.system,
        run.opening.visit,
        run.opening.tick,
    )
    .unwrap();
    let attempted = run
        .opening
        .frame
        .advance(Motion::Active(input), crate::PlayerHullKind::Peregrine)
        .unwrap();
    assert!(!clear_scene.blocks_motion(run.opening.frame.position, attempted.position, hull));
    let fake = Motion::Stopped {
        input,
        kind: StopKind::Celestial,
    };
    assert!(
        super::history::replay_motion(
            &world,
            run.opening,
            fake,
            &clear_scene,
            None,
            &mut std::iter::empty()
        )
        .is_err()
    );
    forged.solar.runs.get_mut(index).unwrap().motion = fake;
    assert!(forged.save_bytes().is_err());
    assert!(
        world
            .restore_bytes(&forged.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), genuine);
    let recovered = World::from_save_bytes(&genuine).unwrap();
    assert_eq!(recovered.solar_snapshot(), world.solar_snapshot());
    assert_eq!(fuel(&recovered), initial_fuel);
}

#[test]
fn actual_npc_scene_proves_only_the_bound_attempted_sweep_and_witness_codec() {
    let mut world = World::new_commander(18308).unwrap();
    launch(&mut world);
    let mut retained = None;
    for _ in 0..1800 {
        cruise(&mut world, 34.3);
        let identity = world.combat_identity().unwrap();
        let scene = world.traffic.missile_scene(
            identity.system,
            world.state.tick,
            crate::traffic::SceneStage::Command(world.combat.emissions),
        );
        if !scene.bodies.is_empty() {
            retained = Some(scene);
            break;
        }
    }
    let identity = world.combat_identity().unwrap();
    let scene = retained.unwrap_or_else(|| panic!("actual traffic scene"));
    let actor = scene
        .bodies
        .first()
        .unwrap_or_else(|| panic!("actual traffic scene"));
    let data = world.station_data.as_ref().unwrap();
    let radius = data.player_clearance_radius()
        + actor.id.geometry(data).unwrap().player_clearance_radius()
        + 1.0;
    // This is an isolated geometry fixture using an actual retained scene, not a claimed
    // public collision journey. The attempted player pose is deliberately placed just outside.
    let frame = MotionFrame {
        position: [
            actor.pose.position.x as f32,
            actor.pose.position.y as f32,
            (actor.pose.position.z - radius - 0.1) as f32,
        ],
        orientation: [0.0, 0.0, 0.0, 1.0],
        speed: 34.3,
    };
    let opening = Anchor {
        system: identity.system,
        visit: identity.visit,
        tick: world.state.tick,
        clock: world.combat.physical_tick(),
        frame,
    };
    let witness = TrafficWitness {
        clock: opening.clock,
        scene,
    };
    let mut writer = Writer::new();
    witness.encode(&mut writer).unwrap();
    let mut reader = Reader::new(&writer.bytes);
    assert_eq!(TrafficWitness::decode(&mut reader).unwrap(), witness);
    assert!(reader.finished());
    let motion = Motion::Stopped {
        input: FlightInput::default(),
        kind: StopKind::Traffic,
    };
    let scene = State::scene(&world, identity.system, identity.visit, opening.tick).unwrap();
    let stopped = super::history::replay_motion(
        &world,
        opening,
        motion,
        &scene,
        None,
        &mut std::iter::once(&witness),
    )
    .unwrap();
    assert_eq!(stopped.position, frame.position);
    assert_eq!(stopped.speed, 0.0);
    assert!(
        super::history::replay_motion(
            &world,
            opening,
            motion,
            &scene,
            None,
            &mut std::iter::empty()
        )
        .is_err()
    );
    let mut wrong = witness;
    wrong.clock += 1;
    assert!(
        super::history::replay_motion(
            &world,
            opening,
            motion,
            &scene,
            None,
            &mut std::iter::once(&wrong)
        )
        .is_err()
    );
}

#[test]
fn historic_mule_active_crossing_refuses_but_genuine_legacy_overlap_escape_remains_legal() {
    let bytes = include_bytes!("../../../tests/fixtures/renas-mule-pre-pr-overlap-v17.bin");
    let mut world = World::from_save_bytes(bytes).unwrap();
    let identity = world.combat_identity().unwrap();
    assert!(world.mule_actor_snapshot().is_none());
    let collider = world
        .historic_renas_mule_collider(identity.system, identity.visit)
        .unwrap()
        .unwrap();
    let opening = State::anchor(
        world.state,
        identity.system,
        identity.visit,
        world.combat.physical_tick(),
    );
    let scene = State::scene(&world, identity.system, identity.visit, opening.tick).unwrap();
    let clear_escape = super::history::replay_motion(
        &world,
        opening,
        Motion::Active(FlightInput::default()),
        &scene,
        Some(&collider),
        &mut std::iter::empty(),
    )
    .unwrap();
    world.step(FlightInput::default()).unwrap();
    assert_eq!(MotionFrame::from(world.snapshot()), clear_escape);
    assert_eq!(world.snapshot().motion_refusal, None);

    let data = world.station_data.as_ref().unwrap();
    let source = crate::mule::MuleHullSource::bundled().unwrap();
    let berth = data.renas_mule_berth(&source).unwrap();
    let launch = data.launch_start().unwrap().position;
    let dx = berth.position.x - f64::from(launch[0]);
    let dz = berth.position.z - f64::from(launch[2]);
    let distance = dx.hypot(dz);
    let direction = [dx / distance, 0.0, dz / distance];
    let yaw = dx.atan2(dz) as f32;
    let orientation = super::super::axis_rotation(1, yaw);
    let span = f64::from(
        super::super::MAX_SPEED
            * super::super::FIXED_DELTA_SECONDS
            * super::super::DISTANCE_PER_SPEED_UNIT,
    );
    let input = FlightInput::default();
    let mut crossing = None;
    for step in 0..=((distance / span).ceil() as usize + 2) {
        let frame = MotionFrame {
            position: core::array::from_fn(|axis| {
                launch[axis] + (direction[axis] * step as f64 * span) as f32
            }),
            orientation,
            speed: super::super::MAX_SPEED,
        };
        let attempted = frame
            .advance(Motion::Active(input), crate::PlayerHullKind::Peregrine)
            .unwrap();
        let before = crate::station::flight_pose(frame.position, frame.orientation).unwrap();
        let after = crate::station::flight_pose(attempted.position, attempted.orientation).unwrap();
        if !data.crosses_aperture(before, after)
            && data.motion_clear(before, after, 0.0)
            && world
                .historic_renas_mule_motion_blocked(Some(&collider), before, after, 0.0)
                .unwrap()
        {
            crossing = Some(frame);
            break;
        }
    }
    let frame = crossing.unwrap_or_else(|| {
        panic!("actual fixed Mule collider did not block one accepted-size sweep")
    });
    let mut anchor = State::anchor(
        world.state,
        identity.system,
        identity.visit,
        world.combat.physical_tick(),
    );
    anchor.frame = frame;
    let scene = State::scene(&world, identity.system, identity.visit, anchor.tick).unwrap();
    assert!(
        super::history::replay_motion(
            &world,
            anchor,
            Motion::Active(input),
            &scene,
            Some(&collider),
            &mut std::iter::empty()
        )
        .is_err()
    );
    let stopped = super::history::replay_motion(
        &world,
        anchor,
        Motion::Stopped {
            input,
            kind: StopKind::Mule,
        },
        &scene,
        Some(&collider),
        &mut std::iter::empty(),
    )
    .unwrap();
    assert_eq!(stopped.position, frame.position);
    assert_eq!(stopped.speed, 0.0);
    anchor.frame.speed = 0.0;
    assert!(
        super::history::replay_motion(
            &world,
            anchor,
            Motion::Active(input),
            &scene,
            Some(&collider),
            &mut std::iter::empty()
        )
        .is_ok()
    );
}
#[test]
fn fitted_partially_charged_emp_keeps_actual_final_transfer_when_solar_heat_kills() {
    use crate::{EmpAxis, EmpEquipmentAction};
    let mut world = earned_world(18304);
    let fit = |world: &mut World, command| {
        let tick = world.snapshot().tick;
        let review = world.review_emp_equipment(command, tick).unwrap();
        world.prepare_emp_equipment(review, tick).unwrap().commit();
    };
    fit(&mut world, EmpEquipmentAction::Purchase);
    let item = world.owned_emp().unwrap().item;
    for _ in 0..2 {
        fit(
            &mut world,
            EmpEquipmentAction::Upgrade {
                item,
                axis: EmpAxis::Capacity,
            },
        );
    }
    solar_approach(&mut world);
    let mut final_before = 0.0;
    for _ in 0..1500 {
        if world.combat_snapshot().unwrap().player.destroyed {
            break;
        }
        final_before = world.emp_snapshot().unwrap().bank_energy;
        if ratio(&world) > 1.95 {
            cruise(&mut world, 34.3);
        } else {
            cruise(&mut world, 0.0);
        }
    }
    assert_eq!(world.solar_snapshot().unwrap().cabin_temperature, 1.0);
    let emp = world.emp_snapshot().unwrap();
    assert!(emp.bank_energy > final_before && emp.bank_energy < emp.bank_capacity);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.emp_snapshot(), Some(emp));
    assert_eq!(cold.combat_snapshot(), world.combat_snapshot());
}

#[test]
fn bonded_freight_loss_forfeits_bond_and_preserves_original_ids() {
    use crate::freight::{BondedAction, BondedUnit};
    let mut world = World::new_commander(18294).unwrap();
    let tick = world.snapshot().tick;
    let review = world
        .review_module(ModuleAction::Bonded(BondedAction::Accept(0)), tick)
        .unwrap();
    world.prepare_module(review, tick).unwrap().commit();
    let issued = world.bonded_records().pop().unwrap();
    solar_approach(&mut world);
    overheat_unfitted_ship(&mut world);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    let lost = cold.bonded_records().pop().unwrap();
    assert_eq!(lost.issue_revision, issued.issue_revision);
    assert_eq!(lost.units, [BondedUnit::Lost; 3]);
    assert_eq!(cold.credits_tenths(), Some(6450));
    assert!(
        cold.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .is_empty()
    );
}

// Each pass leaves the hot corona before turning for another approach or spooling the drive.
pub(in crate::flight) fn scoop_for_jump(world: &mut World, minimum: u16) {
    use crate::flight::missiles::tests::stop;

    solar_approach(world);
    let sun = world.celestial_snapshot().unwrap().sun.position;
    for _ in 0..60 {
        aim_3d(world, sun);
        for _ in 0..3000 {
            if ratio(world) < 2.7 || fuel(world) >= minimum {
                break;
            }
            cruise(world, 8.0);
        }
        stop(world);
        let position = world.snapshot().position.map(f64::from);
        aim_3d(
            world,
            Vec3::new(
                2.0 * position[0] - sun.x,
                2.0 * position[1] - sun.y,
                2.0 * position[2] - sun.z,
            ),
        );
        for _ in 0..3000 {
            if ratio(world) >= 3.5 {
                break;
            }
            cruise(world, 8.0);
        }
        stop(world);
        if fuel(world) >= minimum {
            return;
        }
    }
    panic!("paid scoops failed to gather enough fuel for the selected jump");
}

pub(in crate::flight) fn journey_by_clinic_corridor(world: &mut World, station: SystemId) {
    journey_to_orbital(world, station, station == SystemId::CEDAMAR);
}

pub(in crate::flight) fn journey_to_orbital(
    world: &mut World,
    station: SystemId,
    reserve_clinic_fuel: bool,
) {
    *world = fly_to_orbital(world, station, reserve_clinic_fuel).resume();
}

struct OrbitalArrival {
    save: Vec<u8>,
    dock: crate::navigation::DockContext,
}

impl OrbitalArrival {
    fn resume(&self) -> World {
        let world = World::from_save_bytes(&self.save).unwrap();
        assert_eq!(world.current_dock_context(), Some(self.dock));
        world
    }
}

fn fly_to_orbital(
    world: &mut World,
    station: SystemId,
    reserve_clinic_fuel: bool,
) -> OrbitalArrival {
    use crate::navigation::{CHART_DESTINATIONS, DockOrigin, OriginalNavigation};
    assert!(CHART_DESTINATIONS.contains(&station));
    let departure = world.current_dock_context().unwrap();
    let distance = OriginalNavigation::bundled()
        .unwrap()
        .distance_ly(departure.system(), station)
        .unwrap();
    // A clinic offer checks the next leg against the fuel actually on board at pickup.
    let onward = if reserve_clinic_fuel {
        OriginalNavigation::bundled()
            .unwrap()
            .distance_ly(
                station,
                if station == SystemId::CELALEN {
                    SystemId::CEDAMAR
                } else {
                    SystemId::CELALEN
                },
            )
            .unwrap()
    } else {
        0.0
    };
    let minimum = (10.0 * distance).ceil() as u16 + (10.0 * onward).ceil() as u16;
    if departure.system() == SystemId::LARERIA {
        world.request_refuel(world.snapshot().tick).unwrap();
    }
    if fuel(world) < minimum {
        scoop_for_jump(world, minimum);
    } else {
        launch(world);
    }
    assert!(!world.dock_context_is_current(&departure));
    world.request_jump(station, world.snapshot().tick).unwrap();
    let ticks = world
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    for _ in 0..ticks {
        world.step(FlightInput::default()).unwrap();
    }
    assert!(world.current_dock_context().is_none());
    crate::flight::missiles::tests::dock(world);
    let arrival = world.current_dock_context().unwrap();
    assert_eq!(arrival.origin(), DockOrigin::PhysicalEntry);
    assert_eq!(arrival.owner(), departure.owner());
    assert_eq!(arrival.station_class(), "main-orbital");
    assert_eq!(arrival.system(), station);
    assert!(arrival.visit() > departure.visit());
    OrbitalArrival {
        save: world.save_bytes().unwrap(),
        dock: arrival,
    }
}

pub(in crate::flight) fn earned_cedamar(seed: u64) -> World {
    // Fly each repeated route once per test process. Every case still does the
    // original final Continue, from the same pre-Continue bytes and dock epoch.
    use std::sync::OnceLock;
    static ARRIVALS: [OnceLock<OrbitalArrival>; 4] = [const { OnceLock::new() }; 4];
    let slot = match seed {
        19407 => 0,
        19408 => 1,
        19409 => 2,
        19416 => 3,
        _ => return earn_clinic_arrival(seed, true).resume(),
    };
    ARRIVALS[slot]
        .get_or_init(|| earn_clinic_arrival(seed, true))
        .resume()
}

fn earn_clinic_arrival(seed: u64, reserve_clinic_fuel: bool) -> OrbitalArrival {
    let mut world = earned_world(seed);
    module(
        &mut world,
        ModuleKind::Cabin(crate::CabinGrade::PackedStasis),
    );
    earned_cedamar_with_fuel(world, reserve_clinic_fuel)
}

pub(in crate::flight) fn earned_cedamar_from(world: World) -> World {
    earned_cedamar_with_fuel(world, true).resume()
}

fn earned_cedamar_with_fuel(mut world: World, reserve_clinic_fuel: bool) -> OrbitalArrival {
    module(&mut world, ModuleKind::FuelScoops);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelStorage);
    world.request_refuel(world.snapshot().tick).unwrap();
    let origin = world.current_dock_context().unwrap().system();
    let reach = world.jump_reach_ly().unwrap();
    let path = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .fewest_jumps(origin, SystemId::CEDAMAR, reach, reach)
        .unwrap();
    let (destination, corridor) = path.split_last().unwrap();
    assert_eq!(*destination, SystemId::CEDAMAR);
    for &station in corridor.iter().skip(1) {
        journey_to_orbital(&mut world, station, false);
    }
    fly_to_orbital(&mut world, *destination, reserve_clinic_fuel)
}

#[test]
fn original_clinic_ports_require_physical_entry_and_retain_the_current_visit_on_continue() {
    let mut world = earned_cedamar(19407);
    journey_by_clinic_corridor(&mut world, SystemId::CELALEN);
}

#[test]
fn destroying_the_loaded_clinic_carrier_ends_original_custody_without_reception() {
    let mut world = earned_cedamar(19410);
    let loan = world.review_repair_desk().unwrap();
    world.prepare_repair(loan).unwrap().commit();
    let pickup = world.review_clinic_desk().unwrap();
    world.prepare_clinic(pickup).unwrap().commit();
    let cash = world.credits_tenths();
    solar_approach(&mut world);
    for _ in 0..3000 {
        if world.combat_snapshot().unwrap().player.destroyed {
            break;
        }
        let speed = if ratio(&world) > 1.95 { 34.3 } else { 0.0 };
        cruise(&mut world, speed);
    }
    assert!(world.combat_snapshot().unwrap().player.destroyed);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.repair_loop.issued(), 1);
    assert_eq!(cold.held_repair_units().count(), 0);
    assert!(!cold.repair_loop_completed());
    assert_eq!(cold.cold_chain.issued(), 1);
    assert_eq!(cold.oldest_clinic_sample(), None);
    assert!(!cold.clinic_family_completed());
    assert_eq!(cold.credits_tenths(), cash);
}

#[test]
fn clinic_refuses_an_offer_until_the_actual_onward_leg_is_fuelled() {
    let world = earn_clinic_arrival(19413, false).resume();
    assert_eq!(
        world.current_dock_context().unwrap().system(),
        SystemId::CEDAMAR
    );
    assert_eq!(
        world.review_clinic_desk().unwrap_err(),
        "Pickup requires enough fuel and drive range to reach Celalen"
    );
    assert_eq!(world.cold_chain.issued(), 0);
}

#[test]
fn utility_route_reaches_mamanar_main_orbital_with_measured_fuel_and_cold_stops() {
    earned_mamanar_main(false);
}
fn earned_mamanar_main(with_materials: bool) -> World {
    use crate::navigation::{OriginalNavigation, stock_jump_fuel_cost};
    let mut world = earned_world(19408);
    module(&mut world, ModuleKind::FuelScoops);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelStorage);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey_by_clinic_corridor(&mut world, SystemId::AVENOR);
    world.request_refuel(world.snapshot().tick).unwrap();
    let catalogue = OriginalNavigation::bundled().unwrap();
    let range = world.jump_reach_ly().unwrap();
    let route = catalogue
        .fewest_jumps(
            SystemId::AVENOR,
            SystemId::MAMANAR,
            range.min(f64::from(fuel(&world)) / 10.0),
            range,
        )
        .unwrap();
    assert_eq!(
        route,
        [
            SystemId::AVENOR,
            SystemId::NAVIDOR,
            SystemId::ORVIA,
            SystemId::MAMANAR
        ]
    );
    if with_materials {
        let review = world.review_field_relief_desk().unwrap();
        assert_eq!(review.route, route);
        assert_eq!(review.payment_tenths, 9400);
        let cash = world.credits_tenths();
        world.prepare_field_relief(review).unwrap().commit();
        assert_eq!(world.field_relief.tonnes(), 4);
        assert_eq!(cash, world.credits_tenths());
        world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    }
    for (leg, expected) in route.windows(2).zip([75, 89, 74]) {
        let distance = catalogue.distance_ly(leg[0], leg[1]).unwrap();
        assert_eq!(stock_jump_fuel_cost(distance).unwrap(), expected);
        let spent = world.navigation.unwrap().fuel_spent();
        journey_by_clinic_corridor(&mut world, leg[1]);
        assert_eq!(
            world.navigation.unwrap().fuel_spent() - spent,
            u64::from(expected)
        );
        let dock = world.current_dock_context().unwrap();
        assert_eq!(dock.system(), leg[1]);
        assert_eq!(dock.station_class(), "main-orbital");
    }
    world
}

#[test]
fn mamanar_remote_utility_requires_a_separate_physical_entry_and_relaunches_at_its_own_berth() {
    let mut world = earned_mamanar_main(false);
    let mut legacy = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    legacy.utility_birth = None;
    let legacy = World::from_save_bytes(&legacy.save_bytes().unwrap()).unwrap();
    assert!(!legacy.current_utility_present());
    assert!(legacy.remote_utility_resident().is_none());

    fly_to_remote_utility(&mut world);
    launch(&mut world);
    assert_eq!(world.snapshot().position[1], -6000.0);
    let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();

    // Isolate the command boundary around the admitted utility. These positions
    // exercise the distance check only and never enter persisted flight history.
    let tick = cold.snapshot().tick;
    cold.state.position = [0.0, -6000.0, 100.0];
    assert_eq!(
        cold.request_jump(SystemId::CELALEN, tick),
        Err(crate::navigation::NavigationError::MassLocked)
    );
    cold.state.position[2] = 601.0;
    assert_ne!(
        cold.request_jump(SystemId::CELALEN, tick),
        Err(crate::navigation::NavigationError::MassLocked)
    );
}
fn fly_to_remote_utility(world: &mut World) {
    let main = world.current_dock_context().unwrap();
    launch(world);
    stop(world);
    let opening = world.snapshot().position;
    aim_3d(
        world,
        Vec3::new(f64::from(opening[0]), -6000.0, f64::from(opening[2])),
    );
    for _ in 0..15000 {
        let remaining = world.snapshot().position[1] + 6000.0;
        if remaining < 1.0 {
            break;
        }
        cruise(world, (remaining / 50.0).clamp(0.2, 24.0));
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    stop(world);
    let position = world.snapshot().position.map(f64::from);
    assert!((position[1] + 6000.0).abs() < 2.0);
    aim_3d(
        world,
        Vec3::new(position[0], position[1], position[2] + 2000.0),
    );
    aim_3d(world, Vec3::new(0.0, -6000.0, 0.0));
    let snapshot = world.snapshot();
    let pose = crate::station::flight_pose(snapshot.position, snapshot.orientation).unwrap();
    let up = pose
        .orientation
        .inverse_coordinates(Vec3::new(0.0, 1.0, 0.0));
    let angle = (-up.x).atan2(up.y) as f32;
    let per_tick = super::super::ROLL_RATE * super::super::FIXED_DELTA_SECONDS;
    let ticks = (angle.abs() / per_tick).ceil() as u16;
    for _ in 0..ticks {
        world
            .step(FlightInput {
                roll: angle / (per_tick * f32::from(ticks)),
                ..Default::default()
            })
            .unwrap();
    }
    for _ in 0..7000 {
        if world.current_dock_context().is_some() {
            break;
        }
        cruise(world, 4.0);
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    let berth = world.current_dock_context().unwrap();
    assert_eq!(berth.station_class(), "remote-utility-sh102-g0-s237");
    assert_ne!(main, berth);
    *world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.current_dock_context(), Some(berth));
    let genuine = world.save_bytes().unwrap();
    let mut forged = World::from_save_bytes(&genuine).unwrap();
    forged.utility_berths = Default::default();
    assert!(
        world
            .restore_bytes(&forged.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), genuine);
}

#[test]
fn four_original_relief_tonnes_fly_to_the_utility_and_settle_once_after_cold_installation() {
    let mut world = earned_mamanar_main(true);
    assert!(
        world
            .review_field_relief(crate::ReliefAction::Install)
            .is_err()
    );
    fly_to_remote_utility(&mut world);
    let cash = world.credits_tenths().unwrap();
    let review = world.review_field_relief_desk().unwrap();
    assert_eq!(review.action, crate::ReliefAction::Install);
    world.prepare_field_relief(review).unwrap().commit();
    assert_eq!(world.field_relief.tonnes(), 0);
    assert_eq!(world.credits_tenths(), Some(cash));
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    let mut forged = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    forged.utility_birth = None;
    assert!(forged.save_bytes().is_err());
    assert!(
        forged
            .review_field_relief(crate::ReliefAction::Receive)
            .is_err()
    );
    let review = world.review_field_relief_desk().unwrap();
    assert_eq!(review.action, crate::ReliefAction::Receive);
    world.prepare_field_relief(review.clone()).unwrap().commit();
    assert!(world.prepare_field_relief(review).is_err());
    assert_eq!(world.credits_tenths(), Some(cash + 9400));
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(cold.field_relief_completed());
}

#[test]
fn utility_regulator_recharges_actual_source_hull_damage_only_in_physical_time() {
    let mut world = earned_mamanar_main(true);
    fly_to_remote_utility(&mut world);
    let review = world.review_field_relief_desk().unwrap();
    world.prepare_field_relief(review).unwrap().commit();
    launch(&mut world);
    stop(&mut world);
    // Authored front-face centroid on the right strut, outside the useful aperture.
    aim_3d(&mut world, Vec3::new(69.495, -6016.128, 141.12));
    let shot = world
        .request_fire_front_pulse(world.snapshot().tick)
        .unwrap();
    assert!(
        matches!(
            shot.contact,
            super::super::PulseContact::UtilityStation { .. }
        ),
        "{shot:?}"
    );
    assert_eq!(world.remote_utility_energy_hundredths(), Some(498500));
    let bytes = world.save_bytes().unwrap();
    let mut forged = World::from_save_bytes(&bytes).unwrap();
    forged.utility_condition = Default::default();
    assert!(World::from_save_bytes(&forged.unchecked_test_save().unwrap()).is_err());
    let mut cold = World::from_save_bytes(&bytes).unwrap();
    for _ in 0..30 {
        cold.step(FlightInput::default()).unwrap();
    }
    assert_eq!(cold.remote_utility_energy_hundredths(), Some(499000));
    for _ in 0..90 {
        cold.step(FlightInput::default()).unwrap();
    }
    assert_eq!(cold.remote_utility_energy_hundredths(), Some(500000));
}

#[test]
fn destruction_of_the_original_haven_ends_station_receiving_and_preserves_the_held_property() {
    let mut world = earned_mamanar_main(true);
    fly_to_remote_utility(&mut world);
    launch(&mut world);
    stop(&mut world);
    aim_3d(&mut world, Vec3::new(69.495, -6016.128, 141.12));
    use crate::station::remote_utility::ResidentLocation;
    let resident = world.remote_utility_resident().unwrap();
    assert_eq!(resident.location, ResidentLocation::AtDholeHaven);
    let mut fatal = None;
    let opening = world.credits_tenths();
    for _ in 0..334 {
        let shot = world
            .request_fire_front_pulse(world.snapshot().tick)
            .unwrap();
        assert!(matches!(
            shot.contact,
            super::super::PulseContact::UtilityStation { .. }
        ));
        if world.remote_utility_energy_hundredths() == Some(0) {
            let current = world.remote_utility_resident().unwrap();
            assert_eq!(current.engineer, resident.engineer);
            assert_eq!(current.birth_visit, resident.birth_visit);
            let ResidentLocation::UnobservedAfterStationLoss(incident) = current.location else {
                panic!("missing resident casualty")
            };
            assert_eq!(
                (incident.emission, incident.tick, incident.physical_tick),
                (
                    world.combat.emissions,
                    world.snapshot().tick,
                    world.combat.physical_tick()
                )
            );
            assert_eq!(incident.weapon, crate::OrdinaryWeapon::FrontPulseLaser);
            assert_eq!(incident.visit, world.snapshot().navigation.unwrap().visit);
            assert!(fatal.replace(current).is_none());
        } else {
            assert_eq!(world.remote_utility_resident(), Some(resident));
        }
        for _ in 0..60 {
            world.step(FlightInput::default()).unwrap();
        }
    }
    assert_eq!(world.remote_utility_energy_hundredths(), Some(0));
    let row = world.manager_entry("W04");
    assert_eq!(row.state, crate::MissionState::Active);
    assert!(row.objective.contains("Avenor without payment"));
    let saved = world.save_bytes().unwrap();
    let mut cold = World::from_save_bytes(&saved).unwrap();
    let shot = cold.request_fire_front_pulse(cold.snapshot().tick).unwrap();
    assert!(!matches!(
        shot.contact,
        super::super::PulseContact::UtilityStation { .. }
    ));
    assert!(fatal.is_some());
    assert_eq!(cold.remote_utility_resident(), fatal);
    assert_eq!(cold.field_relief.tonnes(), 4);
    assert_eq!(opening, cold.credits_tenths());
    assert!(!cold.field_relief_completed());
}

#[test]
fn senn_permit_binds_paid_fit_and_reserves_one_tonne_across_continue() {
    use crate::equipment::TargetingTier;
    use crate::{RecorderAction, TargetIdentity};
    let mut w = earned_world(19425);
    assert!(w.review_recorder(RecorderAction::Permit).is_err());
    for item in [
        ModuleKind::Targeting(TargetingTier::Basic),
        ModuleKind::SalvageTargeting,
        ModuleKind::FuelScoops,
    ] {
        module(&mut w, item);
    }
    w.request_refuel(w.snapshot().tick).unwrap();
    let start = w.current_dock_context().unwrap().system();
    let reach = w.jump_reach_ly().unwrap();
    let path = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .fewest_jumps(start, SystemId::CEDAMAR, reach, reach)
        .unwrap();
    for s in path.into_iter().skip(1) {
        journey_to_orbital(&mut w, s, s == SystemId::CEDAMAR);
    }
    let before = w.service_snapshot().unwrap().used_tonnes;
    let cash = w.credits_tenths();
    let review = w.review_recorder(RecorderAction::Permit).unwrap();
    let bytes = w.save_bytes().unwrap();
    drop(w.prepare_recorder(review).unwrap());
    assert_eq!(w.save_bytes().unwrap(), bytes);
    w.prepare_recorder(review).unwrap().commit();
    assert_eq!(w.credits_tenths(), cash);
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, before + 1);
    assert!(w.review_recorder(RecorderAction::Permit).is_err());
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let mut cancelled = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let review = cancelled.review_recorder(RecorderAction::Cancel).unwrap();
    cancelled.prepare_recorder(review).unwrap().commit();
    assert_eq!(cancelled.service_snapshot().unwrap().used_tonnes, before);
    assert!(cancelled.review_recorder(RecorderAction::Permit).is_err());
    journey_to_orbital(&mut w, SystemId::CELALEN, true);
    assert!(w.review_recorder(RecorderAction::Cancel).is_err());
    launch(&mut w);
    assert!(w.recorder_encounter().is_some());
    assert!(
        w.scanner_targets()
            .iter()
            .any(|(id, _)| matches!(id, TargetIdentity::CrewRecorder { .. }))
    );
    let target = w.recorder_encounter().unwrap().recorder.position;
    let before_scan = Vec3::new(target.x, target.y, target.z - 600.);
    approach_recorder_waypoint(&mut w, before_scan);
    aim_3d(&mut w, target);
    for _ in 0..128 {
        w.cycle_scanner_target(w.snapshot().tick, [1280, 720])
            .unwrap();
        if w.targeting_snapshot()
            .is_some_and(|s| matches!(s.identity, TargetIdentity::CrewRecorder { .. }))
        {
            break;
        }
    }
    w.step(FlightInput::default()).unwrap();
    assert!(
        w.recorder_observation_pending(),
        "recorder scan pose {:?}",
        w.snapshot()
    );
    let before_discard = w.save_bytes().unwrap();
    drop(w.prepare_recorder_observation().unwrap());
    w.discard_recorder_observation();
    assert_eq!(w.save_bytes().unwrap(), before_discard);
    assert!(!w.recorder_observation_pending() && !w.recorder_identified());
    w.step(FlightInput::default()).unwrap();
    w.prepare_recorder_observation().unwrap().commit();
    assert!(w.recorder_identified() && !w.recorder_aboard());
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let mut departing = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    departing
        .request_jump(SystemId::CEDAMAR, departing.snapshot().tick)
        .unwrap();
    assert!(departing.recorder_encounter().is_some());
    assert!(departing.recorder_sample(false).is_none());
    departing.step(FlightInput::default()).unwrap();
    assert!(departing.recorder_encounter().is_some());
    assert!(!departing.recorder_observation_pending() && !departing.recorder_aboard());
    let mut lost = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let cash_before_loss = lost.credits_tenths();
    for _ in 0..7 {
        while lost.pulse_laser_snapshot().unwrap().cooldown_ticks > 0 {
            lost.step(FlightInput::default()).unwrap();
        }
        let shot = lost.request_fire_front_pulse(lost.snapshot().tick).unwrap();
        assert!(matches!(
            shot.contact,
            crate::PulseContact::RecoveryActor { recorder: true, .. }
        ));
        lost = World::from_save_bytes(&lost.save_bytes().unwrap()).unwrap();
    }
    assert_eq!(
        lost.recorder_source_loss(),
        Some(crate::RecorderLoss::Destroyed)
    );
    assert!(!lost.recorder_complete());
    assert_eq!(lost.manager_entry("W05").state, crate::MissionState::Closed);
    assert_eq!(lost.credits_tenths(), cash_before_loss);
    assert_eq!(lost.service_snapshot().unwrap().used_tonnes, before);
    let scene = lost.recorder_encounter().unwrap();
    assert!(lost.recorder_cradle_intact() && !lost.recorder_in_space());
    assert!(
        !lost
            .scanner_targets()
            .iter()
            .any(|(id, _)| matches!(id, TargetIdentity::CrewRecorder { .. }))
    );
    let mesh = crate::station::recovery::RecoveryModel::SalamanderCradle
        .mesh()
        .unwrap();
    let face = mesh.triangles.first().unwrap();
    let vertex = scene.cradle.orientation.apply(mesh.vertices[face[0]]);
    aim_3d(
        &mut lost,
        Vec3::new(
            scene.cradle.position.x + vertex.x,
            scene.cradle.position.y + vertex.y,
            scene.cradle.position.z + vertex.z,
        ),
    );
    let hit = lost.request_fire_front_pulse(lost.snapshot().tick).unwrap();
    assert!(
        matches!(
            hit.contact,
            crate::PulseContact::RecoveryActor {
                recorder: false,
                ..
            }
        ),
        "{:?}",
        hit.contact
    );
    let cold = World::from_save_bytes(&lost.save_bytes().unwrap()).unwrap();
    assert!(cold.recorder_cradle_intact() && !cold.recorder_in_space());
    // Approach parallel to the +Z axis. The package must fit through the lower forward scoop.
    approach_recorder_waypoint(&mut w, Vec3::new(target.x, target.y + 45., target.z - 300.));
    let opening = w.snapshot().position.map(f64::from);
    aim_3d(
        &mut w,
        Vec3::new(opening[0], opening[1], opening[2] + 1200.),
    );
    let pose =
        crate::station::flight_pose(w.snapshot().position, w.snapshot().orientation).unwrap();
    let up = pose.orientation.inverse_coordinates(Vec3::new(0., 1., 0.));
    let angle = (-up.x).atan2(up.y) as f32;
    let rate = super::super::ROLL_RATE * super::super::FIXED_DELTA_SECONDS;
    let ticks = (angle.abs() / rate).ceil() as u16;
    for _ in 0..ticks {
        w.step(FlightInput {
            roll: angle / (rate * f32::from(ticks)),
            ..Default::default()
        })
        .unwrap();
    }
    for _ in 0..3000 {
        cruise(&mut w, 0.75);
        if w.recorder_observation_pending() {
            break;
        }
    }
    assert!(
        w.recorder_observation_pending(),
        "scoop pose {:?}",
        w.snapshot()
    );
    w.prepare_recorder_observation().unwrap().commit();
    assert!(w.recorder_aboard());
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, before + 1);
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert!(w.recorder_aboard());
    approach_recorder_waypoint(&mut w, Vec3::new(0., 0., 2200.));
    crate::flight::missiles::tests::dock(&mut w);
    journey_by_clinic_corridor(&mut w, SystemId::CEDAMAR);
    let cash = w.credits_tenths().unwrap();
    let mut carrier = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    solar_approach(&mut carrier);
    for _ in 0..3000 {
        if carrier.combat_snapshot().unwrap().player.destroyed {
            break;
        }
        let speed = if ratio(&carrier) > 1.95 { 34.3 } else { 0.0 };
        cruise(&mut carrier, speed);
    }
    let carrier = World::from_save_bytes(&carrier.save_bytes().unwrap()).unwrap();
    assert_eq!(
        carrier.recorder_source_loss(),
        Some(crate::RecorderLoss::CarrierLost)
    );
    assert!(!carrier.recorder_aboard() && !carrier.recorder_complete());
    assert_eq!(carrier.service_snapshot().unwrap().used_tonnes, before);
    assert_eq!(carrier.credits_tenths(), Some(cash));
    let receive = w.review_recorder(RecorderAction::Receive).unwrap();
    w.prepare_recorder(receive).unwrap().commit();
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert!(w.recorder_complete());
    assert!(
        w.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .any(|c| c.clue_id == "exchange-service-record-recovery")
    );
    assert_eq!(w.credits_tenths(), Some(cash + 6500));
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, before);
    assert!(w.prepare_recorder(receive).is_err());
}

pub(in crate::flight) fn approach_recorder_waypoint(w: &mut World, target: Vec3) {
    aim_3d(w, target);
    for _ in 0..15000 {
        let p = w.snapshot().position.map(f64::from);
        let d = Vec3::new(target.x - p[0], target.y - p[1], target.z - p[2]);
        let dist = d.dot(d).sqrt();
        if dist < 1. {
            stop(w);
            return;
        }
        let pose =
            crate::station::flight_pose(w.snapshot().position, w.snapshot().orientation).unwrap();
        if d.dot(pose.orientation.z) / dist < 0.999 {
            aim_3d(w, target);
        }
        cruise(w, ((dist / 50.).clamp(0.2, 30.)) as f32);
        assert_eq!(
            w.snapshot().motion_refusal,
            None,
            "approach {:?} {:?}",
            target,
            w.snapshot().position
        );
    }
    panic!("SENN waypoint not reached {:?}", w.snapshot().position);
}

#[test]
fn induction_ports_are_reachable_on_the_original_player_itinerary() {
    let mut world = earned_world(19408);
    module(&mut world, ModuleKind::FuelScoops);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelStorage);
    world.request_refuel(world.snapshot().tick).unwrap();
    assert_eq!(
        world.current_dock_context().unwrap().system(),
        SystemId::RENAS
    );
    for destination in [
        SystemId::AVENOR,
        SystemId::RENAS,
        SystemId::NAVIDOR,
        SystemId::ENMADAN,
        SystemId::RENAS,
        SystemId::NAVIDOR,
        SystemId::ENLIRIN,
        SystemId::NAVIDOR,
        SystemId::LARERIA,
        SystemId::CEVILIS,
        SystemId::LARERIA,
        SystemId::ENMADAN,
        SystemId::ENRON,
        SystemId::NAVIDOR,
        SystemId::AVENOR,
    ] {
        journey_by_clinic_corridor(&mut world, destination);
    }
}

fn record_scoop_turn(world: &World, pass: usize, phase: &str) {
    let ship = world.snapshot();
    let solar = world.solar_snapshot().unwrap();
    let player = world.combat_snapshot().unwrap().player;
    eprintln!(
        "Aelavia pass {pass} {phase}: tick={} mode={:?} speed={:.2} radius={:.3} temperature={:.3} energy={} fuel={} scoop={:?}",
        ship.tick,
        ship.mode,
        ship.speed,
        ratio(world),
        solar.cabin_temperature,
        player.energy_hundredths,
        fuel(world),
        solar.status
    );
    assert_eq!(ship.mode, crate::FlightMode::Flight);
    assert!(!player.destroyed);
    assert!(solar.cabin_temperature < 0.75, "solar danger at {phase}");
}

#[test]
fn aelavia_naval_purchase_recharges_in_flight_and_scoops_fuel_for_return() {
    use crate::navigation::SystemId;
    assert!(crate::navigation::CHART_DESTINATIONS.contains(&SystemId::AELAVIA));
    let mut world = earned_world(18296);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelScoops);
    // Disposable funding and advanced navigation. Keep the three paid utility items.
    secret(&mut world, XyzzyAction::Enter);
    secret(&mut world, XyzzyAction::ToggleUnlimitedFuel);
    assert!(!world.xyzzy_snapshot().unwrap().unlimited_fuel);
    module(&mut world, ModuleKind::ExtraEnergyUnit);
    journey(&mut world, SystemId::LARERIA);
    let naval = ModuleAction::Purchase {
        kind: ModuleKind::NavalEnergyUnit,
    };
    assert_eq!(
        world.review_module(naval, world.snapshot().tick),
        Err(crate::ModuleError::TechnologyUnavailable)
    );
    world.request_refuel(world.snapshot().tick).unwrap();
    let route = world
        .route_alternatives(SystemId::AELAVIA)
        .unwrap()
        .remove(0);
    assert_eq!(
        route.plan.systems(),
        &[SystemId::LARERIA, SystemId::AELAVIA]
    );
    assert!((route.distance_ly - 20.55).abs() < 0.01);
    journey(&mut world, SystemId::AELAVIA);
    let berth = world.current_dock_context().unwrap();
    assert_eq!(berth.system(), SystemId::AELAVIA);
    assert_eq!(fuel(&world), 270 - route.fuel_units);
    assert!(world.request_refuel(world.snapshot().tick).is_err());
    let offers = world.module_offers();
    assert_eq!(offers.len(), 1);
    assert_eq!(
        (
            offers[0].kind,
            offers[0].technology,
            offers[0].price_tenths,
            offers[0].available
        ),
        (ModuleKind::NavalEnergyUnit, 17, 196_000, true)
    );
    let cash = world.credits_tenths().unwrap();
    for _ in 0..7 {
        world.step(FlightInput::default()).unwrap();
    }
    let id = module(&mut world, ModuleKind::NavalEnergyUnit);
    assert_eq!(world.credits_tenths(), Some(cash - 196_000));
    let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(world.modular_equipment_snapshot().unwrap().items.iter().any(|i|
        i.id == id && i.slot == Some(crate::ModuleSlot::Energy)
        && matches!(i.provenance, ModuleProvenance::Paid { dock, paid_tenths: 196_000, .. } if dock == berth)
    ));
    crate::flight::modular::tests::check_naval_local_sortie(&world);
    for _ in 0..12 {
        world.step(FlightInput::default()).unwrap();
    }
    launch(&mut world);
    let first_flight_tick = world.snapshot().tick;
    assert_eq!(world.snapshot().mode, crate::FlightMode::Flight);
    approach_sun_in_flight(&mut world);
    let solar_flight_tick = world.snapshot().tick;
    record_scoop_turn(&world, 0, "outer approach");
    world
        .request_fire_front_laser(world.snapshot().tick)
        .unwrap();
    let energy = world.flight_resources_snapshot().unwrap().energy_hundredths;
    world.step(FlightInput::default()).unwrap();
    let recovered = world.flight_resources_snapshot().unwrap();
    assert_eq!(
        (
            recovered.energy_capacity_hundredths,
            recovered.energy_hundredths - energy
        ),
        (38_000, 21)
    );

    // Range is checked against unrounded distance, while the actual debit is in whole
    // units. Keep one spare unit after meeting both conditions on the return leg.
    let return_target = route
        .fuel_units
        .max((route.distance_ly * 10.0).ceil() as u16)
        + 1;
    assert!(fuel(&world) < return_target);
    for pass in 1..=8 {
        let sun = world.celestial_snapshot().unwrap().sun;
        record_scoop_turn(&world, pass, "turn inbound");
        aim_3d(&mut world, sun.position);
        for _ in 0..2500 {
            if fuel(&world) >= return_target || ratio(&world) <= 2.65 {
                break;
            }
            cruise(&mut world, 8.0);
        }
        // From speed 8 the ship uses about 0.05 solar radii to brake. At or beyond
        // 2.60 radii the equilibrium temperature is below the 0.75 cockpit warning.
        stop(&mut world);
        record_scoop_turn(&world, pass, "braked for outbound turn");
        let pos =
            crate::station::flight_pose(world.snapshot().position, world.snapshot().orientation)
                .unwrap()
                .position;
        aim_3d(
            &mut world,
            Vec3::new(
                2.0 * pos.x - sun.position.x,
                2.0 * pos.y - sun.position.y,
                2.0 * pos.z - sun.position.z,
            ),
        );
        for _ in 0..1500 {
            if ratio(&world) > 3.2 {
                break;
            }
            cruise(&mut world, 8.0);
        }
        assert!(ratio(&world) > 3.2, "failed to clear the collection band");
        if fuel(&world) >= return_target {
            break;
        }
    }
    let departure_fuel = fuel(&world);
    assert!(
        departure_fuel >= return_target,
        "collected {departure_fuel}, need {return_target}"
    );
    record_scoop_turn(&world, 0, "ready for return jump");
    assert!(!world.xyzzy_snapshot().unwrap().unlimited_fuel);
    assert_eq!(world.credits_tenths(), Some(cash - 196_000));
    world
        .request_jump(SystemId::LARERIA, world.snapshot().tick)
        .unwrap();
    while world.snapshot().navigation.unwrap().travel.is_some() {
        world.step(FlightInput::default()).unwrap();
    }
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(fuel(&cold), departure_fuel - route.fuel_units);
    assert_eq!(
        cold.snapshot().navigation.unwrap().system,
        SystemId::LARERIA
    );
    assert_eq!(
        cold.flight_resources_snapshot(),
        world.flight_resources_snapshot()
    );

    crate::flight::modular::tests::check_aelavia_receipt_chronology(
        &cold,
        first_flight_tick,
        solar_flight_tick,
    );

    // The last modular receipt is still the Aelavia purchase even after refuelling
    // and docking elsewhere. The flight exchange must retain that actual anchor.
    let mut world = cold;
    crate::flight::equipment::tests::dock_after_arrival(&mut world);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    launch(&mut world);
    stop(&mut world);
    assert!(
        world
            .cycle_mining_contact(world.snapshot().tick, [1280, 720])
            .unwrap()
    );
    let previous_front = world.front_laser_snapshot().unwrap().fitted_item_id;
    let cash = world.credits_tenths();
    world.select_auto_mining_tool().unwrap();
    let mining = world.fitted_mining_tool().unwrap().item;
    let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.fitted_mining_tool().unwrap().item, mining);
    cold.restore_auto_mining_tool().unwrap();
    let restored = World::from_save_bytes(&cold.save_bytes().unwrap()).unwrap();
    assert_eq!(
        restored.front_laser_snapshot().unwrap().fitted_item_id,
        previous_front
    );
    assert_eq!(restored.credits_tenths(), cash);
}

#[path = "custody_rescue_tests.rs"]
mod custody_rescue;

fn c08_commissioned_avenor_visit() -> World {
    use crate::flight::InductionAction;
    let mut world = earned_world(19408);
    module(&mut world, ModuleKind::FuelScoops);
    module(&mut world, ModuleKind::FuelStorage);
    module(&mut world, ModuleKind::FuelStorage);
    world.request_refuel(world.snapshot().tick).unwrap();
    assert!(world.review_wayfarer_induction().is_err());
    journey_by_clinic_corridor(&mut world, SystemId::AVENOR);
    let review = world.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), InductionAction::Accept);
    world
        .confirm_wayfarer_induction(&review, |_| Ok(()))
        .unwrap();
    world
}

fn c08_commissioned_renas_visit() -> World {
    let mut world = c08_commissioned_avenor_visit();
    journey_by_clinic_corridor(&mut world, SystemId::RENAS);
    world
}

#[test]
fn c08_induction_original_renas_sample_reaches_navidor_once_through_physical_ports() {
    use crate::flight::InductionAction;
    let mut world = c08_commissioned_renas_visit();
    let (records, active) = world.original_service_occupancy();
    let pickup = world.review_wayfarer_induction().unwrap();
    assert_eq!(pickup.action(), InductionAction::Collect);
    let before = world.save_bytes().unwrap();
    let held = world.service_snapshot().unwrap().used_tonnes;
    let cash = world.credits_tenths();
    assert!(
        world
            .confirm_wayfarer_induction(&pickup, |_| Err::<(), _>("writer".into()))
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    let saved = world
        .confirm_wayfarer_induction(&pickup, |b| Ok(b.to_vec()))
        .unwrap();
    assert_eq!(world.credits_tenths(), cash);
    let mut world = World::from_save_bytes(&saved).unwrap();
    assert_eq!(
        world.original_service_occupancy(),
        (records + 1, active + 1)
    );
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, held + 1);
    assert!(world.review_wayfarer_induction().is_err());
    assert!(world.oldest_clinic_sample().is_none());
    assert!(!world.clinic_family_completed());
    journey_by_clinic_corridor(&mut world, SystemId::NAVIDOR);
    let receive = world.review_wayfarer_induction().unwrap();
    assert_eq!(receive.action(), InductionAction::Receive);
    let before = world.save_bytes().unwrap();
    assert!(
        world
            .confirm_wayfarer_induction(&receive, |_| Err::<(), _>("writer".into()))
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    let cash = world.credits_tenths();
    let saved = world
        .confirm_wayfarer_induction(&receive, |b| Ok(b.to_vec()))
        .unwrap();
    assert_eq!(world.credits_tenths(), cash);
    let world = World::from_save_bytes(&saved).unwrap();
    assert_eq!(world.original_service_occupancy(), (records + 1, active));
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, held);
    assert!(!world.clinic_family_completed());
    assert_eq!(
        world.wayfarer_clinic_state(),
        Some("Navidor received the original sealed sample. Report to Enmadan.")
    );
    assert!(world.review_wayfarer_induction().is_err());
}

#[test]
fn c08_clinic_and_w01_retain_independent_stock_and_account_custody_until_carrier_loss() {
    let mut world = c08_commissioned_renas_visit();
    let pickup = world.review_wayfarer_induction().unwrap();
    world
        .confirm_wayfarer_induction(&pickup, |_| Ok(()))
        .unwrap();
    let base = world.service_snapshot().unwrap().used_tonnes - 1;
    let path = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .fewest_jumps(
            SystemId::RENAS,
            SystemId::CEDAMAR,
            world.jump_reach_ly().unwrap(),
            world.jump_reach_ly().unwrap(),
        )
        .unwrap();
    for system in path.into_iter().skip(1) {
        journey_by_clinic_corridor(&mut world, system);
    }
    let w01 = world.review_clinic_desk().unwrap();
    world.prepare_clinic(w01).unwrap().commit();
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, base + 2);
    let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(world.oldest_clinic_sample().is_some());
    assert!(world.wayfarer_clinic_ticks_remaining().unwrap() > 0);
    let cash = world.credits_tenths();
    solar_approach(&mut world);
    for _ in 0..3000 {
        if world.combat_snapshot().unwrap().player.destroyed {
            break;
        }
        let speed = if ratio(&world) > 1.95 { 34.3 } else { 0.0 };
        cruise(&mut world, speed);
    }
    assert!(world.combat_snapshot().unwrap().player.destroyed);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.service_snapshot().unwrap().used_tonnes, base);
    assert_eq!(cold.credits_tenths(), cash);
    assert!(cold.oldest_clinic_sample().is_none());
    assert!(!cold.clinic_family_completed());
    assert_eq!(
        cold.wayfarer_clinic_state(),
        Some("The original clinic sample was lost with its carrier.")
    );
}

#[test]
fn c08_clinic_cooling_remains_fixed_over_pause_continue_and_expires_on_the_last_flight_tick() {
    let mut world = c08_commissioned_renas_visit();
    let pickup = world.review_wayfarer_induction().unwrap();
    world
        .confirm_wayfarer_induction(&pickup, |_| Ok(()))
        .unwrap();
    let full = 1800 * 60;
    assert_eq!(world.wayfarer_clinic_ticks_remaining(), Some(full));
    world.step(FlightInput::default()).unwrap();
    world.request_pause(true, world.snapshot().tick).unwrap();
    assert!(world.step(FlightInput::default()).is_err());
    let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.wayfarer_clinic_ticks_remaining(), Some(full));
    world.request_pause(false, world.snapshot().tick).unwrap();
    launch(&mut world);
    stop(&mut world);
    let remaining = world.wayfarer_clinic_ticks_remaining().unwrap();
    assert!(remaining > 1 && remaining < full);
    for _ in 1..remaining {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.wayfarer_clinic_ticks_remaining(), Some(1));
    world.step(FlightInput::default()).unwrap();
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_clinic_ticks_remaining(), Some(0));
    assert_eq!(
        cold.wayfarer_clinic_state(),
        Some("The cooling allowance expired. Navidor refuses the spoiled sample.")
    );
    assert!(!cold.clinic_family_completed());
}

#[test]
fn c08_sample_respects_the_three_occupied_original_service_slots() {
    let mut world = c08_commissioned_avenor_visit();
    let tick = world.snapshot().tick;
    let review = world
        .review_navigation_trade(crate::NavigationTradeAction::Accept, tick)
        .unwrap();
    world
        .prepare_navigation_trade(review, tick)
        .unwrap()
        .commit();
    let review = world
        .review_flight_reception(crate::FlightReceptionAction::Accept, tick)
        .unwrap();
    world
        .prepare_flight_reception(review, tick)
        .unwrap()
        .commit();
    crate::flight::practice::tests::consent(&mut world);
    journey_by_clinic_corridor(&mut world, SystemId::RENAS);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.original_service_occupancy().1, 3);
    assert_eq!(
        cold.review_wayfarer_induction().unwrap_err(),
        "No available ordinary service slot"
    );
}

#[test]
fn c08_workshop_original_failed_cassette_is_serviced_and_returned_to_enmadan_at_renas() {
    use crate::flight::InductionAction;
    let mut world = c08_commissioned_renas_visit();
    let confirm = |w: &mut World, action| {
        let r = w.review_wayfarer_induction().unwrap();
        assert_eq!(r.action(), action);
        w.confirm_wayfarer_induction(&r, |_| Ok(())).unwrap();
    };
    journey_by_clinic_corridor(&mut world, SystemId::ENMADAN);
    assert!(world.review_wayfarer_induction().is_err());
    journey_by_clinic_corridor(&mut world, SystemId::RENAS);
    confirm(&mut world, InductionAction::Collect);
    journey_by_clinic_corridor(&mut world, SystemId::NAVIDOR);
    confirm(&mut world, InductionAction::Receive);
    journey_by_clinic_corridor(&mut world, SystemId::ENMADAN);
    let baseline = world.service_snapshot().unwrap().used_tonnes;
    confirm(&mut world, InductionAction::CollectCassette);
    let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, baseline + 1);
    assert_eq!(
        world.wayfarer_workshop_state(),
        Some("Enmadan owns this 1 t cassette. Diagnosis: FAILED, open relay.")
    );
    assert!(world.review_wayfarer_induction().is_err());
    journey_by_clinic_corridor(&mut world, SystemId::RENAS);
    let receipt = world.review_wayfarer_induction().unwrap();
    assert_eq!(receipt.action(), InductionAction::RepairAndReturn);
    let cash = world.credits_tenths();
    let before = world.save_bytes().unwrap();
    assert!(
        world
            .confirm_wayfarer_induction(&receipt, |_| Err::<(), _>("writer".into()))
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    confirm(&mut world, InductionAction::RepairAndReturn);
    let world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(
        world.wayfarer_workshop_state(),
        Some("Renas restored relay continuity. Enmadan's original unit was returned.")
    );
    assert_eq!(world.credits_tenths(), cash);
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, baseline);
    assert!(world.review_wayfarer_induction().is_err());
    assert!(!world.clinic_family_completed());
}

fn c08_earned_enlirin_key() -> World {
    use crate::flight::InductionAction::*;
    let mut world = c08_commissioned_renas_visit();
    for (system, action) in [
        (SystemId::RENAS, Collect),
        (SystemId::NAVIDOR, Receive),
        (SystemId::ENMADAN, CollectCassette),
        (SystemId::RENAS, RepairAndReturn),
    ] {
        if world.current_dock_context().unwrap().system() != system {
            journey_by_clinic_corridor(&mut world, system);
        }
        let review = world.review_wayfarer_induction().unwrap();
        assert_eq!(review.action(), action);
        world
            .confirm_wayfarer_induction(&review, |_| Ok(()))
            .unwrap();
    }
    journey_by_clinic_corridor(&mut world, SystemId::NAVIDOR);
    journey_by_clinic_corridor(&mut world, SystemId::ENLIRIN);
    let review = world.review_wayfarer_induction().unwrap();
    assert_eq!(
        world.wayfarer_induction_offer(),
        Some("Enlirin seed custodian: review the one-tonne vault key loan.")
    );
    assert_eq!(review.action(), BorrowVaultKey);
    let before = world.save_bytes().unwrap();
    let hold = world.service_snapshot().unwrap().used_tonnes;
    assert!(
        world
            .confirm_wayfarer_induction(&review, |_| Err::<(), _>("writer".into()))
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    world
        .confirm_wayfarer_induction(&review, |_| Ok(()))
        .unwrap();
    let world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, hold + 1);
    world
}
#[test]
fn c08_seed_custodian_loans_one_key_after_repair_and_keeps_it_open_at_lareria() {
    let mut world = c08_earned_enlirin_key();
    assert_ne!(
        world.review_wayfarer_induction().map(|r| r.action()),
        Ok(crate::InductionAction::BorrowVaultKey)
    );
    journey_by_clinic_corridor(&mut world, SystemId::NAVIDOR);
    journey_by_clinic_corridor(&mut world, SystemId::LARERIA);
    let world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(
        world.wayfarer_vault_key_state(),
        Some("Enlirin's original 1 t vault key is on loan for the Lareria ark reception.")
    );
    assert!(world.review_wayfarer_induction().is_err());
}

#[test]
fn c08_ark_registers_one_separate_crew_seed_stock_and_escrow_at_enlirin() {
    use crate::{ArkStock, InductionAction};
    let mut w = c08_earned_enlirin_key();
    let funds = w.credits_tenths();
    let hold = w.service_snapshot().unwrap().used_tonnes;
    let before = w.save_bytes().unwrap();
    let review = w.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), InductionAction::RegisterArk);
    assert!(
        w.confirm_wayfarer_induction(&review, |_| Err::<(), _>("refused".into()))
            .is_err()
    );
    assert_eq!(w.save_bytes().unwrap(), before);
    assert!(w.wayfarer_registered_ark().is_none());
    let bytes = w
        .confirm_wayfarer_induction(&review, |b| Ok(b.to_vec()))
        .unwrap();
    let cold = World::from_save_bytes(&bytes).unwrap();
    let manifest = cold.wayfarer_registered_ark().unwrap();
    assert_eq!(
        manifest
            .stock()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        46
    );
    assert_eq!(
        manifest
            .stock()
            .filter(|(_, unit)| matches!(unit, ArkStock::Crew(_)))
            .count(),
        6
    );
    assert_eq!(
        manifest
            .stock()
            .filter(|(_, unit)| matches!(unit, ArkStock::Seed(_)))
            .count(),
        40
    );
    assert_eq!(manifest.route.first(), Some(&SystemId::ENLIRIN));
    assert_eq!(manifest.route.last(), Some(&SystemId::LARERIA));
    for pair in manifest.route.windows(2) {
        let d = crate::navigation::OriginalNavigation::bundled()
            .unwrap()
            .distance_ly(pair[0], pair[1])
            .unwrap();
        assert!(d > 0.0 && d <= cold.jump_reach_ly().unwrap().min(9.0));
    }
    assert_eq!(manifest.custodian_escrow_tenths, 10_000);
    assert_eq!(manifest.fuel_tenths_ly, 130);
    assert_eq!(cold.credits_tenths(), funds);
    assert_eq!(cold.service_snapshot().unwrap().used_tonnes, hold);
    assert!(cold.review_wayfarer_induction().is_err());
    assert_eq!(w.wayfarer_registered_ark(), Some(manifest));
    assert!(w.manager_entry("C08").objective.contains("Resaria"));
}

#[test]
fn c08_ark_enters_enlirin_station_frame_only_after_physical_launch_then_survives_continue() {
    let mut world = c08_earned_enlirin_key();
    let review = world.review_wayfarer_induction().unwrap();
    world
        .confirm_wayfarer_induction(&review, |_| Ok(()))
        .unwrap();
    assert!(world.wayfarer_ark_pose().is_none());
    world.request_launch(world.snapshot().tick).unwrap();
    assert!(world.wayfarer_ark_pose().is_none());
    for _ in 0..5 {
        world.step(FlightInput::default()).unwrap();
        assert!(world.wayfarer_ark_pose().is_none());
    }
    world.request_pause(true, world.snapshot().tick).unwrap();
    assert!(world.step(FlightInput::default()).is_err());
    world.request_pause(false, world.snapshot().tick).unwrap();
    for _ in 0..2 {
        world.step(FlightInput::default()).unwrap();
    }
    let pose = world.wayfarer_ark_pose().unwrap();
    assert_eq!(pose.position, Vec3::new(10000.0, 10000.0, 3000.0));
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_ark_pose(), Some(pose));
    assert_eq!(
        world.wayfarer_registered_ark(),
        cold.wayfarer_registered_ark()
    );
    let data = cold.station_data.as_ref().unwrap();
    assert!(cold.ark_blocks_motion(
        SystemId::ENLIRIN,
        cold.state.tick + 1,
        data,
        pose,
        pose,
        0.0
    ));
    assert!(!cold.ark_blocks_motion(
        SystemId::NAVIDOR,
        cold.state.tick + 1,
        data,
        pose,
        pose,
        0.0
    ));
}

#[test]
fn c08_original_ark_drive_charges_for_a_full_physical_window_and_preserves_its_fuel() {
    let mut world = c08_earned_enlirin_key();
    let review = world.review_wayfarer_induction().unwrap();
    world
        .confirm_wayfarer_induction(&review, |_| Ok(()))
        .unwrap();
    let issued = world.wayfarer_registered_ark().unwrap();
    let target = issued.route[1];
    world.request_launch(world.snapshot().tick).unwrap();
    for _ in 0..6 {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.wayfarer_ark_drive_charge(), Some((target, 0)));
    for _ in 0..300 {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.wayfarer_ark_drive_charge(), Some((target, 300)));
    world.request_pause(true, world.snapshot().tick).unwrap();
    assert!(world.step(FlightInput::default()).is_err());
    world.request_pause(false, world.snapshot().tick).unwrap();
    let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_ark_drive_charge(), Some((target, 300)));
    for _ in 0..419 {
        cold.step(FlightInput::default()).unwrap();
    }
    assert_eq!(cold.wayfarer_ark_drive_charge(), Some((target, 719)));
    assert!(cold.wayfarer_ark_entrance().is_none());
    cold.step(FlightInput::default()).unwrap();
    assert_eq!(cold.wayfarer_ark_drive_charge(), Some((target, 720)));
    assert_eq!(cold.wayfarer_registered_ark(), Some(issued));
    let opening = cold.wayfarer_ark_entrance().unwrap();
    let (entrance, radius, destination) = opening;
    assert_eq!(destination, target);
    assert_eq!(entrance.position, Vec3::new(10000.0, 10000.0, 3500.0));
    assert_eq!(entrance.orientation.z, Vec3::new(0.0, 0.0, -1.0));
    assert!((radius - 86.4060029176214).abs() < 1e-11);
    let restored = World::from_save_bytes(&cold.save_bytes().unwrap()).unwrap();
    assert_eq!(restored.wayfarer_ark_entrance(), Some(opening));
    // Isolate the original 600 metre interruption boundary in the earned scene.
    // Moving the test pilot never changes the ark, its visit, or its stored drive clock.
    let ark = cold.wayfarer_ark_pose().unwrap().position;
    cold.state.position = [ark.x as f32 + 599.0, ark.y as f32, ark.z as f32];
    cold.advance_ark_drive();
    assert!(cold.wayfarer_ark_drive_charge().is_none());
    cold.state.position[0] = ark.x as f32 + 600.0;
    cold.advance_ark_drive();
    assert_eq!(cold.wayfarer_ark_drive_charge(), Some((target, 0)));
}

fn ark_to_resaria(mut w: World) -> (World, f64) {
    if w.wayfarer_registered_ark().is_none() {
        let review = w.review_wayfarer_induction().unwrap();
        w.confirm_wayfarer_induction(&review, |_| Ok(())).unwrap();
    }
    let registered = w.wayfarer_registered_ark().unwrap();
    let echo = fuel(&w);
    w.request_launch(w.snapshot().tick).unwrap();
    for _ in 0..726 {
        w.step(FlightInput::default()).unwrap();
    }
    let (opening, _, target) = w.wayfarer_ark_entrance().unwrap();
    let origin = w.wayfarer_ark_pose().unwrap();
    for _ in 0..75 {
        w.step(FlightInput::default()).unwrap();
    }
    let moving = w.wayfarer_ark_pose().unwrap();
    assert!(origin.position.z < moving.position.z && moving.position.z < opening.position.z);
    assert_eq!(w.wayfarer_ark_fuel_ly(), Some(13.0));
    let mut cold = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_ark_pose(), Some(moving));
    for _ in 0..90 {
        if cold.wayfarer_ark_pose().is_none() {
            break;
        }
        cold.step(FlightInput::default()).unwrap();
    }
    assert!(cold.wayfarer_ark_pose().is_none());
    assert_eq!(
        cold.snapshot().navigation.unwrap().system,
        SystemId::ENLIRIN
    );
    let distance = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .distance_ly(SystemId::ENLIRIN, target)
        .unwrap();
    assert_eq!(cold.wayfarer_ark_fuel_ly(), Some(13.0 - distance));
    assert_eq!(fuel(&cold), echo);
    let mut retained = World::from_save_bytes(&cold.save_bytes().unwrap()).unwrap();
    assert!(retained.wayfarer_ark_pose().is_none());
    assert_eq!(
        retained
            .wayfarer_registered_ark()
            .unwrap()
            .stock()
            .collect::<Vec<_>>(),
        registered.stock().collect::<Vec<_>>()
    );
    assert_eq!(retained.wayfarer_ark_fuel_ly(), cold.wayfarer_ark_fuel_ly());
    assert_eq!(target, SystemId::RESARIA);
    assert!(crate::navigation::CHART_DESTINATIONS.contains(&target));
    crate::flight::missiles::tests::dock(&mut retained);
    let needed = (10.0 * distance).ceil() as u16;
    if fuel(&retained) < needed {
        scoop_for_jump(&mut retained, needed);
    } else {
        launch(&mut retained);
    }
    retained
        .request_jump(target, retained.snapshot().tick)
        .unwrap();
    let ticks = retained
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    for _ in 0..ticks {
        retained.step(FlightInput::default()).unwrap();
    }
    assert_eq!(retained.snapshot().navigation.unwrap().system, target);
    // The escort occupies the original exit. Admission waits for physical clearance.
    assert!(retained.wayfarer_ark_pose().is_none());
    for _ in 0..800 {
        cruise(&mut retained, 30.0);
        if retained.wayfarer_ark_pose().is_some() {
            break;
        }
    }
    let arrived = retained.wayfarer_ark_pose().unwrap();
    assert_eq!(arrived.position, Vec3::new(0.0, 0.0, 16000.0));
    let resumed = World::from_save_bytes(&retained.save_bytes().unwrap()).unwrap();
    assert_eq!(resumed.wayfarer_ark_pose(), Some(arrived));
    assert_eq!(resumed.wayfarer_ark_fuel_ly(), Some(13.0 - distance));
    (resumed, distance)
}

#[test]
fn c08_same_physical_ark_accelerates_and_crosses_its_own_disk_before_fuel_debit() {
    let (resumed, distance) = ark_to_resaria(c08_earned_enlirin_key());
    receive_at_lareria(resumed, distance);
}
fn receive_at_lareria(mut resumed: World, distance: f64) -> World {
    let registered = resumed.wayfarer_registered_ark().unwrap();
    let pilot = resumed.snapshot().position;
    aim_3d(
        &mut resumed,
        Vec3::new(2000.0, f64::from(pilot[1]), f64::from(pilot[2])),
    );
    for _ in 0..600 {
        cruise(&mut resumed, 30.0);
    }
    stop(&mut resumed);
    for _ in 0..12000 {
        if resumed.wayfarer_ark_berth().is_some() {
            break;
        }
        resumed.step(FlightInput::default()).unwrap();
    }
    assert_eq!(resumed.wayfarer_ark_berth(), Some(SystemId::RESARIA));
    assert_eq!(resumed.snapshot().mode, FlightMode::Flight);
    let berthed = World::from_save_bytes(&resumed.save_bytes().unwrap()).unwrap();
    assert_eq!(berthed.wayfarer_ark_berth(), Some(SystemId::RESARIA));
    let mut berthed = berthed;
    assert!(berthed.wayfarer_ark_fuel_purchase().is_none());
    let player_credits = berthed.credits_tenths();
    let player_fuel = fuel(&berthed);
    berthed.step(FlightInput::default()).unwrap();
    let bill = berthed.wayfarer_ark_fuel_purchase().unwrap();
    assert_eq!(bill.station, SystemId::RESARIA);
    assert_eq!(
        (
            bill.billed_tenths,
            bill.cost_decicredits,
            bill.escrow_after,
            bill.stock_after
        ),
        (33, 66, 9934, 967)
    );
    assert_eq!(bill.reservoir_after_ly, 13.0 - distance + 3.3);
    assert_eq!(
        berthed.wayfarer_ark_fuel_ly(),
        Some(bill.reservoir_after_ly)
    );
    assert_eq!(
        berthed
            .wayfarer_registered_ark()
            .unwrap()
            .custodian_escrow_tenths,
        9934
    );
    let mut paid = World::from_save_bytes(&berthed.save_bytes().unwrap()).unwrap();
    paid.step(FlightInput::default()).unwrap();
    assert_eq!(paid.wayfarer_ark_fuel_purchase(), Some(bill));
    assert_eq!(paid.wayfarer_ark_berth(), None);
    let exit = paid.wayfarer_ark_pose().unwrap();
    assert_eq!(exit.position, Vec3::new(0.0, 0.0, 500.0));
    let cold = World::from_save_bytes(&paid.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_ark_pose(), Some(exit));
    for _ in 0..600 {
        paid.step(FlightInput::default()).unwrap();
    }
    let clear = paid.wayfarer_ark_pose().unwrap();
    assert!((1150.0..1152.4).contains(&clear.position.z), "{clear:?}");
    let restored = World::from_save_bytes(&paid.save_bytes().unwrap()).unwrap();
    assert_eq!(restored.wayfarer_ark_pose(), Some(clear));
    let mut onward = restored;
    for _ in 0..900 {
        if onward.wayfarer_ark_pose().is_none() {
            break;
        }
        onward.step(FlightInput::default()).unwrap();
    }
    assert!(onward.wayfarer_ark_pose().is_none());
    let distance = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .distance_ly(SystemId::RESARIA, SystemId::LARERIA)
        .unwrap();
    assert_eq!(
        onward.wayfarer_ark_fuel_ly(),
        Some(bill.reservoir_after_ly - distance)
    );
    let mut onward = World::from_save_bytes(&onward.save_bytes().unwrap()).unwrap();
    // The escort moved laterally to clear the original exit. Regain the port axis before approach.
    crate::flight::missiles::tests::fly_axis(&mut onward, 0, 0.0, 2.0);
    crate::flight::missiles::tests::dock(&mut onward);
    let minimum = (10.0 * distance).ceil() as u16;
    if fuel(&onward) < minimum {
        scoop_for_jump(&mut onward, minimum);
    } else {
        launch(&mut onward);
    }
    onward
        .request_jump(SystemId::LARERIA, onward.snapshot().tick)
        .unwrap();
    let ticks = onward
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    for _ in 0..ticks {
        onward.step(FlightInput::default()).unwrap();
    }
    assert_eq!(
        onward.snapshot().navigation.unwrap().system,
        SystemId::LARERIA
    );
    assert!(onward.wayfarer_ark_pose().is_none());
    for _ in 0..800 {
        cruise(&mut onward, 30.0);
        if onward.wayfarer_ark_pose().is_some() {
            break;
        }
    }
    assert_eq!(
        onward.wayfarer_ark_pose().unwrap().position,
        Vec3::new(0., 0., 16000.)
    );
    let pilot = onward.snapshot().position;
    aim_3d(
        &mut onward,
        Vec3::new(2000., f64::from(pilot[1]), f64::from(pilot[2])),
    );
    for _ in 0..600 {
        cruise(&mut onward, 30.);
    }
    stop(&mut onward);
    for _ in 0..12000 {
        if onward.wayfarer_ark_berth().is_some() {
            break;
        }
        onward.step(FlightInput::default()).unwrap();
    }
    assert_eq!(onward.wayfarer_ark_berth(), Some(SystemId::LARERIA));
    let cold = World::from_save_bytes(&onward.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_ark_berth(), Some(SystemId::LARERIA));
    assert_eq!(cold.wayfarer_ark_fuel_purchase(), Some(bill));
    let mut carrier = cold;
    assert!(carrier.review_wayfarer_induction().is_err());
    // The escort moved laterally to clear the original exit. Regain the port axis before approach.
    crate::flight::missiles::tests::fly_axis(&mut carrier, 0, 0.0, 2.0);
    crate::flight::missiles::tests::dock(&mut carrier);
    let review = carrier.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), crate::InductionAction::ReceiveArk);
    let before = carrier.save_bytes().unwrap();
    // Optional native handoff. Export only this earned state into a new file.
    if let Some(path) = std::env::var_os("MERIDIAN_C08_LARERIA_EXPORT") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        file.write_all(&before).unwrap();
        file.sync_all().unwrap();
    }
    assert!(
        carrier
            .confirm_wayfarer_induction(&review, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(carrier.save_bytes().unwrap(), before);
    let credits = carrier.credits_tenths();
    let hold = carrier.service_snapshot().unwrap().used_tonnes;
    let saved = carrier
        .confirm_wayfarer_induction(&review, |bytes| Ok(bytes.to_vec()))
        .unwrap();
    let received = World::from_save_bytes(&saved).unwrap();
    assert_eq!(received.credits_tenths(), credits);
    assert_eq!(received.service_snapshot().unwrap().used_tonnes + 1, hold);
    assert_eq!(received.wayfarer_ark_returned_escrow_tenths(), Some(9934));
    let archive = received.wayfarer_registered_ark().unwrap();
    assert_eq!(archive.custodian_escrow_tenths, 0);
    assert_eq!(
        archive.stock().collect::<Vec<_>>(),
        registered.stock().collect::<Vec<_>>()
    );
    assert!(received.review_wayfarer_induction().is_err());
    assert_eq!(
        (paid.credits_tenths(), fuel(&paid)),
        (player_credits, player_fuel)
    );
    received
}

pub(in crate::flight) fn approach_cevilis_waypoint(world: &mut World, target: Vec3) {
    aim_3d(world, target);
    let mut fine = false;
    for _ in 0..18_000 {
        let p = world.snapshot().position.map(f64::from);
        let d = Vec3::new(target.x - p[0], target.y - p[1], target.z - p[2]);
        let distance = d.dot(d).sqrt();
        if distance < 1.5 {
            stop(world);
            return;
        }
        if distance < 250. && !fine {
            aim_3d(world, target);
            fine = true;
        }
        cruise(world, (distance * 0.6).sqrt().clamp(0.3, 33.) as f32);
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    panic!(
        "missed Cevilis waypoint {target:?} at {:?}",
        world.snapshot().position
    );
}

#[test]
#[ignore = "requires a real waypoint exported by the C08 ark journey"]
fn c08_cevilis_admits_distinct_original_empty_tender_two_person_launch_and_recorder() {
    use crate::InductionAction;
    let bytes =
        std::fs::read(std::env::var_os("MERIDIAN_C08_LARERIA_CHECKPOINT").unwrap()).unwrap();
    let mut w = World::from_save_bytes(&bytes).unwrap();
    assert!(w.wayfarer_cevilis_actors().is_none());
    let reviewed = w.review_wayfarer_induction().unwrap();
    assert_eq!(reviewed.action(), InductionAction::ReceiveArk);
    w.confirm_wayfarer_induction(&reviewed, |_| Ok(())).unwrap();
    collect_cevilis_recorder(w);
}
fn collect_cevilis_recorder(mut w: World) -> World {
    use crate::{CevilisRole, InductionAction};
    w.request_refuel(w.snapshot().tick).unwrap();
    launch(&mut w);
    w.request_jump(SystemId::CEVILIS, w.snapshot().tick)
        .unwrap();
    let ticks = w
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    for _ in 0..ticks {
        w.step(FlightInput::default()).unwrap();
    }
    assert!(w.wayfarer_cevilis_actors().is_none());
    let first = w.original_service_occupancy();
    for _ in 0..6 {
        w.step(FlightInput::default()).unwrap();
    }
    let actors = w.wayfarer_cevilis_actors().unwrap();
    assert_eq!(
        actors.map(|a| (a.role, a.crew)),
        [
            (CevilisRole::Tender, 0),
            (CevilisRole::Launch, 2),
            (CevilisRole::Recorder, 0)
        ]
    );
    assert_eq!(actors[1].pose.position.x - actors[0].pose.position.x, 300.);
    assert_eq!(actors[2].pose.position.z - actors[0].pose.position.z, 100.);
    let cold = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_cevilis_actors().unwrap(), actors);
    assert_eq!(cold.original_service_occupancy(), first);
    let original: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../meridian-mission-content/packs/l337-induction-crew-log/models/burro.json"
    ))
    .unwrap();
    let archive: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../../assets/fleet/sh029/native-export.json"
    ))
    .unwrap();
    assert_eq!(original, archive["nativeDesign"]);

    // Point at the marked object, then offset that line by the fitted scoop mouth.
    let mut pilot = cold;
    // Clear the stellar approach before turning across the system to the work area.
    crate::flight::missiles::tests::fly_axis(&mut pilot, 2, 30_000., 20.);
    let recorder = actors[2].pose.position;
    aim_3d(&mut pilot, recorder);
    let pose = crate::station::flight_pose(pilot.snapshot().position, pilot.snapshot().orientation)
        .unwrap();
    let mouth = pose.orientation.apply(Vec3::new(0., -45., 55.));
    let destination = Vec3::new(
        recorder.x - mouth.x,
        recorder.y - mouth.y,
        recorder.z - mouth.z,
    );
    aim_3d(&mut pilot, destination);
    let hold = pilot.service_snapshot().unwrap().used_tonnes;
    let credits = pilot.credits_tenths();
    let mut nearest = f64::INFINITY;
    for _ in 0..16000 {
        let p = pilot.snapshot().position.map(f64::from);
        let d = Vec3::new(
            destination.x - p[0],
            destination.y - p[1],
            destination.z - p[2],
        );
        let remaining = d.dot(d).sqrt();
        nearest = nearest.min(remaining);
        let desired = if remaining < 6. {
            0.
        } else {
            (remaining * 0.6).sqrt().clamp(0.45, 33.) as f32
        };
        cruise(&mut pilot, desired);
        assert_eq!(pilot.snapshot().motion_refusal, None);
        if pilot.c08.pending_recorder.is_some() {
            break;
        }
    }
    assert!(
        pilot.c08.pending_recorder.is_some(),
        "nearest approach {nearest}m"
    );
    let before = pilot.save_bytes().unwrap();
    assert!(
        pilot
            .publish_wayfarer_recorder(|_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(pilot.save_bytes().unwrap(), before);
    assert!(pilot.wayfarer_cevilis_actors().unwrap()[2].present);
    let published = pilot
        .publish_wayfarer_recorder(|b| Ok(b.to_vec()))
        .unwrap()
        .unwrap();
    let mut restored = World::from_save_bytes(&published).unwrap();
    assert_eq!(restored.service_snapshot().unwrap().used_tonnes, hold + 1);
    assert_eq!(restored.credits_tenths(), credits);
    let remaining = restored.wayfarer_cevilis_actors().unwrap();
    assert!(!remaining[2].present);
    assert!(remaining[0].present && remaining[1].present);
    assert_eq!(remaining[1].crew, 2);
    let mut lost = World::from_save_bytes(&published).unwrap();
    destroy_escort(&mut lost, true);
    assert!(!lost.wayfarer_cevilis_actors().unwrap()[1].present);
    assert_eq!(lost.wayfarer_cevilis_actors().unwrap()[1].crew, 0);
    assert!(lost.wayfarer_cevilis_rescue().is_none());
    assert_eq!(lost.service_snapshot().unwrap().used_tonnes, hold + 1);
    assert_eq!(lost.publish_wayfarer_recorder(|_| Ok(())).unwrap(), None);
    assert_eq!(
        restored.publish_wayfarer_recorder(|_| Ok(())).unwrap(),
        None
    );
    let route_before = restored.wayfarer_cevilis_rescue().unwrap();
    assert_eq!(route_before.authorised_route, None);
    assert_eq!(route_before.fuel_tenths_ly, 130);
    assert_eq!(route_before.custodian_escrow_tenths, 10_000);
    assert_eq!(route_before.crew, [0, 1]);
    assert!(restored.review_wayfarer_induction().is_err());
    approach_cevilis_waypoint(&mut restored, Vec3::new(60_000., 20_000., 30_000.));
    approach_cevilis_waypoint(&mut restored, Vec3::new(0., 0., 20_000.));
    align_and_dock(&mut restored);
    let review = restored.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), InductionAction::EscortCrew);
    let before = restored.save_bytes().unwrap();
    assert!(
        restored
            .confirm_wayfarer_induction(&review, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(restored.save_bytes().unwrap(), before);
    let bytes = restored
        .confirm_wayfarer_induction(&review, |b| Ok(b.to_vec()))
        .unwrap();
    let accepted = World::from_save_bytes(&bytes).unwrap();
    let escort = accepted.wayfarer_cevilis_rescue().unwrap();
    let legs = escort.authorised_route.as_ref().unwrap();
    assert_eq!(
        legs,
        &[SystemId::CEVILIS, SystemId::VERASEL, SystemId::ENMADAN]
    );
    assert!(
        legs.iter()
            .all(|s| crate::navigation::CHART_DESTINATIONS.contains(s))
    );
    assert_eq!(escort.crew, route_before.crew);
    assert_eq!(escort.registration_tick, route_before.registration_tick);
    assert_eq!(escort.fuel_tenths_ly, 130);
    assert_eq!(escort.custodian_escrow_tenths, 10_000);
    assert_eq!(accepted.credits_tenths(), credits);
    assert_eq!(accepted.service_snapshot().unwrap().used_tonnes, hold + 1);
    assert!(accepted.review_wayfarer_induction().is_err());
    if let Some(path) = std::env::var_os("MERIDIAN_C08_CEVILIS_EXPORT") {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        f.write_all(&bytes).unwrap();
        f.sync_all().unwrap();
    }
    accepted
}

#[test]
#[ignore = "requires earned Cevilis escort consent from the physical recorder run"]
fn c08_original_rescue_launch_leaves_the_tender_and_enters_its_quoted_verasel_exit() {
    let bytes =
        std::fs::read(std::env::var_os("MERIDIAN_C08_CEVILIS_CHECKPOINT").unwrap()).unwrap();
    receive_at_enmadan(World::from_save_bytes(&bytes).unwrap());
}
fn receive_at_enmadan(mut pilot: World) -> World {
    assert!(pilot.manager_entry("C08").objective.contains("Verasel"));
    assert_eq!(
        pilot
            .wayfarer_cevilis_rescue()
            .unwrap()
            .authorised_route
            .as_deref(),
        Some([SystemId::CEVILIS, SystemId::VERASEL, SystemId::ENMADAN].as_slice())
    );
    launch(&mut pilot);
    let original = pilot.wayfarer_cevilis_actors().unwrap();
    let fuel_before = pilot.wayfarer_rescue_fuel_ly().unwrap();
    assert_eq!(fuel_before, 13.);
    let wallet = pilot.credits_tenths();
    for _ in 0..1900 {
        if pilot.wayfarer_rescue_entrance().is_some() {
            break;
        }
        pilot.step(FlightInput::default()).unwrap();
    }
    let (entrance, radius, to) = pilot.wayfarer_rescue_entrance().unwrap();
    assert_eq!(to, SystemId::VERASEL);
    assert!(radius > 40. && radius < 41.);
    let launch_at_open = pilot.wayfarer_cevilis_actors().unwrap();
    assert_eq!(launch_at_open[0], original[0]);
    assert_eq!(launch_at_open[1].crew, 2);
    assert!(launch_at_open[1].pose.position.z - original[1].pose.position.z >= 1150.);
    assert_eq!(pilot.wayfarer_rescue_fuel_ly(), Some(fuel_before));
    let mut pilot = World::from_save_bytes(&pilot.save_bytes().unwrap()).unwrap();
    assert_eq!(pilot.wayfarer_rescue_entrance().unwrap().0, entrance);
    let escort_fuel = fuel(&pilot);
    for _ in 0..400 {
        if pilot.wayfarer_rescue_departure().is_some() {
            break;
        }
        pilot.step(FlightInput::default()).unwrap();
    }
    assert!(pilot.wayfarer_rescue_departure().is_some());
    let source = pilot.wayfarer_cevilis_actors().unwrap();
    assert!(source[0].present && !source[1].present && !source[2].present);
    let dist = pilot
        .navigation_catalogue
        .as_ref()
        .unwrap()
        .distance_ly(SystemId::CEVILIS, SystemId::VERASEL)
        .unwrap();
    assert_eq!(pilot.wayfarer_rescue_fuel_ly(), Some(13. - dist));
    assert_eq!(fuel(&pilot), escort_fuel);
    assert_eq!(pilot.credits_tenths(), wallet);
    let mut pilot = World::from_save_bytes(&pilot.save_bytes().unwrap()).unwrap();
    if fuel(&pilot) < (dist * 10.).ceil() as u16 {
        crate::flight::missiles::tests::dock(&mut pilot);
        scoop_for_jump(&mut pilot, (dist * 10.).ceil() as u16);
    }
    pilot
        .request_jump(SystemId::VERASEL, pilot.snapshot().tick)
        .unwrap();
    while pilot.snapshot().navigation.unwrap().travel.is_some() {
        pilot.step(FlightInput::default()).unwrap();
    }
    assert_eq!(pilot.wayfarer_rescue_arrival(), None);
    let x = pilot.snapshot().position[0];
    crate::flight::missiles::tests::fly_axis(&mut pilot, 0, f64::from(x) + 320., 4.);
    assert_eq!(pilot.wayfarer_rescue_arrival(), Some(SystemId::VERASEL));
    let current = pilot.wayfarer_cevilis_actors().unwrap();
    assert!(!current[0].present && current[1].present && !current[2].present);
    assert_eq!(current[1].crew, 2);
    assert_eq!(current[1].owner, original[1].owner);
    let mut restored = World::from_save_bytes(&pilot.save_bytes().unwrap()).unwrap();
    assert_eq!(restored.wayfarer_rescue_arrival(), Some(SystemId::VERASEL));
    assert_eq!(restored.wayfarer_cevilis_actors().unwrap(), current);
    for _ in 0..9000 {
        if restored.wayfarer_rescue_fuel_purchase().is_some() {
            break;
        }
        restored.step(FlightInput::default()).unwrap();
    }
    assert_eq!(restored.wayfarer_rescue_berth(), Some(SystemId::VERASEL));
    let bill = restored.wayfarer_rescue_fuel_purchase().unwrap();
    assert_eq!(
        (bill.station, bill.billed_tenths, bill.cost_decicredits),
        (SystemId::VERASEL, 11, 22)
    );
    assert_eq!(bill.stock_after, 989);
    assert_eq!(bill.escrow_after, 9978);
    assert_eq!(restored.wayfarer_rescue_fuel_ly(), Some(13. - dist + 1.1));
    assert_eq!(restored.credits_tenths(), wallet);
    let cold = World::from_save_bytes(&restored.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_rescue_fuel_purchase(), Some(bill));
    assert_eq!(cold.wayfarer_rescue_berth(), Some(SystemId::VERASEL));
    let mut paid = cold;
    paid.step(FlightInput::default()).unwrap();
    assert_eq!(paid.wayfarer_rescue_berth(), None);
    assert_eq!(
        paid.wayfarer_cevilis_actors().unwrap()[1].pose.position,
        Vec3::new(0., 0., 500.)
    );
    let mut paid = World::from_save_bytes(&paid.save_bytes().unwrap()).unwrap();
    for _ in 0..1800 {
        if paid.wayfarer_rescue_entrance().is_some() {
            break;
        }
        paid.step(FlightInput::default()).unwrap();
    }
    assert_eq!(
        paid.wayfarer_rescue_entrance().unwrap().2,
        SystemId::ENMADAN
    );
    for _ in 0..400 {
        if !paid.wayfarer_cevilis_actors().unwrap()[1].present {
            break;
        }
        paid.step(FlightInput::default()).unwrap();
    }
    assert!(!paid.wayfarer_cevilis_actors().unwrap()[1].present);
    let distance = paid
        .navigation_catalogue
        .as_ref()
        .unwrap()
        .distance_ly(SystemId::VERASEL, SystemId::ENMADAN)
        .unwrap();
    assert_eq!(
        paid.wayfarer_rescue_fuel_ly(),
        Some(bill.reservoir_after_ly - distance)
    );
    let mut paid = World::from_save_bytes(&paid.save_bytes().unwrap()).unwrap();
    crate::flight::missiles::tests::fly_axis(&mut paid, 0, 0., 2.);
    crate::flight::missiles::tests::dock(&mut paid);
    let needed = (distance * 10.).ceil() as u16;
    if fuel(&paid) < needed {
        scoop_for_jump(&mut paid, needed)
    } else {
        launch(&mut paid)
    }
    paid.request_jump(SystemId::ENMADAN, paid.snapshot().tick)
        .unwrap();
    while paid.snapshot().navigation.unwrap().travel.is_some() {
        paid.step(FlightInput::default()).unwrap();
    }
    let x = paid.snapshot().position[0];
    crate::flight::missiles::tests::fly_axis(&mut paid, 0, f64::from(x) + 320., 4.);
    assert_eq!(paid.wayfarer_rescue_arrival(), Some(SystemId::ENMADAN));
    let delivered_launch = paid.wayfarer_cevilis_actors().unwrap()[1];
    assert!(delivered_launch.present);
    assert_eq!(delivered_launch.crew, 2);
    assert_eq!(delivered_launch.owner, original[1].owner);
    for _ in 0..12000 {
        if paid.wayfarer_rescue_berth().is_some() {
            break;
        }
        paid.step(FlightInput::default()).unwrap();
    }
    assert_eq!(paid.wayfarer_rescue_berth(), Some(SystemId::ENMADAN));
    let cold = World::from_save_bytes(&paid.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.wayfarer_rescue_berth(), Some(SystemId::ENMADAN));
    assert_eq!(cold.wayfarer_rescue_fuel_purchase(), Some(bill));
    let mut carrier = cold;
    assert!(carrier.review_wayfarer_induction().is_err());
    crate::flight::missiles::tests::fly_axis(&mut carrier, 0, 0., 2.);
    crate::flight::missiles::tests::dock(&mut carrier);
    let review = carrier.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), crate::InductionAction::ReceiveCrew);
    let before = carrier.save_bytes().unwrap();
    if let Some(path) = std::env::var_os("MERIDIAN_C08_ENMADAN_EXPORT") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap();
        file.write_all(&before).unwrap();
        file.sync_all().unwrap();
    }
    assert!(
        carrier
            .confirm_wayfarer_induction(&review, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(carrier.save_bytes().unwrap(), before);
    let held = carrier.service_snapshot().unwrap().used_tonnes;
    let bytes = carrier
        .confirm_wayfarer_induction(&review, |bytes| Ok(bytes.to_vec()))
        .unwrap();
    let restored = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.credits_tenths(), wallet);
    assert_eq!(restored.service_snapshot().unwrap().used_tonnes + 1, held);
    assert_eq!(
        restored.wayfarer_rescue_returned_escrow_tenths(),
        Some(9978)
    );
    assert_eq!(
        restored
            .wayfarer_cevilis_rescue()
            .unwrap()
            .custodian_escrow_tenths,
        0
    );
    assert!(restored.review_wayfarer_induction().is_err());
    restored
}

#[test]
#[ignore = "requires the independently earned Enmadan survivor-receiving berth"]
fn c08_enron_crew_authorises_a_single_set_of_local_kits_after_original_receiving() {
    use crate::InductionAction;
    let bytes =
        std::fs::read(std::env::var_os("MERIDIAN_C08_ENMADAN_CHECKPOINT").unwrap()).unwrap();
    let mut pilot = World::from_save_bytes(&bytes).unwrap();
    let receive = pilot.review_wayfarer_induction().unwrap();
    assert_eq!(receive.action(), InductionAction::ReceiveCrew);
    pilot
        .confirm_wayfarer_induction(&receive, |_| Ok(()))
        .unwrap();
    assert!(pilot.review_wayfarer_induction().is_err());
    certify_exchange(pilot);
}
fn certify_exchange(mut pilot: World) {
    let row = pilot
        .mission_manager()
        .into_iter()
        .find(|r| r.id == "C08")
        .unwrap();
    assert_eq!(row.state, crate::MissionState::Active);
    assert!(row.objective.contains("Enron"));
    use crate::InductionAction;
    journey_by_clinic_corridor(&mut pilot, SystemId::ENRON);
    let offer = pilot.review_wayfarer_induction().unwrap();
    assert_eq!(offer.action(), InductionAction::AuthoriseUtility);
    let before = pilot.save_bytes().unwrap();
    let wallet = pilot.credits_tenths();
    let used = pilot.service_snapshot().unwrap().used_tonnes;
    let occupancy = pilot.original_service_occupancy();
    assert!(
        pilot
            .confirm_wayfarer_induction(&offer, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(pilot.save_bytes().unwrap(), before);
    let saved = pilot
        .confirm_wayfarer_induction(&offer, |bytes| Ok(bytes.to_vec()))
        .unwrap();
    let restored = World::from_save_bytes(&saved).unwrap();
    assert_eq!(restored.credits_tenths(), wallet);
    assert_eq!(restored.service_snapshot().unwrap().used_tonnes, used);
    assert_eq!(
        restored.original_service_occupancy(),
        (occupancy.0 + 1, occupancy.1)
    );
    assert_eq!(
        restored.wayfarer_rescue_returned_escrow_tenths(),
        Some(9978)
    );
    assert!(restored.review_wayfarer_induction().is_err());

    finish_enron(restored);
}

fn finish_enron(mut restored: World) {
    use crate::flight::missiles::tests::fly_axis;
    launch(&mut restored);
    fly_axis(&mut restored, 2, 30_000., 20.);
    let modules = restored.enron_modules().unwrap();
    for (index, pose) in modules.into_iter().enumerate() {
        let p = pose.position;
        approach_cevilis_waypoint(&mut restored, Vec3::new(p.x, p.y, p.z + 103.));
        aim_3d(&mut restored, p);
        eprintln!("module {index} {:?}", restored.enron_guidance());
        if index == 0 {
            exchange_checkpoint("inlet", &restored);
        }
        restored.operate_enron_module().unwrap();
        restored.operate_enron_module().unwrap();
        restored
            .request_flight_view(crate::FlightView::Rear, restored.snapshot().tick)
            .unwrap();
        assert!(restored.operate_enron_module().is_err());
        restored
            .request_flight_view(crate::FlightView::Front, restored.snapshot().tick)
            .unwrap();
        assert!(restored.enron_sample().is_none());
        restored.operate_enron_module().unwrap();
        for _ in 0..4 {
            restored.step(FlightInput::default()).unwrap();
        }
        restored.operate_enron_module().unwrap();
        for _ in 0..600 {
            restored.step(FlightInput::default()).unwrap();
        }
        assert!(restored.enron_guidance().unwrap().contains("10.0/20"));
        let bytes = restored.save_bytes().unwrap();
        restored = World::from_save_bytes(&bytes).unwrap();
        for _ in 0..6 {
            restored.step(FlightInput::default()).unwrap();
        }
        assert!(restored.enron_guidance().unwrap().contains("ENTER REVIEW"));
        restored.operate_enron_module().unwrap();
        restored.operate_enron_module().unwrap();
        for _ in 0..599 {
            restored.step(FlightInput::default()).unwrap();
        }
        assert!(restored.enron_sample().is_some());
        assert!(restored.enron_guidance().unwrap().contains("19.9/20"));
        restored.step(FlightInput::default()).unwrap();
        assert!(restored.enron_sample().is_none());
        assert!(restored.operate_enron_module().is_err());
    }
    assert!(restored.enron_guidance().unwrap().contains("3/3"));
    approach_cevilis_waypoint(&mut restored, Vec3::new(60_000., 20_000., 30_000.));
    approach_cevilis_waypoint(&mut restored, Vec3::new(0., 0., 20_000.));
    align_and_dock(&mut restored);

    use crate::{CharterPolicy, ExchangeAction};
    confirm_case(&mut restored, ExchangeAction::Receive);
    for station in [SystemId::NAVIDOR, SystemId::AVENOR] {
        journey_by_clinic_corridor(&mut restored, station);
    }
    exchange_checkpoint("choice", &restored);
    let undecided = restored.review_wayfarer_induction().unwrap();
    assert!(
        restored
            .confirm_wayfarer_induction(&undecided, |_| Ok(()))
            .is_err()
    );
    let save = restored.save_bytes().unwrap();
    for policy in [CharterPolicy::Pool, CharterPolicy::Protect] {
        finish_charter(World::from_save_bytes(&save).unwrap(), policy);
    }
}

fn confirm_case(w: &mut World, action: crate::ExchangeAction) {
    let mut review = w.review_wayfarer_induction().unwrap();
    if let crate::ExchangeAction::Choose(Some(policy)) = action {
        review.choose_policy(policy);
    }
    assert_eq!(review.action(), crate::InductionAction::Exchange(action));
    let before = w.save_bytes().unwrap();
    assert!(
        w.confirm_wayfarer_induction(&review, |_| Err::<(), _>("full disk".into()))
            .is_err()
    );
    assert_eq!(w.save_bytes().unwrap(), before);
    let saved = w
        .confirm_wayfarer_induction(&review, |bytes| Ok(bytes.to_vec()))
        .unwrap();
    assert!(w.confirm_wayfarer_induction(&review, |_| Ok(())).is_err());
    *w = World::from_save_bytes(&saved).unwrap();
    eprintln!("C08 {action:?} cold verified");
}

fn finish_charter(mut w: World, policy: crate::CharterPolicy) {
    use crate::{CharterPolicy, ExchangeAction as Action, InductionAction, Operator};
    confirm_case(&mut w, Action::Choose(Some(policy)));
    for (station, op) in [
        (SystemId::RENAS, Operator::Clinic),
        (SystemId::ENMADAN, Operator::Workshop),
        (SystemId::ENLIRIN, Operator::Seed),
    ] {
        if station == SystemId::ENLIRIN {
            journey_by_clinic_corridor(&mut w, SystemId::NAVIDOR);
        }
        journey_by_clinic_corridor(&mut w, station);
        confirm_case(&mut w, Action::Sign(op, policy));
    }
    for station in [SystemId::NAVIDOR, SystemId::AVENOR] {
        journey_by_clinic_corridor(&mut w, station);
    }
    if fuel(&w) < 34 {
        w.request_refuel(w.snapshot().tick).unwrap();
    }
    let before = w.credits_tenths().unwrap();
    let quote = w
        .commodity_quote(crate::station_services::CommodityId::Food)
        .unwrap();
    let InductionAction::Exchange(
        action @ Action::Audit {
            window, stock, ask, ..
        },
    ) = w.review_wayfarer_induction().unwrap().action()
    else {
        panic!("expected audit")
    };
    assert_eq!(window, if policy == CharterPolicy::Pool { 3 } else { 6 });
    assert_eq!((stock, ask), (quote.stock, quote.ask_tenths));
    confirm_case(&mut w, action);
    assert_eq!(
        w.commodity_quote(crate::station_services::CommodityId::Food),
        Some(quote)
    );
    confirm_case(&mut w, Action::Certify(policy));
    assert_eq!(w.credits_tenths(), Some(before));
    assert_eq!(w.wayfarer_accreditation(), None);
    if policy == CharterPolicy::Pool {
        exchange_checkpoint("certified", &w);
    }
    confirm_case(&mut w, Action::Close(policy));
    assert_eq!(w.credits_tenths(), Some(before + 76_000));
    assert_eq!(w.wayfarer_accreditation(), Some(policy));
    eprintln!(
        "C08 {policy:?} credits {} -> {}",
        before,
        w.credits_tenths().unwrap()
    );
    w.request_station_service(crate::station_services::Command::BuyFood, w.snapshot().tick)
        .unwrap();
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert_eq!(w.wayfarer_accreditation(), Some(policy));
    let row = w
        .mission_manager()
        .into_iter()
        .find(|r| r.id == "C08")
        .unwrap();
    assert_eq!(row.state, crate::MissionState::Complete);
    assert!(row.objective.contains("7,600 CR"));
    assert_eq!(
        w.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .filter(|c| c.clue_id == "exchange-unbooked-window")
            .count(),
        1
    );
    assert!(w.review_wayfarer_induction().is_err());
}

pub(in crate::flight) fn align_and_dock(restored: &mut World) {
    aim_3d(restored, Vec3::new(0., 0., 0.));
    // The cross-system approach leaves a bank angle. Match the actual port's up vector.
    let station = restored.station_data.as_ref().unwrap();
    let up = station
        .station_pose()
        .entrance_frame(station.port())
        .unwrap()
        .up();
    for _ in 0..360 {
        let s = restored.snapshot();
        let local = crate::station::flight_pose(s.position, s.orientation)
            .unwrap()
            .orientation
            .inverse_coordinates(up);
        let bank = -local.x.atan2(local.y);
        if bank.abs() < 0.001 {
            break;
        }
        restored
            .step(FlightInput {
                roll: (bank
                    / f64::from(super::super::ROLL_RATE * super::super::FIXED_DELTA_SECONDS))
                .clamp(-1.0, 1.0) as f32,
                ..FlightInput::default()
            })
            .unwrap();
    }
    crate::flight::missiles::tests::dock(restored);
}
fn exchange_checkpoint(name: &str, w: &World) {
    if let Some(folder) = std::env::var_os("MERIDIAN_C08_EXCHANGE_EXPORT") {
        use std::io::Write;
        let path = std::path::PathBuf::from(folder).join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap();
        file.write_all(&w.save_bytes().unwrap()).unwrap();
    }
}

fn destroy_escort(w: &mut World, launch: bool) {
    let mut shots = 0;
    // Pitch back while braking so the incoming Saiga does not block the turn.
    if !launch {
        for _ in 0..145 {
            w.step(FlightInput {
                pitch: 1.,
                brake: true,
                ..FlightInput::default()
            })
            .unwrap();
        }
    }
    for _ in 0..800 {
        let target = if launch {
            w.wayfarer_cevilis_actors().unwrap()[1].pose
        } else {
            w.wayfarer_ark_pose().unwrap()
        };
        if launch {
            aim_3d(w, target.position);
        } else {
            let s = w.snapshot();
            let pose = crate::station::flight_pose(s.position, s.orientation).unwrap();
            let d = pose.orientation.inverse_coordinates(Vec3::new(
                0.,
                target.position.y - pose.position.y,
                target.position.z - pose.position.z,
            ));
            w.step(FlightInput {
                pitch: (d.y.atan2(d.z) as f32
                    / (super::super::PITCH_RATE * super::super::FIXED_DELTA_SECONDS))
                    .clamp(-1., 1.),
                ..FlightInput::default()
            })
            .unwrap();
            if d.y.abs() > 3. || d.z < 0. {
                continue;
            }
        }
        match w.request_fire_front_laser(w.snapshot().tick) {
            Ok(shot) if matches!(shot.contact, crate::PulseContact::Clear) => {}
            Ok(shot) => {
                assert!(
                    matches!(shot.contact,crate::PulseContact::InductionHull{launch:l,..} if l==launch),
                    "{shot:?} target {target:?}"
                );
                shots += 1;
                if shots == 1 || w.wayfarer_ark_destroyed() || w.wayfarer_launch_lost() {
                    *w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
                }
                if w.wayfarer_ark_destroyed() || w.wayfarer_launch_lost() {
                    w.check_induction_hit_integrity();
                    return;
                }
            }
            Err(
                crate::FireError::CoolingDown
                | crate::FireError::Overheated
                | crate::FireError::InsufficientEnergy,
            ) => {}
            other => panic!(
                "escort shot {shots} {other:?} at {:?} target {target:?}",
                w.snapshot().position
            ),
        }
        w.step(FlightInput::default()).unwrap();
    }
    panic!("escort survived {shots} shots");
}

#[test]
fn c08_lost_ark_requires_new_berth_and_one_separate_reserve() {
    let (mut w, _) = ark_to_resaria(c08_earned_enlirin_key());
    let original = w.wayfarer_registered_ark().unwrap();
    destroy_escort(&mut w, false);
    assert!(w.wayfarer_ark_pose().is_none());
    assert!(w.wayfarer_registered_ark().is_none());
    align_and_dock(&mut w);
    assert!(w.review_wayfarer_induction().is_err());
    journey_by_clinic_corridor(&mut w, SystemId::ENLIRIN);
    let review = w.review_wayfarer_induction().unwrap();
    assert_eq!(review.action(), crate::InductionAction::ReplaceArk);
    let before = w.save_bytes().unwrap();
    assert!(
        w.confirm_wayfarer_induction(&review, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(before, w.save_bytes().unwrap());
    if let Some(root) = std::env::var_os("MERIDIAN_C08_RECOVERY_EXPORT") {
        let file = std::path::Path::new(&root).join("reserve");
        use std::io::Write;
        std::fs::File::create_new(file)
            .unwrap()
            .write_all(&before)
            .unwrap();
    }
    let funds = w.credits_tenths();
    let bytes = w
        .confirm_wayfarer_induction(&review, |b| Ok(b.to_vec()))
        .unwrap();
    let mut reserve = World::from_save_bytes(&bytes).unwrap();
    let archive = reserve.c08.losses.retired.clone();
    reserve.c08.losses.retired[0] ^= 1;
    let corrupt = reserve.save_bytes().unwrap();
    assert!(World::from_save_bytes(&corrupt).is_err());
    reserve.c08.losses.retired = archive;
    assert_eq!(reserve.credits_tenths(), funds);
    assert_eq!(reserve.wayfarer_lost_ark_refund_tenths(), 10_000);
    let second = reserve.wayfarer_registered_ark().unwrap();
    assert!(second.ark.reserve);
    assert_eq!(second.custodian_escrow_tenths, 10_000);
    assert_eq!(second.stock().count(), 46);
    assert!(
        second
            .stock()
            .all(|unit| !original.stock().any(|old| old == unit))
    );
    assert!(reserve.review_wayfarer_induction().is_err());
    let (active, distance) = ark_to_resaria(reserve);
    let mut last = World::from_save_bytes(&active.save_bytes().unwrap()).unwrap();
    destroy_escort(&mut last, false);
    align_and_dock(&mut last);
    assert!(
        last.review_wayfarer_induction()
            .unwrap_err()
            .contains("Both seed arks")
    );
    assert!(
        last.mission_manager()
            .iter()
            .any(|entry| entry.id == "C08" && entry.state == crate::MissionState::Closed)
    );
    let delivered = receive_at_lareria(active, distance);
    assert!(delivered.wayfarer_registered_ark().unwrap().ark.reserve);
    certify_exchange(receive_at_enmadan(collect_cevilis_recorder(delivered)));
}
