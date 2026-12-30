//! Selected catalogue ship observations for the original fleet log.
//! Source: NativeFleetDiscovery.swift and TargetingComputer.swift at a11fe169.
use super::{Candidate, World};
use crate::docking::{RigidPose, Vec3};
use crate::equipment::TargetingTier;
use crate::flight::practice::RecordedPose;
use crate::flight::{ModuleSlot, PulseContact, missiles::sight_ray};
use crate::mule::EnvelopeRayContact;
use crate::save::{Reader, SaveError, Writer};
use crate::traffic::{MissileScene, NpcId, NpcSnapshot, SceneStage};

const INVALID: SaveError = SaveError::InvalidState("invalid fleet identification");
const PERCEPTION_RADIUS: f64 = 6000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ship {
    Traffic(&'static str),
    Mule,
}

impl Ship {
    fn of(actor: NpcSnapshot) -> Option<Self> {
        match actor.hull_id {
            hull if actor.admitted_traffic() => Some(Self::Traffic(hull)),
            "SH001" => Some(Self::Mule),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct Observation {
    ship: Ship,
    actor: NpcId,
    visit: u64,
    item: u64,
    viewport: Option<[u32; 2]>,
    observer: RecordedPose,
    scene: MissileScene,
}

#[derive(Debug, Default, Clone)]
pub(in crate::flight) struct State(Vec<Observation>);

impl State {
    pub(in crate::flight) fn count_at(&self, tick: u64) -> usize {
        self.0
            .iter()
            .filter(|observation| observation.scene.world_tick <= tick)
            .count()
    }

    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.0.len() as u8);
        for observation in &self.0 {
            let kind = match observation.ship {
                Ship::Traffic("SH025") => 25,
                Ship::Traffic(_) => 0, // Exact hull comes from the permanent actor identity.
                Ship::Mule => 1,
            };
            w.u8(kind
                | if observation.viewport.is_some() {
                    0x80
                } else {
                    0
                });
            if let Some([width, height]) = observation.viewport {
                w.u8(0); // FlightView::Front at the observation
                w.u32(width);
                w.u32(height);
            }
            observation.actor.encode(w);
            w.u64(observation.visit);
            w.u64(observation.item);
            observation.observer.encode(w);
            observation.scene.encode(w);
        }
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = r.u8()?;
        if !(1..=2).contains(&count) {
            return Err(INVALID);
        }
        let mut records = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let kind = r.u8()?;
            let viewport = if kind & 0x80 != 0 {
                if r.u8()? != 0 {
                    return Err(INVALID);
                }
                Some([r.u32()?, r.u32()?])
            } else {
                None
            };
            let actor = NpcId::decode(r)?;
            let ship = match kind & 0x7f {
                25 if actor.hull() == "SH025" => Ship::Traffic("SH025"),
                1 => Ship::Mule,
                0 if viewport.is_some() && actor.model_name().is_some() => {
                    Ship::Traffic(actor.hull())
                }
                _ => return Err(INVALID),
            };
            records.push(Observation {
                ship,
                actor,
                viewport,
                visit: r.u64()?,
                item: r.u64()?,
                observer: RecordedPose::decode(r)?,
                scene: MissileScene::decode(r)?,
            });
        }
        Ok(Self(records))
    }

    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        if self.0.windows(2).any(|pair| {
            pair[0].ship == pair[1].ship || pair[0].scene.world_tick > pair[1].scene.world_tick
        }) {
            return Err(INVALID);
        }
        for record in &self.0 {
            record.validate(world)?;
        }
        Ok(())
    }
}

impl Observation {
    fn validate(&self, world: &World) -> Result<(), SaveError> {
        let owner = world.combat_identity().ok_or(INVALID)?;
        let tick = self.scene.world_tick;
        let system = self.actor.system();
        let data = world.station_data.as_ref().ok_or(INVALID)?;
        if self.actor.profile() != owner.owner
            || self.visit > owner.visit
            || self.scene.system != system
            || world.jump_journal.system_at_visit(self.visit, tick)? != system
            || !matches!(self.scene.stage, SceneStage::Command(emission) if emission <= world.combat.emissions)
            || world
                .modular
                .identification_item_at(owner.owner, tick, self.visit)
                .is_none_or(|item| item.id != self.item)
        {
            return Err(INVALID);
        }
        world
            .traffic
            .validate_missile_scene(&self.scene, world.state.tick, data)?;
        let collider = world
            .historic_renas_mule_collider(system, self.visit)
            .map_err(|_| INVALID)?;
        let actor = match self.ship {
            Ship::Traffic(_) => self.scene.target(self.actor).ok_or(INVALID)?.pose,
            Ship::Mule => {
                let mule = collider.as_ref().ok_or(INVALID)?;
                if crate::traffic::mule_validation::State::renas_id(owner.owner) != self.actor {
                    return Err(INVALID);
                }
                mule.pose
            }
        };
        let camera = self.observer.checked_pose_at(tick, world.state)?;
        let visible = match self.ship {
            Ship::Traffic("SH025") | Ship::Mule => crate::ship_visibility::ship_visible(
                self.ship == Ship::Mule,
                camera,
                actor,
                self.viewport,
            ),
            Ship::Traffic(_) => crate::ship_visibility::traffic_visible(
                self.actor,
                camera,
                actor,
                self.viewport.ok_or(INVALID)?,
            ),
        };
        if !visible {
            return Err(INVALID);
        }
        let origin = camera.position;
        let centre = actor.position;
        let ray = sight_to(origin, centre).ok_or(INVALID)?;
        let npc = self
            .scene
            .contact(data, origin, ray.orientation.z, PERCEPTION_RADIUS);
        let mule = match collider {
            Some(mule) => mule
                .source
                .ray_contact(mule.pose, origin, ray.orientation.z, PERCEPTION_RADIUS)
                .map_err(|_| INVALID)?,
            None => EnvelopeRayContact::Clear,
        };
        let distance = match self.ship {
            Ship::Traffic(_) => {
                npc.filter(|contact| {
                    contact.id == self.actor
                        && mule.lower_bound().is_none_or(|d| d > contact.distance)
                })
                .ok_or(INVALID)?
                .distance
            }
            Ship::Mule => match mule {
                EnvelopeRayContact::Surface { distance, .. }
                    if npc.is_none_or(|contact| contact.distance > distance) =>
                {
                    distance
                }
                _ => return Err(INVALID),
            },
        };
        let point = Vec3::new(
            origin.x + ray.orientation.z.x * distance,
            origin.y + ray.orientation.z.y * distance,
            origin.z + ray.orientation.z.z * distance,
        );
        if data
            .beam_block_distance(data.station_pose(), origin, ray.orientation.z, distance)
            .map_err(|_| INVALID)?
            .is_some()
            || !world.traffic_beam_celestial_clear(system, tick, origin, point)
            || !world.mining_segment_at_step(system, tick, origin, point, 0.0)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

fn sight_to(origin: Vec3, centre: Vec3) -> Option<RigidPose> {
    let offset = super::offset(centre, origin);
    (offset.dot(offset) <= PERCEPTION_RADIUS * PERCEPTION_RADIUS)
        .then(|| sight_ray(origin, offset))?
}

impl World {
    pub fn identified_ship_count(&self) -> usize {
        self.discovery.0.len()
    }

    /// Only the current selected physical ship can be submitted for front-view mesh clipping.
    pub fn unidentified_selected_ship(&self) -> Option<NpcSnapshot> {
        if self.is_paused()
            || self.flight_view() != crate::FlightView::Front
            || self.discovery.0.len() == 2
        {
            return None;
        }
        let (Some(hardware), Candidate::Ship(actor)) = self.current_target()? else {
            return None;
        };
        let ship = Ship::of(actor)?;
        (hardware.targeting_tier()? >= TargetingTier::Identification
            && self.discovery.0.iter().all(|old| old.ship != ship))
        .then_some(actor)
    }

    /// The host supplies only the ship whose actual mesh intersected the front viewport this tick.
    /// World resolves the actor, fitted item, range and nearest surface before publishing a receipt.
    pub fn prepare_visible_ship(
        &mut self,
        id: NpcId,
        tick: u64,
    ) -> Result<Option<PreparedIdentification<'_>>, SaveError> {
        self.prepare_visible_ship_in_view(id, tick, self.targeting.size)
    }

    pub fn prepare_visible_ship_in_view(
        &mut self,
        id: NpcId,
        tick: u64,
        viewport: [u32; 2],
    ) -> Result<Option<PreparedIdentification<'_>>, SaveError> {
        let Some(actor) = self
            .unidentified_selected_ship()
            .filter(|a| a.id == id && self.state.tick == tick)
        else {
            return Ok(None);
        };
        let Some(record) = self.identification_observation(actor, viewport) else {
            return Ok(None);
        };
        if record.validate(self).is_err() {
            return Ok(None);
        }
        self.discovery.0.push(record);
        let bytes = self.save_bytes();
        let record = self.discovery.0.pop().ok_or(INVALID)?;
        Ok(Some(PreparedIdentification {
            world: self,
            record,
            bytes: bytes?,
        }))
    }

    fn identification_observation(
        &self,
        actor: NpcSnapshot,
        viewport: [u32; 2],
    ) -> Option<Observation> {
        let owner = self.combat_identity()?;
        let ship = Ship::of(actor)?;
        let player = crate::flight::flight_pose(self.state.position, self.state.orientation)?;
        let ray = sight_to(player.position, actor.pose.position)?;
        let (_, first, wall) = self.pulse_scene(ray).ok()?;
        let valid = match ship {
            Ship::Traffic(_) => matches!(first, PulseContact::Npc { id, .. } if id == actor.id),
            Ship::Mule => {
                let mule = self.active_renas_mule()?;
                matches!(mule.source().ray_contact(mule.pose(), ray.position, ray.orientation.z, PERCEPTION_RADIUS).ok()?,
                    EnvelopeRayContact::Surface { distance, .. } if distance < wall)
            }
        };
        if !valid {
            return None;
        }
        let ledger = self
            .modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?;
        Some(Observation {
            ship,
            actor: actor.id,
            viewport: Some(viewport),
            visit: owner.visit,
            item: ledger.fitted(ModuleSlot::Targeting)?.id,
            observer: RecordedPose::from_snapshot(self.state),
            scene: self.traffic.missile_scene(
                owner.system,
                self.state.tick,
                SceneStage::Command(self.combat.emissions),
            ),
        })
    }
}

pub struct PreparedIdentification<'a> {
    world: &'a mut World,
    record: Observation,
    bytes: Vec<u8>,
}

impl PreparedIdentification<'_> {
    pub fn publish_with<T, E>(self, publish: impl FnOnce(&[u8]) -> Result<T, E>) -> Result<T, E> {
        let result = publish(&self.bytes)?;
        self.world.discovery.0.push(self.record);
        Ok(result)
    }
}
