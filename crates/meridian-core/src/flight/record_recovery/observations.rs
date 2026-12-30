//! Two actual physics boundaries identify the selected original. A later interval handles transfer.
use super::{INVALID, Reader, SaveError, World, Writer, geometry::Scene};
use crate::docking::RigidPose;
use crate::flight::{DISTANCE_PER_SPEED_UNIT, FlightView};
use crate::navigation::SystemId;
use crate::station::flight_pose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::flight) struct Sample {
    pub visit: u64,
    pub revision: u64,
    pub tick: u64,
    pub clock: u64,
    pos: [f32; 3],
    q: [f32; 4],
    speed: f32,
}
impl Sample {
    pub fn encode(self, w: &mut Writer) {
        for n in [self.visit, self.revision, self.tick, self.clock] {
            w.u64(n);
        }
        for v in self.pos.into_iter().chain(self.q).chain([self.speed]) {
            w.f32(v);
        }
    }
    pub fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            revision: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
            pos: r.array(|r| r.f32())?,
            q: r.array(|r| r.f32())?,
            speed: r.f32()?,
        })
    }
    fn pose(self) -> Option<RigidPose> {
        ((self.q.iter().map(|v| v * v).sum::<f32>() - 1.).abs() <= 1e-5
            && self.pos.iter().all(|v| v.is_finite())
            && self.speed.is_finite()
            && self.speed >= 0.)
            .then_some(())?;
        flight_pose(self.pos, self.q)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::flight) struct Interval {
    pub start: Sample,
    pub end: Sample,
    input: crate::FlightInput,
}
impl Interval {
    pub fn encode(self, w: &mut Writer) {
        self.start.encode(w);
        self.end.encode(w);
        for axis in [
            self.input.pitch,
            self.input.yaw,
            self.input.roll,
            self.input.throttle,
        ] {
            w.f32(axis);
        }
        w.bool(self.input.brake);
    }
    pub fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            start: Sample::decode(r)?,
            end: Sample::decode(r)?,
            input: crate::FlightInput {
                pitch: r.f32()?,
                yaw: r.f32()?,
                roll: r.f32()?,
                throttle: r.f32()?,
                brake: r.bool()?,
            },
        })
    }
    pub fn validate(self, w: &World, scan: bool) -> Result<(), SaveError> {
        let (a, b) = (self.start, self.end);
        let p = w.record_recovery.0.ok_or(INVALID)?;
        if a.visit != b.visit
            || a.visit <= p.issue.contact.dock.visit()
            || a.revision != b.revision
            || a.revision < p.issue.revision
            || b.revision > w.commander_account.as_ref().ok_or(INVALID)?.revision()
            || a.tick.checked_add(1) != Some(b.tick)
            || a.clock.checked_add(1) != Some(b.clock)
            || a.clock <= p.issue.contact.clock
            || b.clock > w.combat.physical_tick()
            || w.jump_journal.system_at_visit(a.visit, a.tick)? != SystemId::CELALEN
            || w.jump_journal.system_at_visit(b.visit, b.tick)? != SystemId::CELALEN
        {
            return Err(INVALID);
        }
        let ledger = w
            .modular
            .ledger_at_revision(p.issue.contact.dock.owner().seed(), a.revision)?;
        if super::TOOL_SLOTS
            .into_iter()
            .any(|s| ledger.fitted(s).is_none())
        {
            return Err(INVALID);
        }
        let data = w.station_at_visit(a.visit).ok_or(INVALID)?;
        let scene = Scene::deploy(data.station_pose().model_pose().map_err(|_| INVALID)?);
        let orientation_a = a.pose().ok_or(INVALID)?;
        let orientation_b = b.pose().ok_or(INVALID)?;
        let hull = w.flight_dynamics_at_visit(a.visit);
        let start = crate::flight::solar::MotionFrame {
            position: a.pos,
            orientation: a.q,
            speed: a.speed,
        };
        let replay = start
            .advance(crate::flight::solar::Motion::Active(self.input), hull)
            .ok_or(INVALID)?;
        if replay.position != b.pos || replay.orientation != b.q || replay.speed != b.speed {
            return Err(INVALID);
        }
        let (_, _, pitch, yaw, roll) = hull.flight_rates();
        let angular_speed = self.input.pitch.abs() * pitch
            + self.input.yaw.abs() * yaw
            + self.input.roll.abs() * roll;
        if scan {
            for ray in [orientation_a, orientation_b] {
                let block = data
                    .beam_block_distance(
                        data.station_pose(),
                        ray.position,
                        ray.orientation.z,
                        1500.,
                    )
                    .map_err(|_| INVALID)?;
                scene.sight_distance(ray, block).ok_or(INVALID)?;
            }
        } else {
            scene
                .scoop_speed(
                    orientation_b,
                    f64::from(b.speed * DISTANCE_PER_SPEED_UNIT),
                    f64::from(angular_speed),
                )
                .ok_or(INVALID)?;
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn recorder_sample(&self, end: bool) -> Option<Sample> {
        let p = self.record_recovery.0?;
        if p.loss.is_some()
            || p.capture.is_some()
            || p.cancel.is_some()
            || self.is_paused()
            || self.emp.electrical_disabled()
            || self
                .navigation
                .is_some_and(|nav| nav.snapshot(0).travel.is_some())
        {
            return None;
        }
        let scene = self.recorder_encounter()?;
        let id = self.combat_identity()?;
        let ray = flight_pose(self.state.position, self.state.orientation)?;
        if p.scan.is_none() {
            if !self.recorder_cradle_intact()
                || self.flight_view() != FlightView::Front
                || !self.selected_recorder(id.visit)
            {
                return None;
            }
            let data = self.station_data.as_ref()?;
            let dir = ray.orientation.z;
            let origin = ray.position;
            let blocker = data
                .beam_block_distance(data.station_pose(), origin, dir, 1500.)
                .ok()?;
            let range = scene.sight_distance(ray, blocker)?;
            let end = crate::docking::Vec3::new(
                origin.x + dir.x * range,
                origin.y + dir.y * range,
                origin.z + dir.z * range,
            );
            if !self.traffic_beam_celestial_clear(id.system, self.state.tick, origin, end)
                || !self.mining_segment_at_step(id.system, self.state.tick, origin, end, 0.)
                || self
                    .missiles
                    .beam_scene(id.visit)
                    .into_iter()
                    .any(|(_, pose)| {
                        World::emp_missile_distance(pose, origin, dir, range).is_some()
                    })
            {
                return None;
            }
            for actor in self
                .traffic_snapshot()
                .into_iter()
                .flat_map(|s| s.actors)
                .filter(|a| a.phase != crate::traffic::NpcPhase::Complete)
            {
                if actor
                    .id
                    .geometry(data)?
                    .player_beam_distance(actor.pose, origin, dir, range)
                    .ok()?
                    .is_some()
                {
                    return None;
                }
            }
        } else if end
            && scene
                .scoop_speed(
                    ray,
                    f64::from(self.state.speed * DISTANCE_PER_SPEED_UNIT),
                    0.,
                )
                .is_none()
        {
            return None;
        }
        self.recorder_tool_ids()?;
        Some(Sample {
            visit: id.visit,
            revision: self.commander_account.as_ref()?.revision(),
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
            pos: self.state.position,
            q: self.state.orientation,
            speed: self.state.speed,
        })
    }
    pub(in crate::flight) fn observe_recorder(
        &mut self,
        start: Option<Sample>,
        motion: Option<crate::flight::solar::Motion>,
    ) {
        self.recorder_pending = None;
        let Some((start, end)) = start.zip(self.recorder_sample(true)) else {
            return;
        };
        let Some(p) = self.record_recovery.0 else {
            return;
        };
        let Some(crate::flight::solar::Motion::Active(input)) = motion else {
            return;
        };
        let interval = Interval { start, end, input };
        if p.scan.is_some_and(|s| s.end.clock > start.clock)
            || interval.validate(self, p.scan.is_none()).is_err()
        {
            return;
        }
        self.recorder_pending = Some(interval);
    }
}
