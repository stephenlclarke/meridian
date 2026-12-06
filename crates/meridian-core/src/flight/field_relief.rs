//! W04 original four-tonne consignments, two finite batches, and separate engineer reception.
use super::cold_chain::{Change, Contact};
use super::{AccountEffect, AccountEvent, PreparedClinic, World};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::{Reader, SaveError, Writer};
pub(super) mod condition;
mod identity;
mod persistence;
pub(super) use identity::Birth;
use identity::{EngineerInspection, Materials};

const INVALID: SaveError = SaveError::InvalidState("field relief custody");
const CAPACITY: usize = 2;
const TONNES: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReliefAction {
    Collect,
    Install,
    Receive,
    Return,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReliefReview {
    pub action: ReliefAction,
    pub batch: u8,
    pub route: Vec<SystemId>,
    pub payment_tenths: u32,
    dock: DockContext,
    fuel_at_issue: u16,
    first_reach: f64,
    full_reach: f64,
    revision: u64,
    epoch: u64,
}

#[derive(Clone, Copy, Debug)]
struct Record {
    contact: Contact,
    revision: u64,
}
#[derive(Clone, Copy, Debug)]
struct Installation {
    record: Record,
    socket: u8,
    authority: EngineerInspection,
}
#[derive(Clone, Copy, Debug)]
enum End {
    Received(Record, EngineerInspection),
    Returned(Record),
    Lost { clock: u64, revision: u64 },
}
#[derive(Clone, Debug)]
struct Batch {
    issue: Record,
    materials: Materials,
    fuel_at_issue: u16,
    first_reach: f64,
    full_reach: f64,
    route: Vec<SystemId>,
    installation: Option<Installation>,
    end: Option<End>,
}
impl Batch {
    fn payment(&self) -> u32 {
        6100 + 1100 * (self.route.len() as u32 - 1)
    }
    fn held(&self) -> bool {
        self.installation.is_none() && self.end.is_none()
    }
    fn transitions(&self) -> impl Iterator<Item = (u64, i16, u32)> {
        let end = self.end.map(|end| match end {
            End::Received(r, _) => (r.revision, 0, self.payment()),
            End::Returned(r) => (r.revision, -4, 0),
            End::Lost { revision, .. } => (revision, -4, 0),
        });
        std::iter::once((self.issue.revision, 4, 0))
            .chain(self.installation.map(|s| (s.record.revision, -4, 0)))
            .chain(end)
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    batches: Vec<Batch>,
}
impl State {
    pub(super) fn issued(&self) -> usize {
        self.batches.len()
    }
    pub(super) fn active(&self) -> u16 {
        self.batches.iter().filter(|b| b.end.is_none()).count() as u16
    }
    pub(super) fn tonnes(&self) -> u16 {
        TONNES * self.batches.iter().filter(|b| b.held()).count() as u16
    }
    pub(super) fn income(&self) -> u32 {
        self.batches
            .iter()
            .filter(|b| matches!(b.end, Some(End::Received(..))))
            .map(Batch::payment)
            .sum()
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.batches
            .iter()
            .flat_map(Batch::transitions)
            .map(|(revision, _, amount)| AccountEvent {
                revision,
                effect: AccountEffect::Reward(amount),
            })
    }
    pub(super) fn accepts_opening_fuel(&self, revision: u64, fuel: u16) -> bool {
        self.batches
            .iter()
            .all(|b| b.issue.revision != revision || b.fuel_at_issue == fuel)
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> + '_ {
        self.batches
            .iter()
            .flat_map(Batch::transitions)
            .filter_map(|(revision, delta, _)| (delta != 0).then_some((revision, delta)))
    }
}
impl World {
    pub fn held_relief_materials(&self) -> Option<[u64; 4]> {
        self.field_relief
            .batches
            .iter()
            .find(|b| b.held())
            .map(|b| b.materials.units)
    }
    pub(super) fn active_relief_missions(&self) -> u16 {
        if self.utility_energy_at(self.combat.physical_tick()) == 0 {
            0
        } else {
            self.field_relief.active()
        }
    }
    pub fn field_relief_route(&self) -> &[SystemId] {
        self.field_relief
            .batches
            .iter()
            .find(|b| b.end.is_none())
            .map_or(&[], |b| b.route.as_slice())
    }
    pub fn field_relief_completed(&self) -> bool {
        self.field_relief.income() > 0
    }
    pub fn review_field_relief_desk(&self) -> Result<ReliefReview, &'static str> {
        let active = self.field_relief.batches.iter().find(|b| b.end.is_none());
        let action = if self.at_remote_utility() {
            if active.is_some_and(|b| b.installation.is_some()) {
                ReliefAction::Receive
            } else {
                ReliefAction::Install
            }
        } else if active.is_some() {
            ReliefAction::Return
        } else {
            ReliefAction::Collect
        };
        self.review_field_relief(action)
    }
    pub fn review_field_relief(&self, action: ReliefAction) -> Result<ReliefReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Dock at the named station")?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let epoch = self
            .freight_session
            .as_ref()
            .ok_or("Commander required")?
            .epoch();
        if self.is_paused() || !self.pulse.alive() {
            return Err("A live commander is required");
        }
        let source = dock.system() == SystemId::AVENOR
            && matches!(
                dock.origin(),
                DockOrigin::PhysicalEntry | DockOrigin::InitialStart
            );
        let state = &self.field_relief;
        let (index, route, first_reach, full_reach) = if action == ReliefAction::Collect {
            if self.utility_energy_at(self.combat.physical_tick()) == 0 {
                return Err("Dhole Haven is lost");
            }
            if !source || state.issued() >= CAPACITY || state.active() != 0 {
                return Err("Collect one of the two remaining batches at Avenor main orbital");
            }
            if !self.original_service_has_capacity() || self.test_tank_overfit() {
                return Err("No available ordinary service slot");
            }
            let manifest = self
                .service_snapshot()
                .ok_or("Cargo manifest unavailable")?;
            if manifest
                .hold_capacity_tonnes
                .saturating_sub(manifest.used_tonnes)
                < TONNES
            {
                return Err("Four free cargo tonnes are required");
            }
            let nav = self.snapshot().navigation.ok_or("No navigation ledger")?;
            let fitted = self.jump_reach_ly().ok_or("Fit a working drive")?;
            let first = fitted.min(f64::from(nav.fuel_units) / 10.0);
            let full = fitted.min(f64::from(nav.fuel_capacity_units) / 10.0);
            let route = self
                .navigation_catalogue
                .as_ref()
                .ok_or("No catalogue")?
                .fewest_jumps(SystemId::AVENOR, SystemId::MAMANAR, first, full)
                .map_err(|_| "No reachable field relief route")?;
            (state.batches.len(), route, first, full)
        } else {
            let (i, b) = state
                .batches
                .iter()
                .enumerate()
                .find(|(_, b)| b.end.is_none())
                .ok_or("No open field relief consignment")?;
            if b.issue.contact.dock.ship() != dock.ship() {
                return Err("The consignment belongs to another carrier");
            }
            match action {
                ReliefAction::Return if source && b.held() => {}
                ReliefAction::Install
                    if self.at_remote_utility()
                        && self
                            .remote_utility_energy_hundredths()
                            .is_some_and(|hp| hp > 0)
                        && b.held() => {}
                ReliefAction::Receive
                    if self.at_remote_utility()
                        && self
                            .remote_utility_energy_hundredths()
                            .is_some_and(|hp| hp > 0)
                        && b.installation.is_some() => {}
                _ => {
                    return Err(
                        "The field relief stage requires its original property and station",
                    );
                }
            }
            (i, b.route.clone(), b.first_reach, b.full_reach)
        };
        Ok(ReliefReview {
            action,
            batch: index as u8 + 1,
            fuel_at_issue: account.fuel_tenths(),
            payment_tenths: 6100 + 1100 * (route.len() as u32 - 1),
            route,
            first_reach,
            full_reach,
            dock,
            revision: account.revision(),
            epoch,
        })
    }
    pub fn prepare_field_relief(
        &mut self,
        review: ReliefReview,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        if self.review_field_relief(review.action)? != review {
            return Err("The field relief quote changed");
        }
        let mut state = self.field_relief.clone();
        let revision = review.revision.checked_add(1).ok_or("Account exhausted")?;
        let record = Record {
            revision,
            contact: Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
        };
        let i = usize::from(review.batch - 1);
        let mut payment = 0;
        match review.action {
            ReliefAction::Collect => state.batches.push(Batch {
                issue: record,
                materials: Materials::new(review.dock.owner().seed(), i),
                fuel_at_issue: review.fuel_at_issue,
                first_reach: review.first_reach,
                full_reach: review.full_reach,
                route: review.route,
                installation: None,
                end: None,
            }),
            ReliefAction::Install => {
                let socket = state
                    .batches
                    .iter()
                    .filter(|b| b.installation.is_some())
                    .count() as u8;
                let authority = EngineerInspection::at(
                    self,
                    socket,
                    state.batches[i].materials,
                    record,
                    b"install",
                    None,
                )
                .map_err(|_| "Engineer unavailable for installation")?;
                state.batches[i].installation = Some(Installation {
                    record,
                    socket,
                    authority,
                });
            }
            ReliefAction::Receive => {
                payment = review.payment_tenths;
                let installed = state.batches[i]
                    .installation
                    .ok_or("No installed regulator")?;
                let authority = EngineerInspection::at(
                    self,
                    installed.socket,
                    state.batches[i].materials,
                    record,
                    b"receive",
                    Some(installed.authority),
                )
                .map_err(|_| "Engineer unavailable for inspection")?;
                state.batches[i].end = Some(End::Received(record, authority));
            }
            ReliefAction::Return => {
                state.batches[i].end = Some(End::Returned(record));
            }
        }
        let tonnes = self.cold_chain.active()
            + self.seeds.tonnes()
            + self.repair_loop.tonnes()
            + state.tonnes();
        self.prepare_wayfarer_change(Change::Relief(state), tonnes, payment, revision)
    }
    pub(super) fn observe_relief_carrier_loss(&mut self) {
        if self.pulse.alive() {
            return;
        }
        if let Some(b) = self.field_relief.batches.iter_mut().find(|b| b.held())
            && let Some(account) = &mut self.commander_account
        {
            b.end = Some(End::Lost {
                clock: self.combat.physical_tick(),
                revision: account.release_service_cargo(TONNES),
            });
        }
    }
}
