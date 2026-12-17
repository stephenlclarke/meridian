//! Live and retained beam contact with an admitted native ore fragment.
use super::World;
use crate::docking::RigidPose;
use crate::flight::{FireError, FlightView, OrdinaryWeapon, PulseShot};
use crate::mining::{OreBeamContact, OreStrike, State};
use crate::navigation::SystemId;
use crate::save::{SaveError, Writer};
use crate::traffic::SceneStage;

const INVALID: SaveError = SaveError::InvalidState("ordinary cargo beam provenance");

impl World {
    pub(in crate::flight) fn ore_laser_contact(
        &self,
        ray: RigidPose,
        range: f64,
    ) -> Option<OreBeamContact> {
        let owner = self.combat_identity()?;
        if owner.system != SystemId::AVENOR || !self.mining.has_native_releases() {
            return None;
        }
        self.mining.ore_beam(
            ray,
            range,
            owner.visit,
            self.state.tick,
            self.combat.physical_tick(),
            self.combat.emissions.checked_add(1)?,
        )
    }

    pub(in crate::flight) fn prepare_native_ore_strike(
        &self,
        contact: OreBeamContact,
        shot: PulseShot,
        emission: u64,
        weapon: OrdinaryWeapon,
        facing: FlightView,
        remaining: usize,
    ) -> Result<State, FireError> {
        let owner = self.combat_identity().ok_or(FireError::NoCommander)?;
        let strike = OreStrike {
            contact,
            item: shot.fitted_item_id,
            collection_count: self.mining.collections().len() as u16,
            emission,
            clock: self.combat.physical_tick(),
            visit: owner.visit,
            weapon,
            facing,
            pose: super::super::damage::mounted_pose(self.state),
            peers: self.traffic.missile_scene(
                owner.system,
                self.state.tick,
                SceneStage::Command(emission - 1),
            ),
            missiles: self.missiles.beam_scene(owner.visit),
        };
        let candidate = self
            .mining
            .prepare_ore_strike(strike)
            .map_err(|_| FireError::InvalidGeometry)?;
        let mut before = Writer::new();
        self.mining.encode(&mut before);
        let mut after = Writer::new();
        candidate.encode(&mut after);
        if after.bytes.len().saturating_sub(before.bytes.len()) > remaining {
            return Err(FireError::SequenceExhausted);
        }
        Ok(candidate)
    }

    pub(super) fn validate_ore_strike_scenes(&self) -> Result<(), SaveError> {
        let owner = self.combat_identity().ok_or(INVALID)?;
        for strike in self.mining.ore_strikes() {
            let tick = strike.tick();
            self.validate_mining_visit(
                crate::CombatIdentity {
                    system: SystemId::AVENOR,
                    visit: strike.visit,
                    ..owner
                },
                tick,
                strike.clock,
            )?;
            let ray = strike.ray().ok_or(INVALID)?;
            let point = strike.contact.point(ray);
            let data = self.station_at_visit(strike.visit).ok_or(INVALID)?;
            let distance = strike.contact.distance;
            if strike.peers.system != SystemId::AVENOR
                || strike.peers.stage != SceneStage::Command(strike.emission - 1)
                || strike.emission > self.combat.emissions
                || (tick == self.state.tick
                    && strike.pose != super::super::damage::mounted_pose(self.state))
                || data
                    .beam_block_distance(
                        data.station_pose(),
                        ray.position,
                        ray.orientation.z,
                        distance,
                    )
                    .map_err(|_| INVALID)?
                    .is_some()
                || strike
                    .peers
                    .contact(data, ray.position, ray.orientation.z, distance)
                    .is_some()
                || self
                    .mining
                    .before_emission(strike.emission)
                    .beam(ray.position, ray.orientation.z, distance)
                    .is_some()
                || !self.traffic_beam_celestial_clear(SystemId::AVENOR, tick, ray.position, point)
            {
                return Err(INVALID);
            }
            self.traffic
                .validate_missile_scene(&strike.peers, self.state.tick, data)?;
            self.missiles.validate_retained_beam(
                &self.ecm,
                super::super::missiles::RetainedBeam {
                    system: SystemId::AVENOR,
                    visit: strike.visit,
                    world_tick: tick,
                    physical_tick: strike.clock,
                    command_emission: Some(strike.emission),
                    ecm_after_scene: false,
                    ray,
                    point,
                    bodies: &strike.missiles,
                },
            )?;
        }
        Ok(())
    }
}
