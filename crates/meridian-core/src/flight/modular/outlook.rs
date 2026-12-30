//! G05 observation custody. Only accepted World motion can create a reading.
use super::{ModuleAction, PassengerAction, World};
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::flight::{FlightMode, FlightView, TargetIdentity, flight_pose};
use crate::navigation::{DockContext, JumpJournal, SystemId};
use crate::orbital_observation::{
    ObservationClock, marker_surface_distance, marker_surface_distance_up_to, within_view,
};
use crate::save::{Reader, SaveError, Writer};

pub(super) const REWARD_TENTHS: u32 = 8_700;
pub(super) const CLUE: &str = "l337.unwritten-route/clue/orbital-outlook-family-trace";
const REQUIRED_TICKS: u64 = 720;
const INVALID: SaveError = SaveError::InvalidState("G05 orbital outlook evidence");
const MARKER_ENERGY: u16 = 10_000;
const MAX_HITS: usize = 48;
const MARKERS: [Vec3; 3] = [
    Vec3::new(-5000., 0., 20000.),
    Vec3::new(0., 4000., 24000.),
    Vec3::new(5000., 0., 28000.),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerId {
    boarding_revision: u64,
    ordinal: u8,
    pub carrier: crate::CombatIdentity,
}

impl MarkerId {
    pub fn admission_revision(self) -> u64 {
        self.boarding_revision
    }
    pub fn ordinal(self) -> u8 {
        self.ordinal
    }

    pub fn label(self) -> &'static str {
        ["Outlook One", "Outlook Two", "Outlook Three"][usize::from(self.ordinal)]
    }
}

#[cfg(test)]
pub(in crate::flight) mod tests;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub id: MarkerId,
    pub pose: RigidPose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::flight) struct Key {
    id: MarkerId,
    visit: u64,
    item: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::flight) struct Sample {
    position: [u32; 3],
    orientation: [u32; 4],
}

impl Sample {
    pub(in crate::flight) const SAVE_BYTES: usize = 7 * size_of::<u32>();

    pub(in crate::flight) fn capture(world: &World) -> Self {
        Self {
            position: world.state.position.map(f32::to_bits),
            orientation: world.state.orientation.map(f32::to_bits),
        }
    }
    pub(in crate::flight) fn ray(self) -> Option<RigidPose> {
        flight_pose(
            self.position.map(f32::from_bits),
            self.orientation.map(f32::from_bits),
        )
    }

    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        for bits in self.position.into_iter().chain(self.orientation) {
            w.u32(bits);
        }
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let sample = Self {
            position: r.array(Reader::u32)?,
            orientation: r.array(Reader::u32)?,
        };
        sample.ray().ok_or(INVALID)?;
        Ok(sample)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reading {
    revision: u64,
    visit: u64,
    end: u64,
    first: Sample,
    last: Sample,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::flight) struct Hit {
    revision: u64,
    visit: u64,
    tick: u64,
    emission: u64,
    marker: u8,
    weapon: crate::OrdinaryWeapon,
    facing: FlightView,
    pose: Sample,
}

impl Hit {
    pub(in crate::flight) fn capture(
        world: &World,
        revision: u64,
        visit: u64,
        marker: u8,
        weapon: crate::OrdinaryWeapon,
        facing: FlightView,
        emission: u64,
    ) -> Self {
        Self {
            revision,
            visit,
            tick: world.snapshot().tick,
            emission,
            marker,
            weapon,
            facing,
            pose: Sample::capture(world),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::flight) struct MarkerImpacts(Vec<Hit>);

impl MarkerImpacts {
    pub(in crate::flight) const HIT_SAVE_BYTES: usize =
        4 * size_of::<u64>() + 3 + Sample::SAVE_BYTES;

    pub(in crate::flight) fn has_room(&self) -> bool {
        self.0.len() < MAX_HITS
    }
    pub(in crate::flight) fn push(&mut self, hit: Hit) {
        self.0.push(hit);
    }

    pub(in crate::flight) fn laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, FlightView, u64, crate::OrdinaryWeapon)> + '_ {
        self.0
            .iter()
            .map(|hit| (hit.tick, hit.facing, hit.emission, hit.weapon))
    }
    pub(in crate::flight) fn valid(
        &self,
        revision: u64,
        boarding: DockContext,
        visit: u64,
        tick: u64,
        journal: &JumpJournal,
        reading_end: impl Fn(usize) -> Option<u64>,
    ) -> bool {
        let mut energy = [MARKER_ENERGY; MARKERS.len()];
        let mut previous_emission = 0;
        let mut previous_tick = boarding.tick();
        for hit in &self.0 {
            let Some(remaining) = energy.get_mut(usize::from(hit.marker)) else {
                return false;
            };
            if hit.revision != revision
                || hit.visit <= boarding.visit()
                || hit.visit > visit
                || hit.tick < previous_tick
                || hit.tick > tick
                || hit.emission <= previous_emission
                || !hit.weapon.is_laser()
                || *remaining == 0
                || journal.system_at_visit(hit.visit, hit.tick) != Ok(SystemId::RENAS)
                || hit
                    .pose
                    .ray()
                    .and_then(|ray| {
                        marker_surface_distance_up_to(
                            hit.facing.laser_ray(ray),
                            marker_pose(usize::from(hit.marker)),
                            crate::PULSE_RANGE,
                        )
                    })
                    .is_none()
            {
                return false;
            }
            *remaining = remaining.saturating_sub(hit.weapon.damage_hundredths());
            if *remaining == 0
                && reading_end(usize::from(hit.marker)).is_some_and(|end| end > hit.tick)
            {
                return false;
            }
            previous_emission = hit.emission;
            previous_tick = hit.tick;
        }
        true
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.0.len() as u8);
        for h in &self.0 {
            for value in [h.revision, h.visit, h.tick, h.emission] {
                w.u64(value);
            }
            w.u8(h.marker);
            w.u8(h.weapon.tag());
            w.u8(super::laser_slots::tag(h.facing));
            h.pose.encode(w);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let hit_count = usize::from(r.u8()?);
        if hit_count > MAX_HITS {
            return Err(INVALID);
        }
        let hits = (0..hit_count)
            .map(|_| {
                Ok(Hit {
                    revision: r.u64()?,
                    visit: r.u64()?,
                    tick: r.u64()?,
                    emission: r.u64()?,
                    marker: r.u8()?,
                    weapon: crate::OrdinaryWeapon::from_tag(r.u8()?)?,
                    facing: super::laser_slots::facing(r.u8()?)?,
                    pose: Sample::decode(r)?,
                })
            })
            .collect::<Result<_, SaveError>>()?;
        Ok(Self(hits))
    }
    pub(in crate::flight) fn energy(&self, ordinal: usize) -> u16 {
        self.energy_at(ordinal, u64::MAX)
    }
    pub(in crate::flight) fn energy_at(&self, ordinal: usize, emission: u64) -> u16 {
        self.0
            .iter()
            .filter(|h| usize::from(h.marker) == ordinal && h.emission <= emission)
            .fold(MARKER_ENERGY, |remaining, h| {
                remaining.saturating_sub(h.weapon.damage_hundredths())
            })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct State {
    readings: Vec<Reading>,
    hits: MarkerImpacts,
}

impl State {
    pub(super) fn is_empty(&self) -> bool {
        self.readings.is_empty() && self.hits.0.is_empty()
    }

    pub(super) fn permits_receiving(
        &self,
        revision: u64,
        boarding: DockContext,
        dock: DockContext,
        journal: &JumpJournal,
    ) -> bool {
        self.readings.len() == MARKERS.len()
            && !self.unread_lost()
            && dock.owner() == boarding.owner()
            && dock.ship() == boarding.ship()
            && journal.matches_docked_route(
                boarding,
                dock,
                &[SystemId::AVENOR, SystemId::RENAS, SystemId::AVENOR],
            )
            && self
                .readings
                .iter()
                .all(|r| r.revision == revision && r.visit < dock.visit() && r.end < dock.tick())
            && self.valid(revision, boarding, dock.visit(), dock.tick(), journal)
    }

    pub(super) fn valid(
        &self,
        revision: u64,
        boarding: DockContext,
        visit: u64,
        tick: u64,
        journal: &JumpJournal,
    ) -> bool {
        let mut previous_end = boarding.tick();
        for (ordinal, reading) in self.readings.iter().enumerate() {
            let Some(start) = reading.end.checked_sub(REQUIRED_TICKS) else {
                return false;
            };
            if reading.revision != revision
                || start < previous_end
                || reading.visit <= boarding.visit()
                || reading.visit > visit
                || reading.end > tick
                || journal.system_at_visit(reading.visit, start) != Ok(SystemId::RENAS)
                || journal.system_at_visit(reading.visit, reading.end) != Ok(SystemId::RENAS)
                || ![reading.first, reading.last].into_iter().all(|sample| {
                    sample
                        .ray()
                        .is_some_and(|ray| sample_matches(ray, marker_pose(ordinal)))
                })
            {
                return false;
            }
            previous_end = reading.end;
        }
        self.hits
            .valid(revision, boarding, visit, tick, journal, |ordinal| {
                self.readings.get(ordinal).map(|r| r.end)
            })
    }

    pub(super) fn encode(&self, w: &mut Writer) {
        w.u8(self.readings.len() as u8);
        for reading in &self.readings {
            w.u64(reading.revision);
            w.u64(reading.visit);
            w.u64(reading.end);
            reading.first.encode(w);
            reading.last.encode(w);
        }
        self.hits.encode(w);
    }

    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if count > MARKERS.len() {
            return Err(INVALID);
        }
        let readings = (0..count)
            .map(|_| {
                Ok(Reading {
                    revision: r.u64()?,
                    visit: r.u64()?,
                    end: r.u64()?,
                    first: Sample::decode(r)?,
                    last: Sample::decode(r)?,
                })
            })
            .collect::<Result<_, SaveError>>()?;
        let hits = MarkerImpacts::decode(r)?;
        if count == 0 && hits.0.is_empty() {
            return Err(INVALID);
        }
        Ok(Self { readings, hits })
    }

    fn unread_lost(&self) -> bool {
        (self.readings.len()..MARKERS.len()).any(|i| self.hits.energy(i) == 0)
    }
}

pub(in crate::flight) fn marker_pose(ordinal: usize) -> RigidPose {
    RigidPose {
        position: MARKERS[ordinal],
        orientation: Basis3::IDENTITY,
    }
}

fn sample_matches(ray: RigidPose, marker: RigidPose) -> bool {
    marker_surface_distance(ray, marker).is_some_and(|distance| within_view(ray, marker, distance))
}

#[derive(Clone, Default)]
pub(in crate::flight) struct Runtime {
    clock: ObservationClock<Key>,
    first: Option<(Key, Sample, u64)>,
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutlookRuntime")
            .field("first", &self.first)
            .finish_non_exhaustive()
    }
}

impl World {
    fn active_outlook_revision(&self) -> Option<u64> {
        let event = self
            .modular
            .events
            .iter()
            .rev()
            .find(|e| matches!(e.action, ModuleAction::OrbitalOutlook(_)))?;
        (event.action == ModuleAction::OrbitalOutlook(PassengerAction::Board))
            .then_some(event.revision)
    }

    pub(in crate::flight) fn outlook_stock_at(
        &self,
        tick: u64,
        visit: u64,
        emission: u64,
    ) -> Option<(u64, [u16; 3])> {
        let event = self.modular.events.iter().rev().find(|e| {
            e.tick <= tick
                && e.dock.visit() < visit
                && matches!(e.action, ModuleAction::OrbitalOutlook(_))
        })?;
        let count = self.jump_journal.visit_origin(visit).0;
        let start = event.dock.visit().checked_sub(event.dock.sequence())?;
        (event.action == ModuleAction::OrbitalOutlook(PassengerAction::Board)
            && start.checked_add(1) == Some(count))
        .then(|| {
            (
                event.revision,
                std::array::from_fn(|ordinal| {
                    self.modular.outlook.hits.energy_at(ordinal, emission)
                }),
            )
        })
    }
    pub fn outlook_markers(&self) -> Vec<Marker> {
        let Some(owner) = self.combat_identity() else {
            return Vec::new();
        };
        if owner.system != SystemId::RENAS
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return Vec::new();
        }
        let Some(revision) = self.active_outlook_revision() else {
            return Vec::new();
        };
        let Some(starting_leg) = self
            .modular
            .events
            .iter()
            .find(|event| event.revision == revision)
            .and_then(|event| event.dock.visit().checked_sub(event.dock.sequence()))
        else {
            return Vec::new();
        };
        if !self
            .jump_journal
            .matches_route_prefix(starting_leg, &[SystemId::AVENOR, SystemId::RENAS])
        {
            return Vec::new();
        }
        (0..MARKERS.len())
            .filter(|i| self.modular.outlook.hits.energy(*i) > 0)
            .map(|i| Marker {
                id: MarkerId {
                    boarding_revision: revision,
                    ordinal: i as u8,
                    carrier: owner,
                },
                pose: marker_pose(i),
            })
            .collect()
    }

    pub fn outlook_reading_count(&self) -> usize {
        self.modular.outlook.readings.len()
    }

    pub(in crate::flight) fn outlook_dwell_ticks(&self) -> u64 {
        self.outlook_runtime.clock.elapsed_ticks()
    }

    pub(in crate::flight) fn interrupt_outlook_reading(&mut self) {
        self.outlook_runtime = Runtime::default();
    }

    pub fn outlook_unread_marker_lost(&self) -> bool {
        self.active_outlook_revision().is_some() && self.modular.outlook.unread_lost()
    }

    pub fn outlook_passengers_lost(&self) -> bool {
        self.original_passenger_carrier_destroyed()
            && self
                .outlook_passengers()
                .is_some_and(|passage| passage.loss.is_some())
    }

    pub(in crate::flight) fn outlook_laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, FlightView, u64, crate::OrdinaryWeapon)> + '_ {
        self.modular.outlook.hits.laser_receipts()
    }

    pub(in crate::flight) fn outlook_hit_has_room(&self, remaining: usize) -> bool {
        self.modular.outlook.hits.has_room()
            && remaining >= MarkerImpacts::HIT_SAVE_BYTES + self.outlook_header_growth()
    }

    fn outlook_header_growth(&self) -> usize {
        // Neither count is encoded until the first hit or reading.
        2 * usize::from(self.modular.outlook.is_empty())
    }

    pub(crate) fn nearest_outlook_marker(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(Marker, f64)> {
        self.outlook_markers()
            .into_iter()
            .filter_map(|marker| {
                marker_surface_distance_up_to(ray, marker.pose, limit)
                    .map(|distance| (marker, distance))
            })
            .min_by(|(a, da), (b, db)| {
                da.total_cmp(db)
                    .then_with(|| a.id.ordinal.cmp(&b.id.ordinal))
            })
    }

    fn outlook_readable(&self, ray: RigidPose, id: MarkerId) -> bool {
        let Some((selected, pose, distance)) = self.nearest_orbital_marker(ray, 1500.0) else {
            return false;
        };
        if selected != TargetIdentity::Outlook(id) || !within_view(ray, pose, distance) {
            return false;
        }
        self.orbital_surface_unobstructed(ray, distance)
    }

    pub(crate) fn orbital_surface_unobstructed(&self, ray: RigidPose, distance: f64) -> bool {
        let Some((station, data)) = self.state.station.zip(self.station_data.as_ref()) else {
            return false;
        };
        let end = Vec3::new(
            ray.position.x + ray.orientation.z.x * distance,
            ray.position.y + ray.orientation.z.y * distance,
            ray.position.z + ray.orientation.z.z * distance,
        );
        let celestial_clear = self.combat_identity().is_some_and(|owner| {
            self.traffic_beam_celestial_clear(owner.system, self.state.tick, ray.position, end)
        });
        let mule_clear = self.active_renas_mule().is_none_or(|actor| {
            actor
                .source()
                .ray_contact(actor.pose(), ray.position, ray.orientation.z, distance)
                .is_ok_and(|contact| matches!(contact, crate::mule::EnvelopeRayContact::Clear))
        });
        data.beam_block_distance(station, ray.position, ray.orientation.z, distance)
            .is_ok_and(|hit| hit.is_none())
            && celestial_clear
            && mule_clear
            && self.traffic_beam_contact(ray, distance).is_none()
            && self.mining_beam_contact(ray, distance).is_none()
            && self.nearest_missile(ray, distance).is_none()
    }

    pub(in crate::flight) fn outlook_opening(&self) -> Option<(Key, Sample)> {
        if self.flight_view() != FlightView::Front
            || self.is_paused()
            || self.emp.electrical_disabled()
            || self
                .combat_snapshot()
                .is_none_or(|snapshot| snapshot.player.destroyed)
        {
            return None;
        }
        let TargetIdentity::Outlook(id) = self.selected_orbital_target()? else {
            return None;
        };
        if usize::from(id.ordinal) != self.outlook_reading_count()
            || self.outlook_unread_marker_lost()
        {
            return None;
        }
        let item = self
            .modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?
            .fitted(super::ModuleSlot::Targeting)?
            .id;
        let sample = Sample::capture(self);
        let visit = self.combat_identity()?.visit;
        self.outlook_readable(sample.ray()?, id)
            .then_some((Key { id, visit, item }, sample))
    }

    pub(in crate::flight) fn record_outlook_laser_hit(
        &mut self,
        id: MarkerId,
        weapon: crate::OrdinaryWeapon,
        facing: FlightView,
        emission: u64,
    ) {
        if let Some(owner) = self.combat_identity() {
            let hit = Hit::capture(
                self,
                id.boarding_revision,
                owner.visit,
                id.ordinal,
                weapon,
                facing,
                emission,
            );
            self.modular.outlook.hits.push(hit);
        }
    }

    pub(in crate::flight) fn advance_outlook(&mut self, start: Option<(Key, Sample)>) {
        let end = self.outlook_opening();
        let tick = self.snapshot().tick;
        let state = &mut self.outlook_runtime;
        if let (Some((a, first)), Some((b, _))) = (start, end) {
            if a == b {
                if state
                    .first
                    .is_none_or(|(key, _, last)| key != a || last.checked_add(1) != Some(tick))
                {
                    state.first = Some((a, first, tick));
                } else if let Some((_, _, last)) = &mut state.first {
                    *last = tick;
                }
            } else {
                state.first = None;
            }
        } else {
            state.first = None;
        }
        if state
            .clock
            .advance(start.map(|(k, _)| k), end.map(|(k, _)| k), tick)
            .is_some()
            && let (Some((key, first, _)), Some((_, last))) = (state.first.take(), end)
        {
            let growth =
                3 * size_of::<u64>() + 2 * Sample::SAVE_BYTES + self.outlook_header_growth();
            if self.mission_has_room(crate::save::Mission::Outlook, growth) {
                self.modular.outlook.readings.push(Reading {
                    revision: key.id.boarding_revision,
                    visit: key.visit,
                    end: tick,
                    first,
                    last,
                });
            }
        }
    }
}
