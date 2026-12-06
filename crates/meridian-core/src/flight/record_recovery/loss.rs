//! Original stationary actors have 100 energy and zero recharge.
use super::{INVALID, Reader, SaveError, World, Writer, geometry::Scene};
use crate::docking::RigidPose;
use crate::flight::{FireError, FlightView, OrdinaryWeapon};
use crate::navigation::SystemId;
use crate::station::recovery::RecoveryModel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderLoss {
    Destroyed,
    CarrierLost,
}
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Strike {
    pub emission: u64,
    pub clock: u64,
    pub weapon: OrdinaryWeapon,
    pub recorder: bool,
    pub(super) tick: u64,
    visit: u64,
    pos: [f32; 3],
    q: [f32; 4],
}
impl Strike {
    // Encoded ray plus the optional final loss kind, revision and clock.
    pub(in crate::flight) const MAX_SAVE_GROWTH: usize = 2 + 4 * 8 + 7 * 4 + 1 + 2 * 8;
    pub(in crate::flight) fn current(
        w: &World,
        recorder: bool,
        emission: u64,
        weapon: OrdinaryWeapon,
    ) -> Result<Self, FireError> {
        Ok(Self {
            recorder,
            emission,
            weapon,
            tick: w.state.tick,
            clock: w.combat.physical_tick(),
            visit: w.combat_identity().ok_or(FireError::NoCommander)?.visit,
            pos: w.state.position,
            q: w.state.orientation,
        })
    }
    pub(super) fn encode(self, w: &mut Writer) {
        w.bool(self.recorder);
        for n in [self.emission, self.tick, self.visit, self.clock] {
            w.u64(n);
        }
        w.u8(self.weapon.tag());
        for x in self.pos.into_iter().chain(self.q) {
            w.f32(x);
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            recorder: r.bool()?,
            emission: r.u64()?,
            tick: r.u64()?,
            visit: r.u64()?,
            clock: r.u64()?,
            weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
            pos: r.array(|r| r.f32())?,
            q: r.array(|r| r.f32())?,
        })
    }
    pub(in crate::flight) fn validate_ray(
        self,
        w: &World,
        facing: FlightView,
    ) -> Result<(), SaveError> {
        let p = w.record_recovery.0.ok_or(INVALID)?;
        if self.tick < p.issue.contact.tick
            || self.tick > w.state.tick
            || self.clock < p.issue.contact.clock
            || self.clock > w.combat.physical_tick()
            || self.visit <= p.issue.contact.dock.visit()
            || p.cancel.is_some_and(|c| self.tick >= c.contact.tick)
            || p.capture
                .is_some_and(|c| self.recorder && self.tick >= c.end.tick)
            || w.jump_journal.system_at_visit(self.visit, self.tick)? != SystemId::CELALEN
        {
            return Err(INVALID);
        }
        let ray = facing.laser_ray(crate::station::flight_pose(self.pos, self.q).ok_or(INVALID)?);
        let data = w.station_at_visit(self.visit).ok_or(INVALID)?;
        let actor_scene = Scene::deploy(data.station_pose().model_pose().map_err(|_| INVALID)?);
        let nearest = w.record_recovery.first_hit(
            actor_scene,
            ray,
            crate::flight::PULSE_RANGE,
            self.emission,
            p.capture.is_none_or(|c| self.tick < c.end.tick),
        );
        let (_, d) = nearest
            .filter(|(r, _)| *r == self.recorder)
            .ok_or(INVALID)?;
        let pos = ray.position;
        let dir = ray.orientation.z;
        let end =
            crate::docking::Vec3::new(pos.x + d * dir.x, pos.y + d * dir.y, pos.z + d * dir.z);
        if data
            .beam_block_distance(data.station_pose(), pos, dir, d)
            .map_err(|_| INVALID)?
            .is_some()
            || !w.traffic_beam_celestial_clear(SystemId::CELALEN, self.tick, pos, end)
            || !w.mining_segment_at_step(SystemId::CELALEN, self.tick, pos, end, 0.)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl super::State {
    pub(super) fn intact_before_tick(&self, recorder: bool, tick: u64) -> bool {
        let before = self
            .1
            .iter()
            .find(|s| s.tick >= tick)
            .map_or(u64::MAX, |s| s.emission);
        self.energy(recorder, before) > 0
    }
    pub(super) fn energy(&self, recorder: bool, before: u64) -> u16 {
        self.1
            .iter()
            .filter(|s| s.recorder == recorder && s.emission < before)
            .fold(10000u16, |e, s| {
                e.saturating_sub(s.weapon.damage_hundredths())
            })
    }
    fn first_hit(
        &self,
        scene: Scene,
        ray: RigidPose,
        range: f64,
        before: u64,
        in_space: bool,
    ) -> Option<(bool, f64)> {
        [
            (false, RecoveryModel::SalamanderCradle, scene.cradle),
            (true, RecoveryModel::MuskoxPackage, scene.recorder),
        ]
        .into_iter()
        .filter(|(recorder, _, _)| (!*recorder || in_space) && self.energy(*recorder, before) > 0)
        .filter_map(|(r, m, p)| Some((r, m.mesh()?.ray_distance(p, ray, range)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub(in crate::flight) fn strikes(&self) -> &[Strike] {
        &self.1
    }
}
impl World {
    pub fn recorder_source_loss(&self) -> Option<RecorderLoss> {
        self.record_recovery.0?.loss.map(|l| l.0)
    }
    pub fn recorder_cradle_intact(&self) -> bool {
        self.record_recovery.energy(false, u64::MAX) > 0
    }
    pub(in crate::flight) fn recorder_laser_contact(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(bool, f64)> {
        self.record_recovery.first_hit(
            self.recorder_encounter()?,
            ray,
            limit,
            u64::MAX,
            self.recorder_in_space(),
        )
    }
    pub(in crate::flight) fn record_recorder_strike(&mut self, s: Strike) {
        self.record_recovery.1.push(s);
        self.observe_recorder_loss();
    }
    pub(in crate::flight) fn observe_recorder_loss(&mut self) {
        let why = if self.record_recovery.energy(true, u64::MAX) == 0 {
            RecorderLoss::Destroyed
        } else if self.recorder_aboard() && !self.pulse.alive() {
            RecorderLoss::CarrierLost
        } else {
            return;
        };
        if let Some(p) = self.record_recovery.0.as_mut()
            && p.loss.is_none()
            && p.cancel.is_none()
            && let Some(a) = &mut self.commander_account
        {
            p.loss = Some((why, a.release_service_cargo(1), self.combat.physical_tick()));
            self.recorder_pending = None;
        }
    }
}
