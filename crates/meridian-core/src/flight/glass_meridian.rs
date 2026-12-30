//! Captain Elara Venn's original Glass Meridian commission at Avenor.
use std::sync::{Arc, Weak};

use super::World;
use crate::navigation::{DockContext, SystemId};
use crate::save::{Reader, SaveError, Writer, checksum};
pub(super) mod case;
pub mod clocks;
mod reservations;
#[cfg(test)]
mod tests;

const INVALID: SaveError = SaveError::InvalidState("invalid Glass Meridian commission");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Permission {
    dock: DockContext,
    tick: u64,
    physical_tick: u64,
    account_revision: u64,
    fit_revision: u64,
    medusa: bool,
    case: reservations::Case,
}

impl Permission {
    pub(super) fn revision(self) -> u64 {
        self.account_revision
    }
    fn original_case(
        dock: DockContext,
        tick: u64,
        clock: u64,
        account_revision: u64,
        fit_revision: u64,
        medusa: bool,
    ) -> Option<reservations::Case> {
        let mut w = Writer::new();
        w.bytes
            .extend(b"l337.glass-meridian/c01-reservation-case-v1");
        dock.encode_save(&mut w);
        w.u64(tick);
        w.u64(clock);
        w.u64(account_revision);
        w.u64(fit_revision);
        w.bool(medusa);
        reservations::Case::issue(checksum(&w.bytes), clock)
    }

    pub(super) fn validate(self, world: &World) -> Result<(), SaveError> {
        let nav = world.navigation.ok_or(INVALID)?;
        let account = world.commander_account.as_ref().ok_or(INVALID)?;
        super::ammunition::validate_berth_event(
            world,
            account,
            self.dock,
            self.tick,
            self.account_revision,
            None,
        )?;
        if self.dock.system() != SystemId::AVENOR
            || self.physical_tick > self.tick
            || self.physical_tick > world.combat.physical_tick()
            || world
                .damage
                .berth_clock(self.dock.sequence())
                .is_some_and(|clock| clock != self.physical_tick)
            || self.tick - self.physical_tick
                > world
                    .state
                    .tick
                    .saturating_sub(world.combat.physical_tick())
            || world.xyzzy.medusa_at(self.account_revision) != self.medusa
            || world
                .modular
                .ledger_at_revision(nav.owner().seed(), self.account_revision)?
                .revision
                != self.fit_revision
            || world.jump_journal.visited_systems(self.tick).len() < 3
            || world.discovery.count_at(self.tick) < 2
            || Self::original_case(
                self.dock,
                self.tick,
                self.physical_tick,
                self.account_revision,
                self.fit_revision,
                self.medusa,
            ) != Some(self.case)
        {
            return Err(INVALID);
        }
        world
            .jump_journal
            .validate_passenger_berth(self.dock, self.tick)
    }

    pub(super) fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
        w.u64(self.physical_tick);
        w.u64(self.account_revision);
        w.u64(self.fit_revision);
        w.bool(self.medusa);
        w.u64(self.case.clinic_prefix);
        w.u64(self.case.freight_prefix);
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            physical_tick: r.u64()?,
            account_revision: r.u64()?,
            fit_revision: r.u64()?,
            medusa: r.bool()?,
            case: reservations::Case {
                clinic_prefix: r.u64()?,
                freight_prefix: r.u64()?,
            },
        })
    }
}

#[derive(Debug, Clone)]
pub struct GlassMeridianReview {
    dock: DockContext,
    account_revision: u64,
    fit_revision: u64,
    epoch: u64,
    session: Weak<()>,
}

impl World {
    pub fn glass_meridian_accepted(&self) -> bool {
        self.glass_meridian.is_some()
    }

    pub fn review_glass_meridian(&self) -> Result<GlassMeridianReview, &'static str> {
        if self.glass_meridian.is_some() {
            return Err("Venn's commission is already in your log.");
        }
        let dock = self
            .current_dock_context()
            .filter(|d| d.system() == SystemId::AVENOR)
            .ok_or("Review Venn's commission at Avenor main orbital.")?;
        if self.is_paused()
            || self.state.station != self.station_data.as_ref().map(|s| s.station_pose())
            || self.combat_snapshot().is_none_or(|s| s.player.destroyed)
        {
            return Err("Use the living Avenor berth with an active commander.");
        }
        if self.jump_journal.visited_systems(self.state.tick).len() < 3 {
            return Err("Visit three distinct systems first.");
        }
        if self.identified_ship_count() < 2 {
            return Err("Identify two different ship types with fitted Identification targeting.");
        }
        if !self.original_mission_has_record_capacity() {
            return Err("Commander mission capacity is full.");
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or("No commander account.")?;
        let fit = self
            .modular
            .ledger(self, account)
            .map_err(|_| "Cannot verify the current fitting.")?;
        Ok(GlassMeridianReview {
            dock,
            account_revision: account.revision(),
            fit_revision: fit.revision,
            epoch: self
                .freight_session
                .as_ref()
                .ok_or("No live berth.")?
                .epoch(),
            session: Arc::downgrade(&self.mining_scope),
        })
    }

    pub fn prepare_glass_meridian(
        &mut self,
        reviewed: &GlassMeridianReview,
    ) -> Result<PreparedCommission<'_>, String> {
        let current = self.review_glass_meridian()?;
        if !current.session.ptr_eq(&reviewed.session)
            || current.epoch != reviewed.epoch
            || current.dock != reviewed.dock
            || current.account_revision != reviewed.account_revision
            || current.fit_revision != reviewed.fit_revision
        {
            return Err(
                "The commander, berth or fitting changed. Review Venn's terms again.".into(),
            );
        }
        let tick = self.state.tick;
        let clock = self.combat.physical_tick();
        let medusa = self.xyzzy_medusa_active();
        let permission = Permission {
            dock: current.dock,
            tick,
            physical_tick: clock,
            fit_revision: current.fit_revision,
            account_revision: current.account_revision,
            medusa,
            case: Permission::original_case(
                current.dock,
                tick,
                clock,
                current.account_revision,
                current.fit_revision,
                medusa,
            )
            .ok_or("Reservation case could not be issued.")?,
        };
        self.glass_meridian = Some(permission);
        let bytes = self.save_bytes();
        self.glass_meridian = None;
        Ok(PreparedCommission {
            world: self,
            permission,
            bytes: bytes.map_err(|e| e.to_string())?,
        })
    }
}

pub struct PreparedCommission<'a> {
    world: &'a mut World,
    permission: Permission,
    bytes: Vec<u8>,
}

impl PreparedCommission<'_> {
    pub fn publish_with<T, E>(self, publish: impl FnOnce(&[u8]) -> Result<T, E>) -> Result<T, E> {
        let result = publish(&self.bytes)?;
        self.world.glass_meridian = Some(self.permission);
        Ok(result)
    }
}
