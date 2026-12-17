//! Replay the original attack intent from the flight producer's accepted pilot inputs.
use super::super::{
    FlightMode, PlayerHullKind, Snapshot,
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
    opening: MotionFrame,
    motions: Vec<(Motion, u32)>,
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
    fn end(&self) -> Option<u64> {
        self.motions
            .iter()
            .try_fold(self.tick, |t, (_, steps)| t.checked_add(u64::from(*steps)))
    }
    fn record(&mut self, motion: Motion) {
        if let Some((last, count)) = self.motions.last_mut()
            && *last == motion
            && *count < u32::MAX
        {
            *count += 1;
        } else {
            self.motions.push((motion, 1));
        }
    }
    fn replay(&self, body: &mut Body, hull: PlayerHullKind, stop: u64) -> Result<(), SaveError> {
        let mut player = self.opening;
        let mut tick = self.tick;
        for &(motion, count) in &self.motions {
            for _ in 0..count {
                if tick == stop {
                    return Ok(());
                }
                player = player.advance(motion, hull).ok_or(INVALID)?;
                body.advance(player.pose().ok_or(INVALID)?);
                tick = tick.checked_add(1).ok_or(INVALID)?;
            }
        }
        Ok(())
    }
}
impl Encounter {
    pub(super) fn step(
        &mut self,
        prev_entered: bool,
        visit: u64,
        next: Snapshot,
        motion: Option<Motion>,
    ) -> Result<(), SaveError> {
        if next.mode != FlightMode::Flight {
            return Ok(());
        }
        let frame = MotionFrame::from(next);
        let player = frame.pose().ok_or(INVALID)?;
        let sorties = Arc::make_mut(&mut self.sorties);
        if let Some(s) = sorties.last_mut()
            && s.visit == visit
            && prev_entered
        {
            let Some(motion) = motion else {
                return Ok(());
            };
            s.record(motion);
            self.current.as_mut().ok_or(INVALID)?.advance(player);
        } else if sorties.last().is_none_or(|s| s.visit != visit) {
            if self.current.is_none() {
                self.current = Some(Body::admitted(player));
            }
            sorties.push(Sortie {
                visit,
                tick: next.tick,
                opening: frame,
                motions: vec![],
            });
        }
        Ok(())
    }
    fn historical(&self, world: &World, visit: u64, tick: u64) -> Option<Body> {
        let mut body = None;
        for s in self.sorties.iter() {
            let value = body.get_or_insert(Body::admitted(s.opening.pose()?));
            let end = s.end()?;
            if s.visit == visit {
                if !(s.tick..=end).contains(&tick) {
                    return None;
                }
                s.replay(value, world.hull_at_visit(visit), tick).ok()?;
                return Some(*value);
            }
            s.replay(value, world.hull_at_visit(s.visit), end).ok()?;
        }
        None
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u16(self.sorties.len() as u16);
        for s in self.sorties.iter() {
            w.u64(s.visit);
            w.u64(s.tick);
            s.opening.encode(w);
            w.u16(s.motions.len() as u16);
            for &(motion, count) in &s.motions {
                motion.encode(w);
                w.u32(count);
            }
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let mut sorties = vec![];
        for _ in 0..r.u16()? {
            let visit = r.u64()?;
            let tick = r.u64()?;
            let opening = MotionFrame::decode(r)?;
            let mut motions = vec![];
            for _ in 0..r.u16()? {
                let m = Motion::decode(r)?;
                let n = r.u32()?;
                if n == 0 {
                    return Err(INVALID);
                }
                motions.push((m, n));
            }
            sorties.push(Sortie {
                visit,
                tick,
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
            let end = s.end().ok_or(INVALID)?;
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
            s.replay(body.as_mut().ok_or(INVALID)?, w.hull_at_visit(s.visit), end)?;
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
            || issue.encounter.sorties.last()?.visit != owner.visit
        {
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
