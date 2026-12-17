//! Lerr's single held programmer supplies authority to two original Renas enclosures.
use super::{
    AccountEffect, AccountEvent, CombatIdentity, FlightView, World, measured_extraction::Desk,
};
use crate::docking::{RigidPose, Vec3};
use crate::navigation::{
    DockContext, DockOrigin, OriginalNavigation, SystemId, stock_jump_fuel_cost,
};
use crate::save::SaveError;
use crate::station::recovery::RecoveryModel;
mod contact;
mod meter;
mod persistence;
use meter::{Meter, Reading};

const INVALID: SaveError =
    SaveError::InvalidState("Renas isolation programmer and feeder receipts");
const PAY: u32 = 9700;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feeder {
    Primary,
    Reserve,
}
impl Feeder {
    const ALL: [Self; 2] = [Self::Primary, Self::Reserve];
    pub fn name(self) -> &'static str {
        match self {
            Self::Primary => "Renas primary-feed isolator",
            Self::Reserve => "Renas reserve-feed isolator",
        }
    }
    fn pose(self, station: RigidPose) -> RigidPose {
        let offset = station.orientation.apply(Vec3::new(
            match self {
                Self::Primary => 66000.,
                Self::Reserve => 66300.,
            },
            24000.,
            0.,
        ));
        RigidPose {
            position: Vec3::new(
                station.position.x + offset.x,
                station.position.y + offset.y,
                station.position.z + offset.z,
            ),
            orientation: station.orientation,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeederId {
    pub role: Feeder,
    owner: CombatIdentity,
    issue: u64,
}
#[derive(Debug, Clone, Copy)]
pub struct FeederActor {
    pub id: FeederId,
    pub pose: RigidPose,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsolationProgrammer {
    pub definition: &'static str,
    pub issued_at: DockContext,
    pub issue_revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeederMeter {
    /// Both energy accounts use sixtieths of the original source unit.
    pub supply: u32,
    pub load: u32,
    pub open: bool,
    pub work_ticks: u16,
    pub verification_ticks: u16,
    pub verified: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationAction {
    Borrow,
    EndUnpaid,
    Return,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsolationReview {
    pub action: IsolationAction,
    dock: Option<DockContext>,
    epoch: u64,
    revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WorkAuthority {
    id: FeederId,
    visit: u64,
    revision: u64,
}
#[derive(Debug, Clone, Default)]
pub(super) struct Session {
    review: Option<WorkAuthority>,
    arm: Option<WorkAuthority>,
    pending: Option<(WorkAuthority, u64)>,
}

#[derive(Clone, Copy, Debug)]
struct Visit {
    visit: u64,
    first_tick: u64,
    last_tick: u64,
    ticks: u64,
}
#[derive(Clone, Copy, Debug)]
struct End {
    tick: u64,
    revision: u64,
}
#[derive(Clone, Debug)]
pub(super) struct State {
    issue: Desk,
    issue_clock: u64,
    fuel: u16,
    sequence: u64,
    visits: Vec<Visit>,
    meters: [Meter; 2],
    hits: Vec<contact::Hit>,
    unpaid: Option<End>,
    lost_loan: Option<End>,
    returned: Option<(Desk, bool)>,
}
impl State {
    fn active(&self) -> bool {
        self.unpaid.is_none() && self.lost_loan.is_none() && self.returned.is_none()
    }
    pub(super) fn tonnes(&self) -> u16 {
        u16::from(self.lost_loan.is_none() && self.returned.is_none())
    }
    pub(super) fn reward(&self) -> u32 {
        if self.returned.is_some_and(|(_, p)| p) {
            PAY
        } else {
            0
        }
    }
    fn verified(&self) -> bool {
        self.meters.iter().all(|m| m.verified.is_some())
    }
    fn lost(&self, r: Feeder) -> bool {
        self.fatal_tick(r).is_some()
    }
    pub(super) fn events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        std::iter::once(AccountEvent {
            revision: self.issue.revision,
            effect: AccountEffect::ObserveFuel(self.fuel),
        })
        .chain(self.unpaid.map(|e| AccountEvent {
            revision: e.revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.lost_loan.map(|e| AccountEvent {
            revision: e.revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.returned.map(|(d, _)| AccountEvent {
            revision: d.revision,
            effect: AccountEffect::Reward(self.reward()),
        }))
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        std::iter::once((self.issue.revision, 1))
            .chain(self.lost_loan.map(|e| (e.revision, -1)))
            .chain(self.returned.map(|(d, _)| (d.revision, -1)))
    }
    fn segment_in_visit(&self, visit: u64, first: u64, last: u64) -> bool {
        let mut sequence = 0;
        for v in &self.visits {
            let end = sequence + v.ticks;
            if v.visit == visit && first > sequence && last <= end {
                return true;
            }
            sequence = end;
        }
        false
    }
    fn visit_admitted(&self, visit: u64) -> bool {
        self.visits.iter().any(|v| v.visit == visit)
    }
}
impl World {
    pub fn isolation_programmer(&self) -> Option<IsolationProgrammer> {
        let loan = self.isolation.as_ref()?;
        (loan.tonnes() == 1).then_some(IsolationProgrammer {
            definition: "g11-isolation-programmer",
            issued_at: loan.issue.dock,
            issue_revision: loan.issue.revision,
        })
    }
    pub fn isolation_cargo(&self) -> u16 {
        self.isolation.as_ref().map_or(0, State::tonnes)
    }
    pub fn isolation_clue(&self) -> bool {
        self.isolation.as_ref().is_some_and(|s| s.reward() == PAY)
    }
    pub(super) fn isolation_occupancy(&self) -> (usize, usize) {
        (
            usize::from(self.isolation.is_some()),
            usize::from(self.isolation.as_ref().is_some_and(State::active)),
        )
    }
    pub fn review_isolation(&self, action: IsolationAction) -> Option<IsolationReview> {
        let dock = self.current_dock_context();
        let epoch = self.freight_session.as_ref()?.epoch();
        let a = self.commander_account.as_ref()?;
        let lerr = dock.is_some_and(|d| {
            d.system() == SystemId::AVENOR
                && self.station_command_admission(self.state.tick).is_ok()
        });
        if self.is_paused() || !self.pulse.alive() {
            return None;
        }
        match (&self.isolation, action) {
            (None, IsolationAction::Borrow) if lerr => {
                let range = OriginalNavigation::bundled()
                    .ok()?
                    .distance_ly(SystemId::AVENOR, SystemId::RENAS)
                    .ok()?;
                let fuel = stock_jump_fuel_cost(range).ok()?;
                let services = self.service_snapshot()?;
                if self.test_tank_overfit()
                    || self.xyzzy_snapshot().is_some_and(|s| s.unlimited_fuel)
                    || !self.original_service_has_capacity()
                    || services.used_tonnes >= services.hold_capacity_tonnes
                    || range > self.jump_reach_ly()?
                    || fuel > a.fuel_tenths()
                    || fuel
                        > self
                            .modular
                            .fuel_capacity_at_revision(dock?.owner().seed(), a.revision())
                            .ok()?
                {
                    return None;
                }
            }
            (Some(s), IsolationAction::EndUnpaid) if s.active() => {}
            (Some(s), IsolationAction::Return)
                if lerr
                    && s.tonnes() == 1
                    && dock?.ship() == s.issue.dock.ship()
                    && (!s.active()
                        || (s.verified()
                            && dock?.origin() == DockOrigin::PhysicalEntry
                            && s.visits.last()?.visit < dock?.visit())) => {}
            _ => return None,
        }
        Some(IsolationReview {
            action,
            dock,
            epoch,
            revision: a.revision(),
        })
    }
    pub fn publish_isolation<T, E: std::fmt::Display>(
        &mut self,
        r: IsolationReview,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        if self.review_isolation(r.action) != Some(r) {
            return Err("Lerr's review changed".into());
        }
        let revision = r.revision.checked_add(1).ok_or("Account exhausted")?;
        let tick = self.state.tick;
        let desk = r.dock.map(|dock| Desk {
            dock,
            tick,
            revision,
        });
        let mut state = self.isolation.clone();
        match r.action {
            IsolationAction::Borrow => {
                state = Some(State {
                    issue: desk.ok_or("Missing Lerr berth")?,
                    issue_clock: self.combat.physical_tick(),
                    fuel: self
                        .commander_account
                        .as_ref()
                        .ok_or("Missing carrier")?
                        .fuel_tenths(),
                    sequence: 0,
                    visits: Vec::new(),
                    meters: Default::default(),
                    hits: Vec::new(),
                    unpaid: None,
                    lost_loan: None,
                    returned: None,
                })
            }
            IsolationAction::Return => {
                let s = state.as_mut().ok_or("Missing programmer")?;
                s.returned = Some((
                    desk.ok_or("Missing Lerr berth")?,
                    s.active() && s.verified(),
                ));
            }
            IsolationAction::EndUnpaid => {
                let s = state.as_mut().ok_or("Missing programmer")?;
                if let Some(d) = desk.filter(|d| d.dock.system() == SystemId::AVENOR) {
                    s.returned = Some((d, false));
                } else {
                    s.unpaid = Some(End { tick, revision });
                }
            }
        }
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let before = self.isolation_cargo();
        candidate.isolation = state;
        let after = candidate.isolation_cargo();
        let reward = candidate.isolation.as_ref().map_or(0, State::reward);
        candidate.commander_account = Some(
            candidate
                .commander_account
                .as_ref()
                .ok_or("Missing carrier")?
                .prepare_service_cargo_delta(before, after, reward, revision)
                .ok_or("Account refused")?,
        );
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let ack = writer(&bytes).map_err(|e| e.to_string())?;
        self.isolation = candidate.isolation;
        self.commander_account = candidate.commander_account;
        self.clear_isolation_arm();
        Ok(ack)
    }
    fn feeder_scene(&self) -> Option<CombatIdentity> {
        let s = self.isolation.as_ref()?;
        let o = self.combat_identity()?;
        if !s.active()
            || o.system != SystemId::RENAS
            || self.state.mode != crate::FlightMode::Flight
            || self.navigation?.snapshot(0).travel.is_some()
            || self.player_ship_id() != Some(s.issue.dock.ship())
        {
            return None;
        }
        Some(o)
    }
    pub fn feeder_actors(&self) -> Vec<FeederActor> {
        let (Some(owner), Some(s), Some(station)) =
            (self.feeder_scene(), &self.isolation, self.state.station)
        else {
            return vec![];
        };
        if !s.visit_admitted(owner.visit) {
            return vec![];
        }
        Feeder::ALL
            .into_iter()
            .filter(|r| !s.lost(*r))
            .map(|role| FeederActor {
                id: FeederId {
                    role,
                    owner,
                    issue: s.issue.revision,
                },
                pose: role.pose(station.pose),
            })
            .collect()
    }
    pub(super) fn nearest_feeder(&self, ray: RigidPose, limit: f64) -> Option<(FeederId, f64)> {
        let mesh = RecoveryModel::RenasFeeder.mesh()?;
        self.feeder_actors()
            .into_iter()
            .filter_map(|a| Some((a.id, mesh.ray_distance(a.pose, ray, limit)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub fn clear_isolation_arm(&mut self) {
        self.isolation_session = Session::default();
    }
}

impl World {
    fn programmer_authority(&self) -> Option<WorkAuthority> {
        let id = match self.selected_work_target()?.id {
            crate::equipment::WorkTargetId::Feeder(id) => id,
            _ => return None,
        };
        if self.flight_view() != FlightView::Front
            || self.is_paused()
            || self.emp.input_blocked()
            || !self.pulse.alive()
            || self.combat_snapshot()?.player.energy_hundredths == 0
            || self.isolation.as_ref()?.meters[id.role as usize]
                .verified
                .is_some()
        {
            return None;
        }
        Some(WorkAuthority {
            id,
            visit: id.owner.visit,
            revision: self.commander_account.as_ref()?.revision(),
        })
    }
    fn isolation_reading(&self, who: WorkAuthority) -> Option<Reading> {
        if self.programmer_authority()? != who {
            return None;
        }
        let ray = super::flight_pose(self.state.position, self.state.orientation)?;
        let (_, contact, range) = self.pulse_scene_facing(ray, FlightView::Front).ok()?;
        if !matches!(contact, crate::PulseContact::Feeder{id,..} if id==who.id) {
            return None;
        }
        let pose = who.id.role.pose(self.state.station?.pose);
        let center = Vec3::new(
            pose.position.x - ray.position.x,
            pose.position.y - ray.position.y,
            pose.position.z - ray.position.z,
        );
        let local = pose.orientation.inverse_coordinates(Vec3::new(
            ray.orientation.z.x * range - center.x,
            ray.orientation.z.y * range - center.y,
            ray.orientation.z.z * range - center.z,
        ));
        let axes = [local.x, local.y, local.z];
        let (axis, value) = axes
            .into_iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
        let forward = pose.orientation.inverse_coordinates(ray.orientation.z);
        if (value.abs() - 3.).abs() > 1e-5
            || [forward.x, forward.y, forward.z][axis] * value.signum() >= 0.
        {
            return None;
        }
        let sample = Reading {
            range,
            speed: f64::from(self.state.speed * super::DISTANCE_PER_SPEED_UNIT).abs(),
            aim: (center.dot(ray.orientation.z) / center.dot(center).sqrt())
                .clamp(-1., 1.)
                .acos(),
        };
        sample.qualifies().then_some(sample)
    }
    /// Only the selected original contact can open the work review. A second input arms it.
    pub fn operate_isolation_programmer(&mut self) -> Result<&'static str, String> {
        let who = self
            .programmer_authority()
            .ok_or("Select an original Renas feeder in front view")?;
        self.isolation_reading(who)
            .ok_or("Face the selected enclosure at 50–150 m and match speed to 1 m/s")?;
        if self.isolation_session.review == Some(who) {
            self.isolation_session.review = None;
            self.isolation_session.arm = Some(who);
            Ok("Programmer armed. Hold the original feeder in view.")
        } else {
            self.clear_isolation_arm();
            self.isolation_session.review = Some(who);
            Ok("Confirm programmer work on the selected Renas feeder with Return.")
        }
    }
    pub(super) fn isolation_sample(
        &self,
    ) -> Option<(CombatIdentity, Option<(WorkAuthority, Reading)>)> {
        let owner = self.feeder_scene()?;
        Some((
            owner,
            self.isolation_session
                .arm
                .and_then(|who| Some((who, self.isolation_reading(who)?))),
        ))
    }
    pub(super) fn advance_feeders(
        &mut self,
        before: Option<(CombatIdentity, Option<(WorkAuthority, Reading)>)>,
    ) {
        let after = self.isolation_sample();
        let (Some((owner, prior)), Some((owner_now, current))) = (before, after) else {
            self.clear_isolation_arm();
            return;
        };
        if owner_now != owner {
            self.clear_isolation_arm();
            return;
        }
        let Some(s) = self.isolation.as_mut() else {
            return;
        };
        if !s.visits.last().is_some_and(|v| v.visit == owner.visit) {
            if s.visits.is_empty()
                && self.combat.physical_tick().saturating_sub(s.issue_clock) % 120 != 6
            {
                return;
            }
            s.visits.push(Visit {
                visit: owner.visit,
                first_tick: self.state.tick,
                ticks: 0,
                last_tick: self.state.tick,
            });
            return;
        } else if let Some(last) = s.visits.last_mut() {
            last.ticks += 1;
            last.last_tick = self.state.tick;
        }
        s.sequence += 1;
        self.isolation_session.pending = None;
        match (prior, current) {
            (Some((previous, _)), Some((who, end))) if previous == who => {
                let m = &mut s.meters[who.id.role as usize];
                m.credit(who, s.sequence, end);
                if m.ready() && (m.opened.is_some() || s.sequence != u64::from(meter::CAPACITY)) {
                    self.isolation_session.pending = Some((who, s.sequence));
                }
            }
            _ if self.isolation_session.arm.is_some() => self.clear_isolation_arm(),
            _ => {}
        }
    }
    pub fn isolation_transition_ready(&self) -> bool {
        self.isolation_session.pending.is_some()
    }
    pub fn publish_isolation_transition<T, E: std::fmt::Display>(
        &mut self,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        let (who, seq) = self
            .isolation_session
            .pending
            .take()
            .ok_or("No measured feeder transition")?;
        if self.isolation_session.arm != Some(who) || self.isolation_reading(who).is_none() {
            return Err("Feeder authority changed".into());
        }
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let s = candidate.isolation.as_mut().ok_or("Programmer missing")?;
        let m = &mut s.meters[who.id.role as usize];
        if seq != s.sequence || !m.ready() {
            return Err("Feeder meter changed".into());
        }
        m.publish(seq);
        let done = m.verified.is_some();
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let ack = writer(&bytes).map_err(|e| e.to_string())?;
        self.isolation = candidate.isolation;
        if done {
            self.clear_isolation_arm();
        }
        Ok(ack)
    }
    pub fn feeder_meter(&self, role: Feeder) -> Option<FeederMeter> {
        let s = self.isolation.as_ref()?;
        let m = &s.meters[role as usize];
        let load = m.load(s.sequence);
        Some(FeederMeter {
            supply: meter::CAPACITY - load,
            load,
            open: m.opened.is_some(),
            work_ticks: m.elapsed(false),
            verification_ticks: m.elapsed(true),
            verified: m.verified.is_some(),
        })
    }
}
