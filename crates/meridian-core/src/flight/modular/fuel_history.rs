//! Exact cargo fitting chronology from a paid purchase or the original test-fit baseline.
use super::{
    BondedAction, CommanderAccount, DispatchAction, DockContext, INVALID, ModuleAction, ModuleSlot,
    Reader, SaveError, State, World, Writer,
};
use crate::flight::{AccountEffect, AccountEvent, emp};
use crate::navigation::JumpTiming;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CargoFit {
    dock: DockContext,
    tick: u64,
    account_revision: u64,
    equipment_revision: u64,
    fitted: bool,
}

fn is_legacy_cargo_board(action: ModuleAction) -> bool {
    matches!(
        action,
        ModuleAction::Dispatch(DispatchAction::OpenBoard)
            | ModuleAction::Bonded(BondedAction::OpenBoard)
    )
}

impl State {
    pub(super) fn can_migrate_legacy_cargo_anchor(
        &self,
        account: &CommanderAccount,
        action: ModuleAction,
    ) -> bool {
        let equipment = account.equipment_state();
        is_legacy_cargo_board(action)
            && self.cargo_fit_history.is_empty()
            && equipment.revision() > 1
            && equipment.owned().is_some()
    }

    pub(super) fn cargo_anchor_is_proven(&self, revision: u64, equipment_revision: u64) -> bool {
        equipment_revision <= 1
            || self.cargo_fit_at(revision).is_some_and(|receipt| {
                receipt.equipment_revision == equipment_revision
                    && receipt.fitted == (equipment_revision % 2 == 1)
            })
    }
    /// The independently retained test-tank and passenger cargo receipts must agree if
    /// they cover the same refit; the first MAX entry is only a baseline, not a refit.
    pub(super) fn validate_passenger_cargo_fit_overlap(
        &self,
        revision: u64,
        equipment_revision: u64,
        dock: DockContext,
    ) -> Result<(), SaveError> {
        if let Some(first) = self.cargo_fit_history.first()
            && revision > first.account_revision
        {
            let receipt = self
                .cargo_fit_history
                .iter()
                .find(|event| event.account_revision == revision)
                .ok_or(INVALID)?;
            if receipt.equipment_revision != equipment_revision
                || receipt.dock != dock
                || receipt.fitted != (equipment_revision % 2 == 1)
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    pub(in crate::flight) fn has_test_cargo_history(&self) -> bool {
        !self.cargo_fit_history.is_empty()
    }

    /// The paid purchase or original MAX establishes the first fitted cargo baseline.
    /// Later entries correspond to real fit/store account transactions.
    pub(in crate::flight) fn record_test_cargo_fit(
        &mut self,
        account: &CommanderAccount,
        dock: DockContext,
        tick: u64,
    ) -> Result<(), SaveError> {
        if self.cargo_fit_history.len() >= crate::save::MAX_SAVE_BYTES / 64 {
            return Err(SaveError::TooLarge);
        }
        let equipment = account.equipment_state();
        self.cargo_fit_history.push(CargoFit {
            dock,
            tick,
            account_revision: account.revision(),
            equipment_revision: equipment.revision(),
            fitted: equipment.units_used() == 1,
        });
        Ok(())
    }

    pub(super) fn cargo_account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.cargo_fit_history
            .iter()
            .skip(1)
            .map(|event| AccountEvent {
                revision: event.account_revision,
                effect: AccountEffect::Debit(0),
            })
    }

    pub(super) fn encode_cargo_history(&self, w: &mut Writer) {
        w.u32(self.cargo_fit_history.len() as u32);
        for event in &self.cargo_fit_history {
            event.dock.encode_save(w);
            w.u64(event.tick);
            w.u64(event.account_revision);
            w.u64(event.equipment_revision);
            w.bool(event.fitted);
        }
    }
    pub(super) fn decode_cargo_history(r: &mut Reader<'_>) -> Result<Vec<CargoFit>, SaveError> {
        let count = r.u32()? as usize;
        if count == 0 || count > crate::save::MAX_SAVE_BYTES / 64 {
            return Err(INVALID);
        }
        let mut events = Vec::with_capacity(count);
        for _ in 0..count {
            events.push(CargoFit {
                dock: DockContext::decode_save(r)?,
                tick: r.u64()?,
                account_revision: r.u64()?,
                equipment_revision: r.u64()?,
                fitted: r.bool()?,
            });
        }
        Ok(events)
    }

    fn cargo_fit_at(&self, revision: u64) -> Option<CargoFit> {
        self.cargo_fit_history
            .iter()
            .take_while(|event| event.account_revision <= revision)
            .last()
            .copied()
    }

    pub(super) fn known_cargo_mounts_at(&self, account: &CommanderAccount, revision: u64) -> u16 {
        if let Some(event) = self.cargo_fit_at(revision) {
            return u16::from(event.fitted);
        }
        let equipment = account.equipment_state();
        // The legacy cargo codec retains acquisition but not intermediate ordinary fit/store
        // revisions before the first MAX. A sole acquisition proves the historical fit.
        u16::from(
            equipment.revision() == 1
                && equipment
                    .account_event()
                    .is_some_and(|event| event.revision <= revision),
        )
    }

    pub(in crate::flight) fn validate_pending_freight(
        &self,
        pending: Option<JumpTiming>,
    ) -> Result<(), SaveError> {
        if pending.is_some_and(|jump| {
            self.events.iter().any(|event| {
                matches!(
                    event.action,
                    ModuleAction::Dispatch(_) | ModuleAction::Bonded(_)
                ) && (event.dock.visit() >= jump.visit || event.tick > jump.departure_tick)
            })
        }) {
            return Err(INVALID);
        }
        Ok(())
    }

    pub(in crate::flight) fn validate_test_custody_history(
        &self,
        world: &World,
        account: &CommanderAccount,
        emp: &emp::State,
        lesson: &crate::flight::navigation_trade::State,
        pending: Option<JumpTiming>,
    ) -> Result<(), SaveError> {
        let intervals = world.xyzzy.max_tank_intervals().collect::<Vec<_>>();
        let Some(first) = self.cargo_fit_history.first() else {
            return if intervals.is_empty() {
                Ok(())
            } else {
                Err(INVALID)
            };
        };
        let equipment = account.equipment_state();
        let paid_baseline = first.equipment_revision == 1
            && equipment
                .account_event()
                .is_some_and(|event| event.revision == first.account_revision)
            && equipment.owned().is_some_and(|item| {
                !item.xyzzy
                    && crate::flight::services::service_site(first.dock.system())
                        == Some(item.purchase_site)
            });
        let test_baseline = intervals.first().is_some_and(|&(_, end, dock, tick)| {
            (first.account_revision, first.dock, first.tick) == (end, dock, tick)
        });
        // A legacy save retains the current equipment revision but may omit its earlier
        // refits. A board opening must be the first capacity-tracked event and supplies
        // the exact observation boundary.
        let legacy_baseline = first.equipment_revision > 1
            && equipment.owned().is_some()
            && equipment
                .account_event()
                .is_some_and(|event| event.revision < first.account_revision)
            && self
                .events
                .iter()
                .find(|event| super::history::requires_history(event.action))
                .is_some_and(|event| {
                    is_legacy_cargo_board(event.action)
                        && event.revision.checked_sub(1) == Some(first.account_revision)
                        && event.dock == first.dock
                        && event.tick == first.tick
                });
        if !(paid_baseline || test_baseline || legacy_baseline)
            || first.equipment_revision == 0
            || first.fitted != (first.equipment_revision % 2 == 1)
            || (test_baseline && !first.fitted)
        {
            return Err(INVALID);
        }
        let mut previous: Option<CargoFit> = None;
        for event in &self.cargo_fit_history {
            crate::flight::ammunition::validate_berth_event(
                world,
                account,
                event.dock,
                event.tick,
                event.account_revision,
                previous.map(|prior| (prior.dock.sequence(), prior.tick, prior.account_revision)),
            )?;
            world
                .jump_journal
                .validate_passenger_berth(event.dock, event.tick)
                .map_err(|_| INVALID)?;
            if pending.is_some_and(|jump| {
                event.dock.visit() >= jump.visit || event.tick > jump.departure_tick
            }) {
                return Err(INVALID);
            }
            if previous.is_some_and(|prior| {
                prior.equipment_revision.checked_add(1) != Some(event.equipment_revision)
                    || prior.fitted == event.fitted
            }) {
                return Err(INVALID);
            }
            previous = Some(*event);
        }
        let last = previous.ok_or(INVALID)?;
        if last.equipment_revision != account.equipment_state().revision()
            || last.fitted != (account.equipment_state().units_used() == 1)
            || intervals
                .iter()
                .any(|&(_, end, _, _)| self.cargo_fit_at(end).is_none_or(|event| !event.fitted))
        {
            return Err(INVALID);
        }
        let Some(&(_, _, first_dock, first_tick)) = intervals.first() else {
            return Ok(());
        };
        let owner = world.combat_identity().ok_or(INVALID)?.owner;
        let freight = &world.freight_session.as_ref().ok_or(INVALID)?.state;
        if !freight.post_test_issues_have_markers(first_dock.sequence())
            || !lesson.post_test_acceptances_have_markers(first_dock.sequence(), first_tick)
        {
            return Err(INVALID);
        }
        let stock = crate::equipment::definition().map_err(|_| INVALID)?;
        for revision in freight
            .known_issue_revisions()
            .chain(lesson.known_acceptance_revisions())
        {
            if intervals
                .iter()
                .any(|&(start, end, _, _)| revision >= start && revision < end)
            {
                return Err(INVALID);
            }
            let Some(cargo) = self.cargo_fit_at(revision) else {
                continue;
            };
            let mut ledger = self.born_ledger(owner)?;
            let mut counters = [0; 2];
            for event in self
                .events
                .iter()
                .take_while(|event| event.revision <= revision)
            {
                ledger.replay(*event, &mut counters).map_err(|_| INVALID)?;
            }
            let budget = stock.for_player(world.xyzzy.medusa_at(revision));
            let cargo = u16::from(cargo.fitted);
            let mounts = u16::from(ledger.fuel_storage_count())
                + u16::from(ledger.fitted(ModuleSlot::UtilityFuelScoops).is_some())
                + u16::from(ledger.fitted(ModuleSlot::UtilitySalvageCutter).is_some())
                + u16::from(ledger.fitted(ModuleSlot::UtilityEcm).is_some())
                + cargo
                + emp.utility_mounts_at_revision(revision);
            if mounts > budget.utility_mounts_capacity
                || ledger.fitted_units() + cargo > budget.equipment_units_capacity
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlightInput;
    use crate::equipment::{Command, Event};
    use crate::flight::equipment::tests::{earned_from, journey};
    use crate::flight::{BondedAction, DispatchAction, ModuleAction, XyzzyAction};
    use crate::navigation::SystemId;

    fn accept<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|error| panic!("unexpected refusal: {error:?}"))
    }

    #[test]
    fn earlier_stored_and_refitted_cargo_saves_gain_a_bound_first_board_anchor() {
        let mut legacy = earned_from(accept(World::new_commander(2101)));
        let Event::Purchased { item, .. } =
            accept(legacy.request_equipment(Command::PurchaseCargoBay, legacy.snapshot().tick))
        else {
            panic!("missing paid cargo bay");
        };
        accept(legacy.request_equipment(Command::UnfitCargoBay(item), legacy.snapshot().tick));
        accept(legacy.request_refuel(legacy.snapshot().tick));
        legacy.modular.cargo_fit_history.clear();
        let archived = accept(legacy.save_bytes());

        for refit in [false, true] {
            let mut world = accept(World::from_save_bytes(&archived));
            if refit {
                accept(world.request_equipment(Command::FitCargoBay(item), world.snapshot().tick));
            }
            assert!(world.modular.cargo_fit_history.is_empty());
            for action in [
                ModuleAction::Dispatch(DispatchAction::OpenBoard),
                ModuleAction::Bonded(BondedAction::OpenBoard),
            ] {
                let tick = world.snapshot().tick;
                let review = accept(world.review_module(action, tick));
                accept(world.prepare_module(review, tick)).commit();
                world = accept(World::from_save_bytes(&accept(world.save_bytes())));
            }
            assert_eq!(world.modular.cargo_fit_history.len(), 1);
            assert_eq!(world.modular.cargo_fit_history[0].fitted, refit);
        }
    }

    #[test]
    fn a_non_board_capacity_event_cannot_authorize_a_legacy_anchor_on_continue() {
        let mut world = earned_from(accept(World::new_commander(2101)));
        let Event::Purchased { item, .. } =
            accept(world.request_equipment(Command::PurchaseCargoBay, world.snapshot().tick))
        else {
            panic!("missing paid cargo bay");
        };
        accept(world.request_equipment(Command::UnfitCargoBay(item), world.snapshot().tick));
        accept(world.request_refuel(world.snapshot().tick));
        world.modular.cargo_fit_history.clear();
        let tick = world.snapshot().tick;
        let review =
            accept(world.review_module(ModuleAction::Dispatch(DispatchAction::OpenBoard), tick));
        accept(world.prepare_module(review, tick)).commit();
        assert!(World::from_save_bytes(&accept(world.save_bytes())).is_ok());

        let first = world
            .modular
            .events
            .iter_mut()
            .find(|event| super::super::history::requires_history(event.action))
            .unwrap_or_else(|| panic!("missing first capacity event"));
        first.action = ModuleAction::Purchase {
            kind: super::super::ModuleKind::Cabin(super::super::CabinGrade::PackedStasis),
        };
        let account = world
            .commander_account
            .as_ref()
            .unwrap_or_else(|| panic!("missing commander"));
        assert_eq!(
            world.modular.validate_test_custody_history(
                &world,
                account,
                &world.emp,
                &world.navigation_trade,
                None
            ),
            Err(INVALID),
        );
        assert!(World::from_save_bytes(&accept(world.unchecked_test_save())).is_err());
    }

    #[test]
    fn stored_and_refitted_granted_bay_opens_first_boards_without_unlimited_fuel() {
        let mut world = accept(World::new_commander(2102));
        for action in [XyzzyAction::Enter, XyzzyAction::ToggleUnlimitedFuel] {
            let tick = world.snapshot().tick;
            let review = accept(world.review_xyzzy(action, tick));
            accept(world.prepare_xyzzy(review, tick)).commit();
        }
        let equipment = accept(
            world
                .equipment_snapshot()
                .ok_or("missing equipment snapshot"),
        );
        let item = accept(equipment.owned.ok_or("missing granted bay"));
        assert!(item.xyzzy);
        assert!(!accept(world.xyzzy_snapshot().ok_or("missing secret state")).unlimited_fuel);
        let credits = world.credits_tenths();
        let mut stored = world;
        accept(stored.request_equipment(Command::UnfitCargoBay(item.id), stored.snapshot().tick));
        assert!(stored.modular.cargo_fit_history.is_empty());
        let saved = accept(stored.save_bytes());
        for (refit, action) in [
            (false, ModuleAction::Dispatch(DispatchAction::OpenBoard)),
            (true, ModuleAction::Bonded(BondedAction::OpenBoard)),
        ] {
            let mut loaded = accept(World::from_save_bytes(&saved));
            if refit {
                accept(
                    loaded.request_equipment(Command::FitCargoBay(item.id), loaded.snapshot().tick),
                );
            }
            let tick = loaded.snapshot().tick;
            let review = accept(loaded.review_module(action, tick));
            accept(loaded.prepare_module(review, tick)).commit();
            let cold = accept(World::from_save_bytes(&accept(loaded.save_bytes())));
            assert_eq!(cold.modular.cargo_fit_history.len(), 1);
            assert_eq!(cold.modular.cargo_fit_history[0].fitted, refit);
            assert_eq!(cold.credits_tenths(), credits);
        }
    }

    #[test]
    fn cold_cargo_fit_refuses_a_tick_after_the_recorded_departure() {
        let mut world = earned_from(accept(World::new_commander(2101)));
        let Event::Purchased { item, .. } =
            accept(world.request_equipment(Command::PurchaseCargoBay, world.snapshot().tick))
        else {
            panic!("missing paid cargo bay");
        };
        accept(world.request_equipment(Command::UnfitCargoBay(item), world.snapshot().tick));
        accept(world.request_refuel(world.snapshot().tick));
        let docked = accept(world.save_bytes());
        accept(world.request_launch(world.snapshot().tick));
        accept(world.step(FlightInput::default()));
        accept(world.request_jump(SystemId::AVENOR, world.snapshot().tick));
        accept(world.step(FlightInput::default()));
        assert!(
            world
                .snapshot()
                .navigation
                .is_some_and(|nav| nav.travel.is_some())
        );
        assert_forged_fit_tick_fails(&world);

        world = accept(World::from_save_bytes(&docked));
        journey(&mut world, SystemId::AVENOR);
        assert_forged_fit_tick_fails(&world);
    }

    #[test]
    fn cold_freight_boards_refuse_a_tick_after_pending_departure() {
        for action in [
            ModuleAction::Dispatch(DispatchAction::OpenBoard),
            ModuleAction::Bonded(BondedAction::OpenBoard),
        ] {
            let mut world = accept(World::new_commander(2101));
            let tick = world.snapshot().tick;
            let review = accept(world.review_module(action, tick));
            assert_eq!(accept(world.prepare_module(review, tick)).commit(), 0);
            accept(world.request_launch(world.snapshot().tick));
            accept(world.step(FlightInput::default()));
            accept(world.request_jump(SystemId::RENAS, world.snapshot().tick));
            accept(world.step(FlightInput::default()));
            let valid = accept(world.save_bytes());
            let mut forged = accept(World::from_save_bytes(&valid));
            let event = forged
                .modular
                .events
                .last_mut()
                .unwrap_or_else(|| panic!("missing freight board receipt"));
            event.tick = forged.state.tick;
            let malformed = accept(forged.unchecked_test_save());
            assert!(World::from_save_bytes(&malformed).is_err());
        }
    }

    fn assert_forged_fit_tick_fails(world: &World) {
        let valid = accept(world.save_bytes());
        let mut forged = accept(World::from_save_bytes(&valid));
        let last = forged
            .modular
            .cargo_fit_history
            .last_mut()
            .unwrap_or_else(|| panic!("missing stored fit receipt"));
        last.tick = forged.state.tick;
        let malformed = accept(forged.unchecked_test_save());
        assert!(World::from_save_bytes(&malformed).is_err());
    }
}
