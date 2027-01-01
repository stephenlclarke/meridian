#![allow(clippy::unwrap_used)]

use super::*;
use crate::equipment::TargetingTier;
use crate::flight::equipment::tests::{earned_world, journey};
use crate::{FlightInput, ModuleAction, ModuleKind, TargetIdentity};

fn settle(world: &mut World, action: SurveyAction) {
    let review = world.review_consented_survey(action).unwrap();
    world
        .publish_consented_survey(review, |_| Ok::<_, String>(()))
        .unwrap();
}

fn fly_to_marker(world: &mut World, ordinal: usize) {
    fly_to_selected_orbital(
        world,
        marker_pose(ordinal).position,
        |target| matches!(target,TargetIdentity::Survey(id) if usize::from(id.ordinal)==ordinal),
    );
}

pub(in crate::flight) fn fly_to_selected_orbital(
    world: &mut World,
    target: crate::docking::Vec3,
    wanted: impl Fn(TargetIdentity) -> bool,
) {
    world.cancel_targeting();
    for _ in 0..18_000 {
        let state = world.snapshot();
        let pose = Sample::capture(world).ray().unwrap();
        let delta = crate::docking::Vec3::new(
            target.x - pose.position.x,
            target.y - pose.position.y,
            target.z - pose.position.z,
        );
        let distance = delta.dot(delta).sqrt();
        let x = delta.dot(pose.orientation.x);
        let y = delta.dot(pose.orientation.y);
        let z = delta.dot(pose.orientation.z);
        if distance < 1200.0 && state.speed == 0.0 && x.hypot(y) < 0.1 && z > 0.0 {
            for _ in 0..32 {
                world.cycle_scanner_target(state.tick, [1280, 720]).unwrap();
                if world.selected_orbital_target().is_some_and(&wanted) {
                    return;
                }
            }
            panic!("Survey marker was not selectable at {distance} m");
        }
        // Leave enough stopping distance under the stock Mule's normal deceleration.
        let speed = if z < distance * 0.997 {
            0.0
        } else {
            ((distance - 800.0).max(0.0) * 0.65).sqrt().min(32.0) as f32
        };
        world
            .step(FlightInput {
                pitch: (y.atan2(x.hypot(z)) / (0.7 / 60.0)).clamp(-1.0, 1.0) as f32,
                yaw: (x.atan2(z) / (0.65 / 60.0)).clamp(-1.0, 1.0) as f32,
                throttle: ((speed - state.speed) / (9.1 / 60.0)).clamp(-1., 1.),
                ..FlightInput::default()
            })
            .unwrap();
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    panic!(
        "Failed to reach selected orbital at {target:?}. Position {:?}",
        world.snapshot().position
    );
}

fn prepared(seed: u64) -> World {
    let mut world = earned_world(seed);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::AVENOR);
    assert!(
        world
            .review_consented_survey(SurveyAction::Accept)
            .is_none()
    );
    let tick = world.snapshot().tick;
    let review = world
        .review_module(
            ModuleAction::Purchase {
                kind: ModuleKind::Targeting(TargetingTier::Basic),
            },
            tick,
        )
        .unwrap();
    world.prepare_module(review, tick).unwrap().commit();
    world.request_refuel(world.snapshot().tick).unwrap();
    world
}

#[test]
fn survey_flies_three_physical_observations_and_pays_only_after_reception() {
    use crate::flight::modular::outlook::tests::{jump_from_current_mode, return_to_care};
    let mut world = prepared(81240);
    let permission = world.review_consented_survey(SurveyAction::Accept).unwrap();
    let initial = world.save_bytes().unwrap();
    assert!(
        world
            .publish_consented_survey(permission, |_| Err::<(), _>("full store"))
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), initial);
    let cash = world.credits_tenths().unwrap();
    let clues = world.unwritten_route_clue_progress().unwrap().earned;
    settle(&mut world, SurveyAction::Accept);
    let mut altered = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    altered.survey.as_mut().unwrap().permission.fuel -= 1;
    assert!(altered.save_bytes().is_err());
    let mut forged = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    let survey = forged.survey.as_mut().unwrap();
    let mut berth = Writer::new();
    survey.permission.dock.encode_save(&mut berth);
    // The dock commander and the carrier owner still match.
    let ordinal = survey.permission.dock.ship().ordinal() + 1;
    berth.bytes[16..24].copy_from_slice(&ordinal.to_le_bytes());
    survey.permission.dock = DockContext::decode_save(&mut Reader::new(&berth.bytes)).unwrap();
    assert_eq!(forged.save_bytes(), Err(INVALID));
    let mut cancelled = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    settle(&mut cancelled, SurveyAction::Cancel);
    assert_eq!(cancelled.credits_tenths(), Some(cash));
    assert_eq!(
        cancelled.unwritten_route_clue_progress().unwrap().earned,
        clues
    );
    jump_from_current_mode(&mut world, SystemId::RENAS);
    assert_eq!(world.survey_markers().len(), 3);
    for ordinal in 0..3 {
        fly_to_marker(&mut world, ordinal);
        if ordinal == 0 {
            for _ in 0..360 {
                world.step(FlightInput::default()).unwrap();
            }
            let tick = world.snapshot().tick;
            world.request_pause(true, tick).unwrap();
            assert_eq!(
                world.step(FlightInput::default()),
                Err(crate::StepError::Paused)
            );
            world.request_pause(false, tick).unwrap();
            world.step(FlightInput::default()).unwrap();
            assert_eq!(world.survey_elapsed_ticks(), 361);
            let tick = world.snapshot().tick;
            world
                .request_flight_view(crate::FlightView::Rear, tick)
                .unwrap();
            world
                .request_flight_view(crate::FlightView::Front, tick)
                .unwrap();
            assert_eq!(world.survey_elapsed_ticks(), 0);
            for _ in 0..200 {
                world.step(FlightInput::default()).unwrap();
            }
            world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
            assert_eq!(world.survey_elapsed_ticks(), 0);
            fly_to_marker(&mut world, ordinal);
        }
        for _ in 0..719 {
            world.step(FlightInput::default()).unwrap();
        }
        assert_eq!(world.survey_readings(), ordinal);
        assert_eq!(world.survey_elapsed_ticks(), 719);
        world.step(FlightInput::default()).unwrap();
        assert_eq!(world.survey_readings(), ordinal + 1);
        world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    }
    assert_eq!(world.credits_tenths(), Some(cash));
    assert_eq!(world.unwritten_route_clue_progress().unwrap().earned, clues);
    return_to_care(&mut world);
    settle(&mut world, SurveyAction::Receive);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.credits_tenths(), Some(cash + REWARD));
    assert_eq!(
        world.unwritten_route_clue_progress().unwrap().earned.len(),
        clues.len() + 1
    );
    assert!(
        world
            .review_consented_survey(SurveyAction::Receive)
            .is_none()
    );
}

#[test]
fn mixed_reservations_refuse_survey_permission() {
    let mut world = prepared(81240);
    let tick = world.snapshot().tick;
    let trade = world
        .review_navigation_trade(crate::NavigationTradeAction::Accept, tick)
        .unwrap();
    world
        .prepare_navigation_trade(trade, tick)
        .unwrap()
        .commit();
    let flight = world
        .review_flight_reception(crate::FlightReceptionAction::Accept, tick)
        .unwrap();
    world
        .prepare_flight_reception(flight, tick)
        .unwrap()
        .commit();
    crate::flight::practice::tests::consent(&mut world);
    assert_eq!(world.original_service_occupancy().1, 3);
    assert!(
        world
            .review_consented_survey(SurveyAction::Accept)
            .is_none()
    );
}

#[test]
fn first_consent_wins_shared_surface_and_destroyed_unread_target_stays_lost() {
    use crate::flight::modular::outlook::tests::{jump_from_current_mode, return_to_care};
    let mut world = prepared(81240);
    settle(&mut world, SurveyAction::Accept);
    let tick = world.snapshot().tick;
    for action in [
        ModuleAction::Purchase {
            kind: ModuleKind::Cabin(crate::CabinGrade::Economy),
        },
        ModuleAction::Purchase {
            kind: ModuleKind::Cabin(crate::CabinGrade::Economy),
        },
        ModuleAction::OrbitalOutlook(crate::PassengerAction::RequestReplies),
        ModuleAction::OrbitalOutlook(crate::PassengerAction::Board),
    ] {
        let review = world.review_module(action, tick).unwrap();
        world.prepare_module(review, tick).unwrap().commit();
    }
    jump_from_current_mode(&mut world, SystemId::RENAS);
    fly_to_marker(&mut world, 0);
    let ray = Sample::capture(&world).ray().unwrap();
    let (survey, s_d) = world.nearest_survey_marker(ray, 1500.).unwrap();
    let (outlook, o_d) = world.nearest_outlook_marker(ray, 1500.).unwrap();
    assert_eq!(s_d, o_d);
    assert!(survey.id.permission_revision < outlook.id.admission_revision());
    assert_eq!(
        world.nearest_orbital_marker(ray, 1500.).unwrap().0,
        TargetIdentity::Survey(survey.id)
    );
    for _ in 0..7 {
        let shot = world
            .request_fire_front_laser(world.snapshot().tick)
            .unwrap();
        assert!(matches!(shot.contact,crate::PulseContact::SurveyMarker{id,..} if id==survey.id));
        for _ in 0..crate::PULSE_COOLDOWN_TICKS {
            world.step(FlightInput::default()).unwrap();
        }
    }
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.survey_unread_loss(), Some("calibration-a"));
    assert!(
        world
            .manager_entry("G10")
            .objective
            .contains("Avenor and cancel")
    );
    assert_eq!(
        world.nearest_orbital_marker(ray, 1500.).unwrap().0,
        TargetIdentity::Outlook(outlook.id)
    );
    return_to_care(&mut world);
    assert!(
        world
            .review_consented_survey(SurveyAction::Receive)
            .is_none()
    );
    settle(&mut world, SurveyAction::Cancel);
    assert_eq!(
        world.manager_entry("G10").state,
        crate::MissionState::Closed
    );
}
