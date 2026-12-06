//! Ordinary Cedamar clinic service, frozen L337 l337-cold-chain, 19a177e6.
mod persistence;

use super::{AccountEffect, AccountEvent, World};
use crate::freight::g02::CommanderAccount;
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::SaveError;

const STOCK: usize = 6;
const BUDGET: u64 = 2700 * 60;
const REWARD: u32 = 4050;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClinicAction {
    Collect,
    VerifyArrival(u8),
    Receive(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Contact {
    pub(super) dock: DockContext,
    pub(super) tick: u64,
    pub(super) clock: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Received(Contact, u64),
    Expired(u64),
    Lost { clock: u64, revision: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sample {
    pickup: Contact,
    pickup_revision: u64,
    objective: Option<Contact>,
    end: Option<End>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct State {
    // The row ordinal is the original unit serial in this commander's finite clinic batch.
    samples: Vec<Sample>,
}

impl State {
    pub(super) fn active(&self) -> u16 {
        self.samples.iter().filter(|s| s.end.is_none()).count() as u16
    }
    pub(super) fn issued(&self) -> usize {
        self.samples.len()
    }
    pub(super) fn received(&self) -> u32 {
        self.samples
            .iter()
            .filter(|s| matches!(s.end, Some(End::Received(..))))
            .count() as u32
    }
    pub(super) fn income(&self) -> u32 {
        self.received() * REWARD
    }
    pub(super) fn revisions(&self) -> u64 {
        self.issued() as u64
            + self
                .samples
                .iter()
                .filter(|sample| sample.end.is_some())
                .count() as u64
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.samples.iter().flat_map(|s| {
            let terminal = s.end.map(|end| AccountEvent {
                revision: end.revision(),
                effect: AccountEffect::Reward(if matches!(end, End::Received(..)) {
                    REWARD
                } else {
                    0
                }),
            });
            std::iter::once(AccountEvent {
                revision: s.pickup_revision,
                effect: AccountEffect::Reward(0),
            })
            .chain(terminal)
        })
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> + '_ {
        self.samples.iter().flat_map(|s| {
            std::iter::once((s.pickup_revision, 1)).chain(s.end.map(|e| (e.revision(), -1)))
        })
    }
}

impl End {
    fn revision(self) -> u64 {
        match self {
            Self::Received(_, rev) | Self::Expired(rev) | Self::Lost { revision: rev, .. } => rev,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClinicReview {
    pub action: ClinicAction,
    pub serial: u8,
    pub remaining_ticks: u64,
    dock: DockContext,
    epoch: u64,
    revision: u64,
}

pub(super) enum Change {
    Clinic(State),
    Repair(super::repair_loop::State),
}
impl Change {
    fn swap(&mut self, world: &mut World) {
        match self {
            Self::Clinic(state) => std::mem::swap(state, &mut world.cold_chain),
            Self::Repair(state) => std::mem::swap(state, &mut world.repair_loop),
        }
    }
}

pub struct PreparedClinic<'a> {
    world: &'a mut World,
    change: Change,
    account: CommanderAccount,
    bytes: Vec<u8>,
}
impl PreparedClinic<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn commit(mut self) {
        self.change.swap(self.world);
        self.world.commander_account = Some(self.account);
    }
}

impl World {
    pub fn oldest_clinic_sample(&self) -> Option<(u8, u64)> {
        self.cold_chain
            .samples
            .iter()
            .enumerate()
            .find(|(_, s)| s.end.is_none())
            .map(|(index, s)| {
                (
                    (index + 1) as u8,
                    BUDGET.saturating_sub(self.combat.physical_tick() - s.pickup.clock),
                )
            })
    }

    pub fn review_clinic_desk(&self) -> Result<ClinicReview, &'static str> {
        if self
            .current_dock_context()
            .is_some_and(|dock| dock.system() == SystemId::CELALEN)
        {
            let (id, _) = self
                .oldest_clinic_sample()
                .ok_or("No viable clinic sample on board")?;
            let stage = if self.cold_chain.samples[usize::from(id - 1)]
                .objective
                .is_some()
            {
                ClinicAction::Receive(id)
            } else {
                ClinicAction::VerifyArrival(id)
            };
            self.review_clinic(stage)
        } else {
            self.review_clinic(ClinicAction::Collect)
        }
    }

    pub(super) fn review_celalen_leg(&self) -> Result<(), &'static str> {
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let leg = self
            .navigation_catalogue
            .as_ref()
            .and_then(|catalogue| {
                catalogue
                    .distance_ly(SystemId::CEDAMAR, SystemId::CELALEN)
                    .ok()
            })
            .ok_or("The clinic destination is unavailable")?;
        let range = self
            .jump_reach_ly()
            .unwrap_or_default()
            .min(f64::from(account.fuel_tenths()) / 10.0);
        if range < leg {
            return Err("Pickup requires enough fuel and drive range to reach Celalen");
        }
        Ok(())
    }

    pub fn review_clinic(&self, action: ClinicAction) -> Result<ClinicReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Dock at the clinic main orbital")?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let session = self.freight_session.as_ref().ok_or("Commander required")?;
        if self.is_paused()
            || dock.origin() != DockOrigin::PhysicalEntry
            || self
                .combat_snapshot()
                .is_none_or(|combat| combat.player.destroyed)
        {
            return Err("A live physical clinic arrival is required");
        }
        let (serial, remaining_ticks) = match action {
            ClinicAction::Collect => {
                if dock.system() != SystemId::CEDAMAR {
                    return Err("Collect at Cedamar clinic");
                }
                if self.cold_chain.samples.len() >= STOCK {
                    return Err("Cedamar's six samples are exhausted");
                }
                if self.test_tank_overfit() || !self.original_service_has_capacity() {
                    return Err("No available ordinary service slot");
                }
                self.review_celalen_leg()?;
                let cargo = self
                    .service_snapshot()
                    .ok_or("Cargo manifest unavailable")?;
                if cargo.used_tonnes >= cargo.hold_capacity_tonnes {
                    return Err("One free cargo tonne is required");
                }
                (self.cold_chain.samples.len() as u8 + 1, BUDGET)
            }
            ClinicAction::VerifyArrival(serial) | ClinicAction::Receive(serial) => {
                let sample = self
                    .cold_chain
                    .samples
                    .get(usize::from(serial.checked_sub(1).ok_or("Unknown sample")?))
                    .ok_or("Unknown sample")?;
                if dock.system() != SystemId::CELALEN
                    || sample.pickup.dock.ship() != dock.ship()
                    || sample.pickup.dock.owner() != dock.owner()
                    || dock.visit() <= sample.pickup.dock.visit()
                    || sample.end.is_some()
                {
                    return Err("This original sample must reach the Celalen receiver");
                }
                if matches!(action, ClinicAction::Receive(_)) != sample.objective.is_some() {
                    return Err("Review the current clinic stage");
                }
                let remaining =
                    BUDGET.saturating_sub(self.combat.physical_tick() - sample.pickup.clock);
                if remaining == 0 {
                    return Err("Sample integrity has expired");
                }
                (serial, remaining)
            }
        };
        Ok(ClinicReview {
            action,
            serial,
            remaining_ticks,
            dock,
            epoch: session.epoch(),
            revision: account.revision(),
        })
    }

    pub fn prepare_clinic(
        &mut self,
        review: ClinicReview,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        if self.review_clinic(review.action)? != review {
            return Err("Clinic review has changed");
        }
        let contact = Contact {
            dock: review.dock,
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
        };
        let mut state = self.cold_chain.clone();
        let mut reward = 0;
        let account_change = !matches!(review.action, ClinicAction::VerifyArrival(_));
        let revision = review
            .revision
            .checked_add(u64::from(account_change))
            .ok_or("Account revision exhausted")?;
        match review.action {
            ClinicAction::Collect => state.samples.push(Sample {
                pickup: contact,
                pickup_revision: revision,
                objective: None,
                end: None,
            }),
            ClinicAction::VerifyArrival(i) => {
                state.samples[usize::from(i - 1)].objective = Some(contact)
            }
            ClinicAction::Receive(i) => {
                reward = REWARD;
                state.samples[usize::from(i - 1)].end = Some(End::Received(contact, revision));
            }
        }
        let tonnes = state.active() + self.repair_loop.tonnes();
        self.prepare_wayfarer_change(Change::Clinic(state), tonnes, reward, revision)
    }
    pub(super) fn prepare_wayfarer_change(
        &mut self,
        mut change: Change,
        tonnes: u16,
        reward: u32,
        revision: u64,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?
            .prepare_service_cargo_account(tonnes, reward, revision)
            .ok_or("Payment exceeds account capacity")?;
        let old_account = self.commander_account.replace(account);
        change.swap(self);
        let bytes = self.save_bytes();
        change.swap(self);
        let account = std::mem::replace(&mut self.commander_account, old_account)
            .ok_or("Commander required")?;
        Ok(PreparedClinic {
            world: self,
            change,
            account,
            bytes: bytes.map_err(|_| "Custody history could not be saved")?,
        })
    }

    pub(super) fn observe_clinic(&mut self) {
        if self.cold_chain.active() == 0 {
            return;
        }
        let clock = self.combat.physical_tick();
        let lost = !self.pulse.alive();
        let Some(account) = &mut self.commander_account else {
            return;
        };
        for sample in &mut self.cold_chain.samples {
            if sample.end.is_none() && (clock - sample.pickup.clock >= BUDGET || lost) {
                let revision = account.release_service_cargo(1);
                sample.end = Some(if lost {
                    End::Lost { clock, revision }
                } else {
                    End::Expired(revision)
                });
            }
        }
    }
    pub fn clinic_family_completed(&self) -> bool {
        self.cold_chain.received() > 0
    }
}

#[cfg(test)]
mod tests;
