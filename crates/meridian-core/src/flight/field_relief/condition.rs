//! Original SH102 structural condition. Hull loss is permanent, including after a cold load.
use super::{INVALID, World};
use crate::flight::{FlightView, OrdinaryWeapon};
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};
use crate::station::remote_utility::{Resident, StationLoss};
use std::sync::Arc;
const MAXIMUM: u64 = 5000 * 100 * 60;
// Sixtieths of an energy hundredth keep both 10 energy/second regulators exact at 60 Hz.
const PER_REGULATOR: u64 = 1000;

#[derive(Clone, Copy, Debug)]
pub(in crate::flight) struct Strike {
    pub(in crate::flight) emission: u64,
    pub(in crate::flight) clock: u64,
    pub(in crate::flight) weapon: OrdinaryWeapon,
    tick: u64,
    visit: u64,
    position: [f32; 3],
    rotation: [f32; 4],
}
impl Strike {
    pub(in crate::flight) fn current(
        w: &World,
        emission: u64,
        weapon: OrdinaryWeapon,
    ) -> Result<Self, crate::flight::FireError> {
        let identity = w
            .combat_identity()
            .ok_or(crate::flight::FireError::NoCommander)?;
        if identity.system != SystemId::MAMANAR || w.utility_birth.is_none() {
            return Err(crate::flight::FireError::InvalidGeometry);
        }
        Ok(Self {
            emission,
            clock: w.combat.physical_tick(),
            tick: w.state.tick,
            visit: identity.visit,
            weapon,
            position: w.state.position,
            rotation: w.state.orientation,
        })
    }
    pub(in crate::flight) fn validate_ray(
        self,
        w: &World,
        facing: FlightView,
    ) -> Result<(), SaveError> {
        let pose = facing
            .laser_ray(crate::station::flight_pose(self.position, self.rotation).ok_or(INVALID)?);
        let data = w.station_at_visit(self.visit).ok_or(INVALID)?;
        let range = crate::flight::PULSE_RANGE;
        let station = data.station_pose();
        let wall = data
            .beam_block_distance(station, pose.position, pose.orientation.z, range)
            .map_err(|_| INVALID)?;
        let distance = data
            .utility_beam_distance(pose, range)
            .map_err(|_| INVALID)?
            .ok_or(INVALID)?;
        let p = pose.position;
        let d = pose.orientation.z;
        let end = crate::docking::Vec3::new(
            p.x + d.x * distance,
            p.y + d.y * distance,
            p.z + d.z * distance,
        );
        if wall.is_some_and(|wall| wall <= distance)
            || !w.traffic_beam_celestial_clear(SystemId::MAMANAR, self.tick, p, end)
            || !w.mining_segment_at_step(SystemId::MAMANAR, self.tick, p, end, 0.0)
            || self.tick > w.state.tick
            || self.clock > self.tick
            || w.jump_journal.system_at_visit(self.visit, self.tick)? != SystemId::MAMANAR
            || self.tick == w.state.tick
                && self.visit == w.combat_identity().ok_or(INVALID)?.visit
                && (w.state.position != self.position || w.state.orientation != self.rotation)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Default, Clone, Debug)]
pub(in crate::flight) struct Condition(Arc<Vec<Strike>>);
impl Condition {
    pub(in crate::flight) fn strikes(&self) -> &[Strike] {
        &self.0
    }
    pub(in crate::flight) fn growth(&self) -> usize {
        61 + if self.0.is_empty() { 10 } else { 0 }
    }
    pub(in crate::flight) fn record(&mut self, strike: Strike) {
        Arc::make_mut(&mut self.0).push(strike);
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u16(self.0.len() as u16);
        for s in self.0.iter() {
            for n in [s.emission, s.tick, s.clock, s.visit] {
                w.u64(n);
            }
            w.u8(s.weapon.tag());
            for v in s.position.into_iter().chain(s.rotation) {
                w.f32(v);
            }
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u16()?);
        if count == 0 || count > crate::save::MAX_SAVE_BYTES / 61 {
            return Err(INVALID);
        }
        let mut strikes = Vec::with_capacity(count);
        for _ in 0..count {
            let [emission, tick, clock, visit] = r.array(Reader::u64)?;
            strikes.push(Strike {
                emission,
                tick,
                clock,
                visit,
                weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
                position: r.array(Reader::f32)?,
                rotation: r.array(Reader::f32)?,
            });
        }
        Ok(Self(Arc::new(strikes)))
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        let Some(first) = self.0.first() else {
            return Ok(());
        };
        let birth = w.utility_birth.ok_or(INVALID)?;
        if !w.damage.enabled() || first.clock < birth.clock() {
            return Err(INVALID);
        }
        let mut last = (0, 0, 0);
        for s in self.0.iter() {
            if s.emission <= last.0
                || s.tick <= last.1
                || s.clock <= last.2
                || s.clock > w.combat.physical_tick()
                || s.clock == 0
                || w.utility_energy_at(s.clock - 1) == 0
            {
                return Err(INVALID);
            }
            last = (s.emission, s.tick, s.clock);
        }
        Ok(())
    }
}
impl World {
    fn regulator_recovery(&self, start: u64, end: u64) -> u64 {
        self.field_relief
            .batches
            .iter()
            .filter_map(|b| b.installation)
            .map(|s| {
                let opening = start.max(s.record.contact.clock);
                self.jump_journal
                    .local_flight_ticks(SystemId::MAMANAR, opening, end)
            })
            .fold(0u64, u64::saturating_add)
            .saturating_mul(PER_REGULATOR)
    }
    pub(in crate::flight) fn utility_energy_at(&self, clock: u64) -> u64 {
        self.utility_energy_before(clock, &self.missiles, usize::MAX)
    }
    /// Missiles resolve in their existing slot order within a step. A laser command
    /// at that clock runs after the step has finished.
    pub(in crate::flight) fn utility_energy_before(
        &self,
        clock: u64,
        missiles: &crate::flight::missiles::State,
        slot: usize,
    ) -> u64 {
        self.utility_condition_before(clock, missiles, slot).0
    }
    pub fn remote_utility_resident(&self) -> Option<Resident> {
        let birth = self.utility_birth?;
        let (_, incident) =
            self.utility_condition_before(self.combat.physical_tick(), &self.missiles, usize::MAX);
        Some(birth.resident(incident))
    }
    fn utility_condition_before(
        &self,
        clock: u64,
        missiles: &crate::flight::missiles::State,
        slot: usize,
    ) -> (u64, Option<StationLoss>) {
        let mut ordnance = missiles
            .projectiles
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let p = p.as_ref()?;
                if p.contact != Some(crate::flight::MissileContact::UtilityStation) {
                    return None;
                }
                let when = p.origin.physical_tick.checked_add(u64::from(p.age_ticks))?;
                (when < clock || when == clock && i < slot).then_some((when, i, p))
            })
            .collect::<Vec<_>>();
        ordnance.sort_unstable_by_key(|(when, i, _)| (*when, *i));
        let mut ordnance = ordnance.into_iter().peekable();
        let mut lasers = self
            .utility_condition
            .strikes()
            .iter()
            .take_while(|s| s.clock < clock || slot == usize::MAX && s.clock == clock)
            .peekable();
        let mut last = 0;
        let mut hp = MAXIMUM;
        loop {
            let incident = if let Some(&(when, _, p)) = ordnance.peek()
                && lasers.peek().is_none_or(|s| when <= s.clock)
            {
                ordnance.next();
                StationLoss {
                    physical_tick: when,
                    visit: p.origin.owner.visit,
                    tick: p.last_tick,
                    emission: p.origin.emission,
                    weapon: OrdinaryWeapon::StandardMissile,
                }
            } else if let Some(s) = lasers.next() {
                StationLoss {
                    physical_tick: s.clock,
                    visit: s.visit,
                    tick: s.tick,
                    emission: s.emission,
                    weapon: s.weapon,
                }
            } else {
                break;
            };
            let when = incident.physical_tick;
            let damage = incident.weapon.damage_hundredths();
            hp = hp
                .saturating_add(self.regulator_recovery(last, when))
                .min(MAXIMUM)
                .saturating_sub(u64::from(damage) * 60);
            if hp == 0 {
                return (0, Some(incident));
            }
            last = when;
        }
        (
            hp.saturating_add(self.regulator_recovery(last, clock))
                .min(MAXIMUM),
            None,
        )
    }
    pub(in crate::flight) fn current_utility_present(&self) -> bool {
        self.combat_identity()
            .is_some_and(|owner| owner.system == SystemId::MAMANAR)
            && self
                .remote_utility_energy_hundredths()
                .is_some_and(|hp| hp > 0)
    }

    pub(in crate::flight) fn utility_admitted_by(&self, tick: u64) -> bool {
        self.utility_birth.is_some_and(|birth| birth.tick() <= tick)
    }

    pub(in crate::flight) fn utility_alive_at_world_tick(&self, tick: u64) -> bool {
        if !self.utility_admitted_by(tick) {
            return false;
        }
        // Structural loss is permanent; the only event that can reach zero is a physical hit.
        let latest_laser = self
            .utility_condition
            .strikes()
            .iter()
            .rev()
            .find(|s| s.tick <= tick)
            .map_or(0, |s| s.clock);
        let latest_missile = self
            .missiles
            .projectiles
            .iter()
            .flatten()
            .filter(|p| {
                p.last_tick <= tick
                    && p.contact == Some(crate::flight::MissileContact::UtilityStation)
            })
            .map(|p| {
                p.origin
                    .physical_tick
                    .saturating_add(u64::from(p.age_ticks))
            })
            .max()
            .unwrap_or(0);
        self.utility_energy_at(latest_laser.max(latest_missile)) > 0
    }
    pub fn remote_utility_energy_hundredths(&self) -> Option<u32> {
        self.utility_birth?;
        Some((self.utility_energy_at(self.combat.physical_tick()) / 60) as u32)
    }
}
