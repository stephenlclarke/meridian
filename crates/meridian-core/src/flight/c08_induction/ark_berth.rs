//! Local SH061 station guidance and receiving of its own measured port crossing.
use super::{ark_arrival::exit, ark_body::geometry, crew_log::CevilisRole};
use crate::{
    docking::{Basis3, RigidPose, Vec3},
    flight::World,
    mule::{rounded_fits_port, rounded_maximum_origin_radius},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    station::{FlightMode, OriginalStationData},
};
use std::sync::OnceLock;
const INVALID: SaveError = SaveError::InvalidState("SH061 receiving motion");
const MAX_STEPS: usize = 32768;
const MAX_RUNS: usize = 512;
const DT: f64 = 1.0 / 60.0;
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) enum BerthingHull {
    Ark,
    Rescue,
    Clinic(u8),
}
impl BerthingHull {
    fn rates(self) -> (f64, f64, f64) {
        match self {
            Self::Ark => (9.2 * 18., 32.7 * 18., 0.76),
            Self::Clinic(_) => (15.4 * 18., 44.5 * 18., 1.16),
            Self::Rescue => (10.6 * 18., 37.8 * 18., 0.84),
        }
    }
    fn pieces(self) -> Option<&'static [crate::mule::SmoothPiece]> {
        match self {
            Self::Ark => Some(geometry()?.pieces()),
            Self::Clinic(_) => {
                static HULL: OnceLock<Option<crate::harrier::HarrierHullSource>> = OnceLock::new();
                Some(
                    HULL.get_or_init(|| crate::harrier::HarrierHullSource::bundled().ok())
                        .as_ref()?
                        .pieces(),
                )
            }
            Self::Rescue => CevilisRole::Launch.pieces(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Ship {
    y: f64,
    z: f64,
    vy: f64,
    vz: f64,
    pitch: f64,
}
impl Ship {
    fn exit(speed: f64) -> Self {
        Self {
            y: 0.0,
            z: exit().position.z,
            vy: 0.0,
            vz: speed,
            pitch: 0.0,
        }
    }
    fn clinic(ordinal: u8) -> Self {
        Self {
            y: -5000.,
            z: 20000. + if ordinal == 0 { 18. } else { -18. },
            vy: 0.,
            vz: 0.,
            pitch: std::f64::consts::PI,
        }
    }
    pub(in crate::flight) fn pose(self) -> RigidPose {
        let (sin, cos) = self.pitch.sin_cos();
        RigidPose {
            position: Vec3::new(0.0, self.y, self.z),
            orientation: Basis3 {
                x: Vec3::new(-1.0, 0.0, 0.0),
                y: Vec3::new(0.0, cos, sin),
                z: Vec3::new(0.0, sin, -cos),
            },
        }
    }
    fn step(self, port: Vec3, from_rest: bool, hull: BerthingHull) -> Self {
        let (accel, speed_limit, pitch_rate) = hull.rates();
        if matches!(hull, BerthingHull::Clinic(_))
            && self.pitch == std::f64::consts::PI
            && self.z < 20150.
        {
            let vz = (self.vz + accel * DT).min(30.);
            return Self {
                vz,
                z: self.z + vz * DT,
                ..self
            };
        }
        let depth = self.z - port.z;
        let lateral = self.y - port.y;
        let near = depth <= 1100.0 && lateral.abs() < 80.0;
        let dz = port.z + 1000.0 - self.z;
        let dy = port.y - self.y;
        let goal_pitch = if near { 0.0 } else { dy.atan2(-dz) };
        let pitch = self.pitch + (goal_pitch - self.pitch).clamp(-pitch_rate * DT, pitch_rate * DT);
        let (sin, cos) = pitch.sin_cos();
        let (want_y, want_z) =
            if matches!(hull, BerthingHull::Clinic(_)) && (pitch - goal_pitch).abs() > 0.02 {
                (0., 0.)
            } else if near {
                let entry = if cos > 0.999 && lateral.abs() < 3.0 {
                    30.0
                } else {
                    0.0
                };
                limited(
                    dy * 0.8,
                    (depth.clamp(-10.0, 900.0) - depth) * 0.8 - entry,
                    80.0,
                )
            } else {
                let speed = (2.0 * accel * (dy.hypot(dz) - 10.0).max(0.0))
                    .sqrt()
                    .min(speed_limit);
                (sin * speed, -cos * speed)
            };
        let (vy, vz) = if from_rest {
            (0.0, 0.0)
        } else {
            (self.vy, self.vz)
        };
        let (ay, az) = limited(want_y - vy, want_z - vz, accel * DT);
        Self {
            y: self.y + (vy + ay) * DT,
            z: self.z + (vz + az) * DT,
            vy: vy + ay,
            vz: vz + az,
            pitch,
        }
    }
}
fn limited(y: f64, z: f64, max: f64) -> (f64, f64) {
    let length = y.hypot(z);
    if length > max {
        (y * max / length, z * max / length)
    } else {
        (y, z)
    }
}
fn centered_port(station: &OriginalStationData, hull: BerthingHull) -> Option<Vec3> {
    static ARK: OnceLock<Option<f64>> = OnceLock::new();
    static CLINIC: OnceLock<Option<f64>> = OnceLock::new();
    static RESCUE: OnceLock<Option<f64>> = OnceLock::new();
    let cell = match hull {
        BerthingHull::Ark => &ARK,
        BerthingHull::Rescue => &RESCUE,
        BerthingHull::Clinic(_) => &CLINIC,
    };
    let offset = (*cell.get_or_init(|| {
        let mut values = hull
            .pieces()?
            .iter()
            .flat_map(|p| p.source_points())
            .map(|p| p.y);
        let y = values.next()?;
        let (min, max) = values.fold((y, y), |(a, b), n| (a.min(n), b.max(n)));
        Some((min + max) * 0.5)
    }))?;
    let mut port = station.port().center();
    port.y -= offset;
    Some(port)
}
#[derive(Debug, Clone, Copy)]
struct Run {
    first: u64,
    last: u64,
}
#[derive(Debug, Clone, Default)]
pub(in crate::flight) struct Course {
    // Tick ranges are authoritative. The pose cache is reconstructed through the same finite controller.
    runs: Vec<Run>,
    samples: Vec<(u64, Ship)>,
    pub(in crate::flight) berth: Option<u64>,
}
impl Course {
    pub(in crate::flight) fn clinic_pose(&self, tick: u64, ordinal: u8) -> Option<RigidPose> {
        if self.berth.is_some_and(|t| t <= tick) {
            return None;
        }
        Some(
            self.samples
                .partition_point(|(t, _)| *t <= tick)
                .checked_sub(1)
                .map_or_else(|| Ship::clinic(ordinal), |i| self.samples[i].1)
                .pose(),
        )
    }
    pub(in crate::flight) fn last_step(&self) -> Option<u64> {
        self.runs.last().map(|r| r.last)
    }

    pub(in crate::flight) fn moved_after(&self, tick: u64) -> bool {
        self.runs.last().is_some_and(|r| r.last > tick)
    }
    pub(in crate::flight) fn empty(&self) -> bool {
        self.runs.is_empty()
    }
    pub(in crate::flight) fn pose_at(&self, tick: u64) -> Option<RigidPose> {
        if self.berth.is_some_and(|arrival| tick >= arrival) {
            return None;
        }
        Some(
            self.samples
                .partition_point(|(t, _)| *t <= tick)
                .checked_sub(1)
                .map_or_else(exit, |i| self.samples[i].1.pose()),
        )
    }
    fn next(
        &self,
        tick: u64,
        arrival: u64,
        speed: f64,
        port: Vec3,
        hull: BerthingHull,
    ) -> Option<(Ship, Ship)> {
        if self.berth.is_some() || tick <= arrival || self.samples.len() >= MAX_STEPS {
            return None;
        }
        let (previous, before) = self.samples.last().copied().unwrap_or_else(|| {
            (
                arrival,
                if let BerthingHull::Clinic(index) = hull {
                    Ship::clinic(index)
                } else {
                    Ship::exit(speed)
                },
            )
        });
        if tick <= previous || (tick != previous + 1 && self.runs.len() >= MAX_RUNS) {
            return None;
        }
        Some((before, before.step(port, tick != previous + 1, hull)))
    }
    pub(in crate::flight) fn accept(&mut self, tick: u64, next: Ship, berth: bool) {
        if let Some(run) = self.runs.last_mut()
            && run.last.checked_add(1) == Some(tick)
        {
            run.last = tick;
        } else {
            self.runs.push(Run {
                first: tick,
                last: tick,
            });
        }
        self.samples.push((tick, next));
        if berth {
            self.berth = Some(tick);
        }
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        w.u16(u16::try_from(self.runs.len()).map_err(|_| INVALID)?);
        for run in &self.runs {
            w.u64(run.first);
            w.u64(run.last);
        }
        w.bool(self.berth.is_some());
        Ok(())
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let arrival = w.c08.leg().arrival.ok_or(INVALID)?.tick;
        let speed = w.c08.leg().motion.exit_speed().ok_or(INVALID)?;
        Self::decode_for(r, w, arrival, speed, BerthingHull::Ark)
    }
    pub(in crate::flight) fn decode_for(
        r: &mut Reader<'_>,
        w: &World,
        arrival: u64,
        speed: f64,
        hull: BerthingHull,
    ) -> Result<Self, SaveError> {
        let station = w.station_data.as_ref().ok_or(INVALID)?;
        let port = centered_port(station, hull).ok_or(INVALID)?;
        let count = usize::from(r.u16()?);
        if !(1..=MAX_RUNS).contains(&count) {
            return Err(INVALID);
        }
        let mut course = Self::default();
        let mut end = arrival;
        for idx in 0..count {
            let first = r.u64()?;
            let last = r.u64()?;
            if first <= end
                || (idx > 0 && first == end + 1)
                || last < first
                || last > w.state.tick
                || last - first >= MAX_STEPS as u64
            {
                return Err(INVALID);
            }
            for tick in first..=last {
                let (before, after) = course
                    .next(tick, arrival, speed, port, hull)
                    .ok_or(INVALID)?;
                let crossing = crosses(station, before, after, hull)?;
                course.accept(tick, after, crossing);
            }
            end = last;
        }
        if r.bool()? != course.berth.is_some() {
            return Err(INVALID);
        }
        Ok(course)
    }
}
fn crosses(
    station: &OriginalStationData,
    before: Ship,
    after: Ship,
    hull: BerthingHull,
) -> Result<bool, SaveError> {
    let z = station.port().center().z;
    if before.z <= z || after.z > z {
        return Ok(false);
    }
    let pieces = hull.pieces().ok_or(INVALID)?;
    let fits = |ship: Ship| {
        rounded_fits_port(
            pieces,
            station.port(),
            ship.pose(),
            station.station_pose(),
            0.0,
        )
        .map_err(|_| INVALID)
    };
    if after.z <= z - station.port().tunnel_depth()
        || after.vy.hypot(after.vz) >= 144.0
        || after.pitch.cos() <= 0.995
        || !fits(before)?
        || !fits(after)?
    {
        return Err(INVALID);
    }
    Ok(true)
}
impl World {
    pub(in crate::flight) fn advance_ark_berth(&mut self) {
        let Some(arrival) = self.c08.leg().arrival else {
            return;
        };
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || self.c08.leg().course.berth.is_some()
        {
            return;
        }
        let Some((_, target)) = self.c08.leg_route() else {
            return;
        };
        if self
            .navigation
            .is_none_or(|n| n.snapshot(0).system != target)
        {
            return;
        }
        let Some(speed) = self.c08.leg().motion.exit_speed() else {
            return;
        };
        if let Some((next, berth)) = self.custodian_berth_step(
            &self.c08.leg().course,
            arrival.tick,
            speed,
            target,
            BerthingHull::Ark,
        ) {
            let tick = self.state.tick;
            self.c08.leg_mut().course.accept(tick, next, berth);
        }
    }
    pub(in crate::flight) fn custodian_berth_step(
        &self,
        course: &Course,
        arrival: u64,
        speed: f64,
        target: SystemId,
        hull: BerthingHull,
    ) -> Option<(Ship, bool)> {
        let station = self.station_data.as_ref()?;
        let port = centered_port(station, hull)?;
        let (before, after) = course.next(self.state.tick, arrival, speed, port, hull)?;
        let a = before.pose();
        let b = after.pose();
        let turn = (before.pitch - after.pitch).abs();
        let pieces = hull.pieces()?;
        let radius = rounded_maximum_origin_radius(pieces);
        let player = crate::station::flight_pose(self.state.position, self.state.orientation)?;
        let p = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
        if (a.position.z.min(b.position.z) <= station.station_bound_radius() + radius
            && !station.rounded_station_motion_clear(pieces, a, b, turn))
            || !station.rounded_motion_clear_of_pilot(pieces, a, b, turn, player)
            || !self
                .traffic
                .player_motion_clear(target, a.position, b.position, radius)
            || self
                .celestial_snapshot()
                .is_none_or(|s| s.blocks_motion(p(a.position), p(b.position), radius))
        {
            return None;
        }
        Some((after, crosses(station, before, after, hull).ok()?))
    }
    /// A station receives the ark only after its own qualified hull has crossed the port.
    pub fn wayfarer_ark_berth(&self) -> Option<SystemId> {
        self.c08.leg().course.berth?;
        Some(self.c08.leg_route()?.1)
    }
}
