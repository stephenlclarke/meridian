#![allow(clippy::unwrap_used)]
use super::*;
use crate::flight::solar::tests::{earned_cedamar, journey_by_clinic_corridor};

#[test]
fn original_repair_loan_follows_its_failed_serial_through_the_workshop_and_owner_return() {
    let mut w = earned_cedamar(19416);
    let starting_tonnes = w.service_snapshot().unwrap().used_tonnes;
    let cash = w.credits_tenths().unwrap();
    let fitted_scoops = w.fuel_scoops_snapshot().unwrap();
    for serial in 1..=2 {
        let offer = w.review_repair_desk().unwrap();
        assert_eq!(offer.serial, serial);
        let before = w.save_bytes().unwrap();
        drop(w.prepare_repair(offer).unwrap());
        assert!(w.save_bytes().unwrap() == before);
        w.prepare_repair(offer).unwrap().commit();
        assert!(w.prepare_repair(offer).is_err());
    }
    assert_eq!(w.fuel_scoops_snapshot().unwrap().owned, fitted_scoops.owned);
    assert_eq!(
        w.held_repair_units().collect::<Vec<_>>(),
        vec![(1, None), (2, None)]
    );
    assert_eq!(
        w.review_xyzzy(crate::XyzzyAction::MaximumFuelStorage, w.snapshot().tick),
        Err(crate::XyzzyError::ActiveContractCustody)
    );
    let sample = w.review_clinic_desk().unwrap();
    w.prepare_clinic(sample).unwrap().commit();
    assert!(w.review_repair(RepairAction::Collect).is_err());
    assert!(w.review_repair(RepairAction::Return(1)).is_err());
    assert_eq!(
        w.service_snapshot().unwrap().used_tonnes,
        starting_tonnes + 5
    );
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    journey_by_clinic_corridor(&mut w, SystemId::CELALEN);
    for serial in 1..=2 {
        let service = w.review_repair_desk().unwrap();
        assert_eq!(service.action, RepairAction::Restore(serial));
        w.prepare_repair(service).unwrap().commit();
        assert!(w.prepare_repair(service).is_err());
    }
    assert!(w.review_repair(RepairAction::Return(1)).is_err());
    assert_eq!(w.credits_tenths(), Some(cash));
    let workshop = w.held_repair_units().collect::<Vec<_>>();
    assert!(workshop.iter().all(|(_, revision)| revision.is_some()));
    assert_ne!(workshop[0].1, workshop[1].1);
    w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    assert_eq!(w.held_repair_units().collect::<Vec<_>>(), workshop);
    journey_by_clinic_corridor(&mut w, SystemId::CEDAMAR);
    for serial in 1..=2 {
        let handoff = w.review_repair_desk().unwrap();
        assert_eq!(handoff.action, RepairAction::Return(serial));
        drop(w.prepare_repair(handoff).unwrap());
        assert_eq!(w.credits_tenths(), Some(cash + u32::from(serial - 1) * FEE));
        w.prepare_repair(handoff).unwrap().commit();
        assert!(w.prepare_repair(handoff).is_err());
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
    }
    assert_eq!(w.credits_tenths(), Some(cash + 2 * FEE));
    assert!(w.repair_loop_completed());
    assert_eq!(w.held_repair_units().count(), 0);
    assert_eq!(
        w.service_snapshot().unwrap().used_tonnes,
        starting_tonnes + 1
    );
    assert_eq!(w.review_repair_desk().unwrap().serial, 3);
    let clues = w.unwritten_route_clue_progress().unwrap();
    assert!(
        clues
            .earned
            .iter()
            .any(|c| c.clue_id == "exchange-service-repair-loop")
    );
    assert!(!w.clinic_family_completed());
}

#[test]
fn three_held_service_units_block_gunnery_consent_after_the_return_to_avenor() {
    let mut world = earned_cedamar(19416);
    for _ in 0..2 {
        let review = world.review_repair_desk().unwrap();
        world.prepare_repair(review).unwrap().commit();
    }
    let pickup = world.review_clinic_desk().unwrap();
    world.prepare_clinic(pickup).unwrap().commit();
    // Retrace the published clinic corridor, docking on each leg.
    for system in [98, 152, 61, 109, 91, 185, 7] {
        journey_by_clinic_corridor(&mut world, SystemId { galaxy: 0, system });
    }
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.original_service_occupancy().1, 3);
    assert_eq!(
        cold.review_practice(cold.snapshot().tick),
        Err(crate::PracticeError::SharedCapacity)
    );
}

#[test]
fn clinic_repair_and_seed_custody_keep_their_own_payments_after_relief_donation() {
    use crate::flight::solar::tests::journey_to_orbital;
    let mut world = earned_cedamar(19416);
    let opening_cash = world.credits_tenths().unwrap();
    let opening_hold = world.service_snapshot().unwrap().used_tonnes;
    let relief = world.review_mutual_contribution().unwrap();
    world
        .publish_mutual_contribution(relief, true, |_| Ok::<_, String>(()))
        .unwrap();
    let repair = world.review_repair_desk().unwrap();
    world.prepare_repair(repair).unwrap().commit();
    let pickup = world.review_clinic_desk().unwrap();
    world.prepare_clinic(pickup).unwrap().commit();
    journey_to_orbital(&mut world, SystemId::CELALEN, true);
    let seed = world.review_seed_desk().unwrap();
    world.prepare_clinic(seed).unwrap().commit();
    let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(world.original_service_occupancy().1, 3);
    assert_eq!(
        world.service_snapshot().unwrap().used_tonnes,
        opening_hold + 6
    );
    let workshop = world.review_repair_desk().unwrap();
    world.prepare_repair(workshop).unwrap().commit();
    for _ in 0..2 {
        let review = world.review_clinic_desk().unwrap();
        world.prepare_clinic(review).unwrap().commit();
    }
    assert_eq!(world.credits_tenths(), Some(opening_cash - 5000 + 4050));
    journey_by_clinic_corridor(&mut world, SystemId::CEDAMAR);
    let owner = world.review_repair_desk().unwrap();
    world.prepare_repair(owner).unwrap().commit();
    for _ in 0..2 {
        let review = world.review_seed_desk().unwrap();
        world.prepare_clinic(review).unwrap().commit();
    }
    let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(cold.original_service_occupancy().1, 0);
    assert_eq!(cold.service_snapshot().unwrap().used_tonnes, opening_hold);
    assert_eq!(
        cold.credits_tenths(),
        Some(opening_cash - 5000 + 4050 + 6100 + 6050)
    );
    assert_eq!(cold.mutual_contribution_count(), 1);
    assert!(cold.clinic_family_completed());
    assert!(cold.repair_loop_completed());
    assert!(cold.oldest_seed_lot().is_none());
}
