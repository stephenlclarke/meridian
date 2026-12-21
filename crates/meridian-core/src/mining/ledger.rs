//! Actual accepted work, separate from ore cargo ownership.
use super::{
    Arc, BELT_BODY_COUNT, INVALID, MAX_PENDING_ORE, MINING_DAMAGE, MINING_RANGE, MiningContact,
    MiningError, OreGeometry, RigidPose, SaveError, State, SystemId, finite,
};
const MAX_STROKES: usize = BELT_BODY_COUNT * 8;
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MiningStroke {
    pub(crate) owner: crate::CombatIdentity,
    pub(crate) item: u64,
    pub(crate) account_revision: u64,
    pub(crate) world_tick: u64,
    pub(crate) physical_tick: u64,
    pub(crate) emission: u64,
    pub(crate) pose: RigidPose,
    pub(crate) speed: f32,
    pub(crate) contact: MiningContact,
    pub(crate) peers: crate::traffic::MissileScene,
    pub(crate) missiles: Arc<Vec<(crate::ProjectileId, RigidPose)>>,
}
impl State {
    pub(crate) fn unchanged_since(&self, other: &Self) -> bool {
        self.enabled == other.enabled
            && self.expired == other.expired
            && self.native_releases == other.native_releases
            && Arc::ptr_eq(&self.admissions, &other.admissions)
            && Arc::ptr_eq(&self.ore_strikes, &other.ore_strikes)
            && Arc::ptr_eq(&self.strokes, &other.strokes)
            && Arc::ptr_eq(&self.collected, &other.collected)
    }
    pub(crate) fn before_emission(&self, emission: u64) -> Self {
        Self {
            enabled: self.enabled,
            strokes: Arc::new(
                self.strokes
                    .iter()
                    .take_while(|s| s.emission < emission)
                    .cloned()
                    .collect(),
            ),
            expired: self.expired,
            collected: Arc::clone(&self.collected),
            native_releases: self.native_releases,
            admissions: Arc::clone(&self.admissions),
            ore_strikes: Arc::clone(&self.ore_strikes),
        }
    }
    pub(crate) fn at_step(&self, tick: u64) -> Self {
        Self {
            enabled: self.enabled,
            strokes: Arc::new(
                self.strokes
                    .iter()
                    .take_while(|s| s.world_tick < tick)
                    .cloned()
                    .collect(),
            ),
            expired: self.expired,
            collected: Arc::clone(&self.collected),
            native_releases: self.native_releases,
            admissions: Arc::clone(&self.admissions),
            ore_strikes: Arc::clone(&self.ore_strikes),
        }
    }
    pub(crate) fn expiry_for(&self, id: super::AsteroidId) -> Option<(u64, u64)> {
        self.expired
            .get(usize::from(id.ordinal()))
            .copied()
            .flatten()
    }
    pub(crate) fn expiry_receipts(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.expired.iter().flatten().copied()
    }
    pub(crate) fn prepare_work(
        &self,
        stroke: MiningStroke,
        geometry: OreGeometry,
    ) -> Result<(Self, u8), MiningError> {
        if !self.enabled {
            return Err(MiningError::NoTarget);
        }
        self.validate().map_err(|_| MiningError::InvalidState)?;
        if self.strokes.len() >= MAX_STROKES {
            return Err(MiningError::ProofCapacity);
        }
        let body = self
            .body(usize::from(stroke.contact.asteroid.ordinal))
            .filter(|b| b.id == stroke.contact.asteroid)
            .ok_or(MiningError::InvalidState)?;
        if body.remaining_energy <= 0.0 {
            return Err(MiningError::Depleted);
        }
        let released = if body.remaining_energy <= f64::from(MINING_DAMAGE) {
            body.initial_units
        } else {
            0
        };
        if self.pending_count() + usize::from(released) > MAX_PENDING_ORE {
            return Err(MiningError::ProofCapacity);
        }
        if self.beam(
            stroke.pose.position,
            stroke.pose.orientation.z,
            MINING_RANGE,
        ) != Some(stroke.contact)
        {
            return Err(MiningError::InvalidState);
        }
        let mut candidate = self.clone();
        if released > 0 && geometry == OreGeometry::Native {
            candidate.native_releases |= 1 << stroke.contact.asteroid.ordinal;
        }
        Arc::make_mut(&mut candidate.strokes).push(stroke);
        Ok((candidate, released))
    }
    fn expiring_asteroids(
        &self,
        source: SystemId,
        destination: SystemId,
    ) -> impl Iterator<Item = usize> + '_ {
        (self.enabled
            && !self.strokes.is_empty()
            && source == SystemId::AVENOR
            && destination != source)
            .then(|| self.bodies())
            .into_iter()
            .flatten()
            .filter_map(|body| {
                let slot = usize::from(body.id.ordinal);
                (body.remaining_energy == 0.0 && self.expired[slot].is_none()).then_some(slot)
            })
    }

    pub(crate) fn departure_save_growth(&self, source: SystemId, destination: SystemId) -> usize {
        self.expiring_asteroids(source, destination).count() * 2 * size_of::<u64>()
    }

    pub(crate) fn prepare_departure(
        &self,
        source: crate::CombatIdentity,
        destination: SystemId,
        tick: u64,
    ) -> Self {
        let mut next = self.clone();
        for slot in self.expiring_asteroids(source.system, destination) {
            next.expired[slot] = Some((tick, source.visit));
        }
        next
    }
    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        if !self.enabled {
            return if self.strokes.is_empty()
                && self.collected.is_empty()
                && self.expired == [None; BELT_BODY_COUNT]
                && self.native_releases == 0
                && self.admissions.is_empty()
                && self.ore_strikes.is_empty()
            {
                Ok(())
            } else {
                Err(INVALID)
            };
        }
        if self.strokes.len() > MAX_STROKES || self.pending_count() > MAX_PENDING_ORE {
            return Err(INVALID);
        }
        let mut prior_world = 0;
        let mut prior_clock = 0;
        let mut prior_emission = 0;
        let mut counts = [0_u8; BELT_BODY_COUNT];
        let mut before = Self {
            enabled: true,
            strokes: Arc::new(Vec::new()),
            expired: self.expired,
            collected: Arc::clone(&self.collected),
            native_releases: self.native_releases,
            admissions: Arc::clone(&self.admissions),
            ore_strikes: Arc::clone(&self.ore_strikes),
        };
        for hit in self.strokes.iter() {
            let slot = usize::from(hit.contact.asteroid.ordinal);
            let body = self
                .body(slot)
                .filter(|b| b.id == hit.contact.asteroid)
                .ok_or(INVALID)?;
            let prior_energy = body.energy - f64::from(counts[slot]) * f64::from(MINING_DAMAGE);
            if prior_energy <= 0.0
                || hit.owner.system != SystemId::AVENOR
                || hit.world_tick == 0
                || hit.world_tick < prior_world
                || (prior_world > 0
                    && hit.physical_tick.saturating_sub(prior_clock) > hit.world_tick - prior_world)
                || hit.physical_tick <= prior_clock
                || hit.physical_tick > hit.world_tick
                || hit.emission <= prior_emission
                || hit.item == 0
                || !hit.speed.is_finite()
                || hit.speed < 0.0
                || !hit.pose.orientation.is_valid_rotation()
                || !finite(hit.pose.position)
                || hit.owner.owner == 0
                || hit.owner.hull != hit.owner.owner.checked_add(1).ok_or(INVALID)?
                || hit.owner.visit < 2
            {
                return Err(INVALID);
            }
            if before.beam(hit.pose.position, hit.pose.orientation.z, MINING_RANGE)
                != Some(hit.contact)
            {
                return Err(INVALID);
            }
            if prior_energy <= f64::from(MINING_DAMAGE) {
                let pending = before
                    .bodies()
                    .into_iter()
                    .filter(|b| {
                        b.extracted_units > 0
                            && self.expired[usize::from(b.id.ordinal)]
                                .is_none_or(|(tick, _)| tick > hit.world_tick)
                    })
                    .map(|b| {
                        usize::from(b.extracted_units).saturating_sub(
                            self.collected
                                .iter()
                                .filter(|c| {
                                    c.id.asteroid() == b.id && c.world_tick < hit.world_tick
                                })
                                .count(),
                        )
                    })
                    .sum::<usize>();
                if pending + usize::from(body.initial_units) > MAX_PENDING_ORE {
                    return Err(INVALID);
                }
            }
            Arc::make_mut(&mut before.strokes).push(hit.clone());
            counts[slot] += 1;
            prior_world = hit.world_tick;
            prior_clock = hit.physical_tick;
            prior_emission = hit.emission;
        }
        self.validate_release_timeline()?;
        self.validate_admissions()?;
        self.validate_ore_strikes()?;
        self.validate_collections()
    }
    fn validate_release_timeline(&self) -> Result<(), SaveError> {
        if self.native_releases >> BELT_BODY_COUNT != 0 {
            return Err(INVALID);
        }
        for (slot, expired) in self.expired.iter().enumerate() {
            if self.native_releases & (1 << slot) != 0 && self.terminal_stroke(slot).is_none() {
                return Err(INVALID);
            }
            if let Some((tick, visit)) = expired {
                let terminal = self.terminal_stroke(slot).ok_or(INVALID)?;
                if *tick <= terminal.world_tick || *visit < terminal.owner.visit {
                    return Err(INVALID);
                }
            }
        }
        Ok(())
    }
    pub(super) fn terminal_stroke(&self, slot: usize) -> Option<&MiningStroke> {
        let body = self.body(slot)?;
        (body.remaining_energy == 0.0)
            .then(|| {
                self.strokes
                    .iter()
                    .rfind(|s| usize::from(s.contact.asteroid.ordinal) == slot)
            })
            .flatten()
    }
}
