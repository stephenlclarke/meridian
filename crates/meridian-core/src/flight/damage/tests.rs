//! Pure replay and whole World refusal cases. Authored UNRUN in the source-only lane.
use super::*;
use crate::save::MAX_SAVE_BYTES;

#[test]
fn wide_shield_grade_changes_replay_with_damage_recharge_and_berth_without_reset() {
    let effects = [
        (0, 0, 1, Effect::ShieldFit(ShieldGrade::AdvancedII)),
        (
            1,
            1,
            1,
            Effect::Hit {
                front: true,
                damage: 16_000,
            },
        ),
        (
            1,
            2,
            0,
            Effect::Hit {
                front: false,
                damage: 1_500,
            },
        ),
        (11, 0, 1, Effect::ShieldFit(ShieldGrade::Elite)),
        (
            12,
            2,
            1,
            Effect::Hit {
                front: true,
                damage: 1_500,
            },
        ),
    ];
    let state = ok(replay(&effects, 12));
    assert_eq!(state.shields.grade(), ShieldGrade::Elite);
    // At 11 the old banks are 191030/205530 of 207000. Scale by exactly 4/3,
    // round to nearest hundredth, then add one recharge tick and damage the front.
    assert_eq!(state.shields.amounts(), [253_210, 274_043]);
    assert_eq!(state.pulse, PulseResources::default());
    let mut docked = effects.to_vec();
    docked.push((13, 0, 0, Effect::Berth));
    let state = ok(replay(&docked, 13));
    assert_eq!(state.shields.amounts(), [276_000; 2]);
    assert_eq!(state.shields.grade(), ShieldGrade::Elite);
}
fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|e| panic!("unexpected refusal: {e:?}"))
}
#[test]
fn interleaved_missile_emissions_leave_each_weapon_slot_and_later_missile_pending() {
    // Component sequence only. No World receipt or successful launch is synthesized.
    let mut missiles = [(1, 5), (3, 7), (4, 7), (6, 11)].into_iter().peekable();
    assert_eq!(merge_missile_emissions(&mut missiles, 1, 5), Ok(2));
    assert_eq!(missiles.peek(), Some(&(3, 7)));
    assert_eq!(merge_missile_emissions(&mut missiles, 3, 7), Ok(5));
    assert_eq!(missiles.peek(), Some(&(6, 11)));
    assert_eq!(merge_missile_emissions(&mut missiles, 6, 11), Ok(7));
    assert_eq!(missiles.next(), None);
    assert_eq!(merge_missile_emissions(&mut missiles, 8, 12), Ok(8));
}
#[test]
fn duplicate_missing_and_future_missile_emissions_refuse_before_consuming_the_bad_receipt() {
    for (receipts, rejected) in [
        (vec![(1, 9), (1, 9)], (1, 9)),
        (vec![(2, 9)], (2, 9)),
        (vec![(1, 11)], (1, 11)),
    ] {
        let mut missiles = receipts.into_iter().peekable();
        assert_eq!(merge_missile_emissions(&mut missiles, 1, 10), Err(INVALID));
        assert_eq!(missiles.peek(), Some(&rejected));
    }
}
#[test]
fn incoming_missile_then_pulse_share_facing_shields_and_actual_energy_once() {
    let events = [
        (
            1,
            1,
            1,
            Effect::Hit {
                front: true,
                damage: 16000,
            },
        ),
        (
            1,
            1,
            2,
            Effect::Hit {
                front: true,
                damage: 16000,
            },
        ),
        (
            1,
            2,
            0,
            Effect::Hit {
                front: true,
                damage: 1500,
            },
        ),
        (
            1,
            3,
            0,
            Effect::Laser(crate::OrdinaryWeapon::FrontPulseLaser),
        ),
    ];
    let actual = ok(replay(&events, 1));
    let mut expected = PulseResources::default();
    expected.damage_energy(3500);
    expected = ok(expected.prepare_discharge());
    assert_eq!(actual.pulse, expected);
    assert_eq!(actual.shields.amounts(), [0, 30000]);
    assert_eq!(actual.shields.grade(), ShieldGrade::Basic);
    let after = ok(replay(&events, 19));
    let mut expected = actual;
    advance(&mut expected, 18);
    assert_eq!(after, expected);
}
#[test]
fn rear_damage_and_true_berth_reset_are_exact_with_retained_weapon_cooldown() {
    let events = [
        (
            1,
            1,
            1,
            Effect::Hit {
                front: false,
                damage: 16000,
            },
        ),
        (
            1,
            2,
            0,
            Effect::Hit {
                front: false,
                damage: 1500,
            },
        ),
        (
            1,
            3,
            0,
            Effect::Laser(crate::OrdinaryWeapon::FrontPulseLaser),
        ),
        (2, 0, 0, Effect::Berth),
    ];
    let actual = ok(replay(&events, 2));
    assert_eq!(actual.shields.amounts(), [30000; 2]);
    let mut expected = ok(PulseResources::default().prepare_discharge());
    expected.replay_advance(1);
    expected.replay_berth(crate::ENERGY_CAPACITY_HUNDREDTHS);
    assert_eq!(actual.pulse, expected);
    assert!(actual.pulse.prepare_discharge().is_err());
}
#[test]
fn elapsed_resource_replay_matches_fixed_ticks_on_both_hulls() {
    use crate::flight::weapons::{ENERGY_CAPACITY_HUNDREDTHS, MEDUSA_ENERGY};

    for capacity in [ENERGY_CAPACITY_HUNDREDTHS, MEDUSA_ENERGY] {
        let mut full = Pools::default();
        full.pulse.replay_berth(capacity);
        let mut damaged = full;
        damaged.pulse = ok(damaged
            .pulse
            .prepare_laser_discharge(crate::OrdinaryWeapon::FrontBeamLaser));
        damaged.pulse.damage_energy(capacity - 201);
        damaged.shields.refit(ShieldGrade::AdvancedII);
        assert_eq!(damaged.shields.absorb(true, 16_000), 16_000);
        assert_eq!(damaged.shields.absorb(false, 1_500), 1_500);

        for opening in [full, damaged] {
            for rate in [7, 14, 21, 28] {
                for start in [0, 1, 59, 61] {
                    for elapsed in [0, 1, 5, 6, 18, 255, 10_000] {
                        for berth in [false, true].into_iter().filter(|b| !b || elapsed != 0) {
                            compare_fixed_resource_ticks(
                                opening, capacity, rate, start, elapsed, berth,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn compare_fixed_resource_ticks(
    opening: Pools,
    capacity: u16,
    rate: u16,
    start: u64,
    elapsed: u64,
    berth: bool,
) {
    use crate::FlightMode;
    use crate::flight::weapons::MEDUSA_ENERGY;
    let medusa = capacity == MEDUSA_ENERGY;
    let medusa_per_second = u64::from(rate / 7) * 470;
    let mut fixed = opening;
    for tick in start..start + elapsed {
        let docking = berth && tick + 1 == start + elapsed;
        let next = if docking {
            FlightMode::Docked
        } else {
            FlightMode::Flight
        };
        let recharge = if medusa {
            ((tick + 1) * medusa_per_second / 60 - tick * medusa_per_second / 60) as u16
        } else {
            rate
        };
        fixed
            .pulse
            .advance(FlightMode::Flight, next, || recharge, capacity);
        if docking {
            fixed.shields.fill();
        } else {
            fixed.shields.advance_for_hull(tick, 1, medusa);
        }
    }

    let mut replayed = opening;
    ok(advance_with_rate(
        &mut replayed,
        start,
        elapsed,
        rate,
        capacity,
    ));
    if berth {
        replayed.pulse.replay_berth(capacity);
        replayed.shields.fill();
    }
    assert_eq!(
        replayed, fixed,
        "capacity {capacity}, rate {rate}, start {start}, elapsed {elapsed}, berth {berth}"
    );
}

#[test]
fn docked_resource_clock_cannot_advance_after_the_last_physical_berth() {
    use crate::FlightMode;
    use crate::flight::missiles::tests::dock;
    use crate::flight::persistence::{combat_save_len, pulse_save_start};
    use crate::flight::practice::tests::{launch, step};
    use crate::navigation::SystemId;

    let mut world = ok(World::new_commander(7806));
    assert_eq!(world.combat.physical_tick(), 0);
    launch(&mut world);
    ok(world.request_jump(SystemId::RENAS, world.snapshot().tick));
    for _ in 0..crate::navigation::BASIC_SPOOL_TICKS {
        step(&mut world, 1);
    }
    dock(&mut world);
    let berth_clock = world.combat.physical_tick();
    assert!(berth_clock > 0);
    let dock_tick = world.snapshot().tick;
    step(&mut world, 3);
    assert_eq!(world.snapshot().mode, FlightMode::Docked);
    assert_eq!(world.snapshot().tick, dock_tick + 3);
    assert_eq!(world.combat.physical_tick(), berth_clock);

    let before = ok(world.save_bytes());
    let restored = ok(World::decode_saved_world(&before));
    assert_eq!(restored.combat.physical_tick(), berth_clock);
    let combat_start = pulse_save_start(&world, &before) - combat_save_len(&world);
    let clock_start = combat_start + 2 * size_of::<u64>();
    let clock_end = clock_start + size_of::<u64>();
    assert_eq!(&before[clock_start..clock_end], &berth_clock.to_le_bytes());

    // Advance only the stored physical clock. At berth the pools are full and
    // an elapsed replay would otherwise leave those numeric values unchanged.
    let mut altered = before.clone();
    altered[clock_start..clock_end].copy_from_slice(&(berth_clock + 1).to_le_bytes());
    let end = altered.len() - size_of::<u64>();
    let digest = crate::save::checksum(&altered[..end]);
    altered[end..].copy_from_slice(&digest.to_le_bytes());
    assert_eq!(world.restore_bytes(&altered), Err(INVALID));
    assert_eq!(ok(world.save_bytes()), before);
}

#[test]
fn hull_overkill_is_saturating_and_npc_cannot_emit_a_new_hit_on_dead_player() {
    let mut events = Vec::new();
    for sequence in 0..5 {
        events.push((
            1,
            1,
            sequence,
            Effect::Hit {
                front: true,
                damage: 16000,
            },
        ));
    }
    let dead = ok(replay(&events, 1));
    assert!(!dead.pulse.alive());
    assert_eq!(replay(&events, 2), Err(INVALID));
    let mut later_berth = events.clone();
    later_berth.push((2, 0, 0, Effect::Berth));
    assert_eq!(replay(&later_berth, 2), Err(INVALID));
    events.push((
        1,
        2,
        0,
        Effect::Hit {
            front: true,
            damage: 1500,
        },
    ));
    assert!(replay(&events, 1).is_err());
}
#[test]
fn simultaneous_fatal_patrol_volley_is_one_firing_phase() {
    let mut hits = vec![(
        1,
        1,
        0,
        Effect::Hit {
            front: true,
            damage: 65535,
        },
    )];
    for index in 0..3 {
        hits.push((
            1,
            2,
            index,
            Effect::Hit {
                front: true,
                damage: 1500,
            },
        ));
    }
    assert!(!ok(replay(&hits, 1)).pulse.alive());
    hits.last_mut().unwrap_or_else(|| panic!("volley")).0 = 2;
    assert_eq!(replay(&hits, 2), Err(INVALID));
}

#[test]
fn solar_death_freezes_the_last_physical_tick() {
    let events = [(4, 4, 0, Effect::SolarFatal)];
    assert!(!ok(replay(&events, 4)).pulse.alive());
    assert_eq!(replay(&events, 5), Err(INVALID));
}

#[test]
fn huge_elapsed_clock_is_saturating_without_per_tick_replay_and_bad_cadence_refuses() {
    let events = [(
        1,
        3,
        0,
        Effect::Laser(crate::OrdinaryWeapon::FrontPulseLaser),
    )];
    assert_eq!(
        ok(replay(&events, u64::MAX)).pulse,
        PulseResources::default()
    );
    let bad = [
        (
            1,
            3,
            0,
            Effect::Laser(crate::OrdinaryWeapon::FrontPulseLaser),
        ),
        (
            18,
            3,
            0,
            Effect::Laser(crate::OrdinaryWeapon::FrontPulseLaser),
        ),
    ];
    assert!(replay(&bad, 18).is_err());
    assert!(replay(&events, 0).is_err());
}
#[test]
fn missing_spend_or_unbound_lower_energy_cannot_borrow_an_unrelated_hit() {
    let mut world = ok(World::new_commander(19001));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::practice::tests::aim_at(
        &mut world,
        crate::docking::Vec3::new(0.0, 0.0, 20000.0),
    );
    ok(world.request_fire_front_pulse(world.snapshot().tick));
    let good = ok(world.save_bytes());
    let mut bad = ok(World::from_save_bytes(&good));
    bad.damage = State::fresh();
    let corrupt = ok(bad.unchecked_test_save());
    assert!(world.restore_bytes(&corrupt).is_err());
    assert_eq!(ok(world.save_bytes()), good);
    let mut bad = ok(World::from_save_bytes(&good));
    bad.pulse.damage_energy(1);
    assert!(World::from_save_bytes(&ok(bad.unchecked_test_save())).is_err());
}
#[test]
fn exact_byte_budget_refuses_coupled_fire_before_resources_receipts_or_legal_change() {
    let mut world = ok(World::new_commander(19002));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    // Source-level boundary fixture: do not claim this synthetic saturated journal is a
    // playable or semantically valid save. It exercises pre-publication capacity only.
    world.damage.events = Arc::new(vec![
        Event {
            clock: 1,
            kind: Kind::Pulse
        };
        MAX_EVENTS - RETURN_ENTRIES
    ]);
    let resources = world.flight_resources_snapshot();
    let combat = world.combat;
    let traffic = world.traffic.clone();
    let markets = world.service_snapshot();
    let legal = world.legal_value();
    assert_eq!(
        world.request_fire_front_pulse(world.snapshot().tick),
        Err(FireError::SequenceExhausted)
    );
    assert_eq!(world.flight_resources_snapshot(), resources);
    assert_eq!(world.combat, combat);
    assert_eq!(world.traffic, traffic);
    assert_eq!(world.service_snapshot(), markets);
    assert_eq!(world.legal_value(), legal);
    let docked = ok(world
        .damage
        .step(FlightMode::Flight, FlightMode::Docked, 10, true, false));
    assert_eq!(docked.events.len(), MAX_EVENTS - 2);
    let launched = ok(docked.append(11, Kind::EcmLocalFlight));
    let home = ok(launched.append(12, Kind::Berth));
    assert_eq!(home.events.len(), MAX_EVENTS);
    assert_eq!(home.berth_clock(3), Some(12));
    assert_eq!(docked.berth_clock(2), Some(10));
}
#[test]
fn trade_flight_preserves_all_return_space_when_firing() {
    let mut world = ok(World::new_commander(19004));
    let review = ok(world.review_navigation_trade(crate::NavigationTradeAction::Accept, 0));
    ok(world.prepare_navigation_trade(review, 0)).commit();
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::practice::tests::aim_at(
        &mut world,
        crate::docking::Vec3::new(0.0, 0.0, 20000.0),
    );
    pad_shared_record(&mut world, crate::flight::warrant::RETURN_SAVE_HEADROOM);
    let before = ok(world.encoded_current_size());
    ok(world.request_fire_front_pulse(world.snapshot().tick));
    assert_eq!(ok(world.encoded_current_size()), before);
}

#[test]
fn discharge_history_crosses_the_old_byte_and_compact_count_limits() {
    let mut world = ok(World::new_commander(19003));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::practice::tests::aim_at(
        &mut world,
        crate::docking::Vec3::new(0.0, 0.0, 20000.0),
    );
    let base = ok(world.encoded_current_size());
    // Codec boundary only. Long genuine firefights are covered by the patrol test.
    world.damage.events = Arc::new(vec![
        Event {
            clock: 1,
            kind: Kind::Pulse
        };
        usize::from(EXTENDED_COUNT) - 1
    ]);
    ok(world.request_fire_front_pulse(world.snapshot().tick));
    assert_eq!(ok(world.encoded_current_size()), base);
    let mut w = Writer::new();
    world.damage.encode(&mut w);
    assert!(w.bytes.len() > MAX_SAVE_BYTES);
    let mut r = Reader::new(&w.bytes);
    assert_eq!(
        ok(State::decode(&mut r, crate::save::SAVE_VERSION)),
        world.damage
    );
    assert!(r.finished());
    let mined = ok(world.damage.mining(12345, 0));
    ok(world.check_mining_capacity(&world.mining, &mined));
    let mut full = mined.clone();
    full.combat_padding = crate::save::MAX_COMBAT_HISTORY_BYTES;
    assert_eq!(
        world.check_mining_capacity(&world.mining, &full),
        Err(SaveError::TooLarge)
    );
    let docked = ok(mined.append(23456, Kind::Berth));
    let mut bytes = Writer::new();
    docked.encode(&mut bytes);
    let loaded = ok(State::decode(
        &mut Reader::new(&bytes.bytes),
        crate::save::SAVE_VERSION,
    ));
    assert_eq!(loaded.berth_clock(2), Some(23456));
    assert_eq!(loaded.berth_clock(3), None);
    w.bytes[3..7].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(State::decode(&mut Reader::new(&w.bytes), crate::save::SAVE_VERSION).is_err());
}
#[test]
fn near_capacity_off_route_jump_uses_the_space_from_its_cancelled_route() {
    use crate::navigation::{NavigationError, SystemId};

    let mut world = ok(World::new_commander(12006));
    let alternatives = ok(world.route_alternatives(SystemId::RENAS));
    let plan = &alternatives[0].plan;
    ok(world.prepare_navigation_route(Some(plan), 0)).commit();
    crate::flight::practice::tests::launch(&mut world);
    let tick = world.snapshot().tick;
    pad_shared_record(&mut world, 20);
    let remaining = MAX_SAVE_BYTES - ok(world.encoded_current_size());
    assert!((20..29).contains(&remaining));

    assert_eq!(
        world.request_jump(SystemId::RENAS, tick),
        Err(NavigationError::SequenceExhausted)
    );
    assert!(world.active_route_progress().is_some());
    assert!(
        world
            .snapshot()
            .navigation
            .unwrap_or_else(|| panic!("navigation"))
            .travel
            .is_none()
    );
    ok(world.request_jump(SystemId::NAVIDOR, tick));
    assert!(world.active_route_progress().is_none());
    assert!(ok(world.encoded_current_size()) <= MAX_SAVE_BYTES);
}

pub(in crate::flight) fn pad_shared_record(world: &mut World, room: usize) {
    let padding = MAX_SAVE_BYTES - ok(world.encoded_current_size()) - room;
    world.damage.ordinary_padding += padding;
    assert_eq!(MAX_SAVE_BYTES - ok(world.encoded_current_size()), room);
}

#[test]
fn near_capacity_off_route_jump_preserves_the_route_if_the_spool_cannot_fit() {
    use crate::flight::NavigationTradeAction;
    use crate::navigation::{NavigationError, SystemId};
    use crate::station_services::{Command, CommodityId};

    let mut world = ok(World::new_commander(12007));
    for action in [
        NavigationTradeAction::Accept,
        NavigationTradeAction::Plan {
            destination: SystemId::RENAS,
            commodity: CommodityId::Food,
        },
    ] {
        let review = ok(world.review_navigation_trade(action, world.snapshot().tick));
        ok(world.step(crate::FlightInput::default()));
        let tick = world.snapshot().tick;
        ok(world.prepare_navigation_trade(review, tick)).commit();
    }
    let tick = world.snapshot().tick;
    ok(world.request_station_service(Command::BuyCommodity(CommodityId::Food), tick));
    let alternatives = ok(world.route_alternatives(SystemId::RENAS));
    ok(world.prepare_navigation_route(Some(&alternatives[0].plan), tick)).commit();
    crate::flight::practice::tests::launch(&mut world);
    let original = world.damage.ordinary_padding;
    // Even cancelling the route cannot fit the pending jump at zero free bytes.
    pad_shared_record(&mut world, 0);
    let before = ok(world.unchecked_test_save());
    let tick = world.snapshot().tick;
    assert_eq!(
        world.request_jump(SystemId::NAVIDOR, tick),
        Err(NavigationError::SequenceExhausted)
    );
    assert!(world.active_route_progress().is_some());
    assert_eq!(ok(world.unchecked_test_save()), before);
    // With twenty free bytes the cancelled route makes enough room for the
    // jump. The T04 journey receipt has its own reservation.
    world.damage.ordinary_padding = original;
    pad_shared_record(&mut world, 20);
    ok(world.request_jump(SystemId::NAVIDOR, tick));
    assert!(world.active_route_progress().is_none());
}

#[test]
fn near_capacity_jump_accounts_for_mining_expiry_and_practice_retirement() {
    use crate::flight::practice::tests::{consent, launch};
    use crate::navigation::{BASIC_SPOOL_TICKS, CompletedJump, NavigationError, SystemId};

    let mut practice = ok(World::new_commander(611));
    consent(&mut practice);
    launch(&mut practice);
    assert!(
        practice
            .practice
            .is_some_and(|range| range.has_live_beacons())
    );
    let mining = crate::flight::mining::tests::with_depleted_asteroid();
    for mut world in [practice, mining] {
        let growth = if world.practice.is_some() {
            crate::flight::NavigationState::PENDING_PAYLOAD_BYTES
        } else {
            CompletedJump::ENCODED_SIZE + 2 * size_of::<u64>()
        };
        let original = world.damage.ordinary_padding;
        pad_shared_record(&mut world, growth - 1);
        let tick = world.snapshot().tick;
        let before = ok(world.unchecked_test_save());
        assert_eq!(
            world.request_jump(SystemId::RENAS, tick),
            Err(NavigationError::SequenceExhausted)
        );
        assert_eq!(ok(world.unchecked_test_save()), before);

        // Give this same boundary fixture room for the mandatory receipt. Its
        // synthetic padding is removed before checking the actual recorded arrival.
        world.damage.ordinary_padding -= 1;
        ok(world.request_jump(SystemId::RENAS, tick));
        for _ in 0..BASIC_SPOOL_TICKS {
            ok(world.step(crate::FlightInput::default()));
        }
        assert!(ok(world.encoded_current_size()) <= MAX_SAVE_BYTES);
        world.damage.ordinary_padding = original;
        assert!(
            world.mining.expiry_receipts().next().is_some()
                || world
                    .practice
                    .is_some_and(|range| range.missile_retired_at(world.snapshot().tick))
        );
        ok(world.save_bytes());
    }
}

#[test]
fn near_capacity_jump_credits_the_beacon_lock_released_on_arrival() {
    use crate::flight::practice::tests::{consent, launch};
    use crate::navigation::{BASIC_SPOOL_TICKS, SystemId};

    let mut world = ok(World::new_commander(611));
    consent(&mut world);
    launch(&mut world);
    let target = world
        .practice_snapshot()
        .and_then(|practice| practice.beacons)
        .unwrap_or_else(|| panic!("live practice beacons"))[0]
        .id;
    let tick = world.snapshot().tick;
    ok(world.request_missile_lock(Some(target), tick));

    let original = world.damage.ordinary_padding;
    let room = crate::flight::NavigationState::PENDING_PAYLOAD_BYTES;
    pad_shared_record(&mut world, room);

    ok(world.request_jump(SystemId::RENAS, tick));
    assert_eq!(MAX_SAVE_BYTES - ok(world.encoded_current_size()), 0);

    // Preflight a discharge candidate that invalidates its lock. Removing the
    // 18-byte lock releases all 18 bytes even after a pulse. T02 pays for its own retirement.
    let mut damage = world.damage.clone();
    Arc::make_mut(&mut damage.events).push(Event {
        clock: 1,
        kind: Kind::Pulse,
    });
    let mut missiles = world.missiles.clone();
    world.clear_missing_missile_lock(&mut missiles, &world.traffic, world.practice, false);
    assert_eq!(
        world
            .check_fire_combat_capacity(
                &world.traffic,
                &damage,
                &world.combat,
                &world.pulse,
                &missiles,
                world.practice,
            )
            .map(|(ordinary, _)| ordinary),
        Ok(18)
    );

    for _ in 0..BASIC_SPOOL_TICKS {
        ok(world.step(crate::FlightInput::default()));
    }
    assert_eq!(world.missile_snapshot().and_then(|m| m.lock), None);
    world.damage.ordinary_padding = original;
    assert_eq!(
        world
            .snapshot()
            .navigation
            .map(|navigation| navigation.system),
        Some(SystemId::RENAS)
    );
    ok(world.save_bytes());
}

#[test]
fn near_capacity_jump_refuses_a_new_npc_lock_without_spending_the_arrival_reserve() {
    use crate::flight::practice::tests::launch;
    use crate::navigation::{BASIC_SPOOL_TICKS, SystemId};

    let mut world = ok(World::new_commander(12005));
    launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::missiles::tests::fly_axis(&mut world, 0, -600.0, 10.0);
    let trader = loop {
        if let Some(trader) = world.traffic_snapshot().and_then(|traffic| {
            traffic
                .actors
                .into_iter()
                .find(|actor| actor.population == crate::traffic::Population::Trader)
        }) {
            break trader.id;
        }
        assert!(world.snapshot().tick < 3000, "trader should launch");
        ok(world.step(crate::FlightInput::default()));
    };
    let tick = world.snapshot().tick;
    ok(world.request_jump(SystemId::RENAS, tick));
    let original = world.damage.ordinary_padding;
    pad_shared_record(&mut world, 0);
    let before = ok(world.unchecked_test_save());
    assert_eq!(
        world.request_npc_missile_lock(Some(trader), tick),
        Err(crate::MissileError::SequenceExhausted)
    );
    assert_eq!(ok(world.unchecked_test_save()), before);
    for _ in 0..BASIC_SPOOL_TICKS {
        ok(world.step(crate::FlightInput::default()));
    }
    world.damage.ordinary_padding = original;
    assert_eq!(
        world
            .snapshot()
            .navigation
            .map(|navigation| navigation.system),
        Some(SystemId::RENAS)
    );
    ok(world.save_bytes());
}

#[test]
fn full_ordinary_record_allows_atomic_native_npc_fire() {
    let mut world = ok(World::new_commander(12001));
    ok(world.request_station_service(crate::station_services::Command::BuyFood, 0));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::missiles::tests::fly_axis(&mut world, 0, -600.0, 10.0);
    let mut contacted = false;
    for _ in 0..24000 {
        ok(world.step(crate::FlightInput::default()));
        if world
            .traffic_snapshot()
            .is_some_and(|s| s.last_player_hit.is_some())
        {
            contacted = true;
            break;
        }
    }
    assert!(contacted);
    let actual_valid_save = ok(world.save_bytes());
    // Model the last usable combat byte without allocating a 128 MiB fixture.
    let mut full = ok(World::from_save_bytes(&actual_valid_save));
    full.damage.combat_padding =
        crate::save::MAX_COMBAT_HISTORY_BYTES - full.damage.combat_budget(&full.traffic) - 9;
    let mut control = ok(World::from_save_bytes(&actual_valid_save));
    let original = full.traffic.player_hits().len();
    for _ in 0..180 {
        ok(full.step(crate::FlightInput::default()));
        ok(control.step(crate::FlightInput::default()));
        if control.traffic.player_hits().len() > original {
            break;
        }
    }
    assert!(control.traffic.player_hits().len() > original);
    assert_eq!(control.snapshot().tick, full.snapshot().tick);
    assert_eq!(full.traffic.player_hits().len(), original);
    assert_ne!(full.combat_snapshot(), control.combat_snapshot());
    let shooter = control.traffic.player_hits()[original].attacker;
    let energy = |w: &World| {
        ok(w.traffic_snapshot().ok_or(()))
            .actors
            .into_iter()
            .find(|a| a.id == shooter)
            .map(|a| a.energy_hundredths)
    };
    assert!(energy(&full) > energy(&control));
    full.damage.combat_padding = 0;
    ok(World::from_save_bytes(&ok(full.save_bytes())));
    pad_shared_record(&mut world, 0);
    let count = world.traffic.player_hits().len();
    let credits = world.credits_tenths();
    for _ in 0..180 {
        ok(world.step(crate::FlightInput::default()));
        if world.traffic.player_hits().len() > count {
            break;
        }
    }
    assert!(world.traffic.player_hits().len() > count);
    assert_eq!(ok(world.encoded_current_size()), MAX_SAVE_BYTES);
    assert_eq!(world.credits_tenths(), credits);
    world.damage.ordinary_padding = 0;
    let cold = ok(World::from_save_bytes(&ok(world.save_bytes())));
    assert_eq!(cold.traffic, world.traffic);
    assert_eq!(cold.damage, world.damage);
}

#[test]
fn exact_pool_replay_refuses_a_journal_spend_shifted_before_its_actual_impact() {
    let mut world = ok(World::new_commander(1471));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::practice::tests::aim_at(
        &mut world,
        crate::docking::Vec3::new(70.0, 0.0, 136.32),
    );
    ok(world.request_fire_front_pulse(world.snapshot().tick));
    let hit = world
        .combat
        .last_impact()
        .unwrap_or_else(|| panic!("missing real station hit"));
    assert_eq!(hit.target, OrdinaryTarget::MainStation);
    assert_eq!(hit.physical_tick, world.combat.physical_tick());
    let good = ok(world.save_bytes());
    let mut forged = ok(World::from_save_bytes(&good));
    let events = Arc::make_mut(&mut forged.damage.events);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        Event {
            clock: hit.physical_tick,
            kind: Kind::Pulse
        }
    );
    events[0].clock -= 1;
    forged.pulse.replay_advance(1);
    let resources = forged
        .flight_resources_snapshot()
        .unwrap_or_else(|| panic!("missing resource pools"));
    assert_eq!(
        (
            resources.energy_hundredths,
            resources.heat_fifths,
            resources.cooldown_ticks
        ),
        (37907, 49, 17)
    );
    let bytes = ok(forged.unchecked_test_save());
    assert_eq!(world.restore_bytes(&bytes), Err(INVALID));
    assert_eq!(ok(world.save_bytes()), good);
}

#[test]
fn one_real_station_discharge_accepts_an_identical_mirror_and_refuses_npc_ownership() {
    let mut world = ok(World::new_commander(1471));
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::practice::tests::aim_at(
        &mut world,
        crate::docking::Vec3::new(70.0, 0.0, 136.32),
    );
    ok(world.request_fire_front_pulse(world.snapshot().tick));
    let hit = world
        .combat
        .last_impact()
        .unwrap_or_else(|| panic!("missing real station hit"));
    assert_eq!(hit.target, OrdinaryTarget::MainStation);
    assert_eq!(
        validate_exclusive_laser_targets([hit, hit], [hit.emission + 1]),
        Ok(())
    );
    assert_eq!(
        validate_exclusive_laser_targets([hit, hit], [hit.emission]),
        Err(INVALID)
    );

    let mut different = hit;
    different.incident += 1;
    assert_eq!(
        validate_exclusive_laser_targets([hit, different], []),
        Err(INVALID)
    );
}
