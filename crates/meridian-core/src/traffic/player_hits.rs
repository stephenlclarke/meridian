//! Separate NPC -> player identity, native contact and retained scene evidence.
use super::{
    Actor, Arc, BeamSource, INVALID, MAX_TRAFFIC_ACTORS, NpcPhase, NpcPlayerHit,
    OriginalStationData, PlayerTarget, RigidPose, SaveError, SceneStage, State, TrafficBeam,
    TrafficError, Vec3, add, finite, length, scale, sub, system_index, unit,
};
pub(super) struct PlayerEmission<'a> {
    pub(super) data: &'a OriginalStationData,
    pub(super) player: RigidPose,
    pub(super) target: PlayerTarget,
    pub(super) world_tick: u64,
    pub(super) beam_clear: &'a dyn Fn(Vec3, Vec3, f64) -> bool,
}

impl NpcPlayerHit {
    pub(super) fn ordered_after(&self, prior: &Self) -> bool {
        if self.world_tick != prior.world_tick {
            return self.world_tick > prior.world_tick && self.physical_tick > prior.physical_tick;
        }
        self.physical_tick == prior.physical_tick
            && self.visit == prior.visit
            && self.player_hull == prior.player_hull
            && self.attacker.system == prior.attacker.system
            && self.local_tick == prior.local_tick
            && self.player_pose == prior.player_pose
            && self.missiles == prior.missiles
    }
}
impl State {
    pub(super) fn validate_resource_replay(&self, actor: Actor) -> Result<(), SaveError> {
        let expected = self.resources_at(
            actor,
            actor.resource_clock,
            u64::MAX,
            SceneStage::Command(u64::MAX),
        )?;
        if expected != actor.resources {
            return Err(INVALID);
        }
        Ok(())
    }
    pub(crate) fn beam_receipts(&self) -> &[TrafficBeam] {
        &self.shots
    }
    pub(crate) fn player_hits(&self) -> &super::PlayerHits {
        &self.player_hits
    }
    pub(crate) fn bind_player_hit_scene(
        &mut self,
        first: usize,
        missiles: Vec<(crate::ProjectileId, RigidPose)>,
    ) {
        if self.player_hits.len() == first {
            return;
        }
        let missiles = Arc::new(missiles);
        for index in first..self.player_hits.len() {
            let Some(hit) = self.player_hits.get_mut(index) else {
                break;
            };
            self.scene_bodies = self.scene_bodies - hit.missiles.len() + missiles.len();
            hit.missiles = missiles.clone();
        }
    }
    pub(crate) fn receipt_count(&self) -> usize {
        self.expanded_pulses + self.player_hits.len() + self.missile_hits.len()
    }
    pub(crate) fn added_beams_since(&self, old: &Self) -> bool {
        self.shots.last() != old.shots.last() || self.player_hits.len() > old.player_hits.len()
    }
    pub(crate) fn proof_grows_from(&self, old: &Self) -> bool {
        (self.extended_encoding() && !old.extended_encoding())
            || self.added_beams_since(old)
            || self.missile_hits.len() > old.missile_hits.len()
            || self.emp_events.len() > old.emp_events.len()
            || self.actors.iter().zip(&old.actors).any(|(a, b)| {
                (a.is_some() && b.is_none())
                    || a.is_some_and(|a| a.berth.is_some()) && b.is_some_and(|b| b.berth.is_none())
            })
    }
    pub(super) fn player_goal(
        &self,
        actor: Actor,
        player: Vec3,
        target: PlayerTarget,
    ) -> Option<Vec3> {
        Self::player_goal_in(
            actor,
            &self.actors,
            player,
            target,
            &self.shots,
            self.missile_hits
                .iter()
                .any(|h| h.victim == actor.id && h.origin.owner.hull == target.hull),
        )
    }
    pub(super) fn player_goal_in(
        actor: Actor,
        actors: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
        player: Vec3,
        target: PlayerTarget,
        shots: &[TrafficBeam],
        missile_aggression: bool,
    ) -> Option<Vec3> {
        if (actor.id.slot() != 2 && !actor.id.police())
            || actor.phase != NpcPhase::Hunting
            || actor.resources.emp_disabled()
            || actor.resources.energy < 9500
            || length(sub(player, actor.position)) > 12000.0
        {
            return None;
        }
        if actor.id.police() {
            return missile_aggression.then_some(player);
        }
        let retaliating = missile_aggression
            || shots.iter().any(|s| {
                s.victim == actor.id
                    && matches!(s.source, BeamSource::Player { hull, .. } if hull == target.hull)
            });
        let closer = super::motion::target(actor, actors).is_none_or(|trader| {
            length(sub(player, actor.position)) < length(sub(trader.position, actor.position))
        });
        (retaliating || (target.cargo && closer)).then_some(player)
    }
    pub(super) fn fire_at_player(
        &mut self,
        index: usize,
        mut actor: Actor,
        emission: PlayerEmission<'_>,
    ) -> Result<(), TrafficError> {
        let PlayerEmission {
            data,
            player,
            target,
            world_tick,
            beam_clear,
        } = emission;
        let ray = actor.pose();
        let Some(point) = data
            .player_planar_aimpoint(player, ray.position)
            .map_err(|_| TrafficError::InvalidState)?
        else {
            return Ok(());
        };
        if unit(sub(point, ray.position)).is_none_or(|aim| aim.dot(ray.orientation.z) < 0.995) {
            return Ok(());
        }
        let Some(distance) = data
            .player_beam_distance(player, ray.position, ray.orientation.z, 6000.0)
            .map_err(|_| TrafficError::InvalidState)?
        else {
            return Ok(());
        };
        if data
            .beam_block_distance(data.station_pose(), ray.position, ray.orientation.z, 6000.0)
            .map_err(|_| TrafficError::InvalidState)?
            .is_some_and(|d| d <= distance)
            || self
                .beam_except(
                    data,
                    actor.id.system,
                    ray.position,
                    ray.orientation.z,
                    6000.0,
                    Some(actor.id),
                )
                .is_some_and(|c| c.distance <= distance)
            || !beam_clear(ray.position, ray.orientation.z, distance)
        {
            return Ok(());
        }
        let hit = NpcPlayerHit {
            attacker: actor.id,
            player_hull: target.hull,
            visit: target.visit,
            world_tick,
            physical_tick: target.physical_tick,
            local_tick: self.clocks
                [system_index(actor.id.system).ok_or(TrafficError::InvalidState)?],
            source_pose: ray,
            player_pose: player,
            point: add(ray.position, scale(ray.orientation.z, distance)),
            front: player.orientation.z.dot(sub(ray.position, player.position)) >= 0.0,
            peers: Box::new(self.actors.map(|a| {
                a.filter(|a| a.solid() && a.id.system == actor.id.system && a.id != actor.id)
                    .map(|a| (a.id, a.pose()))
            })),
            missiles: Arc::new(Vec::new()),
        };
        actor.resources.fire()?;
        self.actors[index] = Some(actor);
        self.scene_bodies += hit.peers.iter().flatten().count();
        self.player_hits.push(hit);
        Ok(())
    }
    pub(super) fn validate_player_hits(
        &self,
        world_tick: u64,
        scene: &OriginalStationData,
        issue_berth: Option<u64>,
    ) -> Result<(), SaveError> {
        let mut previous = None;
        let mut last_emission = [None; MAX_TRAFFIC_ACTORS];
        for hit in self.player_hits.iter() {
            let data = scene.player_geometry_at(hit.visit, issue_berth);
            let index = self.actor_index(hit.attacker).ok_or(INVALID)?;
            // Several fighters can hit on one tick, but a given laser can
            // contribute only one physical contact on that tick.
            if previous.is_some_and(|prior| !hit.ordered_after(prior))
                || last_emission[index].replace(hit.world_tick) == Some(hit.world_tick)
            {
                return Err(INVALID);
            }
            let actor = self.actors[index].ok_or(INVALID)?;
            let si = system_index(hit.attacker.system).ok_or(INVALID)?;
            let ray = hit.source_pose;
            if (hit.attacker.slot() != 2 && !hit.attacker.police())
                || hit.player_hull != self.seed.checked_add(1).ok_or(INVALID)?
                || hit.visit < 2
                || hit.world_tick < actor.born_world_tick
                || hit.world_tick > world_tick
                || hit.physical_tick == 0
                || hit.physical_tick > hit.world_tick
                || hit.local_tick < actor.birth_clock
                || hit.local_tick > self.clocks[si]
                || hit.local_tick > hit.physical_tick
                || (hit.world_tick == world_tick && actor.pose() != hit.source_pose)
                || !ray.orientation.is_valid_rotation()
                || !hit.player_pose.orientation.is_valid_rotation()
                || !finite(ray.position)
                || !finite(hit.player_pose.position)
                || !finite(hit.point)
                || data
                    .player_planar_aimpoint(hit.player_pose, ray.position)
                    .map_err(|_| INVALID)?
                    .and_then(|point| unit(sub(point, ray.position)))
                    .is_none_or(|aim| aim.dot(ray.orientation.z) < 0.995)
            {
                return Err(INVALID);
            }
            let distance = data
                .player_beam_distance(hit.player_pose, ray.position, ray.orientation.z, 6000.0)
                .map_err(|_| INVALID)?
                .ok_or(INVALID)?;
            if length(sub(
                add(ray.position, scale(ray.orientation.z, distance)),
                hit.point,
            )) > 1e-6
                || hit.front
                    != (hit
                        .player_pose
                        .orientation
                        .z
                        .dot(sub(ray.position, hit.player_pose.position))
                        >= 0.0)
                || data
                    .beam_block_distance(
                        data.station_pose(),
                        ray.position,
                        ray.orientation.z,
                        6000.0,
                    )
                    .map_err(|_| INVALID)?
                    .is_some_and(|d| d <= distance)
            {
                return Err(INVALID);
            }
            for (slot, peer) in hit.peers.iter().enumerate() {
                if let Some((id, pose)) = peer {
                    if *id == hit.attacker
                        || id.system != hit.attacker.system
                        || self.actor_index(*id) != Some(slot)
                        || !finite(pose.position)
                        || !pose.orientation.is_valid_rotation()
                        || id
                            .geometry(scene)
                            .ok_or(INVALID)?
                            .player_beam_distance(*pose, ray.position, ray.orientation.z, 6000.0)
                            .map_err(|_| INVALID)?
                            .is_some_and(|d| d <= distance)
                    {
                        return Err(INVALID);
                    }
                } else if self.actors[slot].is_some_and(|a| {
                    a.id != hit.attacker
                        && a.id.system == hit.attacker.system
                        && a.born_world_tick <= hit.world_tick
                        && a.sold_world_tick.is_none_or(|t| t > hit.world_tick)
                }) {
                    return Err(INVALID);
                }
            }
            previous = Some(hit);
        }
        Ok(())
    }
}

#[test]
fn first_lareria_clock_requires_new_save_budget() {
    let old = State::fresh(2);
    let mut next = old.clone();
    next.clocks[2] = 1;
    assert!(next.proof_grows_from(&old));
    let size = |s: &State| {
        let mut w = crate::save::Writer::new();
        s.encode(&mut w);
        w.bytes.len()
    };
    assert_eq!(size(&next) - size(&old), 8 + MAX_TRAFFIC_ACTORS - 4);
    assert_eq!(next.reserved_bytes(), old.reserved_bytes());
    assert!(size(&next) <= old.reserved_bytes());
    assert!(!next.proof_grows_from(&next));
}
