//! Original G03 TOREN bonded machinery and workshop receipts.
use super::{
    Event, Ledger, ModuleAction, ModuleError, State, World,
    dispatch::{
        BoardEnvelope, BoardSnapshots, CollectionBoard, board_draws, collection_terms,
        verified_carrier_loss,
    },
};
use crate::navigation::{DockContext, DockOrigin, SystemId};

const PACK: &str = "08dfba917d8f630b0fb39a4458ec1fa06245eb1347352a172a7576c0967682ca";
pub(super) const BOND: u32 = 750;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BondedAction {
    OpenBoard,
    Accept(u8),
    ReceiveOne,
    ReceiveAll,
    Abandon,
}

impl BondedAction {
    pub(super) fn receiving(self) -> bool {
        matches!(self, Self::ReceiveOne | Self::ReceiveAll)
    }
    fn remaining_after(self, count: u16) -> u16 {
        match self {
            Self::OpenBoard => count,
            Self::Accept(_) => 3,
            Self::ReceiveOne => count.saturating_sub(1),
            Self::ReceiveAll | Self::Abandon => 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondedOffer {
    pub tier: u8,
    pub board_revision: usize,
    pub path: Vec<SystemId>,
    pub fee_tenths: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BondedUnit {
    Aboard,
    Received(DockContext),
    Returned(DockContext),
    Lost,
}

/// Each original tonne is identified by issuer, account issue revision and array position.
/// A workshop stamp stays with that original even if the carrier later abandons or is lost.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondedRecord {
    pub issuer: DockContext,
    pub issue_revision: u64,
    pub offer: BondedOffer,
    pub units: [BondedUnit; 3],
}
impl BondedRecord {
    pub fn remaining(&self) -> u16 {
        self.units
            .iter()
            .filter(|u| **u == BondedUnit::Aboard)
            .count() as u16
    }
    pub fn complete(&self) -> bool {
        self.units
            .iter()
            .all(|u| matches!(u, BondedUnit::Received(_)))
    }
}

#[derive(Default)]
pub(super) struct Bonded {
    boards: BoardSnapshots,
    pub(super) records: Vec<BondedRecord>,
    pub(super) credited: u32,
    pub(super) events: u64,
}
impl Bonded {
    pub(super) fn active(&self) -> Option<&BondedRecord> {
        self.records.last().filter(|r| r.remaining() > 0)
    }
    fn revision(&self, dock: DockContext) -> usize {
        2 * self
            .records
            .iter()
            .filter(|r| r.issuer.system() == dock.system())
            .count()
    }

    pub(super) fn board(&self, dock: DockContext) -> Option<BoardEnvelope> {
        self.boards.get(dock, self.revision(dock))
    }

    fn offers(&self, dock: DockContext, envelope: BoardEnvelope) -> Vec<BondedOffer> {
        if self.active().is_some() {
            return Vec::new();
        }
        let revision = self.revision(dock);
        board_draws(dock, envelope, PACK, "bonded-freight", revision)
            .into_iter()
            .step_by(2)
            .enumerate()
            .map(|(tier, path)| BondedOffer {
                tier: tier as u8,
                board_revision: revision,
                fee_tenths: 4800 + 950 * (path.len() as u32 - 1) + 800 * tier as u32,
                path,
            })
            .collect()
    }

    pub(super) fn settle_carrier_loss(
        &mut self,
        world: &World,
    ) -> Result<(), crate::save::SaveError> {
        if world.dispatch_carrier_destroyed()
            && let Some(record) = self
                .records
                .last_mut()
                .filter(|record| record.remaining() > 0)
        {
            verified_carrier_loss(world, record.issuer)?;
            for unit in record
                .units
                .iter_mut()
                .filter(|unit| **unit == BondedUnit::Aboard)
            {
                *unit = BondedUnit::Lost;
            }
        }
        Ok(())
    }
}
impl Ledger {
    pub(super) fn apply_bonded(
        &mut self,
        event: Event,
        action: BondedAction,
    ) -> Result<(), ModuleError> {
        if action == BondedAction::OpenBoard {
            let fuel = u16::try_from(event.item).map_err(|_| ModuleError::BondedUnavailable)?;
            let envelope =
                BoardEnvelope::from_fit(self, fuel).ok_or(ModuleError::BondedUnavailable)?;
            let revision = self.bonded.revision(event.dock);
            if self.bonded.board(event.dock).is_some()
                || self.bonded.offers(event.dock, envelope).is_empty()
            {
                return Err(ModuleError::BondedUnavailable);
            }
            self.bonded.boards.remember(event.dock, revision, envelope);
        } else if let BondedAction::Accept(tier) = action {
            let (fuel, board) =
                collection_terms(event.item).ok_or(ModuleError::BondedUnavailable)?;
            let current =
                BoardEnvelope::from_fit(self, fuel).ok_or(ModuleError::BondedUnavailable)?;
            let quoted = match board {
                CollectionBoard::AtCollection if self.bonded.board(event.dock).is_none() => current,
                CollectionBoard::LegacyFixed if self.bonded.board(event.dock).is_none() => {
                    BoardEnvelope::LEGACY
                }
                CollectionBoard::Observed => self
                    .bonded
                    .board(event.dock)
                    .ok_or(ModuleError::BondedUnavailable)?,
                _ => return Err(ModuleError::BondedUnavailable),
            };
            let offer = self
                .bonded
                .offers(event.dock, quoted)
                .into_iter()
                .find(|offer| offer.tier == tier)
                .filter(|offer| current.accepts(&offer.path))
                .ok_or(ModuleError::BondedUnavailable)?;
            self.bonded.records.push(BondedRecord {
                issuer: event.dock,
                issue_revision: event.revision,
                offer,
                units: [BondedUnit::Aboard; 3],
            });
        } else {
            let record = self
                .bonded
                .records
                .last_mut()
                .filter(|r| {
                    r.remaining() > 0
                        && r.issue_revision == event.item
                        && r.issuer.ship() == event.dock.ship()
                        && r.issuer.owner() == event.dock.owner()
                })
                .ok_or(ModuleError::BondedUnavailable)?;
            let stamp = if action.receiving() {
                if event.dock.origin() != DockOrigin::PhysicalEntry
                    || event.dock.sequence() <= record.issuer.sequence()
                    || event.dock.visit() <= record.issuer.visit()
                    || record.offer.path.last() != Some(&event.dock.system())
                {
                    return Err(ModuleError::BerthRequired);
                }
                BondedUnit::Received(event.dock)
            } else {
                if event.dock.system() != record.issuer.system() {
                    return Err(ModuleError::BerthRequired);
                }
                BondedUnit::Returned(event.dock)
            };
            for unit in record
                .units
                .iter_mut()
                .filter(|u| **u == BondedUnit::Aboard)
            {
                *unit = stamp;
                if action == BondedAction::ReceiveOne {
                    break;
                }
            }
            if record.complete() {
                self.bonded.credited = self
                    .bonded
                    .credited
                    .checked_add(record.offer.fee_tenths + BOND)
                    .ok_or(ModuleError::SequenceExhausted)?;
            }
        }
        self.bonded.events += 1;
        Ok(())
    }
}
impl State {
    pub(in crate::flight) fn bonded_occupancy(&self, carrier_destroyed: bool) -> (usize, u16) {
        let (issued, remaining) = self.events.iter().fold((0, 0), |(issued, remaining), e| {
            if let ModuleAction::Bonded(action) = e.action {
                (
                    issued + usize::from(matches!(action, BondedAction::Accept(_))),
                    action.remaining_after(remaining),
                )
            } else {
                (issued, remaining)
            }
        });
        (issued, if carrier_destroyed { 0 } else { remaining })
    }
}
impl World {
    pub fn bonded_offers(&self) -> Vec<BondedOffer> {
        let Some(dock) = self.current_dock_context() else {
            return Vec::new();
        };
        let Some(account) = &self.commander_account else {
            return Vec::new();
        };
        if self.active_freight_job().is_some() {
            return Vec::new();
        }
        let Ok(ledger) = self.modular.ledger(self, account) else {
            return Vec::new();
        };
        ledger
            .bonded
            .board(dock)
            .or_else(|| BoardEnvelope::from_fit(&ledger, account.fuel_tenths()))
            .map_or_else(Vec::new, |envelope| ledger.bonded.offers(dock, envelope))
    }

    pub fn bonded_board_needs_opening(&self) -> bool {
        let Some(dock) = self.current_dock_context() else {
            return false;
        };
        let Some(account) = &self.commander_account else {
            return false;
        };
        if self.active_freight_job().is_some() {
            return false;
        }
        let Ok(ledger) = self.modular.ledger(self, account) else {
            return false;
        };
        ledger.bonded.board(dock).is_none()
            && BoardEnvelope::from_fit(&ledger, account.fuel_tenths())
                .is_some_and(|value| !ledger.bonded.offers(dock, value).is_empty())
    }
    pub fn bonded_records(&self) -> Vec<BondedRecord> {
        if self
            .modular
            .bonded_occupancy(self.dispatch_carrier_destroyed())
            .0
            == 0
        {
            return Vec::new();
        }
        self.commander_account
            .as_ref()
            .and_then(|a| self.modular.ledger(self, a).ok())
            .map_or_else(Vec::new, |l| l.bonded.records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::equipment::tests::journey;

    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|e| panic!("unexpected refusal: {e:?}"))
    }
    fn confirm(world: &mut World, action: BondedAction) {
        let tick = world.snapshot().tick;
        let review = ok(world.review_module(ModuleAction::Bonded(action), tick));
        ok(world.prepare_module(review, tick)).commit();
    }
    fn cold(world: &World) -> World {
        ok(World::from_save_bytes(&ok(world.save_bytes())))
    }

    #[test]
    fn bonded_freight_and_sealed_dispatch_use_the_first_earned_limited_fuel_at_renas() {
        let mut world = crate::flight::equipment::tests::earned_world(41019);
        let buy = |world: &mut World, kind| {
            let tick = world.snapshot().tick;
            let review = ok(world.review_module(ModuleAction::Purchase { kind }, tick));
            ok(world.prepare_module(review, tick)).commit();
        };
        buy(&mut world, crate::ModuleKind::FuelStorage);
        ok(world.request_refuel(world.snapshot().tick));
        journey(
            &mut world,
            SystemId {
                galaxy: 0,
                system: 164,
            },
        );
        journey(&mut world, SystemId::RENAS);
        assert_eq!(
            world
                .snapshot()
                .navigation
                .map(|n| (n.fuel_units, n.fuel_capacity_units)),
            Some((50, 200))
        );

        for command in [
            ModuleAction::Dispatch(super::super::DispatchAction::OpenBoard),
            ModuleAction::Bonded(BondedAction::OpenBoard),
        ] {
            let tick = world.snapshot().tick;
            let before = ok(world.save_bytes());
            let review = ok(world.review_module(command, tick));
            drop(ok(world.prepare_module(review, tick)));
            assert_eq!(ok(world.save_bytes()), before);
            ok(world.prepare_module(review, tick)).commit();
        }
        let dispatch = world.dispatch_offers();
        let bonded = world.bonded_offers();
        assert_eq!(dispatch.len(), 3);
        assert_eq!(bonded.len(), 3);
        assert!(
            dispatch
                .iter()
                .all(|offer| offer.path == [SystemId::RENAS, SystemId::AVENOR])
        );
        assert!(
            bonded
                .iter()
                .all(|offer| offer.path == [SystemId::RENAS, SystemId::AVENOR])
        );
        ok(world.request_refuel(world.snapshot().tick));
        buy(&mut world, crate::ModuleKind::IntermediateNavigation);
        assert_eq!(world.jump_reach_ly(), Some(14.0));
        let continued = cold(&world);
        assert_eq!(continued.dispatch_offers(), dispatch);
        assert_eq!(continued.bonded_offers(), bonded);
    }

    #[test]
    fn bonded_freight_board_terms_survive_fuel_and_continue() {
        let mut world = ok(World::new_commander(41009));
        journey(&mut world, SystemId::RENAS);
        let dock = world
            .current_dock_context()
            .unwrap_or_else(|| panic!("missing Renas berth"));
        let account = world
            .commander_account
            .as_ref()
            .unwrap_or_else(|| panic!("missing account"));
        let mut ledger = ok(world.modular.ledger(&world, account));
        ok(ledger.apply_bonded(
            Event {
                xyzzy: false,
                action: ModuleAction::Bonded(BondedAction::OpenBoard),
                item: 50,
                dock,
                tick: world.snapshot().tick,
                revision: account.revision() + 1,
            },
            BondedAction::OpenBoard,
        ));
        let envelope = ledger
            .bonded
            .board(dock)
            .unwrap_or_else(|| panic!("missing observed board"));
        let fifty = ledger.bonded.offers(dock, envelope);
        assert_eq!(fifty.len(), 3);
        assert!(
            fifty
                .iter()
                .all(|offer| offer.path == [SystemId::RENAS, SystemId::AVENOR])
        );
        confirm(&mut world, BondedAction::OpenBoard);
        let offers = world.bonded_offers();
        assert_eq!(offers[0].board_revision, 0);
        journey(&mut world, SystemId::AVENOR);
        journey(&mut world, SystemId::RENAS);
        let action = ModuleAction::Bonded(BondedAction::Accept(0));
        let before = ok(world.save_bytes());
        assert_eq!(world.bonded_offers(), offers);
        assert_eq!(
            world.review_module(action, world.snapshot().tick),
            Err(ModuleError::BondedUnavailable)
        );
        assert_eq!(ok(world.save_bytes()), before);
        world = cold(&world);
        assert_eq!(world.bonded_offers(), offers);
        ok(world.request_refuel(world.snapshot().tick));
        assert_eq!(world.bonded_offers(), offers);
        confirm(&mut world, BondedAction::Accept(0));
        assert_eq!(cold(&world).bonded_records()[0].offer, offers[0]);
    }
    #[test]
    fn bonded_freight_three_tiers_and_partial_receipts() {
        let mut world = ok(World::new_commander(41003));
        let rows = world.bonded_offers();
        assert_eq!(
            rows.iter()
                .map(|o| (o.tier, o.fee_tenths))
                .collect::<Vec<_>>(),
            vec![(0, 5750), (1, 6550), (2, 8300)]
        );
        assert_eq!(rows[0].path, vec![SystemId::AVENOR, SystemId::RENAS]);
        confirm(&mut world, BondedAction::Accept(0));
        let mut world = cold(&world);
        let original = world.bonded_records().remove(0);
        assert_eq!(original.remaining(), 3);
        assert_eq!(world.credits_tenths(), Some(6450));
        assert!(
            world
                .review_module(
                    ModuleAction::Bonded(BondedAction::ReceiveOne),
                    world.snapshot().tick
                )
                .is_err()
        );
        journey(&mut world, SystemId::RENAS);
        for received in 1..=3 {
            confirm(&mut world, BondedAction::ReceiveOne);
            world = cold(&world);
            let record = world.bonded_records().remove(0);
            assert_eq!(record.issue_revision, original.issue_revision);
            assert_eq!(record.issuer, original.issuer);
            assert!(record.units[..received].iter().all(|u|matches!(u,BondedUnit::Received(d) if d.sequence()>original.issuer.sequence() && d.visit()>original.issuer.visit())));
            assert!(
                record.units[received..]
                    .iter()
                    .all(|u| *u == BondedUnit::Aboard)
            );
            assert_eq!(
                world.service_snapshot().map(|s| s.used_tonnes),
                Some(3 - received as u16)
            );
            assert_eq!(
                world.credits_tenths(),
                Some(if received == 3 { 12950 } else { 6450 })
            );
            assert_eq!(
                world
                    .unwritten_route_clue_progress()
                    .map(|s| s.earned.len()),
                Some(usize::from(received == 3))
            );
        }
        assert!(
            world
                .review_module(
                    ModuleAction::Bonded(BondedAction::ReceiveAll),
                    world.snapshot().tick
                )
                .is_err()
        );
    }

    #[test]
    fn bonded_freight_requires_the_bond_and_three_free_tonnes() {
        let mut poor = ok(World::new_commander(41005));
        for _ in 0..9 {
            confirm(&mut poor, BondedAction::Accept(0));
            confirm(&mut poor, BondedAction::Abandon);
        }
        let poor = cold(&poor);
        assert_eq!(poor.credits_tenths(), Some(450));
        let accept = ModuleAction::Bonded(BondedAction::Accept(0));
        assert_eq!(
            poor.review_module(accept, poor.snapshot().tick),
            Err(ModuleError::InsufficientCredits)
        );
        let mut loaded = crate::flight::equipment::tests::earned_world(41006);
        ok(loaded.request_refuel(loaded.snapshot().tick));
        journey(&mut loaded, SystemId::AVENOR);
        for _ in 0..90 {
            ok(loaded.request_station_service(
                crate::station_services::Command::BuyFood,
                loaded.snapshot().tick,
            ));
        }
        let loaded = cold(&loaded);
        assert_eq!(loaded.service_snapshot().map(|s| s.used_tonnes), Some(90));
        assert!(loaded.credits_tenths().is_some_and(|cash| cash >= BOND));
        assert_eq!(
            loaded.review_module(accept, loaded.snapshot().tick),
            Err(ModuleError::Capacity)
        );
        assert!(loaded.bonded_records().is_empty());
    }

    #[test]
    fn bonded_freight_two_jobs_use_distinct_originals_and_one_clue() {
        let mut world = ok(World::new_commander(41007));
        for _ in 0..2 {
            let offer = world.bonded_offers().remove(0);
            let cash = world
                .credits_tenths()
                .unwrap_or_else(|| panic!("missing account"));
            confirm(&mut world, BondedAction::Accept(offer.tier));
            for &stop in &offer.path[1..] {
                journey(&mut world, stop);
            }
            confirm(&mut world, BondedAction::ReceiveAll);
            assert_eq!(world.credits_tenths(), Some(cash + offer.fee_tenths));
            world = cold(&world);
            ok(world.request_refuel(world.snapshot().tick));
        }
        let records = world.bonded_records();
        assert_eq!(records.len(), 2);
        assert_ne!(records[0].issue_revision, records[1].issue_revision);
        assert!(records.iter().all(BondedRecord::complete));
        assert_eq!(
            world.unwritten_route_clue_progress().map(|p| p
                .earned
                .iter()
                .filter(|c| c.clue_id == "bonded-freight-family-trace")
                .count()),
            Some(1)
        );
    }

    #[test]
    fn bonded_freight_earlier_workshop_cannot_authorise_a_partial_lot() {
        let mut world = ok(World::new_commander(41004));
        journey(&mut world, SystemId::RENAS);
        let earlier = world
            .current_dock_context()
            .unwrap_or_else(|| panic!("missing earlier berth"));
        journey(&mut world, SystemId::AVENOR);
        let refuel = ok(world.request_refuel(world.snapshot().tick));
        confirm(&mut world, BondedAction::Accept(0));
        journey(&mut world, SystemId::RENAS);
        confirm(&mut world, BondedAction::ReceiveOne);
        let valid = ok(world.save_bytes());
        let last = world
            .modular
            .events
            .last_mut()
            .unwrap_or_else(|| panic!("missing workshop receipt"));
        last.dock = earlier;
        assert!(
            world
                .save_bytes()
                .and_then(|bytes| World::from_save_bytes(&bytes))
                .is_err()
        );
        let mut world = ok(World::from_save_bytes(&valid));
        journey(&mut world, SystemId::AVENOR);
        confirm(&mut world, BondedAction::Abandon);
        let mut world = cold(&world);
        let previous = world.bonded_records().remove(0);
        assert!(matches!(
            previous.units,
            [
                BondedUnit::Received(_),
                BondedUnit::Returned(_),
                BondedUnit::Returned(_)
            ]
        ));
        assert_eq!(world.credits_tenths(), Some(6450 - refuel));
        assert!(!previous.complete());
        confirm(&mut world, BondedAction::Accept(0));
        assert_ne!(
            world.bonded_records()[1].issue_revision,
            previous.issue_revision
        );
    }
}
