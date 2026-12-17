//! Ordinary cargo bodies enter the scene on a clear, accepted physical tick.
use super::{FlightMode, World, flight_pose};
use crate::docking::Vec3;
use crate::mining::{Admission, MAX_LIVE_ORE, OreGeometry, State};
use crate::navigation::SystemId;
use crate::save::SaveError;
use crate::traffic::SceneStage;

const INVALID: SaveError = SaveError::InvalidState("ordinary cargo fragment scene");
const CARGO_RADIUS: f64 = 48.0;

impl World {
    pub(in crate::flight) fn admit_mined_ore(&mut self) {
        if !self.mining.has_native_releases()
            || self.state.mode != FlightMode::Flight
            || self.state.motion_refusal.is_some()
            || self.npc_missile_protected()
        {
            return;
        }
        let Some(owner) = self.combat_identity() else {
            return;
        };
        if owner.system != SystemId::AVENOR
            || self
                .navigation
                .is_none_or(|nav| nav.snapshot(0).travel.is_some())
            || !self.pulse.alive()
        {
            return;
        }
        let Some(player) = flight_pose(self.state.position, self.state.orientation) else {
            return;
        };
        let tick = self.state.tick;
        let physical_tick = self.combat.physical_tick();
        let mut admission = Admission {
            owner,
            physical_tick,
            player,
            peers: self.traffic.missile_scene(
                owner.system,
                tick,
                SceneStage::Command(self.combat.emissions),
            ),
            fragments: Vec::new(),
        };
        let mut occupied: Vec<_> = self
            .mining
            .physical_ore_at(tick, physical_tick, owner.visit)
            .filter(|ore| ore.geometry == OreGeometry::Native)
            .map(|ore| ore.position)
            .collect();
        let peer_count = admission.peers.bodies.len()
            + self
                .mining
                .bodies()
                .iter()
                .filter(|body| body.remaining_energy > 0.0)
                .count()
            + self
                .missile_projectiles()
                .filter(|missile| missile.ended.is_none())
                .count();
        let limit = MAX_LIVE_ORE.min(128usize.saturating_sub(peer_count + 12));
        for ore in self
            .mining
            .pending_ore_at(tick.saturating_sub(1), physical_tick)
        {
            if occupied.len() >= limit {
                break;
            }
            if ore.geometry != OreGeometry::Native
                || self
                    .mining
                    .admitted_at(ore.id, tick, physical_tick, Some(owner.visit))
                || !self.mined_ore_spawn_clear(&self.mining, &admission, ore.position, &occupied)
            {
                continue;
            }
            occupied.push(ore.position);
            admission.fragments.push(ore.id);
        }
        if admission.fragments.is_empty() {
            return;
        }
        let mut candidate = self.mining.clone();
        if candidate.add_admission(admission).is_ok()
            && self.check_mining_capacity(&candidate, &self.damage).is_ok()
        {
            self.mining = candidate;
        }
    }

    pub(super) fn validate_mined_ore_admissions(&self) -> Result<(), SaveError> {
        for receipt in self.mining.admissions() {
            let current = self.combat_identity().ok_or(INVALID)?;
            let emission = receipt.emission().ok_or(INVALID)?;
            let tick = receipt.tick();
            if receipt.owner.owner != current.owner
                || receipt.owner.hull != current.hull
                || receipt.owner.visit > current.visit
                || emission > self.combat.emissions
                || (tick == self.state.tick
                    && (self.state.mode != FlightMode::Flight
                        || self.state.motion_refusal.is_some()
                        || flight_pose(self.state.position, self.state.orientation)
                            != Some(receipt.player)))
            {
                return Err(INVALID);
            }
            self.validate_mining_visit(receipt.owner, tick, receipt.physical_tick)?;
            let data = self.station_at_visit(receipt.owner.visit).ok_or(INVALID)?;
            self.traffic
                .validate_missile_scene(&receipt.peers, self.state.tick, data)?;
            let opening = self.mining.at_step(tick);
            let mut occupied: Vec<_> = opening
                .physical_ore_at(tick - 1, receipt.physical_tick, receipt.owner.visit)
                .filter(|ore| ore.geometry == OreGeometry::Native)
                .map(|ore| ore.position)
                .collect();
            for id in &receipt.fragments {
                let ore = self
                    .mining
                    .fragment_at(*id, receipt.physical_tick)
                    .ok_or(INVALID)?;
                if !self.mined_ore_spawn_clear(&opening, receipt, ore.position, &occupied) {
                    return Err(INVALID);
                }
                occupied.push(ore.position);
            }
        }
        Ok(())
    }

    fn mined_ore_spawn_clear(
        &self,
        mining: &State,
        receipt: &Admission,
        position: Vec3,
        occupied: &[Vec3],
    ) -> bool {
        let Some(data) = self.station_at_visit(receipt.owner.visit) else {
            return false;
        };
        let clear = |other: Vec3, radius: f64| {
            let d = Vec3::new(
                position.x - other.x,
                position.y - other.y,
                position.z - other.z,
            );
            d.dot(d) > (radius + CARGO_RADIUS).powi(2)
        };
        if !data.translating_ore_spawn_clear(position)
            || !clear(receipt.player.position, data.player_clearance_radius())
            || receipt.peers.bodies.iter().any(|body| {
                !clear(
                    body.pose.position,
                    data.npc_geometry().player_clearance_radius(),
                )
            })
            || occupied.iter().any(|other| !clear(*other, CARGO_RADIUS))
            || mining.bodies().into_iter().any(|body| {
                body.remaining_energy > 0.0 && !clear(body.position, body.bounding_radius())
            })
        {
            return false;
        }
        let Some(system) = self
            .navigation_catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.system(receipt.owner.system).ok())
        else {
            return false;
        };
        let scene = crate::celestial::scene(
            system,
            receipt.owner.visit,
            receipt.tick(),
            data.station_pose().pose.position,
        );
        let point = [position.x as f32, position.y as f32, position.z as f32];
        ![scene.planet, scene.sun]
            .into_iter()
            .any(|body| body.blocks_motion(point, point, CARGO_RADIUS))
    }
}
