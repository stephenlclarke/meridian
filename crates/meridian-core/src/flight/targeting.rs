//! Original L337 targeting-computer selection/disclosure (a11fe169, TargetingComputer.swift,
//! AutoTargetControl.swift and TargetTelemetry.swift). This owns only transient game selection;
//! it grants no weapon, docking, equipment, or other World authority.
use super::{CombatIdentity, FlightInput, FlightMode, FlightView, ModuleKind, StepError, World};
use crate::docking::{RigidPose, Vec3};
use crate::equipment::{TargetingTier, WorkTarget, WorkTargetId, WorkTargetRole};
use crate::navigation::SystemId;
use crate::traffic::{NpcId, NpcPhase, NpcSnapshot, Population};
pub(super) mod discovery;
mod wreck_avoidance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetIdentity {
    Ship(NpcId),
    CrewRecorder { visit: u64 },
    Station { system: SystemId, visit: u64 },
    Work(WorkTargetId),
    Outlook(super::OutlookMarkerId),
    Survey(super::SurveyMarkerId),
    Glass(crate::GlassBody),
    GlassClock(crate::ClockId),
    Rescue(CombatIdentity, super::RescueBody),
}

impl TargetIdentity {
    pub fn label(self) -> String {
        match self {
            Self::CrewRecorder { .. } => "CDR-001".into(),
            Self::Ship(id) => format!("Target #{}", id.serial()),
            Self::Station { .. } => "Target #0".into(),
            Self::Work(WorkTargetId::Asteroid(id)) => format!("Rock #{}", id.ordinal() + 1),
            Self::Work(WorkTargetId::Ore(id)) => {
                format!("Ore #{}-{}", id.asteroid().ordinal() + 1, id.fragment() + 1)
            }
            Self::Work(WorkTargetId::Feeder(id)) => id.role.name().into(),
            Self::Work(WorkTargetId::Pell(id)) => id.body.label().into(),
            Self::Work(WorkTargetId::Wreck(id)) => format!("Wreck #{}", id.serial()),
            Self::Outlook(id) => id.label().into(),
            Self::Survey(id) => id.label().into(),
            Self::Glass(id) => id.label().into(),
            Self::GlassClock(id) => id.lineage.label().into(),
            Self::Rescue(_, body) => body.name().into(),
        }
    }

    fn order(self) -> (u8, u8, u8) {
        match self {
            Self::CrewRecorder { .. } => (5, 0, 0),
            Self::Ship(id) => (0, id.serial(), 0),
            Self::Station { .. } => (1, 0, 0),
            Self::Work(WorkTargetId::Asteroid(id)) => (2, id.ordinal(), 0),
            Self::Work(WorkTargetId::Ore(id)) => (3, id.asteroid().ordinal(), id.fragment()),
            Self::Work(WorkTargetId::Feeder(id)) => (6, id.role as u8, 0),
            Self::Work(WorkTargetId::Pell(id)) => (5, id.body.tag(), 0),
            Self::Work(WorkTargetId::Wreck(id)) => (4, id.serial(), 0),
            Self::Outlook(id) => (5, id.ordinal(), 0),
            Self::Survey(id) => (6, id.ordinal, 0),
            Self::Glass(id) => (9, id as u8, 0),
            Self::GlassClock(id) => (8, id.lineage as u8, id.generation),
            Self::Rescue(_, body) => (7, body as u8, 0),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TargetFilter {
    #[default]
    Ships,
    Mining,
    Salvage,
    All,
}

impl TargetFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ships => "Ships",
            Self::Mining => "Mining",
            Self::Salvage => "Salvage",
            Self::All => "All",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Ships => Self::Mining,
            Self::Mining => Self::Salvage,
            Self::Salvage => Self::All,
            Self::All => Self::Ships,
        }
    }

    fn includes_work(self, role: WorkTargetRole) -> bool {
        match role {
            WorkTargetRole::IsolationContact => self == Self::All,
            WorkTargetRole::RockHold | WorkTargetRole::OreTracking => {
                matches!(self, Self::Mining | Self::All)
            }
            WorkTargetRole::DepotRecovery | WorkTargetRole::WreckTracking => {
                matches!(self, Self::Salvage | Self::All)
            }
        }
    }
}

/// Measured by the desktop's actual front-view mesh clipping path. World still resolves
/// every supplied ID against its own live, same-visit actors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetingViewport {
    pub size: [u32; 2],
    pub front: Vec<NpcId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMode {
    Tracking,
    Station,
    Work(WorkTargetRole),
    Outlook,
    Rescue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetingSnapshot {
    pub tracked_fragment: Option<crate::mining::OreId>,
    pub identity: TargetIdentity,
    pub tier: Option<TargetingTier>,
    pub alien_hardware: bool,
    pub filter: TargetFilter,
    pub mode: TargetMode,
    pub guidance: &'static str,
    pub pose: RigidPose,
    pub model: Option<&'static str>,
    pub status: Option<&'static str>,
    pub fields: Vec<(&'static str, String)>,
}

type TargetDisplay = (
    TargetMode,
    &'static str,
    RigidPose,
    Option<&'static str>,
    Option<&'static str>,
    Vec<(&'static str, String)>,
);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Candidate {
    Ship(NpcSnapshot),
    Recorder(u64, RigidPose),
    Station(TargetIdentity, crate::docking::StationPose),
    Work(WorkTarget),
    Outlook(super::OutlookMarker),
    Survey(super::SurveyMarker),
    Glass(crate::GlassBody, RigidPose),
    GlassClock(crate::ClockBeacon),
    Rescue(CombatIdentity, super::RescueActor),
}

impl Candidate {
    fn identity(self) -> TargetIdentity {
        match self {
            Self::Recorder(visit, _) => TargetIdentity::CrewRecorder { visit },
            Self::Ship(actor) => TargetIdentity::Ship(actor.id),
            Self::Station(identity, _) => identity,
            Self::Work(work) => TargetIdentity::Work(work.id),
            Self::Outlook(marker) => TargetIdentity::Outlook(marker.id),
            Self::Survey(marker) => TargetIdentity::Survey(marker.id),
            Self::Glass(id, _) => TargetIdentity::Glass(id),
            Self::GlassClock(marker) => TargetIdentity::GlassClock(marker.id),
            Self::Rescue(identity, actor) => TargetIdentity::Rescue(identity, actor.body),
        }
    }

    fn assisted_aim(self, height: u32) -> (Vec3, f64) {
        let tolerance = pixel_tolerance(height);
        match self {
            // SH005's origin lies in a gap. Steer towards the central hull
            // and limit each axis to 0.3 m of error at 1,500 m, even on
            // small displays. The scanner and collision pose stay unchanged.
            Self::Glass(crate::GlassBody::UnionBison, pose) => {
                let hull = pose.position.add(pose.orientation.y.scale(8.0));
                (hull, tolerance.min(0.0002))
            }
            _ => (self.position(), tolerance),
        }
    }

    fn position(self) -> Vec3 {
        match self {
            Self::Recorder(_, pose) => pose.position,
            Self::Ship(actor) => actor.pose.position,
            Self::Station(_, pose) => pose.pose.position,
            Self::Work(work) => work.position,
            Self::Outlook(marker) => marker.pose.position,
            Self::Survey(marker) => marker.pose.position,
            Self::Glass(_, p) => p.position,
            Self::GlassClock(marker) => marker.pose.position,
            Self::Rescue(_, actor) => actor.pose.position,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub(super) struct State {
    selected: Option<TargetIdentity>,
    scanner: bool,
    manual: bool,
    pilot_override: bool,
    orientation_only: bool,
    work_status: Option<&'static str>,
    wreck_avoidance: Option<wreck_avoidance::Steering>,
    origin: Option<CombatIdentity>,
    tier: Option<TargetingTier>,
    filter: TargetFilter,
    cycle_filter: TargetFilter,
    size: [u32; 2],
    membership: Vec<TargetIdentity>,
    remaining: Vec<TargetIdentity>,
    visited: Vec<TargetIdentity>,
    mining_visited: Vec<TargetIdentity>,
    salvage_visited: Vec<TargetIdentity>,
}

impl State {
    fn cycle(
        &mut self,
        origin: CombatIdentity,
        tier: TargetingTier,
        size: [u32; 2],
        ordered: Vec<TargetIdentity>,
    ) -> Option<TargetIdentity> {
        if self.origin != Some(origin) {
            *self = Self {
                filter: self.filter,
                ..Self::default()
            };
            self.origin = Some(origin);
        }
        let mut membership = ordered.clone();
        membership.sort_by_key(|id| id.order());
        let changed = self.tier != Some(tier)
            || self.size != size
            || self.membership != membership
            || self.cycle_filter != self.filter;
        if changed || self.remaining.is_empty() {
            if !changed || ordered.iter().all(|id| self.visited.contains(id)) {
                self.visited.clear();
            }
            self.visited.retain(|id| membership.contains(id));
            self.remaining = ordered
                .into_iter()
                .filter(|id| !self.visited.contains(id))
                .collect();
        }
        self.tier = Some(tier);
        self.cycle_filter = self.filter;
        self.size = size;
        self.membership = membership;
        self.work_status = None;
        self.wreck_avoidance = None;
        self.selected = self.remaining.first().copied();
        if let Some(id) = self.selected {
            self.remaining.remove(0);
            self.visited.push(id);
        }
        self.selected
    }
}

fn is_live(actor: &NpcSnapshot) -> bool {
    actor.energy_hundredths > 0 && !matches!(actor.phase, NpcPhase::Complete | NpcPhase::Destroyed)
}

fn offset(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

fn grouped(candidate: Candidate, visible: &[NpcId], work_visible: &[WorkTargetId]) -> u8 {
    match candidate {
        Candidate::Ship(actor) if visible.contains(&actor.id) => 0,
        Candidate::Ship(_) | Candidate::Recorder(..) => 1,
        Candidate::Station(..) => 2,
        Candidate::Work(work) if work_visible.contains(&work.id) => 0,
        Candidate::Work(_) => 1,
        Candidate::Glass(..)
        | Candidate::GlassClock(_)
        | Candidate::Outlook(_)
        | Candidate::Survey(_)
        | Candidate::Rescue(..) => 1,
    }
}

fn pixel_tolerance(height: u32) -> f64 {
    1.5 / (f64::from(height.max(1)) * 0.8)
}

fn target_bearing(player: RigidPose, position: Vec3) -> [f64; 2] {
    let local = player
        .orientation
        .inverse_coordinates(offset(position, player.position));
    [
        local.x.atan2(local.z),
        local.y.atan2(local.x.hypot(local.z)),
    ]
}

impl World {
    fn targeting_origin(&self) -> Option<CombatIdentity> {
        let snapshot = self.snapshot();
        if snapshot.mode != FlightMode::Flight
            || snapshot.navigation?.travel.is_some()
            || self.emp.electrical_disabled()
            || self
                .combat_snapshot()
                .is_some_and(|combat| combat.player.destroyed)
        {
            return None;
        }
        self.combat_identity()
    }

    fn targeting_candidates(
        &self,
        origin: CombatIdentity,
        include_station: bool,
    ) -> Vec<Candidate> {
        let mut ships = self
            .traffic_snapshot()
            .map_or_else(Vec::new, |traffic| traffic.actors);
        if let Some(mule) = self
            .mule_actor_snapshot()
            .filter(|mule| mule.is_renas_encounter())
        {
            ships.push(*mule.actor());
        }
        let mut candidates: Vec<_> = ships
            .into_iter()
            .filter(|actor| {
                is_live(actor)
                    && actor.id.profile() == origin.owner
                    && actor.id.system() == origin.system
            })
            .map(Candidate::Ship)
            .collect();
        candidates.extend(
            self.glass_bodies()
                .into_iter()
                .map(|(id, p)| Candidate::Glass(id, p)),
        );
        candidates.extend(self.outlook_markers().into_iter().map(Candidate::Outlook));
        candidates.extend(
            self.glass_meridian_clocks()
                .into_iter()
                .map(Candidate::GlassClock),
        );
        candidates.extend(self.survey_markers().into_iter().map(Candidate::Survey));
        if include_station && let Some(station) = self.state.station {
            candidates.push(Candidate::Station(
                TargetIdentity::Station {
                    system: origin.system,
                    visit: origin.visit,
                },
                station,
            ));
        }
        candidates
    }

    fn scanner_candidates(&self, origin: CombatIdentity) -> Vec<Candidate> {
        let mut contacts = self.targeting_candidates(origin, true);
        if let Some(scene) = self.recorder_encounter()
            && self.recorder_in_space()
        {
            contacts.push(Candidate::Recorder(origin.visit, scene.recorder));
        }
        for work in self.available_work_contacts(false) {
            if matches!(work.id, WorkTargetId::Wreck(id) if contacts.iter().any(|c| c.identity() == TargetIdentity::Ship(id)))
            {
                continue;
            }
            contacts.push(Candidate::Work(work));
        }
        contacts
    }

    /// Selectable contacts in the scanner frame, independent of view and fitted assistance.
    pub fn scanner_targets(&self) -> Vec<(TargetIdentity, Vec3)> {
        let Some(origin) = self.targeting_origin() else {
            return Vec::new();
        };
        let Some(player) = super::flight_pose(self.state.position, self.state.orientation) else {
            return Vec::new();
        };
        let mut contacts: Vec<_> = self
            .scanner_candidates(origin)
            .into_iter()
            .map(|c| (c.identity(), c.position()))
            .collect();
        contacts.extend(self.rescue_actors().into_iter().map(|actor| {
            (
                TargetIdentity::Rescue(origin, actor.body),
                actor.pose.position,
            )
        }));
        let range = |position| {
            let delta = offset(position, player.position);
            delta.dot(delta)
        };
        contacts.sort_by(|(a, pa), (b, pb)| {
            range(*pa)
                .total_cmp(&range(*pb))
                .then_with(|| a.order().cmp(&b.order()))
        });
        contacts
    }

    pub fn cycle_scanner_target(
        &mut self,
        expected_tick: u64,
        size: [u32; 2],
    ) -> Result<bool, StepError> {
        self.cycle_scanner_contacts(expected_tick, size, TargetFilter::All, false)
    }

    pub fn cycle_scanner_target_or_clear(
        &mut self,
        expected_tick: u64,
        size: [u32; 2],
    ) -> Result<bool, StepError> {
        self.cycle_scanner_contacts(expected_tick, size, TargetFilter::All, true)
    }

    /// Select a live rock or released ore fragment using the fitted mining computer.
    pub fn cycle_mining_contact(
        &mut self,
        expected_tick: u64,
        size: [u32; 2],
    ) -> Result<bool, StepError> {
        self.cycle_scanner_contacts(expected_tick, size, TargetFilter::Mining, false)
    }

    /// Select a terminal wreck with external cargo still available for recovery.
    pub fn cycle_salvage_contact(
        &mut self,
        expected_tick: u64,
        size: [u32; 2],
    ) -> Result<bool, StepError> {
        self.cycle_scanner_contacts(expected_tick, size, TargetFilter::Salvage, false)
    }

    fn cycle_scanner_contacts(
        &mut self,
        expected_tick: u64,
        size: [u32; 2],
        filter: TargetFilter,
        clear_after_last: bool,
    ) -> Result<bool, StepError> {
        if expected_tick != self.state.tick {
            return Err(StepError::StaleCommand);
        }
        if self.is_paused() {
            return Err(StepError::Paused);
        }
        if size.contains(&0) {
            return Err(StepError::InvalidMode);
        }
        let origin = self.targeting_origin().ok_or(StepError::InvalidMode)?;
        match filter {
            TargetFilter::Mining if !self.work_targeting_fit().mining => return Ok(false),
            TargetFilter::Salvage if !self.work_targeting_fit().salvage => return Ok(false),
            _ => {}
        }
        let is_mining = |id: &TargetIdentity| {
            matches!(
                id,
                TargetIdentity::Work(WorkTargetId::Asteroid(_) | WorkTargetId::Ore(_))
            )
        };
        let contacts = self.scanner_targets();
        let is_salvage = |id: &TargetIdentity| {
            matches!(
                id,
                TargetIdentity::Work(WorkTargetId::Wreck(source))
                    if self.auto_salvage_eligible(*source)
            )
        };
        let salvage_contacts: Vec<_> = contacts
            .iter()
            .map(|(id, _)| *id)
            .filter(is_salvage)
            .collect();
        let includes = |id: TargetIdentity| match (filter, id) {
            (TargetFilter::All, _) | (TargetFilter::Ships, TargetIdentity::Ship(_)) => true,
            (
                TargetFilter::Mining,
                TargetIdentity::Work(WorkTargetId::Asteroid(_) | WorkTargetId::Ore(_)),
            ) => true,
            (TargetFilter::Salvage, _) => salvage_contacts.contains(&id),
            _ => false,
        };
        let ordered: Vec<_> = contacts
            .iter()
            .filter_map(|(id, _)| includes(*id).then_some(*id))
            .collect();
        if filter != TargetFilter::All && ordered.is_empty() {
            return Ok(false);
        }
        if self.targeting.origin != Some(origin) || !self.targeting.scanner {
            self.targeting.visited.clear();
            self.targeting.mining_visited.clear();
            self.targeting.salvage_visited.clear();
        }
        self.targeting
            .visited
            .retain(|id| contacts.iter().any(|(other, _)| id == other));
        self.targeting
            .mining_visited
            .retain(|id| contacts.iter().any(|(other, _)| id == other));
        self.targeting
            .salvage_visited
            .retain(|id| salvage_contacts.contains(id));
        let visited = match filter {
            TargetFilter::Mining => &mut self.targeting.mining_visited,
            TargetFilter::Salvage => &mut self.targeting.salvage_visited,
            _ => &mut self.targeting.visited,
        };
        let wrapped = ordered.iter().all(|id| visited.contains(id));
        let skip_on_wrap = if wrapped {
            visited.clear();
            if ordered.len() > 1 {
                self.targeting.selected
            } else {
                None
            }
        } else {
            None
        };
        let next = if wrapped && clear_after_last && self.targeting.selected.is_some() {
            None
        } else {
            ordered
                .into_iter()
                .find(|id| Some(*id) != skip_on_wrap && !visited.contains(id))
        };
        if let Some(id) = next {
            if !self.targeting.visited.contains(&id) {
                self.targeting.visited.push(id);
            }
            if is_mining(&id) && !self.targeting.mining_visited.contains(&id) {
                self.targeting.mining_visited.push(id);
            }
            if salvage_contacts.contains(&id) && !self.targeting.salvage_visited.contains(&id) {
                self.targeting.salvage_visited.push(id);
            }
        }
        self.auto_docking = None;
        self.targeting.scanner = true;
        self.targeting.pilot_override = false;
        self.targeting.filter = filter;
        self.targeting.origin = Some(origin);
        if next != self.targeting.selected {
            self.clear_isolation_arm();
            self.interrupt_orbital_reading();
        }
        self.targeting.selected = next;
        self.targeting.size = size;
        self.targeting.work_status = None;
        self.targeting.wreck_avoidance = None;
        if next.is_some() && !self.manual_scanner_target() {
            self.request_flight_view(FlightView::Front, expected_tick)
                .map_err(|_| StepError::InvalidMode)?;
        }
        Ok(next.is_some())
    }

    pub(in crate::flight) fn targeting_is_manual_for_practice(&self) -> bool {
        self.targeting.selected.is_none() || self.manual_scanner_target()
    }
    pub fn manual_scanner_target(&self) -> bool {
        self.targeting.scanner
            && self.targeting.selected.is_some()
            && (self.targeting.manual
                || self.targeting.pilot_override
                || self.targeting_tier().is_none())
    }

    fn scanner_orientation_only(&self) -> bool {
        self.targeting.scanner && self.targeting.orientation_only
    }

    /// Choose what the computer may do when scanner assistance is engaged.
    pub fn toggle_orientation_only(&mut self) -> Result<bool, &'static str> {
        if self.is_paused() {
            return Err("Resume flight to change targeting");
        }
        if self.targeting_origin().is_none() {
            return Err("Target assistance unavailable");
        }
        if self.targeting_tier().is_none() {
            return Err("Fit a targeting core for orientation assistance");
        }
        self.targeting.orientation_only = !self.targeting.orientation_only;
        if self.scanner_orientation_only() {
            self.mark_released_fragment();
            if self.targeting_station_selected() {
                self.auto_docking = None;
            }
            self.targeting.work_status = None;
            self.targeting.wreck_avoidance = None;
        }
        Ok(self.targeting.orientation_only)
    }

    /// The pilot can operate real fitted work equipment while using steering assistance.
    pub fn pilot_operates_selected_tool(&self) -> bool {
        if !self.targeting.scanner {
            return false;
        }
        let Some((_, candidate)) = self.current_target() else {
            return false;
        };
        let is_work = match candidate {
            Candidate::Work(_) => true,
            Candidate::Ship(ship) => ship.electrical_disabled,
            Candidate::Station(..)
            | Candidate::Recorder(..)
            | Candidate::Glass(..)
            | Candidate::GlassClock(_)
            | Candidate::Outlook(_)
            | Candidate::Survey(_)
            | Candidate::Rescue(..) => false,
        };
        is_work && self.automatic_work_target(candidate).is_none()
    }

    fn mark_released_fragment(&mut self) {
        let Some(TargetIdentity::Work(WorkTargetId::Asteroid(id))) = self.targeting.selected else {
            return;
        };
        if self
            .mining
            .body(usize::from(id.ordinal()))
            .is_some_and(|rock| rock.id == id && rock.remaining_energy <= 0.0)
            && let Some(fragment) = self.mining_collection_target(id)
        {
            let fragment = TargetIdentity::Work(WorkTargetId::Ore(fragment.id));
            self.targeting.selected = Some(fragment);
            if !self.targeting.visited.contains(&fragment) {
                self.targeting.visited.push(fragment);
            }
            if !self.targeting.mining_visited.contains(&fragment) {
                self.targeting.mining_visited.push(fragment);
            }
        }
    }

    pub fn toggle_scanner_assistance(&mut self) -> Result<bool, StepError> {
        if self.is_paused() {
            return Err(StepError::Paused);
        }
        self.targeting_origin().ok_or(StepError::InvalidMode)?;
        self.targeting.manual = !(self.targeting.manual || self.targeting.pilot_override);
        self.targeting.pilot_override = false;
        if self.targeting.manual {
            self.mark_released_fragment();
        }
        self.auto_docking = None;
        self.targeting.work_status = None;
        self.targeting.wreck_avoidance = None;
        let enabled = !self.targeting.manual && self.targeting_tier().is_some();
        if enabled && self.targeting.selected.is_some() {
            self.request_flight_view(FlightView::Front, self.state.tick)
                .map_err(|_| StepError::InvalidMode)?;
        }
        Ok(enabled)
    }

    /// Cycle the fitted scanner through full assistance, facing only and manual designation.
    pub fn cycle_scanner_assistance(&mut self) -> Result<&'static str, &'static str> {
        if self.is_paused() || self.targeting_origin().is_none() {
            return Err("Resume local flight to change targeting");
        }
        if self.targeting_tier().is_none() {
            return Err("Manual targeting: fit a core for assistance");
        }
        if self.targeting.manual || self.targeting.pilot_override {
            self.targeting.orientation_only = false;
            self.toggle_scanner_assistance()
                .map_err(|_| "Target assistance unavailable")?;
            Ok("Target assistance enabled")
        } else if self.targeting.orientation_only {
            self.toggle_scanner_assistance()
                .map_err(|_| "Target assistance unavailable")?;
            Ok("Manual target designation; assistance off")
        } else {
            self.toggle_orientation_only()?;
            Ok("Target assistance: face contact only")
        }
    }

    pub(super) fn station_docking_assistance(&self) -> bool {
        self.targeting_station_selected()
            && !self.manual_scanner_target()
            && !self.scanner_orientation_only()
            && self
                .targeting_tier()
                .is_some_and(|t| t >= TargetingTier::Docking)
            && self.docking_computer_available()
    }

    pub fn cycle_targeting(
        &mut self,
        expected_tick: u64,
        viewport: TargetingViewport,
    ) -> Result<bool, StepError> {
        self.cycle_targeting_with_work(expected_tick, viewport, &[])
    }

    pub fn cycle_targeting_with_work(
        &mut self,
        expected_tick: u64,
        viewport: TargetingViewport,
        work_visible: &[WorkTargetId],
    ) -> Result<bool, StepError> {
        if expected_tick != self.state.tick {
            return Err(StepError::StaleCommand);
        }
        if self.is_paused() {
            return Err(StepError::Paused);
        }
        let origin = self.targeting_origin().ok_or(StepError::InvalidMode)?;
        let tier = self.targeting_tier().ok_or(StepError::InvalidMode)?;
        if viewport.size.contains(&0) {
            return Err(StepError::InvalidMode);
        }
        let player = super::flight_pose(self.state.position, self.state.orientation)
            .ok_or(StepError::NonFiniteState)?;
        let filter = self.targeting.filter;
        let mut candidates = if matches!(filter, TargetFilter::Ships | TargetFilter::All) {
            let mut ships = self.targeting_candidates(origin, tier >= TargetingTier::Docking);
            ships.retain(|candidate| {
                tier >= TargetingTier::Advanced
                    || grouped(*candidate, &viewport.front, work_visible) == 0
            });
            ships
        } else {
            Vec::new()
        };
        if matches!(filter, TargetFilter::Salvage | TargetFilter::All) {
            candidates.extend(
                self.rescue_actors()
                    .into_iter()
                    .map(|actor| Candidate::Rescue(origin, actor)),
            );
        }
        if filter != TargetFilter::Ships {
            candidates.extend(
                self.work_targets()
                    .into_iter()
                    .filter(|work| filter.includes_work(work.role))
                    .filter(|work| !matches!(work.id, WorkTargetId::Wreck(id)
                        if filter == TargetFilter::All && candidates.iter().any(|c| matches!(c, Candidate::Ship(ship) if ship.id == id))))
                    .map(Candidate::Work)
                    .collect::<Vec<_>>(),
            );
        }
        candidates.sort_by(|a, b| {
            let distance = |candidate: Candidate| {
                let delta = offset(candidate.position(), player.position);
                delta.dot(delta)
            };
            grouped(*a, &viewport.front, work_visible)
                .cmp(&grouped(*b, &viewport.front, work_visible))
                .then_with(|| distance(*a).total_cmp(&distance(*b)))
                .then_with(|| a.identity().order().cmp(&b.identity().order()))
        });
        let ordered = candidates
            .iter()
            .copied()
            .map(Candidate::identity)
            .collect();
        let station_was_selected = matches!(
            self.targeting.selected,
            Some(TargetIdentity::Station { .. })
        );
        let previous = self.targeting.selected;
        let selected = self.targeting.cycle(origin, tier, viewport.size, ordered);
        if previous != selected {
            self.interrupt_orbital_reading();
        }
        self.targeting.scanner = false;
        if (station_was_selected || selected.is_some())
            && !matches!(selected, Some(TargetIdentity::Station { .. }))
        {
            self.auto_docking = None;
        }
        self.targeting.work_status = selected
            .and_then(|id| {
                candidates
                    .iter()
                    .find(|candidate| candidate.identity() == id)
            })
            .and_then(|candidate| self.automatic_work_target(*candidate))
            .map(|_| "Approaching work target");
        // Selection is a cockpit command, not an automatic launch or weapon command.
        if selected.is_some() {
            self.request_flight_view(FlightView::Front, expected_tick)
                .map_err(|_| StepError::InvalidMode)?;
        }
        Ok(selected.is_some())
    }

    pub(super) fn take_manual_control(&mut self) {
        if self.targeting.scanner && self.targeting.selected.is_some() {
            self.mark_released_fragment();
            self.targeting.pilot_override = true;
            self.targeting.work_status = None;
            self.targeting.wreck_avoidance = None;
        } else {
            self.cancel_targeting();
        }
    }

    pub fn cancel_targeting(&mut self) {
        self.clear_isolation_arm();
        self.interrupt_orbital_reading();
        if matches!(
            self.targeting.selected,
            Some(TargetIdentity::Station { .. })
        ) {
            self.auto_docking = None;
        }
        self.targeting.work_status = None;
        self.targeting.selected = None;
        self.targeting.wreck_avoidance = None;
    }

    pub fn target_filter(&self) -> TargetFilter {
        self.targeting.filter
    }

    pub fn cycle_target_filter(&mut self) -> Result<TargetFilter, StepError> {
        if self.is_paused() {
            return Err(StepError::Paused);
        }
        if self.targeting_origin().is_none() {
            return Err(StepError::InvalidMode);
        }
        self.cancel_targeting();
        self.targeting.filter = self.targeting.filter.next();
        Ok(self.targeting.filter)
    }

    fn current_target(&self) -> Option<(Option<ModuleKind>, Candidate)> {
        let selected = self.targeting.selected?;
        let origin = self.targeting_origin()?;
        if self.targeting.origin != Some(origin) {
            return None;
        }
        let fitted = self.fitted_targeting();
        if let TargetIdentity::Rescue(identity, body) = selected {
            if identity != origin
                || !(self.targeting.scanner
                    || matches!(
                        self.targeting.filter,
                        TargetFilter::Salvage | TargetFilter::All
                    ) && fitted.is_some())
            {
                return None;
            }
            return self
                .rescue_actors()
                .into_iter()
                .find(|a| a.body == body)
                .map(|a| (fitted, Candidate::Rescue(origin, a)));
        }
        if self.targeting.scanner {
            // Recheck the live feeder and its full issue and visit identity without
            // rebuilding unrelated ship and wreck contacts on every flight tick.
            if let TargetIdentity::Work(id @ WorkTargetId::Feeder(_)) = selected {
                return self
                    .feeder_work_contacts()
                    .find(|work| work.id == id)
                    .map(|work| (fitted, Candidate::Work(work)));
            }
            if let TargetIdentity::Work(WorkTargetId::Asteroid(id)) = selected {
                // Only a previously acquired automated mining job can follow ore after
                // its parent disappears. A fresh scanner pass lists the fragment itself.
                let retain_source = !self.manual_scanner_target()
                    && !self.scanner_orientation_only()
                    && self.work_targeting_fit().mining;
                return self
                    .available_work_contacts(retain_source)
                    .into_iter()
                    .find(|work| work.id == WorkTargetId::Asteroid(id))
                    .map(|work| (fitted, Candidate::Work(work)));
            }
            return self
                .scanner_candidates(origin)
                .into_iter()
                .find(|c| c.identity() == selected)
                .map(|c| (fitted, c));
        }
        let tier = fitted?.targeting_tier()?;
        if let TargetIdentity::Work(id) = selected {
            return self
                .work_targets()
                .into_iter()
                .find(|work| work.id == id && self.targeting.filter.includes_work(work.role))
                .map(|work| (fitted, Candidate::Work(work)));
        }
        self.targeting_candidates(origin, tier >= TargetingTier::Docking)
            .into_iter()
            .find(|c| c.identity() == selected)
            .map(|c| (fitted, c))
    }

    pub(super) fn selected_recorder(&self, visit: u64) -> bool {
        self.targeting.scanner
            && self.targeting.selected == Some(TargetIdentity::CrewRecorder { visit })
            && self.targeting.origin == self.combat_identity()
    }
    pub(super) fn selected_orbital_target(&self) -> Option<TargetIdentity> {
        match self.targeting.selected? {
            TargetIdentity::Glass(_)
            | TargetIdentity::GlassClock(_)
            | TargetIdentity::Outlook(_)
            | TargetIdentity::Survey(_) => {
                self.current_target().map(|(_, target)| target.identity())
            }
            _ => None,
        }
    }

    pub fn targeting_station_selected(&self) -> bool {
        matches!(
            self.targeting.selected,
            Some(TargetIdentity::Station { .. })
        ) && matches!(self.current_target(), Some((_, Candidate::Station(..))))
    }

    pub fn selected_work_target(&self) -> Option<WorkTarget> {
        match self.current_target()? {
            (_, Candidate::Work(work)) => Some(work),
            (_, Candidate::Ship(ship)) if self.targeting.scanner && ship.electrical_disabled => {
                Some(WorkTarget {
                    id: WorkTargetId::Wreck(ship.id),
                    role: WorkTargetRole::WreckTracking,
                    position: ship.pose.position,
                })
            }
            _ => None,
        }
    }

    fn automatic_work_target(&self, candidate: Candidate) -> Option<WorkTarget> {
        if self.manual_scanner_target() || self.scanner_orientation_only() {
            return None;
        }
        if self.targeting.scanner
            && let Candidate::Work(work) = candidate
        {
            let supported = match work.id {
                WorkTargetId::Feeder(_) => false,
                WorkTargetId::Pell(_) | WorkTargetId::Wreck(_) => self.work_targeting_fit().salvage,
                _ => self.work_targeting_fit().mining,
            };
            if !supported {
                return None;
            }
        }
        match candidate {
            Candidate::Work(work) if work.role == WorkTargetRole::RockHold => {
                if let WorkTargetId::Asteroid(id) = work.id
                    && let Some(fragment) = self.mining_collection_target(id)
                {
                    return Some(WorkTarget {
                        id: WorkTargetId::Ore(fragment.id),
                        role: WorkTargetRole::OreTracking,
                        position: fragment.position,
                    });
                }
                Some(work)
            }
            Candidate::Work(work) => Some(work),
            Candidate::Ship(ship)
                if ship.electrical_disabled && self.work_targeting_fit().salvage =>
            {
                Some(WorkTarget {
                    id: WorkTargetId::Wreck(ship.id),
                    role: WorkTargetRole::WreckTracking,
                    position: ship.pose.position,
                })
            }
            _ => None,
        }
    }

    /// Advanced targeting can fly the approach while the pilot still operates the tool.
    fn approach_target(&self, candidate: Candidate) -> Option<WorkTarget> {
        if let Some(work) = self.automatic_work_target(candidate) {
            return Some(work);
        }
        if !self.targeting.scanner
            || self.manual_scanner_target()
            || self.scanner_orientation_only()
            || self.targeting_tier()? < TargetingTier::Advanced
        {
            return None;
        }
        match candidate {
            Candidate::Work(work) if work.role != WorkTargetRole::OreTracking => Some(work),
            Candidate::Ship(ship) if ship.electrical_disabled => Some(WorkTarget {
                id: WorkTargetId::Wreck(ship.id),
                role: WorkTargetRole::WreckTracking,
                position: ship.pose.position,
            }),
            _ => None,
        }
    }

    pub fn selected_disabled_salvage_target(&self) -> Option<NpcId> {
        let id = match self.targeting.selected? {
            TargetIdentity::Ship(id) | TargetIdentity::Work(WorkTargetId::Wreck(id)) => id,
            _ => return None,
        };
        // A stored ID alone does not establish that the selection is still live.
        self.current_target()?;
        self.traffic_snapshot()?
            .actors
            .into_iter()
            .find(|actor| actor.id == id && actor.electrical_disabled && is_live(actor))
            .map(|actor| actor.id)
    }

    pub fn automatic_work_status(&self) -> Option<&'static str> {
        self.targeting.work_status
    }

    pub(super) fn advance_selected_work(&mut self) {
        let selected = self.current_target().map(|(_, candidate)| candidate);
        let work = selected.and_then(|candidate| self.automatic_work_target(candidate));
        let wreck = work.and_then(|target| match target.id {
            WorkTargetId::Wreck(id) => Some(id),
            _ => None,
        });
        if self
            .modular
            .salvage_exchange_source()
            .is_some_and(|id| Some(id) != wreck)
            && self.restore_auto_salvage_tool().is_err()
        {
            self.targeting.work_status = Some("Cutter return unavailable");
            return;
        }
        let mining_lock = work.is_some()
            && matches!(
                selected.map(Candidate::identity),
                Some(TargetIdentity::Work(WorkTargetId::Asteroid(_)))
            );
        if let Some(WorkTargetId::Ore(ore)) = work.map(|target| target.id) {
            // Pursuing a released fragment keeps the original asteroid lock and tool.
            // The intake itself depends on the scoops, including for a direct ore lock.
            let status = self.auto_scoop_mined_ore_tick(ore.asteroid());
            let completed = self.current_target().is_none();
            if completed {
                self.cancel_targeting();
            } else {
                self.targeting.work_status = Some(status);
            }
            if (!mining_lock || completed) && self.restore_auto_mining_tool().is_err() {
                self.targeting.work_status = Some("Tool change unavailable");
            }
            return;
        }
        if let Err(status) = self.prepare_selected_work_tool(mining_lock, wreck) {
            self.targeting.work_status = Some(status);
            return;
        }
        let Some(work) = work else {
            self.targeting.work_status = None;
            return;
        };
        if self.targeting.wreck_avoidance.is_some() {
            self.targeting.work_status = Some("Braking for clearance");
            return;
        }
        let Some(standoff) = self.work_standoff(work) else {
            return;
        };
        let Some(pose) = super::flight_pose(self.state.position, self.state.orientation) else {
            return;
        };
        let vector = offset(work.position, pose.position);
        let range = vector.dot(vector).sqrt();
        // Recheck the accepted pose and live target after both have moved this tick.
        let at_work_speed = self
            .moving_work_course(work, pose)
            .map_or(self.state.speed <= 0.1, |(_, _, relative_speed)| {
                relative_speed <= 1.0
            });
        let holding = (range - standoff).abs() <= 0.5
            && at_work_speed
            && vector.dot(pose.orientation.z) >= range * 0.999;
        self.targeting.work_status = Some(if !holding {
            "Approaching work target"
        } else {
            match work.id {
                WorkTargetId::Asteroid(id) => self.auto_mine_tick(id),
                WorkTargetId::Wreck(id) if self.selected_disabled_salvage_target() == Some(id) => {
                    match self.review_occupied_cut(id, self.state.tick) {
                        Ok(_) => "Occupied: confirm cut",
                        Err(super::OccupiedCutError::MissingFit) => {
                            "Check cutter and scoop fittings"
                        }
                        Err(super::OccupiedCutError::UnsafeHold) => "Establish salvage hold",
                        Err(super::OccupiedCutError::Cooldown) => "Cutter cooling",
                        Err(_) => "Occupied contact unavailable",
                    }
                }
                WorkTargetId::Wreck(id) => self.auto_salvage_tick(id),
                WorkTargetId::Feeder(_) | WorkTargetId::Pell(_) | WorkTargetId::Ore(_) => return,
            }
        });
    }

    fn prepare_selected_work_tool(
        &mut self,
        mining_lock: bool,
        wreck: Option<NpcId>,
    ) -> Result<(), &'static str> {
        if !mining_lock {
            if self.restore_auto_mining_tool().is_err() {
                return Err("Tool change unavailable");
            }
        } else if let Err(err) = self.select_auto_mining_tool() {
            return Err(match err {
                crate::mining::MiningError::ProtectedActivity => "Protected activity",
                crate::mining::MiningError::NoCompatibleFittedTool => "Fit mining laser",
                _ => "Tool change unavailable",
            });
        }
        if let Some(id) = wreck
            && let Err(error) = self.select_auto_salvage_tool(id)
        {
            return Err(match error {
                super::ModuleError::MissingItem => "Salvage cutter required",
                super::ModuleError::Capacity => "No free cutter mount",
                super::ModuleError::MissingPrerequisite if self.fitted_fuel_scoops().is_none() => {
                    "Scoops not fitted"
                }
                _ => "Cutter unavailable",
            });
        }
        Ok(())
    }

    /// One selected live actor, not an owned missile lock. Manual steering releases tracking;
    /// station guidance is provided separately by the native docking controller.
    pub fn targeting_flight_input(&mut self, input: FlightInput) -> FlightInput {
        if self.targeting.selected.is_none() {
            return input;
        }
        let Some((_, target)) = self.current_target() else {
            self.cancel_targeting();
            return input;
        };
        if self.manual_scanner_target() {
            return input;
        }
        let work = self.approach_target(target);
        if input.pitch != 0.0
            || input.yaw != 0.0
            || input.roll != 0.0
            || (work.is_some()
                || self.station_docking_assistance()
                || !self.targeting.scanner
                    && matches!(target, Candidate::Station(..) | Candidate::Work(_)))
                && (input.throttle != 0.0 || input.brake)
        {
            self.take_manual_control();
            return input;
        }
        if matches!(target, Candidate::Station(..)) && self.station_docking_assistance() {
            return input;
        }
        let Some(player) = super::flight_pose(self.state.position, self.state.orientation) else {
            return input;
        };
        let (point, tolerance) = target.assisted_aim(self.targeting.size[1]);
        let mut aim = work.map_or(point, |work| work.position);
        let collecting =
            work.is_some_and(|w| matches!(w.id, WorkTargetId::Ore(_) | WorkTargetId::Pell(_)));
        if !collecting && let Some(standoff) = work.and_then(|w| self.work_standoff(w)) {
            let delta = offset(aim, player.position);
            if delta.dot(delta).sqrt() < standoff - 0.25 {
                // Only forward thrust is available. Face away to recover the work distance,
                // then turn back towards the target for cutting or mining.
                aim = offset(player.position, delta);
            }
        }
        if let Some((point, _, _)) = work.and_then(|target| self.moving_work_course(target, player))
        {
            aim = point;
        }
        let [bearing, mut elevation] = target_bearing(player, aim);
        if collecting {
            let range = offset(aim, player.position);
            if work
                .and_then(|target| self.work_standoff(target))
                .is_some_and(|distance| range.dot(range).sqrt() <= distance + 1.0)
            {
                // Turn above the fragment at the working distance, once its entire
                // mesh can enter the lower-forward aperture.
                elevation += 45.0_f64.atan2(55.0);
            }
        }
        let control = |angle: f64, rate: f32| {
            if angle.abs() <= tolerance {
                0.0
            } else {
                (angle / f64::from(rate * super::FIXED_DELTA_SECONDS)).clamp(-1.0, 1.0) as f32
            }
        };
        let hull = self.flight_dynamics();
        let (_, _, pitch_rate, yaw_rate, _) = hull.flight_rates();
        let yaw = control(bearing, yaw_rate);
        let pitch = control(elevation, pitch_rate);
        let output = FlightInput {
            yaw,
            pitch,
            ..input
        };
        if let Some(work) = work {
            let desired = self.work_hold_input(work, output);
            if let WorkTargetId::Wreck(id) = work.id
                && self.auto_salvage_eligible(id)
                && let Some(geometry) = self.station_data.as_ref()
            {
                return wreck_avoidance::protect(
                    &mut self.targeting.wreck_avoidance,
                    self.state,
                    hull,
                    work.position,
                    geometry.player_npc_clearance() + 1.0,
                    desired,
                );
            }
            self.targeting.wreck_avoidance = None;
            desired
        } else {
            self.targeting.wreck_avoidance = None;
            output
        }
    }

    pub fn targeting_snapshot(&self) -> Option<TargetingSnapshot> {
        let (hardware, candidate) = self.current_target()?;
        let installed = hardware.and_then(ModuleKind::targeting_tier);
        let tier = installed.unwrap_or(TargetingTier::Basic);
        let identity = candidate.identity();
        let displayed_work = match candidate {
            Candidate::Work(work) => Some(self.automatic_work_target(candidate).unwrap_or(work)),
            _ => None,
        };
        let (mode, guidance, pose, model, status, fields) = match candidate {
            Candidate::Glass(id, pose) => (
                TargetMode::Outlook,
                id.label(),
                pose,
                Some(id.label()),
                Some(if self.expedition_body().is_some() {
                    "Expedition"
                } else {
                    "The Glass Meridian"
                }),
                vec![],
            ),
            Candidate::GlassClock(clock) => (
                TargetMode::Outlook,
                "Certified Glass Meridian clock",
                clock.pose,
                Some(clock.id.lineage.label()),
                Some("Venn commission"),
                if self.glass_clock_read(clock.id.lineage) {
                    vec![("Reading", "Saved".into())]
                } else {
                    vec![(
                        "Hold aim",
                        format!("{:.1}/12 s", self.glass_clock_elapsed_ticks() as f64 / 60.0),
                    )]
                },
            ),
            Candidate::Survey(marker) => {
                let readings = self.survey_readings();
                let mut fields = vec![("Readings", format!("{readings}/3"))];
                if let Some(lost) = self.survey_unread_loss() {
                    fields.push(("Lost target", format!("{lost}: cancel at Avenor")));
                } else if usize::from(marker.id.ordinal) == readings {
                    fields.push((
                        "Hold aim",
                        format!("{:.1}/12 s", self.survey_elapsed_ticks() as f64 / 60.0),
                    ));
                }
                (
                    TargetMode::Outlook,
                    "Survey marker",
                    marker.pose,
                    Some(marker.id.label()),
                    Some("Consented orbital survey"),
                    fields,
                )
            }
            Candidate::Rescue(_, actor) => (
                TargetMode::Rescue,
                "Align lower scoop",
                actor.pose,
                Some(actor.body.name()),
                Some("Cedamar rescue"),
                vec![("Intake", "45 m below, 55 m forward, at most 15 m/s".into())],
            ),
            Candidate::Outlook(marker) => {
                let readings = self.outlook_reading_count();
                let mut fields = vec![("Readings", format!("{readings}/3"))];
                if usize::from(marker.id.ordinal()) == readings
                    && !self.outlook_unread_marker_lost()
                {
                    let seconds = self.outlook_dwell_ticks() as f64 / 60.0;
                    fields.push(("Hold aim", format!("{seconds:.1}/12 s")));
                }
                (
                    TargetMode::Outlook,
                    "View marker",
                    marker.pose,
                    Some(marker.id.label()),
                    Some("Orbital Outlook"),
                    fields,
                )
            }
            Candidate::Ship(actor) => self.ship_target_display(actor, tier)?,
            Candidate::Recorder(_, pose) => {
                let p = super::flight_pose(self.state.position, self.state.orientation)?;
                let delta = offset(pose.position, p.position);
                (
                    TargetMode::Tracking,
                    if self.recorder_identified() {
                        "Fly a slow scoop pass beneath the nose"
                    } else {
                        "Face the recorder at 250–1,500 m"
                    },
                    pose,
                    Some("SH058"),
                    Some("SENN archive property"),
                    vec![("Range", format!("{:.0} m", delta.dot(delta).sqrt()))],
                )
            }
            Candidate::Station(_, pose) => self.station_target_display(pose, tier)?,
            Candidate::Work(selected) => {
                self.work_target_display(displayed_work.unwrap_or(selected), tier)
            }
        };
        Some(TargetingSnapshot {
            tracked_fragment: displayed_work.and_then(|work| match work.id {
                WorkTargetId::Ore(id) => Some(id),
                _ => None,
            }),
            identity,
            tier: installed,
            alien_hardware: hardware == Some(ModuleKind::AlienTargeting),
            filter: self.targeting.filter,
            mode,
            guidance: if self.manual_scanner_target() {
                "Manual target"
            } else if self.scanner_orientation_only() {
                "Orientation only"
            } else {
                guidance
            },
            pose,
            model,
            status,
            fields,
        })
    }

    fn ship_target_display(
        &self,
        actor: NpcSnapshot,
        tier: TargetingTier,
    ) -> Option<TargetDisplay> {
        let identified = tier >= TargetingTier::Identification;
        let model = identified.then_some(match actor.hull_id {
            "SH025" => "Peregrine Mk V",
            "SH001" => "Mule",
            _ => actor.id.model_name().unwrap_or("Unidentified craft"),
        });
        let status = if actor.electrical_disabled {
            Some("EMP disabled")
        } else if identified {
            Some(if actor.population == Population::Pirate {
                "Hostile"
            } else if actor.population == Population::Police {
                "Station police"
            } else {
                "Neutral"
            })
        } else {
            None
        };
        let local_system = self
            .navigation_catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.system(actor.id.system()).ok())
            .map(|system| system.name);
        let player = super::flight_pose(self.state.position, self.state.orientation)?;
        let tolerance = pixel_tolerance(self.targeting.size[1]);
        let guidance = if target_bearing(player, actor.pose.position)
            .into_iter()
            .all(|angle| angle.abs() <= tolerance)
        {
            "Tracking"
        } else {
            "Facing target"
        };
        Some((
            TargetMode::Tracking,
            guidance,
            actor.pose,
            model,
            status,
            ship_fields(actor, tier, local_system),
        ))
    }

    fn station_target_display(
        &self,
        pose: crate::docking::StationPose,
        tier: TargetingTier,
    ) -> Option<TargetDisplay> {
        let detailed = tier >= TargetingTier::Identification;
        let player = super::flight_pose(self.state.position, self.state.orientation)?;
        let delta = offset(pose.pose.position, player.position);
        let status = self
            .auto_docking_status()
            .unwrap_or(if self.station_docking_assistance() {
                "Aligning for docking"
            } else {
                "Station bearing"
            });
        let fields = if detailed {
            vec![
                (
                    "Entrance",
                    if status == "Ready" {
                        "Ready"
                    } else {
                        "Aligning"
                    }
                    .into(),
                ),
                (
                    "Rotation",
                    format!("{:.1} deg/s", pose.rotation_rate.to_degrees()),
                ),
                ("Range", format!("{:.0} units", delta.dot(delta).sqrt())),
            ]
        } else {
            Vec::new()
        };
        Some((
            TargetMode::Station,
            status,
            pose.model_pose().ok()?,
            detailed.then_some("Space station"),
            detailed.then_some(status),
            fields,
        ))
    }

    fn work_target_display(&self, work: WorkTarget, tier: TargetingTier) -> TargetDisplay {
        let (model, guidance) = match work.role {
            WorkTargetRole::RockHold => ("Asteroid", "Rock guidance"),
            WorkTargetRole::OreTracking => ("Ore", "Ore tracking"),
            WorkTargetRole::IsolationContact => ("Renas feeder", "Programmer contact"),
            WorkTargetRole::DepotRecovery => ("PELL", "Depot recovery"),
            WorkTargetRole::WreckTracking => ("Wreck", "Wreck tracking"),
        };
        let mut pose = RigidPose {
            position: work.position,
            orientation: crate::docking::Basis3::IDENTITY,
        };
        if let WorkTargetId::Wreck(id) = work.id
            && let Some(actor) = self
                .traffic_snapshot()
                .and_then(|traffic| traffic.actors.into_iter().find(|actor| actor.id == id))
        {
            pose = actor.pose;
        }
        let identified = tier >= TargetingTier::Identification;
        // The selected work record can follow a released fragment away from its rock.
        let kind = match work.id {
            WorkTargetId::Asteroid(_) => Some("rock"),
            WorkTargetId::Feeder(_) => Some("feeder"),
            WorkTargetId::Pell(_) | WorkTargetId::Ore(_) => Some("cargo"),
            WorkTargetId::Wreck(_) => None,
        };
        let fields = match (identified, kind) {
            (true, Some(kind)) => {
                vec![("Type", kind.into()), ("Custody", "abandoned".into())]
            }
            _ => Vec::new(),
        };
        (
            TargetMode::Work(work.role),
            guidance,
            pose,
            identified.then_some(model),
            None,
            fields,
        )
    }

    /// Explicit T command: copy an eligible selected ship into the existing in-game lock.
    /// Existing missile admission retains full authority; this never arms or discharges.
    pub fn request_selected_target_missile_lock(
        &mut self,
        tick: u64,
    ) -> Result<NpcId, super::MissileError> {
        if tick != self.state.tick {
            return Err(super::MissileError::StaleCommand);
        }
        let Some((_, Candidate::Ship(actor))) = self.current_target() else {
            return Err(super::MissileError::NoLiveLock);
        };
        self.request_npc_missile_lock(Some(actor.id), tick)?;
        Ok(actor.id)
    }
}

fn ship_fields(
    actor: NpcSnapshot,
    tier: TargetingTier,
    local_system: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    if tier >= TargetingTier::Identification {
        fields.push((
            "Legal status",
            if actor.wanted == 0 {
                "Clean".into()
            } else {
                format!("Wanted ({})", actor.wanted)
            },
        ));
    }
    if tier >= TargetingTier::Pirate {
        let cargo = actor.cargo.and_then(|(id, quantity)| {
            id.definition()
                .ok()
                .map(|item| format!("{} {} {}", item.name, quantity, item.unit.symbol()))
        });
        let cargo = cargo.unwrap_or_else(|| {
            if actor.population == Population::Pirate {
                "Empty".into()
            } else {
                "Unknown".into()
            }
        });
        let route = if actor.population == Population::Trader {
            local_system.map(|name| format!("{name} (local/inferred)"))
        } else {
            None
        };
        fields.extend([
            ("Cargo", cargo),
            ("Origin", route.clone().unwrap_or_else(|| "Unknown".into())),
            ("Destination", route.unwrap_or_else(|| "Unknown".into())),
        ]);
    }
    if tier >= TargetingTier::Military {
        fields.extend([
            (
                "Front shield",
                format!("{:.2}", f64::from(actor.front_shield_hundredths) / 100.0),
            ),
            (
                "Rear shield",
                format!("{:.2}", f64::from(actor.rear_shield_hundredths) / 100.0),
            ),
            (
                "Laser heat",
                format!("{:.1}", f64::from(actor.heat_fifths) / 5.0),
            ),
            ("Fuel", "Unknown".into()),
            ("Missiles", "Unknown".into()),
            ("ECM equipped", "Unknown".into()),
            ("ECM active", "Unknown".into()),
        ]);
    }
    fields
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::flight::{
        missiles::tests::{fly_axis, stop},
        practice::tests::{consent, launch},
    };
    use crate::{MissileError, ModuleAction, ModuleKind, XyzzyAction};

    fn viewport(front: Vec<NpcId>) -> TargetingViewport {
        TargetingViewport {
            size: [1280, 720],
            front,
        }
    }

    fn module(world: &mut World, action: ModuleAction) {
        let tick = world.snapshot().tick;
        let review = world.review_module(action, tick).unwrap();
        world.prepare_module(review, tick).unwrap().commit();
    }

    fn fitted(tier: TargetingTier) -> World {
        fitted_seed(tier, 12005)
    }
    fn fitted_seed(tier: TargetingTier, seed: u64) -> World {
        let mut world = World::new_commander(seed).unwrap();
        let review = world.review_xyzzy(XyzzyAction::Enter, 0).unwrap();
        world.prepare_xyzzy(review, 0).unwrap().commit();
        if tier != TargetingTier::Military {
            let military = world
                .modular_equipment_snapshot()
                .unwrap()
                .items
                .into_iter()
                .find(|item| item.kind == ModuleKind::Targeting(TargetingTier::Military))
                .unwrap()
                .id;
            module(&mut world, ModuleAction::Store { item: military });
            for grade in TargetingTier::ALL
                .into_iter()
                .take_while(|grade| *grade <= tier)
            {
                module(
                    &mut world,
                    ModuleAction::Purchase {
                        kind: ModuleKind::Targeting(grade),
                    },
                );
            }
        }
        assert_eq!(world.targeting_tier(), Some(tier));
        world
    }

    fn actual_ship(world: &mut World) -> NpcSnapshot {
        launch(world);
        stop(world);
        fly_axis(world, 0, -600.0, 10.0);
        for _ in 0..1000 {
            if let Some(actor) = world
                .traffic_snapshot()
                .unwrap()
                .actors
                .into_iter()
                .find(|a| a.population == Population::Trader && is_live(a))
            {
                return actor;
            }
            world.step(FlightInput::default()).unwrap();
        }
        panic!("real local trader did not appear");
    }

    #[test]
    fn fleet_identification_replays_catalogue_traffic_without_the_mule() {
        let mut world = fitted_seed(TargetingTier::Identification, 12004);
        let actor = actual_ship(&mut world);
        assert_ne!(actor.hull_id, "SH025");
        assert!(actor.traffic_triangles().is_some());
        assert!(
            world
                .cycle_targeting(world.snapshot().tick, viewport(vec![actor.id]))
                .unwrap()
        );
        for _ in 0..900 {
            if let Some(record) = world
                .prepare_visible_ship(actor.id, world.snapshot().tick)
                .unwrap()
            {
                let bytes = record.publish_with(|b| Ok::<_, ()>(b.to_vec())).unwrap();
                let resumed = World::from_save_bytes(&bytes).unwrap();
                assert_eq!(resumed.identified_ship_count(), 1);
                assert_eq!(resumed.credits_tenths(), world.credits_tenths());
                return;
            }
            world.step(FlightInput::default()).unwrap();
        }
        panic!("Unable to observe {}", actor.hull_id);
    }

    #[test]
    fn fleet_identification_requires_live_selected_ship_and_durable_publication() {
        let mut world = fitted(TargetingTier::Identification);
        let actor = actual_ship(&mut world);
        let tick = world.snapshot().tick;
        assert!(
            world
                .prepare_visible_ship(actor.id, tick)
                .unwrap()
                .is_none()
        );
        assert!(
            world
                .cycle_targeting(tick, viewport(vec![actor.id]))
                .unwrap()
        );
        assert_eq!(world.unidentified_selected_ship().unwrap().id, actor.id);
        for view in [FlightView::Rear, FlightView::Left, FlightView::Right] {
            world.request_flight_view(view, tick).unwrap();
            assert_eq!(
                world.targeting_snapshot().unwrap().identity,
                TargetIdentity::Ship(actor.id)
            );
            assert!(world.unidentified_selected_ship().is_none());
            assert!(
                world
                    .prepare_visible_ship(actor.id, tick)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(world.identified_ship_count(), 0);
        }
        world.request_flight_view(FlightView::Front, tick).unwrap();
        // The selected trader can initially be outside the camera. Fly the real
        // fitted tracker until a hull triangle enters the current front viewport.
        let mut acquired = false;
        for _ in 0..900 {
            if world
                .prepare_visible_ship(actor.id, world.snapshot().tick)
                .unwrap()
                .is_some()
            {
                acquired = true;
                break;
            }
            world.step(FlightInput::default()).unwrap();
        }
        assert!(acquired, "trader never entered the front viewport");
        let tick = world.snapshot().tick;

        assert!(
            world
                .prepare_visible_ship(actor.id, tick + 1)
                .unwrap()
                .is_none()
        );
        let opening = world.save_bytes().unwrap();
        let pending = world.prepare_visible_ship(actor.id, tick).unwrap().unwrap();
        assert_eq!(
            pending.publish_with(|_| Err::<(), _>("read-only store")),
            Err("read-only store")
        );
        assert_eq!(world.save_bytes().unwrap(), opening);
        let bytes = world
            .prepare_visible_ship(actor.id, tick)
            .unwrap()
            .unwrap()
            .publish_with(|data| Ok::<_, ()>(data.to_vec()))
            .unwrap();
        assert_eq!(world.identified_ship_count(), 1);
        assert!(world.unidentified_selected_ship().is_none());
        assert_eq!(world.save_bytes().unwrap(), bytes);
        let mut snapshot = world.snapshot();
        let mut pose = crate::save::Writer::new();
        crate::flight::practice::RecordedPose::from_snapshot(snapshot).encode(&mut pose);
        let [x, y, z, w] = snapshot.orientation;
        snapshot.orientation = [-z, w, x, -y];
        let mut reversed = crate::save::Writer::new();
        crate::flight::practice::RecordedPose::from_snapshot(snapshot).encode(&mut reversed);
        world.step(FlightInput::default()).unwrap();
        let history = world.save_bytes().unwrap();
        let tag = history.windows(8).rposition(|w| w == b"MFLD0001").unwrap();
        let at = tag
            + history[tag..]
                .windows(pose.bytes.len())
                .position(|w| w == pose.bytes)
                .unwrap();
        for bad_view in [false, true] {
            let mut damaged = history.clone();
            if bad_view {
                damaged[tag + 10] = 1;
            } else {
                damaged[at..at + pose.bytes.len()].copy_from_slice(&reversed.bytes);
            }
            let end = damaged.len() - 8;
            let hash = crate::save::checksum(&damaged[..end]);
            damaged[end..].copy_from_slice(&hash.to_le_bytes());
            assert!(World::from_save_bytes(&damaged).is_err());
        }
        let cold = World::from_save_bytes(&bytes).unwrap();
        assert_eq!(cold.identified_ship_count(), 1);
        assert!(cold.targeting_snapshot().is_none());
        let mut basic = fitted(TargetingTier::Basic);
        let actor = actual_ship(&mut basic);
        let tick = basic.snapshot().tick;
        assert!(
            basic
                .cycle_targeting(tick, viewport(vec![actor.id]))
                .unwrap()
        );
        assert!(
            basic
                .prepare_visible_ship(actor.id, tick)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn basic_uses_measured_front_only_and_keeps_the_live_identity_after_view_change() {
        let mut world = fitted(TargetingTier::Basic);
        let actor = actual_ship(&mut world);
        let tick = world.snapshot().tick;
        world.request_flight_view(FlightView::Rear, tick).unwrap();
        assert!(!world.cycle_targeting(tick, viewport(vec![])).unwrap());
        assert!(
            world
                .cycle_targeting(tick, viewport(vec![actor.id]))
                .unwrap()
        );
        assert_eq!(world.flight_view(), FlightView::Front);
        let target = world.targeting_snapshot().unwrap();
        assert_eq!(target.identity, TargetIdentity::Ship(actor.id));
        assert!(target.model.is_none() && target.fields.is_empty());
        world.request_flight_view(FlightView::Left, tick).unwrap();
        assert_eq!(
            world.targeting_snapshot().unwrap().identity,
            target.identity
        );
        let manual = FlightInput {
            yaw: 0.5,
            ..FlightInput::default()
        };
        assert_eq!(world.targeting_flight_input(manual), manual);
        assert!(world.targeting_snapshot().is_none());
    }

    #[test]
    fn advanced_cycles_offscreen_without_station_and_military_discloses_only_actual_data() {
        let mut world = fitted(TargetingTier::Advanced);
        let actor = actual_ship(&mut world);
        let tick = world.snapshot().tick;
        assert!(world.cycle_targeting(tick, viewport(vec![])).unwrap());
        assert_eq!(
            world.targeting_snapshot().unwrap().identity,
            TargetIdentity::Ship(actor.id)
        );
        assert!(!world.targeting_station_selected());
        assert!(ship_fields(actor, TargetingTier::Docking, Some("Avenor")).is_empty());
        assert_eq!(
            ship_fields(actor, TargetingTier::Identification, Some("Avenor")).len(),
            1
        );
        let pirate = ship_fields(actor, TargetingTier::Pirate, Some("Avenor"));
        assert_eq!(pirate.len(), 4);
        assert!(
            pirate
                .iter()
                .any(|(key, value)| *key == "Origin" && value == "Avenor (local/inferred)")
        );
        let military = ship_fields(actor, TargetingTier::Military, Some("Avenor"));
        assert!(military.iter().any(|(key, value)| *key == "Front shield"
            && *value == format!("{:.2}", f64::from(actor.front_shield_hundredths) / 100.0)));
        assert!(
            military
                .iter()
                .any(|(key, value)| *key == "Fuel" && value == "Unknown")
        );
    }

    #[test]
    fn explicit_selected_missile_lock_respects_admission_and_never_arms_or_discharges() {
        let mut world = fitted(TargetingTier::Military);
        let actor = actual_ship(&mut world);
        let tick = world.snapshot().tick;
        let before = world.missile_snapshot().unwrap();
        assert_eq!(
            world.request_selected_target_missile_lock(tick),
            Err(MissileError::NoLiveLock)
        );
        assert!(
            world
                .cycle_targeting(tick, viewport(vec![actor.id]))
                .unwrap()
        );
        assert_eq!(world.missile_snapshot().unwrap(), before);
        assert_eq!(
            world.request_selected_target_missile_lock(tick),
            Ok(actor.id)
        );
        let mut expected = before;
        expected.npc_lock = Some(actor.id);
        assert_eq!(world.missile_snapshot().unwrap(), expected);

        // Compose an actual active practice fixture at the command boundary to verify that
        // this wrapper propagates the existing protected-service veto for a live actor.
        let mut protected = World::new_commander(12005).unwrap();
        consent(&mut protected);
        launch(&mut protected);
        world.practice = protected.practice;
        assert_eq!(
            world.request_selected_target_missile_lock(tick),
            Err(MissileError::ProtectedTraffic)
        );
        assert_eq!(world.missile_snapshot().unwrap(), expected);
        world.practice = None;

        // With the actual ship visited, station follows all ship groups.
        for _ in 0..5 {
            if world.targeting_station_selected() {
                break;
            }
            assert!(
                world
                    .cycle_targeting(tick, viewport(vec![actor.id]))
                    .unwrap()
            );
        }
        assert!(world.targeting_station_selected());
        assert_eq!(
            world.request_selected_target_missile_lock(tick),
            Err(MissileError::NoLiveLock)
        );
        assert_eq!(world.missile_snapshot().unwrap(), expected);
        world.cancel_targeting();
        assert!(world.targeting_snapshot().is_none());
        assert!(!world.auto_docking_active());
    }

    #[test]
    fn no_identity_fast_path_and_transient_selection_is_not_restored() {
        let mut empty = World::new();
        let input = FlightInput {
            throttle: 0.5,
            ..FlightInput::default()
        };
        assert_eq!(empty.targeting_flight_input(input), input);
        assert!(empty.targeting_snapshot().is_none());
        let mut world = fitted(TargetingTier::Docking);
        launch(&mut world);
        let tick = world.snapshot().tick;
        assert!(world.cycle_targeting(tick, viewport(vec![])).unwrap());
        assert!(world.targeting_station_selected());
        let restored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert!(restored.targeting_snapshot().is_none());
        world.step(FlightInput::default()).unwrap();
        assert!(world.auto_docking_active());
        world.cancel_targeting();
        assert!(!world.auto_docking_active());
    }

    #[test]
    fn orientation_only_keeps_the_rock_centred_and_the_pilot_in_charge_of_work() {
        let mut world = fitted(TargetingTier::Advanced);
        launch(&mut world);
        assert!(world.toggle_orientation_only().unwrap());
        assert!(
            world
                .cycle_mining_contact(world.snapshot().tick, [1280, 720])
                .unwrap()
        );
        let rock = world.selected_work_target().unwrap();
        let work_count = world.mining.work_count();
        let fit = world.modular_equipment_snapshot().unwrap();
        let speed = world.snapshot().speed;
        let angle_to_rock = |world: &World| {
            let state = world.snapshot();
            let pose = super::super::flight_pose(state.position, state.orientation).unwrap();
            let direction = pose
                .orientation
                .inverse_coordinates(offset(rock.position, pose.position));
            direction
                .x
                .hypot(direction.y)
                .atan2(direction.z)
                .to_degrees()
        };
        let initial_angle = angle_to_rock(&world);
        assert!(
            initial_angle > 1.0,
            "rock must start off-axis: {initial_angle}°"
        );
        for _ in 0..12 {
            world.step(FlightInput::default()).unwrap();
            assert_eq!(
                world.targeting_snapshot().unwrap().guidance,
                "Orientation only"
            );
            assert_eq!(world.selected_work_target().unwrap().id, rock.id);
            assert!(world.pilot_operates_selected_tool());
            assert_eq!(world.automatic_work_status(), None);
        }
        let final_angle = angle_to_rock(&world);
        assert!(
            final_angle < initial_angle,
            "angle to rock: {initial_angle}° -> {final_angle}°"
        );
        assert_eq!(world.snapshot().speed, speed);
        assert_eq!(world.mining.work_count(), work_count);
        assert_eq!(world.modular_equipment_snapshot().unwrap().items, fit.items);
        let throttle = FlightInput {
            throttle: 0.5,
            ..FlightInput::default()
        };
        assert_eq!(
            world.targeting_flight_input(throttle).throttle,
            throttle.throttle
        );
        assert!(!world.manual_scanner_target());
        let manual = FlightInput {
            roll: 0.5,
            ..FlightInput::default()
        };
        assert_eq!(world.targeting_flight_input(manual), manual);
        assert!(world.manual_scanner_target());
        assert!(world.toggle_scanner_assistance().unwrap());
        assert_eq!(
            world.targeting_snapshot().unwrap().guidance,
            "Orientation only"
        );
        assert!(!world.toggle_orientation_only().unwrap());
        world.step(FlightInput::default()).unwrap();
        assert!(world.automatic_work_status().is_some());
        assert_eq!(world.selected_work_target().unwrap().id, rock.id);
    }

    #[test]
    fn orientation_only_interrupts_and_resumes_station_docking_on_the_same_mark() {
        let mut world = fitted(TargetingTier::Docking);
        launch(&mut world);
        let tick = world.snapshot().tick;
        for _ in 0..world.scanner_targets().len() {
            assert!(world.cycle_scanner_target(tick, [1280, 720]).unwrap());
            if world.targeting_station_selected() {
                break;
            }
        }
        assert!(world.targeting_station_selected());
        world.step(FlightInput::default()).unwrap();
        assert!(world.auto_docking_active());
        let mark = world.targeting_snapshot().unwrap().identity;
        assert!(world.toggle_orientation_only().unwrap());
        for _ in 0..5 {
            world.step(FlightInput::default()).unwrap();
            assert!(!world.auto_docking_active());
            assert_eq!(world.targeting_snapshot().unwrap().identity, mark);
        }
        assert!(!world.toggle_orientation_only().unwrap());
        world.step(FlightInput::default()).unwrap();
        assert!(world.auto_docking_active());
    }

    #[test]
    fn paid_identification_work_readout_follows_the_fitted_item_across_continue() {
        fn rock_fields(world: &mut World) -> Vec<(&'static str, String)> {
            let tick = world.snapshot().tick;
            let rock = world.mining_belt_snapshot().unwrap().bodies[0].id;
            for _ in 0..world.scanner_targets().len() {
                assert!(world.cycle_scanner_target(tick, [1280, 720]).unwrap());
                let target = world.targeting_snapshot().unwrap();
                if target.identity == TargetIdentity::Work(WorkTargetId::Asteroid(rock)) {
                    return target.fields;
                }
            }
            panic!("expected a live scanner rock at Avenor");
        }

        let mut world = fitted(TargetingTier::Identification);
        let item = world
            .modular_equipment_snapshot()
            .unwrap()
            .items
            .into_iter()
            .find(|item| item.kind == ModuleKind::Targeting(TargetingTier::Identification))
            .unwrap();
        assert!(matches!(
            item.provenance,
            crate::ModuleProvenance::Paid {
                paid_tenths: 60_000,
                ..
            }
        ));
        let balance = world.credits_tenths();
        module(&mut world, ModuleAction::Store { item: item.id });
        let mut stored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        launch(&mut stored);
        assert!(rock_fields(&mut stored).is_empty());

        module(
            &mut world,
            ModuleAction::Install {
                item: item.id,
                replacing: None,
            },
        );
        let mut restored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert!(
            restored
                .modular_equipment_snapshot()
                .unwrap()
                .items
                .contains(&item)
        );
        assert_eq!(restored.credits_tenths(), balance);
        launch(&mut restored);
        assert_eq!(
            rock_fields(&mut restored),
            vec![("Type", "rock".into()), ("Custody", "abandoned".into())]
        );
        let rock = restored.mining_belt_snapshot().unwrap().bodies[0].id;
        for _ in 0..12000 {
            restored.step(FlightInput::default()).unwrap();
            if let Some(ore) = restored.mining_collection_target(rock) {
                let readout = restored.targeting_snapshot().unwrap();
                assert_eq!(
                    readout.identity,
                    TargetIdentity::Work(WorkTargetId::Asteroid(rock))
                );
                assert_eq!(readout.tracked_fragment, Some(ore.id));
                assert_eq!(
                    readout.fields,
                    vec![("Type", "cargo".into()), ("Custody", "abandoned".into())]
                );
                return;
            }
        }
        panic!(
            "no released ore from the selected rock: {:?}",
            restored.automatic_work_status()
        );
    }

    #[test]
    fn selected_asteroid_starts_approach_and_manual_brake_releases_it() {
        let mut world = fitted(TargetingTier::Military);
        launch(&mut world);
        world.cycle_target_filter().unwrap();
        let tick = world.snapshot().tick;
        assert!(world.cycle_targeting(tick, viewport(vec![])).unwrap());
        let rock = world.selected_work_target().unwrap();
        // Start on a clear exterior ray so this tests guidance, not station clearance.
        world.state.position = [
            rock.position.x as f32,
            rock.position.y as f32,
            rock.position.z as f32 - 300.0,
        ];
        world.state.orientation = [0.0, 0.0, 0.0, 1.0];
        world.state.speed = 0.0;
        world.step(FlightInput::default()).unwrap();
        assert_eq!(
            world.automatic_work_status(),
            Some("Approaching work target")
        );
        assert!(world.state.speed > 0.0);
        world
            .step(FlightInput {
                brake: true,
                ..FlightInput::default()
            })
            .unwrap();
        assert!(world.automatic_work_status().is_none());
        assert!(world.selected_work_target().is_none());
    }

    #[test]
    fn selected_feeders_match_live_scanner_contacts_and_cannot_authorise_salvage() {
        let mut world = World::from_save_bytes(include_bytes!(
            "../../../../integration/g11-external-isolation/renas-primary-approach.meridian"
        ))
        .unwrap();
        let mut roles = Vec::new();
        for (id, position) in world.scanner_targets() {
            let tick = world.snapshot().tick;
            assert!(world.cycle_scanner_target(tick, [1280, 720]).unwrap());
            if let TargetIdentity::Work(WorkTargetId::Feeder(feeder)) = id {
                let selected = world.selected_work_target().unwrap();
                assert_eq!(selected.id, WorkTargetId::Feeder(feeder));
                assert_eq!(selected.position, position);
                assert_eq!(selected.role, WorkTargetRole::IsolationContact);
                assert_eq!(world.selected_disabled_salvage_target(), None);
                roles.push(feeder.role);
            }
        }
        assert_eq!(roles.len(), 2);
        assert!(roles.contains(&crate::Feeder::Primary));
        assert!(roles.contains(&crate::Feeder::Reserve));
    }

    #[test]
    fn scanner_wrap_advances_from_nearest_mining_selection_with_other_contacts() {
        let mut world = fitted(TargetingTier::Military);
        launch(&mut world);
        let rock = world.work_targets()[0];
        world.state.position = [
            rock.position.x as f32,
            rock.position.y as f32,
            rock.position.z as f32 - 300.0,
        ];
        let tick = world.snapshot().tick;
        let size = [1280, 720];
        assert!(world.cycle_mining_contact(tick, size).unwrap());
        let contacts = world.scanner_targets();
        assert!(contacts.len() > 1);
        let nearest = contacts[0].0;
        assert_eq!(world.targeting.selected, Some(nearest));
        assert!(
            contacts
                .iter()
                .any(|(id, _)| !matches!(id, TargetIdentity::Work(_)))
        );
        // Model a mixed scan whose history was exhausted before the selection changed.
        world.targeting.visited = contacts.iter().map(|(id, _)| *id).collect();
        assert!(world.cycle_scanner_target(tick, size).unwrap());
        assert_eq!(world.targeting.selected, Some(contacts[1].0));
        let mut new_pass = vec![contacts[1].0];
        let closer = contacts[1].1;
        world.state.position = [closer.x as f32, closer.y as f32, closer.z as f32];
        assert_eq!(world.scanner_targets()[0].0, contacts[1].0);
        for _ in 1..contacts.len() {
            assert!(world.cycle_scanner_target(tick, size).unwrap());
            let selected = world.targeting.selected.unwrap();
            assert!(!new_pass.contains(&selected));
            new_pass.push(selected);
        }
        assert!(new_pass.contains(&nearest));
    }

    #[test]
    fn mining_wrap_preserves_unseen_contacts_in_the_tab_scan() {
        let mut world = fitted(TargetingTier::Military);
        launch(&mut world);
        let rock = world.work_targets()[0];
        world.state.position = [
            rock.position.x as f32,
            rock.position.y as f32,
            rock.position.z as f32 - 300.0,
        ];
        let tick = world.snapshot().tick;
        let size = [1280, 720];
        let contacts = world.scanner_targets();
        let is_mining = |id: TargetIdentity| {
            matches!(
                id,
                TargetIdentity::Work(WorkTargetId::Asteroid(_) | WorkTargetId::Ore(_))
            )
        };
        let rocks: Vec<_> = contacts
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| is_mining(*id))
            .collect();
        assert!(rocks.len() > 1);
        assert_eq!(contacts[0].0, rocks[0]);
        let (next_non_mining, _) = contacts.iter().find(|(id, _)| !is_mining(*id)).unwrap();

        assert!(world.cycle_scanner_target(tick, size).unwrap());
        assert_eq!(world.targeting.selected, Some(rocks[0]));
        for id in rocks.iter().skip(1).chain(rocks.first()) {
            assert!(world.cycle_mining_contact(tick, size).unwrap());
            assert_eq!(world.targeting.selected, Some(*id));
        }
        assert!(world.cycle_scanner_target(tick, size).unwrap());
        assert_eq!(world.targeting.selected, Some(*next_non_mining));
    }

    #[test]
    fn work_filter_cycles_real_rock_ids_and_preserves_stable_remaining_order() {
        let mut world = fitted(TargetingTier::Military);
        launch(&mut world);
        let tick = world.snapshot().tick;
        assert_eq!(world.target_filter(), TargetFilter::Ships);
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Mining);
        let rocks = world.work_targets();
        let last = rocks.last().unwrap().id;
        assert!(matches!(last, WorkTargetId::Asteroid(_)));
        let prior = world.save_bytes().unwrap();
        assert!(
            world
                .cycle_targeting_with_work(tick, viewport(vec![]), &[last])
                .unwrap()
        );
        assert_eq!(world.selected_work_target().unwrap().id, last);
        assert_eq!(
            world.targeting_snapshot().unwrap().mode,
            TargetMode::Work(WorkTargetRole::RockHold)
        );
        assert_eq!(
            world.request_selected_target_missile_lock(tick),
            Err(MissileError::NoLiveLock)
        );
        assert_eq!(world.save_bytes().unwrap(), prior);
        let mut visited = vec![last];
        for _ in 1..rocks.len() {
            assert!(
                world
                    .cycle_targeting_with_work(tick, viewport(vec![]), &[])
                    .unwrap()
            );
            let selected = world.selected_work_target().unwrap().id;
            assert!(!visited.contains(&selected));
            visited.push(selected);
        }
        assert_eq!(visited.len(), rocks.len());
        let manual = FlightInput {
            throttle: 0.5,
            ..FlightInput::default()
        };
        assert_eq!(world.targeting_flight_input(manual), manual);
        assert!(world.selected_work_target().is_none());
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Salvage);
        assert!(!world.cycle_targeting(tick, viewport(vec![])).unwrap());
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::All);
        assert!(
            world
                .cycle_targeting_with_work(tick, viewport(vec![]), &[last])
                .unwrap()
        );
        assert_eq!(world.selected_work_target().unwrap().id, last);
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Ships);
        assert!(world.selected_work_target().is_none());
    }

    #[test]
    fn work_filters_refuse_unfitted_specialties_and_cold_restore_resets_filter() {
        let mut world = fitted(TargetingTier::Military);
        let work = world.modular_equipment_snapshot().unwrap().items;
        for kind in [ModuleKind::MiningTargeting, ModuleKind::SalvageTargeting] {
            let item = work.iter().find(|item| item.kind == kind).unwrap().id;
            module(&mut world, ModuleAction::Store { item });
        }
        launch(&mut world);
        let tick = world.snapshot().tick;
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Mining);
        assert!(!world.cycle_targeting(tick, viewport(vec![])).unwrap());
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Salvage);
        assert!(!world.cycle_targeting(tick, viewport(vec![])).unwrap());
        let restored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(restored.target_filter(), TargetFilter::Ships);
    }

    #[test]
    fn accepted_rock_obstruction_releases_guidance_and_returns_the_tool_without_retry() {
        let mut world = fitted(TargetingTier::Military);
        launch(&mut world);
        let belt = world.mining_belt_snapshot().unwrap();
        let blocker = belt.bodies[0];
        let destination = belt.bodies[6];
        assert_eq!(blocker.position.x, destination.position.x);
        assert_eq!(blocker.position.y, destination.position.y);
        assert!(blocker.position.z < destination.position.z);

        // Start the isolated ordinary-flight fixture on the clear exterior ray to the
        // selected rock. A different intact, real belt body obstructs that approach.
        world.state.position = [
            blocker.position.x as f32,
            blocker.position.y as f32,
            blocker.position.z as f32 - 250.0,
        ];
        world.state.orientation = [0.0, 0.0, 0.0, 1.0];
        world.state.speed = 0.0;
        let opening = world.snapshot();
        let pose = super::super::flight_pose(opening.position, opening.orientation).unwrap();
        assert!(world.mining_motion_clear(pose, pose, 0.0));
        assert_eq!(world.cycle_target_filter().unwrap(), TargetFilter::Mining);
        let target = WorkTargetId::Asteroid(destination.id);
        assert!(
            world
                .cycle_targeting_with_work(opening.tick, viewport(vec![]), &[target])
                .unwrap()
        );
        assert_eq!(world.selected_work_target().unwrap().id, target);

        let equipment = world.modular_equipment_snapshot().unwrap();
        let account_revision = world.commander_account.as_ref().unwrap().revision();
        let credits = world.credits_tenths();
        let ammunition = world.ammunition_snapshot();
        let work_count = world.mining.work_count();
        let mut stopped = None;
        for _ in 0..300 {
            let previous = world.snapshot();
            world.step(FlightInput::default()).unwrap();
            let current = world.snapshot();
            if let Some(refusal) = current.motion_refusal {
                assert_eq!(refusal, crate::MotionRefusal::AsteroidContact);
                assert_eq!(current.position, previous.position);
                assert_eq!(current.orientation, previous.orientation);
                assert_eq!(current.speed, 0.0);
                stopped = Some(current);
                break;
            }
            assert_eq!(world.selected_work_target().unwrap().id, target);
        }
        let stopped = stopped
            .unwrap_or_else(|| panic!("ordinary automatic approach did not meet the blocker"));
        assert!(stopped.position[2] > opening.position[2]);
        assert!(world.selected_work_target().is_none());
        assert!(world.targeting_snapshot().is_none());
        assert_eq!(world.target_filter(), TargetFilter::Mining);
        assert!(!world.auto_docking_active());

        for offset in 1..=8 {
            world.step(FlightInput::default()).unwrap();
            let idle = world.snapshot();
            assert_eq!(idle.tick, stopped.tick + offset);
            assert_eq!(idle.motion_refusal, None);
            assert_eq!(idle.position, stopped.position);
            assert_eq!(idle.orientation, stopped.orientation);
            assert_eq!(idle.speed, 0.0);
            assert!(world.selected_work_target().is_none());
        }
        assert_eq!(
            world.commander_account.as_ref().unwrap().revision(),
            account_revision + 2
        );
        let restored = world.modular_equipment_snapshot().unwrap();
        assert_eq!(restored.fit_revision, equipment.fit_revision + 2);
        assert_eq!(restored.items, equipment.items);
        assert_eq!(world.credits_tenths(), credits);
        assert_eq!(world.ammunition_snapshot(), ammunition);
        assert_eq!(world.mining.work_count(), work_count);
        let after = world.mining_belt_snapshot().unwrap();
        assert_eq!(after.bodies, belt.bodies);
        assert_eq!(after.pending_ore, belt.pending_ore);
    }
}
