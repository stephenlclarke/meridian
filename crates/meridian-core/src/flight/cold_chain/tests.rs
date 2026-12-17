#![allow(clippy::unwrap_used)]
use super::*;
use crate::flight::solar::tests::{earned_cedamar, journey_by_clinic_corridor};

#[test]
fn ordinary_clinic_custody_and_reception_survive_earned_flight_and_continue() {
    let mut world = earned_cedamar(19408);
    let opening = world.service_snapshot().unwrap().used_tonnes;
    let review = world.review_clinic(ClinicAction::Collect).unwrap();
    let before = world.save_bytes().unwrap();
    drop(world.prepare_clinic(review).unwrap());
    assert_eq!(world.save_bytes().unwrap(), before);
    for serial in 1..=3 {
        let review = world.review_clinic(ClinicAction::Collect).unwrap();
        assert_eq!(review.serial, serial);
        world.prepare_clinic(review).unwrap().commit();
    }
    assert!(world.review_clinic(ClinicAction::Collect).is_err());
    assert_eq!(
        world.review_xyzzy(
            crate::XyzzyAction::MaximumFuelStorage,
            world.snapshot().tick
        ),
        Err(crate::XyzzyError::ActiveContractCustody)
    );
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, opening + 3);
    assert!(world.review_clinic(ClinicAction::VerifyArrival(1)).is_err());
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    journey_by_clinic_corridor(&mut world, SystemId::CELALEN);
    assert!(world.review_clinic(ClinicAction::Receive(1)).is_err());
    let original_pickup = world.cold_chain.samples[0].pickup;
    assert_eq!(world.cold_chain.outcome_reserve_bytes(), 48);
    world.cold_chain.samples[0].pickup.clock += 1;
    assert!(world.save_bytes().is_err());
    world.cold_chain.samples[0].pickup = original_pickup;
    world.cold_chain.samples[0].pickup.dock = world.current_dock_context().unwrap();
    assert!(world.save_bytes().is_err());
    world.cold_chain.samples[0].pickup = original_pickup;
    let arrival = world.review_clinic(ClinicAction::VerifyArrival(1)).unwrap();
    assert!(arrival.remaining_ticks > 0 && arrival.remaining_ticks < BUDGET);
    world.prepare_clinic(arrival).unwrap().commit();
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    let previous = world.review_clinic(ClinicAction::Receive(1)).unwrap();
    crate::flight::practice::tests::launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    crate::flight::missiles::tests::dock(&mut world);
    assert!(world.current_dock_context().unwrap().visit() > arrival.dock.visit());
    assert!(world.prepare_clinic(previous).is_err());
    let handoff = world.review_clinic(ClinicAction::Receive(1)).unwrap();
    let credits = world.credits_tenths().unwrap();
    drop(world.prepare_clinic(handoff).unwrap());
    assert_eq!(world.credits_tenths(), Some(credits));
    world.prepare_clinic(handoff).unwrap().commit();
    assert!(world.prepare_clinic(handoff).is_err());
    assert_eq!(world.credits_tenths(), Some(credits + REWARD));
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, opening + 2);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(
        world
            .unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .any(|clue| clue.clue_id == "exchange-service-cold-chain")
    );
    for serial in [2, 3] {
        let arrival = world
            .review_clinic(ClinicAction::VerifyArrival(serial))
            .unwrap();
        world.prepare_clinic(arrival).unwrap().commit();
        let handoff = world.review_clinic(ClinicAction::Receive(serial)).unwrap();
        world.prepare_clinic(handoff).unwrap().commit();
    }
    assert_eq!(world.credits_tenths(), Some(credits + 3 * REWARD));
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, opening);
    journey_by_clinic_corridor(&mut world, SystemId::CEDAMAR);
    for serial in 4..=6 {
        let pickup = world.review_clinic_desk().unwrap();
        assert_eq!(pickup.serial, serial);
        world.prepare_clinic(pickup).unwrap().commit();
    }
    journey_by_clinic_corridor(&mut world, SystemId::CELALEN);
    for serial in 4..=6 {
        let arrival = world.review_clinic_desk().unwrap();
        assert_eq!(arrival.action, ClinicAction::VerifyArrival(serial));
        world.prepare_clinic(arrival).unwrap().commit();
        let handoff = world.review_clinic_desk().unwrap();
        assert_eq!(handoff.action, ClinicAction::Receive(serial));
        world.prepare_clinic(handoff).unwrap().commit();
    }
    journey_by_clinic_corridor(&mut world, SystemId::CEDAMAR);
    assert_eq!(
        world.review_clinic_desk().unwrap_err(),
        "Cedamar's six samples are exhausted"
    );
    assert_eq!(world.credits_tenths(), Some(credits + 6 * REWARD));
}

#[test]
fn clinic_deadline_uses_only_armed_flight_and_spoiled_stock_stays_issued() {
    use crate::FlightInput;
    use crate::flight::practice::tests::launch;
    let mut world = earned_cedamar(19409);
    let loan = world.review_repair_desk().unwrap();
    world.prepare_repair(loan).unwrap().commit();
    let pickup = world.review_clinic(ClinicAction::Collect).unwrap();
    world.prepare_clinic(pickup).unwrap().commit();
    let origin = world.cold_chain.samples[0].pickup.clock;
    let starting_hold = world.service_snapshot().unwrap().used_tonnes;
    let starting_cash = world.credits_tenths();
    for _ in 0..120 {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.combat.physical_tick(), origin);
    launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    world.request_pause(true, world.snapshot().tick).unwrap();
    assert!(world.step(FlightInput::default()).is_err());
    world.request_pause(false, world.snapshot().tick).unwrap();
    while world.combat.physical_tick() < origin + BUDGET - 1 {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.cold_chain.active(), 1);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    world.step(FlightInput::default()).unwrap();
    assert!(matches!(
        world.cold_chain.samples[0].end,
        Some(End::Expired(_))
    ));
    assert_eq!(world.cold_chain.active(), 0);
    assert_eq!(
        world.held_repair_units().collect::<Vec<_>>(),
        vec![(1, None)]
    );
    assert_eq!(world.credits_tenths(), starting_cash);
    crate::flight::missiles::tests::dock(&mut world);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(
        world.service_snapshot().unwrap().used_tonnes + 1,
        starting_hold
    );
    assert_eq!(
        world.review_clinic(ClinicAction::Collect).unwrap().serial,
        2
    );
    assert!(!world.clinic_family_completed());
}

#[test]
fn three_earned_clinic_jobs_refuse_practice_after_physical_return_and_continue() {
    use crate::navigation::OriginalNavigation;
    let mut w = earned_cedamar(19408);
    for _ in 0..3 {
        let pickup = w.review_clinic_desk().unwrap();
        w.prepare_clinic(pickup).unwrap().commit();
    }
    let reach = w.jump_reach_ly().unwrap();
    let route = OriginalNavigation::bundled()
        .unwrap()
        .fewest_jumps(SystemId::RENAS, SystemId::CEDAMAR, reach, reach)
        .unwrap();
    for station in route.into_iter().rev().skip(1).chain([SystemId::AVENOR]) {
        journey_by_clinic_corridor(&mut w, station);
    }
    let snapshot = w.practice_ledger_snapshot().unwrap();
    assert_eq!(snapshot.active_services, 3);
    let bytes = w.save_bytes().unwrap();
    assert_eq!(
        w.review_practice(w.snapshot().tick),
        Err(crate::PracticeError::SharedCapacity)
    );
    assert!(w.save_bytes().unwrap() == bytes);
    let restored = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.practice_ledger_snapshot().unwrap(), snapshot);
    assert_eq!(
        restored.review_practice(restored.snapshot().tick),
        Err(crate::PracticeError::SharedCapacity)
    );
}

#[test]
fn original_seed_lots_bind_both_named_custodians_and_survive_earned_flight() {
    use crate::flight::solar::tests::journey_to_orbital;
    let mut w = earned_cedamar(19408);
    assert!(w.review_seed_transfer(ClinicAction::Collect).is_err());
    let sample = w.review_clinic_desk().unwrap();
    w.prepare_clinic(sample).unwrap().commit();
    journey_to_orbital(&mut w, SystemId::CELALEN, true);
    let opening = w.service_snapshot().unwrap().used_tonnes;
    for serial in 1..=2 {
        let review = w.review_seed_desk().unwrap();
        assert_eq!(review.serial, serial);
        assert!(review.is_seed_transfer());
        w.prepare_clinic(review).unwrap().commit();
        assert!(w.prepare_clinic(review).is_err());
    }
    assert!(w.review_seed_desk().is_err());
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, opening + 6);
    let second = w.seeds.samples[1].release.take();
    assert!(w.save_bytes().is_err());
    w.seeds.samples[1].release = w.seeds.samples[0].release;
    assert!(w.save_bytes().is_err());
    w.seeds.samples[1].release = second;
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    journey_by_clinic_corridor(&mut w, SystemId::CEDAMAR);
    let cash = w.credits_tenths().unwrap();
    for serial in 1..=2 {
        let arrival = w.review_seed_desk().unwrap();
        assert_eq!(arrival.action, ClinicAction::VerifyArrival(serial));
        assert!(arrival.remaining_ticks > 0 && arrival.remaining_ticks < BUDGET);
        w.prepare_clinic(arrival).unwrap().commit();
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        let receipt = w.review_seed_desk().unwrap();
        assert_eq!(receipt.action, ClinicAction::Receive(serial));
        drop(w.prepare_clinic(receipt).unwrap());
        assert_eq!(
            w.credits_tenths(),
            Some(cash + 6050 * u32::from(serial - 1))
        );
        w.prepare_clinic(receipt).unwrap().commit();
        assert!(w.prepare_clinic(receipt).is_err());
        let i = usize::from(serial - 1);
        let original = w.seeds.samples[i].acceptance.take();
        assert!(w.save_bytes().is_err());
        w.seeds.samples[i].acceptance = w.seeds.samples[i].release;
        assert!(w.save_bytes().is_err());
        w.seeds.samples[i].acceptance = original;
        assert!(
            w.seeds.samples[i].acceptance.unwrap().epoch
                > w.seeds.samples[i].release.unwrap().epoch
        );
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    }
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, opening);
    assert_eq!(w.credits_tenths(), Some(cash + 12100));
    assert!(w.seed_transfer_completed());
    assert!(!w.clinic_family_completed());
    assert!(
        w.unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .any(|c| c.clue_id == "exchange-service-seed-transfer")
    );
}

#[test]
fn expired_seed_lot_releases_three_tonnes_without_a_receiving_receipt() {
    use crate::FlightInput;
    use crate::flight::{practice::tests::launch, solar::tests::journey_to_orbital};
    let mut world = earned_cedamar(19408);
    journey_to_orbital(&mut world, SystemId::CELALEN, true);
    let opening = world.service_snapshot().unwrap().used_tonnes;
    let cash = world.credits_tenths();
    let review = world.review_seed_desk().unwrap();
    world.prepare_clinic(review).unwrap().commit();
    let start = world.combat.physical_tick();
    launch(&mut world);
    crate::flight::missiles::tests::stop(&mut world);
    while world.combat.physical_tick() < start + BUDGET - 1 {
        world.step(FlightInput::default()).unwrap();
    }
    assert_eq!(world.oldest_seed_lot(), Some((1, 1)));
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    world.step(FlightInput::default()).unwrap();
    assert_eq!(world.oldest_seed_lot(), None);
    assert_eq!(world.seeds.issued(), 1);
    assert!(matches!(world.seeds.samples[0].end, Some(End::Expired(_))));
    assert!(
        world.seeds.samples[0].release.is_some() && world.seeds.samples[0].acceptance.is_none()
    );
    crate::flight::missiles::tests::dock(&mut world);
    world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, opening);
    assert_eq!(world.credits_tenths(), cash);
    assert!(!world.seed_transfer_completed());
}

#[test]
fn cedamar_donation_and_two_service_custodies_share_the_cold_capacity_ledger() {
    let mut world = earned_cedamar(19409);
    let (records, active) = world.original_service_occupancy();
    let relief = world.review_mutual_contribution().unwrap();
    world
        .publish_mutual_contribution(relief, true, |_| Ok::<_, String>(()))
        .unwrap();
    let repair = world.review_repair_desk().unwrap();
    world.prepare_repair(repair).unwrap().commit();
    let pickup = world.review_clinic_desk().unwrap();
    world.prepare_clinic(pickup).unwrap().commit();

    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.original_service_occupancy(), (records + 3, active + 2));
    assert_eq!(cold.mutual_contribution_count(), 1);
    assert_eq!(
        cold.held_repair_units().collect::<Vec<_>>(),
        vec![(1, None)]
    );
    assert!(cold.oldest_clinic_sample().is_some());
    assert_eq!(cold.credits_tenths(), world.credits_tenths());
}
