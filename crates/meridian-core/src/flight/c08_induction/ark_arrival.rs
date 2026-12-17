//! The exact departing ark can be admitted only when its own transit is due and its exit clears.
use super::ark_body::geometry;
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::flight::World;
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};
use crate::station::FlightMode;

const INVALID: SaveError = SaveError::InvalidState("SH061 original-world arrival");

pub(super) fn exit() -> RigidPose {
    // Equivalent original arrival in Meridian's station-local coordinate frame.
    RigidPose {
        position: Vec3::new(0.0, 0.0, 16000.0),
        orientation: Basis3 {
            x: Vec3::new(-1.0, 0.0, 0.0),
            y: Vec3::new(0.0, 1.0, 0.0),
            z: Vec3::new(0.0, 0.0, -1.0),
        },
    }
}
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Arrival {
    pub(super) visit: u64,
    pub(super) tick: u64,
    pub(super) clock: u64,
}
impl Arrival {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.tick);
        w.u64(self.clock);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
        })
    }
    pub(in crate::flight) fn validate(self, w: &World) -> Result<(), SaveError> {
        let (depart_tick, _) = w.c08.leg().motion.departed().ok_or(INVALID)?;
        let target = w.due_ark_at(self.clock).ok_or(INVALID)?;
        self.validate_at(w, depart_tick, target)
    }
    pub(super) fn validate_at(
        self,
        w: &World,
        depart_tick: u64,
        target: SystemId,
    ) -> Result<(), SaveError> {
        let (jumps, arrival) = w.jump_journal.visit_origin(self.visit);
        let berth = self
            .visit
            .checked_sub(jumps)
            .and_then(|v| v.checked_sub(1))
            .ok_or(INVALID)?;
        let origin = w
            .damage
            .berth_clock(berth)
            .ok_or(INVALID)?
            .max(arrival.ok_or(INVALID)?);
        if self.clock < origin
            || self.tick <= depart_tick
            || self.tick > w.state.tick
            || self.clock > w.combat.physical_tick()
            || self
                .tick
                .checked_sub(self.clock)
                .is_none_or(|offset| offset > w.state.tick - w.combat.physical_tick())
            || w.damage
                .berth_clock(berth + 1)
                .is_some_and(|next| self.clock >= next)
            || w.jump_journal.system_at_visit(self.visit, self.tick)? != target
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl World {
    fn due_ark_at(&self, clock: u64) -> Option<SystemId> {
        let (_, departed) = self.c08.leg().motion.departed()?;
        let (source, target) = self.c08.leg_route()?;
        let cat = self.navigation_catalogue.as_ref()?;
        let hours = cat.distance_ly(source, target).ok()?.powi(2);
        let elapsed = clock.checked_sub(departed)? as f64 / 60.0
            + self
                .jump_journal
                .travel_seconds_between(departed, clock, cat)?;
        (elapsed >= hours * 3600.0).then_some(target)
    }
    pub(in crate::flight) fn try_ark_arrival(&mut self) {
        if !cfg!(c08_original_ark_pack)
            || self.c08.leg().arrival.is_some()
            || self.c08.leg().motion.departed().is_none()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return;
        }
        let clock = self.combat.physical_tick();
        let Some(target) = self.due_ark_at(clock) else {
            return;
        };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system != target {
            return;
        }
        let Some((data, hull)) = self.station_data.as_ref().zip(geometry()) else {
            return;
        };
        let body = exit();
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return;
        };
        let radius = crate::mule::rounded_maximum_origin_radius(hull.pieces());
        if data.rounded_station_motion_clear(hull.pieces(), body, body, 0.0)
            && data.rounded_ordinary_player_clear(hull.pieces(), body, player, player, 0.0)
            && self
                .traffic
                .player_motion_clear(target, body.position, body.position, radius)
            && self
                .celestial_snapshot()
                .is_some_and(|s| !s.blocks_motion([0.0, 0.0, 16000.0], [0.0, 0.0, 16000.0], radius))
        {
            self.c08.leg_mut().arrival = Some(Arrival {
                visit: nav.visit,
                tick: self.state.tick,
                clock,
            });
        }
    }
}
