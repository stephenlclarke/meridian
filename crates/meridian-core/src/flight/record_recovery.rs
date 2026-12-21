//! SENN's finite CDR-001 depot permit.
pub mod geometry;
pub(super) mod loss;
pub use loss::RecorderLoss;
pub(super) mod observations;
use super::cold_chain::{Change, Contact};
use super::modular::ModuleSlot;
use super::{AccountEffect, AccountEvent, PreparedClinic, World};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::{Reader, SaveError, Writer};
use observations::Interval;

const INVALID: SaveError = SaveError::InvalidState("SENN recorder custody");
const TOOL_SLOTS: [ModuleSlot; 3] = [
    ModuleSlot::Targeting,
    ModuleSlot::SalvageTargeting,
    ModuleSlot::UtilityFuelScoops,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderAction {
    Permit,
    Cancel,
    Receive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecorderReview {
    pub action: RecorderAction,
    dock: DockContext,
    revision: u64,
    epoch: u64,
}

#[derive(Clone, Copy, Debug)]
struct Transaction {
    contact: Contact,
    revision: u64,
}
impl Transaction {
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
}
#[derive(Clone, Copy, Debug)]
struct Permit {
    issue: Transaction,
    tools: [u64; 3],
    fuel: u16,
    cancel: Option<Transaction>,
    scan: Option<Interval>,
    capture: Option<Interval>,
    received: bool,
    loss: Option<(RecorderLoss, u64, u64)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State(Option<Permit>, Vec<loss::Strike>);
impl State {
    pub(super) fn issued(&self) -> usize {
        usize::from(self.0.is_some())
    }
    pub(super) fn reserved(&self) -> u16 {
        u16::from(
            self.0
                .is_some_and(|p| p.cancel.is_none() && p.loss.is_none()),
        )
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.0
            .iter()
            .flat_map(|p| std::iter::once(p.issue).chain(p.cancel))
            .map(|t| AccountEvent {
                revision: t.revision,
                effect: AccountEffect::Reward(
                    if self.0.is_some_and(|p| {
                        p.received && p.cancel.is_some_and(|e| e.revision == t.revision)
                    }) {
                        6500
                    } else {
                        0
                    },
                ),
            })
            .chain(self.0.iter().filter_map(|p| {
                p.loss.map(|(_, revision, _)| AccountEvent {
                    revision,
                    effect: AccountEffect::Reward(0),
                })
            }))
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> + '_ {
        self.0.iter().flat_map(|p| {
            std::iter::once((p.issue.revision, 1))
                .chain(p.cancel.map(|t| (t.revision, -1)))
                .chain(p.loss.map(|(_, r, _)| (r, -1)))
        })
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        if let Some(p) = self.0 {
            p.issue.encode(w);
            for id in p.tools {
                w.u64(id);
            }
            w.u16(p.fuel);
            w.option(p.cancel.as_ref(), |w, t| t.encode(w));
            w.option(p.scan.as_ref(), |w, t| t.encode(w));
            w.option(p.capture.as_ref(), |w, t| t.encode(w));
            w.bool(p.received);
            w.option(p.loss.as_ref(), |w, l| {
                w.bool(l.0 == RecorderLoss::Destroyed);
                w.u64(l.1);
                w.u64(l.2);
            });
            w.u8(self.1.len() as u8);
            for s in &self.1 {
                s.encode(w);
            }
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self(
            Some(Permit {
                issue: Transaction::decode(r)?,
                tools: r.array(|r| r.u64())?,
                fuel: r.u16()?,
                cancel: r.option(Transaction::decode)?,
                scan: r.option(Interval::decode)?,
                capture: r.option(Interval::decode)?,
                received: r.bool()?,
                loss: r.option(|r| {
                    Ok((
                        if r.bool()? {
                            RecorderLoss::Destroyed
                        } else {
                            RecorderLoss::CarrierLost
                        },
                        r.u64()?,
                        r.u64()?,
                    ))
                })?,
            }),
            {
                let n = r.u8()?;
                if n > 14 {
                    return Err(INVALID);
                }
                (0..n)
                    .map(|_| loss::Strike::decode(r))
                    .collect::<Result<_, _>>()?
            },
        ))
    }
    pub(super) fn accepts_fuel(&self, revision: u64, fuel: u16) -> bool {
        self.0
            .is_none_or(|p| p.issue.revision != revision || p.fuel == fuel)
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let Some(p) = self.0 else {
            return if self.1.is_empty() {
                Ok(())
            } else {
                Err(INVALID)
            };
        };
        p.issue.contact.validate(SystemId::CEDAMAR, world)?;
        let revision = p.issue.revision.checked_sub(1).ok_or(INVALID)?;
        let owner = p.issue.contact.dock.owner().seed();
        let ledger = world.modular.ledger_at_revision(owner, revision)?;
        let leg = world
            .navigation_catalogue
            .as_ref()
            .ok_or(INVALID)?
            .distance_ly(SystemId::CEDAMAR, SystemId::CELALEN)
            .map_err(|_| INVALID)?;
        if !TOOL_SLOTS
            .into_iter()
            .zip(p.tools)
            .all(|(slot, id)| ledger.fitted(slot).is_some_and(|i| i.id == id))
            || ledger.jump_reach_ly().min(f64::from(p.fuel) / 10.) < leg
        {
            return Err(INVALID);
        }
        if self.1.windows(2).any(|pair| {
            pair[0].emission >= pair[1].emission
                || pair[0].clock > pair[1].clock
                || pair[0].tick > pair[1].tick
        }) {
            return Err(INVALID);
        }
        if self.energy(true, u64::MAX) == 0 && p.loss.is_none_or(|l| l.0 != RecorderLoss::Destroyed)
        {
            return Err(INVALID);
        }
        self.validate_loss(world, &p)?;
        if let Some(s) = p.scan {
            s.validate(world, true)?;
        }
        if let Some(c) = p.capture {
            let s = p.scan.ok_or(INVALID)?;
            if c.start.clock < s.end.clock {
                return Err(INVALID);
            }
            c.validate(world, false)?;
        }
        if p.received && (p.capture.is_none() || p.cancel.is_none()) {
            return Err(INVALID);
        }
        if let Some(c) = p.cancel {
            if p.scan.is_some_and(|s| s.end.clock > c.contact.clock)
                || p.capture.is_some_and(|t| {
                    t.end.clock > c.contact.clock || t.end.visit >= c.contact.dock.visit()
                })
            {
                return Err(INVALID);
            }
            c.contact.validate(SystemId::CEDAMAR, world)?;
            if c.revision <= p.issue.revision
                || c.contact.tick < p.issue.contact.tick
                || c.contact.clock < p.issue.contact.clock
                || c.contact.dock.visit() < p.issue.contact.dock.visit()
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_loss(&self, world: &World, p: &Permit) -> Result<(), SaveError> {
        if let Some((kind, rev, clock)) = p.loss {
            if p.cancel.is_some()
                || p.received
                || rev <= p.issue.revision
                || clock < p.issue.contact.clock
                || clock > world.combat.physical_tick()
            {
                return Err(INVALID);
            }
            match kind {
                RecorderLoss::Destroyed
                    if self.energy(true, u64::MAX) != 0
                        || self
                            .1
                            .iter()
                            .rev()
                            .find(|s| s.recorder)
                            .is_none_or(|s| s.clock != clock)
                        || p.capture.is_some() =>
                {
                    return Err(INVALID);
                }
                RecorderLoss::CarrierLost
                    if world.pulse.alive()
                        || clock != world.combat.physical_tick()
                        || p.capture.is_none_or(|c| c.end.clock > clock) =>
                {
                    return Err(INVALID);
                }
                _ => {}
            }
        }
        Ok(())
    }
}
impl World {
    fn recorder_tool_ids(&self) -> Option<[u64; 3]> {
        let ledger = self
            .modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?;
        Some([
            ledger.fitted(TOOL_SLOTS[0])?.id,
            ledger.fitted(TOOL_SLOTS[1])?.id,
            ledger.fitted(TOOL_SLOTS[2])?.id,
        ])
    }
    pub fn review_recorder(&self, action: RecorderAction) -> Result<RecorderReview, &'static str> {
        let dock = self
            .current_dock_context()
            .filter(|d| d.system() == SystemId::CEDAMAR && d.origin() == DockOrigin::PhysicalEntry)
            .ok_or("Dock at the Cedamar main orbital to speak to SENN")?;
        if self.is_paused() || !self.pulse.alive() {
            return Err("A live docked commander is required");
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        match action {
            RecorderAction::Permit => {
                if self.record_recovery.issued() != 0 {
                    return Err("CDR-001 was already allocated");
                }
                self.recorder_tool_ids()
                    .ok_or("Fit a targeting core, Salvage targeting and Fuel Scoops")?;
                self.review_celalen_leg()?;
                if self.test_tank_overfit() || !self.original_service_has_capacity() {
                    return Err("No available ordinary service slot");
                }
                let cargo = self
                    .service_snapshot()
                    .ok_or("Cargo manifest unavailable")?;
                if cargo.used_tonnes >= cargo.hold_capacity_tonnes {
                    return Err("Free one tonne for the recorder");
                }
            }
            RecorderAction::Cancel | RecorderAction::Receive => {
                let p = self.record_recovery.0.ok_or("No depot permit")?;
                if action == RecorderAction::Receive && p.capture.is_none() {
                    return Err("Return with the original CDR-001 aboard");
                }
                if p.cancel.is_some()
                    || p.loss.is_some()
                    || p.issue.contact.dock.ship() != dock.ship()
                    || p.issue.contact.dock.owner() != dock.owner()
                {
                    return Err("This carrier has no active depot permit");
                }
            }
        }
        Ok(RecorderReview {
            action,
            dock,
            revision: account.revision(),
            epoch: self
                .freight_session
                .as_ref()
                .ok_or("Commander required")?
                .epoch(),
        })
    }
    pub fn prepare_recorder(
        &mut self,
        review: RecorderReview,
    ) -> Result<PreparedClinic<'_>, &'static str> {
        if self.review_recorder(review.action)? != review {
            return Err("Review the current SENN permit");
        }
        let revision = review.revision.checked_add(1).ok_or("Account exhausted")?;
        let t = Transaction {
            revision,
            contact: Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
        };
        let mut state = self.record_recovery.clone();
        match review.action {
            RecorderAction::Permit => {
                state.0 = Some(Permit {
                    issue: t,
                    tools: self.recorder_tool_ids().ok_or("Required fit unavailable")?,
                    fuel: self
                        .commander_account
                        .as_ref()
                        .ok_or("Commander required")?
                        .fuel_tenths(),
                    scan: None,
                    capture: None,
                    received: false,
                    loss: None,
                    cancel: None,
                })
            }
            RecorderAction::Cancel | RecorderAction::Receive => {
                let p = state.0.as_mut().ok_or("No depot permit")?;
                p.received = review.action == RecorderAction::Receive;
                p.cancel = Some(t);
            }
        }
        self.prepare_wayfarer_change(
            Change::Recorder(Box::new(state)),
            if review.action == RecorderAction::Receive {
                6500
            } else {
                0
            },
            revision,
        )
    }
    pub fn recorder_permitted(&self) -> bool {
        self.record_recovery.reserved() != 0
    }
    pub fn recorder_complete(&self) -> bool {
        self.recorder_receipt().is_some()
    }
    /// Genuine paid reception of CDR-001 at Cedamar and the posted account revision.
    pub fn recorder_receipt(&self) -> Option<(DockContext, u64)> {
        let p = self.record_recovery.0?;
        let terminal = p.cancel?;
        p.received
            .then_some((terminal.contact.dock, terminal.revision))
    }
    pub fn recorder_aboard(&self) -> bool {
        self.record_recovery
            .0
            .is_some_and(|p| p.capture.is_some() && p.cancel.is_none() && p.loss.is_none())
    }
    /// An intact exterior recorder can be drawn, selected or hit until its capture.
    pub fn recorder_in_space(&self) -> bool {
        self.record_recovery
            .0
            .is_some_and(|p| p.capture.is_none() && p.loss.is_none() && p.cancel.is_none())
            && self.record_recovery.energy(true, u64::MAX) > 0
    }
    pub fn recorder_identified(&self) -> bool {
        self.record_recovery.0.is_some_and(|p| p.scan.is_some())
    }
    pub fn recorder_observation_pending(&self) -> bool {
        self.recorder_pending.is_some()
            && self
                .recorder_sample(true)
                .is_some_and(|s| self.recorder_pending.is_some_and(|i| i.end == s))
    }
    /// Discard an unpublished physical interval after the host's save writer refuses it.
    pub fn discard_recorder_observation(&mut self) {
        self.recorder_pending = None;
    }

    pub fn prepare_recorder_observation(&mut self) -> Result<PreparedClinic<'_>, &'static str> {
        if !self.recorder_observation_pending() {
            return Err("Fly the next recorder observation");
        }
        let interval = self.recorder_pending.ok_or("No physical observation")?;
        let mut state = self.record_recovery.clone();
        let p = state.0.as_mut().ok_or("No depot permit")?;
        if p.scan.is_none() {
            p.scan = Some(interval);
        } else if p.capture.is_none() {
            p.capture = Some(interval);
        } else {
            return Err("Recorder is aboard");
        }
        self.prepare_wayfarer_change(Change::Recorder(Box::new(state)), 0, interval.end.revision)
    }
    /// Only the admitted collecting carrier can present the exterior encounter.
    pub fn recorder_encounter(&self) -> Option<geometry::Scene> {
        let p = self.record_recovery.0?;
        let identity = self.combat_identity()?;
        if p.cancel.is_some()
            || !self.pulse.alive()
            || self.state.mode != crate::FlightMode::Flight
            || identity.system != SystemId::CELALEN
            || identity.visit <= p.issue.contact.dock.visit()
            || identity.owner != p.issue.contact.dock.owner().seed()
            || self.player_ship_id()? != p.issue.contact.dock.ship()
        {
            return None;
        }
        Some(geometry::Scene::deploy(
            self.state.station?.model_pose().ok()?,
        ))
    }
}

impl World {
    pub(in crate::flight) fn recorder_motion_clear(
        &self,
        system: SystemId,
        tick: u64,
        data: &crate::station::OriginalStationData,
        from: crate::docking::RigidPose,
        to: crate::docking::RigidPose,
        rotation: f64,
    ) -> bool {
        use crate::station::recovery::RecoveryModel;
        let Some(p) = self.record_recovery.0 else {
            return true;
        };
        if system != SystemId::CELALEN
            || tick <= p.issue.contact.tick
            || p.cancel.is_some_and(|c| tick > c.contact.tick)
        {
            return true;
        }
        let Ok(anchor) = data.station_pose().model_pose() else {
            return false;
        };
        let scene = geometry::Scene::deploy(anchor);
        (!self.record_recovery.intact_before_tick(false, tick)
            || RecoveryModel::SalamanderCradle
                .mesh()
                .is_some_and(|m| m.flight_sweep_clear(data, scene.cradle, from, to, rotation)))
            && (!self.record_recovery.intact_before_tick(true, tick)
                || p.capture.is_some_and(|c| tick > c.end.tick)
                || RecoveryModel::MuskoxPackage.mesh().is_some_and(|m| {
                    m.flight_sweep_clear(data, scene.recorder, from, to, rotation)
                }))
    }
}
