//! Derive police authority from accepted damage, never from pilot class or selection.
use super::{
    Actor, BeamSource, CommodityId, NpcId, NpcPhase, Resources, State, SystemId, TickContext,
    TrafficError,
};
use crate::FleetAccess;

#[derive(Clone, Copy, Default)]
pub(super) struct Response {
    pub(super) player: bool,
    pub(super) pirate: bool,
}

pub(super) const BAY_CLEAR: f64 = 120.0;

impl NpcId {
    pub(super) fn bay_start(data: &super::OriginalStationData) -> super::Vec3 {
        let mut center = data.port().center();
        center.z -= 32.0;
        center
    }

    // Civilian origin and the historical origins used only by pre-bay patrol receipts.
    pub(super) fn exterior_start(self, mut position: super::Vec3) -> super::Vec3 {
        match self.slot() {
            3 | 4 => {
                position.x = if self.slot() == 3 { 1500.0 } else { -1500.0 };
                position.z -= 700.0;
            }
            5..=7 => position.x = 1800.0,
            _ => {}
        }
        position
    }
    pub(super) fn police(self) -> bool {
        matches!(self.slot(), 3 | 4)
    }
}

impl Response {
    fn permits(self, id: NpcId) -> bool {
        self.player || (self.pirate && !(id.slot() == 4 && id.hull() == "SH031"))
    }
}
impl State {
    fn response(&self, system: SystemId, through: u64, external: bool) -> Response {
        let innocent = |victim: NpcId| victim.system == system && victim.slot() != 2;
        Response {
            player: external
                || self.shots.iter().any(|s| {
                    s.world_tick <= through
                        && innocent(s.victim)
                        && matches!(s.source, BeamSource::Player { .. })
                })
                || self
                    .missile_hits
                    .iter()
                    .any(|h| h.world_tick <= through && innocent(h.victim)),
            pirate: self.shots.iter().any(|s| {
                s.world_tick <= through
                    && innocent(s.victim)
                    && matches!(s.source,BeamSource::Npc(id) if id.slot()==2)
            }) || self.player_hits.iter().any(|h| {
                h.world_tick <= through && h.attacker.system == system && h.attacker.slot() == 2
            }),
        }
    }
    pub(crate) fn fleet_valid(
        &self,
        access: &FleetAccess,
        external: impl Fn(SystemId) -> bool,
    ) -> bool {
        self.actors.iter().flatten().all(|a| {
            if !access.contains(a.id.hull()) {
                return false;
            }
            if !a.id.police() {
                return true;
            }
            let response = self.response(a.id.system, a.born_world_tick, external(a.id.system));
            response.permits(a.id)
        }) && [SystemId::AVENOR, SystemId::RENAS, SystemId::LARERIA]
            .into_iter()
            .all(|system| self.police_fire_valid(system, external(system)))
    }

    // Authority persists once established. Test the first use against each
    // target per system, not the entire incident history for every shot.
    fn police_fire_valid(&self, system: SystemId, external: bool) -> bool {
        let player = self
            .player_hits
            .iter()
            .filter(|h| h.attacker.system == system && h.attacker.police())
            .map(|h| h.world_tick)
            .min();
        let pirate = self
            .shots
            .iter()
            .filter(|s| {
                s.victim.system == system && matches!(s.source, BeamSource::Npc(id) if id.police())
            })
            .map(|s| s.world_tick)
            .min();
        player.is_none_or(|tick| external || self.response(system, tick, false).player)
            && pirate.is_none_or(|tick| self.response(system, tick, false).pirate)
    }

    pub(super) fn dispatch(
        &mut self,
        context: &TickContext<'_>,
        i: usize,
        access: &dyn Fn() -> FleetAccess,
        external: bool,
    ) -> Result<Response, TrafficError> {
        let system = context.system;
        let clock = self.clocks[i];
        let response = self.response(system, context.world_tick, external);
        // The station protects its local approaches. Do not send a fighter
        // after a remote encounter or a pirate which has already left the area.
        let local_raid = response.pirate
            && super::length(context.player_after.position) <= 6000.0
            && self.actors.iter().flatten().any(|a| {
                a.id.system == system
                    && a.id.slot() == 2
                    && a.airborne()
                    && super::length(a.position) <= 10000.0
            });
        let alarm = response.player || local_raid;
        // One lifetime dispatch per slot. Keep the call pending if the exit is occupied.
        let (index, slot) = if alarm && self.actors[4 + i].is_none() {
            (4 + i, 3)
        } else if alarm && self.actors[7 + i].is_none() {
            (7 + i, 4)
        } else if !alarm
            && clock >= 2700
            && self.actors[10 + i].is_none()
            && (system == SystemId::LARERIA || self.seed.is_multiple_of(2))
        {
            (
                10 + i,
                5 + (super::mix(self.seed ^ u64::from(system.system)) % 3) as u8,
            )
        } else {
            return Ok(response);
        };
        if super::admission::player_approaching(context) && !response.player {
            return Ok(response);
        }
        let Some(id) = NpcId::pick(self.seed, system, slot, &access()) else {
            return Ok(response);
        };
        // A second baseline Kite answers an attack by the commander. Normal
        // pirate defence retains the earned reinforcement requirement.
        if id.police() && !response.permits(id) {
            return Ok(response);
        }
        let data = id
            .geometry(context.data)
            .ok_or(TrafficError::InvalidState)?;
        let (start, phase, speed) = if id.police() {
            let start = super::pose(NpcId::bay_start(data), 0.0);
            let mut exit = start;
            exit.position.z = data.port().center().z + BAY_CLEAR;
            if !data.motion_clear(start, exit, 0.0) {
                return Ok(response);
            }
            (start, NpcPhase::Departing, 0.0)
        } else {
            let launch = data
                .launch_start()
                .map_err(|_| TrafficError::InvalidState)?;
            let mut start = crate::station::flight_pose(launch.position, launch.orientation)
                .ok_or(TrafficError::InvalidState)?;
            start.position = id.exterior_start(start.position);
            (start, NpcPhase::Hunting, f64::from(launch.speed))
        };
        let radius = data.player_clearance_radius();
        if data.motion_clear(start, start, 0.0)
            && self.spawn_clear(context, start.position, radius)
            && (context.celestial_clear)(start.position, start.position, radius)
        {
            self.actors[index] = Some(Actor {
                id,
                phase,
                position: start.position,
                yaw: 0.0,
                speed,
                birth_clock: clock,
                born_world_tick: context.world_tick,
                sold_world_tick: None,
                manifest: CommodityId::Minerals,
                units: 0,
                wallet: 0,
                sold: false,
                resources: Resources::fresh(),
                resource_clock: clock - 1,
                aggressor: None,
                berth: None,
            });
        }
        Ok(response)
    }
}
