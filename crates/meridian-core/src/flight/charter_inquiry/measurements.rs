//! Completed reference observations. A bounded input trace replays all 720
//! actual intervals against the original receiver. Each second has its own
//! traffic witness. No persisted partially qualified dwell is resumed.
use super::{World, exposure::sight_interval, sight::REFERENCE_PERIOD};
use crate::{
    FlightInput,
    docking::Vec3,
    flight::solar::{Anchor, Motion},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    traffic::{MissileScene, SceneStage, segment_distance},
};

const TICKS: u16 = 720;
const CHUNK: u16 = 60;
const INVALID: SaveError = SaveError::InvalidState("C01 charter source observation");

#[derive(Debug)]
pub(super) struct Trace {
    opening: Anchor,
    peers: Vec<MissileScene>,
    controls: Vec<(u16, FlightInput)>,
    ticks: u16,
}
impl Trace {
    pub(super) fn new(opening: Anchor) -> Self {
        Self {
            opening,
            peers: Vec::new(),
            controls: Vec::new(),
            ticks: 0,
        }
    }
    pub(super) fn clear_for_step(
        &self,
        world: &World,
        observer: Anchor,
        current: &MissileScene,
        range: f64,
    ) -> bool {
        let elapsed = self.ticks % CHUNK;
        let scene = if elapsed == 0 {
            current
        } else if let Some(scene) = self.peers.last() {
            scene
        } else {
            return false;
        };
        let Some(pose) = observer.observer() else {
            return false;
        };
        let origin = pose.position;
        let d = pose.orientation.z;
        world.charter_history_clear(
            observer,
            scene,
            elapsed,
            origin,
            Vec3::new(
                origin.x + d.x * range,
                origin.y + d.y * range,
                origin.z + d.z * range,
            ),
        )
    }
    pub(super) fn push(&mut self, input: FlightInput, peers: MissileScene) {
        if self.ticks.is_multiple_of(CHUNK) {
            self.peers.push(peers);
        }
        if let Some((count, prior)) = self.controls.last_mut()
            && *prior == input
        {
            *count += 1;
        } else {
            self.controls.push((1, input));
        }
        self.ticks += 1;
    }
    fn encode(&self, w: &mut Writer) {
        self.opening.encode(w);
        for scene in &self.peers {
            scene.encode(w);
        }
        w.u16(self.controls.len() as u16);
        for &(count, input) in &self.controls {
            w.u16(count);
            Motion::Active(input).encode(w);
        }
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let mut t = Self::new(Anchor::decode(r)?);
        for _ in 0..TICKS / CHUNK {
            t.peers.push(MissileScene::decode(r)?);
        }
        let count = r.u16()?;
        if count == 0 || count > TICKS {
            return Err(INVALID);
        }
        for _ in 0..count {
            let n = r.u16()?;
            let Motion::Active(input) = Motion::decode(r)? else {
                return Err(INVALID);
            };
            if n == 0
                || n > TICKS - t.ticks
                || t.controls.last().is_some_and(|(_, last)| *last == input)
            {
                return Err(INVALID);
            }
            t.ticks += n;
            t.controls.push((n, input));
        }
        if t.ticks != TICKS {
            return Err(INVALID);
        }
        Ok(t)
    }
}
#[derive(Debug)]
pub(super) struct Measurement {
    trace: Trace,
    pub(super) closing: Anchor,
    first_pulse: u64,
    last_pulse: u64,
    period: u64,
}
#[derive(Default, Debug)]
pub(in crate::flight) struct Measurements(Vec<Measurement>);

impl Measurements {
    pub(super) fn last_time(&self) -> Option<(u64, u64)> {
        (self.0.len() == 3).then(|| (self.0[2].closing.tick, self.0[2].closing.clock))
    }
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.0.len() as u8);
        for m in &self.0 {
            m.encode(w);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = r.u8()?;
        if !(1..=3).contains(&count) {
            return Err(INVALID);
        }
        let mut result = Self::default();
        for _ in 0..count {
            result.0.push(Measurement::decode(r)?);
        }
        Ok(result)
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let mut prior_tick = 0;
        for (ordinal, m) in self.0.iter().enumerate() {
            if m.trace.opening.tick < prior_tick {
                return Err(INVALID);
            }
            m.validate(world, ordinal as u8)?;
            prior_tick = m.closing.tick;
        }
        Ok(())
    }
}

impl Measurement {
    pub(super) fn opening(&self) -> Anchor {
        self.trace.opening
    }
    pub(super) fn from_cycle_trace(trace: Trace, closing: Anchor, first: u64) -> Self {
        Self {
            trace,
            closing,
            first_pulse: first + REFERENCE_PERIOD,
            last_pulse: closing.clock,
            period: REFERENCE_PERIOD,
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        self.trace.encode(w);
        self.closing.encode(w);
        for n in [self.first_pulse, self.last_pulse, self.period] {
            w.u64(n);
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            trace: Trace::decode(r)?,
            closing: Anchor::decode(r)?,
            first_pulse: r.u64()?,
            last_pulse: r.u64()?,
            period: r.u64()?,
        })
    }
    pub(super) fn validate(&self, world: &World, ordinal: u8) -> Result<(), SaveError> {
        let t = &self.trace;
        let mut observer = t.opening;
        let deployment = world.charter_inquiry.deployment.as_ref().ok_or(INVALID)?;
        let fixture = world
            .charter_apparatus_at(observer.system, observer.tick)
            .ok_or(INVALID)?;
        let hull = world.flight_dynamics_at_visit(observer.visit);
        let data = world.station_at_visit(observer.visit).ok_or(INVALID)?;
        observer.validate(world)?;
        self.closing.validate(world)?;
        let age = observer
            .clock
            .checked_sub(deployment.birth_clock())
            .ok_or(INVALID)?;
        let expected_first = observer
            .clock
            .checked_add(REFERENCE_PERIOD - age % REFERENCE_PERIOD)
            .ok_or(INVALID)?;
        if self.period != REFERENCE_PERIOD
            || self.first_pulse != expected_first
            || self.first_pulse.checked_add(2 * self.period) != Some(self.last_pulse)
            || self.last_pulse > self.closing.clock
            || t.ticks != TICKS
            || t.peers.len() != usize::from(TICKS / CHUNK)
        {
            return Err(INVALID);
        }
        let mut step = 0u16;
        for &(count, input) in &t.controls {
            for _ in 0..count {
                let scene = t.peers.get(usize::from(step / CHUNK)).ok_or(INVALID)?;
                let elapsed = step % CHUNK;
                if elapsed == 0 {
                    if scene.system != observer.system
                        || scene.world_tick != observer.tick
                        || !matches!(scene.stage,SceneStage::Command(e) if e<=world.combat.emissions)
                    {
                        return Err(INVALID);
                    }
                    if matches!(observer.system, SystemId::AVENOR | SystemId::RENAS) {
                        world
                            .traffic
                            .validate_missile_scene(scene, world.state.tick, data)?;
                    } else if scene.local_tick != 0 || !scene.bodies.is_empty() {
                        return Err(INVALID);
                    }
                }
                let next = observer.after_input(input, hull).ok_or(INVALID)?;
                let a = observer.observer().ok_or(INVALID)?;
                let b = next.observer().ok_or(INVALID)?;
                let reading = fixture
                    .receiver_along(a)
                    .filter(|r| r.ordinal == ordinal)
                    .ok_or(INVALID)?;
                let end = Vec3::new(
                    a.position.x + a.orientation.z.x * reading.surface_metres,
                    a.position.y + a.orientation.z.y * reading.surface_metres,
                    a.position.z + a.orientation.z.z * reading.surface_metres,
                );
                if !fixture
                    .receiver_along(b)
                    .is_some_and(|r| r.ordinal == ordinal)
                    || !sight_interval(fixture, hull, a, b, reading, input)
                    || !world.charter_history_clear(observer, scene, elapsed, a.position, end)
                {
                    return Err(INVALID);
                }
                observer = next;
                step += 1;
            }
        }
        if step != TICKS || observer != self.closing {
            return Err(INVALID);
        }
        Ok(())
    }
}

impl World {
    pub fn charter_measured_receivers(&self) -> usize {
        self.charter_inquiry.measurements.len()
    }

    pub(super) fn retain_charter_measurement(
        &mut self,
        trace: Trace,
        closing: Anchor,
        first_pulse: u64,
        last_pulse: u64,
        period: u64,
    ) -> bool {
        let ordinal = self.charter_measured_receivers();
        if ordinal >= 3 {
            return false;
        }
        let m = Measurement {
            trace,
            closing,
            first_pulse,
            last_pulse,
            period,
        };
        if m.validate(self, ordinal as u8).is_err() {
            return false;
        }
        self.charter_inquiry.measurements.0.push(m);
        if self.save_bytes().is_err() {
            self.charter_inquiry.measurements.0.pop();
            return false;
        }
        true
    }

    pub(super) fn charter_history_clear(
        &self,
        observer: Anchor,
        scene: &MissileScene,
        elapsed: u16,
        origin: Vec3,
        end: Vec3,
    ) -> bool {
        let Some(data) = self.station_at_visit(observer.visit) else {
            return false;
        };
        let per_step = f64::from(
            self.flight_dynamics_at_visit(observer.visit)
                .flight_rates()
                .0,
        ) * f64::from(crate::station::DISTANCE_PER_SPEED_UNIT)
            / 60.0;
        let clear = |p: Vec3, r: f64| segment_distance(origin, end, p) > r + 3.0 + per_step;
        let travel = (1.0 + f64::from(elapsed)) * 10.29;
        if scene.bodies.iter().any(|body| {
            body.id.geometry(data).is_none_or(|hull| {
                !clear(body.pose.position, hull.player_clearance_radius() + travel)
            })
        }) {
            return false;
        }
        // Both ordinary traffic birth sites remain outside the sight corridor
        // even when an actor spawns between two one-second traffic witnesses.
        if matches!(observer.system, SystemId::AVENOR | SystemId::RENAS) {
            let npc_radius = data.npc_geometry().player_clearance_radius() + travel;
            let Ok(launch) = data.npc_geometry().launch_start() else {
                return false;
            };
            let [x, y, z] = launch.position.map(f64::from);
            if !clear(Vec3::new(x, y, z), npc_radius)
                || !clear(Vec3::new(2400.0, 0.0, 10500.0), npc_radius)
            {
                return false;
            }
        }
        if self
            .practice_bodies_at(observer.visit, observer.tick)
            .is_some_and(|poses| {
                poses
                    .into_iter()
                    .any(|p| !clear(p.position, 3.0_f64.sqrt() * crate::PRACTICE_HALF_SIDE))
            })
        {
            return false;
        }
        if self.mining.enabled() && crate::mining::belt_destination(observer.system).is_some() {
            for ore in self
                .mining
                .physical_ore_at(observer.tick, observer.clock, observer.visit)
            {
                let r = ore
                    .vertices()
                    .into_iter()
                    .map(|p| super::placement::distance(p, ore.position))
                    .fold(0.0, f64::max);
                if !clear(
                    ore.position,
                    r + ore.velocity.dot(ore.velocity).sqrt() / 60.0,
                ) {
                    return false;
                }
            }
        }
        let Ok(mule) = self.historic_renas_mule_collider(observer.system, observer.visit) else {
            return false;
        };
        if let Some(mule) = mule {
            let (p, r) = mule.bounding_sphere();
            if !clear(p, r) {
                return false;
            }
        }
        let missile_radius = crate::MISSILE_VERTICES
            .iter()
            .map(|p| p.dot(*p).sqrt())
            .fold(0.0, f64::max);
        !self.missile_projectiles().any(|p| {
            if p.origin.owner.visit != observer.visit
                || p.origin.launched_tick > observer.tick
                || p.ended.is_some() && p.last_tick < observer.tick
            {
                return false;
            }
            let dt = observer.clock.saturating_sub(p.origin.physical_tick) as f64 + 1.0;
            !clear(
                p.origin.muzzle,
                missile_radius + 1.0 + (dt * crate::MISSILE_SPEED / 60.0).min(crate::MISSILE_RANGE),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn c01_charter_recovers_on_the_next_step_when_the_dwell_witness_is_unavailable() {
        let mut world = super::super::sight::tests::reach_first_receiver();
        let step = |w: &mut World| {
            w.step(FlightInput::default())
                .unwrap_or_else(|e| panic!("{e:?}"))
        };
        for _ in 0..59 {
            step(&mut world);
        }
        let trace = world
            .charter_inquiry
            .capture
            .as_mut()
            .unwrap_or_else(|| panic!("active sight"));
        trace.peers.clear();
        step(&mut world);
        assert!(world.charter_reference_exposure().is_none());
        for _ in 0..719 {
            step(&mut world);
        }
        assert_eq!(world.charter_measured_receivers(), 0);
        step(&mut world);
        assert_eq!(world.charter_measured_receivers(), 1);
    }
}
