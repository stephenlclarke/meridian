#![allow(clippy::unwrap_used)]
use super::*;
use crate::equipment::TargetingTier;
use crate::flight::equipment::tests::{earned_world, journey};
use crate::station_services::{CommodityId, CommodityTrade, TradeSide};
use crate::{ModuleKind, ModuleReview};
use std::sync::OnceLock;

const G14: fn(PassengerAction) -> ModuleAction = ModuleAction::OrbitalEvacuation;
const G05: fn(PassengerAction) -> ModuleAction = ModuleAction::OrbitalOutlook;
use PassengerAction::{Board, Cancel, Receive, RequestReplies};

fn review(world: &World, action: ModuleAction) -> Result<ModuleReview, ModuleError> {
    world.review_module(action, world.snapshot().tick)
}

fn confirm(world: &mut World, action: ModuleAction) {
    let review = review(world, action).unwrap_or_else(|e| panic!("{action:?}: {e:?}"));
    world
        .prepare_module(review, world.snapshot().tick)
        .unwrap()
        .commit();
}

fn reload(world: &World) -> World {
    let bytes = world.save_bytes().unwrap();
    let cold = World::from_save_bytes(&bytes).unwrap();
    // Continue advances the station epoch and expires all pending human reviews.
    let mut expected = world.evacuation_passengers().unwrap();
    expected.reply_is_current = false;
    assert_eq!(cold.evacuation_passengers(), Some(expected));
    assert_eq!(cold.credits_tenths(), world.credits_tenths());
    assert_eq!(cold.current_dock_context(), world.current_dock_context());
    assert_eq!(cold.passenger_cabins(), world.passenger_cabins());
    cold
}

pub(in crate::flight) fn funded() -> World {
    static SAVE: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = SAVE.get_or_init(|| {
        let mut world = earned_world(14531);
        for quantity in [18, 20] {
            world.request_refuel(world.snapshot().tick).unwrap();
            journey(&mut world, SystemId::AVENOR);
            for side in [TradeSide::Buy, TradeSide::Sell] {
                world
                    .request_commodity_trade(
                        CommodityTrade {
                            side,
                            commodity: CommodityId::Gold,
                            quantity,
                        },
                        world.snapshot().tick,
                    )
                    .unwrap();
                if side == TradeSide::Buy {
                    journey(&mut world, SystemId::RENAS);
                }
            }
        }
        world.request_refuel(world.snapshot().tick).unwrap();
        journey(&mut world, SystemId::AVENOR);
        world.request_refuel(world.snapshot().tick).unwrap();
        world.save_bytes().unwrap()
    });
    World::from_save_bytes(bytes).unwrap()
}

fn fit(world: &mut World, count: usize) {
    for _ in 0..count {
        confirm(
            world,
            ModuleAction::Purchase {
                kind: ModuleKind::Cabin(CabinGrade::Economy),
            },
        );
    }
}

#[test]
fn paid_evacuation_requires_four_current_replies_and_a_later_occupied_renas_arrival() {
    let mut world = funded();
    let before = world.credits_tenths().unwrap();
    fit(&mut world, 3);
    confirm(&mut world, G14(RequestReplies));
    assert_eq!(
        world.evacuation_passengers().unwrap().status,
        PassageStatus::Refused
    );
    fit(&mut world, 1);
    assert_eq!(world.credits_tenths(), Some(before - 100_000));
    assert_eq!(world.service_snapshot().unwrap().used_tonnes, 20);
    assert!(review(&world, G14(Board)).is_err());
    journey(&mut world, SystemId::RENAS);
    let unrelated = world.current_dock_context().unwrap();
    journey(&mut world, SystemId::AVENOR);
    world.request_refuel(world.snapshot().tick).unwrap();
    confirm(&mut world, G14(RequestReplies));
    let replies = world.evacuation_passengers().unwrap().replies.unwrap();
    assert!(replies.iter().all(|r| r.status == PassageStatus::Accepted));
    let epoch = world.freight_session.as_ref().unwrap().epoch();
    let account = world.commander_account.as_ref().unwrap();
    let mut replay = world.modular.ledger(&world, account).unwrap();
    let offer = replay.evacuation.offer.unwrap();
    let board_event = Event {
        action: G14(Board),
        dock: offer.dock,
        revision: account.revision() + 1,
        tick: world.snapshot().tick,
        xyzzy: false,
        item: cabins::pack_receipt(epoch, account.fuel_tenths()).unwrap(),
    };
    for corruption in 0..3 {
        let mut wrong = offer;
        match corruption {
            0 => wrong.replies.swap(0, 1),
            1 => wrong.replies[2].cabin = None,
            _ => wrong.replies[3].status = PassageStatus::Refused,
        }
        replay.evacuation.offer = Some(wrong);
        assert_eq!(
            replay.apply_evacuation(board_event, Board),
            Err(ModuleError::PassageConsent)
        );
        assert!(replay.evacuation.aboard.is_none());
    }
    let board_review = review(&world, G14(Board)).unwrap();
    let before = world.save_bytes().unwrap();
    let pending = world
        .prepare_module(board_review, world.snapshot().tick)
        .unwrap();
    let candidate = World::from_save_bytes(pending.bytes()).unwrap();
    assert_eq!(
        candidate.evacuation_passengers().unwrap().status,
        PassageStatus::Aboard
    );
    assert_eq!(
        pending.publish_with(|_| Err("writer failure")),
        Err("writer failure")
    );
    assert_eq!(world.save_bytes().unwrap(), before);
    confirm(&mut world, G14(Board));
    assert_eq!(
        world.review_xyzzy(crate::XyzzyAction::ActivateMedusa, world.snapshot().tick),
        Err(crate::XyzzyError::ActiveContractCustody)
    );
    let boarded = world.evacuation_passengers().unwrap();
    assert_eq!(
        boarded.people.map(|p| p.name),
        ["Sera Venn", "Tavi Noll", "Eren Pell", "Mara Quill"]
    );
    let cabins = boarded.cabins.unwrap();
    for (i, cabin) in world.passenger_cabins().unwrap().into_iter().enumerate() {
        assert_eq!(cabin.item, cabins[i]);
        assert_eq!(cabin.passenger, Some(boarded.people[i]));
        assert_eq!(
            review(&world, ModuleAction::Store { item: cabin.item }),
            Err(ModuleError::CabinOccupied)
        );
    }
    assert!(review(&world, G14(Receive)).is_err());
    let mut world = reload(&world);
    let fuel = world.snapshot().navigation.unwrap().fuel_units;
    let cash = world.credits_tenths().unwrap();
    journey(&mut world, SystemId::RENAS);
    assert_eq!(world.snapshot().navigation.unwrap().fuel_units, fuel - 34);
    confirm(&mut world, G14(Receive));
    let world = reload(&world);
    let terminal = world.evacuation_passengers().unwrap().terminal.unwrap();
    assert_eq!(terminal.people, boarded.people);
    let (_, dock, reserved) = terminal.boarding.unwrap();
    assert!(dock.sequence() < terminal.dock.sequence() && dock.visit() < terminal.dock.visit());
    assert_eq!(reserved, cabins);
    assert_eq!(world.credits_tenths(), Some(cash + 10650));
    assert_eq!(
        world
            .unwritten_route_clue_progress()
            .unwrap()
            .earned
            .iter()
            .filter(|c| c.source_id == "l337.contract/orbital-evacuation")
            .count(),
        1
    );
    assert!(
        world
            .passenger_cabins()
            .unwrap()
            .iter()
            .all(|c| c.passenger.is_none())
    );
    assert!(review(&world, G14(Receive)).is_err());
    assert_rejects_earlier_dock(world, unrelated);
}

fn assert_rejects_earlier_dock(mut world: World, earlier: DockContext) {
    let mut live = reload(&world);
    let before = live.save_bytes().unwrap();
    world.modular.events.last_mut().unwrap().dock = earlier;
    assert!(world.save_bytes().is_err());
    assert!(
        live.restore_bytes(&world.unchecked_test_save().unwrap())
            .is_err()
    );
    assert!(live.save_bytes().unwrap() == before);
}

#[test]
fn outlook_and_evacuation_cannot_board_the_same_cabins_in_either_order() {
    let mut world = funded();
    fit(&mut world, 4);
    confirm(
        &mut world,
        ModuleAction::Purchase {
            kind: ModuleKind::Targeting(TargetingTier::Basic),
        },
    );
    let bytes = world.save_bytes().unwrap();
    for (first, other) in [(G05, G14), (G14, G05)] {
        let mut world = World::from_save_bytes(&bytes).unwrap();
        confirm(&mut world, other(RequestReplies));
        confirm(&mut world, first(RequestReplies));
        assert!(review(&world, other(Board)).is_ok());
        confirm(&mut world, first(Board));
        let reserved = world.passenger_cabins().unwrap();
        let other_is_current = if other(Board) == G14(Board) {
            world.evacuation_passengers().unwrap().reply_is_current
        } else {
            world.outlook_passengers().unwrap().reply_is_current
        };
        assert!(!other_is_current);
        assert!(review(&world, other(Board)).is_err());
        confirm(&mut world, other(RequestReplies));
        assert!(review(&world, other(Board)).is_err());
        assert_eq!(reload(&world).passenger_cabins().unwrap(), reserved);
        // Outlook requires a later measured return to Avenor even for unpaid care.
        journey(&mut world, SystemId::RENAS);
        journey(&mut world, SystemId::AVENOR);
        world.request_refuel(world.snapshot().tick).unwrap();
        let cash = world.credits_tenths();
        confirm(&mut world, first(Cancel));
        assert_eq!(world.credits_tenths(), cash);
        assert!(review(&world, other(Board)).is_err());
        confirm(&mut world, other(RequestReplies));
        confirm(&mut world, other(Board));
        assert!(review(&world, first(Board)).is_err());
    }
}

#[test]
fn withdrawal_reoffers_at_current_avenor_and_revokes_each_person_without_boarding() {
    let mut world = funded();
    confirm(&mut world, G14(RequestReplies));
    let earlier = world.current_dock_context();
    journey(&mut world, SystemId::RENAS);
    assert!(review(&world, G14(Cancel)).is_err());
    journey(&mut world, SystemId::AVENOR);
    let current = world.current_dock_context().unwrap();
    assert_ne!(Some(current), earlier);
    let cash = world.credits_tenths();
    let occupancy = world.original_service_occupancy();
    confirm(&mut world, G14(Cancel));
    let cold = reload(&world);
    let status = cold.evacuation_passengers().unwrap();
    assert_eq!(status.status, PassageStatus::Cancelled);
    assert_eq!(cold.manager_entry("G14").state, crate::MissionState::Closed);
    assert!(
        status
            .replies
            .unwrap()
            .iter()
            .all(|r| r.status == PassageStatus::Cancelled)
    );
    let terminal = status.terminal.unwrap();
    assert_eq!(terminal.dock, current);
    assert_eq!(terminal.boarding, None);
    assert_eq!(terminal.clue_id(), None);
    assert_eq!(cold.credits_tenths(), cash);
    assert_eq!(cold.original_service_occupancy(), occupancy);
    assert!(review(&cold, G14(RequestReplies)).is_err());
    assert_rejects_earlier_dock(cold, earlier.unwrap());
}

#[test]
fn verified_carrier_loss_ends_only_the_original_boarding_across_continue() {
    use crate::flight::solar::tests::{advance_to_fatal_heat, solar_approach};
    let mut world = funded();
    fit(&mut world, 4);
    confirm(&mut world, G14(RequestReplies));
    confirm(&mut world, G14(Board));
    let boarded = world.evacuation_passengers().unwrap();
    let cash = world.credits_tenths();
    let occupancy = world.original_service_occupancy();
    solar_approach(&mut world);
    assert!(advance_to_fatal_heat(&mut world));
    let cold = reload(&world);
    let snapshot = cold.evacuation_passengers().unwrap();
    assert_eq!(snapshot.status, PassageStatus::Lost);
    let loss = snapshot.loss.unwrap();
    assert_eq!(
        loss.people.map(|p| p.name),
        ["Eren Pell", "Mara Quill", "Sera Venn", "Tavi Noll"]
    );
    assert_eq!(
        loss.cabins,
        [2, 3, 0, 1].map(|i| boarded.cabins.unwrap()[i])
    );
    assert_eq!(snapshot.terminal, None);
    assert_eq!(cold.outlook_passengers().unwrap().loss, None);
    assert_eq!(
        cold.original_service_occupancy(),
        (occupancy.0, occupancy.1 - 1)
    );
    assert_eq!(cold.credits_tenths(), cash);
    assert!(review(&cold, G14(Receive)).is_err());
    let mut crossed = loss.people;
    crossed.swap(0, 1);
    assert!(
        cold.original_passenger_hull_loss(
            loss.boarding_revision,
            loss.boarding,
            crossed,
            loss.cabins
        )
        .is_none()
    );
}

#[test]
fn evacuation_respects_stasis_and_the_shared_three_service_limit() {
    use crate::FlightReceptionAction;
    use crate::flight::practice::tests::consent;
    let mut world = funded();
    fit(&mut world, 3);
    confirm(
        &mut world,
        ModuleAction::Purchase {
            kind: ModuleKind::Cabin(CabinGrade::PackedStasis),
        },
    );
    confirm(&mut world, G14(RequestReplies));
    assert_eq!(
        world.evacuation_passengers().unwrap().status,
        PassageStatus::Refused
    );
    assert!(review(&world, G14(Board)).is_err());
    let stasis = world
        .passenger_cabins()
        .unwrap()
        .into_iter()
        .find(|c| c.grade == CabinGrade::PackedStasis)
        .unwrap();
    confirm(&mut world, ModuleAction::Store { item: stasis.item });
    fit(&mut world, 1);
    consent(&mut world);
    let tick = world.snapshot().tick;
    let training = world
        .review_flight_reception(FlightReceptionAction::Accept, tick)
        .unwrap();
    world
        .prepare_flight_reception(training, tick)
        .unwrap()
        .commit();
    let g04 = ModuleAction::Passenger;
    confirm(&mut world, g04(RequestReplies));
    confirm(&mut world, g04(Board));
    assert_eq!(world.original_service_occupancy().1, 3);
    assert_eq!(review(&world, G14(Board)), Err(ModuleError::Capacity));
    confirm(&mut world, g04(Cancel));
    confirm(&mut world, G14(RequestReplies));
    confirm(&mut world, G14(Board));
    assert_eq!(reload(&world).original_service_occupancy().1, 3);
    assert_eq!(review(&world, G05(Board)), Err(ModuleError::Capacity));
}

#[test]
fn refused_offers_leave_room_for_withdrawal_after_continue() {
    let mut world = World::new_commander(14532).unwrap();
    for _ in 0..62 {
        confirm(&mut world, G14(RequestReplies));
    }
    assert_eq!(
        review(&world, G14(RequestReplies)),
        Err(ModuleError::Capacity)
    );
    assert!(review(&world, G14(Board)).is_err());
    let mut cold = reload(&world);
    assert!(!cold.evacuation_passengers().unwrap().reply_is_current);
    confirm(&mut cold, G14(Cancel));
    let terminal = reload(&cold).evacuation_passengers().unwrap();
    assert_eq!(terminal.status, PassageStatus::Cancelled);
    assert!(
        terminal
            .replies
            .unwrap()
            .iter()
            .all(|r| r.status == PassageStatus::Cancelled)
    );
    assert_eq!(terminal.terminal.unwrap().boarding, None);
    assert_eq!(cold.credits_tenths(), Some(7200));
    assert!(review(&cold, G14(Cancel)).is_err());
}

fn secret(world: &mut World, action: crate::XyzzyAction) {
    let tick = world.snapshot().tick;
    let terms = world.review_xyzzy(action, tick).unwrap();
    world.prepare_xyzzy(terms, tick).unwrap().commit();
}

#[test]
fn evacuation_rechecks_promised_cabins_after_another_service_releases_earlier_rooms() {
    let mut world = funded();
    secret(&mut world, crate::XyzzyAction::Enter);
    fit(&mut world, 6);
    confirm(&mut world, ModuleAction::Passenger(RequestReplies));
    confirm(&mut world, ModuleAction::Passenger(Board));
    confirm(&mut world, G14(RequestReplies));
    let promised = world
        .evacuation_passengers()
        .unwrap()
        .replies
        .unwrap()
        .map(|reply| reply.cabin.unwrap());
    confirm(&mut world, ModuleAction::Passenger(Cancel));
    assert!(world.evacuation_passengers().unwrap().reply_is_current);
    confirm(&mut world, G14(Board));
    assert_eq!(
        reload(&world).evacuation_passengers().unwrap().cabins,
        Some(promised)
    );
}

#[test]
fn evacuation_care_keeps_paid_leg_authority_across_later_toggles_and_return_visits() {
    let mut world = funded();
    secret(&mut world, crate::XyzzyAction::Enter);
    fit(&mut world, 4);
    confirm(&mut world, G14(RequestReplies));
    confirm(&mut world, G14(Board));
    journey(&mut world, SystemId::RENAS);
    assert!(review(&world, G14(Receive)).is_err());
    secret(&mut world, crate::XyzzyAction::ToggleUnlimitedFuel);
    let mut world = reload(&world);
    assert!(review(&world, G14(Receive)).is_err());
    journey(&mut world, SystemId::AVENOR);
    world.request_refuel(world.snapshot().tick).unwrap();
    journey(&mut world, SystemId::RENAS);
    assert!(review(&world, G14(Receive)).is_ok());
    secret(&mut world, crate::XyzzyAction::ToggleUnlimitedFuel);
    journey(&mut world, SystemId::AVENOR);
    journey(&mut world, SystemId::RENAS);
    let mut world = reload(&world);
    let cash = world.credits_tenths().unwrap();
    confirm(&mut world, G14(Receive));
    let cold = reload(&world);
    assert_eq!(cold.credits_tenths(), Some(cash + REWARD_TENTHS));
    assert_eq!(
        cold.evacuation_passengers().unwrap().status,
        PassageStatus::Delivered
    );
    assert!(review(&cold, G14(Receive)).is_err());
}
