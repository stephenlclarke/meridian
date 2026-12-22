//! World-bound paid equipment commands; immutable snapshots grant no ownership or fit.
use super::{MissionError, World};
use crate::equipment::{self, Command, Event, Snapshot};
impl World {
    fn check_cargo_mount(&self, command: Command) -> Result<(), MissionError> {
        if self.modular.salvage_exchange_pending() {
            return Err(MissionError::Equipment(equipment::Error::Unavailable));
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let owned = account.equipment_state().owned();
        let adds = match command {
            Command::PurchaseCargoBay => owned.is_none(),
            Command::FitCargoBay(id) => owned.is_some_and(|i| i.id == id && !i.fitted),
            Command::UnfitCargoBay(_) => false,
        };
        if adds {
            let fit = self
                .modular_equipment_snapshot()
                .ok_or(MissionError::Equipment(equipment::Error::InvalidState))?;
            let allowance = self
                .maximum_medusa_fit_allowance(account)
                .map_err(|_| MissionError::Equipment(equipment::Error::InvalidState))?;
            if fit.utility_mounts_used.saturating_sub(allowance) >= fit.utility_mounts_capacity
                || fit.equipment_units_used.saturating_sub(allowance)
                    >= fit.equipment_units_capacity
            {
                return Err(MissionError::Equipment(equipment::Error::Unavailable));
            }
        }
        Ok(())
    }
    /// Current mount budget for a proposed shop purchase or owned bay refit.
    pub fn cargo_bay_mount_available(&self, command: Command) -> bool {
        self.check_cargo_mount(command).is_ok()
    }

    pub fn equipment_snapshot(&self) -> Option<Snapshot> {
        let account = self.commander_account.as_ref()?;
        let projection = self.reserved_service_projection().ok()?;
        let definition = account.equipment_definition().ok()?;
        let site = self
            .current_dock_context()
            .and_then(|dock| super::services::service_site(dock.system()));
        Some(Snapshot {
            definition,
            owned: account.equipment_state().owned(),
            hold_capacity_tonnes: account.hold_capacity(),
            used_tonnes: projection.used_tonnes,
            equipment_units_used: account.equipment_state().units_used(),
            utility_mounts_used: account.equipment_state().units_used(),
            current_offer: site.map(|site| definition.offer(site)),
            service_available: site.is_some() && !self.is_paused(),
        })
    }
    pub fn request_equipment(
        &mut self,
        command: Command,
        expected_tick: u64,
    ) -> Result<Event, MissionError> {
        if self.modular.history_active() {
            return self
                .prepare_equipment(command, expected_tick)
                .map(PreparedEquipment::commit)
                .map_err(|error| match error {
                    EquipmentPreparationError::Command(error) => error,
                    EquipmentPreparationError::Save(_) => {
                        MissionError::Equipment(equipment::Error::InvalidState)
                    }
                });
        }
        let facts = self.current_service_facts(expected_tick)?;
        self.check_cargo_mount(command)?;
        let reserved_capacity = self.navigation_trade.reservations().capacity
            + self.contract_hold_tonnes().map_err(MissionError::Service)?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let session = self
            .freight_session
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let (account, event) = account
            .prepare_equipment(&session.state, facts, command, reserved_capacity)
            .map_err(MissionError::Equipment)?;
        if matches!(event, Event::Purchased { .. }) || self.modular.has_test_cargo_history() {
            let dock = self.current_dock_context().ok_or(MissionError::NotDocked)?;
            self.modular
                .record_test_cargo_fit(&account, dock, expected_tick)
                .map_err(|_| MissionError::SequenceExhausted)?;
        }
        self.commander_account = Some(account);
        Ok(event)
    }
}

#[cfg(test)]
pub(super) mod tests;

/// Prospective cargo fitting keeps the live account unchanged until durable publication.
pub struct PreparedEquipment<'a> {
    world: &'a mut World,
    account: crate::freight::g02::CommanderAccount,
    modular: super::modular::State,
    event: Event,
    bytes: Vec<u8>,
}
#[derive(Debug)]
pub enum EquipmentPreparationError {
    Command(MissionError),
    Save(crate::save::SaveError),
}
impl core::fmt::Display for EquipmentPreparationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Command(error) => write!(f, "{error}"),
            Self::Save(error) => write!(f, "{error}"),
        }
    }
}
impl std::error::Error for EquipmentPreparationError {}
impl PreparedEquipment<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn event(&self) -> Event {
        self.event
    }
    pub fn commit(self) -> Event {
        self.world.commander_account = Some(self.account);
        self.world.modular = self.modular;
        self.event
    }
}
impl World {
    pub fn prepare_equipment(
        &mut self,
        command: Command,
        tick: u64,
    ) -> Result<PreparedEquipment<'_>, EquipmentPreparationError> {
        let command_error = EquipmentPreparationError::Command;
        let facts = self.current_service_facts(tick).map_err(command_error)?;
        self.check_cargo_mount(command).map_err(command_error)?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or_else(|| command_error(MissionError::NoCommander))?;
        let session = self
            .freight_session
            .as_ref()
            .ok_or_else(|| command_error(MissionError::NoCommander))?;
        let (account, event) = account
            .prepare_equipment(
                &session.state,
                facts,
                command,
                self.navigation_trade.reservations().capacity
                    + self
                        .contract_hold_tonnes()
                        .map_err(|error| command_error(MissionError::Service(error)))?,
            )
            .map_err(|error| command_error(MissionError::Equipment(error)))?;
        let mut modular = self.modular.clone();
        let dock = self
            .current_dock_context()
            .ok_or_else(|| command_error(MissionError::NotDocked))?;
        if matches!(event, Event::Purchased { .. }) || modular.has_test_cargo_history() {
            modular
                .record_test_cargo_fit(&account, dock, tick)
                .map_err(EquipmentPreparationError::Save)?;
        }
        modular.record_bay(&account, dock);
        let bytes = self
            .save_bytes_with_modules(&account, &modular)
            .map_err(EquipmentPreparationError::Save)?;
        Ok(PreparedEquipment {
            world: self,
            account,
            modular,
            event,
            bytes,
        })
    }
}
