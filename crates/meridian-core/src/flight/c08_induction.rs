//! Senn's original commission at the Avenor main orbital.
pub(super) mod ark;
pub(super) mod ark_arrival;
pub(super) mod ark_berth;
pub(super) mod ark_body;
pub(super) mod ark_drive;
pub(super) mod ark_fuel;
pub use ark_fuel::{ArkFuelPurchase, CustodianFuelPurchase};
pub(super) mod ark_motion;
pub(super) mod ark_passage;
pub(super) mod ark_relaunch;
pub(super) mod clinic;
pub(super) mod crew_log;
mod exchange;
pub(super) mod loss;
pub(super) mod recorder;
pub(super) mod rescue;
pub(super) mod rescue_flight;
pub(super) mod utility;
use super::World;
use super::cold_chain::Contact;
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::{Reader, SaveError, Writer};
pub use ark::{ArkIdentity, ArkManifest, ArkStock};
pub use crew_log::{CevilisActor, CevilisRole};
pub use exchange::{CharterPolicy, ExchangeAction, Operator};
pub use rescue::CevilisRescue;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub(super) struct State {
    pub(super) losses: loss::Losses,
    scope: Arc<()>,
    pub(super) exchange: exchange::Exchange,
    pub(super) maintenance: utility::Session,
    pub(super) utility: Option<utility::Authorization>,
    pub(super) commission: Option<Commission>,
    pub(super) sample: Option<clinic::Consignment>,
    pub(super) ark: Option<ark::Registration>,
    pub(super) ark_body: Option<ark_body::Admission>,
    pub(super) ark_egress: ark_motion::Motion,
    pub(super) crew_admission: Option<crew_log::Registration>,
    pub(super) crew_received: Option<rescue::Receiving>,
    pub(super) rescue_flight: rescue_flight::Flight,
    pub(super) rescue_relaunch: Option<ark_relaunch::Relaunch>,
    pub(super) rescue_onward: rescue_flight::Flight,
    pub(super) rescue: Option<rescue::Escort>,
    pub(super) recorder: Option<recorder::Capture>,
    pub(super) pending_recorder: Option<recorder::Capture>,
    pub(super) crew_log: Option<crew_log::Registration>,
    pub(super) first_leg: ArkLeg,
    pub(super) final_leg: ArkLeg,
    pub(super) ark_relaunch: Option<ark_relaunch::Relaunch>,
    pub(super) ark_purchase: Option<ark_fuel::Purchase>,
    pub(super) seed_key: Option<clinic::Consignment>,
    pub(super) cassette: Option<clinic::Consignment>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ArkLeg {
    pub(super) charge: Option<ark_drive::Charge>,
    pub(super) opening: Option<ark_passage::Opening>,
    pub(super) motion: ark_motion::Motion,
    pub(super) arrival: Option<ark_arrival::Arrival>,
    pub(super) course: ark_berth::Course,
}

impl ArkLeg {
    pub(super) fn started(&self) -> bool {
        self.charge.is_some() || self.opening.is_some() || !self.motion.empty()
    }
    pub(super) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        w.option(self.charge.as_ref(), |w, c| c.encode(w));
        w.option(self.opening.as_ref(), |w, o| o.encode(w));
        w.bool(!self.motion.empty());
        if !self.motion.empty() {
            self.motion.encode(w)?;
        }
        w.option(self.arrival.as_ref(), |w, a| a.encode(w));
        w.bool(!self.course.empty());
        if !self.course.empty() {
            self.course.encode(w)?;
        }
        Ok(())
    }
}
impl World {
    pub(super) fn validate_active_ark_leg(&self) -> Result<(), SaveError> {
        let leg = self.c08.leg();
        if let Some(charge) = leg.charge {
            charge.validate(self)?;
        }
        if let Some(opening) = leg.opening {
            opening.validate(self)?;
        }
        leg.motion.validate(self)?;
        if let Some(arrival) = leg.arrival {
            arrival.validate(self)?;
        }
        Ok(())
    }
    pub(super) fn decode_final_ark_leg(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        let invalid = SaveError::InvalidState("SH061 onward leg");
        if r.bool()? {
            self.c08.final_leg.charge = Some(ark_drive::Charge::decode(r)?);
        }
        if r.bool()? {
            self.c08.final_leg.opening = Some(ark_passage::Opening::decode(r)?);
        }
        if r.bool()? {
            self.c08.final_leg.motion = ark_motion::Motion::decode(r)?;
        }
        if r.bool()? {
            self.c08.final_leg.arrival = Some(ark_arrival::Arrival::decode(r)?);
        }
        if r.bool()? {
            self.c08.final_leg.course = ark_berth::Course::decode(r, self)?;
        }
        if !self.c08.final_leg.started() {
            return Err(invalid);
        }
        Ok(())
    }
}
impl State {
    pub(super) fn leg(&self) -> &ArkLeg {
        if self.ark_relaunch.is_some() {
            &self.final_leg
        } else {
            &self.first_leg
        }
    }
    pub(super) fn leg_mut(&mut self) -> &mut ArkLeg {
        if self.ark_relaunch.is_some() {
            &mut self.final_leg
        } else {
            &mut self.first_leg
        }
    }
    pub(super) fn leg_route(&self) -> Option<(SystemId, SystemId)> {
        let route = &self.ark.as_ref()?.route;
        let i = usize::from(self.ark_relaunch.is_some());
        Some((*route.get(i)?, *route.get(i + 1)?))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Commission {
    dock: DockContext,
    tick: u64,
    trade_revision: u64,
    account_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InductionAction {
    CollectCassette,
    BorrowVaultKey,
    RegisterArk,
    ReplaceArk,
    EscortCrew,
    ReceiveCrew,
    AuthoriseUtility,
    Exchange(ExchangeAction),
    ReceiveArk,
    RepairAndReturn,
    Accept,
    Collect,
    Receive,
}
#[derive(Debug, Clone)]
pub struct InductionReview {
    action: InductionAction,
    scope: Arc<()>,
    dock: DockContext,
    epoch: u64,
    trade_revision: u64,
    account_revision: u64,
}

impl Commission {
    pub(super) fn encode(self, writer: &mut Writer) {
        self.dock.encode_save(writer);
        writer.u64(self.tick);
        writer.u64(self.trade_revision);
        writer.u64(self.account_revision);
    }

    pub(super) fn decode(reader: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(reader)?,
            tick: reader.u64()?,
            trade_revision: reader.u64()?,
            account_revision: reader.u64()?,
        })
    }

    pub(super) fn validate(
        self,
        world: &World,
        nav: crate::navigation::SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        let invalid = SaveError::InvalidState("C08 original commission");
        let d = self.dock;
        if world.first_induction_trade_revision() != Some(self.trade_revision)
            || self.trade_revision > self.account_revision
            || self.account_revision > world.commander_account.as_ref().ok_or(invalid)?.revision()
            || d.system() != SystemId::AVENOR
            || d.owner().seed() != nav.owner
            || d.ship().owner() != d.owner()
            || d.ship().ordinal() != nav.hull
            || d.sequence() == 0
            || d.sequence() > nav.dock_sequence
            || d.visit() < d.sequence()
            || d.visit() > nav.visit
            || d.tick() > self.tick
            || self.tick > world.state.tick
            || world
                .current_dock_context()
                .is_some_and(|now| now.sequence() == d.sequence() && now != d)
        {
            return Err(invalid);
        }
        match d.origin() {
            DockOrigin::InitialStart if d.sequence() == 1 && d.visit() == 1 && d.tick() == 0 => {}
            DockOrigin::PhysicalEntry if d.sequence() > 1 && d.visit() > 1 && d.tick() > 0 => {}
            _ => return Err(invalid),
        }
        world.jump_journal.validate_passenger_berth(d, self.tick)
    }
}

impl World {
    fn first_induction_trade_revision(&self) -> Option<u64> {
        let sale = self.station_markets.as_ref()?.first_sale_revision();
        let completed = self
            .freight_session
            .as_ref()?
            .state
            .snapshot()
            .clue
            .map(|c| c.completion().account_revision());
        sale.into_iter().chain(completed).min()
    }

    pub fn review_wayfarer_induction(&self) -> Result<InductionReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Use the registered main orbital berth.")?;
        if self.is_paused()
            || self.medusa_preview_fit.is_some()
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            return Err("Resume a living commander at the current station desk.");
        }
        let trade_revision = self
            .first_induction_trade_revision()
            .ok_or("Complete a freight job or sell a commodity first.")?;
        let action = match (self.c08.commission, self.c08.sample) {
            _ if self.wayfarer_launch_lost() => {
                return Err("The Cevilis crew were lost. The spare launch is empty.");
            }
            _ if self.wayfarer_ark_destroyed() => {
                self.check_reserve_ark(dock)?;
                InductionAction::ReplaceArk
            }
            _ if self.c08.utility.is_some() => {
                InductionAction::Exchange(self.exchange_action(dock)?)
            }
            (None, None) if dock.system() == SystemId::AVENOR => InductionAction::Accept,
            (Some(c), None)
                if dock.system() == SystemId::RENAS
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && dock.ship() == c.dock.ship()
                    && dock.visit() > c.dock.visit() =>
            {
                InductionAction::Collect
            }
            (Some(_), Some(s))
                if s.received().is_some()
                    && self.c08.cassette.is_none()
                    && dock.system() == SystemId::ENMADAN
                    && dock.origin() == DockOrigin::PhysicalEntry =>
            {
                InductionAction::CollectCassette
            }
            (Some(_), Some(_))
                if self.c08.cassette.is_some_and(clinic::Consignment::aboard)
                    && dock.system() == SystemId::RENAS
                    && dock.origin() == DockOrigin::PhysicalEntry =>
            {
                InductionAction::RepairAndReturn
            }
            (Some(_), Some(_))
                if self
                    .c08
                    .cassette
                    .and_then(clinic::Consignment::received)
                    .is_some()
                    && self.c08.seed_key.is_none()
                    && dock.system() == SystemId::ENLIRIN
                    && dock.origin() == DockOrigin::PhysicalEntry =>
            {
                InductionAction::BorrowVaultKey
            }
            (Some(_), Some(_))
                if self.c08.seed_key.is_some_and(clinic::Consignment::aboard)
                    && self.c08.ark.is_none()
                    && dock.system() == SystemId::ENLIRIN
                    && dock.origin() == DockOrigin::PhysicalEntry =>
            {
                if self.original_service_occupancy().0 >= super::flight_reception::MAX_RECORDS {
                    return Err("The mission record capacity is full.");
                }
                InductionAction::RegisterArk
            }
            (Some(_), Some(_))
                if self
                    .c08
                    .seed_key
                    .is_some_and(|k| k.aboard() && k.pickup.dock.ship() == dock.ship())
                    && dock.system() == SystemId::LARERIA
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && self.ark_ready_at_lareria() =>
            {
                InductionAction::ReceiveArk
            }
            (Some(_), Some(_))
                if dock.system() == SystemId::CEVILIS
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && self.c08.rescue.is_none()
                    && self
                        .c08
                        .recorder
                        .is_some_and(|r| r.lost.is_none() && r.tick() < dock.tick()) =>
            {
                InductionAction::EscortCrew
            }
            (Some(_), Some(_))
                if dock.system() == SystemId::ENMADAN
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && self.c08.crew_received.is_none()
                    && self.wayfarer_rescue_berth() == Some(SystemId::ENMADAN)
                    && self
                        .c08
                        .rescue
                        .as_ref()
                        .is_some_and(|e| e.berth.dock.ship() == dock.ship())
                    && self.c08.recorder.is_some_and(|r| r.lost.is_none()) =>
            {
                InductionAction::ReceiveCrew
            }
            (Some(_), Some(_))
                if self.c08.crew_received.is_some()
                    && self.c08.utility.is_none()
                    && dock.system() == SystemId::ENRON
                    && dock.origin() == DockOrigin::PhysicalEntry =>
            {
                if self.original_service_occupancy().0 >= super::flight_reception::MAX_RECORDS {
                    return Err("The mission record capacity is full.");
                }
                InductionAction::AuthoriseUtility
            }
            (Some(_), Some(s))
                if dock.system() == SystemId::NAVIDOR
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && s.receivable(self.combat.physical_tick()) =>
            {
                InductionAction::Receive
            }
            _ => {
                return Err(self
                    .wayfarer_vault_key_state()
                    .or_else(|| self.wayfarer_workshop_state())
                    .or_else(|| self.wayfarer_clinic_state())
                    .unwrap_or("Use the commission's next registered station desk."));
            }
        };
        if matches!(
            action,
            InductionAction::Collect
                | InductionAction::CollectCassette
                | InductionAction::BorrowVaultKey
        ) && !self.original_service_has_capacity()
        {
            return Err("No available ordinary service slot");
        }
        if !matches!(
            action,
            InductionAction::Receive
                | InductionAction::RepairAndReturn
                | InductionAction::RegisterArk
                | InductionAction::ReplaceArk
                | InductionAction::ReceiveArk
                | InductionAction::EscortCrew
                | InductionAction::ReceiveCrew
                | InductionAction::Exchange(_)
                | InductionAction::AuthoriseUtility
        ) {
            let space = self
                .service_snapshot()
                .ok_or("Check your current cargo hold.")?;
            if self.test_tank_overfit() || space.used_tonnes >= space.hold_capacity_tonnes {
                return Err("Free one lawful cargo tonne before accepting custody.");
            }
        }
        let review = InductionReview {
            action,
            scope: self.c08.scope.clone(),
            dock,
            epoch: self
                .freight_session
                .as_ref()
                .ok_or("Open a commander first.")?
                .epoch(),
            trade_revision,
            account_revision: self
                .commander_account
                .as_ref()
                .ok_or("Open a commander first.")?
                .revision(),
        };
        if review.action == InductionAction::EscortCrew {
            self.rescue_quote(&review)
                .map_err(|_| "No current route serves this launch and escort.")?;
        }
        Ok(review)
    }

    pub fn confirm_wayfarer_induction<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut now = self.review_wayfarer_induction()?;
        if let InductionAction::Exchange(ExchangeAction::Choose(Some(policy))) = review.action {
            now.choose_policy(policy);
        }
        if now.action != review.action
            || !Arc::ptr_eq(&now.scope, &review.scope)
            || (
                now.dock,
                now.epoch,
                now.trade_revision,
                now.account_revision,
            ) != (
                review.dock,
                review.epoch,
                review.trade_revision,
                review.account_revision,
            )
        {
            return Err("The commission review expired. Speak to Senn again.".into());
        }
        if let InductionAction::Exchange(action) = now.action {
            return self.confirm_exchange(now, action, publish);
        }
        if now.action == InductionAction::AuthoriseUtility {
            return self.confirm_utility(&now, publish);
        }
        if now.action == InductionAction::EscortCrew {
            return self.confirm_rescue(&now, publish);
        }
        if now.action == InductionAction::ReplaceArk {
            return self.confirm_reserve_ark(&now, publish);
        }
        if now.action == InductionAction::RegisterArk {
            return self.confirm_ark_registration(&now, publish);
        }
        if now.action != InductionAction::Accept {
            return self.confirm_induction_clinic(now, publish);
        }
        let commission = Commission {
            dock: now.dock,
            tick: self.state.tick,
            trade_revision: now.trade_revision,
            account_revision: now.account_revision,
        };
        self.c08.commission = Some(commission);
        let candidate = self.save_bytes();
        self.c08.commission = None;
        let result = publish(&candidate.map_err(|e| e.to_string())?)?;
        self.c08.commission = Some(commission);
        Ok(result)
    }
}

impl InductionReview {
    pub fn action(&self) -> InductionAction {
        self.action
    }
}
impl World {
    fn confirm_induction_clinic<T>(
        &mut self,
        review: InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let contact = Contact {
            dock: review.dock,
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
        };
        let revision = review
            .account_revision
            .checked_add(1)
            .ok_or("Account revision exhausted")?;
        let held = match review.action {
            InductionAction::Collect
            | InductionAction::CollectCassette
            | InductionAction::BorrowVaultKey => 1,
            InductionAction::Receive
            | InductionAction::RepairAndReturn
            | InductionAction::ReceiveArk
            | InductionAction::ReceiveCrew => 0,
            InductionAction::Accept
            | InductionAction::RegisterArk
            | InductionAction::ReplaceArk
            | InductionAction::EscortCrew
            | InductionAction::Exchange(_)
            | InductionAction::AuthoriseUtility => {
                return Err("Use the commission intake".into());
            }
        };
        let mut next = self.c08.clone();
        if review.action == InductionAction::ReceiveCrew {
            next.crew_received =
                Some(rescue::Receiving::issue(self, contact, revision).map_err(|e| e.to_string())?);
        } else {
            let original = match review.action {
                InductionAction::Collect | InductionAction::Receive => &mut next.sample,
                InductionAction::CollectCassette | InductionAction::RepairAndReturn => {
                    &mut next.cassette
                }
                InductionAction::BorrowVaultKey | InductionAction::ReceiveArk => &mut next.seed_key,
                InductionAction::Accept
                | InductionAction::RegisterArk
                | InductionAction::ReplaceArk
                | InductionAction::EscortCrew
                | InductionAction::ReceiveCrew
                | InductionAction::Exchange(_)
                | InductionAction::AuthoriseUtility => {
                    return Err("Review the cargo desk".into());
                }
            };
            if held == 1 {
                *original = Some(clinic::Consignment::new(contact, revision));
            } else {
                original
                    .as_mut()
                    .ok_or("The original unit is required")?
                    .receive(contact, revision);
            }
        }
        let candidate_account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?
            .prepare_service_cargo_delta(
                self.c08.active_tonnes(),
                next.active_tonnes(),
                0,
                revision,
            )
            .ok_or("Cargo accounting refused")?;
        let previous = std::mem::replace(&mut self.c08, next);
        let old_account = self.commander_account.replace(candidate_account);
        let bytes = self.save_bytes();
        let next = std::mem::replace(&mut self.c08, previous);
        let published_account = std::mem::replace(&mut self.commander_account, old_account);
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08 = next;
        self.commander_account = published_account;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::station_services::Command;

    #[test]
    #[allow(clippy::unwrap_used)]
    fn c08_commission_and_charter_coexist_after_cold_load() {
        let mut world = World::new_commander(936).unwrap();
        for command in [Command::BuyFood, Command::SellFood] {
            world
                .request_station_service(command, world.snapshot().tick)
                .unwrap();
        }
        // Reconstruct an already-issued commission from the actual sale and berth.
        let commission = Commission {
            dock: world.current_dock_context().unwrap(),
            tick: world.snapshot().tick,
            trade_revision: world.first_induction_trade_revision().unwrap(),
            account_revision: world.commander_account.as_ref().unwrap().revision(),
        };
        world.c08.commission = Some(commission);
        let original = world.save_bytes().unwrap();
        let mut world = World::from_save_bytes(&original).unwrap();
        assert_eq!(world.c08.commission, Some(commission));
        assert_eq!(world.charter_mandate(), None);
        assert_eq!(
            World::decode_saved_world(&original)
                .unwrap()
                .save_bytes()
                .unwrap(),
            original
        );

        let review = world.review_charter_inquiry().unwrap();
        let combined = world
            .confirm_charter_inquiry(review, |bytes| Ok(bytes.to_vec()))
            .unwrap();
        let cold = World::from_save_bytes(&combined).unwrap();
        assert_eq!(cold.c08.commission, Some(commission));
        assert!(cold.charter_mandate().is_some());
        assert_eq!(cold.charter_mandate(), world.charter_mandate());
        assert_eq!(cold.credits_tenths(), world.credits_tenths());
        assert_eq!(
            World::decode_saved_world(&combined)
                .unwrap()
                .save_bytes()
                .unwrap(),
            combined
        );
    }
}
