use super::*;
use crate::flight::equipment::tests::{dock_after_arrival, journey};
use crate::flight::solar::tests::scoop_for_jump;
use crate::flight::solar::tests::{aim_3d, align_and_dock, approach_recorder_waypoint as approach};
use crate::station_services::{Command, CommodityId};
use crate::{
    GlassBody as Body, LedgerRelease as Policy, ModuleAction, navigation::SystemId as Site,
};
fn export(w: &World, name: &str) {
    if let Some(root) = std::env::var_os("MERIDIAN_GLASS_CHECKPOINTS") {
        std::fs::write(
            std::path::Path::new(&root).join(name),
            w.save_bytes().unwrap(),
        )
        .unwrap();
    }
}
fn cold(w: &mut World) {
    *w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
}
fn start() -> World {
    let mut w = World::from_save_bytes(ELIGIBLE).unwrap();
    let terms = w.review_glass_meridian().unwrap();
    w.prepare_glass_meridian(&terms)
        .unwrap()
        .publish_with(|_| Ok::<_, ()>(()))
        .unwrap();
    w.request_refuel(w.snapshot().tick).unwrap();
    for _ in 0..42 {
        w.request_station_service(
            Command::BuyCommodity(CommodityId::Minerals),
            w.snapshot().tick,
        )
        .unwrap();
    }
    journey(&mut w, Site::RENAS);
    for _ in 0..42 {
        w.request_station_service(
            Command::SellCommodity(CommodityId::Minerals),
            w.snapshot().tick,
        )
        .unwrap();
    }
    journey(&mut w, Site::AVENOR);
    let tick = w.snapshot().tick;
    let review = w
        .review_module(ModuleAction::PurchaseFuelScoops, tick)
        .unwrap();
    w.prepare_module(review, tick).unwrap().commit();
    w.request_refuel(tick).unwrap();
    jump_from_current_mode(&mut w, Site::RENAS);
    for l in [ClockLineage::Clinic, ClockLineage::Freight] {
        fly(&mut w, l);
        step(&mut w, 720);
        w.publish_glass_clock_reading(|_| Ok(())).unwrap();
    }
    cold(&mut w);
    w
}
fn body(w: &World, b: Body) -> Vec3 {
    w.glass_bodies()
        .into_iter()
        .find(|(id, _)| *id == b)
        .unwrap()
        .1
        .position
}
fn to_port(w: &mut World) {
    w.cancel_targeting();
    approach(w, Vec3::new(0., 0., 12500.));
    align_and_dock(w);
}
fn collect(w: &mut World, b: Body) {
    let p = body(w, b);
    eprintln!("collect {b:?} {p:?}");
    let detour = Vec3::new(p.x * 0.5, p.y * 0.5, 28000.);
    approach(w, detour);
    approach(w, p.add(Vec3::new(4500., 0., 0.)));
    if b == Body::Recorder {
        let mut lost = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        approach(&mut lost, p.add(Vec3::new(500., 0., 0.)));
        aim_3d(&mut lost, p);
        // A jump countdown suspends recovery but cannot make a visible
        // recorder invulnerable to a paid laser discharge.
        let from = lost.snapshot().navigation.unwrap().system;
        let chart = crate::navigation::OriginalNavigation::bundled().unwrap();
        let dest = (0..256)
            .map(|system| Site { system, ..from })
            .filter(|s| *s != from)
            .min_by(|a, b| {
                chart
                    .distance_ly(from, *a)
                    .unwrap()
                    .total_cmp(&chart.distance_ly(from, *b).unwrap())
            })
            .unwrap();
        lost.request_jump(dest, lost.snapshot().tick).unwrap();
        cold(&mut lost);
        assert!(lost.snapshot().navigation.unwrap().travel.is_some());
        for _ in 0..2 {
            let shot = lost.request_fire_front_laser(lost.snapshot().tick).unwrap();
            assert!(
                matches!(
                    shot.contact,
                    crate::PulseContact::Glass {
                        id: Body::Recorder,
                        ..
                    }
                ),
                "{:?}",
                shot.contact
            );
            step(&mut lost, 32);
            cold(&mut lost);
        }
        assert!(
            lost.glass_next_step()
                .unwrap()
                .contains("recorder destroyed")
        );
        assert!(lost.glass_bodies().iter().all(|(id, _)| *id != b));
        assert_eq!(lost.glass_protected_kg(), 0);
        assert_eq!(lost.glass_archive(), None);
    }
    aim_3d(w, p);
    let pose =
        crate::station::flight_pose(w.snapshot().position, w.snapshot().orientation).unwrap();
    let from = p.subtract(pose.orientation.apply(Vec3::new(0., -45., 55.)));
    crate::flight::solar::tests::approach_cevilis_waypoint(w, from);
    step(w, 1);

    assert!(
        w.publish_glass_progress(|_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    w.publish_glass_progress(|_| Ok(())).unwrap().unwrap();
    approach(w, detour);
    cold(w);
}
fn desk(w: &mut World, decision: Option<Policy>) {
    let mut review = w.review_glass_desk().unwrap();
    if let Some(d) = decision {
        review.choose(d);
    }
    let before = w.save_bytes().unwrap();
    assert!(
        w.confirm_glass_desk(review, |_| Err::<(), _>("disk full".into()))
            .is_err()
    );
    assert_eq!(before, w.save_bytes().unwrap());
    w.confirm_glass_desk(review, |_| Ok(())).unwrap();
    assert!(w.confirm_glass_desk(review, |_| Ok(())).is_err());
    cold(w);
}
fn to_lareria(w: &mut World) {
    to_port(w);
    w.request_refuel(w.snapshot().tick).unwrap();
    jump_from_current_mode(w, Site::NAVIDOR);
    collect(w, Body::Recorder);
    assert_eq!(w.glass_protected_kg(), 8);
    to_port(w);
    scoop_for_jump(w, 130);
    jump_from_current_mode(w, Site::ENMADAN);
    dock_after_arrival(w);
    export(w, "sorel");
    desk(w, None);
    scoop_for_jump(w, 130);
    jump_from_current_mode(w, Site::NAVIDOR);
    dock_after_arrival(w);
    scoop_for_jump(w, 130);
    jump_from_current_mode(w, Site::ENLIRIN);
    collect(w, Body::Standard);
    assert_eq!(w.glass_protected_kg(), 1008);
    to_port(w);
    scoop_for_jump(w, 130);
    jump_from_current_mode(w, Site::NAVIDOR);
    dock_after_arrival(w);
    scoop_for_jump(w, 130);
    jump_from_current_mode(w, Site::LARERIA);
}
fn work(w: &mut World, b: Body) {
    let p = body(w, b);
    eprintln!("work {b:?}");
    w.cancel_targeting();
    let offset = if b == Body::Cradle {
        Vec3::new(650., 0., 350.)
    } else {
        Vec3::new(0., 0., 132.)
    };
    approach(w, p.add(Vec3::new(0., 0., 600.)));
    approach(w, p.add(offset));
    aim_3d(w, p);
    for _ in 0..50 {
        w.cycle_scanner_target(w.snapshot().tick, [1280, 720])
            .unwrap();
        if w.selected_orbital_target() == Some(TargetIdentity::Glass(b)) {
            break;
        }
    }
    assert_eq!(w.selected_orbital_target(), Some(TargetIdentity::Glass(b)));
    w.operate_glass(|_| Ok(())).unwrap();
    w.operate_glass(|_| Ok(())).unwrap();
}
#[test]
fn glass_meridian_both_archives_pay_once_and_retain_the_original_chain() {
    let mut w = start();
    let row = |w: &World| {
        w.mission_manager()
            .into_iter()
            .find(|r| r.id == "C01")
            .unwrap()
    };
    assert_eq!(row(&w).state, crate::MissionState::Active);
    to_lareria(&mut w);
    assert!(row(&w).objective.contains("Lareria"));
    for b in [Body::Inner, Body::Middle, Body::Outer] {
        work(&mut w, b);
        if b == Body::Inner {
            step(&mut w, 600);
            w.request_flight_view(FlightView::Rear, w.snapshot().tick)
                .unwrap();
            w.request_flight_view(FlightView::Front, w.snapshot().tick)
                .unwrap();
            step(&mut w, 1);
            cold(&mut w);
            assert!(w.glass_guidance().unwrap().contains("10.0/20"));
            work(&mut w, b);
            step(&mut w, 600);
        } else {
            step(&mut w, 1200);
        }
        w.publish_glass_progress(|_| Ok(())).unwrap();
        cold(&mut w);
        w.cancel_targeting();
        let clear = body(&w, b).add(Vec3::new(0., 0., 650.));
        approach(&mut w, clear);
    }
    assert_eq!(w.glass_protected_kg(), 8);
    export(&w, "relays");
    check_reserve(World::from_save_bytes(&w.save_bytes().unwrap()).unwrap());
    work(&mut w, Body::Cradle);
    cold(&mut w);
    escort(&mut w, Body::Tender);
    to_port(&mut w);
    w.request_refuel(w.snapshot().tick).unwrap();
    journey(&mut w, Site::RENAS);
    journey(&mut w, Site::AVENOR);
    export(&w, "venn");
    let arrived = w.save_bytes().unwrap();
    for choice in [Policy::Public, Policy::Arbitration] {
        let mut w = World::from_save_bytes(&arrived).unwrap();
        let opening = w.credits_tenths().unwrap();
        desk(&mut w, Some(choice));
        assert_eq!(w.credits_tenths(), Some(opening));
        assert_eq!(w.glass_protected_kg(), 8);
        desk(&mut w, None);
        assert_eq!(w.glass_archive(), Some(choice));
        assert_eq!(row(&w).state, crate::MissionState::Complete);
        assert!(row(&w).objective.contains("4,800 CR"));
        assert_eq!(
            w.unwritten_route_clue_progress()
                .unwrap()
                .earned
                .iter()
                .filter(|c| c.clue_id == "meridian-offset")
                .count(),
            1
        );
        assert_eq!(w.credits_tenths(), Some(opening + 48000));
        assert_eq!(w.glass_protected_kg(), 0);
        assert!(w.review_glass_desk().is_err());
    }
}

fn lose_tender(w: &mut World, id: Body) {
    w.cancel_targeting();
    step(w, 235);
    for _ in 0..350 {
        if w.glass_bodies().iter().all(|(b, _)| *b != id) {
            cold(w);
            return;
        }
        let target = body(w, id);
        aim_3d(w, target);
        match w.request_fire_front_laser(w.snapshot().tick) {
            Ok(shot) if matches!(shot.contact, crate::PulseContact::Clear) => {}
            Ok(shot) => assert!(
                matches!(shot.contact,crate::PulseContact::Glass{id:b,..} if b==id),
                "{:?} at {target:?}",
                shot.contact
            ),
            Err(
                crate::FireError::Overheated
                | crate::FireError::InsufficientEnergy
                | crate::FireError::CoolingDown,
            ) => {}
            e => panic!("{e:?}"),
        }
        step(w, 32);
    }
    panic!("tender still present");
}

fn escort(w: &mut World, id: Body) {
    w.cancel_targeting();
    for _ in 0..18000 {
        if w.glass_bodies().is_empty() {
            break;
        }
        let p = body(w, id);
        let s = w.snapshot();
        let pose = crate::station::flight_pose(s.position, s.orientation).unwrap();
        let delta = pose
            .orientation
            .inverse_coordinates(p.add(Vec3::new(550., 0., 350.)).subtract(pose.position));
        let speed = if delta.z < delta.length() * 0.995 {
            0.
        } else {
            (delta.length() * 0.6).sqrt().min(34.) as f32
        };
        w.step(FlightInput {
            pitch: (delta.y.atan2(delta.x.hypot(delta.z)) / (0.7 / 60.)).clamp(-1., 1.) as f32,
            yaw: (delta.x.atan2(delta.z) / (0.65 / 60.)).clamp(-1., 1.) as f32,
            throttle: ((speed - s.speed) / (9.1 / 60.)).clamp(-1., 1.),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(w.snapshot().motion_refusal, None);
    }
    assert!(w.glass_bodies().is_empty(), "{:?}", w.glass_guidance());
    cold(w);
}

fn check_reserve(mut w: World) {
    let cash = w.credits_tenths();
    work(&mut w, Body::Cradle);
    lose_tender(&mut w, Body::Tender);
    assert!(w.glass_bodies().iter().all(|(id, _)| *id != Body::Tender));
    assert!(w.glass_bodies().iter().any(|(id, _)| *id == Body::Reserve));
    work(&mut w, Body::Cradle);
    cold(&mut w);
    let mut retry = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    escort(&mut retry, Body::Reserve);
    assert!(
        retry
            .glass_next_step()
            .unwrap()
            .contains("Return via Renas")
    );
    assert_eq!(retry.credits_tenths(), cash);
    lose_tender(&mut w, Body::Reserve);
    assert!(
        w.glass_next_step()
            .unwrap()
            .contains("Both registered crews")
    );
    assert!(w.operate_glass(|_| Ok(())).is_err());
    assert_eq!(w.credits_tenths(), cash);
    assert_eq!(w.glass_archive(), None);
}
