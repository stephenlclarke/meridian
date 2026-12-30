use super::{
    Arc, BeamSource, INVALID, MAX_TRAFFIC_ACTORS, MAX_TRAFFIC_SHOTS, NpcPhase, OriginalStationData,
    PlayerBeamInput, PlayerTarget, Resources, RigidPose, SaveError, State, SystemId, TrafficBeam,
    TrafficError, Vec3, sub, system_index, unit,
};
const PULSE_INTERVAL: u64 = 18;
const POLICE_INTERVAL: u64 = 180;

impl TrafficBeam {
    pub(super) fn pulse_count(&self) -> usize {
        usize::from(self.prior_pulses) + 1
    }
    fn interval(&self) -> u64 {
        match self.source {
            BeamSource::Npc(id) if id.police() => POLICE_INTERVAL,
            _ => PULSE_INTERVAL,
        }
    }
    // Only exact uninterrupted runs between the same two NPCs, on the same
    // shield, can share a snapshot. Both clocks must agree across the run.
    pub(super) fn follows(&self, first: &Self) -> bool {
        let span = self.interval() * (1 + u64::from(self.prior_pulses));
        matches!(self.source, BeamSource::Npc(_))
            && self.source == first.source
            && self.victim == first.victim
            && self.front == first.front
            && self.weapon == first.weapon
            && self.local_tick.checked_sub(first.local_tick) == Some(span)
            && self.world_tick.checked_sub(first.world_tick) == Some(span)
    }
    pub(super) fn pulse_ticks(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        (0..=self.prior_pulses).rev().map(|n| {
            let delta = self.interval() * u64::from(n);
            (
                self.local_tick.saturating_sub(delta),
                self.world_tick.saturating_sub(delta),
            )
        })
    }
}

impl Resources {
    pub(super) fn advance_many(&mut self, ticks: u64) -> Result<(), TrafficError> {
        if let Some(pool) = &mut self.electrical {
            pool.advance(ticks);
        }
        let energy = (38000 - u64::from(self.energy)).min(ticks.saturating_mul(7));
        let front = (30000 - u64::from(self.front)).min(ticks.saturating_mul(3));
        let rear = (30000 - u64::from(self.rear)).min(ticks.saturating_mul(3));
        let cool = u64::from(self.heat).min(ticks);
        self.energy += energy as u16;
        self.front += front as u16;
        self.rear += rear as u16;
        self.heat -= cool as u16;
        self.cooldown = u64::from(self.cooldown).saturating_sub(ticks) as u8;
        for (total, delta) in [
            (&mut self.energy_regen, energy),
            (&mut self.front_regen, front),
            (&mut self.rear_regen, rear),
            (&mut self.heat_cooled, cool),
        ] {
            *total = total
                .checked_add(delta)
                .ok_or(TrafficError::SequenceExhausted)?;
        }
        Ok(())
    }
    pub(super) fn advance(&mut self) -> Result<(), TrafficError> {
        self.advance_many(1)
    }
    pub(super) fn fire(&mut self) -> Result<(), TrafficError> {
        if self.emp_disabled() || self.energy <= 100 || self.heat > 1150 || self.cooldown != 0 {
            return Err(TrafficError::InvalidState);
        }
        self.energy -= 100;
        self.heat += 50;
        self.cooldown = PULSE_INTERVAL as u8;
        self.shots = self
            .shots
            .checked_add(1)
            .ok_or(TrafficError::SequenceExhausted)?;
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn hit(&mut self, front: bool) -> Result<(), TrafficError> {
        self.hit_damage(front, 1500)
    }
    pub(super) fn hit_damage(
        &mut self,
        front: bool,
        incoming_damage: u16,
    ) -> Result<(), TrafficError> {
        let shield = if front {
            &mut self.front
        } else {
            &mut self.rear
        };
        let absorbed = (*shield).min(incoming_damage);
        *shield -= absorbed;
        let total = if front {
            &mut self.absorbed_front
        } else {
            &mut self.absorbed_rear
        };
        *total = total
            .checked_add(u64::from(absorbed))
            .ok_or(TrafficError::SequenceExhausted)?;
        let remainder = incoming_damage - absorbed;
        let damage = self.energy.min(remainder);
        self.energy -= damage;
        self.hull_damage = self
            .hull_damage
            .checked_add(u64::from(damage))
            .ok_or(TrafficError::SequenceExhausted)?;
        self.overkill = self
            .overkill
            .checked_add(u64::from(remainder - damage))
            .ok_or(TrafficError::SequenceExhausted)?;
        self.incoming = self
            .incoming
            .checked_add(1)
            .ok_or(TrafficError::SequenceExhausted)?;
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn validate(self, age: u64, shots: usize, incoming: usize) -> Result<(), SaveError> {
        self.validate_with_damage(age, shots, incoming, incoming as u64 * 1500)
    }
    pub(super) fn validate_with_damage(
        self,
        age: u64,
        shots: usize,
        incoming: usize,
        beam_damage: u64,
    ) -> Result<(), SaveError> {
        if self.energy > 38_000
            || self.front > 30_000
            || self.rear > 30_000
            || self.heat > 1200
            || self.cooldown > 18
            || usize::from(self.shots) != shots
            || usize::from(self.incoming) != incoming
            || u128::from(self.energy) + u128::from(self.shots) * 100 + u128::from(self.hull_damage)
                != 38_000 + u128::from(self.energy_regen)
            || u128::from(self.front) + u128::from(self.absorbed_front)
                != 30_000 + u128::from(self.front_regen)
            || u128::from(self.rear) + u128::from(self.absorbed_rear)
                != 30_000 + u128::from(self.rear_regen)
            || u128::from(self.heat) + u128::from(self.heat_cooled) != u128::from(self.shots) * 50
            || u128::from(self.absorbed_front)
                + u128::from(self.absorbed_rear)
                + u128::from(self.hull_damage)
                + u128::from(self.overkill)
                != u128::from(beam_damage)
                    + u128::from(self.incoming_missiles) * 16000
                    + u128::from(self.emp_absorbed)
            || u128::from(self.energy_regen) > u128::from(age) * 7
            || u128::from(self.front_regen) > u128::from(age) * 3
            || u128::from(self.rear_regen) > u128::from(age) * 3
            || self.heat_cooled > age
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl State {
    pub(super) fn fire_npc_beams(
        &mut self,
        system: SystemId,
        data: &OriginalStationData,
        player: RigidPose,
        world_tick: u64,
        beam_clear: &dyn Fn(Vec3, Vec3, f64) -> bool,
        (player_target, response): (Option<PlayerTarget>, super::security::Response),
    ) -> Result<(), TrafficError> {
        let Some(si) = system_index(system) else {
            return Ok(());
        };
        for index in 0..MAX_TRAFFIC_ACTORS {
            if self.receipt_count() >= MAX_TRAFFIC_SHOTS {
                break;
            }
            let Some(actor) = self.actors[index].filter(|a| {
                a.id.system == system
                    && (a.id.slot() == 2 || a.id.police())
                    && a.phase == NpcPhase::Hunting
                    && !a.resources.emp_disabled()
                    && a.resources.cooldown == 0
                    && a.resources.energy > 100
                    && a.resources.heat <= 1150
            }) else {
                continue;
            };
            // Paced police salvos leave room for evasion and normal traffic.
            if actor.id.police()
                && (self
                    .player_hits
                    .iter()
                    .rev()
                    .find(|h| h.attacker == actor.id)
                    .is_some_and(|h| world_tick.saturating_sub(h.world_tick) < POLICE_INTERVAL)
                    || self
                        .shots
                        .iter()
                        .rev()
                        .find(|h| h.source == BeamSource::Npc(actor.id))
                        .is_some_and(|h| world_tick.saturating_sub(h.world_tick) < POLICE_INTERVAL))
            {
                continue;
            }
            if let Some(target) = player_target
                && if actor.id.police() {
                    response.player && actor.resources.energy >= 9500
                } else {
                    self.player_goal(actor, player.position, target).is_some()
                }
            {
                self.fire_at_player(
                    index,
                    actor,
                    super::player_hits::PlayerEmission {
                        data,
                        player,
                        target,
                        world_tick,
                        beam_clear,
                    },
                )?;
                continue;
            }
            if actor.id.police() && !response.pirate {
                continue;
            }
            let Some(target) = super::motion::target(actor, &self.actors) else {
                continue;
            };
            let direction = actor.pose().orientation.z;
            let Some(point) = target
                .id
                .geometry(data)
                .ok_or(TrafficError::InvalidState)?
                .player_planar_aimpoint(target.pose(), actor.position)
                .map_err(|_| TrafficError::InvalidState)?
            else {
                continue;
            };
            let delta = sub(point, actor.position);
            if unit(delta).is_none_or(|aim| aim.dot(direction) < 0.995) {
                continue;
            }
            let Some(contact) = self
                .beam_except(
                    data,
                    system,
                    actor.position,
                    direction,
                    6000.0,
                    Some(actor.id),
                )
                .filter(|c| c.id == target.id)
            else {
                continue;
            };
            let station = data
                .beam_block_distance(data.station_pose(), actor.position, direction, 6000.0)
                .map_err(|_| TrafficError::InvalidState)?;
            let player_hit = data
                .player_beam_distance(player, actor.position, direction, 6000.0)
                .map_err(|_| TrafficError::InvalidState)?;
            if station.is_some_and(|d| d <= contact.distance)
                || player_hit.is_some_and(|d| d <= contact.distance)
                || !beam_clear(actor.position, direction, contact.distance)
            {
                continue;
            }
            let front = target
                .pose()
                .orientation
                .z
                .dot(sub(actor.position, target.position))
                >= 0.0;
            let beam = TrafficBeam {
                prior_pulses: 0,
                mounted_pose: None,
                weapon: crate::flight::OrdinaryWeapon::FrontPulseLaser,
                source: BeamSource::Npc(actor.id),
                victim: target.id,
                world_tick,
                local_tick: self.clocks[si],
                origin: actor.position,
                direction,
                point: contact.point,
                victim_pose: target.pose(),
                front,
            };
            let mut attacker = actor;
            attacker.resources.fire()?;
            self.actors[index] = Some(attacker);
            self.apply_hit(beam)?;
        }
        Ok(())
    }
    pub(crate) fn retains_player_hit(&self, id: super::NpcId) -> bool {
        self.actor_index(id)
            .and_then(|i| self.actors[i])
            .is_some_and(|actor| actor.phase != NpcPhase::Destroyed)
    }

    pub(crate) fn prepare_player_hit(
        &self,
        data: &OriginalStationData,
        input: PlayerBeamInput,
    ) -> Result<Self, TrafficError> {
        let PlayerBeamInput {
            mounted_pose,
            weapon,
            system,
            source,
            origin,
            direction,
            contact,
            world_tick,
        } = input;
        let mut next = self.clone();
        let index = next
            .actor_index(contact.id)
            .ok_or(TrafficError::InvalidState)?;
        let victim = next.actors[index].ok_or(TrafficError::InvalidState)?;
        if !self.retains_player_hit(victim.id) {
            return Ok(next);
        }
        if self.receipt_count() >= MAX_TRAFFIC_SHOTS {
            return Err(TrafficError::ReceiptCapacity);
        }
        if !weapon.is_laser()
            || !matches!(source, BeamSource::Player { .. })
            || contact.id.system != system
            || self.beam(data, system, origin, direction, 6000.0) != Some(contact)
        {
            return Err(TrafficError::InvalidState);
        }
        let i = system_index(system).ok_or(TrafficError::InvalidState)?;
        let front = victim
            .pose()
            .orientation
            .z
            .dot(sub(origin, victim.position))
            >= 0.0;
        next.apply_hit(TrafficBeam {
            prior_pulses: 0,
            mounted_pose,
            weapon,
            source,
            victim: contact.id,
            world_tick,
            local_tick: self.clocks[i],
            origin,
            direction,
            point: contact.point,
            victim_pose: victim.pose(),
            front,
        })?;
        Ok(next)
    }
    fn record_pulse(shots: &mut Vec<TrafficBeam>, beam: TrafficBeam) {
        // Keep the opening contact and the latest real surface (including a
        // killing blow). Never fold player fire or skip a collision check.
        if let [.., first, last] = shots.as_mut_slice()
            && beam.follows(last)
            && last.follows(first)
        {
            *last = TrafficBeam {
                prior_pulses: last.prior_pulses + 1 + beam.prior_pulses,
                ..beam
            };
        } else {
            shots.push(beam);
        }
    }

    /// Fold recorded contacts only after validating all their original geometry.
    pub(crate) fn compact_volleys(&mut self) {
        if self.shots.len() < 3 {
            return;
        }
        let mut compact = Vec::with_capacity(self.shots.len());
        for beam in self.shots.iter().copied() {
            Self::record_pulse(&mut compact, beam);
        }
        self.shots = Arc::new(compact);
    }

    fn apply_hit(&mut self, beam: TrafficBeam) -> Result<(), TrafficError> {
        if self.receipt_count() >= MAX_TRAFFIC_SHOTS {
            return Err(TrafficError::ReceiptCapacity);
        }
        let index = self
            .actor_index(beam.victim)
            .ok_or(TrafficError::InvalidState)?;
        let mut actor = self.actors[index].ok_or(TrafficError::InvalidState)?;
        if !actor.airborne() {
            return Err(TrafficError::InvalidState);
        }
        actor
            .resources
            .hit_damage(beam.front, beam.weapon.damage_hundredths())?;
        if let BeamSource::Npc(id) = beam.source {
            actor.aggressor = Some(id);
        }
        if actor.resources.energy == 0 {
            actor.phase = NpcPhase::Destroyed;
            actor.speed = 0.0;
        }
        self.actors[index] = Some(actor);
        Self::record_pulse(Arc::make_mut(&mut self.shots), beam);
        // This is still the staged traffic turn; a death with paid goods needs its own
        // matching terminal contact before the outer World can publish it.
        self.validate_terminal_manifest(actor)
            .map_err(|_| TrafficError::InvalidState)
    }
}

#[cfg(test)]
mod weapon_tests {
    use super::super::Resources;
    use crate::OrdinaryWeapon;
    fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
        value.unwrap_or_else(|error| panic!("{error:?}"))
    }
    #[test]
    fn source_laser_profiles_debit_real_facing_shields_and_conserve_different_incoming_damage() {
        // Reducer component vectors only; this grants no Military/Naval ownership or contact.
        for (weapon, shield) in [
            (OrdinaryWeapon::FrontPulseLaser, 28500),
            (OrdinaryWeapon::FrontMiningLaser, 25000),
            (OrdinaryWeapon::FrontBeamLaser, 28500),
            (OrdinaryWeapon::FrontMilitaryLaser, 27700),
            (OrdinaryWeapon::FrontNavalLaser, 23600),
        ] {
            let mut resources = Resources::fresh();
            ok(resources.hit_damage(true, weapon.damage_hundredths()));
            assert_eq!(
                (resources.front, resources.rear, resources.energy),
                (shield, 30000, 38000)
            );
            ok(resources.validate_with_damage(0, 0, 1, u64::from(weapon.damage_hundredths())));
        }
        let mut resources = Resources::fresh();
        for _ in 0..8 {
            ok(resources.hit_damage(true, 6400));
        }
        assert_eq!(
            (resources.front, resources.rear, resources.energy),
            (0, 30000, 16800)
        );
        assert_eq!(
            (
                resources.incoming,
                resources.hull_damage,
                resources.overkill
            ),
            (8, 21200, 0)
        );
        ok(resources.validate_with_damage(0, 0, 8, 51200));
        assert!(resources.validate_with_damage(0, 0, 8, 12000).is_err());
    }
}
