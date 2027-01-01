#![allow(clippy::unwrap_used)]

use super::*;
use crate::docking::Vec3;
use crate::flight::{
    FlightInput,
    missiles::tests::{dock, stop},
    practice::tests::{aim_at, launch},
};
fn confirm(w: &mut World, kind: DefensiveAction) {
    let tick = w.snapshot().tick;
    let review = w.review_defensive(kind, tick).unwrap();
    w.prepare_defensive(review, tick).unwrap().commit();
}
fn cold(world: &World) -> World {
    World::from_save_bytes(&world.save_bytes().unwrap()).unwrap()
}
fn fly_to(w: &mut World, target: Vec3, speed_mps: f64, stopping_distance: f64) {
    stop(w);
    aim_at(w, target);
    for _ in 0..16000 {
        let s = w.snapshot();
        let p = Vec3::new(
            s.position[0].into(),
            s.position[1].into(),
            s.position[2].into(),
        );
        if p.subtract(target).length() <= stopping_distance {
            return;
        }
        w.step(FlightInput {
            throttle: ((speed_mps as f32 / 18.0 - s.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(w.snapshot().motion_refusal, None);
    }
    panic!(
        "did not reach {target:?}: {:?} {:?}",
        w.snapshot().position,
        w.defensive_snapshot()
    );
}
fn started() -> World {
    let mut w = World::new_commander(731).unwrap();
    confirm(&mut w, DefensiveAction::Accept);
    launch(&mut w);
    for _ in 0..600 {
        if w.defensive_beacons().is_some() {
            return w;
        }
        w.step(FlightInput::default()).unwrap();
    }
    panic!(
        "course did not open: {:?} {:?}",
        w.snapshot(),
        w.defensive_snapshot()
    );
}
#[test]
fn consent_backout_discharge_and_cold_failed_closure_keep_ordinary_costs() {
    let mut w = World::new_commander(731).unwrap();
    let opening = w.save_bytes().unwrap();
    let r = w.review_defensive(DefensiveAction::Accept, 0).unwrap();
    drop(w.prepare_defensive(r, 0).unwrap());
    assert_eq!(w.save_bytes().unwrap(), opening);
    let mut w = started();
    assert!(w.review_practice(w.snapshot().tick).is_err());
    let fired = w.request_fire_front_pulse(w.snapshot().tick).unwrap();
    assert_eq!(fired.tick, w.snapshot().tick);
    assert_eq!(
        w.defensive_snapshot().failure,
        Some(DefensiveFailure::Discharge)
    );
    assert!(w.defensive_beacons().is_none());
    let mut w = cold(&w);
    dock(&mut w);
    assert!(
        w.review_defensive(DefensiveAction::Receive, w.snapshot().tick)
            .is_err()
    );
    assert!(
        w.review_defensive(DefensiveAction::Close, w.snapshot().tick)
            .is_err()
    );
    assert_eq!(
        cold(&w).defensive_snapshot().last_outcome,
        Some(DefensiveOutcome::Failed)
    );
    confirm(&mut w, DefensiveAction::Accept);
    assert_eq!(w.defensive_snapshot().attempts, 2);
}
#[test]
fn manual_signed_gates_withdrawal_and_later_avenor_reception_earn_one_clue() {
    let mut w = started();
    let centre = w.defensive_beacons().unwrap()[1].pose;
    let target = |x, z| centre.system_point(Vec3::new(x, 0.0, z));
    // Clear the launch lane so the ordinary outbound trader can pass the course.
    fly_to(&mut w, target(580.0, -1220.0), 75.0, 32.0);
    stop(&mut w);
    let mut occupied = false;
    for _ in 0..16000 {
        let sample = w.defensive_before_step().unwrap();
        if !sample.clear {
            occupied = true;
        }
        if occupied && sample.clear {
            break;
        }
        w.step(FlightInput::default()).unwrap();
    }
    assert!(occupied);
    fly_to(&mut w, target(0.0, -450.0), 90.0, 30.0);
    stop(&mut w);
    aim_at(&mut w, centre.position);
    w.request_flight_view(crate::FlightView::Rear, w.snapshot().tick)
        .unwrap();
    for _ in 0..125 {
        w.step(Default::default()).unwrap();
    }
    assert_eq!(w.defensive_snapshot().held_ticks, 0);
    w.request_flight_view(crate::FlightView::Front, w.snapshot().tick)
        .unwrap();
    for _ in 0..45 {
        w.step(Default::default()).unwrap();
    }
    let held = w.defensive_snapshot().held_ticks;
    assert!((1..120).contains(&held));
    w = cold(&w);
    assert_eq!(w.defensive_snapshot().held_ticks, held);
    w.step(Default::default()).unwrap();
    assert_eq!(w.defensive_snapshot().held_ticks, held + 1);
    let tick = w.snapshot().tick;
    w.request_pause(true, tick).unwrap();
    assert!(w.step(Default::default()).is_err());
    assert_eq!(w.defensive_snapshot().held_ticks, 0);
    w.request_pause(false, tick).unwrap();
    for _ in 0..12000 {
        if w.defensive_snapshot().completed_phases == 1 {
            break;
        }
        w.step(Default::default()).unwrap();
    }
    assert_eq!(
        w.defensive_snapshot().completed_phases,
        1,
        "{:?} {:?} {:?}",
        w.defensive_instruments(),
        w.defensive_snapshot(),
        w.defensive_before_step()
    );
    w = cold(&w);
    fly_to(&mut w, target(192.0, -450.0), 17.0, 4.0);
    assert_eq!(w.defensive_snapshot().completed_phases, 2);
    fly_to(&mut w, target(-192.0, -450.0), 17.0, 4.0);
    assert_eq!(w.defensive_snapshot().completed_phases, 3);
    assert!(w.defensive_snapshot().crossed);
    let mut forged = cold(&w);
    let crossing = forged
        .defensive
        .active_mut()
        .unwrap()
        .progress
        .crossing
        .as_mut()
        .unwrap();
    crossing.first.reading.position.x += 100.0;
    assert!(World::from_save_bytes(&forged.unchecked_test_save().unwrap()).is_err());
    fly_to(&mut w, target(-180.0, -1270.0), 22.0, 5.0);
    assert_eq!(w.defensive_snapshot().completed_phases, 4);
    assert!(
        w.manager_entry("T03")
            .objective
            .contains("Return through Avenor")
    );
    assert!(w.defensive_beacons().is_none());
    assert_eq!(w.defensive_snapshot().first_success, None);
    w = cold(&w);
    stop(&mut w);
    let p = w.snapshot().position;
    fly_to(
        &mut w,
        Vec3::new(0.0, f64::from(p[1]), f64::from(p[2])),
        9.0,
        1.0,
    );
    dock(&mut w);
    assert!(w.defensive_snapshot().ready);
    w = cold(&w);
    let mut forged = cold(&w);
    let a = forged.defensive.active_mut().unwrap();
    a.terminal = Some((DefensiveOutcome::Complete, a.accepted, Some(a.dock)));
    assert!(World::from_save_bytes(&forged.unchecked_test_save().unwrap()).is_err());
    let mut exchanged = cold(&w);
    exchange_hull(&mut exchanged);
    for refused in [&exchanged, &cold(&exchanged)] {
        assert!(!refused.defensive_snapshot().ready);
        assert_eq!(
            refused.review_defensive(DefensiveAction::Receive, refused.snapshot().tick),
            Err(DefensiveError::NotReady)
        );
        assert!(refused.defensive_snapshot().first_success.is_none());
    }
    let after_exchange = exchanged.credits_tenths();
    confirm(&mut exchanged, DefensiveAction::Close);
    assert_eq!(cold(&exchanged).credits_tenths(), after_exchange);
    assert!(
        exchanged
            .unwritten_route_clue_progress()
            .unwrap()
            .earned
            .is_empty()
    );

    let cash = w.credits_tenths();
    confirm(&mut w, DefensiveAction::Receive);
    w = cold(&w);
    assert_eq!(w.defensive_snapshot().first_success, Some(0));
    assert_eq!(w.credits_tenths(), cash);
    let journal = w.unwritten_route_clue_progress().unwrap();
    assert_eq!(journal.earned.len(), 1);
    assert_eq!(journal.earned[0].clue_id, "defensive-flight-family-trace");
    // Exchange at the same simulation tick, after the completed debrief.
    let mut later = cold(&w);
    exchange_hull(&mut later);
    assert_eq!(cold(&later).defensive_snapshot().first_success, Some(0));
    let issue = later.xyzzy_medusa_issue().unwrap();
    later.defensive.attempts[0].reception_revision = Some(issue.2);
    assert!(World::from_save_bytes(&later.unchecked_test_save().unwrap()).is_err());

    assert!(
        w.review_defensive(DefensiveAction::Receive, w.snapshot().tick)
            .is_err()
    );
}

#[test]
fn actual_unsafe_approach_fails_even_before_acquisition() {
    let mut w = started();
    let beacon = w.defensive_beacons().unwrap()[1].pose.position;
    fly_to(&mut w, beacon, 75.0, 55.0);
    let state = w.defensive_snapshot();
    assert_eq!(state.failure, Some(DefensiveFailure::NearPass));
    assert!(w.defensive_beacons().is_none());
    assert_eq!(cold(&w).defensive_snapshot(), state);
    let a = w.defensive.attempts.last_mut().unwrap();
    a.near_pass.as_mut().unwrap().first.reading.position.z -= 200.0;
    assert!(World::from_save_bytes(&w.unchecked_test_save().unwrap()).is_err());
}

#[test]
fn retired_gunnery_beacons_release_the_range_while_the_board_record_stays_open() {
    let mut w = World::new_commander(732).unwrap();
    let review = w.review_defensive(DefensiveAction::Accept, 0).unwrap();
    w.request_pause(true, 0).unwrap();
    w.request_pause(false, 0).unwrap();
    assert!(matches!(
        w.prepare_defensive(review, 0),
        Err(DefensiveError::StaleReview)
    ));
    crate::flight::practice::tests::consent(&mut w);
    // Two consent records can share the board, but only one provider can open in a sortie.
    let mut both = cold(&w);
    confirm(&mut both, DefensiveAction::Accept);
    launch(&mut both);
    for _ in 0..120 {
        both.step(Default::default()).unwrap();
    }
    for live in [&both, &cold(&both)] {
        assert!(live.practice.unwrap().has_live_beacons());
        assert!(!live.defensive_snapshot().course_open);
        assert_eq!(
            live.visible_practice_beacons(),
            live.practice_snapshot().unwrap().beacons
        );
    }
    launch(&mut w);
    assert!(w.practice.unwrap().has_live_beacons());
    dock(&mut w);
    let before = w.original_service_occupancy();
    assert_eq!(before.1, 1);
    for retired in [&w, &cold(&w)] {
        assert!(!retired.practice.unwrap().has_live_beacons());
        assert!(!retired.practice.unwrap().reception_is_terminal());
        assert!(
            retired
                .review_defensive(DefensiveAction::Accept, retired.snapshot().tick)
                .is_ok()
        );
    }
    confirm(&mut w, DefensiveAction::Accept);
    assert_eq!(
        cold(&w).original_service_occupancy(),
        (before.0 + 1, before.1 + 1)
    );
    let mut next = cold(&w);
    launch(&mut next);
    for _ in 0..120 {
        next.step(Default::default()).unwrap();
    }
    assert!(next.defensive_snapshot().course_open);
    assert!(!next.practice.unwrap().has_live_beacons());
}
fn exchange_hull(w: &mut World) {
    let tick = w.snapshot().tick;
    for action in [
        crate::XyzzyAction::Enter,
        crate::XyzzyAction::ActivateMedusa,
    ] {
        let review = w.review_xyzzy(action, tick).unwrap();
        w.prepare_xyzzy(review, tick).unwrap().commit();
    }
}

#[test]
fn actual_harm_retains_the_ordinary_incident_and_hull_exchange_closes_consent() {
    let mut w = started();
    stop(&mut w);
    aim_at(&mut w, Vec3::new(70.0, 0.0, 136.32));
    w.request_fire_front_pulse(w.snapshot().tick).unwrap();
    let state = w.defensive_snapshot();
    assert_eq!(state.failure, Some(DefensiveFailure::OrdinaryHit));
    let mut restored = cold(&w);
    let receipt = restored
        .combat_snapshot()
        .unwrap()
        .last_ordinary_impact
        .unwrap();
    let attempt = restored.defensive.attempts.last_mut().unwrap();
    assert_eq!(attempt.impact.take(), Some(receipt));
    assert!(World::from_save_bytes(&restored.unchecked_test_save().unwrap()).is_err());

    let mut w = World::new_commander(733).unwrap();
    confirm(&mut w, DefensiveAction::Accept);
    for action in [
        crate::XyzzyAction::Enter,
        crate::XyzzyAction::ActivateMedusa,
    ] {
        let review = w.review_xyzzy(action, 0).unwrap();
        w.prepare_xyzzy(review, 0).unwrap().commit();
    }
    let mut w = cold(&w);
    assert_eq!(
        w.defensive_snapshot().failure,
        Some(DefensiveFailure::Interrupted)
    );
    if geometry::fits(w.station_data.as_ref().unwrap().player_radius()) {
        confirm(&mut w, DefensiveAction::Accept);
        assert!(cold(&w).defensive_snapshot().active);
    } else {
        assert_eq!(
            w.review_defensive(DefensiveAction::Accept, 0),
            Err(DefensiveError::CourseDoesNotFit)
        );
    }
}

#[test]
fn legacy_carrier_order_preserves_commander_property_other_lessons_and_provable_trace() {
    // Frozen b48c571f bytes from a real Avenor return. Exchange then receive and
    // receive then exchange at the same tick yielded an identical ambiguous file.
    let cases: &[(&[u8], bool)] = &[
        (
            include_bytes!("../../../tests/fixtures/t03-v1-reception-ambiguous.bin"),
            false,
        ),
        (
            include_bytes!("../../../tests/fixtures/t03-v1-reception-before.bin"),
            true,
        ),
        (
            include_bytes!("../../../tests/fixtures/t03-v1-reception-after.bin"),
            false,
        ),
    ];
    for &(bytes, earned) in cases {
        let world = World::from_save_bytes(bytes).unwrap();
        let mut next = cold(&world);
        assert_eq!(next.commander_name(), Some("CLARKE"));
        assert_eq!(next.player_hull_kind(), crate::PlayerHullKind::Medusa);
        assert_eq!(next.credits_tenths(), Some(10_000_000));
        assert_eq!(
            next.modular_equipment_snapshot(),
            world.modular_equipment_snapshot()
        );
        assert!(next.flight_reception_snapshot().unwrap().active.is_some());
        assert_eq!(
            next.flight_reception_snapshot(),
            world.flight_reception_snapshot()
        );
        assert_eq!(next.xyzzy_snapshot(), world.xyzzy_snapshot());
        assert_eq!(next.service_snapshot(), world.service_snapshot());
        assert_eq!(
            next.current_dock_context().unwrap().origin(),
            DockOrigin::PhysicalEntry
        );
        let state = next.defensive_snapshot();
        assert_eq!(state.attempts, 1);
        assert_eq!(state.completed_phases, 4);
        assert!(!state.active);
        assert_eq!(state.first_success, earned.then_some(0));
        assert_eq!(
            state.last_outcome,
            Some(if earned {
                DefensiveOutcome::Complete
            } else {
                DefensiveOutcome::UnverifiedReception
            })
        );
        assert_eq!(
            next.unwritten_route_clue_progress().unwrap().earned.len(),
            usize::from(earned)
        );
        if !earned {
            confirm(&mut next, DefensiveAction::Accept);
            assert_eq!(next.defensive_snapshot().attempts, 2);
            next = cold(&next);
            launch(&mut next);
            for _ in 0..600 {
                if next.defensive_snapshot().course_open {
                    break;
                }
                next.step(Default::default()).unwrap();
            }
            assert!(next.defensive_snapshot().course_open);
            assert_eq!(
                next.defensive.attempts[0].terminal.unwrap().0,
                DefensiveOutcome::UnverifiedReception
            );
            assert!(next.defensive_snapshot().first_success.is_none());
        }
    }
}
