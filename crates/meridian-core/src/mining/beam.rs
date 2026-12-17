//! Finite native cargo damage. Destruction consumes the fragment and creates no cargo.
use super::{AsteroidId, OreGeometry, OreId, Reader, RigidPose, SaveError, State, Writer};
use crate::docking::Vec3;
use crate::flight::FlightView;
use crate::traffic::MissileScene;
use crate::{OrdinaryWeapon, ProjectileId};
use std::sync::Arc;

const INVALID: SaveError = SaveError::InvalidState("ordinary cargo fragment beam contact");
const STARTING_ENERGY: u16 = 10_000;
const MAX_HITS: usize = 128;
const MAX_MISSILES: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OreBeamContact {
    pub ore: OreId,
    pub face: u8,
    pub distance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OreStrike {
    pub(crate) contact: OreBeamContact,
    pub(crate) emission: u64,
    pub(crate) clock: u64,
    pub(crate) visit: u64,
    pub(crate) item: u64,
    pub(crate) collection_count: u16,
    pub(crate) weapon: OrdinaryWeapon,
    pub(crate) facing: FlightView,
    pub(crate) pose: [u32; 7],
    pub(crate) peers: MissileScene,
    pub(crate) missiles: Vec<(ProjectileId, RigidPose)>,
}

impl OreStrike {
    pub(crate) fn ray(&self) -> Option<RigidPose> {
        let [x, y, z, qx, qy, qz, qw] = self.pose.map(f32::from_bits);
        crate::station::flight_pose([x, y, z], [qx, qy, qz, qw])
            .map(|pose| self.facing.laser_ray(pose))
    }

    pub(crate) fn tick(&self) -> u64 {
        self.peers.world_tick
    }
}

impl State {
    pub(crate) fn ore_strikes(&self) -> &[OreStrike] {
        &self.ore_strikes
    }

    fn ore_energy_before(&self, id: OreId, tick: u64, emission: u64) -> u16 {
        self.ore_strikes
            .iter()
            .filter(|hit| hit.contact.ore == id && hit.tick() <= tick && hit.emission < emission)
            .fold(STARTING_ENERGY, |energy, hit| {
                energy.saturating_sub(hit.weapon.damage_hundredths())
            })
    }

    pub(super) fn unexpired_ore_losses(&self) -> usize {
        let mut retained = std::collections::BTreeMap::new();
        for hit in &*self.ore_strikes {
            let ore = hit.contact.ore;
            if self.expired[usize::from(ore.asteroid.ordinal)].is_some() {
                continue;
            }
            let energy = retained
                .entry((ore.asteroid.ordinal, ore.fragment))
                .or_insert(STARTING_ENERGY);
            *energy = energy.saturating_sub(hit.weapon.damage_hundredths());
        }
        retained.values().filter(|&&energy| energy == 0).count()
    }

    pub(super) fn ore_destroyed(&self, id: OreId, tick: u64) -> bool {
        self.ore_energy_before(id, tick, u64::MAX) == 0
    }

    pub(crate) fn ore_beam(
        &self,
        ray: RigidPose,
        limit: f64,
        visit: u64,
        tick: u64,
        clock: u64,
        emission: u64,
    ) -> Option<OreBeamContact> {
        self.released_ore_at(tick, clock)
            .into_iter()
            .filter(|ore| {
                ore.geometry == OreGeometry::Native
                    && self.admitted_at(ore.id, tick, clock, Some(visit))
                    && self.ore_energy_before(ore.id, tick, emission) > 0
            })
            .flat_map(|ore| {
                let vertices = ore.vertices();
                ore.faces()
                    .into_iter()
                    .enumerate()
                    .filter_map(move |(face, indices)| {
                        crate::station::beam::asteroid_triangle_distance(
                            ray.position,
                            ray.orientation.z,
                            indices.map(|i| vertices[i]),
                            limit,
                        )
                        .map(|distance| OreBeamContact {
                            ore: ore.id,
                            face: face as u8,
                            distance,
                        })
                    })
            })
            .min_by(|a, b| {
                a.distance
                    .total_cmp(&b.distance)
                    .then(a.ore.asteroid.ordinal.cmp(&b.ore.asteroid.ordinal))
                    .then(a.ore.fragment.cmp(&b.ore.fragment))
                    .then(a.face.cmp(&b.face))
            })
    }

    pub(crate) fn prepare_ore_strike(&self, strike: OreStrike) -> Result<Self, SaveError> {
        let mut candidate = self.clone();
        Arc::make_mut(&mut candidate.ore_strikes).push(strike);
        candidate.validate_ore_strikes()?;
        Ok(candidate)
    }

    #[cfg(test)]
    pub(crate) fn without_last_ore_strike_for_test(&self) -> Self {
        let mut truncated = self.clone();
        Arc::make_mut(&mut truncated.ore_strikes).pop();
        truncated
    }

    pub(super) fn validate_ore_strikes(&self) -> Result<(), SaveError> {
        if self.ore_strikes.len() > MAX_HITS {
            return Err(INVALID);
        }
        let mut prior: Option<&OreStrike> = None;
        for strike in self.ore_strikes.iter() {
            let count = usize::from(strike.collection_count);
            let (before, after) = self.collected.split_at_checked(count).ok_or(INVALID)?;
            if before.last().is_some_and(|c| c.world_tick > strike.tick())
                || after.first().is_some_and(|c| c.world_tick < strike.tick())
            {
                return Err(INVALID);
            }
            let mut opening = self.clone();
            opening.collected = Arc::new(before.to_vec());
            if !strike.weapon.is_laser()
                || strike.item == 0
                || strike.clock > strike.tick()
                || strike.emission == 0
                || prior.is_some_and(|p| {
                    p.emission >= strike.emission
                        || p.tick() >= strike.tick()
                        || p.clock >= strike.clock
                })
                || opening.ore_beam(
                    strike.ray().ok_or(INVALID)?,
                    crate::flight::PULSE_RANGE,
                    strike.visit,
                    strike.tick(),
                    strike.clock,
                    strike.emission,
                ) != Some(strike.contact)
            {
                return Err(INVALID);
            }
            prior = Some(strike);
        }
        Ok(())
    }

    pub(super) fn encode_ore_strikes(&self, w: &mut Writer) {
        w.u8(self.ore_strikes.len() as u8);
        for s in self.ore_strikes.iter() {
            w.u8(s.contact.ore.asteroid.ordinal);
            w.u8(s.contact.ore.fragment);
            w.u8(s.contact.face);
            w.u64(s.contact.distance.to_bits());
            for n in [s.emission, s.clock, s.visit, s.item] {
                w.u64(n);
            }
            w.u8(s.weapon.tag());
            w.u16(s.collection_count);
            w.u8(s.facing as u8);
            for bits in s.pose {
                w.f32(f32::from_bits(bits));
            }
            s.peers.encode(w);
            w.u8(s.missiles.len() as u8);
            for (id, pose) in &s.missiles {
                id.encode(w);
                super::persistence::rigid(w, *pose);
            }
        }
    }

    pub(super) fn decode_ore_strikes(r: &mut Reader<'_>) -> Result<Arc<Vec<OreStrike>>, SaveError> {
        let count = usize::from(r.u8()?);
        if count > MAX_HITS {
            return Err(INVALID);
        }
        let mut strikes = Vec::with_capacity(count);
        for _ in 0..count {
            let contact = OreBeamContact {
                ore: OreId {
                    asteroid: AsteroidId::from_ordinal(r.u8()?)?,
                    fragment: r.u8()?,
                },
                face: r.u8()?,
                distance: f64::from_bits(r.u64()?),
            };
            let emission = r.u64()?;
            let clock = r.u64()?;
            let visit = r.u64()?;
            let item = r.u64()?;
            let weapon = OrdinaryWeapon::from_tag(r.u8()?)?;
            let collection_count = r.u16()?;
            let facing = match r.u8()? {
                0 => FlightView::Front,
                1 => FlightView::Rear,
                2 => FlightView::Left,
                3 => FlightView::Right,
                _ => return Err(INVALID),
            };
            let pose = r.array(|r| Ok(r.f32()?.to_bits()))?;
            let peers = MissileScene::decode(r)?;
            let size = usize::from(r.u8()?);
            if size > MAX_MISSILES {
                return Err(INVALID);
            }
            let missiles = (0..size)
                .map(|_| Ok((ProjectileId::decode(r)?, super::persistence::read_rigid(r)?)))
                .collect::<Result<_, SaveError>>()?;
            strikes.push(OreStrike {
                contact,
                emission,
                clock,
                visit,
                item,
                collection_count,
                weapon,
                facing,
                pose,
                peers,
                missiles,
            });
        }
        Ok(Arc::new(strikes))
    }
}

impl OreBeamContact {
    pub(crate) fn point(self, ray: RigidPose) -> Vec3 {
        super::add(ray.position, super::scale(ray.orientation.z, self.distance))
    }
}
