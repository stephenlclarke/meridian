//! Receipts for admitting released ordinary cargo into the local flight scene.
use super::{
    AsteroidId, INVALID, OreGeometry, OreId, OreSnapshot, Reader, SaveError, State, Writer,
};
use crate::CombatIdentity;
use crate::docking::RigidPose;
use crate::navigation::SystemId;
use crate::traffic::{MissileScene, SceneStage};
use std::sync::Arc;

pub(crate) const MAX_LIVE_ORE: usize = 32;
const MAX_ADMISSIONS: usize = super::MAX_PENDING_ORE;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Admission {
    pub(crate) owner: CombatIdentity,
    pub(crate) physical_tick: u64,
    pub(crate) player: RigidPose,
    pub(crate) peers: MissileScene,
    pub(crate) fragments: Vec<OreId>,
}

impl Admission {
    pub(crate) fn tick(&self) -> u64 {
        self.peers.world_tick
    }

    pub(crate) fn emission(&self) -> Option<u64> {
        match self.peers.stage {
            SceneStage::Command(emission) => Some(emission),
            SceneStage::Step(_) => None,
        }
    }
}

impl State {
    pub(crate) fn has_native_releases(&self) -> bool {
        self.native_releases != 0
    }

    pub(crate) fn admissions(&self) -> &[Admission] {
        &self.admissions
    }

    pub(crate) fn admitted_at(
        &self,
        id: OreId,
        world_tick: u64,
        physical_tick: u64,
        visit: Option<u64>,
    ) -> bool {
        self.admissions.iter().any(|receipt| {
            receipt.tick() <= world_tick
                && receipt.physical_tick <= physical_tick
                && visit.is_none_or(|visit| receipt.owner.visit == visit)
                && receipt.fragments.contains(&id)
        })
    }

    pub(crate) fn add_admission(&mut self, admission: Admission) -> Result<(), SaveError> {
        let mut candidate = self.clone();
        Arc::make_mut(&mut candidate.admissions).push(admission);
        candidate.validate_admissions()?;
        *self = candidate;
        Ok(())
    }

    pub(super) fn validate_admissions(&self) -> Result<(), SaveError> {
        if self.admissions.len() > MAX_ADMISSIONS {
            return Err(INVALID);
        }
        let mut previous: Option<&Admission> = None;
        for (index, receipt) in self.admissions.iter().enumerate() {
            let emission = receipt.emission().ok_or(INVALID)?;
            if receipt.fragments.is_empty()
                || receipt.fragments.len() > MAX_LIVE_ORE
                || receipt.owner.system != SystemId::AVENOR
                || receipt.peers.system != receipt.owner.system
                || receipt.physical_tick > receipt.tick()
                || !receipt.player.orientation.is_valid_rotation()
                || !super::finite(receipt.player.position)
                || previous.is_some_and(|prior| {
                    prior.tick() >= receipt.tick()
                        || prior.physical_tick >= receipt.physical_tick
                        || prior.owner.visit > receipt.owner.visit
                })
            {
                return Err(INVALID);
            }
            let pending =
                self.pending_ore_at(receipt.tick().saturating_sub(1), receipt.physical_tick);
            let retained = self.admissions[..index]
                .iter()
                .filter(|other| other.owner.visit == receipt.owner.visit);
            let active: Vec<_> = retained
                .flat_map(|other| other.fragments.iter().copied())
                .filter(|id| pending.iter().any(|ore| ore.id == *id))
                .collect();
            if active.len() + receipt.fragments.len() > MAX_LIVE_ORE {
                return Err(INVALID);
            }
            for (index, id) in receipt.fragments.iter().copied().enumerate() {
                let source = self
                    .terminal_stroke(usize::from(id.asteroid.ordinal))
                    .ok_or(INVALID)?;
                if source.owner.owner != receipt.owner.owner
                    || source.owner.hull != receipt.owner.hull
                    || source.owner.visit > receipt.owner.visit
                    || source.emission > emission
                    || source.world_tick >= receipt.tick()
                    || source.physical_tick >= receipt.physical_tick
                    || active.contains(&id)
                    || receipt.fragments[..index].contains(&id)
                    || !pending
                        .iter()
                        .any(|ore| ore.id == id && ore.geometry == OreGeometry::Native)
                {
                    return Err(INVALID);
                }
            }
            previous = Some(receipt);
        }
        Ok(())
    }

    pub(crate) fn physical_ore_at(
        &self,
        world_tick: u64,
        physical_tick: u64,
        visit: u64,
    ) -> impl Iterator<Item = OreSnapshot> + '_ {
        self.pending_ore_at(world_tick, physical_tick)
            .into_iter()
            .filter(move |ore| {
                ore.geometry == OreGeometry::Authored
                    || self.admitted_at(ore.id, world_tick, physical_tick, Some(visit))
            })
    }

    pub(super) fn encode_admissions(&self, w: &mut Writer) {
        w.u16(self.admissions.len() as u16);
        for receipt in self.admissions.iter() {
            w.u64(receipt.owner.owner);
            w.u64(receipt.owner.hull);
            w.u64(receipt.owner.visit);
            w.u64(receipt.physical_tick);
            super::persistence::rigid(w, receipt.player);
            receipt.peers.encode(w);
            w.u8(receipt.fragments.len() as u8);
            for fragment in &receipt.fragments {
                w.u8(fragment.asteroid.ordinal);
                w.u8(fragment.fragment);
            }
        }
    }

    pub(super) fn decode_admissions(r: &mut Reader<'_>) -> Result<Arc<Vec<Admission>>, SaveError> {
        let count = usize::from(r.u16()?);
        if count > MAX_ADMISSIONS {
            return Err(INVALID);
        }
        let mut admissions = Vec::with_capacity(count);
        for _ in 0..count {
            let owner = CombatIdentity {
                owner: r.u64()?,
                hull: r.u64()?,
                system: SystemId::AVENOR,
                visit: r.u64()?,
            };
            let physical_tick = r.u64()?;
            let player = super::persistence::read_rigid(r)?;
            let peers = MissileScene::decode(r)?;
            let size = usize::from(r.u8()?);
            if size == 0 || size > MAX_LIVE_ORE {
                return Err(INVALID);
            }
            let mut fragments = Vec::with_capacity(size);
            for _ in 0..size {
                let asteroid = AsteroidId::from_ordinal(r.u8()?)?;
                fragments.push(OreId {
                    asteroid,
                    fragment: r.u8()?,
                });
            }
            admissions.push(Admission {
                owner,
                physical_tick,
                player,
                peers,
                fragments,
            });
        }
        Ok(Arc::new(admissions))
    }
}
