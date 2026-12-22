#![allow(clippy::unwrap_used)]
use super::*;
use crate::flight::equipment::tests::journey;
use crate::flight::missiles::tests::{dock, fire, stop};
use crate::flight::practice::tests::{consent, launch};
use crate::navigation::SystemId;
use crate::{AmmunitionAction, ModuleAction, ModuleKind, ModuleProvenance, ModuleSlot};

fn apply(w: &mut World, action: XyzzyAction) {
    let tick = w.snapshot().tick;
    let review = w.review_xyzzy(action, tick).unwrap();
    let prepared = w.prepare_xyzzy(review, tick).unwrap();
    let bytes = prepared.bytes().to_vec();
    let expected = World::from_save_bytes(&bytes).unwrap();
    let snapshot = prepared.snapshot();
    prepared.commit();
    assert_eq!(w.xyzzy_snapshot(), snapshot);
    assert_eq!(w.xyzzy_snapshot(), expected.xyzzy_snapshot());
    assert_eq!(w.save_bytes().unwrap(), bytes);
}
fn cold(w: &World) -> World {
    let bytes = w.save_bytes().unwrap();
    assert_eq!(
        u16::from_le_bytes([bytes[8], bytes[9]]),
        crate::save::SAVE_VERSION
    );
    let loaded = World::from_save_bytes(&bytes).unwrap();
    assert_eq!(loaded.xyzzy_snapshot(), w.xyzzy_snapshot());
    assert_eq!(loaded.snapshot(), w.snapshot());
    assert_eq!(
        loaded.modular_equipment_snapshot(),
        w.modular_equipment_snapshot()
    );
    assert_eq!(loaded.ammunition_snapshot(), w.ammunition_snapshot());
    assert_eq!(loaded.equipment_snapshot(), w.equipment_snapshot());
    assert_eq!(loaded.combat_snapshot(), w.combat_snapshot());
    loaded
}
fn module(w: &mut World, action: ModuleAction) -> u64 {
    let tick = w.snapshot().tick;
    let review = w.review_module(action, tick).unwrap();
    w.prepare_module(review, tick).unwrap().commit()
}
fn poison_refuses(w: &World, live: &mut World, before: &[u8]) {
    assert!(w.save_bytes().is_err());
    assert!(
        live.restore_bytes(&w.unchecked_test_save().unwrap())
            .is_err()
    );
    assert_eq!(live.save_bytes().unwrap(), before);
}

#[test]
fn maximum_fuel_history_requires_ecm_stored_at_the_actual_opening_revision() {
    use crate::flight::persistence::Commerce;
    fn prefix(world: &World) -> Result<Terms, SaveError> {
        let account = world.commander_account.as_ref().unwrap();
        let commerce = Commerce {
            account: Some(account),
            markets: world.station_markets.as_ref(),
            lesson: &world.navigation_trade,
            ammunition: &world.ammunition,
            modular: &world.modular,
            emp: &world.emp,
        };
        world.xyzzy.validate(world, account, &commerce)
    }

    let mut world = World::new_commander(15608).unwrap();
    apply(&mut world, XyzzyAction::Enter);
    let original_scoop = world.fitted_fuel_scoops().unwrap().item;
    module(
        &mut world,
        ModuleAction::Store {
            item: original_scoop,
        },
    );
    apply(&mut world, XyzzyAction::FitEcm);
    let ecm = world.fitted_ecm().unwrap().id;
    let fitted = world.commander_account.as_ref().unwrap().revision();
    assert_eq!(
        world.review_xyzzy(XyzzyAction::MaximumFuelStorage, 0),
        Err(XyzzyError::UtilityFitConflict)
    );
    let before = world.save_bytes().unwrap();
    module(&mut world, ModuleAction::Store { item: ecm });
    let stored = world.commander_account.as_ref().unwrap().revision();
    assert_eq!(stored, fitted + 1);
    assert!(world.modular.ecm_fitted_at_revision(15608, fitted).unwrap());
    assert!(!world.modular.ecm_fitted_at_revision(15608, stored).unwrap());
    assert_ne!(world.save_bytes().unwrap(), before);
    apply(&mut world, XyzzyAction::MaximumFuelStorage);
    world = cold(&world);
    assert!(world.fitted_ecm().is_none());
    assert!(prefix(&world).is_ok());

    // Use normal paid jump fuel to bring the actual test tank back into
    // ordinary limits, then re-install the same ECM item at a later berth.
    apply(&mut world, XyzzyAction::ToggleUnlimitedFuel);
    for destination in [
        SystemId::LARERIA,
        SystemId::AVENOR,
        SystemId::LARERIA,
        SystemId::AVENOR,
    ] {
        journey(&mut world, destination);
    }
    let tanks: Vec<_> = world
        .modular_equipment_snapshot()
        .unwrap()
        .items
        .into_iter()
        .filter(|item| matches!(item.slot, Some(ModuleSlot::FuelStorage(_))))
        .collect();
    assert_eq!(tanks.len(), 4);
    for tank in &tanks[..3] {
        module(&mut world, ModuleAction::Store { item: tank.id });
    }
    let cargo = world.equipment_snapshot().unwrap().owned.unwrap();
    world
        .request_equipment(
            crate::equipment::Command::UnfitCargoBay(cargo.id),
            world.snapshot().tick,
        )
        .unwrap();
    let scoop = world.fitted_fuel_scoops().unwrap().item;
    module(&mut world, ModuleAction::Store { item: scoop });
    module(
        &mut world,
        ModuleAction::Install {
            item: ecm,
            replacing: None,
        },
    );
    world = cold(&world);
    assert_eq!(world.fitted_ecm().unwrap().id, ecm);
    assert!(prefix(&world).is_ok()); // The final fit does not invalidate a legitimate MAX.

    let mut forged = cold(&world);
    let max = forged
        .xyzzy
        .records
        .iter_mut()
        .find(|r| r.action == XyzzyAction::MaximumFuelStorage)
        .unwrap();
    assert_eq!(max.revision, stored + 1);
    // Shift the MAX opening across the genuine store. At the forged opening
    // the prior fit still contains ECM, irrespective of the ending fit.
    max.revision = stored;
    assert!(
        forged
            .modular
            .ecm_fitted_at_revision(15608, max.revision - 1)
            .unwrap()
    );
    assert!(prefix(&forged).is_err());
    let mut live = cold(&world);
    let retained = live.save_bytes().unwrap();
    poison_refuses(&forged, &mut live, &retained);
}

#[test]
fn explicit_activation_sets_clarke_once_and_grants_only_actual_supported_outfit_with_secret_provenance()
 {
    let mut w = World::new_commander(14101).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let s = w.xyzzy_snapshot().unwrap();
    assert!(s.active && s.unlimited_fuel && s.cash_granted_once);
    assert!(!s.full_legacy_outfit_available);
    assert_eq!((s.commander_name, s.cash_tenths), ("CLARKE", 10_000_000));
    assert!(s.label.contains("XYZZY"));
    assert_eq!(
        w.flight_resources_snapshot()
            .unwrap()
            .energy_recharge_hundredths_per_tick,
        28
    );
    let modules = w.modular_equipment_snapshot().unwrap();
    let elite = modules
        .items
        .iter()
        .find(|i| i.kind == ModuleKind::EliteEnergyUnit)
        .unwrap();
    assert_eq!(elite.slot, Some(ModuleSlot::Energy));
    assert!(matches!(
        elite.provenance,
        ModuleProvenance::XYZzy { grant: 1, .. }
    ));
    assert!(!modules.items.iter().any(|i| i.kind == ModuleKind::ExtraEnergyUnit || i.kind == ModuleKind::NavalEnergyUnit));
    let naval = modules
        .items
        .iter()
        .find(|i| i.kind == ModuleKind::NavalLaser)
        .unwrap();
    assert_eq!(naval.slot, Some(ModuleSlot::FrontLaser));
    assert!(matches!(
        naval.provenance,
        ModuleProvenance::XYZzy { grant: 2, .. }
    ));
    assert_eq!(w.front_laser_snapshot().unwrap().fitted_item_id, naval.id);
    assert_eq!(
        modules.items.iter().find(|i| i.id == 14108).unwrap().slot,
        None
    );
    assert_eq!(w.jump_reach_ly(), Some(21.0));
    assert_eq!(s.jump_limit_ly, 13.0);
    assert!(w.fitted_fuel_scoops().is_some());
    let ammo = w.ammunition_snapshot().unwrap();
    assert_eq!(ammo.items.iter().filter(|i| i.pylon.is_some()).count(), 9);
    assert_eq!(
        ammo.items.iter().filter(|i| i.xyzzy && !i.consumed).count(),
        6
    );
    assert!(ammo.purchases.is_empty());
    let bay = w.equipment_snapshot().unwrap().owned.unwrap();
    assert!(bay.xyzzy && bay.fitted);
    assert_eq!(bay.paid_tenths, 0);
    assert_eq!(w.equipment_snapshot().unwrap().hold_capacity_tonnes, 127);
    cold(&w);
}

#[test]
fn normal_readouts_and_normal_continue_never_activate_grant_or_rename() {
    let w = World::new_commander(14201).unwrap();
    let before = w.save_bytes().unwrap();
    for _ in 0..3 {
        assert_eq!(w.commander_name(), Some("Rowan Calder"));
        assert!(!w.xyzzy_snapshot().unwrap().active);
        assert!(!w.xyzzy_snapshot().unwrap().unlimited_fuel);
        assert_eq!(w.ammunition_snapshot().unwrap().items.len(), 3);
        assert_eq!(w.modular_equipment_snapshot().unwrap().items.len(), 5);
        assert!(w.equipment_snapshot().unwrap().owned.is_none());
    }
    assert_eq!(w.save_bytes().unwrap(), before);
    let w = cold(&w);
    assert_eq!(w.credits_tenths(), Some(7200));
    assert_eq!(
        w.review_xyzzy(XyzzyAction::MaximumSupportedHardware, 0),
        Err(XyzzyError::Inactive)
    );
}

#[test]
fn a_shield_test_record_cannot_relabel_a_real_selected_grade_or_claim_other_receipts() {
    let mut w = World::new_commander(14211).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    apply(
        &mut w,
        XyzzyAction::FitShield(crate::ShieldGrade::AdvancedII),
    );
    let bytes = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&bytes).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records.last_mut().unwrap().action =
        XyzzyAction::FitShield(crate::ShieldGrade::Intermediate);
    poison_refuses(&w, &mut live, &before);
    let mut w = World::from_save_bytes(&bytes).unwrap();
    let record = w.xyzzy.records.last_mut().unwrap();
    record.end_revision = record.revision;
    poison_refuses(&w, &mut live, &before);
}

#[test]
fn secret_writer_failure_discards_cash_name_fuel_and_all_grants_together() {
    let mut w = World::new_commander(14301).unwrap();
    let before = w.save_bytes().unwrap();
    let r = w.review_xyzzy(XyzzyAction::Enter, 0).unwrap();
    let p = w.prepare_xyzzy(r, 0).unwrap();
    assert_eq!(
        World::from_save_bytes(p.bytes()).unwrap().credits_tenths(),
        Some(10_000_000)
    );
    assert_eq!(
        p.publish_with(|_| Err::<(), _>("atomic writer refused")),
        Err("atomic writer refused")
    );
    assert_eq!(w.save_bytes().unwrap(), before);
    assert_eq!(w.commander_name(), Some("Rowan Calder"));
}

#[test]
fn paid_purchase_after_secret_still_debits_and_reopening_or_maximum_never_repeats_cash_or_items() {
    let mut w = World::new_commander(14401).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let paid = module(
        &mut w,
        ModuleAction::Purchase {
            kind: ModuleKind::PulseLaser,
        },
    );
    assert_eq!(w.credits_tenths(), Some(9_985_500));
    assert!(matches!(
        w.modular_equipment_snapshot()
            .unwrap()
            .items
            .iter()
            .find(|i| i.id == paid)
            .unwrap()
            .provenance,
        ModuleProvenance::Paid {
            paid_tenths: 14500,
            transaction: 1,
            ..
        }
    ));
    apply(&mut w, XyzzyAction::MaximumSupportedHardware);
    let modules = w.modular_equipment_snapshot().unwrap().items;
    let naval = modules
        .iter()
        .find(|i| i.kind == ModuleKind::NavalLaser)
        .unwrap()
        .id;
    assert_eq!(modules.iter().find(|i| i.id == paid).unwrap().slot, None);
    let ammo = w.ammunition_snapshot().unwrap().items;
    let bay = w.equipment_snapshot().unwrap().owned;
    for action in [
        XyzzyAction::Enter,
        XyzzyAction::MaximumSupportedHardware,
        XyzzyAction::RestoreStarter,
    ] {
        apply(&mut w, action);
        assert_eq!(w.credits_tenths(), Some(9_985_500));
        assert_eq!(w.modular_equipment_snapshot().unwrap().items, modules);
        assert_eq!(w.ammunition_snapshot().unwrap().items, ammo);
        assert_eq!(w.equipment_snapshot().unwrap().owned, bay);
        assert_eq!(w.front_laser_snapshot().unwrap().fitted_item_id, naval);
        cold(&w);
    }
}

#[test]
fn activation_after_real_earned_paid_items_preserves_payment_history_identity_cargo_and_missions() {
    let mut w = crate::flight::equipment::tests::earned_world(14501);
    w.request_equipment(
        crate::equipment::Command::PurchaseCargoBay,
        w.snapshot().tick,
    )
    .unwrap();
    let paid = module(
        &mut w,
        ModuleAction::Purchase {
            kind: ModuleKind::PulseLaser,
        },
    );
    assert_eq!(w.credits_tenths(), Some(42_849));
    let bay = w.equipment_snapshot().unwrap().owned;
    let mut paid_item = *w
        .modular_equipment_snapshot()
        .unwrap()
        .items
        .iter()
        .find(|i| i.id == paid)
        .unwrap();
    paid_item.slot = None;
    let mission = w.mission_snapshot().unwrap().freight;
    let commodities = w.service_snapshot();
    apply(&mut w, XyzzyAction::Enter);
    assert_eq!(w.credits_tenths(), Some(10_000_000));
    assert_eq!(w.equipment_snapshot().unwrap().owned, bay);
    assert!(!bay.unwrap().xyzzy);
    assert_eq!(
        *w.modular_equipment_snapshot()
            .unwrap()
            .items
            .iter()
            .find(|i| i.id == paid)
            .unwrap(),
        paid_item
    );
    assert_eq!(w.mission_snapshot().unwrap().freight, mission);
    // Readout balances change by the explicit cash/fuel grant; commodity custody remains empty.
    assert_eq!(
        w.service_snapshot().unwrap().used_tonnes,
        commodities.unwrap().used_tonnes
    );
    assert_eq!(w.xyzzy.records[0].cash_before_reset, Some(42_849));
    cold(&w);
}

#[test]
fn actual_unlimited_fuel_travel_toggle_and_refill_reconcile_normal_navigation_debits_without_paid_fuel()
 {
    let mut w = World::new_commander(14601).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    journey(&mut w, SystemId::RENAS);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 34);
    assert_eq!(w.credits_tenths(), Some(10_000_000));
    cold(&w);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut w, SystemId::AVENOR);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 96);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 68);
    cold(&w);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    journey(&mut w, SystemId::RENAS);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 102);
    assert_eq!(w.credits_tenths(), Some(10_000_000));
    cold(&w);
}

#[test]
fn refill_reuses_stored_born_missile_and_retains_consumed_secret_item_and_real_projectile_origin() {
    let mut w = World::new_commander(14701).unwrap();
    let r = w
        .review_ammunition(AmmunitionAction::Store { item: 14711 }, 0)
        .unwrap();
    w.prepare_ammunition(r, 0).unwrap().commit();
    apply(&mut w, XyzzyAction::Enter);
    assert_eq!(
        w.ammunition_snapshot()
            .unwrap()
            .items
            .iter()
            .filter(|i| i.xyzzy)
            .count(),
        6
    );
    consent(&mut w);
    launch(&mut w);
    stop(&mut w);
    let target = w.practice_snapshot().unwrap().beacons.unwrap()[1].id;
    let origin = fire(&mut w, target);
    assert!(
        w.ammunition_snapshot()
            .unwrap()
            .items
            .iter()
            .any(|i| i.item == origin.item && i.xyzzy && i.consumed)
    );
    assert_eq!(
        w.ammunition_snapshot()
            .unwrap()
            .items
            .iter()
            .filter(|i| i.pylon.is_some())
            .count(),
        8
    );
    cold(&w);
    dock(&mut w);
    apply(&mut w, XyzzyAction::MaximumSupportedHardware);
    let ammo = w.ammunition_snapshot().unwrap();
    assert_eq!(ammo.items.iter().filter(|i| i.pylon.is_some()).count(), 9);
    assert_eq!(ammo.items.iter().filter(|i| i.xyzzy).count(), 7);
    assert!(
        ammo.items
            .iter()
            .any(|i| i.item == origin.item && i.xyzzy && i.consumed)
    );
    assert!(ammo.purchases.is_empty());
    assert!(w.missile_projectiles().any(|p| p.origin == origin));
    assert_eq!(w.credits_tenths(), Some(10_000_000));
    cold(&w);
}

#[test]
fn coherent_activation_cash_and_fuel_journal_poison_refuses_without_replacing_live_world() {
    let mut w = World::new_commander(14801).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[0].cash_before_reset = Some(7201);
    poison_refuses(&w, &mut live, &before);
    w = World::from_save_bytes(&valid).unwrap();
    w.xyzzy.records[0].fuel_added = 1;
    poison_refuses(&w, &mut live, &before);
    w = World::from_save_bytes(&valid).unwrap();
    w.xyzzy.records[0].end_revision = w.xyzzy.records[0].revision;
    poison_refuses(&w, &mut live, &before);
    w = World::from_save_bytes(&valid).unwrap();
    w.xyzzy = State::default();
    poison_refuses(&w, &mut live, &before);
}

#[test]
fn second_cash_reset_record_and_foreign_activation_berth_cannot_be_imported() {
    let mut w = World::new_commander(14901).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    apply(&mut w, XyzzyAction::Enter);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[1].cash_before_reset = Some(10_000_000);
    poison_refuses(&w, &mut live, &before);
    w = World::from_save_bytes(&valid).unwrap();
    w.xyzzy.records[0].dock = World::new_commander(14902)
        .unwrap()
        .current_dock_context()
        .unwrap();
    poison_refuses(&w, &mut live, &before);
}

#[test]
fn secret_review_refuses_pause_flight_stale_foreign_and_restore_epoch_without_mutation() {
    let mut w = World::new_commander(15001).unwrap();
    let review = w.review_xyzzy(XyzzyAction::Enter, 0).unwrap();
    let mut other = World::new_commander(15002).unwrap();
    let before = other.save_bytes().unwrap();
    assert!(matches!(
        other.prepare_xyzzy(review, 0),
        Err(XyzzyError::StaleReview)
    ));
    assert_eq!(other.save_bytes().unwrap(), before);
    let bytes = w.save_bytes().unwrap();
    w.restore_bytes(&bytes).unwrap();
    assert!(matches!(
        w.prepare_xyzzy(review, 0),
        Err(XyzzyError::StaleReview)
    ));
    w.request_pause(true, 0).unwrap();
    let before = w.save_bytes().unwrap();
    assert_eq!(
        w.review_xyzzy(XyzzyAction::Enter, 0),
        Err(XyzzyError::Paused)
    );
    assert_eq!(w.save_bytes().unwrap(), before);
    w.request_pause(false, 0).unwrap();
    launch(&mut w);
    let before = w.save_bytes().unwrap();
    assert_eq!(
        w.review_xyzzy(XyzzyAction::Enter, w.snapshot().tick),
        Err(XyzzyError::BerthRequired)
    );
    assert_eq!(
        w.review_xyzzy(XyzzyAction::Enter, 0),
        Err(XyzzyError::StaleReview)
    );
    assert_eq!(w.save_bytes().unwrap(), before);
}

#[test]
fn secret_identity_overflow_refuses_atomically_instead_of_aliasing_paid_or_born_items() {
    let mut w = World::new_commander(u64::MAX - 10).unwrap();
    let before = w.save_bytes().unwrap();
    let review = w.review_xyzzy(XyzzyAction::Enter, 0).unwrap();
    assert!(matches!(
        w.prepare_xyzzy(review, 0),
        Err(XyzzyError::Save(_))
    ));
    assert_eq!(w.save_bytes().unwrap(), before);
}

#[test]
fn active_earned_fuel_practice_is_preserved_and_unlimited_supply_cannot_be_earned_practice_evidence()
 {
    let mut w = World::new_commander(15101).unwrap();
    let r = w
        .review_navigation_trade(crate::NavigationTradeAction::Accept, 0)
        .unwrap();
    w.prepare_navigation_trade(r, 0).unwrap().commit();
    let before = w.save_bytes().unwrap();
    assert_eq!(
        w.review_xyzzy(XyzzyAction::Enter, 0),
        Err(XyzzyError::ActiveFuelPractice)
    );
    assert_eq!(w.save_bytes().unwrap(), before);
    let mut secret = World::new_commander(15102).unwrap();
    apply(&mut secret, XyzzyAction::Enter);
    assert_eq!(
        secret.review_navigation_trade(crate::NavigationTradeAction::Accept, 0),
        Err(crate::NavigationTradeError::Fuel)
    );
    apply(&mut secret, XyzzyAction::ToggleUnlimitedFuel);
    assert!(
        secret
            .review_navigation_trade(crate::NavigationTradeAction::Accept, 0)
            .is_ok()
    );
    cold(&secret);
}

#[test]
fn real_paid_lower_energy_then_maximum_refits_same_secret_elite_without_refund_or_duplicate() {
    let mut w = World::new_commander(15201).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let elite = w
        .modular_equipment_snapshot()
        .unwrap()
        .items
        .iter()
        .find(|i| i.kind == ModuleKind::EliteEnergyUnit)
        .unwrap()
        .id;
    let paid = module(
        &mut w,
        ModuleAction::Purchase {
            kind: ModuleKind::ExtraEnergyUnit,
        },
    );
    assert_eq!(w.credits_tenths(), Some(9_928_000));
    assert_eq!(
        w.flight_resources_snapshot()
            .unwrap()
            .energy_recharge_hundredths_per_tick,
        14
    );
    apply(&mut w, XyzzyAction::MaximumSupportedHardware);
    assert_eq!(
        w.flight_resources_snapshot()
            .unwrap()
            .energy_recharge_hundredths_per_tick,
        28
    );
    let items = w.modular_equipment_snapshot().unwrap().items;
    assert_eq!(
        items
            .iter()
            .filter(|i| i.kind == ModuleKind::EliteEnergyUnit)
            .count(),
        1
    );
    assert_eq!(
        items.iter().find(|i| i.id == elite).unwrap().slot,
        Some(ModuleSlot::Energy)
    );
    assert_eq!(items.iter().find(|i| i.id == paid).unwrap().slot, None);
    assert!(matches!(
        items.iter().find(|i| i.id == paid).unwrap().provenance,
        ModuleProvenance::Paid {
            paid_tenths: 72000,
            ..
        }
    ));
    assert_eq!(w.credits_tenths(), Some(9_928_000));
    cold(&w);
}

#[test]
fn actual_eight_unit_freight_custody_survives_activation_and_still_pays_only_once_after_real_receiving()
 {
    use crate::freight::g02::{Choice, Command, Event};
    let mut w = World::new_commander(15501).unwrap();
    let source = w.station_contacts()[0];
    w.request_contact(source, 0).unwrap();
    let Event::Reviewed(review) = w
        .request_freight(
            Command::ReviewOffer {
                actor: source.actor(),
            },
            0,
        )
        .unwrap()
    else {
        panic!("actual offer missing");
    };
    let Event::Accepted { job, units } = w
        .request_freight(
            Command::Confirm {
                review,
                choice: Choice::Accept,
            },
            0,
        )
        .unwrap()
    else {
        panic!("actual eight-unit custody missing");
    };
    assert_eq!(units.len(), 8);
    let held = w.mission_snapshot().unwrap().freight;
    let cargo = w.service_snapshot().unwrap().used_tonnes;
    assert_eq!(cargo, 8);
    apply(&mut w, XyzzyAction::Enter);
    assert_eq!(w.mission_snapshot().unwrap().freight, held);
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, cargo);
    assert_eq!(w.active_freight_job(), Some(job));
    let mut w = cold(&w);
    journey(&mut w, SystemId::RENAS);
    let crew = w.station_contacts()[0];
    let tick = w.snapshot().tick;
    w.request_contact(crew, tick).unwrap();
    let Event::Reviewed(review) = w
        .request_freight(
            Command::ReviewReceiving {
                actor: crew.actor(),
                job,
            },
            tick,
        )
        .unwrap()
    else {
        panic!("actual receiving review missing");
    };
    let Event::Received {
        remaining,
        completion,
        ..
    } = w
        .request_freight(
            Command::Confirm {
                review,
                choice: Choice::ReceiveAll,
            },
            tick,
        )
        .unwrap()
    else {
        panic!("actual receiving missing");
    };
    assert_eq!(remaining, 0);
    assert!(completion.is_some());
    assert_eq!(w.credits_tenths(), Some(10_007_300));
    assert_eq!(w.service_snapshot().unwrap().used_tonnes, 0);
    let mut w = cold(&w);
    let before = w.save_bytes().unwrap();
    assert!(
        w.request_freight(
            Command::Confirm {
                review,
                choice: Choice::ReceiveAll
            },
            w.snapshot().tick
        )
        .is_err()
    );
    assert_eq!(w.credits_tenths(), Some(10_007_300));
    assert_eq!(w.save_bytes().unwrap(), before);
}

#[test]
fn secret_naval_fires_real_shared_pool_with_current_cadence_and_survives_cold_continue() {
    use crate::flight::practice::tests::{aim_at, step};
    use crate::{OrdinaryWeapon, PulseContact};
    let mut w = World::new_commander(15601).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let item = w.front_laser_snapshot().unwrap().fitted_item_id;
    assert_eq!(
        w.front_laser_snapshot().unwrap().weapon,
        OrdinaryWeapon::FrontNavalLaser
    );
    launch(&mut w);
    stop(&mut w);
    aim_at(&mut w, crate::docking::Vec3::new(0.0, 20000.0, 20000.0));
    for (index, expected) in [(37900, 50, 6), (37900, 94, 6)].into_iter().enumerate() {
        if index > 0 {
            step(&mut w, 6);
        }
        let shot = w.request_fire_front_laser(w.snapshot().tick).unwrap();
        assert_eq!(shot.fitted_item_id, item);
        assert_eq!(shot.contact, PulseContact::Clear);
        let r = w.flight_resources_snapshot().unwrap();
        assert_eq!(
            (r.energy_hundredths, r.heat_fifths, r.cooldown_ticks),
            expected
        );
        assert_eq!(w.credits_tenths(), Some(10_000_000));
        w = cold(&w);
    }
}

#[test]
fn secret_navigation_travels_real_lareria_route_and_fuel_off_still_requires_paid_refill() {
    let mut w = World::new_commander(15602).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    assert_eq!(w.jump_reach_ly(), Some(21.0));
    journey(&mut w, SystemId::LARERIA);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 99);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    w = cold(&w);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut w, SystemId::AVENOR);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 198);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 31);
    assert_eq!(w.xyzzy_snapshot().unwrap().jump_limit_ly, 3.1);
    assert_eq!(w.credits_tenths(), Some(10_000_000));
    w.request_refuel(w.snapshot().tick).unwrap();
    assert_eq!(w.credits_tenths(), Some(9_999_802));
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    assert_eq!(w.xyzzy_snapshot().unwrap().jump_limit_ly, 13.0);
    cold(&w);
}

// Negative-only component edit: decode does not confer World accounting validity.
fn corrupt_cash(w: &mut World, cash: u32) {
    let mut encoded = crate::save::Writer { bytes: Vec::new() };
    w.commander_account
        .as_ref()
        .unwrap()
        .encode_save(&mut encoded);
    encoded.bytes[24..28].copy_from_slice(&cash.to_le_bytes());
    w.commander_account = Some(
        crate::freight::g02::CommanderAccount::decode_save(
            &mut crate::save::Reader::new(&encoded.bytes),
            crate::save::SAVE_VERSION,
        )
        .unwrap(),
    );
}

#[test]
fn coordinated_reset_and_wallet_edit_cannot_mint_one_tenth_against_the_real_birth_prefix() {
    let mut w = World::new_commander(15604).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[0].cash_before_reset = Some(7199);
    corrupt_cash(&mut w, 10_000_001);
    // This preserved the old final aggregate: the fabricated adjustment and balance both rise1.
    poison_refuses(&w, &mut live, &before);
    assert!(World::from_save_bytes(&w.unchecked_test_save().unwrap()).is_err());
}

#[test]
fn coordinated_initial_spend_and_refill_cannot_move_a_real_later_leg_before_activation() {
    let mut w = World::new_commander(15605).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    journey(&mut w, SystemId::RENAS);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 34);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[0].fuel_spent = 1;
    w.xyzzy.records[0].fuel_added = 1;
    // Old aggregate supply stayed34: 1 + (34 - 1).
    poison_refuses(&w, &mut live, &before);
    assert!(World::from_save_bytes(&w.unchecked_test_save().unwrap()).is_err());
}

#[test]
fn coordinated_on_off_boundary_and_refill_shift_refuses_with_unchanged_final_fuel() {
    let mut w = World::new_commander(15606).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    journey(&mut w, SystemId::RENAS);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut w, SystemId::AVENOR);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut w, SystemId::RENAS);
    assert_eq!(w.navigation.unwrap().fuel_spent(), 102);
    assert_eq!(w.snapshot().navigation.unwrap().fuel_units, 130);
    assert_eq!(w.xyzzy.records[1].fuel_spent, 34);
    assert_eq!(w.xyzzy.records[2].fuel_added, 34);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[1].fuel_spent = 35;
    w.xyzzy.records[2].fuel_added = 33;
    // Old aggregate supply stayed102: 35 + 33 + (102 - 68).
    poison_refuses(&w, &mut live, &before);
    assert!(World::from_save_bytes(&w.unchecked_test_save().unwrap()).is_err());
}

#[test]
fn coordinated_refill_and_final_tank_edit_cannot_hide_an_incorrect_reset_quantity() {
    let mut w = World::new_commander(15607).unwrap();
    apply(&mut w, XyzzyAction::Enter);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut w, SystemId::RENAS);
    apply(&mut w, XyzzyAction::ToggleUnlimitedFuel);
    assert_eq!(w.xyzzy.records[2].fuel_added, 34);
    let valid = w.save_bytes().unwrap();
    let mut live = World::from_save_bytes(&valid).unwrap();
    let before = live.save_bytes().unwrap();
    w.xyzzy.records[2].fuel_added = 33;
    let mut encoded = crate::save::Writer { bytes: Vec::new() };
    w.commander_account
        .as_ref()
        .unwrap()
        .encode_save(&mut encoded);
    encoded.bytes[34..36].copy_from_slice(&129_u16.to_le_bytes());
    w.commander_account = Some(
        crate::freight::g02::CommanderAccount::decode_save(
            &mut crate::save::Reader::new(&encoded.bytes),
            crate::save::SAVE_VERSION,
        )
        .unwrap(),
    );
    poison_refuses(&w, &mut live, &before);
    assert!(World::from_save_bytes(&w.unchecked_test_save().unwrap()).is_err());
}

#[test]
fn same_tick_paid_service_before_reset_and_sale_after_reset_replay_in_account_order() {
    let mut w = World::new_commander(15608).unwrap();
    w.request_station_service(crate::station_services::Command::BuyFood, 0)
        .unwrap();
    assert_eq!(w.credits_tenths(), Some(6974));
    apply(&mut w, XyzzyAction::Enter);
    assert_eq!(w.xyzzy.records[0].cash_before_reset, Some(6974));
    w.request_station_service(crate::station_services::Command::SellFood, 0)
        .unwrap();
    assert_eq!(w.credits_tenths(), Some(10_000_208));
    let mut w = cold(&w);
    apply(&mut w, XyzzyAction::MaximumSupportedHardware);
    assert_eq!(w.credits_tenths(), Some(10_000_208));
    cold(&w);
}

#[test]
fn maximum_medusa_fits_all_runtime_systems_and_refits_a_changed_laser() {
    let mut world = World::new_commander(14405).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let issue = world.xyzzy_medusa_issue().unwrap();
    let max_fuel = crate::navigation::MAX_FUEL_CAPACITY;
    let nav = world.snapshot().navigation.unwrap();
    assert_eq!(
        (nav.fuel_units, nav.fuel_capacity_units),
        (max_fuel, max_fuel)
    );
    assert_eq!(world.player_hull_kind(), crate::PlayerHullKind::Medusa);
    assert_eq!(
        world.equipment_snapshot().unwrap().hold_capacity_tonnes,
        crate::medusa_tuning::SINGULARITY_TONNES
    );
    let ammo = world.ammunition_snapshot().unwrap();
    assert_eq!(ammo.capacity, 5);
    assert_eq!(
        ammo.items
            .iter()
            .filter(|item| !item.consumed && item.pylon.is_some())
            .count(),
        5
    );
    let emp = world.owned_emp().unwrap();
    assert!(emp.fitted);
    assert_eq!(
        (emp.grades.power, emp.grades.capacity, emp.grades.recharge),
        (3, 3, 3)
    );
    let items = world.modular_equipment_snapshot().unwrap().items;
    for kind in [
        ModuleKind::EliteEnergyUnit,
        ModuleKind::Shield(ShieldGrade::Alien),
        ModuleKind::AdvancedNavigation,
        ModuleKind::Drive(crate::navigation::DriveGrade::Alien),
        ModuleKind::AlienTargeting,
        ModuleKind::MiningTargeting,
        ModuleKind::SalvageTargeting,
        ModuleKind::FuelScoops,
        ModuleKind::Ecm,
        ModuleKind::SalvageCutter,
    ] {
        assert!(
            items
                .iter()
                .any(|item| item.kind == kind && item.slot.is_some()),
            "{kind:?}"
        );
    }
    assert_eq!(
        items
            .iter()
            .filter(|item| item.kind == ModuleKind::FuelStorage && item.slot.is_some())
            .count(),
        4
    );
    for facing in [
        crate::FlightView::Front,
        crate::FlightView::Rear,
        crate::FlightView::Left,
        crate::FlightView::Right,
    ] {
        assert!(items.iter().any(|item| {
            item.kind == ModuleKind::AlienLaser && item.slot == Some(ModuleSlot::laser(facing))
        }));
    }

    let mining = items
        .iter()
        .find(|item| item.kind == ModuleKind::MiningLaser)
        .unwrap();
    assert_eq!(mining.slot, None);
    let alien = items
        .iter()
        .find(|item| item.slot == Some(ModuleSlot::FrontLaser))
        .unwrap();
    module(
        &mut world,
        ModuleAction::InstallLaser {
            item: mining.id,
            replacing: Some(alien.id),
            facing: crate::FlightView::Front,
        },
    );
    world = cold(&world);
    assert!(
        world
            .modular_equipment_snapshot()
            .unwrap()
            .items
            .iter()
            .any(|item| { item.id == mining.id && item.slot == Some(ModuleSlot::FrontLaser) })
    );
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let restored = cold(&world);
    assert_eq!(restored.xyzzy_medusa_issue(), Some(issue));
    assert_eq!(restored.credits_tenths(), Some(STARTING_CREDITS_TENTHS));
    assert_eq!(restored.modular_equipment_snapshot().unwrap().items, items);
    assert_eq!(restored.ammunition_snapshot(), Some(ammo));
}

#[test]
fn maximum_medusa_upgrades_legacy_tanks_and_an_empty_side_mount() {
    let mut world = World::new_commander(14412).unwrap();
    apply(&mut world, XyzzyAction::ActivateMedusa);
    let legacy_ecm = world.fitted_ecm().unwrap().id;
    module(&mut world, ModuleAction::Store { item: legacy_ecm });
    apply(&mut world, XyzzyAction::MaximumFuelStorage);
    let right = world
        .laser_mount_snapshot(crate::FlightView::Right)
        .unwrap();
    module(
        &mut world,
        ModuleAction::Store {
            item: right.fitted_item_id,
        },
    );
    world = cold(&world);
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let world = cold(&world);
    assert_eq!(world.fitted_ecm().unwrap().id, legacy_ecm);
    assert_eq!(
        world
            .laser_mount_snapshot(crate::FlightView::Right)
            .unwrap()
            .weapon,
        crate::OrdinaryWeapon::AlienLaser
    );
    assert_eq!(
        world.snapshot().navigation.unwrap().fuel_units,
        crate::navigation::MAX_FUEL_CAPACITY
    );
}

#[test]
fn maximum_medusa_upgrades_a_fitted_peregrine_with_two_cabins_and_existing_tanks() {
    let mut world = crate::flight::equipment::tests::earned_world(14416);
    let tick = world.snapshot().tick;
    world
        .request_equipment(crate::equipment::Command::PurchaseCargoBay, tick)
        .unwrap();
    apply(&mut world, XyzzyAction::Enter);
    let bay = world.equipment_snapshot().unwrap().owned.unwrap();
    let mut owned = Vec::new();
    for _ in 0..2 {
        let kind = ModuleKind::Cabin(crate::CabinGrade::Economy);
        owned.push((kind, module(&mut world, ModuleAction::Purchase { kind })));
    }
    world
        .prepare_equipment(crate::equipment::Command::UnfitCargoBay(bay.id), tick)
        .unwrap()
        .commit();
    if let Some(emp) = world.owned_emp().filter(|emp| emp.fitted) {
        let review = world
            .review_emp_equipment(crate::EmpEquipmentAction::Store { item: emp.item }, tick)
            .unwrap();
        world.prepare_emp_equipment(review, tick).unwrap().commit();
    }
    for item in world.modular_fit_snapshot().unwrap().items {
        if item.slot.is_some()
            && matches!(
                item.kind,
                ModuleKind::FuelScoops | ModuleKind::SalvageCutter
            )
        {
            module(&mut world, ModuleAction::Store { item: item.id });
        }
    }
    apply(&mut world, XyzzyAction::FitEcm);
    apply(&mut world, XyzzyAction::FitShield(ShieldGrade::BasicII));
    for _ in 0..2 {
        let kind = ModuleKind::FuelStorage;
        owned.push((kind, module(&mut world, ModuleAction::Purchase { kind })));
    }
    assert_eq!(world.player_hull_kind(), crate::PlayerHullKind::Peregrine);
    assert!(world.modular_fit_snapshot().unwrap().equipment_units_used >= 13);
    let balance = world.credits_tenths();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let restored = cold(&world);
    assert_eq!(restored.player_hull_kind(), crate::PlayerHullKind::Medusa);
    assert_eq!(restored.credits_tenths(), balance);
    assert_eq!(
        restored.equipment_snapshot().unwrap().owned.unwrap().id,
        bay.id
    );
    assert!(owned.into_iter().all(|(kind, id)| {
        restored
            .modular_fit_snapshot()
            .unwrap()
            .items
            .iter()
            .any(|item| item.id == id && item.kind == kind && item.slot.is_some())
    }));
}

#[test]
fn maximum_medusa_reuses_four_fitted_paid_tanks_across_continue() {
    let mut world = World::new_commander(14415).unwrap();
    apply(&mut world, XyzzyAction::ActivateMedusa);
    let bay = world.equipment_snapshot().unwrap().owned.unwrap();
    world
        .prepare_equipment(crate::equipment::Command::UnfitCargoBay(bay.id), 0)
        .unwrap()
        .commit();
    if let Some(emp) = world.owned_emp().filter(|emp| emp.fitted) {
        let review = world
            .review_emp_equipment(crate::EmpEquipmentAction::Store { item: emp.item }, 0)
            .unwrap();
        world.prepare_emp_equipment(review, 0).unwrap().commit();
    }
    let fitted = world.modular_equipment_snapshot().unwrap().items;
    for item in fitted.into_iter().filter(|item| {
        matches!(
            item.kind,
            ModuleKind::FuelScoops | ModuleKind::Ecm | ModuleKind::SalvageCutter
        ) && item.slot.is_some()
    }) {
        module(&mut world, ModuleAction::Store { item: item.id });
    }
    for _ in 0..crate::navigation::MAX_FUEL_STORAGE_UNITS {
        module(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::FuelStorage,
            },
        );
    }
    let tanks = |world: &World| {
        world
            .modular_equipment_snapshot()
            .unwrap()
            .items
            .into_iter()
            .filter(|item| {
                item.kind == ModuleKind::FuelStorage
                    && item.slot.is_some()
                    && matches!(item.provenance, ModuleProvenance::Paid { .. })
            })
            .collect::<Vec<_>>()
    };
    let paid = tanks(&world);
    assert_eq!(paid.len(), 4);
    let balance = world.credits_tenths();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let loaded = cold(&world);
    assert_eq!(tanks(&loaded), paid);
    assert_eq!(loaded.credits_tenths(), balance);
    assert!(loaded.fitted_fuel_scoops().is_some());
}

#[test]
fn retained_flight_uses_the_speed_limit_at_its_actual_tick() {
    use crate::flight::persistence::validate_flight;

    let mut world = World::new_commander(14416).unwrap();
    apply(&mut world, XyzzyAction::ActivateMedusa);
    let first = world.snapshot().tick;
    let mut sample = world.snapshot();
    sample.mode = FlightMode::Flight;
    sample.tick = first + 1;
    sample.speed = 50.3;
    assert!(validate_flight(&world, &sample).is_ok());
    sample.speed = 51.0;
    assert!(validate_flight(&world, &sample).is_err());

    // Advance docked time before an independent outfit publication.
    world.step(crate::FlightInput::default()).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let (_, refit) = world.xyzzy.first_alien_outfit().unwrap();
    assert!(refit > first);
    sample.tick = refit;
    assert!(validate_flight(&world, &sample).is_err());
    sample.tick += 1;
    assert!(validate_flight(&world, &sample).is_ok());
}

/// Original drive and cargo save replays remain independent of the alien laser history.
#[test]
fn maximum_medusa_warps_inside_mass_lock_after_cold_continue() {
    use crate::{
        FlightInput,
        navigation::{DriveGrade, NavigationError},
    };
    let mut conventional = World::new_commander(14407).unwrap();
    apply(&mut conventional, XyzzyAction::ActivateMedusa);
    launch(&mut conventional);
    let mut nav = conventional.navigation.unwrap();
    let catalogue = conventional.navigation_catalogue.as_ref().unwrap();
    let account = conventional.commander_account.as_ref().unwrap();
    let ledger = conventional.modular.ledger(&conventional, account).unwrap();
    let fit = ledger.drive().unwrap();
    assert_eq!(fit.1, DriveGrade::Advanced);
    assert_eq!(
        nav.begin_jump(catalogue, SystemId::RENAS, 100.0, 130, 21.0, fit),
        Err(NavigationError::MassLocked),
    );

    let mut world = World::new_commander(14408).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    apply(&mut world, XyzzyAction::ToggleUnlimitedFuel);
    launch(&mut world);
    let request = world.snapshot();
    let fuel = request.navigation.unwrap().fuel_units;
    {
        let mut nav = world.navigation.unwrap();
        let catalogue = world.navigation_catalogue.as_ref().unwrap();
        let account = world.commander_account.as_ref().unwrap();
        let ledger = world.modular.ledger(&world, account).unwrap();
        let fit = ledger.drive().unwrap();
        assert_eq!(fit.1, DriveGrade::Alien);
        assert!(
            nav.begin_jump(catalogue, SystemId::RENAS, 100.0, fuel, 21.0, fit)
                .is_ok()
        );
    }
    world.request_jump(SystemId::RENAS, request.tick).unwrap();
    world = cold(&world);
    world.step(FlightInput::default()).unwrap();
    let arrival = world.snapshot();
    let nav = arrival.navigation.unwrap();
    assert_eq!(arrival.tick, request.tick + 1);
    assert_eq!(nav.system, SystemId::RENAS);
    assert!(nav.travel.is_none());
    assert_eq!(nav.fuel_units, fuel - 34);
    assert_eq!(cold(&world).snapshot(), arrival);
}

#[test]
fn singularity_store_preserves_real_cargo_beyond_the_conventional_medusa_limit() {
    use crate::station_services::{CargoUnit, CommodityId, CommodityTrade, TradeSide};

    let mut world = World::new_commander(14409).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let bay = world.equipment_snapshot().unwrap().owned.unwrap();
    let load = 40;
    let mut acquired = 0;
    let mut orders = Vec::new();
    for commodity in CommodityId::display_order().unwrap() {
        let definition = commodity.definition().unwrap();
        if definition.unit != CargoUnit::Tonne || commodity.departure_legal_weight() != 0 {
            continue;
        }
        let stock = world.commodity_quote(commodity).unwrap().stock;
        let quantity = stock.min(u64::from(load - acquired));
        if quantity == 0 {
            continue;
        }
        let trade = CommodityTrade {
            side: TradeSide::Buy,
            commodity,
            quantity,
        };
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world
                .prepare_commodity_trade(trade, 0)
                .unwrap()
                .publish_with(|_| Err("disk")),
            Err("disk")
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        let event = world.request_commodity_trade(trade, 0).unwrap();
        assert_eq!(event.quantity, quantity);
        orders.push(trade);
        acquired += u16::try_from(quantity).unwrap();
        if acquired == load {
            break;
        }
    }
    assert_eq!(acquired, load);
    assert!(orders.iter().any(|order| order.quantity > 1));
    assert_eq!(
        world
            .station_markets
            .as_ref()
            .unwrap()
            .transaction_revision(),
        orders.len() as u64
    );
    world = cold(&world);
    assert_eq!(world.equipment_snapshot().unwrap().used_tonnes, load);
    let before = world.save_bytes().unwrap();
    assert!(
        world
            .prepare_equipment(crate::equipment::Command::UnfitCargoBay(bay.id), 0)
            .is_err()
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    for order in orders {
        world
            .request_commodity_trade(
                CommodityTrade {
                    side: TradeSide::Sell,
                    ..order
                },
                0,
            )
            .unwrap();
    }
    world = cold(&world);
    assert_eq!(world.equipment_snapshot().unwrap().used_tonnes, 0);
    world
        .prepare_equipment(crate::equipment::Command::UnfitCargoBay(bay.id), 0)
        .unwrap()
        .commit();
    cold(&world);
}

#[test]
fn maximum_medusa_accepts_a_top_cabin_and_refits_paid_and_stored_utilities() {
    let mut world = World::new_commander(14406).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let bay = world.equipment_snapshot().unwrap().owned.unwrap();
    let emp = world.owned_emp().unwrap();
    let cabin = module(
        &mut world,
        ModuleAction::Purchase {
            kind: ModuleKind::Cabin(crate::CabinGrade::DoubleStateroom),
        },
    );
    assert_eq!(world.equipment_snapshot().unwrap().used_tonnes, 5);
    for command in [
        crate::equipment::Command::UnfitCargoBay(bay.id),
        crate::equipment::Command::FitCargoBay(bay.id),
    ] {
        world.prepare_equipment(command, 0).unwrap().commit();
        world = cold(&world);
    }
    for action in [
        crate::EmpEquipmentAction::Store { item: emp.item },
        crate::EmpEquipmentAction::Fit { item: emp.item },
    ] {
        let review = world.review_emp_equipment(action, 0).unwrap();
        world.prepare_emp_equipment(review, 0).unwrap().commit();
        world = cold(&world);
    }
    module(&mut world, ModuleAction::Store { item: cabin });
    module(
        &mut world,
        ModuleAction::Install {
            item: cabin,
            replacing: None,
        },
    );
    let restored = cold(&world);
    assert_eq!(restored.equipment_snapshot().unwrap().owned, Some(bay));
    assert_eq!(restored.owned_emp(), Some(emp));
    assert!(
        restored
            .modular_equipment_snapshot()
            .unwrap()
            .items
            .iter()
            .any(|item| {
                item.id == cabin
                    && item.slot == Some(ModuleSlot::PassengerCabin)
                    && matches!(item.provenance, ModuleProvenance::Paid { .. })
            })
    );
    assert_eq!(restored.equipment_snapshot().unwrap().used_tonnes, 5);
    assert_eq!(
        restored.credits_tenths(),
        Some(STARTING_CREDITS_TENTHS - 200_000)
    );
}

#[test]
fn medusa_upgrades_a_saved_clarke_once_and_retains_paid_gear_and_excess_rounds() {
    let mut legacy = World::new_commander(14401).unwrap();
    apply(&mut legacy, XyzzyAction::Enter);
    let paid = module(
        &mut legacy,
        ModuleAction::Purchase {
            kind: ModuleKind::PulseLaser,
        },
    );
    let cash = legacy.credits_tenths();
    assert_eq!(cash, Some(9_985_500));
    let rounds = legacy.ammunition_snapshot().unwrap().items;
    assert_eq!(rounds.len(), 9);
    let mut world = cold(&legacy);
    assert_eq!(world.player_hull_kind(), crate::PlayerHullKind::Peregrine);
    assert!(world.xyzzy_medusa_issue().is_none());
    apply(&mut world, XyzzyAction::ActivateMedusa);
    let issue = world.xyzzy_medusa_issue().unwrap();
    let gear = world.modular_equipment_snapshot().unwrap().items;
    assert!(
        gear.iter().any(|item| item.id == paid
            && matches!(item.provenance, crate::ModuleProvenance::Paid { .. }))
    );
    for _ in 0..2 {
        world = cold(&world);
        assert_eq!(world.player_hull_kind(), crate::PlayerHullKind::Medusa);
        assert_eq!(world.xyzzy_medusa_issue(), Some(issue));
        assert_eq!(world.credits_tenths(), cash);
        assert_eq!(world.modular_equipment_snapshot().unwrap().items, gear);
        let magazine = world.ammunition_snapshot().unwrap();
        assert_eq!(magazine.capacity, 5);
        assert_eq!(magazine.items.len(), rounds.len());
        for old in &rounds {
            let held = magazine
                .items
                .iter()
                .find(|item| item.item == old.item)
                .unwrap();
            assert_eq!(held.pylon, old.pylon.filter(|p| *p < 5));
            assert_eq!(held.purchase, old.purchase);
            assert!(!held.consumed);
        }
        apply(&mut world, XyzzyAction::ActivateMedusa);
    }
    world.request_launch(world.snapshot().tick).unwrap();
    for _ in 0..190 {
        world
            .step(crate::FlightInput {
                throttle: 1.0,
                ..Default::default()
            })
            .unwrap();
    }
    assert_eq!(world.snapshot().speed, 50.3);
    let loaded = cold(&world);
    assert_eq!(loaded.snapshot(), world.snapshot());
    assert_eq!(
        loaded
            .flight_resources_snapshot()
            .unwrap()
            .energy_capacity_hundredths,
        41000
    );
}

#[test]
fn medusa_reissue_refits_owned_naval_lasers_without_losing_paid_guns() {
    use crate::FlightView::{Front, Left, Rear, Right};

    let mut w = World::new_commander(31815).unwrap();
    apply(&mut w, XyzzyAction::ActivateMedusa);
    let mounts = [Front, Rear, Left, Right];
    let initial = mounts.map(|f| w.laser_mount_snapshot(f).unwrap());
    let pulse = module(
        &mut w,
        ModuleAction::PurchaseLaser {
            kind: ModuleKind::PulseLaser,
            facing: Left,
        },
    );
    let beam = module(
        &mut w,
        ModuleAction::PurchaseLaser {
            kind: ModuleKind::BeamLaser,
            facing: Rear,
        },
    );
    let inventory = w.modular_equipment_snapshot().unwrap().items;
    let cash = w.credits_tenths();
    let mut w = cold(&w);
    assert_eq!(w.laser_mount_snapshot(Left).unwrap().fitted_item_id, pulse);
    assert_eq!(w.laser_mount_snapshot(Rear).unwrap().fitted_item_id, beam);
    for action in [
        XyzzyAction::MaximumSupportedHardware,
        XyzzyAction::ActivateMedusa,
    ] {
        apply(&mut w, action);
        w = cold(&w);
        let items = w.modular_equipment_snapshot().unwrap().items;
        assert_eq!(items.len(), inventory.len());
        for previous in &inventory {
            let restored = items.iter().find(|item| item.id == previous.id).unwrap();
            assert_eq!(restored.provenance, previous.provenance);
            if [pulse, beam].contains(&restored.id) {
                assert!(restored.slot.is_none());
            }
        }
        assert_eq!(w.credits_tenths(), cash);
        assert_eq!(mounts.map(|f| w.laser_mount_snapshot(f).unwrap()), initial);
    }
}

#[test]
fn medusa_refuses_an_oversize_manifest_before_mutating_the_commander() {
    let mut world = World::new_commander(14402).unwrap();
    apply(&mut world, XyzzyAction::Enter);
    for _ in 0..33 {
        world
            .request_station_service(crate::station_services::Command::BuyFood, 0)
            .unwrap();
    }
    let before = world.save_bytes().unwrap();
    assert_eq!(
        world.review_xyzzy(XyzzyAction::ActivateMedusa, 0),
        Err(XyzzyError::MedusaHoldFull)
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    world
        .request_station_service(crate::station_services::Command::SellFood, 0)
        .unwrap();
    apply(&mut world, XyzzyAction::ActivateMedusa);
    let fit = world.equipment_snapshot().unwrap();
    assert_eq!((fit.used_tonnes, fit.hold_capacity_tonnes), (32, 32));
    assert!(
        world
            .request_equipment(
                crate::equipment::Command::UnfitCargoBay(fit.owned.unwrap().id),
                0
            )
            .is_err()
    );
    assert_eq!(cold(&world).equipment_snapshot().unwrap(), fit);
}

#[test]
fn medusa_refits_stored_utilities_in_the_fourth_mount_on_continue() {
    for (outfit, mounts) in [
        (XyzzyAction::ActivateMedusa, 4),
        (XyzzyAction::MaximumMedusa, 9),
    ] {
        let mut world = World::new_commander(14403).unwrap();
        apply(&mut world, outfit);
        for (kind, action) in [
            (ModuleKind::Ecm, XyzzyAction::FitEcm),
            (ModuleKind::FuelScoops, XyzzyAction::FitFuelScoops),
        ] {
            let original = world.modular_equipment_snapshot().unwrap();
            assert_eq!(original.utility_mounts_used, mounts);
            let item = *original
                .items
                .iter()
                .find(|item| item.kind == kind)
                .unwrap();
            module(&mut world, ModuleAction::Store { item: item.id });
            world = cold(&world);
            assert_eq!(
                world
                    .modular_equipment_snapshot()
                    .unwrap()
                    .utility_mounts_used,
                mounts - 1
            );
            apply(&mut world, action);
            world = cold(&world);
            let fit = world.modular_equipment_snapshot().unwrap();
            assert_eq!(fit.utility_mounts_used, mounts);
            assert!(fit.items.contains(&item));
        }
    }
}

#[test]
fn medusa_ecm_review_refuses_a_full_equipment_budget_with_a_free_utility_mount() {
    let mut world = World::new_commander(14407).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let ecm = world.fitted_ecm().unwrap();
    module(&mut world, ModuleAction::Store { item: ecm.id });
    let account = world.commander_account.as_ref().unwrap();
    let allowance = world.maximum_medusa_fit_allowance(account).unwrap();
    let fit = world.modular_fit_snapshot().unwrap();
    for _ in fit.equipment_units_used - allowance..fit.equipment_units_capacity {
        module(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(crate::CabinGrade::Economy),
            },
        );
    }
    let fit = world.modular_fit_snapshot().unwrap();
    assert_eq!(
        fit.equipment_units_used - allowance,
        fit.equipment_units_capacity
    );
    assert!(fit.utility_mounts_used - allowance < fit.utility_mounts_capacity);
    let world = cold(&world);
    assert_eq!(
        world
            .review_xyzzy(XyzzyAction::FitEcm, world.snapshot().tick)
            .err(),
        Some(XyzzyError::UtilityFitConflict)
    );
    assert_eq!(
        world.review_xyzzy(XyzzyAction::MaximumMedusa, world.snapshot().tick),
        Err(XyzzyError::MedusaCabinCapacity { cabins_to_store: 1 })
    );
}

#[test]
fn maximum_medusa_refit_reduces_shield_size_before_restoring_work_targeting() {
    let mut world = World::new_commander(14409).unwrap();
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let mut cabins = Vec::new();
    for _ in 0..2 {
        cabins.push(module(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(crate::CabinGrade::Economy),
            },
        ));
    }
    let mining = world
        .modular_fit_snapshot()
        .unwrap()
        .items
        .into_iter()
        .find(|item| item.kind == ModuleKind::MiningTargeting)
        .unwrap();
    module(&mut world, ModuleAction::Store { item: mining.id });
    apply(&mut world, XyzzyAction::FitShield(ShieldGrade::Advanced));
    apply(&mut world, XyzzyAction::MaximumMedusa);
    let fit = cold(&world).modular_fit_snapshot().unwrap();
    for id in cabins {
        assert!(
            fit.items
                .iter()
                .any(|item| item.id == id && item.slot == Some(ModuleSlot::PassengerCabin))
        );
    }
    assert!(fit.items.contains(&mining));
    assert!(
        fit.items
            .iter()
            .any(|item| item.kind == ModuleKind::Shield(ShieldGrade::Alien)
                && item.slot == Some(ModuleSlot::Shield))
    );
}

#[test]
fn medusa_installs_bay_with_stored_cabin_and_full_manifest_before_granting_modules() {
    let funded = crate::flight::equipment::tests::earned_world(14404);
    for paid_bay in [false, true] {
        let mut world = cold(&funded);
        let tick = world.snapshot().tick;
        let expected_bay = if paid_bay {
            world
                .request_equipment(crate::equipment::Command::PurchaseCargoBay, tick)
                .unwrap();
            world.equipment_snapshot().unwrap().owned
        } else {
            None
        };
        world.request_refuel(tick).unwrap();
        journey(&mut world, SystemId::AVENOR);
        let cabin = module(
            &mut world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(crate::CabinGrade::Economy),
            },
        );
        module(&mut world, ModuleAction::Store { item: cabin });
        let stored = *world
            .modular_equipment_snapshot()
            .unwrap()
            .items
            .iter()
            .find(|item| item.id == cabin)
            .unwrap();
        assert!(stored.slot.is_none());
        let tick = world.snapshot().tick;
        if let Some(bay) = expected_bay {
            world
                .request_equipment(crate::equipment::Command::UnfitCargoBay(bay.id), tick)
                .unwrap();
        }
        for _ in 0..32 {
            world
                .request_station_service(crate::station_services::Command::BuyFood, tick)
                .unwrap();
        }
        world = cold(&world);
        assert!(!world.xyzzy_medusa_active());
        assert_eq!(world.service_snapshot().unwrap().used_tonnes, 32);
        apply(&mut world, XyzzyAction::ActivateMedusa);
        world = cold(&world);
        let bay = world.equipment_snapshot().unwrap().owned.unwrap();
        assert!(bay.fitted);
        if let Some(prior) = expected_bay {
            assert_eq!(bay.id, prior.id);
            assert_eq!(bay.paid_tenths, prior.paid_tenths);
        }
        let manifest = world.service_snapshot().unwrap();
        assert_eq!(
            (manifest.used_tonnes, manifest.hold_capacity_tonnes),
            (32, 32)
        );
        let items = world.modular_equipment_snapshot().unwrap().items;
        assert!(items.contains(&stored));
        assert!(
            items
                .iter()
                .any(|item| item.kind == ModuleKind::NavalLaser && item.slot.is_some())
        );
    }
}
