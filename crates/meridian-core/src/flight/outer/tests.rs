#![allow(clippy::unwrap_used)]
use super::*;
use crate::flight::equipment::tests::journey;
use crate::flight::solar::tests::{aim_3d, align_and_dock, approach_recorder_waypoint as approach};
use crate::{XyzzyAction, station_services::Command};
fn cold(w: &mut World) {
    let data = w.save_bytes().unwrap();
    let restored = World::from_save_bytes(&data).unwrap();
    assert_eq!(w.outer.entries, restored.outer.entries);
    assert_eq!(w.credits_tenths(), restored.credits_tenths());
    *w = restored;
}
fn outbound() -> World {
    let mut w = World::new_commander(234567).unwrap();
    for _ in 0..2 {
        for cmd in [Command::BuyFood, Command::SellFood] {
            w.request_station_service(cmd, w.snapshot().tick).unwrap();
        }
    }
    let r = w.review_xyzzy(XyzzyAction::Enter, 0).unwrap();
    w.prepare_xyzzy(r, 0).unwrap().commit();
    let r = w.review_xyzzy(XyzzyAction::ToggleUnlimitedFuel, 0).unwrap();
    w.prepare_xyzzy(r, 0).unwrap().commit();
    assert!(!w.xyzzy_snapshot().unwrap().unlimited_fuel);
    let port = w.expedition_ports().pop().unwrap();
    assert_eq!(port.target.system, 164);
    journey(&mut w, port.target);
    let r = w.review_expedition(true).unwrap();
    let cash = w.credits_tenths().unwrap();
    assert!(
        w.confirm_expedition(&r, None, |_| Err::<(), _>("writer".into()))
            .is_err()
    );
    assert!(!w.galactic_drive_ready());
    w.confirm_expedition(&r, None, |_| Ok(())).unwrap();
    assert!(w.galactic_drive_ready());
    assert_eq!(w.credits_tenths(), Some(cash - PRICE));
    cold(&mut w);
    w
}
#[test]
fn expedition_across_galaxies() {
    let mut w = outbound();
    for galaxy in 1..=8 {
        let port = w.expedition_ports().pop().unwrap();
        assert_eq!(port.target.galaxy, galaxy % 8);
        eprintln!("cross {:?}", port);
        journey(&mut w, port.target);
        assert!(!w.galactic_drive_ready());
        cold(&mut w);
        let account = w.commander_account.as_ref().unwrap();
        assert_eq!(
            w.xyzzy
                .historical_fuel(
                    &w,
                    w.station_markets.as_ref().unwrap(),
                    w.current_dock_context().unwrap(),
                    w.snapshot().tick,
                    account.revision()
                )
                .unwrap()
                .1,
            account.fuel_tenths()
        );
        if galaxy == 8 {
            break;
        }
        for _ in 0..32 {
            let vendor = w.expedition_ports().pop().unwrap();
            if vendor.target == w.current_dock_context().unwrap().system() {
                break;
            }
            eprintln!("journey {:?}", vendor);
            journey(&mut w, vendor.target);
            w.request_refuel(w.snapshot().tick).unwrap();
            cold(&mut w);
        }
        let r = w.review_expedition(true).unwrap();
        w.confirm_expedition(&r, None, |_| Ok(())).unwrap();
    }
}
fn tick(w: &mut World, n: usize) {
    for _ in 0..n {
        w.step(crate::FlightInput::default()).unwrap();
    }
}
fn aim(w: &mut World, s: Step) {
    if w.snapshot().mode == FlightMode::Docked {
        w.request_launch(w.snapshot().tick).unwrap();
        tick(w, 1);
    }
    w.cancel_targeting();
    if s.action == Kind::Escort {
        // Leave the approach, then recover the moving escort in real flight.
        let mut resumed = false;
        for _ in 0..32 {
            let p = w.expedition_body().unwrap().1.position;
            approach(w, p.add(Vec3::new(700., 0., -400.)));
            let n = w.outer.tracks
                [usize::from(w.field_step(w.expedition_anchor().unwrap()).unwrap().0)]
            .len();
            if n >= 60 && !resumed {
                cold(w);
                resumed = true;
            }
            if n == 120 {
                break;
            }
            tick(w, 480);
        }
        assert!(resumed);
    }
    let (id, pose) = w.expedition_body().unwrap();
    let dist = if matches!(s.action, Kind::Recover | Kind::Work) {
        100.
    } else {
        600.
    };
    let p = if id == GlassBody::UnionBison {
        pose.position.add(Vec3::new(0., 9., 0.))
    } else {
        pose.position
    };
    let small_view = id == GlassBody::UnionBison && s.action == Kind::Dispatch;
    let side = if small_view {
        pose.position.add(Vec3::new(1000., 17., 5.))
    } else {
        p.add(Vec3::new(
            if s.action == Kind::Ready && w.snapshot().position[0] < 0. {
                -650.
            } else {
                650.
            },
            0.,
            0.,
        ))
    };
    approach(w, side);
    aim_3d(w, p);
    let ray = w.expedition_anchor().unwrap().pose().unwrap();
    let contact = id
        .model()
        .mesh()
        .unwrap()
        .ray_distance(pose, ray, 1500.)
        .unwrap();
    if dist < 500. {
        approach(w, ray.position.add(ray.orientation.z.scale(contact - dist)));
    }
    let assisted = id == GlassBody::UnionBison && s.action != Kind::Escort;
    // At 640 × 360 the scanner is 191 pixels high. A sight just above
    // the hull can miss while inside the normal pixel tolerance.
    let (initial, viewport) = if small_view {
        (pose.position.add(Vec3::new(0., 17., 5.)), [640, 191])
    } else {
        (if assisted { pose.position } else { p }, [1280, 720])
    };
    aim_3d(w, initial);
    w.cancel_targeting();
    for _ in 0..16 {
        w.cycle_scanner_target(w.snapshot().tick, viewport).unwrap();
        if w.selected_orbital_target() == Some(TargetIdentity::Glass(id)) {
            if assisted {
                // Both initial broadside rays miss. Give the scanner
                // a full second to acquire the hull before opening the review.
                let mesh = id.model().mesh().unwrap();
                let ray = w.expedition_anchor().unwrap().pose().unwrap();
                assert!(mesh.ray_distance(pose, ray, 1500.).is_none());
                assert!(!w.manual_scanner_target());
                tick(w, 60);
                let ray = w.expedition_anchor().unwrap().pose().unwrap();
                assert!(mesh.ray_distance(pose, ray, 1500.).is_some());
            }
            return;
        }
    }
    panic!("missing {}", id.label());
}
fn berth(w: &mut World) {
    if w.snapshot().mode != FlightMode::Docked {
        w.cancel_targeting();
        approach(w, Vec3::new(0., 0., 12500.));
        align_and_dock(w);
    }
    let n = w.snapshot().navigation.unwrap();
    if n.fuel_units < n.fuel_capacity_units {
        w.request_refuel(w.snapshot().tick).unwrap();
    }
}
fn visit(w: &mut World, target: SystemId) {
    for _ in 0..32 {
        let from = w.snapshot().navigation.unwrap().system;
        if from == target {
            return;
        }
        berth(w);
        let to = if from.galaxy != target.galaxy {
            let v = w.expedition_ports().pop().unwrap();
            if v.target == from {
                let r = w.review_expedition(true).unwrap();
                w.confirm_expedition(&r, None, |_| Ok(())).unwrap();
                from.next_galaxy()
            } else {
                v.target
            }
        } else {
            let cat = crate::navigation::OriginalNavigation::for_galaxy(from.galaxy).unwrap();
            cat.route_via(from, target, 13., (130, 130), fuel_stop, false)
                .unwrap()[1]
        };
        w.request_launch(w.snapshot().tick).unwrap();
        tick(w, 1);
        w.request_jump(to, w.snapshot().tick).unwrap();
        tick(
            w,
            w.snapshot()
                .navigation
                .unwrap()
                .travel
                .unwrap()
                .remaining_ticks as usize,
        );
        cold(w);
    }
    panic!("unreachable {target:?}");
}
fn play(id: u8, right: bool) {
    journey_through(outbound(), id, right, 0);
}
fn journey_through(mut w: World, id: u8, right: bool, delay: usize) -> World {
    let story = &STORIES[id as usize];
    while let Some((index, s)) = w.outer.next(id) {
        eprintln!("{} {index} {}", story.id, s.text);
        let entry = w
            .mission_manager()
            .into_iter()
            .find(|r| r.id == story.id)
            .unwrap();
        assert!(entry.objective.contains(s.text));
        assert_eq!(entry.state == crate::MissionState::Active, index != 0);
        visit(&mut w, story.site(s));
        if id == 3 && index == 14 && delay > 0 {
            tick(&mut w, delay);
            cold(&mut w);
        }
        if id == 3 && index == 15 && delay == 0 {
            assert!(w.review_expedition(false).is_err());
            assert!(w.manager_entry("C05").objective.contains("Resume flight"));
            tick(&mut w, 54000);
            assert!(!w.manager_entry("C05").objective.contains("Resume flight"));
        }
        if s.space() {
            aim(&mut w, s)
        } else {
            berth(&mut w)
        }
        let history = w.expedition_anchor().and_then(|mut a| {
            a.tick -= 1;
            a.clock -= 1;
            Some((a, w.expedition_body_at(a)?))
        });
        let review = w.review_expedition(false).unwrap();
        let cash = w.credits_tenths().unwrap();
        let choice = review.choices.map(|_| right);
        if s.action == Kind::Final {
            let before = w.save_bytes().unwrap();
            assert!(
                w.confirm_expedition(&review, choice, |_| Err::<(), _>(
                    "atomic write refused".into()
                ))
                .is_err()
            );
            assert_eq!(w.save_bytes().unwrap(), before);
            assert!(!w.campaign_clue(story.clue));
        }
        w.confirm_expedition(&review, choice, |bytes| {
            World::from_save_bytes(bytes)
                .map(drop)
                .map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(w.confirm_expedition(&review, choice, |_| Ok(())).is_err());
        cold(&mut w);
        if let Some((a, actor)) = history {
            assert_eq!(w.expedition_body_at(a), Some(actor));
            if s.action == Kind::Escort {
                assert!(w.glass_blocks_motion(
                    Some(a),
                    w.station_data.as_ref().unwrap(),
                    actor.1,
                    actor.1,
                    0.0
                ));
            }
        }
        if s.action == Kind::Dispatch {
            assert_eq!(w.outer.escort_reserve(), 120 * 59);
        }
        assert_eq!(
            w.credits_tenths(),
            Some(
                cash + if s.action == Kind::Final {
                    match (id, delay, right) {
                        (3, 1.., true) => 18000,
                        (3, 1.., false) => 48000,
                        _ => story.reward,
                    }
                } else {
                    0
                }
            )
        );
    }
    assert!(
        w.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .any(|c| c.clue_id == story.clue)
    );
    assert_eq!(w.outer.tonnes(), 0);
    w
}
#[test]
fn c02_choir() {
    play(0, false);
    play(0, true)
}
#[test]
fn c03_manifest() {
    play(1, false);
    play(1, true)
}
#[test]
fn c04_voice() {
    play(2, false);
    play(2, true)
}
#[test]
fn c05_wake() {
    play(3, false);
    play(3, true)
}
#[test]
fn c06_tithe() {
    play(4, false);
    play(4, true)
}
#[test]
fn c07_current() {
    play(5, false);
    play(5, true)
}

#[test]
fn shared_expedition_career_retains_every_clue_and_rejects_missing_escort_proof() {
    let mut w = outbound();
    for id in [1, 5, 2, 0, 3, 4] {
        w = journey_through(w, id, false, if id == 3 { 54000 } else { 0 });
    }
    visit(&mut w, SystemId::AVENOR);
    berth(&mut w);
    cold(&mut w);
    for story in STORIES {
        assert!(w.campaign_obtained(story.id));
        let entry = w
            .mission_manager()
            .into_iter()
            .find(|r| r.id == story.id)
            .unwrap();
        assert_eq!(entry.state, crate::MissionState::Complete);
        assert!(entry.completed_before);
        assert_eq!(
            w.unwritten_route_clue_progress()
                .unwrap()
                .earned
                .iter()
                .filter(|c| c.clue_id == story.clue)
                .count(),
            1
        );
    }
    // Replay the earlier inline layout. Its old bytes must load without
    // claiming a second ordinary reservation for the same physical proof.
    let mut old = Writer::new();
    w.outer.encode(&mut old);
    for id in [
        crate::save::Mission::C02,
        crate::save::Mission::C03,
        crate::save::Mission::C04,
        crate::save::Mission::C05,
        crate::save::Mission::C06,
        crate::save::Mission::C07,
    ] {
        assert!(old.missions.remaining(id) < crate::save::MAX_MISSION_BYTES);
    }
    old.bytes[..8].copy_from_slice(b"MEROUT01");
    w.outer.encode_tracks(&mut old);
    let mut reader = Reader::new(&old.bytes);
    let migrated = Log::decode(&mut reader).unwrap();
    assert!(reader.finished());
    assert_eq!(migrated.tracks, w.outer.tracks);
    migrated.validate(&w).unwrap();
    assert_eq!(w.escort_budget(), w.outer.track_bytes() + 18);
    w.outer.tracks[1].pop();
    assert!(w.save_bytes().is_err());
}

#[test]
fn shattered_wake_lost_anchorage_partial_rescue() {
    let w = journey_through(outbound(), 3, true, 54000);
    assert_eq!(w.outer.spindle().1, 0);
}

#[test]
fn natanas_return_has_a_fuel_vendor_on_each_leg() {
    let cat = crate::navigation::OriginalNavigation::bundled().unwrap();
    let natanas = SystemId {
        galaxy: 0,
        system: 167,
    };
    let route = cat
        .route_via(natanas, SystemId::AVENOR, 13., (130, 130), fuel_stop, false)
        .unwrap();
    assert!(route.len() > 2);
    assert!(route.iter().copied().all(fuel_stop));
}
#[test]
fn crossing_cannot_invalidate_a_purchased_lesson() {
    use crate::NavigationTradeAction as Action;
    let mut w = outbound();
    w.request_refuel(w.snapshot().tick).unwrap();
    journey(&mut w, SystemId::AVENOR);
    w.request_refuel(w.snapshot().tick).unwrap();
    for action in [
        Action::Accept,
        Action::Plan {
            destination: SystemId::RENAS,
            commodity: crate::station_services::CommodityId::Food,
        },
    ] {
        let tick = w.snapshot().tick;
        let r = w.review_navigation_trade(action, tick).unwrap();
        w.prepare_navigation_trade(r, tick).unwrap().commit();
    }
    w.request_station_service(Command::BuyFood, w.snapshot().tick)
        .unwrap();
    assert!(w.navigation_trade.carries_lesson());
    w.request_launch(w.snapshot().tick).unwrap();
    tick(&mut w, 1);
    assert_eq!(
        w.request_jump(SystemId::AVENOR.next_galaxy(), w.snapshot().tick),
        Err(crate::navigation::NavigationError::TradeLessonAboard)
    );
    cold(&mut w);
    assert!(w.galactic_drive_ready());
}

#[test]
fn stock_reach_can_cross_a_dry_stop_but_cannot_refuel_there() {
    let cat = crate::navigation::OriginalNavigation::bundled().unwrap();
    let lasen = (0..256)
        .map(|system| SystemId { galaxy: 0, system })
        .find(|&id| cat.system(id).unwrap().name.eq_ignore_ascii_case("Lasen"))
        .unwrap();
    let navidor = SystemId {
        galaxy: 0,
        system: 164,
    };
    let path = cat
        .route_via(lasen, navidor, 9., (130, 130), fuel_stop, false)
        .unwrap();
    assert_eq!(path.len(), 3);
    assert!(!fuel_stop(path[1]));
    assert!(
        cat.route_via(SystemId::CEDAMAR, navidor, 13., (130, 130), fuel_stop, true)
            .is_ok()
    );
    assert!(
        cat.route_via(lasen, navidor, 9., (1, 130), fuel_stop, false)
            .is_err()
    );
}

#[test]
fn a_charging_drive_never_removes_a_physical_contact() {
    let mut w = outbound();
    visit(&mut w, STORIES[0].site(STORIES[0].steps[0]));
    berth(&mut w);
    if w.snapshot().mode == FlightMode::Docked {
        w.request_launch(w.snapshot().tick).unwrap();
        tick(&mut w, 1);
    }
    let before = w.glass_bodies();
    assert!(!before.is_empty());
    let from = w.snapshot().navigation.unwrap().system;
    let cat = crate::navigation::OriginalNavigation::for_galaxy(from.galaxy).unwrap();
    let dest = (0..256)
        .map(|system| SystemId { system, ..from })
        .find(|&s| s != from && cat.distance_ly(from, s).unwrap() < 6.)
        .unwrap();
    w.request_jump(dest, w.snapshot().tick).unwrap();
    cold(&mut w);
    assert!(w.expedition_anchor().is_none());
    assert_eq!(w.glass_bodies(), before);
    assert!(w.glass_blocks_motion(
        None,
        w.station_data.as_ref().unwrap(),
        before[0].1,
        before[0].1,
        0.
    ));
}
