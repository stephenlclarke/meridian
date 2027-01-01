//! Ordinary Cedamar clinic service, frozen L337 l337-cold-chain, 19a177e6.
mod persistence;
mod seed_custody;
use seed_custody::{Custodian, Custody};

use super::{AccountEffect, AccountEvent, World};
use crate::freight::g02::CommanderAccount;
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::SaveError;

pub(super) const STOCK: usize = 6;
const BUDGET: u64 = 2700 * 60;
const REWARD: u32 = 4050;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Service {
    #[default]
    Clinic,
    Seeds,
}
impl Service {
    fn source(self) -> SystemId {
        match self {
            Self::Clinic => SystemId::CEDAMAR,
            Self::Seeds => SystemId::CELALEN,
        }
    }
    fn destination(self) -> SystemId {
        match self {
            Self::Clinic => SystemId::CELALEN,
            Self::Seeds => SystemId::CEDAMAR,
        }
    }
    fn tonnes(self) -> u16 {
        match self {
            Self::Clinic => 1,
            Self::Seeds => 3,
        }
    }
    fn reward(self) -> u32 {
        match self {
            Self::Clinic => REWARD,
            Self::Seeds => 6050,
        }
    }
    fn state(self, world: &World) -> &State {
        match self {
            Self::Clinic => &world.cold_chain,
            Self::Seeds => &world.seeds,
        }
    }
}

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
    release: Option<Custody>,
    acceptance: Option<Custody>,
    objective: Option<Contact>,
    end: Option<End>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct State {
    // The row ordinal is the original unit serial in this commander's finite clinic batch.
    samples: Vec<Sample>,
    service: Service,
}

impl State {
    pub(super) fn seeds() -> Self {
        Self {
            service: Service::Seeds,
            ..Self::default()
        }
    }
    pub(super) fn tonnes(&self) -> u16 {
        self.active() * self.service.tonnes()
    }
    pub(super) fn active(&self) -> u16 {
        self.samples.iter().filter(|s| s.end.is_none()).count() as u16
    }
    /// A lost sample retains one clock and one revision beyond the existing outcome tag.
    pub(super) fn outcome_reserve_bytes(&self) -> usize {
        2 * size_of::<u64>() * usize::from(self.active())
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
        self.received() * self.service.reward()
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
                    self.service.reward()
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
            let tonnes = self.service.tonnes() as i16;
            std::iter::once((s.pickup_revision, tonnes))
                .chain(s.end.map(|e| (e.revision(), -tonnes)))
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
    service: Service,
    dock: DockContext,
    epoch: u64,
    revision: u64,
}

impl ClinicReview {
    pub fn is_seed_transfer(self) -> bool {
        self.service == Service::Seeds
    }
}

pub(super) enum Change {
    Clinic(State),
    Repair(super::repair_loop::State),
    Seeds(State),
    Relief(super::field_relief::State),
    Recorder(Box<super::record_recovery::State>),
}
impl Change {
    fn reserved_tonnes(&self) -> u16 {
        match self {
            Self::Clinic(s) | Self::Seeds(s) => s.tonnes(),
            Self::Repair(s) => s.tonnes(),
            Self::Relief(s) => s.tonnes(),
            Self::Recorder(s) => s.reserved(),
        }
    }
    fn swap(&mut self, world: &mut World) {
        match self {
            Self::Recorder(state) => std::mem::swap(state.as_mut(), &mut world.record_recovery),
            Self::Relief(state) => std::mem::swap(state, &mut world.field_relief),
            Self::Seeds(state) => std::mem::swap(state, &mut world.seeds),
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
        self.oldest_perishable(Service::Clinic)
    }
    pub fn oldest_seed_lot(&self) -> Option<(u8, u64)> {
        self.oldest_perishable(Service::Seeds)
    }
    fn oldest_perishable(&self, service: Service) -> Option<(u8, u64)> {
        service
            .state(self)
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
        self.review_perishable_desk(Service::Clinic)
    }
    pub fn review_seed_desk(&self) -> Result<ClinicReview, &'static str> {
        self.review_perishable_desk(Service::Seeds)
    }
    fn review_perishable_desk(&self, service: Service) -> Result<ClinicReview, &'static str> {
        if self
            .current_dock_context()
            .is_some_and(|dock| dock.system() == service.destination())
        {
            let (id, _) = self
                .oldest_perishable(service)
                .ok_or("No viable consignment for this receiver")?;
            let stage = if service.state(self).samples[usize::from(id - 1)]
                .objective
                .is_some()
            {
                ClinicAction::Receive(id)
            } else {
                ClinicAction::VerifyArrival(id)
            };
            self.review_perishable(service, stage)
        } else {
            self.review_perishable(service, ClinicAction::Collect)
        }
    }

    pub(super) fn review_celalen_leg(&self) -> Result<(), &'static str> {
        self.review_perishable_leg(Service::Clinic)
    }
    fn review_perishable_leg(&self, service: Service) -> Result<(), &'static str> {
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let leg = self
            .navigation_catalogue
            .as_ref()
            .and_then(|catalogue| {
                catalogue
                    .distance_ly(service.source(), service.destination())
                    .ok()
            })
            .ok_or("The clinic destination is unavailable")?;
        let range = self
            .jump_reach_ly()
            .unwrap_or_default()
            .min(f64::from(account.fuel_tenths()) / 10.0);
        if range < leg {
            return Err(match service {
                Service::Clinic => "Pickup requires enough fuel and drive range to reach Celalen",
                Service::Seeds => "Pickup requires enough fuel and drive range to reach Cedamar",
            });
        }
        Ok(())
    }

    pub fn review_clinic(&self, action: ClinicAction) -> Result<ClinicReview, &'static str> {
        self.review_perishable(Service::Clinic, action)
    }
    pub fn review_seed_transfer(&self, action: ClinicAction) -> Result<ClinicReview, &'static str> {
        self.review_perishable(Service::Seeds, action)
    }
    fn review_perishable(
        &self,
        service: Service,
        action: ClinicAction,
    ) -> Result<ClinicReview, &'static str> {
        let stock = service.state(self);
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
                if dock.system() != service.source() {
                    return Err(match service {
                        Service::Clinic => "Collect at Cedamar clinic",
                        Service::Seeds => "Collect at Celalen seed bank",
                    });
                }
                if stock.samples.len() >= STOCK {
                    return Err(match service {
                        Service::Clinic => "Cedamar's six samples are exhausted",
                        Service::Seeds => "Celalen's six seed lots are exhausted",
                    });
                }
                if self.test_tank_overfit() || !self.original_service_has_capacity() {
                    return Err("No available ordinary service slot");
                }
                self.review_perishable_leg(service)?;
                let cargo = self
                    .service_snapshot()
                    .ok_or("Cargo manifest unavailable")?;
                if cargo.hold_capacity_tonnes.saturating_sub(cargo.used_tonnes) < service.tonnes() {
                    return Err(match service {
                        Service::Clinic => "One free cargo tonne is required",
                        Service::Seeds => "Three free cargo tonnes are required",
                    });
                }
                (stock.samples.len() as u8 + 1, BUDGET)
            }
            ClinicAction::VerifyArrival(serial) | ClinicAction::Receive(serial) => {
                let sample = stock
                    .samples
                    .get(usize::from(serial.checked_sub(1).ok_or("Unknown sample")?))
                    .ok_or("Unknown sample")?;
                if dock.system() != service.destination()
                    || sample.pickup.dock.ship() != dock.ship()
                    || sample.pickup.dock.owner() != dock.owner()
                    || dock.visit() <= sample.pickup.dock.visit()
                    || sample.end.is_some()
                {
                    return Err("Carry the original consignment to its receiving station");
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
            service,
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
        if self.review_perishable(review.service, review.action)? != review {
            return Err("Clinic review has changed");
        }
        let contact = Contact {
            dock: review.dock,
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
        };
        let mut state = review.service.state(self).clone();
        let mut reward = 0;
        let account_change = !matches!(review.action, ClinicAction::VerifyArrival(_));
        let revision = review
            .revision
            .checked_add(u64::from(account_change))
            .ok_or("Account revision exhausted")?;
        match review.action {
            ClinicAction::Collect => state.samples.push(Sample {
                pickup: contact,
                release: (review.service == Service::Seeds).then(|| {
                    Custody::new(Custodian::Release, review.serial, review.epoch, contact)
                }),
                acceptance: None,
                pickup_revision: revision,
                objective: None,
                end: None,
            }),
            ClinicAction::VerifyArrival(i) => {
                state.samples[usize::from(i - 1)].objective = Some(contact)
            }
            ClinicAction::Receive(i) => {
                reward = review.service.reward();
                if review.service == Service::Seeds {
                    state.samples[usize::from(i - 1)].acceptance =
                        Some(Custody::new(Custodian::Receiver, i, review.epoch, contact));
                }
                state.samples[usize::from(i - 1)].end = Some(End::Received(contact, revision));
            }
        }
        let change = match review.service {
            Service::Clinic => Change::Clinic(state),
            Service::Seeds => Change::Seeds(state),
        };
        self.prepare_wayfarer_change(change, reward, revision)
    }
    pub(super) fn prepare_wayfarer_change(
        &mut self,
        mut change: Change,
        reward: u32,
        revision: u64,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        let after = change.reserved_tonnes();
        change.swap(self);
        let before = change.reserved_tonnes();
        let Some(account) = self.commander_account.as_ref().and_then(|account| {
            account.prepare_service_cargo_delta(before, after, reward, revision)
        }) else {
            change.swap(self);
            return Err("Cargo or payment exceeds account capacity");
        };
        let old_account = self.commander_account.replace(account);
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
        if self.cold_chain.active() + self.seeds.active() == 0 {
            return;
        }
        let clock = self.combat.physical_tick();
        let lost = !self.pulse.alive();
        let Some(account) = &mut self.commander_account else {
            return;
        };
        for state in [&mut self.cold_chain, &mut self.seeds] {
            for sample in &mut state.samples {
                if sample.end.is_none() && (clock - sample.pickup.clock >= BUDGET || lost) {
                    let revision = account.release_service_cargo(state.service.tonnes());
                    sample.end = Some(if lost {
                        End::Lost { clock, revision }
                    } else {
                        End::Expired(revision)
                    });
                }
            }
        }
    }
    pub fn seed_transfer_completed(&self) -> bool {
        self.seeds.received() > 0
    }
    pub fn clinic_family_completed(&self) -> bool {
        self.cold_chain.received() > 0
    }
}

#[cfg(test)]
mod tests;
