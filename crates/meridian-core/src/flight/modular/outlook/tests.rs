#![allow(clippy::unwrap_used)]

use super::*;
use crate::equipment::TargetingTier;
use crate::flight::equipment::tests::{earned_world, journey};
use crate::{CabinGrade, FlightInput, ModuleError, ModuleKind, PassageStatus, PulseContact};

fn confirm(world: &mut World, action: ModuleAction) -> u64 {
    let tick = world.snapshot().tick;
    let review = world.review_module(action, tick).unwrap();
    world.prepare_module(review, tick).unwrap().commit()
}

fn command(world: &mut World, action: PassengerAction) {
    confirm(world, ModuleAction::OrbitalOutlook(action));
}

fn fitted_and_boarded() -> World {
    let mut world = earned_world(81240);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    for _ in 0..2 {
        confirm(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(CabinGrade::Economy),
            },
        );
    }
    command(&mut world, PassengerAction::RequestReplies);
    assert_eq!(
        world.outlook_passengers().unwrap().status,
        PassageStatus::Refused
    );
    confirm(
        &mut world,
        ModuleAction::Purchase {
            kind: ModuleKind::Targeting(TargetingTier::Basic),
        },
    );
    command(&mut world, PassengerAction::RequestReplies);
    command(&mut world, PassengerAction::Board);
    assert_eq!(
        world.outlook_passengers().unwrap().status,
        PassageStatus::Aboard
    );
    assert_eq!(
        world.passenger_journey_snapshot().unwrap().status,
        PassageStatus::Waiting
    );
    let [first, second] = world.outlook_passengers().unwrap().cabins.unwrap();
    assert_ne!(first, second);
    assert_eq!(
        world.review_module(ModuleAction::Store { item: first }, world.snapshot().tick),
        Err(ModuleError::CabinOccupied)
    );
    world
}

pub(in crate::flight) fn jump_from_current_mode(world: &mut World, target: SystemId) {
    if world.snapshot().mode == FlightMode::Docked {
        world.request_launch(world.snapshot().tick).unwrap();
        world.step(FlightInput::default()).unwrap();
    }
    world.request_jump(target, world.snapshot().tick).unwrap();
    let remaining = world
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    step(world, u64::from(remaining));
    assert_eq!(world.snapshot().navigation.unwrap().system, target);
}

pub(in crate::flight) fn return_to_care(world: &mut World) {
    jump_from_current_mode(world, SystemId::AVENOR);
    for _ in 0..9000 {
        let snapshot = world.snapshot();
        if snapshot.mode == FlightMode::Docked {
            return;
        }
        let speed = if snapshot.position[2] > 2500.0 {
            34.3
        } else {
            4.0
        };
        world
            .step(FlightInput {
                throttle: ((speed - snapshot.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
                ..FlightInput::default()
            })
            .unwrap();
    }
    panic!("the actual Avenor aperture did not admit the player");
}

fn step(world: &mut World, count: u64) {
    for _ in 0..count {
        world.step(FlightInput::default()).unwrap();
    }
}

// Isolate the view geometry from manual travel time. The departure, both jump receipts,
// all observation ticks, selection and final physical station entry still use World commands.
fn aim_fixture(world: &mut World, marker: usize) {
    let Vec3 { x, y, z } = MARKERS[marker];
    world.state.position = [x as f32, y as f32, (z - 500.) as f32];
    world.state.orientation = [0.0, 0.0, 0.0, 1.0];
    world.state.speed = 0.;
    world.cancel_targeting();
    assert!(
        world
            .cycle_scanner_target(world.snapshot().tick, [1280, 720])
            .unwrap()
    );
    let TargetIdentity::Outlook(id) = world.targeting_snapshot().unwrap().identity else {
        panic!("unselected marker")
    };
    assert_eq!(usize::from(id.ordinal()), marker);
}

fn destroy_selected_marker(world: &mut World) {
    for _ in 0..7 {
        let shot = world
            .request_fire_front_laser(world.snapshot().tick)
            .unwrap();
        assert!(matches!(shot.contact, PulseContact::OutlookMarker { .. }));
        step(world, u64::from(crate::PULSE_COOLDOWN_TICKS));
    }
}

#[test]
fn orbital_outlook_requires_exact_readings_and_commits_care_once() {
    let mut world = fitted_and_boarded();
    let earned = world.unwritten_route_clue_progress().unwrap().earned;
    let cash = world.credits_tenths().unwrap();
    jump_from_current_mode(&mut world, SystemId::RENAS);
    assert_eq!(world.outlook_markers().len(), 3);
    aim_fixture(&mut world, 1);
    step(&mut world, 720);
    assert_eq!(world.outlook_reading_count(), 0);
    aim_fixture(&mut world, 0);
    step(&mut world, 360);
    let tick = world.snapshot().tick;
    world.request_pause(true, tick).unwrap();
    assert_eq!(
        world.step(FlightInput::default()),
        Err(crate::StepError::Paused)
    );
    assert_eq!(world.snapshot().tick, tick);
    assert_eq!(world.outlook_dwell_ticks(), 360);
    world.request_pause(false, tick).unwrap();
    step(&mut world, 1);
    assert_eq!(world.outlook_dwell_ticks(), 361);
    let tick = world.snapshot().tick;
    world.request_flight_view(FlightView::Rear, tick).unwrap();
    world.request_flight_view(FlightView::Front, tick).unwrap();
    assert_eq!(world.outlook_dwell_ticks(), 0);
    step(&mut world, 360);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    aim_fixture(&mut world, 0);
    step(&mut world, 719);
    assert_eq!(world.outlook_reading_count(), 0);
    step(&mut world, 1);
    assert_eq!(world.outlook_reading_count(), 1);
    destroy_selected_marker(&mut world);
    assert_eq!(world.outlook_reading_count(), 1);
    assert!(!world.outlook_unread_marker_lost());
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    for marker in 1..3 {
        aim_fixture(&mut world, marker);
        step(&mut world, REQUIRED_TICKS);
    }
    assert_eq!(world.outlook_reading_count(), 3);
    assert_eq!(world.credits_tenths(), Some(cash));
    assert_eq!(
        world.unwritten_route_clue_progress().unwrap().earned,
        earned
    );
    return_to_care(&mut world);
    let tick = world.snapshot().tick;
    let action = ModuleAction::OrbitalOutlook(PassengerAction::Receive);
    let review = world.review_module(action, tick).unwrap();
    let before = world.save_bytes().unwrap();
    assert_eq!(
        world
            .prepare_module(review, tick)
            .unwrap()
            .publish_with(|_| Err::<(), _>("refused")),
        Err("refused")
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    command(&mut world, PassengerAction::Receive);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.credits_tenths(), Some(cash + REWARD_TENTHS));
    assert_eq!(
        cold.outlook_passengers().unwrap().clue.unwrap().clue_id(),
        Some(CLUE)
    );
    assert_eq!(
        cold.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .filter(|c| c.source_id == "l337.contract/orbital-outlook")
            .count(),
        1
    );
    assert!(cold.review_module(action, cold.snapshot().tick).is_err());
}

#[test]
fn orbital_outlook_destroyed_unread_marker_requires_unpaid_return_care() {
    let mut world = fitted_and_boarded();
    let cash = world.credits_tenths().unwrap();
    jump_from_current_mode(&mut world, SystemId::RENAS);
    aim_fixture(&mut world, 0);
    destroy_selected_marker(&mut world);
    assert!(world.outlook_unread_marker_lost());
    let original = world.save_bytes().unwrap();
    let mut invalid = World::from_save_bytes(&original).unwrap();
    invalid.modular.outlook.hits.0.last_mut().unwrap().emission += 1;
    assert!(invalid.save_bytes().is_err());
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(world.outlook_unread_marker_lost());
    assert_eq!(world.outlook_markers().len(), 2);
    return_to_care(&mut world);
    assert!(
        world
            .review_module(
                ModuleAction::OrbitalOutlook(PassengerAction::Receive),
                world.snapshot().tick
            )
            .is_err()
    );
    command(&mut world, PassengerAction::Cancel);
    assert!(!world.outlook_unread_marker_lost());
    assert_eq!(world.credits_tenths(), Some(cash));
    assert_eq!(
        world.outlook_passengers().unwrap().status,
        PassageStatus::Cancelled
    );
    assert!(world.outlook_passengers().unwrap().clue.is_none());
    assert_eq!(
        world.manager_entry("G05").state,
        crate::MissionState::Closed
    );
}

#[test]
fn orbital_outlook_actual_hull_loss_closes_the_batch_without_a_reward_cold() {
    use crate::flight::solar::tests::{advance_to_fatal_heat, solar_approach};

    let mut world = fitted_and_boarded();
    let cash = world.credits_tenths();
    let clues = world.unwritten_route_clue_progress().unwrap().earned;
    let active = world.original_service_occupancy();
    solar_approach(&mut world);
    assert!(advance_to_fatal_heat(&mut world));
    assert!(world.combat_snapshot().unwrap().player.destroyed);
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(cold.outlook_passengers_lost());
    let passage = cold.outlook_passengers().unwrap();
    assert_eq!(passage.status, PassageStatus::Lost);
    assert!(passage.cabins.is_some());
    let loss = passage.loss.unwrap();
    assert_eq!(loss.people, passage.people);
    assert_eq!(Some(loss.cabins), passage.cabins);
    assert_eq!(loss.tick, cold.snapshot().tick);
    assert_eq!(loss.physical_tick, cold.combat.physical_tick());
    assert_eq!(loss.carrier, cold.combat_identity().unwrap());
    assert_eq!(cold.original_service_occupancy(), (active.0, active.1 - 1));
    assert_eq!(passage.terminal, None);
    assert_eq!(passage.clue, None);
    assert_eq!(cold.credits_tenths(), cash);
    assert_eq!(cold.unwritten_route_clue_progress().unwrap().earned, clues);
    assert!(cold.passenger_cabins().unwrap().iter().all(|cabin| {
        !cabin.life_support_working && cabin.passenger.is_none() && cabin.free_awake_places == 0
    }));
    for action in [
        PassengerAction::RequestReplies,
        PassengerAction::Receive,
        PassengerAction::Cancel,
    ] {
        assert!(
            cold.review_module(ModuleAction::OrbitalOutlook(action), cold.snapshot().tick)
                .is_err()
        );
    }
}

#[test]
fn original_passenger_hull_loss_projects_the_same_g04_custody_after_continue() {
    use crate::flight::solar::tests::{advance_to_fatal_heat, solar_approach};

    let mut world = earned_world(81241);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    for _ in 0..2 {
        confirm(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(CabinGrade::Economy),
            },
        );
    }
    confirm(
        &mut world,
        ModuleAction::Passenger(PassengerAction::RequestReplies),
    );
    confirm(&mut world, ModuleAction::Passenger(PassengerAction::Board));
    let revision = world.commander_account.as_ref().unwrap().revision();
    let boarding = world.current_dock_context().unwrap();
    let aboard = world.passenger_journey_snapshot().unwrap();
    let cabins = aboard.cabins.unwrap();
    assert_eq!(aboard.status, PassageStatus::Aboard);
    assert_eq!(aboard.loss, None);
    let living = world.save_bytes().unwrap();
    solar_approach(&mut world);
    assert!(advance_to_fatal_heat(&mut world));
    let live = world.passenger_journey_snapshot().unwrap();
    assert_eq!(live.status, PassageStatus::Lost);
    let receipt = live.loss.unwrap();
    assert_eq!(
        (receipt.boarding_revision, receipt.boarding),
        (revision, boarding)
    );
    assert_eq!((receipt.people, receipt.cabins), (aboard.people, cabins));
    let duplicate = [aboard.people[0]; 2];
    assert!(
        world
            .original_passenger_hull_loss(revision, boarding, duplicate, cabins)
            .is_none()
    );
    assert!(
        world
            .original_passenger_hull_loss(revision, boarding, aboard.people, [cabins[0]; 2])
            .is_none()
    );
    assert!(
        world
            .original_passenger_hull_loss(revision, boarding, aboard.people, [cabins[0], u64::MAX])
            .is_none()
    );
    let mut foreign = aboard.people;
    foreign[1].owner ^= 1;
    assert!(
        world
            .original_passenger_hull_loss(revision, boarding, foreign, cabins)
            .is_none()
    );
    assert_eq!(world.outlook_passengers().unwrap().loss, None);
    let terminal = world.save_bytes().unwrap();
    let decoded = World::decode_saved_world(&terminal).unwrap();
    assert_eq!(decoded.save_bytes().unwrap(), terminal);
    let cold = World::from_save_bytes(&terminal).unwrap();
    assert_eq!(cold.passenger_journey_snapshot(), Some(live));
    assert_eq!(
        World::from_save_bytes(&living)
            .unwrap()
            .passenger_journey_snapshot(),
        Some(aboard)
    );
    assert_eq!(cold.credits_tenths(), world.credits_tenths());
    assert!(cold.passenger_journey_snapshot().unwrap().clue.is_none());
}

#[test]
fn early_outlook_return_requires_unpaid_care() {
    let mut world = fitted_and_boarded();
    jump_from_current_mode(&mut world, SystemId::RENAS);
    assert!(world.manager_entry("G05").objective.contains("0/3"));
    return_to_care(&mut world);
    assert!(world.manager_entry("G05").objective.contains("unpaid care"));
    command(&mut world, PassengerAction::Cancel);
    assert_eq!(
        world.manager_entry("G05").state,
        crate::MissionState::Closed
    );
}
