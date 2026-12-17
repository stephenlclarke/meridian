//! The registered ark charges its own drive in the occupied Enlirin scene.
use crate::docking::Vec3;
use crate::flight::World;
use crate::navigation::{BASIC_MASS_LOCK_DISTANCE, SystemId};
use crate::save::{Reader, SaveError, Writer};
use crate::station::FlightMode;

pub(super) const ACTIVATION: u64 = 12 * 60;
const INVALID: SaveError = SaveError::InvalidState("SH061 first-hop drive charge");

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Charge {
    pub(super) visit: u64,
    pub(super) start: u64,
    pub(super) last: u64,
}

impl Charge {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.start);
        w.u64(self.last);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            start: r.u64()?,
            last: r.u64()?,
        })
    }
    pub(in crate::flight) fn validate(self, w: &World) -> Result<(), SaveError> {
        let start = w
            .c08
            .ark_relaunch
            .map(|r| r.clock)
            .or_else(|| w.c08.ark_body.map(|b| b.clock))
            .ok_or(INVALID)?;
        let nav = w.navigation.ok_or(INVALID)?.snapshot(0);
        let (jumps, arrival) = w.jump_journal.visit_origin(self.visit);
        let departures = self
            .visit
            .checked_sub(jumps)
            .and_then(|v| v.checked_sub(1))
            .ok_or(INVALID)?;
        let origin = w
            .damage
            .berth_clock(departures)
            .ok_or(INVALID)?
            .max(arrival.unwrap_or(0));
        if self.visit != nav.visit
            || nav.system != w.c08.leg_route().ok_or(INVALID)?.0
            || self.start < origin.max(start)
            || self.start > self.last
            || self.last != w.combat.physical_tick()
            || w.state.mode != FlightMode::Flight
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

fn within(a: Vec3, b: Vec3, distance: f64) -> bool {
    let delta = Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    delta.dot(delta) < distance * distance
}
impl World {
    pub(super) fn ready_ark_leg(&self) -> Option<(u64, SystemId)> {
        let pose = self.wayfarer_ark_pose()?;
        let nav = self.navigation?.snapshot(0);
        let (source, target) = self.c08.leg_route()?;
        let distance = self
            .navigation_catalogue
            .as_ref()?
            .distance_ly(nav.system, target)
            .ok()?;
        let player = crate::station::flight_pose(self.state.position, self.state.orientation)?;
        let station = self.state.station?.pose.position;
        let scene = self.celestial_snapshot()?;
        let lock = BASIC_MASS_LOCK_DISTANCE;
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || nav.system != source
            || distance > self.wayfarer_ark_fuel_ly()?
            || distance <= 0.0
            || distance > 9.0
            || within(player.position, pose.position, lock)
            || within(station, pose.position, lock)
            || self
                .traffic
                .drive_mass_locked(nav.system, pose.position, lock)
            || [scene.sun, scene.planet]
                .into_iter()
                .any(|b| within(b.position, pose.position, b.radius * 4.0))
        {
            return None;
        }
        Some((nav.visit, target))
    }
    pub(in crate::flight) fn advance_ark_drive(&mut self) {
        if !cfg!(c08_original_ark_pack)
            || self.c08.ark_body.is_none()
            || self.c08.leg().motion.departed().is_some()
        {
            return;
        }
        let tick = self.combat.physical_tick();
        self.c08.leg_mut().charge = self.ready_ark_leg().map(|(visit, _)| {
            let mut charge = self
                .c08
                .leg()
                .charge
                .filter(|c| c.visit == visit && tick.saturating_sub(c.last) <= 1)
                .unwrap_or(Charge {
                    visit,
                    start: tick,
                    last: tick,
                });
            charge.last = tick;
            charge
        });
    }
    /// Destination and elapsed armed ticks for the registered ark's first activation.
    pub fn wayfarer_ark_drive_charge(&self) -> Option<(SystemId, u64)> {
        let state = self.c08.leg().charge?;
        let (_, target) = self.ready_ark_leg()?;
        Some((target, (state.last - state.start).min(ACTIVATION)))
    }
}
