//! Source-owned encounter admission and local SH061 body in the main station frame.
use super::ark::Registration;
use crate::docking::{RigidPose, Vec3};
use crate::flight::World;
use crate::navigation::SystemId;
use crate::saiga::SaigaHullSource;
use crate::save::{Reader, SaveError, Writer};
use crate::station::{FlightMode, OriginalStationData};
use std::sync::OnceLock;

const INVALID: SaveError = SaveError::InvalidState("Enlirin SH061 local admission");
const INITIAL_DELAY: u64 = 6; // The original local timer's 0.1 s at 60 Hz.
const OFFSET: Vec3 = Vec3::new(10000.0, 10000.0, 3000.0);

pub(super) fn geometry() -> Option<&'static SaigaHullSource> {
    static SOURCE: OnceLock<Result<SaigaHullSource, crate::mule::EnvelopeError>> = OnceLock::new();
    SOURCE.get_or_init(SaigaHullSource::bundled).as_ref().ok()
}

pub(super) fn station_pose(data: &OriginalStationData) -> Option<RigidPose> {
    let frame = data.station_pose().model_pose().ok()?;
    let offset = frame.orientation.apply(OFFSET);
    Some(RigidPose {
        position: Vec3::new(
            frame.position.x + offset.x,
            frame.position.y + offset.y,
            frame.position.z + offset.z,
        ),
        orientation: frame.orientation,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::flight) struct Admission {
    visit: u64,
    tick: u64,
    pub(super) clock: u64,
}
impl Admission {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.tick);
        w.u64(self.clock);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
        })
    }
    pub(in crate::flight) fn validate(
        self,
        registration: &Registration,
        world: &World,
    ) -> Result<(), SaveError> {
        let source = registration.authorization;
        let current = world.navigation.ok_or(INVALID)?.snapshot(0);
        let (jumps, arrival) = world.jump_journal.visit_origin(self.visit);
        let berth = self
            .visit
            .checked_sub(jumps)
            .and_then(|n| n.checked_sub(1))
            .ok_or(INVALID)?;
        let origin = world
            .damage
            .berth_clock(berth)
            .ok_or(INVALID)?
            .max(arrival.unwrap_or(0));
        if self.visit <= source.dock.visit()
            || self.visit > current.visit
            || self.tick > world.state.tick
            || self.clock > world.combat.physical_tick()
            || self
                .tick
                .checked_sub(source.tick)
                .is_none_or(|t| t < INITIAL_DELAY)
            || self
                .clock
                .checked_sub(source.clock)
                .is_none_or(|t| t < INITIAL_DELAY)
            || self.clock < origin
            || self.tick.checked_sub(self.clock).is_none_or(|offset| {
                offset
                    > world
                        .state
                        .tick
                        .saturating_sub(world.combat.physical_tick())
            })
            || world
                .damage
                .berth_clock(berth + 1)
                .is_some_and(|next| self.clock >= next)
            || world.jump_journal.system_at_visit(self.visit, self.tick)? != SystemId::ENLIRIN
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

impl World {
    pub(in crate::flight) fn observe_enlirin_ark(&mut self) {
        if self.c08.ark_body.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return;
        }
        let Some(registration) = self.c08.ark.as_ref() else {
            return;
        };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        let clock = self.combat.physical_tick();
        if nav.system != SystemId::ENLIRIN
            || nav.travel.is_some()
            || clock.saturating_sub(registration.authorization.clock) < INITIAL_DELAY
            || !self
                .c08
                .seed_key
                .is_some_and(super::clinic::Consignment::aboard)
        {
            return;
        }
        // Source pose is a station-relative offset. Admit only after the original
        // station and the live player/traffic lane are clear of the actual fitted hull.
        let Some((data, hull)) = self.station_data.as_ref().zip(geometry()) else {
            return;
        };
        let Some(body) = station_pose(data) else {
            return;
        };
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return;
        };
        if data.rounded_station_motion_clear(hull.pieces(), body, body, 0.0)
            && data.rounded_ordinary_player_clear(hull.pieces(), body, player, player, 0.0)
            && self.traffic.player_motion_clear(
                nav.system,
                body.position,
                body.position,
                crate::mule::rounded_maximum_origin_radius(hull.pieces()),
            )
        {
            self.c08.ark_body = Some(Admission {
                visit: nav.visit,
                tick: self.state.tick,
                clock,
            });
        }
    }
    pub fn wayfarer_ark_pose(&self) -> Option<RigidPose> {
        let nav = self.navigation?.snapshot(0);
        if self.wayfarer_ark_destroyed() || self.state.mode == FlightMode::Docked {
            return None;
        }
        self.admitted_ark_pose_at(nav.system, self.station_data.as_ref()?, self.state.tick)
    }
    pub(in crate::flight) fn admitted_ark_pose_at(
        &self,
        system: SystemId,
        data: &OriginalStationData,
        tick: u64,
    ) -> Option<RigidPose> {
        let body = self.c08.ark_body?;
        (tick >= body.tick && !self.ark_lost_before(tick))
            .then(|| self.local_ark_pose_at(system, data, tick))
            .flatten()
    }
    fn local_ark_pose_at(
        &self,
        system: SystemId,
        data: &OriginalStationData,
        tick: u64,
    ) -> Option<RigidPose> {
        let onward = self.c08.ark_relaunch.is_some_and(|r| r.tick <= tick);
        let (leg, index) = if onward {
            (&self.c08.final_leg, 1)
        } else {
            (&self.c08.first_leg, 0)
        };
        let route = &self.c08.ark.as_ref()?.route;
        if system == *route.get(index + 1)? {
            let arrival = leg.arrival?;
            return (tick >= arrival.tick)
                .then(|| leg.course.pose_at(tick))
                .flatten();
        }
        if system != *route.get(index)?
            || leg.motion.departed().is_some_and(|(left, _)| tick >= left)
        {
            return None;
        }
        let mut pose = if onward {
            self.ark_egress_pose(tick)?
        } else {
            station_pose(data)?
        };
        pose.position = super::ark_passage::forward(pose, leg.motion.distance_at(tick));
        Some(pose)
    }
    pub(in crate::flight) fn ark_blocks_motion(
        &self,
        system: SystemId,
        tick: u64,
        data: &OriginalStationData,
        before: RigidPose,
        after: RigidPose,
        angle: f64,
    ) -> bool {
        if self.ark_lost_before(tick) {
            return false;
        }
        // The player's sweep precedes the ark update at this tick.
        let Some(pose) = tick
            .checked_sub(1)
            .and_then(|opening| self.admitted_ark_pose_at(system, data, opening))
        else {
            return false;
        };
        !Some(pose).zip(geometry()).is_some_and(|(pose, hull)| {
            data.rounded_ordinary_player_clear(hull.pieces(), pose, before, after, angle)
        })
    }
}
