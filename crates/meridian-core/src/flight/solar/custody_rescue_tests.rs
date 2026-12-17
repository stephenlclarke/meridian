use super::*;
use crate::equipment::TargetingTier;
use crate::{CabinGrade, RescueAction, RescueBody};
fn approach(w: &mut World, target: Vec3) {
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
        assert_eq!(w.snapshot().motion_refusal, None);
    }
    panic!("rescue waypoint not reached {:?}", w.snapshot().position);
}

fn align(w: &mut World, target: Vec3) {
    approach(w, Vec3::new(target.x, target.y + 45., target.z - 300.));
    let opening = w.snapshot().position.map(f64::from);
    aim_3d(w, Vec3::new(opening[0], opening[1], opening[2] + 1200.));
    let pose =
        crate::station::flight_pose(w.snapshot().position, w.snapshot().orientation).unwrap();
    let up = pose.orientation.inverse_coordinates(Vec3::new(0., 1., 0.));
    let angle = (-up.x).atan2(up.y) as f32;
    let rate = crate::flight::ROLL_RATE * crate::flight::FIXED_DELTA_SECONDS;
    let ticks = (angle.abs() / rate).ceil() as u16;
    for _ in 0..ticks {
        w.step(FlightInput {
            roll: angle / (rate * f32::from(ticks)),
            ..Default::default()
        })
        .unwrap();
    }
}

fn rescue(w: &mut World, action: RescueAction) {
    let tick = w.snapshot().tick;
    let review = w
        .review_module(ModuleAction::Rescue(action), tick)
        .unwrap_or_else(|e| panic!("{action:?}: {e:?}"));
    w.prepare_module(review, tick).unwrap().commit();
}

fn earned_checkpoint(name: &str) -> &'static [u8] {
    match name {
        "cedamar-before-accept" => include_bytes!(
            "../../../../../integration/g08-custody-rescue/cedamar-before-accept.meridian"
        ),
        "neri-approach" => {
            include_bytes!("../../../../../integration/g08-custody-rescue/neri-approach.meridian")
        }
        "ilan-approach" => {
            include_bytes!("../../../../../integration/g08-custody-rescue/ilan-approach.meridian")
        }
        "cedamar-before-boarding" => include_bytes!(
            "../../../../../integration/g08-custody-rescue/cedamar-before-boarding.meridian"
        ),
        "record-approach" => {
            include_bytes!("../../../../../integration/g08-custody-rescue/record-approach.meridian")
        }
        "celalen-before-reception" => include_bytes!(
            "../../../../../integration/g08-custody-rescue/celalen-before-reception.meridian"
        ),
        _ => panic!("Unknown rescue checkpoint {name}"),
    }
}
fn checkpoint(name: &str, w: &World) {
    let expected = if cfg!(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc"
    )) {
        match name {
            "cedamar-before-accept" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/cedamar-before-accept.meridian"
            ).as_slice(),
            "neri-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/neri-approach.meridian"
            ).as_slice(),
            "ilan-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/ilan-approach.meridian"
            ).as_slice(),
            "cedamar-before-boarding" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/cedamar-before-boarding.meridian"
            ).as_slice(),
            "record-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/record-approach.meridian"
            ).as_slice(),
            "celalen-before-reception" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/windows-x86_64-msvc/celalen-before-reception.meridian"
            ).as_slice(),
            _ => panic!("Unknown native checkpoint {name}"),
        }
    } else if cfg!(all(
        target_os = "linux",
        target_arch = "aarch64",
        target_env = "gnu"
    )) {
        match name {
            "cedamar-before-accept" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/cedamar-before-accept.meridian"
            ).as_slice(),
            "neri-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/neri-approach.meridian"
            ).as_slice(),
            "ilan-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/ilan-approach.meridian"
            ).as_slice(),
            "cedamar-before-boarding" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/cedamar-before-boarding.meridian"
            ).as_slice(),
            "record-approach" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/record-approach.meridian"
            ).as_slice(),
            "celalen-before-reception" => include_bytes!(
                "../../../../../integration/g08-custody-rescue/linux-aarch64-gnu/celalen-before-reception.meridian"
            ).as_slice(),
            _ => panic!("Unknown Linux checkpoint {name}"),
        }
    } else {
        earned_checkpoint(name)
    };
    assert_eq!(w.save_bytes().unwrap().as_slice(), expected, "{name}");
}
#[test]
fn earned_custody_rescue_delivers_two_people_and_original_record_once() {
    use RescueAction::*;
    let mut w = crate::flight::modular::funded_passenger_world();
    for kind in [
        ModuleKind::Cabin(CabinGrade::Economy),
        ModuleKind::Cabin(CabinGrade::Economy),
        ModuleKind::Targeting(TargetingTier::Basic),
        ModuleKind::SalvageTargeting,
        ModuleKind::FuelScoops,
    ] {
        let tick = w.snapshot().tick;
        let review = w
            .review_module(ModuleAction::Purchase { kind }, tick)
            .unwrap_or_else(|e| panic!("{kind:?}: {e:?}"));
        w.prepare_module(review, tick).unwrap().commit();
    }
    journey(&mut w, SystemId::RENAS);
    w.request_refuel(w.snapshot().tick).unwrap();
    let origin = w.current_dock_context().unwrap().system();
    let reach = w.jump_reach_ly().unwrap();
    let path = crate::navigation::OriginalNavigation::bundled()
        .unwrap()
        .fewest_jumps(origin, SystemId::CEDAMAR, reach, reach)
        .unwrap();
    for station in path.into_iter().skip(1) {
        journey_to_orbital(&mut w, station, station == SystemId::CEDAMAR);
    }
    let start = w.credits_tenths().unwrap();
    checkpoint("cedamar-before-accept", &w);
    let cabin_load = w.service_snapshot().unwrap().used_tonnes;
    rescue(&mut w, Accept);
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, cabin_load + 1);
    for body in RescueBody::ALL {
        launch(&mut w);
        let actor = w
            .rescue_actors()
            .into_iter()
            .find(|a| a.body == body)
            .unwrap();
        align(&mut w, actor.pose.position);
        checkpoint(
            match body {
                RescueBody::NeriCapsule => "neri-approach",
                RescueBody::IlanCapsule => "ilan-approach",
                RescueBody::EmergencyRecord => "record-approach",
            },
            &w,
        );
        for _ in 0..2300 {
            cruise(&mut w, 0.75);
            if w.rescue_intake_ready() {
                break;
            }
        }
        assert!(w.rescue_intake_ready(), "{body:?}");
        let before = w.save_bytes().unwrap();
        assert!(
            w.publish_rescue_intake(|_| Err::<(), _>("write refused"))
                .is_err()
        );
        assert_eq!(before, w.save_bytes().unwrap());
        assert_eq!(
            w.publish_rescue_intake(|_| Ok::<_, String>(())).unwrap().0,
            body
        );
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        if body != RescueBody::EmergencyRecord {
            approach(&mut w, Vec3::new(0., 0., 2200.));
            crate::flight::missiles::tests::dock(&mut w);
            assert_eq!(w.service_snapshot().unwrap().used_tonnes, cabin_load + 1);
            eprintln!(
                "At {:?} care, tick {} visit {}",
                body,
                w.snapshot().tick,
                w.current_dock_context().unwrap().visit()
            );
            rescue(&mut w, ReceiveCapsule);
            if body == RescueBody::IlanCapsule {
                rescue(&mut w, RequestReplies);
                assert!(w.custody_rescue().unwrap().reply_is_current);
                checkpoint("cedamar-before-boarding", &w);
                rescue(&mut w, BoardBoth);
            }
        }
    }
    w.request_jump(SystemId::CELALEN, w.snapshot().tick)
        .unwrap();
    let duration = w
        .snapshot()
        .navigation
        .unwrap()
        .travel
        .unwrap()
        .remaining_ticks;
    for _ in 0..duration {
        w.step(FlightInput::default()).unwrap();
    }
    crate::flight::missiles::tests::dock(&mut w);
    checkpoint("celalen-before-reception", &w);
    let rescue_clue = |clue: &crate::unwritten_route::BaseClue| {
        clue.source_id == "l337.contract/custody-rescue"
            && clue.clue_id == "custody-rescue-family-trace"
    };
    assert!(
        w.unwritten_route_clue_progress()
            .unwrap()
            .missing
            .iter()
            .any(rescue_clue)
    );
    rescue(&mut w, ReceiveAll);
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, cabin_load);
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let journal = w.unwritten_route_clue_progress().unwrap();
    assert!(journal.earned.iter().any(rescue_clue));
    assert!(!journal.missing.iter().any(rescue_clue));
    assert_eq!(w.credits_tenths(), Some(start + 10_200));
    assert_eq!(
        w.custody_rescue().unwrap().clue,
        Some("l337.unwritten-route/clue/custody-rescue-family-trace")
    );
    assert!(
        w.review_module(ModuleAction::Rescue(ReceiveAll), w.snapshot().tick)
            .is_err()
    );
}

#[test]
fn custody_rescue_reserves_cabins_refuses_stale_replies_and_cancels_without_pay() {
    use RescueAction::*;
    let mut w = World::from_save_bytes(earned_checkpoint("cedamar-before-boarding")).unwrap();
    let snapshot = w.custody_rescue().unwrap();
    assert_eq!(snapshot.in_care, [true; 2]);
    assert!(!snapshot.reply_is_current);
    let before = w.save_bytes().unwrap();
    assert!(
        w.review_module(ModuleAction::Rescue(BoardBoth), w.snapshot().tick)
            .is_err()
    );
    for item in snapshot.cabins {
        assert!(
            w.review_module(ModuleAction::Store { item }, w.snapshot().tick)
                .is_err()
        );
        assert!(
            w.passenger_cabins()
                .unwrap()
                .iter()
                .any(|c| c.item == item && c.free_awake_places == 0)
        );
    }
    assert_eq!(w.save_bytes().unwrap(), before);
    rescue(&mut w, RequestReplies);
    assert!(w.custody_rescue().unwrap().reply_is_current);
    rescue(&mut w, BoardBoth);
    assert!(w.custody_rescue().unwrap().aboard);
    let balance = w.credits_tenths();
    let mass = w.service_snapshot().unwrap().used_tonnes;
    rescue(&mut w, ReturnSafely);
    let cold = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    let after = cold.custody_rescue().unwrap();
    assert!(after.closed && !after.paid && !after.aboard && after.clue.is_none());
    assert_eq!(cold.service_snapshot().unwrap().used_tonnes, mass - 1);
    assert_eq!(cold.credits_tenths(), balance);
    assert!(
        cold.review_module(ModuleAction::Rescue(Accept), cold.snapshot().tick)
            .is_err()
    );
}

#[test]
fn custody_rescue_damaged_original_capsule_cannot_return_after_continue() {
    let mut w = World::from_save_bytes(earned_checkpoint("neri-approach")).unwrap();
    let initial = w.rescue_actors();
    let capsule = initial
        .iter()
        .find(|a| a.body == RescueBody::NeriCapsule)
        .unwrap();
    aim_3d(&mut w, capsule.pose.position);
    for _ in 0..5 {
        let shot = w.request_fire_front_laser(w.snapshot().tick).unwrap();
        assert!(matches!(
            shot.contact,
            crate::PulseContact::RescueBody {
                body: RescueBody::NeriCapsule,
                ..
            }
        ));
        for _ in 0..crate::PULSE_COOLDOWN_TICKS {
            w.step(FlightInput::default()).unwrap();
        }
    }
    let cold = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.rescue_actors().len(), 2);
    assert!(
        cold.rescue_actors()
            .iter()
            .all(|a| a.body != RescueBody::NeriCapsule)
    );
    assert_eq!(cold.custody_rescue().unwrap().captured, [false; 3]);
}
