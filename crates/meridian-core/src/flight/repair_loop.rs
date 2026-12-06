//! Original W02 serialised transport-only Fuel Scoops loan.
use super::{
    AccountEffect, AccountEvent, PreparedClinic, World,
    cold_chain::{Change, Contact},
};
use crate::{
    navigation::{DockContext, DockOrigin, SystemId},
    save::{Reader, SaveError, Writer},
};

const STOCK: usize = 6;
const TONNES: u16 = 2;
const FEE: u32 = 6100;
const INVALID: SaveError = SaveError::InvalidState("repair unit custody");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairAction {
    Collect,
    Restore(u8),
    Return(u8),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepairReview {
    pub action: RepairAction,
    pub serial: u8,
    dock: DockContext,
    revision: u64,
    epoch: u64,
}

#[derive(Debug, Clone, Copy)]
struct Recorded {
    contact: Contact,
    revision: u64,
}
impl Recorded {
    fn encode(self, w: &mut Writer) {
        self.contact.encode(w);
        w.u64(self.revision);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            contact: Contact::decode(r)?,
            revision: r.u64()?,
        })
    }
    fn follows(self, prior: Self) -> bool {
        self.revision > prior.revision
            && self.contact.dock.visit() > prior.contact.dock.visit()
            && self.contact.tick > prior.contact.tick
            && self.contact.clock > prior.contact.clock
    }
}
#[derive(Debug, Clone, Copy)]
enum Settlement {
    Returned(Recorded),
    Lost { clock: u64, revision: u64 },
}
impl Settlement {
    fn revision(self) -> u64 {
        match self {
            Self::Returned(r) => r.revision,
            Self::Lost { revision, .. } => revision,
        }
    }
}
#[derive(Debug, Clone, Copy)]
struct Unit {
    issue: Recorded,
    restored: Option<Recorded>,
    settlement: Option<Settlement>,
}
/// Serial is the unit's immutable one-based index in this commander's Cedamar repair batch.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    units: Vec<Unit>,
}

impl State {
    pub(super) fn issued(&self) -> usize {
        self.units.len()
    }
    pub(super) fn active(&self) -> u16 {
        self.units.iter().filter(|u| u.settlement.is_none()).count() as u16
    }
    pub(super) fn tonnes(&self) -> u16 {
        self.active() * TONNES
    }
    pub(super) fn completed(&self) -> u32 {
        self.units
            .iter()
            .filter(|u| matches!(u.settlement, Some(Settlement::Returned(_))))
            .count() as u32
    }
    pub(super) fn income(&self) -> u32 {
        self.completed() * FEE
    }
    pub(super) fn revisions(&self) -> u64 {
        self.account_events().count() as u64
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.units.iter().flat_map(|unit| {
            let end = unit.settlement.map(|end| {
                (
                    end.revision(),
                    if matches!(end, Settlement::Returned(_)) {
                        FEE
                    } else {
                        0
                    },
                )
            });
            std::iter::once((unit.issue.revision, 0))
                .chain(unit.restored.map(|r| (r.revision, 0)))
                .chain(end)
                .map(|(revision, amount)| AccountEvent {
                    revision,
                    effect: AccountEffect::Reward(amount),
                })
        })
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> + '_ {
        self.units.iter().flat_map(|unit| {
            std::iter::once((unit.issue.revision, 2))
                .chain(unit.settlement.map(|s| (s.revision(), -2)))
        })
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u8(self.units.len() as u8);
        for unit in &self.units {
            unit.issue.encode(w);
            w.option(unit.restored.as_ref(), |w, c| c.encode(w));
            match unit.settlement {
                None => w.u8(0),
                Some(Settlement::Returned(c)) => {
                    w.u8(1);
                    c.encode(w);
                }
                Some(Settlement::Lost { clock, revision }) => {
                    w.u8(2);
                    w.u64(clock);
                    w.u64(revision);
                }
            }
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if !(1..=STOCK).contains(&count) {
            return Err(INVALID);
        }
        let mut units = Vec::with_capacity(count);
        for _ in 0..count {
            units.push(Unit {
                issue: Recorded::decode(r)?,
                restored: r.option(Recorded::decode)?,
                settlement: match r.u8()? {
                    0 => None,
                    1 => Some(Settlement::Returned(Recorded::decode(r)?)),
                    2 => Some(Settlement::Lost {
                        clock: r.u64()?,
                        revision: r.u64()?,
                    }),
                    _ => return Err(INVALID),
                },
            });
        }
        Ok(Self { units })
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let mut previous = None;
        for unit in &self.units {
            let issue = unit.issue;
            issue.contact.validate(SystemId::CEDAMAR, world)?;
            if issue.revision == 0
                || previous.is_some_and(|p: Recorded| {
                    p.revision >= issue.revision
                        || p.contact.tick > issue.contact.tick
                        || p.contact.clock > issue.contact.clock
                })
            {
                return Err(INVALID);
            }
            previous = Some(issue);
            if let Some(service) = unit.restored {
                service.contact.validate(SystemId::CELALEN, world)?;
                if !service.follows(issue) {
                    return Err(INVALID);
                }
            }
            match unit.settlement {
                Some(Settlement::Returned(c)) => {
                    c.contact.validate(SystemId::CEDAMAR, world)?;
                    if !c.follows(unit.restored.ok_or(INVALID)?) {
                        return Err(INVALID);
                    }
                }
                Some(Settlement::Lost { clock, revision }) => {
                    let prior = unit.restored.unwrap_or(issue);
                    if world.pulse.alive()
                        || clock != world.combat.physical_tick()
                        || clock < prior.contact.clock
                        || revision <= prior.revision
                    {
                        return Err(INVALID);
                    }
                }
                None if !world.pulse.alive() => return Err(INVALID),
                _ => {}
            }
        }
        Ok(())
    }
}
impl World {
    /// The serial and actual service operation stay with the same transport-only item.
    pub fn held_repair_units(&self) -> impl Iterator<Item = (u8, Option<u64>)> + '_ {
        self.repair_loop
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.settlement.is_none())
            .map(|(i, u)| (i as u8 + 1, u.restored.map(|service| service.revision)))
    }
    pub fn repair_loop_completed(&self) -> bool {
        self.repair_loop.completed() > 0
    }
    pub fn review_repair_desk(&self) -> Result<RepairReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Dock at the Cedamar owner or Celalen workshop")?;
        let serial = self
            .repair_loop
            .units
            .iter()
            .enumerate()
            .find(|(_, u)| {
                u.settlement.is_none()
                    && ((dock.system() == SystemId::CEDAMAR && u.restored.is_some())
                        || (dock.system() == SystemId::CELALEN && u.restored.is_none()))
            })
            .map(|(i, _)| i as u8 + 1);
        let action = match (dock.system(), serial) {
            (SystemId::CEDAMAR, Some(id)) => RepairAction::Return(id),
            (SystemId::CEDAMAR, None) => RepairAction::Collect,
            (SystemId::CELALEN, Some(id)) => RepairAction::Restore(id),
            _ => return Err("No original failed loan unit is awaiting service here"),
        };
        self.review_repair(action)
    }
    pub fn review_repair(&self, action: RepairAction) -> Result<RepairReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Reach the actual main orbital")?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let epoch = self
            .freight_session
            .as_ref()
            .ok_or("Commander required")?
            .epoch();
        if dock.origin() != DockOrigin::PhysicalEntry || self.is_paused() || !self.pulse.alive() {
            return Err("A live physical arrival is required");
        }
        let serial = match action {
            RepairAction::Collect => {
                if dock.system() != SystemId::CEDAMAR {
                    return Err("Collect the original owner's unit at Cedamar");
                }
                if self.repair_loop.issued() >= STOCK {
                    return Err("All six Cedamar repair loans have been issued");
                }
                if self.test_tank_overfit() || !self.original_service_has_capacity() {
                    return Err("No available ordinary service slot");
                }
                let cargo = self
                    .service_snapshot()
                    .ok_or("Cargo manifest unavailable")?;
                if cargo.hold_capacity_tonnes.saturating_sub(cargo.used_tonnes) < TONNES {
                    return Err("Two free cargo tonnes are required");
                }
                let inventory = self
                    .modular_equipment_snapshot()
                    .ok_or("Equipment inventory unavailable")?;
                let ordinary = inventory
                    .items
                    .iter()
                    .filter(|item| {
                        !(item.kind
                            == crate::ModuleKind::Drive(crate::navigation::DriveGrade::Basic)
                            && item.provenance == crate::ModuleProvenance::StandardBirth)
                    })
                    .count();
                if ordinary + usize::from(self.repair_loop.active()) >= 256 {
                    return Err("No free inventory slot for the loan unit");
                }
                self.review_celalen_leg()?;
                self.repair_loop.issued() as u8 + 1
            }
            RepairAction::Restore(id) | RepairAction::Return(id) => {
                let u = self
                    .repair_loop
                    .units
                    .get(usize::from(
                        id.checked_sub(1).ok_or("Unknown repair serial")?,
                    ))
                    .ok_or("Unknown repair serial")?;
                if u.settlement.is_some()
                    || u.issue.contact.dock.owner() != dock.owner()
                    || u.issue.contact.dock.ship() != dock.ship()
                {
                    return Err("The original loan must be in this hold");
                }
                match action {
                    RepairAction::Restore(_)
                        if u.restored.is_none()
                            && dock.system() == SystemId::CELALEN
                            && dock.visit() > u.issue.contact.dock.visit() => {}
                    RepairAction::Return(_)
                        if u.restored
                            .is_some_and(|r| dock.visit() > r.contact.dock.visit())
                            && dock.system() == SystemId::CEDAMAR => {}
                    _ => {
                        return Err(
                            "The unit needs its original workshop and then its original owner",
                        );
                    }
                }
                id
            }
        };
        Ok(RepairReview {
            action,
            serial,
            dock,
            revision: account.revision(),
            epoch,
        })
    }
    pub fn prepare_repair(
        &mut self,
        review: RepairReview,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        if self.review_repair(review.action)? != review {
            return Err("Repair review has changed");
        }
        let revision = review
            .revision
            .checked_add(1)
            .ok_or("Account revision exhausted")?;
        let event = Recorded {
            revision,
            contact: Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
        };
        let mut state = self.repair_loop.clone();
        let mut reward = 0;
        match review.action {
            RepairAction::Collect => state.units.push(Unit {
                issue: event,
                restored: None,
                settlement: None,
            }),
            RepairAction::Restore(i) => state.units[usize::from(i - 1)].restored = Some(event),
            RepairAction::Return(i) => {
                state.units[usize::from(i - 1)].settlement = Some(Settlement::Returned(event));
                reward = FEE;
            }
        }
        let tonnes = self.cold_chain.active()
            + self.seeds.tonnes()
            + self.field_relief.tonnes()
            + state.tonnes();
        self.prepare_wayfarer_change(Change::Repair(state), tonnes, reward, revision)
    }
    pub(super) fn observe_repair_loan_loss(&mut self) {
        if self.pulse.alive() {
            return;
        }
        let Some(account) = &mut self.commander_account else {
            return;
        };
        let clock = self.combat.physical_tick();
        for unit in &mut self.repair_loop.units {
            if unit.settlement.is_none() {
                let revision = account.release_service_cargo(TONNES);
                unit.settlement = Some(Settlement::Lost { clock, revision });
            }
        }
    }
}

#[cfg(test)]
mod tests;
