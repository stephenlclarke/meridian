use super::{
    Actor, Arc, Basis3, BeamSource, BerthReceipt, CAPITAL, CommodityId, INVALID,
    MAX_TRAFFIC_ACTORS, NpcId, NpcMissileHit, NpcPhase, NpcPlayerHit, OriginalStationData,
    Resources, RigidPose, SaveError, State, StationMarkets, SystemId, TrafficBeam, Vec3, add,
    finite, length, manifest, pirate_present, pose, scale, site, sub, system_index,
};
use crate::save::{Reader, Writer};
// Bound allocation for resource replay independently of the compressed file length.
const MAX_REPLAY_PULSES: usize = 1 << 19;
impl State {
    /// Failure-only evidence from the same read-only guards as validate; never repairs state.
    #[cfg(test)]
    pub(crate) fn validation_failure_evidence(
        &self,
        seed: u64,
        world_tick: u64,
        player_emissions: u64,
        data: &OriginalStationData,
        markets: &StationMarkets,
    ) -> String {
        let actors: Vec<_> = self
            .actors
            .iter()
            .enumerate()
            .filter_map(|(index, actor)| {
                let actor = (*actor)?;
                Some((
                    index,
                    self.validate_identity(actor, index, seed, world_tick, data),
                    Self::validate_economy(actor, seed, world_tick, markets),
                    self.validate_resources(actor),
                    self.validate_terminal_manifest(actor),
                    self.resources_at(
                        actor,
                        actor.resource_clock,
                        u64::MAX,
                        super::SceneStage::Command(u64::MAX),
                    ),
                ))
            })
            .collect();
        format!(
            "traffic failure evidence: seed={seed} world_tick={world_tick} player_emissions={player_emissions}; whole={:?}; actors (slot, identity, economy, resources, terminal_manifest, replay_expected)={actors:#?}; separation={:?}; shots={:?}; player_hits={:?}; missile_resource_replay={:?}; actual_state={self:#?}",
            self.validate(seed, world_tick, player_emissions, data, markets),
            self.validate_separation(data),
            self.validate_shots(world_tick, player_emissions, data),
            self.validate_player_hits(world_tick, data, None),
            self.validate_missile_resource_replay(),
        )
    }
    #[cfg(test)]
    pub(crate) fn validate(
        &self,
        seed: u64,
        world_tick: u64,
        player_emissions: u64,
        data: &OriginalStationData,
        markets: &StationMarkets,
    ) -> Result<(), SaveError> {
        self.validate_with_hull_change(seed, world_tick, player_emissions, data, markets, None)
    }
    pub(crate) fn validate_with_hull_change(
        &self,
        seed: u64,
        world_tick: u64,
        player_emissions: u64,
        data: &OriginalStationData,
        markets: &StationMarkets,
        issue_berth: Option<u64>,
    ) -> Result<(), SaveError> {
        if !self.enabled {
            return if self.seed == 0
                && self.clocks == [0; 3]
                && *self.actors == [None; MAX_TRAFFIC_ACTORS]
                && self.shots.is_empty()
                && self.player_hits.is_empty()
                && self.missile_hits.is_empty()
                && self.emp_events.is_empty()
            {
                Ok(())
            } else {
                Err(INVALID)
            };
        }
        if self.seed != seed
            || seed == 0
            || self.clocks.iter().copied().map(u128::from).sum::<u128>() > u128::from(world_tick)
            || self.emp_events.len() > super::emp::MAX_EMP_EVENTS
        {
            return Err(INVALID);
        }
        for (index, a) in self.actors.iter().enumerate() {
            let Some(a) = a else {
                continue;
            };
            self.validate_identity(*a, index, seed, world_tick, data.npc_geometry())?;
            Self::validate_economy(*a, seed, world_tick, markets)?;
            self.validate_resources(*a)?;
            self.validate_terminal_manifest(*a)?;
        }
        self.validate_separation(data.npc_geometry())?;
        self.validate_shots(world_tick, player_emissions, data.npc_geometry())?;
        self.validate_player_hits(world_tick, data, issue_berth)?;
        self.validate_missile_resource_replay()
    }
    fn validate_identity(
        &self,
        a: Actor,
        index: usize,
        seed: u64,
        world_tick: u64,
        data: &OriginalStationData,
    ) -> Result<(), SaveError> {
        let si = system_index(a.id.system).ok_or(INVALID)?;
        let serial = a.id.slot();
        let expected = match serial {
            1 | 2 if si < 2 => si * 2 + usize::from(serial - 1),
            3 => 4 + si,
            4 => 7 + si,
            5..=7 => 10 + si,
            _ => return Err(INVALID),
        };
        let data = a.id.geometry(data).ok_or(INVALID)?;
        if !a.id.valid()
            || a.id.profile != seed
            || index != expected
            || a.born_world_tick == 0
            || a.born_world_tick > world_tick
            || a.birth_clock > self.clocks[si]
            || a.birth_clock
                < match serial {
                    1 => 480,
                    2 => 900,
                    5..=7 => 2700,
                    _ => 1,
                }
            || !finite(a.position)
            || [a.position.x, a.position.y, a.position.z]
                .into_iter()
                .any(|n| n.abs() > 1e12)
            || !a.yaw.is_finite()
            || a.yaw.abs() > core::f64::consts::PI + 1e-9
            || !a.speed.is_finite()
            || !(0.0..=34.3).contains(&a.speed)
            || !a.pose().orientation.is_valid_rotation()
        {
            return Err(INVALID);
        }
        if a.id.police() && a.phase == NpcPhase::Departing {
            let start = NpcId::bay_start(data);
            if a.position.x != start.x
                || a.position.y != start.y
                || a.position.z < start.z
                || a.yaw != 0.0
                || data.depth(a.pose()) >= super::security::BAY_CLEAR
            {
                return Err(INVALID);
            }
        }
        if a.sold != a.berth.is_some() {
            return Err(INVALID);
        }
        if let Some(receipt) = a.berth {
            let before = pose(receipt.before, receipt.yaw);
            if !finite(receipt.before)
                || !receipt.yaw.is_finite()
                || !receipt.speed.is_finite()
                || !(0.0..=34.3).contains(&receipt.speed)
                || !receipt.angular.is_finite()
                || !(0.0..=0.65 / 60.0 + 1e-9).contains(&receipt.angular)
                || a.speed != 0.0
                || !data.crosses_aperture(before, a.pose())
                || !data.entry_clear(before, a.pose(), receipt.speed * 18.0, 0.0, receipt.angular)
            {
                return Err(INVALID);
            }
        }
        if (a.phase == NpcPhase::Destroyed) != (a.resources.energy == 0) {
            return Err(INVALID);
        }
        if a.solid()
            && (length(sub(a.position, Vec3::new(0.0, 0.0, 16000.0)))
                <= data.player_clearance_radius() * 2.0 + 64.0
                || !data.motion_clear(a.pose(), a.pose(), 0.0))
        {
            return Err(INVALID);
        }
        Ok(())
    }
    fn validate_economy(
        a: Actor,
        seed: u64,
        world_tick: u64,
        markets: &StationMarkets,
    ) -> Result<(), SaveError> {
        let serial = a.id.slot();
        let system = a.id.system;
        if serial == 1 {
            let (id, units) = manifest(seed, system);
            let site = site(system).ok_or(INVALID)?;
            let q = markets.commodity_quote(site, id);
            let expected = CAPITAL
                .checked_sub(q.ask_tenths.checked_mul(u32::from(units)).ok_or(INVALID)?)
                .and_then(|n| {
                    n.checked_add(if a.sold {
                        q.bid_tenths * u32::from(units)
                    } else {
                        0
                    })
                })
                .ok_or(INVALID)?;
            if a.manifest != id
                || a.units != units
                || a.wallet != expected
                || a.sold != (a.phase == NpcPhase::Complete)
                || a.sold != a.sold_world_tick.is_some()
                || a.sold_world_tick
                    .is_some_and(|t| t < a.born_world_tick || t > world_tick)
                || matches!(a.phase, NpcPhase::Hunting | NpcPhase::Retreating)
            {
                return Err(INVALID);
            }
        } else if (serial == 2 && !pirate_present(seed, system))
            || a.units != 0
            || a.wallet != 0
            || a.sold
            || a.sold_world_tick.is_some()
            || a.manifest != CommodityId::Minerals
            || !(a.id.police() && a.phase == NpcPhase::Departing)
                && !matches!(
                    a.phase,
                    NpcPhase::Hunting | NpcPhase::Retreating | NpcPhase::Destroyed
                )
        {
            return Err(INVALID);
        }
        Ok(())
    }
    fn validate_resources(&self, a: Actor) -> Result<(), SaveError> {
        let system = a.id.system;
        let si = system_index(system).ok_or(INVALID)?;
        if a.aggressor.is_some_and(|id| {
            self.actor_index(id).is_none()
                || id.system != system
                || id == a.id
                || !self
                    .shots
                    .iter()
                    .any(|shot| shot.victim == a.id && shot.source == BeamSource::Npc(id))
        }) {
            return Err(INVALID);
        }
        let incoming = self
            .shots
            .iter()
            .filter(|s| s.victim == a.id)
            .map(TrafficBeam::pulse_count)
            .sum();
        let outgoing = self
            .shots
            .iter()
            .filter(|s| s.source == BeamSource::Npc(a.id))
            .map(TrafficBeam::pulse_count)
            .sum::<usize>()
            + self
                .player_hits
                .iter()
                .filter(|h| h.attacker == a.id)
                .count();
        let last_hit = self
            .shots
            .iter()
            .rfind(|s| s.victim == a.id)
            .map(|s| s.local_tick)
            .into_iter()
            .chain(
                self.missile_hits
                    .iter()
                    .filter(|h| h.victim == a.id)
                    .map(|h| h.local_tick),
            )
            .max();
        let end = a.resource_clock;
        if end < a.birth_clock
            || end > self.clocks[si]
            || (a.airborne() && end != self.clocks[si])
            || (a.phase == NpcPhase::Destroyed && Some(end) != last_hit)
        {
            return Err(INVALID);
        }
        let age = end
            .checked_sub(a.birth_clock)
            .and_then(|v| v.checked_add(1))
            .ok_or(INVALID)?;
        a.resources.validate_with_damage(
            age,
            outgoing,
            incoming,
            self.shots
                .iter()
                .filter(|shot| shot.victim == a.id)
                .map(|shot| u64::from(shot.weapon.damage_hundredths()) * shot.pulse_count() as u64)
                .sum(),
        )?;
        if usize::from(a.resources.incoming_missiles)
            != self
                .missile_hits
                .iter()
                .filter(|h| h.victim == a.id)
                .count()
        {
            return Err(INVALID);
        }
        let mut outgoing_ticks: Vec<_> = self
            .shots
            .iter()
            .filter(|s| s.source == BeamSource::Npc(a.id))
            .flat_map(|s| s.pulse_ticks().map(|(tick, _)| tick))
            .chain(
                self.player_hits
                    .iter()
                    .filter(|h| h.attacker == a.id)
                    .map(|h| h.local_tick),
            )
            .collect();
        outgoing_ticks.sort_unstable();
        if outgoing_ticks
            .windows(2)
            .any(|w| w[0].checked_add(18).is_none_or(|ready| w[1] < ready))
        {
            return Err(INVALID);
        }
        let expected = outgoing_ticks.last().map_or(0, |tick| {
            18_u64.saturating_sub(end.saturating_sub(*tick)) as u8
        });
        if a.resources.cooldown != expected {
            return Err(INVALID);
        }
        Ok(())
    }
    fn validate_separation(&self, data: &OriginalStationData) -> Result<(), SaveError> {
        for (index, a) in self.actors.iter().enumerate() {
            let Some(a) = a.filter(|a| a.solid()) else {
                continue;
            };
            if self.actors.iter().skip(index + 1).flatten().any(|b| {
                b.solid()
                    && b.id.system == a.id.system
                    && length(sub(a.position, b.position))
                        <= a.id.radius(data) + b.id.radius(data) + 1.0
            }) {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    fn validate_shots(
        &self,
        world_tick: u64,
        player_emissions: u64,
        data: &OriginalStationData,
    ) -> Result<(), SaveError> {
        let mut player_emission = 0;
        let mut prior_world = 0;
        let mut last_npc = [None; MAX_TRAFFIC_ACTORS];
        for (index, shot) in self.shots.iter().enumerate() {
            if shot.prior_pulses != 0 && (index == 0 || !shot.follows(&self.shots[index - 1])) {
                return Err(INVALID);
            }
            if !shot.weapon.is_laser()
                || (matches!(shot.source, BeamSource::Npc(_))
                    && shot.weapon != crate::flight::OrdinaryWeapon::FrontPulseLaser)
            {
                return Err(INVALID);
            }
            let si = system_index(shot.victim.system).ok_or(INVALID)?;
            let victim = self.actor_index(shot.victim).ok_or(INVALID)?;
            if shot.world_tick == 0
                || shot.world_tick > world_tick
                || shot.world_tick < prior_world
                || shot.local_tick > self.clocks[si]
                || !finite(shot.origin)
                || !finite(shot.direction)
                || !finite(shot.point)
                || (shot.direction.dot(shot.direction) - 1.0).abs() > 1e-6
                || !shot.victim_pose.orientation.is_valid_rotation()
                || !finite(shot.victim_pose.position)
            {
                return Err(INVALID);
            }
            prior_world = shot.world_tick;
            let distance = shot
                .victim
                .geometry(data)
                .ok_or(INVALID)?
                .player_beam_distance(shot.victim_pose, shot.origin, shot.direction, 6000.0)
                .map_err(|_| INVALID)?
                .ok_or(INVALID)?;
            if data
                .beam_block_distance(data.station_pose(), shot.origin, shot.direction, 6000.0)
                .map_err(|_| INVALID)?
                .is_some_and(|wall| wall <= distance)
            {
                return Err(INVALID);
            }
            if length(sub(
                add(shot.origin, scale(shot.direction, distance)),
                shot.point,
            )) > 1e-6
                || shot.front
                    != (shot
                        .victim_pose
                        .orientation
                        .z
                        .dot(sub(shot.origin, shot.victim_pose.position))
                        >= 0.0)
            {
                return Err(INVALID);
            }
            if shot.local_tick < self.actors[victim].ok_or(INVALID)?.birth_clock
                || shot.world_tick < self.actors[victim].ok_or(INVALID)?.born_world_tick
            {
                return Err(INVALID);
            }
            match shot.source {
                BeamSource::Npc(id) => {
                    let index = self.actor_index(id).ok_or(INVALID)?;
                    if !matches!((id.slot(), shot.victim.slot()), (2, 1) | (3 | 4, 2))
                        || id.system != shot.victim.system
                        || shot.local_tick < self.actors[index].ok_or(INVALID)?.birth_clock
                        || last_npc[index].is_some_and(|tick: u64| {
                            tick.checked_add(18)
                                .is_none_or(|ready| shot.local_tick < ready)
                        })
                    {
                        return Err(INVALID);
                    }
                    last_npc[index] = Some(shot.local_tick);
                }
                BeamSource::Player {
                    owner,
                    hull,
                    item,
                    emission,
                } => {
                    if owner != self.seed
                        || hull != owner.checked_add(1).ok_or(INVALID)?
                        || item == 0
                        || emission <= player_emission
                        || emission > player_emissions
                    {
                        return Err(INVALID);
                    }
                    player_emission = emission;
                }
            }
        }
        Ok(())
    }
    /// Upper bounds for the wire fields below. Charge the full actor table,
    /// three clocks, wide counters and every peer tag even before dispatch.
    /// A later birth, sale or change to extended encoding then costs nothing.
    pub(crate) fn reserved_bytes(&self) -> usize {
        const TABLE: usize = 64 + MAX_TRAFFIC_ACTORS * 320;
        const BEAM: usize = 1 + 32 + 28 + 12 + 16 + 72 + 96 + 2;
        const HIT: usize = 12 + 40 + 192 + 24 + 1 + MAX_TRAFFIC_ACTORS + 2;
        const BODY: usize = 17 + 96; // projectile or shorter actor ID and rigid pose
        // Reserve delayed impacts and recoveries before any optional fire.
        // Every retained missile needs at least a 17-byte projectile ID in
        // the ordinary save. EMP event storage has its own fixed bound.
        const MISSILES: usize = crate::save::MAX_SAVE_BYTES / 17;
        TABLE
            + self.shots.len() * BEAM
            + self.player_hits.len() * HIT
            + self.scene_bodies * BODY
            + self.missile_hits.len().max(MISSILES) * 384
            + super::emp::MAX_EMP_EVENTS * 80
    }
    pub(crate) fn replay_fits(&self) -> bool {
        self.expanded_pulses <= MAX_REPLAY_PULSES
    }
    pub(super) fn extended_encoding(&self) -> bool {
        self.enabled
            && (self.clocks[2] != 0
                || self.actors[4..].iter().any(Option::is_some)
                || self.actors.iter().flatten().any(|a| a.id.entry_is_new()))
    }
    pub(crate) fn encode(&self, w: &mut Writer) {
        let extended = self.extended_encoding();
        let slots = if extended { MAX_TRAFFIC_ACTORS } else { 4 };
        w.u8(if extended { 2 } else { u8::from(self.enabled) });
        w.u64(self.seed);
        for clock in self.clocks.into_iter().take(if extended { 3 } else { 2 }) {
            w.u64(clock);
        }
        for a in &self.actors[..slots] {
            w.option(a.as_ref(), |w, a| a.encode(w));
        }
        write_count(w, self.shots.len() as u32);
        for s in self.shots.iter() {
            s.encode(w);
        }
        write_count(w, self.player_hits.len() as u32);
        for hit in self.player_hits.iter() {
            hit.encode(w, slots);
        }
        w.u16(self.missile_hits.len() as u16);
        for hit in self.missile_hits.iter() {
            hit.encode(w);
        }
        w.u16(self.emp_events.len() as u16);
        for event in self.emp_events.iter() {
            event.encode(w);
        }
    }
    #[cfg(test)]
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Self::decode_version(r, crate::save::SAVE_VERSION)
    }
    pub(crate) fn decode_version(r: &mut Reader<'_>, version: u16) -> Result<Self, SaveError> {
        let tag = r.u8()?;
        if tag > 2 {
            return Err(INVALID);
        }
        let enabled = tag != 0;
        let slots = if tag == 2 { MAX_TRAFFIC_ACTORS } else { 4 };
        let seed = r.u64()?;
        let clocks = [r.u64()?, r.u64()?, if tag == 2 { r.u64()? } else { 0 }];
        let mut actors = Box::new([None; MAX_TRAFFIC_ACTORS]);
        for a in &mut actors[..slots] {
            *a = r.option(Actor::decode)?;
        }
        if tag != 2 && actors.iter().flatten().any(|a| a.id.entry_is_new()) {
            return Err(INVALID);
        }
        let count = read_count(r)? as usize;
        if count > MAX_REPLAY_PULSES {
            return Err(INVALID);
        }
        let mut expanded_pulses = 0;
        let mut shots = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let beam = TrafficBeam::decode(r, version)?;
            expanded_pulses += beam.pulse_count();
            if expanded_pulses > MAX_REPLAY_PULSES {
                return Err(INVALID);
            }
            shots.push(beam);
        }
        let hits = read_count(r)? as usize;
        let mut scene_bodies = 0;
        let mut player_hits = Vec::with_capacity(hits.min(1024));
        for _ in 0..hits {
            let hit = NpcPlayerHit::decode(r, slots)?;
            scene_bodies += hit.peers.iter().flatten().count() + hit.missiles.len();
            player_hits.push(hit);
        }
        let missile_count = usize::from(r.u16()?);
        let mut missile_hits = Vec::with_capacity(missile_count.min(1024));
        for _ in 0..missile_count {
            missile_hits.push(NpcMissileHit::decode(r)?);
        }
        let emp_count = usize::from(r.u16()?);
        if emp_count > super::emp::MAX_EMP_EVENTS {
            return Err(INVALID);
        }
        let mut emp_events = Vec::with_capacity(emp_count);
        for _ in 0..emp_count {
            emp_events.push(super::EmpResourceEvent::decode(r)?);
        }
        Ok(Self {
            enabled,
            seed,
            clocks,
            actors,
            expanded_pulses,
            scene_bodies,
            shots: Arc::new(shots),
            player_hits: Arc::new(player_hits),
            missile_hits: Arc::new(missile_hits),
            emp_events: Arc::new(emp_events),
        })
    }
}
impl NpcId {
    pub(crate) fn encode(self, w: &mut Writer) {
        w.u64(self.profile);
        w.u8(self.system.galaxy);
        w.u16(self.system.system);
        w.u8(self.serial);
    }
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            profile: r.u64()?,
            system: SystemId {
                galaxy: r.u8()?,
                system: r.u16()?,
            },
            serial: r.u8()?,
        })
    }
}
fn point(w: &mut Writer, v: Vec3) {
    for n in [v.x, v.y, v.z] {
        w.u64(n.to_bits());
    }
}
fn read_point(r: &mut Reader<'_>) -> Result<Vec3, SaveError> {
    Ok(Vec3::new(
        f64::from_bits(r.u64()?),
        f64::from_bits(r.u64()?),
        f64::from_bits(r.u64()?),
    ))
}
fn rigid(w: &mut Writer, p: RigidPose) {
    point(w, p.position);
    for v in [p.orientation.x, p.orientation.y, p.orientation.z] {
        point(w, v);
    }
}
fn read_rigid(r: &mut Reader<'_>) -> Result<RigidPose, SaveError> {
    Ok(RigidPose {
        position: read_point(r)?,
        orientation: Basis3 {
            x: read_point(r)?,
            y: read_point(r)?,
            z: read_point(r)?,
        },
    })
}
impl Actor {
    fn encode(self, w: &mut Writer) {
        self.id.encode(w);
        w.u8(match self.phase {
            NpcPhase::Departing => 0,
            NpcPhase::Outbound => 1,
            NpcPhase::ReturnAlign => 2,
            NpcPhase::Inbound => 3,
            NpcPhase::Complete => 4,
            NpcPhase::Hunting => 5,
            NpcPhase::Retreating => 6,
            NpcPhase::Destroyed => 7,
            NpcPhase::Approach => 8,
            NpcPhase::FinalAlign => 9,
        });
        point(w, self.position);
        w.u64(self.yaw.to_bits());
        w.u64(self.speed.to_bits());
        w.u64(self.birth_clock);
        w.u64(self.born_world_tick);
        w.option(self.sold_world_tick.as_ref(), |w, t| w.u64(*t));
        w.u8(self.manifest as u8);
        w.u8(self.units);
        w.u32(self.wallet);
        w.bool(self.sold);
        self.resources.encode(w);
        w.u64(self.resource_clock);
        w.option(self.aggressor.as_ref(), |w, id| id.encode(w));
        w.option(self.berth.as_ref(), |w, receipt| {
            point(w, receipt.before);
            for n in [receipt.yaw, receipt.speed, receipt.angular] {
                w.u64(n.to_bits());
            }
        });
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            id: NpcId::decode(r)?,
            phase: match r.u8()? {
                0 => NpcPhase::Departing,
                1 => NpcPhase::Outbound,
                2 => NpcPhase::ReturnAlign,
                3 => NpcPhase::Inbound,
                4 => NpcPhase::Complete,
                5 => NpcPhase::Hunting,
                6 => NpcPhase::Retreating,
                7 => NpcPhase::Destroyed,
                8 => NpcPhase::Approach,
                9 => NpcPhase::FinalAlign,
                _ => return Err(INVALID),
            },
            position: read_point(r)?,
            yaw: f64::from_bits(r.u64()?),
            speed: f64::from_bits(r.u64()?),
            birth_clock: r.u64()?,
            born_world_tick: r.u64()?,
            sold_world_tick: r.option(|r| r.u64())?,
            manifest: CommodityId::from_index(usize::from(r.u8()?)).ok_or(INVALID)?,
            units: r.u8()?,
            wallet: r.u32()?,
            sold: r.bool()?,
            resources: Resources::decode(r)?,
            resource_clock: r.u64()?,
            aggressor: r.option(NpcId::decode)?,
            berth: r.option(|r| {
                Ok(BerthReceipt {
                    before: read_point(r)?,
                    yaw: f64::from_bits(r.u64()?),
                    speed: f64::from_bits(r.u64()?),
                    angular: f64::from_bits(r.u64()?),
                })
            })?,
        })
    }
}
// Short journals use two bytes. The escape is followed by the full
// counter, including when a single pilot crosses 65,535 shots.
fn write_count(w: &mut Writer, n: u32) {
    if n < u32::from(u16::MAX) {
        w.u16(n as u16);
    } else {
        w.u16(u16::MAX);
        w.u32(n);
    }
}
fn read_count(r: &mut Reader<'_>) -> Result<u32, SaveError> {
    let n = r.u16()?;
    if n != u16::MAX {
        return Ok(u32::from(n));
    }
    let extended = r.u32()?;
    if extended < u32::from(n) {
        return Err(INVALID);
    }
    Ok(extended)
}

impl Resources {
    fn encode(self, w: &mut Writer) {
        for n in [self.energy, self.front, self.rear, self.heat] {
            w.u16(n);
        }
        w.u8(self.cooldown);
        write_count(w, self.shots);
        write_count(w, self.incoming);
        w.u16(self.incoming_missiles);
        for n in [
            self.energy_regen,
            self.front_regen,
            self.rear_regen,
            self.heat_cooled,
            self.absorbed_front,
            self.absorbed_rear,
            self.hull_damage,
            self.overkill,
        ] {
            w.u64(n);
        }
        w.option(self.electrical.as_ref(), |w, pool| pool.encode(w));
        w.u64(self.emp_absorbed);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            energy: r.u16()?,
            front: r.u16()?,
            rear: r.u16()?,
            heat: r.u16()?,
            cooldown: r.u8()?,
            shots: read_count(r)?,
            incoming: read_count(r)?,
            incoming_missiles: r.u16()?,
            energy_regen: r.u64()?,
            front_regen: r.u64()?,
            rear_regen: r.u64()?,
            heat_cooled: r.u64()?,
            absorbed_front: r.u64()?,
            absorbed_rear: r.u64()?,
            hull_damage: r.u64()?,
            overkill: r.u64()?,
            electrical: r.option(super::emp::Electrical::decode)?,
            emp_absorbed: r.u64()?,
        })
    }
}
impl TrafficBeam {
    fn encode(self, w: &mut Writer) {
        match self.source {
            BeamSource::Npc(id) => {
                w.u8(if self.prior_pulses == 0 {
                    0
                } else {
                    0x80 | self.prior_pulses
                });
                id.encode(w);
            }
            BeamSource::Player {
                owner,
                hull,
                item,
                emission,
            } => {
                w.u8(if self.mounted_pose.is_some() { 2 } else { 1 });
                for n in [owner, hull, item, emission] {
                    w.u64(n);
                }
            }
        }
        if let Some(pose) = self.mounted_pose {
            for word in pose {
                w.u32(word);
            }
        }
        self.victim.encode(w);
        w.u64(self.world_tick);
        w.u64(self.local_tick);
        point(w, self.origin);
        point(w, self.direction);
        point(w, self.point);
        rigid(w, self.victim_pose);
        w.bool(self.front);
        w.u8(self.weapon.tag());
    }
    fn decode(r: &mut Reader<'_>, version: u16) -> Result<Self, SaveError> {
        let tag = r.u8()?;
        let source = match tag {
            0 | 0x81..=0xff => BeamSource::Npc(NpcId::decode(r)?),
            1 | 2 => BeamSource::Player {
                owner: r.u64()?,
                hull: r.u64()?,
                item: r.u64()?,
                emission: r.u64()?,
            },
            _ => return Err(INVALID),
        };
        let mounted_pose = if tag == 2 && version >= 17 {
            Some(r.array(|r| r.u32())?)
        } else if tag == 2 {
            return Err(INVALID);
        } else {
            None
        };
        Ok(Self {
            prior_pulses: if tag > 0x80 { tag & 0x7f } else { 0 },
            source,
            mounted_pose,
            victim: NpcId::decode(r)?,
            world_tick: r.u64()?,
            local_tick: r.u64()?,
            origin: read_point(r)?,
            direction: read_point(r)?,
            point: read_point(r)?,
            victim_pose: read_rigid(r)?,
            front: r.bool()?,
            weapon: if version >= 16 {
                crate::flight::OrdinaryWeapon::from_tag(r.u8()?)?
            } else {
                crate::flight::OrdinaryWeapon::FrontPulseLaser
            },
        })
    }
}

impl NpcPlayerHit {
    fn encode(&self, w: &mut Writer, slots: usize) {
        self.attacker.encode(w);
        for n in [
            self.player_hull,
            self.visit,
            self.world_tick,
            self.physical_tick,
            self.local_tick,
        ] {
            w.u64(n);
        }
        rigid(w, self.source_pose);
        rigid(w, self.player_pose);
        point(w, self.point);
        w.bool(self.front);
        for peer in &self.peers[..slots] {
            w.option(peer.as_ref(), |w, (id, pose)| {
                id.encode(w);
                rigid(w, *pose);
            });
        }
        w.u16(self.missiles.len() as u16);
        for (id, pose) in self.missiles.iter() {
            id.encode(w);
            rigid(w, *pose);
        }
    }
    fn decode(r: &mut Reader<'_>, slots: usize) -> Result<Self, SaveError> {
        let mut hit = Self {
            attacker: NpcId::decode(r)?,
            player_hull: r.u64()?,
            visit: r.u64()?,
            world_tick: r.u64()?,
            physical_tick: r.u64()?,
            local_tick: r.u64()?,
            source_pose: read_rigid(r)?,
            player_pose: read_rigid(r)?,
            point: read_point(r)?,
            front: r.bool()?,
            peers: Box::new([None; MAX_TRAFFIC_ACTORS]),
            missiles: Arc::new(Vec::new()),
        };
        for peer in &mut hit.peers[..slots] {
            *peer = r.option(|r| Ok((NpcId::decode(r)?, read_rigid(r)?)))?;
        }
        let count = usize::from(r.u16()?);
        if count > 256 {
            return Err(INVALID);
        }
        let mut missiles = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            missiles.push((crate::ProjectileId::decode(r)?, read_rigid(r)?));
        }
        hit.missiles = Arc::new(missiles);
        Ok(hit)
    }
}
