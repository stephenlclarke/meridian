//! The instrument observes accepted flight intervals and actual reference pulse
//! edges. Transient exposure is local to the uninterrupted World session.
use super::{
    CharterReceiverReading, CharterReferencePulse, World, placement::distance,
    sight::REFERENCE_PERIOD,
};
use crate::{
    FlightInput,
    docking::{RigidPose, Vec3},
    flight::flight_pose,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharterReferenceExposure {
    pub ordinal: u8,
    pub qualified_ticks: u16,
    pub first_pulse: Option<u64>,
    pub last_pulse: Option<u64>,
    pub measured_period_ticks: Option<u64>,
    last_tick: u64,
    last_clock: u64,
    visit: u64,
}
#[derive(Clone, Copy)]
pub(in crate::flight) struct Endpoint {
    reading: CharterReceiverReading,
    player: RigidPose,
    pulse: CharterReferencePulse,
    tick: u64,
    clock: u64,
    visit: u64,
    emissions: u64,
}
impl World {
    pub fn charter_reference_exposure(&self) -> Option<CharterReferenceExposure> {
        self.charter_inquiry.exposure
    }

    pub(in crate::flight) fn charter_exposure_endpoint(&self) -> Option<Endpoint> {
        let reading = self.charter_receiver_reading()?;
        let player = flight_pose(self.state.position, self.state.orientation)?;
        let pulse = self.charter_reference_pulse()?;
        let origin = player.position;
        let d = player.orientation.z;
        let r = reading.surface_metres;
        let end = Vec3::new(origin.x + d.x * r, origin.y + d.y * r, origin.z + d.z * r);
        let owner = self.combat_identity()?;
        let data = self.station_data.as_ref()?;
        // This capsule encloses the whole next native flight step, not just
        // its two boresight samples. 3 m covers a receiver's full face diagonal
        // during the step; 10.29 m is one maximum ordinary ship step.
        let sight_padding = 3.0
            + f64::from(self.player_hull_kind().flight_rates().0)
                * f64::from(crate::station::DISTANCE_PER_SPEED_UNIT)
                / 60.0;
        if !self.traffic.player_motion_clear(
            owner.system,
            origin,
            end,
            sight_padding + 10.29 + data.npc_geometry().player_clearance_radius(),
        ) {
            return None;
        }
        let clear = |body: Vec3, radius: f64| {
            crate::traffic::segment_distance(origin, end, body) > radius + sight_padding
        };
        if let Some(mule) = self.active_renas_mule()
            && !clear(mule.pose().position, mule.source().maximum_origin_radius())
        {
            return None;
        }
        if let Some(beacons) = self.practice_bodies_at(owner.visit, self.state.tick)
            && beacons
                .into_iter()
                .any(|b| !clear(b.position, 3.0_f64.sqrt() * crate::PRACTICE_HALF_SIDE))
        {
            return None;
        }
        let max_missile_radius = crate::MISSILE_VERTICES
            .iter()
            .map(|v| v.dot(*v).sqrt())
            .fold(0.0, f64::max);
        if self.missile_projectiles().any(|p| {
            p.origin.owner.visit == owner.visit
                && (p.ended.is_none() || p.last_tick == self.state.tick)
                && !clear(p.position, max_missile_radius + crate::MISSILE_SPEED / 60.0)
        }) {
            return None;
        }
        if self.mining.enabled() && crate::mining::belt_destination(owner.system).is_some() {
            for ore in self.mining.pending_ore(self.combat.physical_tick()) {
                let radius = ore
                    .vertices()
                    .into_iter()
                    .map(|p| distance(p, ore.position))
                    .fold(0.0, f64::max);
                if !clear(
                    ore.position,
                    radius + ore.velocity.dot(ore.velocity).sqrt() / 60.0,
                ) {
                    return None;
                }
            }
        }
        Some(Endpoint {
            reading,
            player,
            pulse,
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
            visit: owner.visit,
            emissions: self.combat.emissions,
        })
    }

    pub(in crate::flight) fn advance_charter_exposure(
        &mut self,
        opening: Option<Endpoint>,
        input: FlightInput,
    ) {
        let prior = self.charter_inquiry.exposure.take();
        let Some(a) = opening else { return };
        let Some(b) = self.charter_exposure_endpoint() else {
            return;
        };
        if a.visit != b.visit
            || a.reading.ordinal != b.reading.ordinal
            || a.tick.checked_add(1) != Some(b.tick)
            || a.clock.checked_add(1) != Some(b.clock)
            || self.state.motion_refusal.is_some()
            || a.emissions != b.emissions
        {
            return;
        }
        // With unchanged attitude, World translates along the same sight line.
        // Both endpoint intersections then bound the entire range interval.
        // For a turn, bound the swept beam's change at the receiver plane.
        let (_, _, pitch, yaw, roll) = self.player_hull_kind().flight_rates();
        let arc =
            f64::from(input.pitch.abs() * pitch + input.yaw.abs() * yaw + input.roll.abs() * roll)
                / 60.0;
        if arc != 0.0 {
            let Some(fixture) = self.charter_apparatus() else {
                return;
            };
            let plane = fixture.frame();
            let cosine = a.player.orientation.z.dot(plane.orientation.z) - arc;
            if cosine <= 0.0 {
                return;
            }
            let d = a.player.orientation.z;
            let p = a.player.position;
            let r = a.reading.surface_metres;
            let hit = Vec3::new(
                p.x + r * d.x - plane.position.x,
                p.y + r * d.y - plane.position.y,
                p.z + r * d.z - plane.position.z,
            );
            let local = plane.orientation.inverse_coordinates(hit);
            let (x, y) =
                [(-300.0, 0.0), (0.0, 100.0), (300.0, 0.0)][usize::from(a.reading.ordinal)];
            let travel = distance(a.player.position, b.player.position);
            let bound = (travel + 1500.0 * arc) * (1.0 + 1.0 / cosine) + 1e-7;
            if bound >= 1.0 - (local.x - x).abs().max((local.y - y).abs())
                || r - bound < 250.0
                || r + bound > 1500.0
                || a.reading.aim_degrees + (arc + (travel / (r - travel)).atan()).to_degrees() > 2.0
            {
                return;
            }
        }
        let mut run = prior
            .filter(|v| {
                v.ordinal == b.reading.ordinal
                    && v.visit == b.visit
                    && v.last_tick == a.tick
                    && v.last_clock == a.clock
            })
            .unwrap_or(CharterReferenceExposure {
                ordinal: b.reading.ordinal,
                qualified_ticks: 0,
                first_pulse: None,
                last_pulse: None,
                measured_period_ticks: None,
                last_tick: a.tick,
                last_clock: a.clock,
                visit: a.visit,
            });
        run.qualified_ticks = run.qualified_ticks.saturating_add(1);
        run.last_tick = b.tick;
        run.last_clock = b.clock;
        if b.pulse.just_emitted() && a.pulse.cycle.checked_add(1) == Some(b.pulse.cycle) {
            if let Some(last) = run.last_pulse {
                let measured = b.clock - last;
                if measured != REFERENCE_PERIOD {
                    return;
                }
                run.measured_period_ticks = Some(measured);
            }
            run.first_pulse.get_or_insert(b.clock);
            run.last_pulse = Some(b.clock);
        }
        self.charter_inquiry.exposure = Some(run);
    }
}
