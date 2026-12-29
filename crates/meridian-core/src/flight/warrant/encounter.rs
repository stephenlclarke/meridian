//! Replay the original attack intent from the flight producer's accepted pilot inputs.
use super::super::{
    FlightDynamics, FlightMode, Snapshot,
    solar::{Motion, MotionFrame},
};
use super::{INVALID, Issue, Reader, SaveError, SystemId, World, Writer};
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::traffic::NpcId;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarrantActor {
    pub id: NpcId,
    pub issue_revision: u64,
    pub pose: RigidPose,
    pub velocity: Vec3,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    pose: RigidPose,
    velocity: Vec3,
}
#[derive(Clone, Debug)]
struct Sortie {
    visit: u64,
    tick: u64,
    end_tick: u64,
    opening: MotionFrame,
    motions: Vec<(Motion, u32)>,
}
#[derive(Clone, Copy)]
enum Step {
    Idle,
    Continue(Motion),
    Admit,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Encounter {
    sorties: Arc<Vec<Sortie>>,
    // Caches are rebuilt independently from the saved physical controls.
    current: Option<Body>,
}
fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}
fn scale(v: Vec3, n: f64) -> Vec3 {
    Vec3::new(v.x * n, v.y * n, v.z * n)
}
impl Body {
    fn admitted(player: RigidPose) -> Self {
        Self {
            pose: RigidPose {
                position: add(player.position, scale(player.orientation.z, 3000.)),
                orientation: player.orientation,
            },
            velocity: Vec3::new(0., 0., 0.),
        }
    }
    fn advance(&mut self, player: RigidPose) {
        const DT: f64 = 1. / 60.;
        let to = sub(player.position, self.pose.position);
        let local = self.pose.orientation.inverse_coordinates(to);
        if to.dot(to) > 1e-12 {
            let pitch = (-local.y.atan2(local.x.hypot(local.z))).clamp(-DT, DT);
            let yaw = (-local.x.atan2(local.z)).clamp(-DT, DT);
            let (sp, cp) = pitch.sin_cos();
            let (sy, cy) = yaw.sin_cos();
            let basis = self.pose.orientation;
            self.pose.orientation = Basis3 {
                x: basis.apply(Vec3::new(cy, 0., sy)),
                y: basis.apply(Vec3::new(-sp * sy, cp, sp * cy)),
                z: basis.apply(Vec3::new(-cp * sy, -sp, cp * cy)),
            };
        }
        let change = sub(scale(self.pose.orientation.z, 100.), self.velocity);
        let length = change.dot(change).sqrt();
        if length > 0. {
            self.velocity = add(self.velocity, scale(change, (50. * DT / length).min(1.)));
        }
        self.pose.position = add(self.pose.position, scale(self.velocity, DT));
    }
}
impl Sortie {
    fn extends_run(&self, motion: Motion) -> bool {
        self.motions
            .last()
            .is_some_and(|&(last, count)| last == motion && count < u32::MAX)
    }

    fn record(&mut self, motion: Motion, tick: u64) {
        self.end_tick = tick;
        if self.extends_run(motion)
            && let Some((_, count)) = self.motions.last_mut()
        {
            *count += 1;
        } else {
            self.motions.push((motion, 1));
        }
    }
    fn encode(&self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.tick);
        self.opening.encode(w);
        w.u16(self.motions.len() as u16);
        for &(motion, count) in &self.motions {
            Self::encode_run(w, motion, count);
        }
    }

    fn encode_run(w: &mut Writer, motion: Motion, count: u32) {
        motion.encode(w);
        w.u32(count);
    }

    fn replay(&self, body: &mut Body, hull: FlightDynamics, stop: u64) -> Result<(), SaveError> {
        let mut player = self.opening;
        let mut tick = self.tick;
        for &(motion, count) in &self.motions {
            for _ in 0..count {
                if tick == stop {
                    return Ok(());
                }
                let next = player.advance(motion, hull).ok_or(INVALID)?;
                let pose = next.pose().ok_or(INVALID)?;
                if motion == Motion::LocalJump
                    && super::super::local_jump::within_actor_lock(
                        player.pose().ok_or(INVALID)?.position,
                        pose.position,
                        body.pose.position,
                    )
                {
                    return Err(INVALID);
                }
                player = next;
                body.advance(pose);
                tick = tick.checked_add(1).ok_or(INVALID)?;
            }
        }
        Ok(())
    }
}
impl Encounter {
    pub(super) fn has_arrival(&self) -> bool {
        !self.sorties.is_empty()
    }

    fn next_step(
        &self,
        prev_entered: bool,
        visit: u64,
        next: Snapshot,
        motion: Option<Motion>,
    ) -> Step {
        if next.mode != FlightMode::Flight {
            return Step::Idle;
        }
        match self.sorties.last().filter(|s| s.visit == visit) {
            Some(sortie) if prev_entered && sortie.end_tick.checked_add(1) == Some(next.tick) => {
                motion.map_or(Step::Idle, Step::Continue)
            }
            None if !prev_entered => Step::Admit,
            _ => Step::Idle,
        }
    }

    pub(super) fn step_growth(
        &self,
        prev_entered: bool,
        visit: u64,
        next: Snapshot,
        motion: Option<Motion>,
    ) -> usize {
        let mut writer = Writer::new();
        match self.next_step(prev_entered, visit, next, motion) {
            Step::Admit => Sortie {
                visit,
                tick: next.tick,
                end_tick: next.tick,
                opening: next.into(),
                motions: Vec::new(),
            }
            .encode(&mut writer),
            Step::Continue(motion)
                if self.sorties.last().is_some_and(|s| !s.extends_run(motion)) =>
            {
                Sortie::encode_run(&mut writer, motion, 1);
            }
            _ => {}
        }
        writer.bytes.len()
    }

    pub(super) fn step(
        &mut self,
        prev_entered: bool,
        visit: u64,
        next: Snapshot,
        motion: Option<Motion>,
    ) -> Result<bool, SaveError> {
        let step = self.next_step(prev_entered, visit, next, motion);
        if matches!(step, Step::Idle) {
            return Ok(false);
        }
        let frame = MotionFrame::from(next);
        let player = frame.pose().ok_or(INVALID)?;
        match step {
            Step::Continue(motion) => {
                let body = self.current.as_mut().ok_or(INVALID)?;
                Arc::make_mut(&mut self.sorties)
                    .last_mut()
                    .ok_or(INVALID)?
                    .record(motion, next.tick);
                body.advance(player);
            }
            Step::Admit => {
                self.current.get_or_insert_with(|| Body::admitted(player));
                Arc::make_mut(&mut self.sorties).push(Sortie {
                    visit,
                    tick: next.tick,
                    end_tick: next.tick,
                    opening: frame,
                    motions: Vec::new(),
                });
            }
            Step::Idle => {}
        }
        Ok(matches!(step, Step::Continue(_)))
    }
    fn historical(&self, world: &World, visit: u64, tick: u64) -> Option<Body> {
        let mut body = None;
        for s in self.sorties.iter() {
            let value = body.get_or_insert(Body::admitted(s.opening.pose()?));
            let end = s.end_tick;
            if s.visit == visit {
                if !(s.tick..=end).contains(&tick) {
                    return None;
                }
                s.replay(value, world.flight_dynamics_at_visit(visit), tick)
                    .ok()?;
                return Some(*value);
            }
            s.replay(value, world.flight_dynamics_at_visit(s.visit), end)
                .ok()?;
        }
        None
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u16(self.sorties.len() as u16);
        for s in self.sorties.iter() {
            s.encode(w);
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>, remaining_steps: &mut u64) -> Result<Self, SaveError> {
        let mut sorties = vec![];
        for _ in 0..r.u16()? {
            let visit = r.u64()?;
            let tick = r.u64()?;
            let opening = MotionFrame::decode(r)?;
            let mut end_tick = tick;
            let mut motions = vec![];
            for _ in 0..r.u16()? {
                let m = Motion::decode(r)?;
                let n = r.u32()?;
                if n == 0 {
                    return Err(INVALID);
                }
                *remaining_steps = remaining_steps.checked_sub(u64::from(n)).ok_or(INVALID)?;
                end_tick = end_tick.checked_add(u64::from(n)).ok_or(INVALID)?;
                motions.push((m, n));
            }
            sorties.push(Sortie {
                visit,
                tick,
                end_tick,
                opening,
                motions,
            });
        }
        Ok(Self {
            sorties: Arc::new(sorties),
            current: None,
        })
    }
    fn validate(&self, w: &World, issue: &Issue) -> Result<Option<Body>, SaveError> {
        let mut last = issue.open.tick;
        let mut prior_visit = issue.open.dock.visit();
        let mut body = None;
        for s in self.sorties.iter() {
            let end = s.end_tick;
            if s.visit <= prior_visit
                || s.tick <= last
                || end > w.state.tick
                || issue.close.is_some_and(|(p, _)| end >= p.tick)
                || w.jump_journal.system_at_visit(s.visit, s.tick)? != SystemId::RENAS
                || w.jump_journal.system_at_visit(s.visit, end)? != SystemId::RENAS
            {
                return Err(INVALID);
            }
            if body.is_none() {
                let timing = w
                    .jump_journal
                    .completed_timing(s.visit.checked_sub(1).ok_or(INVALID)?)?
                    .ok_or(INVALID)?;
                if timing.destination != SystemId::RENAS || timing.arrival_tick != s.tick {
                    return Err(INVALID);
                }
                let pose = s.opening.pose().ok_or(INVALID)?;
                if pose.position != Vec3::new(0., 0., 16000.)
                    || pose.orientation.z != Vec3::new(0., 0., -1.)
                {
                    return Err(INVALID);
                }
                body = Some(Body::admitted(pose));
            }
            s.replay(
                body.as_mut().ok_or(INVALID)?,
                w.flight_dynamics_at_visit(s.visit),
                end,
            )?;
            last = end;
            prior_visit = s.visit;
        }
        Ok(body)
    }
}
impl World {
    pub fn warrant_actor(&self) -> Option<WarrantActor> {
        let owner = self.combat_identity()?;
        let index = self.warrant.issues.len().checked_sub(1)?;
        let issue = &self.warrant.issues[index];
        if owner.system != SystemId::RENAS
            || self.state.mode != FlightMode::Flight
            || issue.close.is_some()
        {
            return None;
        }
        let sortie = issue.encounter.sorties.last()?;
        if sortie.visit != owner.visit || sortie.end_tick != self.state.tick {
            return None;
        }
        let body = issue.encounter.current?;
        Some(WarrantActor {
            id: NpcId::warrant(owner.owner, index)?,
            issue_revision: issue.open.revision,
            pose: body.pose,
            velocity: body.velocity,
        })
    }
    pub fn historic_warrant_actor(
        &self,
        id: NpcId,
        issue_revision: u64,
        visit: u64,
        tick: u64,
        emission: u64,
    ) -> Option<WarrantActor> {
        if emission > self.combat.emissions {
            return None;
        }
        let (index, issue) = self
            .warrant
            .issues
            .iter()
            .enumerate()
            .find(|(_, i)| i.open.revision == issue_revision)?;
        if id != NpcId::warrant(self.commander_id()?.seed(), index)?
            || issue.close.is_some_and(|(p, _)| tick >= p.tick)
        {
            return None;
        }
        let body = issue.encounter.historical(self, visit, tick)?;
        Some(WarrantActor {
            id,
            issue_revision,
            pose: body.pose,
            velocity: body.velocity,
        })
    }
    pub(in crate::flight) fn restore_warrant_motion(&mut self) -> Result<(), SaveError> {
        for index in 0..self.warrant.issues.len() {
            let issue = &self.warrant.issues[index];
            self.warrant.issues[index].encounter.current = issue.encounter.validate(self, issue)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlightInput;

    #[test]
    fn preflight_matches_wire_growth_for_admission_contiguous_and_changed_controls() {
        let mut encounter = Encounter::default();
        let encoded_len = |encounter: &Encounter| {
            let mut wire = Writer::new();
            encounter.encode(&mut wire);
            wire.bytes.len()
        };
        let mut next = World::new_commander(9012)
            .unwrap_or_else(|error| panic!("{error:?}"))
            .snapshot();
        next.mode = FlightMode::Flight;
        let idle = Motion::Active(FlightInput::default());
        let turned = Motion::Active(FlightInput {
            yaw: 0.25,
            ..FlightInput::default()
        });
        for (same_visit, motion, expected) in [
            (false, None, 50),
            (true, Some(idle), 22),
            (true, Some(idle), 0),
            (true, Some(turned), 22),
        ] {
            let start = encoded_len(&encounter);
            next.tick += 1;
            assert_eq!(encounter.step_growth(same_visit, 3, next, motion), expected);
            encounter
                .step(same_visit, 3, next, motion)
                .unwrap_or_else(|error| panic!("{error:?}"));
            assert_eq!(encoded_len(&encounter) - start, expected);
        }
    }

    #[test]
    fn compressed_warrant_motion_cannot_exceed_the_shared_replay_budget() {
        let mut wire = Writer::new();
        wire.u16(1);
        let motion = Motion::Active(FlightInput::default());
        Sortie {
            visit: 3,
            tick: 20,
            end_tick: 20 + u64::from(u32::MAX),
            opening: MotionFrame {
                position: [0.0; 3],
                speed: 0.0,
                orientation: [0.0, 0.0, 0.0, 1.0],
            },
            motions: vec![(motion, u32::MAX)],
        }
        .encode(&mut wire);
        let mut remaining = super::super::REPLAY_STEP_LIMIT;
        assert!(matches!(
            Encounter::decode(&mut Reader::new(&wire.bytes), &mut remaining),
            Err(INVALID)
        ));
    }
}
