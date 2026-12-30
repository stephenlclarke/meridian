//! Source registration at the original Cevilis main orbital in an earned career.
use crate::{
    flight::World,
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    station::FlightMode,
};

const INVALID: SaveError = SaveError::InvalidState("C08 Cevilis custodian registration");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::flight) struct Registration {
    pub(super) visit: u64,
    pub(super) tick: u64,
    pub(super) clock: u64,
}

impl Registration {
    pub(in crate::flight) fn follows(self, first: Self) -> bool {
        self.tick > first.tick
            && self.visit >= first.visit
            && self.clock.checked_sub(first.clock).is_some_and(|t| t >= 6)
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.tick);
        w.u64(self.clock);
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>, world: &World) -> Result<Self, SaveError> {
        let entry = Self {
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
        };
        let (received, _) = world
            .c08
            .seed_key
            .and_then(super::clinic::Consignment::received)
            .ok_or(INVALID)?;
        let (jumps, arrival) = world.jump_journal.visit_origin(entry.visit);
        let sequence = entry
            .visit
            .checked_sub(jumps)
            .and_then(|n| n.checked_sub(1))
            .ok_or(INVALID)?;
        let clock = world
            .damage
            .berth_clock(sequence)
            .ok_or(INVALID)?
            .max(arrival.unwrap_or(0));
        if !world.ark_ready_at_lareria()
            || entry.visit <= received.dock.visit()
            || entry.tick <= received.tick
            || entry.clock <= received.clock
            || entry.clock < clock
            || entry.clock > world.combat.physical_tick()
            || entry.tick > world.state.tick
            || entry
                .tick
                .checked_sub(entry.clock)
                .is_none_or(|offset| offset > world.state.tick - world.combat.physical_tick())
            || world
                .damage
                .berth_clock(sequence + 1)
                .is_some_and(|next| entry.clock >= next)
            || world
                .jump_journal
                .system_at_visit(entry.visit, entry.tick)?
                != SystemId::CEVILIS
        {
            return Err(INVALID);
        }
        Ok(entry)
    }
}

impl World {
    pub(in crate::flight) fn observe_cevilis_custodian(&mut self) {
        if self.c08.crew_admission.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || self.wayfarer_ark_returned_escrow_tenths().is_none()
            || (self.c08.crew_log.is_none()
                && self.original_service_occupancy().0
                    >= super::super::flight_reception::MAX_RECORDS)
        {
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system == SystemId::CEVILIS && nav.travel.is_none() && self.state.station.is_some() {
            let scene = Registration {
                visit: nav.visit,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            };
            if self.c08.crew_log.is_some() {
                self.try_cevilis_admission(scene);
            } else {
                self.c08.crew_log = Some(scene);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CevilisRole {
    Tender,
    Launch,
    Recorder,
}
impl CevilisRole {
    const ALL: [Self; 3] = [Self::Tender, Self::Launch, Self::Recorder];
    pub(super) fn pieces(self) -> Option<&'static [crate::mule::SmoothPiece]> {
        use crate::mule::SmoothPiece;
        use std::sync::OnceLock;
        static OKAPI: OnceLock<Option<OkapiHullSource>> = OnceLock::new();
        static RECORDER: OnceLock<Option<Vec<SmoothPiece>>> = OnceLock::new();
        if self != Self::Recorder {
            return OKAPI
                .get_or_init(|| OkapiHullSource::bundled().ok())
                .as_ref()
                .map(|s| s.pieces().as_slice());
        }
        RECORDER
            .get_or_init(|| {
                let hull = crate::muskox::MuskoxHullSource::bundled().ok()?;
                hull.pieces()
                    .iter()
                    .map(|piece| {
                        SmoothPiece::new(
                            piece
                                .source_points()
                                .iter()
                                .map(|v| Vec3::new(v.x * 0.2, v.y * 0.2, v.z * 0.2))
                                .collect(),
                            piece.rounding_metres() * 0.2,
                        )
                        .ok()
                    })
                    .collect()
            })
            .as_deref()
    }
    fn offset(self) -> Vec3 {
        match self {
            Self::Tender => Vec3::new(60000., 20000., 0.),
            Self::Launch => Vec3::new(60300., 20000., 0.),
            Self::Recorder => Vec3::new(60000., 20000., 100.),
        }
    }
    pub(super) fn pose(self, data: &OriginalStationData) -> Option<RigidPose> {
        let frame = data.station_pose().model_pose().ok()?;
        let v = frame.orientation.apply(self.offset());
        Some(RigidPose {
            position: Vec3::new(
                frame.position.x + v.x,
                frame.position.y + v.y,
                frame.position.z + v.z,
            ),
            orientation: frame.orientation,
        })
    }
}

/// All three objects retain their own identity in the issuing commander's single consignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CevilisActor {
    pub owner: u64,
    pub role: CevilisRole,
    pub pose: RigidPose,
    pub crew: u8,
    pub present: bool,
}

use crate::{
    docking::{RigidPose, Vec3},
    okapi::OkapiHullSource,
    station::OriginalStationData,
};

impl World {
    fn try_cevilis_admission(&mut self, scene: Registration) {
        let Some(registered) = self.c08.crew_log else {
            return;
        };
        if self.c08.crew_admission.is_some() || scene.clock.saturating_sub(registered.clock) < 6 {
            return;
        }
        let Some(data) = self.station_data.as_ref() else {
            return;
        };
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return;
        };
        let Some(sky) = self.celestial_snapshot() else {
            return;
        };
        for role in CevilisRole::ALL {
            let Some((body, pieces)) = role.pose(data).zip(role.pieces()) else {
                return;
            };
            let radius = crate::mule::rounded_maximum_origin_radius(pieces);
            let p = [
                body.position.x as f32,
                body.position.y as f32,
                body.position.z as f32,
            ];
            if !data.rounded_station_motion_clear(pieces, body, body, 0.)
                || !data.rounded_ordinary_player_clear(pieces, body, player, player, 0.)
                || !self.traffic.player_motion_clear(
                    SystemId::CEVILIS,
                    body.position,
                    body.position,
                    radius,
                )
                || sky.blocks_motion(p, p, radius)
            {
                return;
            }
        }
        self.c08.crew_admission = Some(scene);
    }
    pub fn wayfarer_cevilis_actors(&self) -> Option<[CevilisActor; 3]> {
        self.c08.crew_admission?;
        let system = self.navigation?.snapshot(0).system;
        if self.state.mode != FlightMode::Flight
            || (system != SystemId::CEVILIS && self.wayfarer_rescue_arrival() != Some(system))
        {
            return None;
        }
        let owner = self.commander_id()?.seed();
        let data = self.station_data.as_ref()?;
        let actor = |role: CevilisRole| {
            Some(CevilisActor {
                owner,
                role,
                present: (role != CevilisRole::Launch || !self.wayfarer_launch_lost())
                    && (role != CevilisRole::Recorder || self.c08.recorder.is_none())
                    && self
                        .cevilis_actor_pose(role, system, data, self.state.tick)
                        .is_some(),
                pose: self
                    .cevilis_actor_pose(role, system, data, self.state.tick)
                    .or_else(|| role.pose(data))?,
                crew: if role == CevilisRole::Launch && !self.wayfarer_launch_lost() {
                    2
                } else {
                    0
                },
            })
        };
        Some([
            actor(CevilisRole::Tender)?,
            actor(CevilisRole::Launch)?,
            actor(CevilisRole::Recorder)?,
        ])
    }
}

impl World {
    pub(in crate::flight) fn induction_actor_blocks_motion(
        &self,
        system: SystemId,
        tick: u64,
        data: &OriginalStationData,
        before: RigidPose,
        after: RigidPose,
        angle: f64,
    ) -> bool {
        if self.glass_blocks_motion(data, before, after, angle)
            || self.enron_blocks_motion(system, tick, data, before, after, angle)
            || self.ark_blocks_motion(system, tick, data, before, after, angle)
        {
            return true;
        }
        if self.c08.crew_admission.is_none_or(|a| tick <= a.tick) {
            return false;
        }
        CevilisRole::ALL.iter().any(|role| {
            if *role == CevilisRole::Launch && self.launch_lost_before(tick) {
                return false;
            }
            if *role == CevilisRole::Recorder && self.c08.recorder.is_some_and(|r| tick > r.tick())
            {
                return false;
            }
            let Some(body) = self.cevilis_actor_pose(*role, system, data, tick.saturating_sub(1))
            else {
                return false;
            };
            role.pieces().is_none_or(|parts| {
                !data.rounded_ordinary_player_clear(parts, body, before, after, angle)
            })
        })
    }
}
