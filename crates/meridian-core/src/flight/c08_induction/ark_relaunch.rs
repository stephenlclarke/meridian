//! A living supplier releases the same paid, loaded ark through its original exit.
use super::ark_body::geometry;
use crate::{
    docking::{Basis3, RigidPose, Vec3},
    flight::World,
    mule::rounded_maximum_origin_radius,
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    station::FlightMode,
};

const SPEED: f64 = 144.0;
const GOAL: f64 = 1200.0;
const TOLERANCE: f64 = 50.0;
const INVALID: SaveError = SaveError::InvalidState("SH061 supplier departure");

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Relaunch {
    pub(super) tick: u64,
    pub(super) clock: u64,
    pub(super) visit: u64,
}

impl Relaunch {
    pub(super) fn pose_at(self, tick: u64) -> Option<RigidPose> {
        (tick >= self.tick).then_some(RigidPose {
            position: Vec3::new(0.0, 0.0, 500.0),
            orientation: Basis3::IDENTITY,
        })
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.tick);
        w.u64(self.clock);
        w.u64(self.visit);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        Self::decode_for(
            r,
            w,
            w.c08.ark_purchase.ok_or(INVALID)?.tick,
            SystemId::RESARIA,
        )
    }
    pub(in crate::flight) fn decode_for(
        r: &mut Reader<'_>,
        w: &World,
        paid: u64,
        supplier: SystemId,
    ) -> Result<Self, SaveError> {
        let launch = Self {
            tick: r.u64()?,
            clock: r.u64()?,
            visit: r.u64()?,
        };
        let (jumps, arrived) = w.jump_journal.visit_origin(launch.visit);
        let berth = launch
            .visit
            .checked_sub(jumps)
            .and_then(|n| n.checked_sub(1))
            .ok_or(INVALID)?;
        let first = arrived
            .unwrap_or(0)
            .max(w.damage.berth_clock(berth).ok_or(INVALID)?);
        if launch.tick <= paid
            || launch.tick > w.state.tick
            || launch.clock < first
            || launch.clock > w.combat.physical_tick()
            || launch
                .tick
                .checked_sub(launch.clock)
                .is_none_or(|o| o > w.state.tick - w.combat.physical_tick())
            || w.damage
                .berth_clock(berth + 1)
                .is_some_and(|next| launch.clock >= next)
            || w.jump_journal.system_at_visit(launch.visit, launch.tick)? != supplier
        {
            return Err(INVALID);
        }
        Ok(launch)
    }
}
impl World {
    pub(super) fn ark_egress_pose(&self, tick: u64) -> Option<RigidPose> {
        let mut pose = self.c08.ark_relaunch?.pose_at(tick)?;
        pose.position.z += self.c08.ark_egress.distance_limited(tick, SPEED);
        Some(pose)
    }
    pub(in crate::flight) fn validate_ark_egress(&self) -> Result<(), SaveError> {
        let departure = self.c08.ark_relaunch.ok_or(INVALID)?;
        let track = &self.c08.ark_egress;
        track.validate_runs(departure.tick, self.state.tick)?;
        if track.departed().is_some()
            || self
                .ark_egress_pose(self.state.tick)
                .ok_or(INVALID)?
                .position
                .z
                >= GOAL - TOLERANCE + SPEED / 60.0
        {
            return Err(INVALID);
        }
        Ok(())
    }
    pub(in crate::flight) fn advance_ark_egress(&mut self) {
        let tick = self.state.tick;
        if !cfg!(c08_original_ark_pack)
            || self.c08.ark_relaunch.is_none_or(|r| tick <= r.tick)
            || self.c08.final_leg.opening.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || self
                .navigation
                .is_none_or(|n| n.snapshot(0).system != SystemId::RESARIA)
        {
            return;
        }
        let Some(before) = self.ark_egress_pose(tick) else {
            return;
        };
        if before.position.z >= GOAL - TOLERANCE {
            return;
        }
        let Some(step) = self.c08.ark_egress.next_step(tick, SPEED) else {
            return;
        };
        let mut after = before;
        after.position.z += step;
        if let Some(hull) = geometry()
            && self.ark_translation_clear(
                SystemId::RESARIA,
                before,
                after,
                rounded_maximum_origin_radius(hull.pieces()),
            )
        {
            self.c08.ark_egress.record(tick);
        }
    }
    pub(in crate::flight) fn try_ark_relaunch(&mut self) {
        if !cfg!(c08_original_ark_pack)
            || self.c08.ark_relaunch.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || self
                .c08
                .ark_purchase
                .is_none_or(|p| self.state.tick <= p.tick)
        {
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.travel.is_some() || nav.system != SystemId::RESARIA {
            return;
        }
        let Some((station, hull)) = self.station_data.as_ref().zip(geometry()) else {
            return;
        };
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return;
        };
        let launch = Relaunch {
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
            visit: nav.visit,
        };
        let Some(body) = launch.pose_at(self.state.tick) else {
            return;
        };
        let radius = rounded_maximum_origin_radius(hull.pieces());
        if station.rounded_station_motion_clear(hull.pieces(), body, body, 0.0)
            && station.rounded_ordinary_player_clear(hull.pieces(), body, player, player, 0.0)
            && self
                .traffic
                .player_motion_clear(nav.system, body.position, body.position, radius)
            && self
                .celestial_snapshot()
                .is_some_and(|s| !s.blocks_motion([0., 0., 500.], [0., 0., 500.], radius))
        {
            self.c08.ark_relaunch = Some(launch);
        }
    }
}
