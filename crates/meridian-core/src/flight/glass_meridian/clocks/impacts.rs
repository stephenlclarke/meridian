//! A destroyed unread clock can be replaced from its original stock. A replacement keeps its booking.
use super::{ClockId, ClockLineage, World, sight::Sight};
use crate::{
    FlightView, OrdinaryWeapon, PULSE_RANGE,
    flight::FireError,
    flight::modular::laser_slots,
    navigation::SystemId,
    orbital_observation::marker_surface_distance_up_to,
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("Glass Meridian clock loss history");
const INITIAL_ENERGY: u16 = 10_000;
const MAX_LOSSES: u8 = 128;
// A stock clock absorbs at most seven paid ordinary laser hits before its loss.
const MAX_HITS: usize = (MAX_LOSSES as usize + 2) * 7;

#[derive(Clone, Debug)]
pub(in crate::flight) struct Hit {
    lineage: ClockLineage,
    generation: u8,

    pub(in crate::flight) emission: u64,
    pub(in crate::flight) facing: FlightView,
    pub(in crate::flight) weapon: OrdinaryWeapon,
    sight: Sight,
}

impl Hit {
    pub(in crate::flight) fn tick(&self) -> u64 {
        self.sight.flight.flight.tick
    }
    pub(in crate::flight) fn physical(&self) -> u64 {
        self.sight.flight.physical_tick
    }
    fn encode(&self, w: &mut Writer) {
        w.u8(self.lineage as u8);
        w.u8(self.generation);
        w.u64(self.emission);
        w.u8(self.weapon.tag());
        w.u8(laser_slots::tag(self.facing));
        self.sight.encode(w);
    }
}

#[derive(Default, Clone, Debug)]
pub(in crate::flight) struct Hits(Vec<Hit>);

#[derive(Clone, Copy)]
struct Stock {
    generation: u8,
    energy: u16,
}

impl Default for Stock {
    fn default() -> Self {
        Self {
            generation: 0,
            energy: INITIAL_ENERGY,
        }
    }
}

impl Hits {
    pub(in crate::flight) fn iter(&self) -> impl Iterator<Item = &Hit> {
        self.0.iter()
    }
    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn generation_at(
        &self,
        world: &World,
        lineage: ClockLineage,
        tick: u64,
        emission: u64,
    ) -> Option<u8> {
        let stock = self.project(world, tick, emission).ok()?[lineage as usize];
        (stock.energy > 0).then_some(stock.generation)
    }
    fn project(&self, world: &World, through: u64, emission: u64) -> Result<[Stock; 2], SaveError> {
        let mut stock = [Stock::default(); 2];
        let mut losses = 0;
        for hit in self
            .0
            .iter()
            .take_while(|hit| hit.tick() <= through && hit.emission <= emission)
        {
            let source = &mut stock[hit.lineage as usize];
            if source.generation != hit.generation || source.energy == 0 {
                return Err(INVALID);
            }
            source.energy = source.energy.saturating_sub(hit.weapon.damage_hundredths());
            if source.energy == 0
                && losses < MAX_LOSSES
                && world
                    .glass_readings
                    .read_tick(hit.lineage)
                    .is_none_or(|t| t > hit.tick())
            {
                source.generation += 1;
                source.energy = INITIAL_ENERGY;
                losses += 1;
            }
        }
        Ok(stock)
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        if self.is_empty() {
            return Ok(());
        }
        let p = world.glass_meridian.ok_or(INVALID)?;
        let station = world
            .station_data
            .as_ref()
            .ok_or(INVALID)?
            .station_pose()
            .model_pose()
            .map_err(|_| INVALID)?;
        self.project(world, u64::MAX, u64::MAX)?;
        let mut previous = (p.tick, p.physical_tick, 0);
        for hit in &self.0 {
            let ray = hit.facing.laser_ray(hit.sight.ray(
                world,
                hit.tick(),
                hit.sight.flight.visit,
                false,
            )?);
            let distance = marker_surface_distance_up_to(
                ray,
                hit.lineage.station_relative_pose(station),
                PULSE_RANGE,
            )
            .ok_or(INVALID)?;
            if hit.tick() < previous.0
                || hit.physical() < previous.1
                || hit.emission <= previous.2
                || hit.sight.flight.visit <= p.dock.visit()
                || hit.sight.flight.visit > world.combat_identity().ok_or(INVALID)?.visit
                || world
                    .jump_journal
                    .system_at_visit(hit.sight.flight.visit, hit.tick())?
                    != SystemId::RENAS
                || hit.tick() > world.state.tick
                || hit.physical() > world.combat.physical_tick()
                || hit.physical() > hit.tick()
                || world.combat.physical_tick() - hit.physical() > world.state.tick - hit.tick()
                || !hit.weapon.is_laser()
                || hit.emission > world.combat.emissions
                || hit.sight.emission().and_then(|e| e.checked_add(1)) != Some(hit.emission)
                || !hit
                    .sight
                    .clock_first(world, hit.lineage, hit.generation, ray, distance)?
                || !world.damage.enabled()
            {
                return Err(INVALID);
            }
            previous = (hit.tick(), hit.physical(), hit.emission);
        }
        Ok(())
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u16(self.0.len() as u16);
        for hit in &self.0 {
            hit.encode(w);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u16()?);
        if count > MAX_HITS {
            return Err(INVALID);
        }
        let mut hits = Vec::with_capacity(count);
        for _ in 0..count {
            hits.push(Hit {
                lineage: ClockLineage::decode(r.u8()?)?,
                generation: r.u8()?,
                emission: r.u64()?,
                weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
                facing: laser_slots::facing(r.u8()?)?,
                sight: Sight::decode(r)?,
            });
        }
        Ok(Self(hits))
    }
}

impl World {
    pub(in crate::flight) fn prepare_glass_clock_hit(
        &self,
        id: ClockId,
        weapon: OrdinaryWeapon,
        facing: FlightView,
        emission: u64,
        available: usize,
    ) -> Result<Hit, FireError> {
        if !self.damage.enabled() || self.glass_hits.0.len() >= MAX_HITS {
            return Err(FireError::SequenceExhausted);
        }
        let hit = Hit {
            lineage: id.lineage,
            generation: id.generation,
            emission,
            weapon,
            facing,
            sight: Sight::capture(self, id.carrier.visit).ok_or(FireError::InvalidGeometry)?,
        };
        let mut w = Writer::new();
        hit.encode(&mut w);
        let extension_header = if self.glass_hits.is_empty() && self.glass_readings.is_empty() {
            3
        } else {
            0
        };
        if w.bytes.len() + extension_header > available {
            return Err(FireError::SequenceExhausted);
        }
        Ok(hit)
    }
    pub(in crate::flight) fn record_glass_clock_hit(&mut self, hit: Hit) {
        self.glass_hits.0.push(hit);
    }
}
