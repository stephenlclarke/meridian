//! The two named survivors, their two original cabins and their serial Cedamar care receipts.
use super::{
    Event, Ledger, ModuleAction, ModuleError, ModuleSlot, PassageStatus, PassengerIdentity, World,
    cabins,
};
use crate::navigation::{DockContext, DockOrigin, SystemId};

mod damage;
pub const REWARD: u32 = 10_200;
pub const CLUE: &str = "l337.unwritten-route/clue/custody-rescue-family-trace";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RescueAction {
    Accept,
    ReceiveCapsule,
    RequestReplies,
    BoardBoth,
    ReceiveAll,
    ReturnSafely,
}
pub(super) fn station_allows_action(action: RescueAction, dock: DockContext) -> bool {
    let expected = if action == RescueAction::ReceiveAll {
        SystemId::CELALEN
    } else {
        SystemId::CEDAMAR
    };
    dock.system() == expected && dock.origin() == DockOrigin::PhysicalEntry
}

impl RescueAction {
    pub const ALL: [Self; 6] = [
        Self::Accept,
        Self::ReceiveCapsule,
        Self::RequestReplies,
        Self::BoardBoth,
        Self::ReceiveAll,
        Self::ReturnSafely,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RescueReply {
    pub person: PassengerIdentity,
    pub cabin: u64,
    pub destination: SystemId,
    pub status: PassageStatus,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Offer {
    dock: DockContext,
    epoch: u64,
    fit_revision: u64,
    replies: [RescueReply; 2],
}
#[derive(Clone, Debug, Default)]
pub(super) struct Rescue {
    pub(super) issue: Option<Event>,
    cabins: Option<[u64; 2]>,
    care: [Option<Event>; 2],
    offer: Option<Offer>,
    pub(super) boarded: Option<Event>,
    pub(super) terminal: Option<Event>,
    pub(super) events: u64,
    offer_count: u8,
    reply_count: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RescueSnapshot {
    pub people: [PassengerIdentity; 2],
    pub cabins: [u64; 2],
    pub in_care: [bool; 2],
    pub replies: Option<[RescueReply; 2]>,
    pub aboard: bool,
    pub paid: bool,
    pub clue: Option<&'static str>,
    pub captured: [bool; 3],
    pub destroyed: [bool; 3],
    pub reply_is_current: bool,
    pub lost: bool,
    pub loss: Option<super::PassengerLossReceipt<2>>,
    pub closed: bool,
}
fn people(owner: u64) -> [PassengerIdentity; 2] {
    super::passenger_loss::CUSTODY_RESCUE
        .1
        .map(|(person, name)| PassengerIdentity {
            owner,
            batch: super::passenger_loss::CUSTODY_RESCUE.0,
            person,
            name,
        })
}
impl Rescue {
    pub(super) fn active(&self) -> bool {
        self.issue.is_some() && self.terminal.is_none()
    }
    pub(super) fn reserved(&self, item: u64) -> bool {
        self.active() && self.cabins.is_some_and(|ids| ids.contains(&item))
    }
    pub(super) fn occupant(&self, item: u64) -> Option<PassengerIdentity> {
        let board = self.boarded?;
        if !self.active() {
            return None;
        }
        let index = self.cabins?.iter().position(|id| *id == item)?;
        Some(people(board.dock.owner().seed())[index])
    }
    pub(super) fn reward(&self) -> u32 {
        if self
            .terminal
            .is_some_and(|e| e.action == ModuleAction::Rescue(RescueAction::ReceiveAll))
        {
            REWARD
        } else {
            0
        }
    }
    fn snapshot(&self, world: &World, revision: u64) -> Option<RescueSnapshot> {
        let issue = self.issue?;
        let lost = self.active() && world.original_passenger_carrier_destroyed();
        let loss = self.boarded.filter(|_| lost).and_then(|board| {
            world.original_passenger_hull_loss(
                board.revision,
                board.dock,
                people(board.dock.owner().seed()),
                self.cabins?,
            )
        });
        Some(RescueSnapshot {
            people: people(issue.dock.owner().seed()),
            cabins: self.cabins?,
            in_care: self
                .care
                .map(|e| e.is_some() && self.boarded.is_none() && self.active()),
            captured: world
                .modular
                .rescue_flight
                .captures
                .map(|capture| capture.is_some()),
            destroyed: RescueBody::ALL.map(|b| !world.modular.rescue_flight.damage.alive(b)),
            lost,
            loss,
            reply_is_current: self.offer.is_some_and(|o| {
                Some(o.dock) == world.current_dock_context()
                    && o.fit_revision == revision
                    && world
                        .freight_session
                        .as_ref()
                        .is_some_and(|s| s.epoch() == o.epoch)
            }),
            clue: (self.reward() > 0).then_some(CLUE),
            replies: self.offer.map(|o| o.replies),
            aboard: self.boarded.is_some() && self.active() && !lost,
            paid: self.reward() > 0,
            closed: !self.active() || lost,
        })
    }
}
fn route_ready(reach: f64, fuel: u16) -> bool {
    use crate::navigation::{OriginalNavigation, stock_jump_fuel_cost};
    static ROUTE: std::sync::LazyLock<Option<(f64, u16)>> = std::sync::LazyLock::new(|| {
        let chart = OriginalNavigation::bundled().ok()?;
        let distance = chart
            .distance_ly(SystemId::CEDAMAR, SystemId::CELALEN)
            .ok()?;
        Some((distance, stock_jump_fuel_cost(distance).ok()?))
    });
    ROUTE.is_some_and(|(distance, cost)| reach >= distance && fuel >= cost)
}
impl Ledger {
    fn rescue_offer(&self, event: Event) -> Result<Offer, ModuleError> {
        let ids = self.rescue.cabins.ok_or(ModuleError::PassageConsent)?;
        let fuel = cabins::receipt_fuel(event.item).ok_or(ModuleError::PassageConsent)?;
        let eligible = route_ready(self.jump_reach_ly(), fuel)
            && self.drive().is_some()
            && ids.iter().all(|id| {
                self.items.iter().any(|i| {
                    i.id == *id && cabins::fitted_cabin(i).is_some_and(|g| g.supports_awake())
                })
            });
        let people = people(event.dock.owner().seed());
        Ok(Offer {
            dock: event.dock,
            epoch: cabins::receipt_epoch(event.item),
            fit_revision: self.revision,
            replies: std::array::from_fn(|i| RescueReply {
                person: people[i],
                cabin: ids[i],
                destination: SystemId::CELALEN,
                status: if eligible {
                    PassageStatus::Accepted
                } else {
                    PassageStatus::Refused
                },
            }),
        })
    }
    pub(super) fn apply_rescue(
        &mut self,
        event: Event,
        action: RescueAction,
    ) -> Result<(), ModuleError> {
        use RescueAction::*;
        if !station_allows_action(action, event.dock) {
            return Err(ModuleError::BerthRequired);
        }
        if self.rescue.terminal.is_some() {
            return Err(ModuleError::PassageClosed);
        }
        if action != Accept && !self.rescue.active() {
            return Err(ModuleError::PassageConsent);
        }
        match action {
            Accept => self.accept_rescue(event)?,
            ReceiveCapsule => {
                let index = usize::try_from(event.item)
                    .ok()
                    .filter(|i| *i < 2)
                    .ok_or(ModuleError::PassageConsent)?;
                if self.rescue.care[index].is_some() || self.rescue.boarded.is_some() {
                    return Err(ModuleError::PassageConsent);
                }
                self.rescue.care[index] = Some(event);
            }
            RequestReplies | BoardBoth => {
                if self.rescue.care.iter().any(Option::is_none) || self.rescue.boarded.is_some() {
                    return Err(ModuleError::PassageConsent);
                }
                let current = self.rescue_offer(event)?;
                if action == RequestReplies {
                    if self.rescue.offer_count >= 64 || self.rescue.reply_count > 252 {
                        return Err(ModuleError::Capacity);
                    }
                    if self.rescue.offer.is_some_and(|o| {
                        o.dock != current.dock
                            || o.epoch != current.epoch
                            || o.fit_revision != current.fit_revision
                    }) {
                        self.rescue.reply_count += 2;
                    }
                    self.rescue.offer_count += 1;
                    self.rescue.reply_count += 2;
                    self.rescue.offer = Some(current);
                } else {
                    if self.rescue.offer != Some(current)
                        || !current
                            .replies
                            .iter()
                            .all(|r| r.status == PassageStatus::Accepted)
                    {
                        return Err(ModuleError::PassageConsent);
                    }
                    self.rescue.boarded = Some(event);
                }
            }
            ReceiveAll | ReturnSafely => {
                if event.item != 0 || (action == ReceiveAll && self.rescue.boarded.is_none()) {
                    return Err(ModuleError::PassageConsent);
                }
                self.rescue.terminal = Some(event);
            }
        }
        self.rescue.events += 1;
        Ok(())
    }

    fn accept_rescue(&mut self, event: Event) -> Result<(), ModuleError> {
        if self.rescue.issue.is_some()
            || self.fitted(ModuleSlot::Targeting).is_none()
            || self.fitted(ModuleSlot::SalvageTargeting).is_none()
            || self.fitted(ModuleSlot::UtilityFuelScoops).is_none()
            || self.drive().is_none()
            || cabins::receipt_fuel(event.item)
                .is_none_or(|fuel| !route_ready(self.jump_reach_ly(), fuel))
        {
            return Err(ModuleError::PassageConsent);
        }
        let mut available = self
            .items
            .iter()
            .filter(|i| {
                cabins::fitted_cabin(i).is_some_and(|g| g.supports_awake())
                    && !self.passage.occupied(i.id)
                    && !self.outlook.occupied(i.id)
                    && !self.evacuation.occupied(i.id)
            })
            .map(|i| i.id)
            .collect::<Vec<_>>();
        available.sort_unstable();
        let [first, second, ..] = available.as_slice() else {
            return Err(ModuleError::Capacity);
        };
        let ids = [*first, *second];
        self.passage.expire_conflicting_offer(&ids);
        self.outlook.expire_conflicting_offer(&ids);
        self.evacuation.expire_conflicting_offer(&ids);
        self.rescue.issue = Some(event);
        self.rescue.cabins = Some(ids);
        Ok(())
    }
}
impl World {
    pub fn custody_rescue(&self) -> Option<RescueSnapshot> {
        if !self
            .modular
            .events
            .iter()
            .any(|e| e.action == ModuleAction::Rescue(RescueAction::Accept))
        {
            return None;
        }
        let ledger = self
            .modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?;
        ledger.rescue.snapshot(self, ledger.revision)
    }
}

use super::INVALID;
use crate::docking::{RigidPose, Vec3};
use crate::flight::custody_rescue::{RescueBody, inside_aperture};
use crate::save::{Reader, SaveError, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Capture {
    visit: u64,
    tick: u64,
    clock: u64,
    inventory: u64,
    position: [u32; 3],
    orientation: [u32; 4],
    speed: u32,
    angular: u64,
    fit: [u64; 3],
}
impl Capture {
    fn inside(self, body: RescueBody, station: RigidPose) -> bool {
        let Some(pilot) = crate::station::flight_pose(
            self.position.map(f32::from_bits),
            self.orientation.map(f32::from_bits),
        ) else {
            return false;
        };
        let target = body.station_pose(station).position;
        let offset = pilot.orientation.inverse_coordinates(Vec3::new(
            target.x - pilot.position.x,
            target.y - pilot.position.y,
            target.z - pilot.position.z,
        ));
        inside_aperture(
            offset,
            f64::from(f32::from_bits(self.speed))
                * f64::from(crate::flight::DISTANCE_PER_SPEED_UNIT),
            f64::from_bits(self.angular),
        )
    }
    fn write(self, w: &mut Writer) {
        for v in [self.visit, self.tick, self.clock, self.inventory] {
            w.u64(v);
        }
        for v in self
            .position
            .into_iter()
            .chain(self.orientation)
            .chain([self.speed])
        {
            w.u32(v);
        }
        w.u64(self.angular);
        for v in self.fit {
            w.u64(v);
        }
    }
    fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
            inventory: r.u64()?,
            position: r.array(Reader::u32)?,
            orientation: r.array(Reader::u32)?,
            speed: r.u32()?,
            angular: r.u64()?,
            fit: r.array(Reader::u64)?,
        })
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RescueFlight {
    captures: [Option<Capture>; 3],
    damage: damage::Damage,
}
impl RescueFlight {
    pub(super) fn write(&self, w: &mut Writer) {
        w.u8(2); // Distinct from a padded record starting with a boolean.
        for capture in self.captures {
            w.bool(capture.is_some());
            if let Some(c) = capture {
                c.write(w)
            }
        }
        self.damage.write(w);
    }
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let compact = r.starts(&[2]);
        if compact {
            r.u8()?;
        }
        let mut captures = [None; 3];
        for c in &mut captures {
            if r.bool()? {
                *c = Some(Capture::read(r)?);
            } else if !compact && r.fixed::<96>()? != [0; 96] {
                return Err(INVALID);
            }
        }
        Ok(Self {
            captures,
            damage: damage::Damage::read(r)?,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RescueActor {
    pub body: RescueBody,
    pub pose: RigidPose,
}
impl super::State {
    pub(super) fn rescue_active(&self) -> bool {
        self.events
            .iter()
            .rev()
            .find_map(|e| match e.action {
                ModuleAction::Rescue(RescueAction::ReceiveAll | RescueAction::ReturnSafely) => {
                    Some(false)
                }
                ModuleAction::Rescue(RescueAction::Accept) => Some(true),
                _ => None,
            })
            .unwrap_or(false)
    }
    fn rescue_fit_at(&self, owner: u64, revision: u64) -> Result<Option<[u64; 3]>, SaveError> {
        let mut ledger = self.born_ledger(owner)?;
        let mut counters = [0; 2];
        for event in self.events.iter().take_while(|e| e.revision <= revision) {
            ledger.replay(*event, &mut counters).map_err(|_| INVALID)?;
        }
        Ok((|| {
            Some([
                ledger.fitted(ModuleSlot::Targeting)?.id,
                ledger.fitted(ModuleSlot::SalvageTargeting)?.id,
                ledger.fitted(ModuleSlot::UtilityFuelScoops)?.id,
            ])
        })())
    }
    fn care_index(&self, tick: u64) -> Option<usize> {
        (0..2).find(|i| {
            self.rescue_flight.captures[*i].is_some_and(|c| c.tick < tick)
                && !self.events.iter().any(|e| {
                    e.action == ModuleAction::Rescue(RescueAction::ReceiveCapsule)
                        && e.item == *i as u64
                        && e.tick <= tick
                })
        })
    }
}
pub(super) fn receipt_data(w: &World, action: RescueAction) -> Result<u64, ModuleError> {
    use RescueAction::*;
    match action {
        Accept | RequestReplies | BoardBoth => {
            cabins::receipt_data(w, super::PassengerAction::RequestReplies)
        }
        ReceiveCapsule => w
            .modular
            .care_index(w.state.tick)
            .map(|i| i as u64)
            .ok_or(ModuleError::PassageConsent),
        ReceiveAll | ReturnSafely => Ok(0),
    }
}
impl Rescue {
    pub(super) fn validate_context(
        &self,
        w: &World,
        e: Event,
        action: RescueAction,
    ) -> Result<(), ModuleError> {
        use RescueAction::*;
        let bad = ModuleError::PassageConsent;
        if self.issue.is_some_and(|issue| {
            issue.dock.ship() != e.dock.ship()
                || w.xyzzy.medusa_at(issue.revision) != w.xyzzy.medusa_at(e.revision)
        }) {
            return Err(bad);
        }
        match action {
            Accept | RequestReplies | BoardBoth => {
                if cabins::receipt_epoch(e.item)
                    > w.freight_session
                        .as_ref()
                        .ok_or(ModuleError::NoCommander)?
                        .epoch()
                {
                    return Err(bad);
                }
            }
            ReceiveCapsule => {
                let idx = usize::try_from(e.item).map_err(|_| bad)?;
                let capture = w
                    .modular
                    .rescue_flight
                    .captures
                    .get(idx)
                    .copied()
                    .flatten()
                    .ok_or(bad)?;
                if idx >= 2 || capture.tick >= e.dock.tick() || capture.visit > e.dock.visit() {
                    return Err(bad);
                }
            }
            ReceiveAll => {
                let board = self.boarded.ok_or(bad)?;
                let c = w.modular.rescue_flight.captures[2].ok_or(bad)?;
                if c.tick <= board.tick
                    || c.tick >= e.dock.tick()
                    || !w.jump_journal.matches_docked_route(
                        board.dock,
                        e.dock,
                        &[SystemId::CEDAMAR, SystemId::CELALEN],
                    )
                {
                    return Err(bad);
                }
            }
            ReturnSafely => {}
        }
        Ok(())
    }
    pub(super) fn validate_captures(&self, w: &World) -> Result<(), SaveError> {
        w.modular.rescue_flight.damage.validate(w, self)?;
        let captures = w.modular.rescue_flight.captures;
        for (index, maybe) in captures.iter().enumerate() {
            let Some(c) = *maybe else { continue };
            let issue = self.issue.ok_or(INVALID)?;
            let owner = issue.dock.owner().seed();
            let station = w
                .station_data
                .as_ref()
                .ok_or(INVALID)?
                .station_pose()
                .model_pose()
                .map_err(|_| INVALID)?;
            if c.tick <= issue.tick
                || c.visit <= issue.dock.visit()
                || c.tick > w.state.tick
                || c.clock == 0
                || c.clock > w.combat.physical_tick()
                || c.clock > c.tick
                || w.state.tick - c.tick < w.combat.physical_tick() - c.clock
                || w.xyzzy.medusa_at(issue.revision) != w.xyzzy.medusa_at(c.inventory)
                || w.jump_journal.system_at_visit(c.visit, c.tick)? != SystemId::CEDAMAR
                || c.inventory < issue.revision
                || c.inventory > w.commander_account.as_ref().ok_or(INVALID)?.revision()
                || self.terminal.is_some_and(|t| t.tick <= c.tick)
                || w.modular.rescue_fit_at(owner, c.inventory)? != Some(c.fit)
                || !c.inside(RescueBody::ALL[index], station)
            {
                return Err(INVALID);
            }
            if index == 2
                && self
                    .boarded
                    .is_none_or(|e| e.tick >= c.tick || e.revision > c.inventory)
            {
                return Err(INVALID);
            }
        }
        if let [Some(a), Some(b), _] = captures {
            let (first, second, idx) = if a.tick < b.tick {
                (a, b, 0)
            } else {
                (b, a, 1)
            };
            if first.clock >= second.clock
                || self.care[idx].is_none_or(|e| {
                    e.tick <= first.tick
                        || e.tick >= second.tick
                        || e.revision > second.inventory
                        || e.dock.visit() >= second.visit
                })
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
impl World {
    pub fn rescue_actors(&self) -> Vec<RescueActor> {
        if !self.modular.rescue_active()
            || self.state.mode != crate::flight::FlightMode::Flight
            || !self.pulse.alive()
            || self
                .combat_identity()
                .is_none_or(|id| id.system != SystemId::CEDAMAR)
        {
            return Vec::new();
        }
        let Some(station) = self.state.station.and_then(|s| s.model_pose().ok()) else {
            return Vec::new();
        };
        RescueBody::ALL
            .into_iter()
            .enumerate()
            .filter(|(i, body)| {
                self.modular.rescue_flight.captures[*i].is_none()
                    && self.modular.rescue_flight.damage.alive(*body)
            })
            .map(|(_, body)| RescueActor {
                body,
                pose: body.station_pose(station),
            })
            .collect()
    }
    fn pending_rescue_intake(&self) -> Option<(usize, Capture)> {
        let (tick, angular) = self.rescue_motion?;
        if !self.modular.rescue_active()
            || tick != self.state.tick
            || self.is_paused()
            || self.emp.input_blocked()
            || self.modular.care_index(tick.saturating_add(1)).is_some()
            || self.navigation?.snapshot(0).travel.is_some()
        {
            return None;
        }
        let actors = self.rescue_actors();
        // Every admitted body has centre distance below 85 metres. Discard distant
        // actors before replaying any equipment receipts.
        let player = self.state.position.map(f64::from);
        if !actors.iter().any(|a| {
            let p = a.pose.position;
            (p.x - player[0]).abs() < 85.
                && (p.y - player[1]).abs() < 85.
                && (p.z - player[2]).abs() < 85.
        }) {
            return None;
        }
        let owner = self.combat_identity()?;
        let inventory = self.commander_account.as_ref()?.revision();
        let station = self.state.station?.model_pose().ok()?;
        let capture = Capture {
            visit: owner.visit,
            tick,
            clock: self.combat.physical_tick(),
            inventory,
            position: self.state.position.map(f32::to_bits),
            orientation: self.state.orientation.map(f32::to_bits),
            speed: self.state.speed.to_bits(),
            angular: angular.to_bits(),
            fit: self.modular.rescue_fit_at(owner.owner, inventory).ok()??,
        };
        let boarded = self
            .modular
            .events
            .iter()
            .any(|e| e.action == ModuleAction::Rescue(RescueAction::BoardBoth));
        actors
            .into_iter()
            .find(|a| {
                (a.body != RescueBody::EmergencyRecord || boarded)
                    && capture.inside(a.body, station)
            })
            .map(|a| (a.body as usize, capture))
    }
    pub fn rescue_intake_ready(&self) -> bool {
        self.pending_rescue_intake().is_some()
    }
    pub fn publish_rescue_intake<T, E: std::fmt::Display>(
        &mut self,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<(RescueBody, T), String> {
        let (i, capture) = self
            .pending_rescue_intake()
            .ok_or("No original rescue body fits the intake")?;
        let mut next = World::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        next.modular.rescue_flight.captures[i] = Some(capture);
        let bytes = next.save_bytes().map_err(|e| e.to_string())?;
        let publication = writer(&bytes).map_err(|e| e.to_string())?;
        self.modular.rescue_flight = next.modular.rescue_flight;
        Ok((RescueBody::ALL[i], publication))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::{FlightMode, World};

    #[test]
    fn leaving_cedamar_before_the_record_requires_safe_return() {
        let mut world = World::from_save_bytes(include_bytes!(
            "../../../../../integration/g08-custody-rescue/record-approach.meridian"
        ))
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            world
                .manager_entry("G08")
                .objective
                .contains("Recover the emergency record")
        );
        crate::flight::modular::outlook::tests::jump_from_current_mode(
            &mut world,
            SystemId::CELALEN,
        );
        assert!(
            world
                .manager_entry("G08")
                .objective
                .contains("unpaid closure")
        );
    }

    #[test]
    fn custody_rescue_rejects_substituted_people_captures_tool_and_receiver() {
        let bytes = include_bytes!(
            "../../../../../integration/g08-custody-rescue/celalen-before-reception.meridian"
        );
        let load = || World::from_save_bytes(bytes).unwrap_or_else(|e| panic!("{e}"));
        let candidate = load();
        assert_eq!(candidate.snapshot().mode, FlightMode::Docked);
        assert!(
            candidate
                .review_module(
                    ModuleAction::Rescue(RescueAction::ReceiveAll),
                    candidate.snapshot().tick
                )
                .is_ok()
        );
        for alteration in 0..5 {
            let mut w = load();
            match alteration {
                0 => w.modular.rescue_flight.captures.swap(0, 1),
                1 => w.modular.rescue_flight.captures[2] = None,
                2 => {
                    if let Some(c) = &mut w.modular.rescue_flight.captures[0] {
                        c.fit.swap(0, 2);
                    }
                }
                3 => {
                    if let Some(c) = &mut w.modular.rescue_flight.captures[0] {
                        c.position[0] = 0;
                    }
                }
                _ => {
                    if let Some(c) = &mut w.modular.rescue_flight.captures[2] {
                        c.visit = 1;
                    }
                }
            }
            let review = w.review_module(
                ModuleAction::Rescue(RescueAction::ReceiveAll),
                w.snapshot().tick,
            );
            assert!(review.is_err(), "corrupt receipt {alteration} admitted");
            if alteration != 1 {
                assert!(
                    w.save_bytes().is_err(),
                    "corrupt receipt {alteration} saved"
                );
            }
        }
    }
}
