//! PELL's two detached Renas originals remain the Avenor depot's property.
use super::measured_extraction::Desk;
use super::solar::{Anchor, State as Solar};
use super::{AccountEffect, AccountEvent, World};
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::navigation::{
    DockContext, DockOrigin, OriginalNavigation, SystemId, stock_jump_fuel_cost,
};
use crate::save::SaveError;
mod persistence;
use crate::station::recovery::RecoveryModel;
#[cfg(test)]
pub(super) use persistence::assert_loss_history_is_authenticated;

const INVALID: SaveError = SaveError::InvalidState("PELL depot custody");
const PAY: u32 = 8800;
// The finite batch has three actors, each with 100 energy and no recharge.
// Even the weakest qualifying laser can add at most seven hit witnesses per actor.
const MAX_HITS: usize = 21;
const RECORD: usize = 2400;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PellAction {
    Accept,
    Receive,
    Cancel,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PellReview {
    pub action: PellAction,
    dock: DockContext,
    epoch: u64,
    revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PellBody {
    Cradle,
    Controller,
    Regulator,
}
impl PellBody {
    const ALL: [Self; 3] = [Self::Cradle, Self::Controller, Self::Regulator];
    pub(super) fn tag(self) -> u8 {
        match self {
            Self::Cradle => 0,
            Self::Controller => 1,
            Self::Regulator => 2,
        }
    }
    fn index(self) -> Option<usize> {
        usize::from(self.tag()).checked_sub(1)
    }
    pub fn model(self) -> RecoveryModel {
        match self {
            Self::Cradle => RecoveryModel::SalamanderCradle,
            _ => RecoveryModel::MuskoxPackage,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Cradle => "PELL wreck cradle",
            Self::Controller => "PELL-01 sealed utility controller",
            Self::Regulator => "PELL-02 sealed power regulator",
        }
    }
    fn pose(self) -> RigidPose {
        RigidPose {
            position: Vec3::new(
                match self {
                    Self::Cradle => 0.,
                    Self::Controller => -2000.,
                    Self::Regulator => 2000.,
                },
                0.,
                24000.,
            ),
            orientation: Basis3::IDENTITY,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PellActorId {
    pub body: PellBody,
    carrier: crate::navigation::PlayerShipId,
    permission: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PellActor {
    pub id: PellActorId,
    pub pose: RigidPose,
    pub energy_hundredths: u16,
}
#[derive(Clone, Copy, Debug)]
struct Intake {
    site: Anchor,
    revision: u64,
    fit: [u64; 3],
    turn: f64,
}
#[derive(Clone, Copy, Debug)]
struct Hit {
    body: PellBody,
    site: Anchor,
    emission: u64,
    item: u64,
    weapon: super::OrdinaryWeapon,
    facing: super::FlightView,
}
#[derive(Clone, Copy, Debug)]
struct Failure {
    tick: u64,
    revision: u64,
    carrier: bool,
}
#[derive(Clone, Debug)]
pub(super) struct State {
    opening: Desk,
    fuel: u16,
    fit: [u64; 3],
    captures: [Option<Intake>; 2],
    hits: Vec<Hit>,
    failure: Option<Failure>,
    later_hull_loss: Option<(u64, u64)>,
    closed: Option<(Desk, bool)>,
    turn: f64,
}
impl State {
    pub(super) fn laser_contacts(
        &self,
    ) -> impl Iterator<Item = (u64, u64, super::FlightView, super::OrdinaryWeapon, u64)> + '_ {
        self.hits
            .iter()
            .map(|h| (h.emission, h.site.clock, h.facing, h.weapon, h.item))
    }
    fn held(&self) -> u16 {
        self.captures.iter().flatten().count() as u16
    }
    fn active(&self) -> bool {
        self.closed.is_none() && self.failure.is_none()
    }
    fn tonnes_before_close(&self) -> u16 {
        match self.failure {
            None => 2,
            Some(f) if f.carrier || self.later_hull_loss.is_some() => 0,
            Some(_) => self.held(),
        }
    }
    fn tonnes(&self) -> u16 {
        if self.closed.is_some() {
            0
        } else {
            self.tonnes_before_close()
        }
    }
    pub(super) fn reward(&self) -> u32 {
        if self.closed.is_some_and(|(_, paid)| paid) {
            PAY
        } else {
            0
        }
    }
    pub(super) fn events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        std::iter::once(AccountEvent {
            revision: self.opening.revision,
            effect: AccountEffect::ObserveFuel(self.fuel),
        })
        .chain(self.captures.iter().flatten().map(|c| AccountEvent {
            revision: c.revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.failure.map(|f| AccountEvent {
            revision: f.revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.later_hull_loss.map(|(_, revision)| AccountEvent {
            revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.closed.map(|(s, _)| AccountEvent {
            revision: s.revision,
            effect: AccountEffect::Reward(self.reward()),
        }))
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        let held = self.tonnes_before_close() as i16;
        std::iter::once((self.opening.revision, 2))
            .chain(self.failure.map(|f| {
                (
                    f.revision,
                    if f.carrier {
                        -2
                    } else {
                        self.held() as i16 - 2
                    },
                )
            }))
            .chain(
                self.later_hull_loss
                    .map(|(_, revision)| (revision, -(self.held() as i16))),
            )
            .chain(self.closed.map(|(s, _)| (s.revision, -held)))
    }
    fn energy(&self, body: PellBody, tick: u64, emission: u64) -> u16 {
        self.hits
            .iter()
            .filter(|h| h.body == body && (h.site.tick, h.emission) < (tick, emission))
            .fold(10000u16, |e, h| {
                e.saturating_sub(h.weapon.damage_hundredths())
            })
    }
    fn present(&self, body: PellBody, tick: u64, emission: u64) -> bool {
        self.opening.tick < tick
            && self.closed.is_none_or(|(d, _)| d.tick >= tick)
            && body
                .index()
                .is_none_or(|i| self.captures[i].is_none_or(|c| c.site.tick >= tick))
            && self.energy(body, tick, emission) > 0
    }
}

fn can_intake(body: PellBody, site: Anchor, turn: f64) -> bool {
    let Some(p) = site.pose() else { return false };
    let Some(mesh) = body.model().mesh() else {
        return false;
    };
    let q = body.pose().position;
    let d = p.orientation.inverse_coordinates(Vec3::new(
        q.x - p.position.x,
        q.y - p.position.y,
        q.z - p.position.z,
    ));
    let radius = mesh.radius;
    body.index().is_some()
        && radius <= 16.
        && d.z > 0.
        && d.y < 0.
        && d.dot(d) < 85. * 85.
        && d.x.abs() + radius <= 16.
        && (d.y + 45.).abs() + radius <= 16.
        && (d.z - 55.).abs() + radius <= 16.
        && (0. ..=400.).contains(&turn)
        && site.physical_speed() + turn * 45f64.hypot(55.) <= 15.
}

impl World {
    pub(super) fn pell_tonnes(&self) -> u16 {
        self.pell.as_ref().map_or(0, State::tonnes)
    }
    pub(super) fn pell_occupancy(&self) -> (usize, usize) {
        (
            usize::from(self.pell.is_some()),
            usize::from(self.pell.as_ref().is_some_and(State::active)),
        )
    }
    pub fn pell_clue(&self) -> bool {
        self.pell.as_ref().is_some_and(|s| s.reward() == PAY)
    }
    pub fn pell_custody(&self) -> Option<[bool; 2]> {
        let s = self.pell.as_ref()?;
        let retained = s.closed.is_none()
            && s.later_hull_loss.is_none()
            && !s.failure.is_some_and(|f| f.carrier);
        Some(s.captures.map(|capture| retained && capture.is_some()))
    }
    pub fn pell_actors(&self) -> Vec<PellActor> {
        let Some(s) = &self.pell else { return vec![] };
        let Some(origin) = self.combat_identity() else {
            return vec![];
        };
        if origin.system != SystemId::RENAS
            || self.player_ship_id() != Some(s.opening.dock.ship())
            || self.state.mode != crate::FlightMode::Flight
            || self
                .navigation
                .is_none_or(|n| n.snapshot(0).travel.is_some())
            || s.closed.is_some()
            || s.failure.is_some_and(|f| f.carrier)
            || s.later_hull_loss.is_some()
        {
            return vec![];
        }
        PellBody::ALL
            .into_iter()
            .filter(|b| {
                b.index().is_none_or(|i| s.captures[i].is_none())
                    && s.energy(*b, self.state.tick, u64::MAX) > 0
            })
            .map(|body| PellActor {
                id: PellActorId {
                    body,
                    carrier: s.opening.dock.ship(),
                    permission: s.opening.revision,
                },
                pose: body.pose(),
                energy_hundredths: s.energy(body, self.state.tick, u64::MAX),
            })
            .collect()
    }
    pub fn review_pell(&self, action: PellAction) -> Option<PellReview> {
        let dock = self.current_dock_context()?;
        let tick = self.state.tick;
        let epoch = self.station_command_admission(tick).ok()?.epoch();
        let account = self.commander_account.as_ref()?;
        if !self.pulse.alive() || dock.system() != SystemId::AVENOR {
            return None;
        }
        match (&self.pell, action) {
            (None, PellAction::Accept) => {
                let range = OriginalNavigation::bundled()
                    .ok()?
                    .distance_ly(SystemId::AVENOR, SystemId::RENAS)
                    .ok()?;
                let cargo = self.service_snapshot()?;
                if self.test_tank_overfit()
                    || self.xyzzy_snapshot().is_some_and(|s| s.unlimited_fuel)
                    || !self.original_service_has_capacity()
                    || range > self.jump_reach_ly()?
                    || stock_jump_fuel_cost(range).ok()?.checked_mul(2)? > account.fuel_tenths()
                    || cargo.used_tonnes.checked_add(2)? > cargo.hold_capacity_tonnes
                {
                    return None;
                }
                self.modular
                    .recovery_fit_at(account.revision(), dock.owner().seed())
                    .ok()??;
            }
            (Some(s), action) if s.closed.is_none() && dock.ship() == s.opening.dock.ship() => {
                match action {
                    PellAction::Cancel if s.active() => {}
                    PellAction::Receive
                        if dock.origin() == DockOrigin::PhysicalEntry
                            && dock.visit() > s.opening.dock.visit()
                            && ((s.active() && s.held() == 2)
                                || (s.failure.is_some_and(|f| !f.carrier)
                                    && s.later_hull_loss.is_none()
                                    && s.held() > 0)) => {}
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some(PellReview {
            action,
            dock,
            epoch,
            revision: account.revision(),
        })
    }
    pub fn publish_pell<T, E: std::fmt::Display>(
        &mut self,
        review: PellReview,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        if self.review_pell(review.action) != Some(review) {
            return Err("The PELL depot review changed".into());
        }
        let desk = Desk {
            dock: review.dock,
            tick: self.state.tick,
            revision: review.revision.checked_add(1).ok_or("Account exhausted")?,
        };
        let mut state = self.pell.clone();
        match review.action {
            PellAction::Accept => {
                state = Some(State {
                    opening: desk,
                    fuel: self
                        .commander_account
                        .as_ref()
                        .ok_or("Missing account")?
                        .fuel_tenths(),
                    fit: self
                        .modular
                        .recovery_fit_at(review.revision, review.dock.owner().seed())
                        .map_err(|e| e.to_string())?
                        .ok_or("Missing recovery fit")?,
                    captures: [None; 2],
                    hits: Vec::new(),
                    failure: None,
                    later_hull_loss: None,
                    closed: None,
                    turn: 0.,
                });
            }
            action => {
                let s = state.as_mut().ok_or("Missing PELL permit")?;
                s.closed = Some((
                    desk,
                    action == PellAction::Receive && s.active() && s.held() == 2,
                ));
            }
        }
        self.publish_pell_state(state.ok_or("Missing permission")?, writer)
    }

    fn publish_pell_state<T, E: std::fmt::Display>(
        &mut self,
        state: State,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let reward = state.reward();
        let before = self.pell_tonnes();
        let after = state.tonnes();
        candidate.pell = Some(state);
        let account = candidate
            .commander_account
            .as_ref()
            .ok_or("Missing account")?;
        let revision = account
            .revision()
            .checked_add(1)
            .ok_or("Account exhausted")?;
        candidate.commander_account = Some(
            account
                .prepare_service_cargo_delta(before, after, reward, revision)
                .ok_or("Account refused")?,
        );
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let ack = writer(&bytes).map_err(|e| e.to_string())?;
        self.pell = candidate.pell;
        self.commander_account = candidate.commander_account;
        Ok(ack)
    }

    pub(super) fn pell_rotation(&mut self, old: [f32; 4], new: [f32; 4]) {
        if let Some(s) = self.pell.as_mut().filter(|s| s.active()) {
            s.turn = super::measured_extraction::rotation_rate(old, new);
        }
    }
    pub(super) fn pell_motion_clear(
        &self,
        data: &crate::station::OriginalStationData,
        system: SystemId,
        tick: u64,
        before: RigidPose,
        after: RigidPose,
        angular: f64,
    ) -> bool {
        let Some(s) = self.pell.as_ref().filter(|_| system == SystemId::RENAS) else {
            return true;
        };
        PellBody::ALL
            .into_iter()
            .filter(|b| {
                s.present(*b, tick, u64::MAX)
                    && b.index()
                        .is_none_or(|i| s.captures[i].is_none_or(|c| c.site.tick > tick))
            })
            .all(|body| {
                body.model().mesh().is_some_and(|mesh| {
                    mesh.flight_sweep_clear(data, body.pose(), before, after, angular)
                })
            })
    }
    pub(super) fn nearest_pell(&self, ray: RigidPose, limit: f64) -> Option<(PellActorId, f64)> {
        self.pell_actors()
            .into_iter()
            .filter_map(|a| {
                Some((
                    a.id,
                    a.id.body.model().mesh()?.ray_distance(a.pose, ray, limit)?,
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub(super) fn record_pell_hit(
        &mut self,
        id: PellActorId,
        emission: u64,
        item: u64,
        weapon: super::OrdinaryWeapon,
        facing: super::FlightView,
    ) {
        let Some(site) = self.pell_site() else { return };
        let (Some(s), Some(account)) = (&mut self.pell, &mut self.commander_account) else {
            return;
        };
        let prior = s.energy(id.body, site.tick, emission);
        s.hits.push(Hit {
            body: id.body,
            site,
            emission,
            item,
            weapon,
            facing,
        });
        if s.active() && id.body.index().is_some() && prior <= weapon.damage_hundredths() {
            let revision = account.release_service_cargo(2 - s.held());
            s.failure = Some(Failure {
                tick: site.tick,
                revision,
                carrier: false,
            });
        }
    }
    pub(super) fn observe_pell_hull_loss(&mut self) {
        let (Some(s), Some(account)) = (&mut self.pell, &mut self.commander_account) else {
            return;
        };
        if self.pulse.alive() || s.closed.is_some() || s.tonnes() == 0 {
            return;
        }
        let revision = account.release_service_cargo(s.tonnes());
        if s.active() {
            s.failure = Some(Failure {
                tick: self.state.tick,
                revision,
                carrier: true,
            });
        } else {
            s.later_hull_loss = Some((self.state.tick, revision));
        }
    }
    fn pell_site(&self) -> Option<Anchor> {
        let o = self.combat_identity()?;
        Some(Solar::anchor(
            self.state,
            o.system,
            o.visit,
            self.combat.physical_tick(),
        ))
    }
    pub fn publish_selected_pell_intake<T, E: std::fmt::Display>(
        &mut self,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        let id = match self.selected_work_target().map(|w| w.id) {
            Some(crate::equipment::WorkTargetId::Pell(id)) => id,
            _ => return Err("Select a PELL package".into()),
        };
        let mut s = self.pell.clone().ok_or("No PELL permit")?;
        if self.is_paused()
            || !self.pulse.alive()
            || self.emp.input_blocked()
            || !s.active()
            || !self.pell_actors().iter().any(|actor| actor.id == id)
        {
            return Err("Unavailable original".into());
        }
        let i = id.body.index().ok_or("The cradle is not a package")?;
        let site = self.pell_site().ok_or("Missing flight")?;
        if !can_intake(id.body, site, s.turn) {
            return Err("Match speed and align the lower scoop aperture".into());
        }
        let account = self.commander_account.as_ref().ok_or("Missing carrier")?;
        let fit = self
            .modular
            .recovery_fit_at(account.revision(), id.carrier.owner().seed())
            .map_err(|e| e.to_string())?
            .ok_or("Fit targeting, the salvage module and fuel scoops")?;
        s.captures[i] = Some(Intake {
            site,
            revision: account
                .revision()
                .checked_add(1)
                .ok_or("Account exhausted")?,
            fit,
            turn: s.turn,
        });
        self.publish_pell_state(s, writer)
    }
}
