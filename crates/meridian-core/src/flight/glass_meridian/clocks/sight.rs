//! The two measured endpoints retain the commander, missiles and actual Renas traffic.
use super::{ClockLineage, World};
use crate::{
    docking::{RigidPose, Vec3},
    flight::{flight_reception::Sample, practice::RecordedPose},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    traffic::{MissileScene, SceneStage},
};

const INVALID: SaveError = SaveError::InvalidState("Glass Meridian clock sight");

#[derive(Clone, Debug)]
pub(in crate::flight) struct Sight {
    pub(super) flight: Sample,
    traffic: MissileScene,
}
impl Sight {
    pub(super) fn capture(world: &World, visit: u64) -> Option<Self> {
        Some(Self {
            flight: world.flight_reception_sample(visit)?,
            traffic: world.traffic.missile_scene(
                SystemId::RENAS,
                world.state.tick,
                SceneStage::Command(world.combat.emissions),
            ),
        })
    }
    pub(super) fn emission(&self) -> Option<u64> {
        match self.traffic.stage {
            SceneStage::Command(e) => Some(e),
            _ => None,
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        self.flight.encode(w, crate::save::SAVE_VERSION);
        self.traffic.encode(w);
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            flight: Sample::decode(r, crate::save::SAVE_VERSION)?,
            traffic: MissileScene::decode(r)?,
        })
    }
    pub(super) fn ray(
        &self,
        world: &World,
        tick: u64,
        visit: u64,
        end: bool,
    ) -> Result<RigidPose, SaveError> {
        crate::flight::persistence::validate_flight(world, &self.flight.flight)?;
        let data = world.station_data.as_ref().ok_or(INVALID)?;
        if self.flight.visit != visit
            || self.flight.flight.tick != tick
            || self.flight.flight.mode != crate::FlightMode::Flight
            || self.flight.flight.motion_refusal.is_some()
            || self.traffic.world_tick != tick
            || self.traffic.system != SystemId::RENAS
            || !matches!(self.traffic.stage, SceneStage::Command(e) if e<=world.combat.emissions)
            || !world.flight_sample_bodies_valid(self.flight, end)
        {
            return Err(INVALID);
        }
        world
            .traffic
            .validate_missile_scene(&self.traffic, world.state.tick, data)?;
        RecordedPose::from_snapshot(self.flight.flight).checked_pose_at(tick, world.state)
    }
    pub(super) fn clock_first(
        &self,
        world: &World,
        lineage: ClockLineage,
        generation: u8,
        ray: RigidPose,
        range: f64,
    ) -> Result<bool, SaveError> {
        let visit = self.flight.visit;
        let tick = self.flight.flight.tick;
        let emission = self.emission().ok_or(INVALID)?;
        let p = world.glass_meridian.ok_or(INVALID)?;
        if world
            .glass_hits
            .generation_at(world, lineage, tick, emission)
            != Some(generation)
        {
            return Ok(false);
        }
        let stock = [
            world.outlook_stock_at(tick, visit, emission),
            world.survey_stock_at(tick, visit, emission),
        ];
        for (revision, energies) in stock.into_iter().flatten() {
            for (ordinal, energy) in energies.into_iter().enumerate() {
                let pose = crate::flight::modular::outlook::marker_pose(ordinal);
                if energy > 0
                    && crate::orbital_observation::marker_surface_distance_up_to(ray, pose, range)
                        .is_some_and(|d| {
                            d < range
                                || (d == range
                                    && (revision, ordinal) <= (p.revision(), lineage as usize))
                        })
                {
                    return Ok(false);
                }
            }
        }
        let other = match lineage {
            ClockLineage::Clinic => ClockLineage::Freight,
            ClockLineage::Freight => ClockLineage::Clinic,
        };
        let station = world
            .station_data
            .as_ref()
            .ok_or(INVALID)?
            .station_pose()
            .model_pose()
            .map_err(|_| INVALID)?;
        if world
            .glass_hits
            .generation_at(world, other, tick, emission)
            .is_some()
            && crate::orbital_observation::marker_surface_distance_up_to(
                ray,
                other.station_relative_pose(station),
                range,
            )
            .is_some_and(|d| d < range)
        {
            return Ok(false);
        }
        self.unobstructed(world, ray, range)
    }
    pub(super) fn unobstructed(
        &self,
        world: &World,
        ray: RigidPose,
        range: f64,
    ) -> Result<bool, SaveError> {
        let data = world.station_data.as_ref().ok_or(INVALID)?;
        let origin = ray.position;
        let d = ray.orientation.z;
        let end = Vec3::new(
            origin.x + d.x * range,
            origin.y + d.y * range,
            origin.z + d.z * range,
        );
        let visit = self.flight.visit;
        let tick = self.flight.flight.tick;
        let mule = world
            .historic_renas_mule_collider(SystemId::RENAS, visit)
            .map_err(|_| INVALID)?;
        if let Some(mule) = mule
            && mule
                .source
                .ray_contact(mule.pose, origin, d, range)
                .map_err(|_| INVALID)?
                .lower_bound()
                .is_some_and(|n| n <= range)
        {
            return Ok(false);
        }
        Ok(data
            .beam_block_distance(data.station_pose(), origin, d, range)
            .map_err(|_| INVALID)?
            .is_none()
            && self.traffic.contact(data, origin, d, range).is_none()
            && world.sample_missiles_clear(self.flight, ray, range)
            && !world
                .practice
                .iter()
                .chain(&world.practice_history)
                .any(|p| p.flight_sight_blocked(tick, visit, ray, range, None))
            && world.traffic_beam_celestial_clear(SystemId::RENAS, tick, origin, end)
            && world.mining_segment_at_step(SystemId::RENAS, tick, origin, end, 0.0))
    }
}
