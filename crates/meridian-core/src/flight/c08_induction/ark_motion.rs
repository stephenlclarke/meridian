//! Actual SH061 thrust and swept entry. The World records only ticks on which it moved.
use super::{
    ark_body::{geometry, station_pose},
    ark_passage::{forward, hull_radius},
};
use crate::docking::{RigidPose, Vec3};
use crate::flight::World;
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};

const INVALID: SaveError = SaveError::InvalidState("registered ark motion");
const MAX_RUNS: usize = 512;
// The current Saiga fit uses original speed/acceleration units times 18.
const ACCEL: f64 = 9.2 * 18.0;
const SPEED: f64 = 32.7 * 18.0;

#[derive(Debug, Clone, Copy)]
struct Run {
    first: u64,
    last: u64,
}
#[derive(Debug, Clone, Default)]
pub(in crate::flight) struct Motion {
    runs: Vec<Run>,
    pub(super) departure: Option<(u64, u64)>,
}

fn distance(ticks: u64, limit: f64, acceleration: f64) -> f64 {
    let n = ticks as f64;
    let rising = n.min((limit * 60.0 / acceleration).floor());
    (acceleration * rising * (rising + 1.0) / 120.0 + limit * (n - rising)) / 60.0
}

pub(super) fn swept_entry(
    disk: RigidPose,
    aperture: f64,
    from: Vec3,
    to: Vec3,
    radius: f64,
) -> bool {
    let local = |p: Vec3| {
        disk.orientation.inverse_coordinates(Vec3::new(
            p.x - disk.position.x,
            p.y - disk.position.y,
            p.z - disk.position.z,
        ))
    };
    let a = local(from);
    let b = local(to);
    if !(radius > 0.0 && radius < aperture && a.z > 0.0 && b.z <= 0.0) {
        return false;
    }
    let t = a.z / (a.z - b.z);
    (a.x + (b.x - a.x) * t).hypot(a.y + (b.y - a.y) * t) + radius < aperture
}
impl Motion {
    pub(super) fn moved_after(&self, tick: u64) -> bool {
        self.runs.last().is_some_and(|r| r.last > tick)
    }
    pub(in crate::flight) fn empty(&self) -> bool {
        self.runs.is_empty()
    }
    pub(super) fn exit_speed(&self) -> Option<f64> {
        self.speed_with(ACCEL, SPEED)
    }
    pub(super) fn speed_with(&self, accel: f64, limit: f64) -> Option<f64> {
        let last = self.runs.last()?;
        Some(((last.last - last.first + 1) as f64 * accel / 60.).min(limit))
    }
    pub(super) fn departed(&self) -> Option<(u64, u64)> {
        self.departure
    }
    pub(super) fn distance_at(&self, tick: u64) -> f64 {
        self.distance_limited(tick, SPEED)
    }
    pub(super) fn distance_limited(&self, tick: u64, limit: f64) -> f64 {
        self.distance_with(tick, limit, ACCEL)
    }
    pub(super) fn distance_with(&self, tick: u64, limit: f64, accel: f64) -> f64 {
        self.runs
            .iter()
            .take_while(|r| r.first <= tick)
            .map(|r| distance(tick.min(r.last) - r.first + 1, limit, accel))
            .sum()
    }
    pub(super) fn next_step(&self, tick: u64, limit: f64) -> Option<f64> {
        self.step_with(tick, limit, ACCEL)
    }
    pub(super) fn step_with(&self, tick: u64, limit: f64, accel: f64) -> Option<f64> {
        let prior = self
            .runs
            .last()
            .filter(|r| r.last.checked_add(1) == Some(tick));
        if prior.is_none() && self.runs.len() >= MAX_RUNS {
            return None;
        }
        let n = prior.map_or(0, |r| r.last - r.first + 1);
        Some(distance(n + 1, limit, accel) - distance(n, limit, accel))
    }
    pub(super) fn record(&mut self, tick: u64) {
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
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        w.u16(u16::try_from(self.runs.len()).map_err(|_| INVALID)?);
        for run in &self.runs {
            w.u64(run.first);
            w.u64(run.last);
        }
        w.option(self.departure.as_ref(), |w, (tick, clock)| {
            w.u64(*tick);
            w.u64(*clock);
        });
        Ok(())
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let n = usize::from(r.u16()?);
        if !(1..=MAX_RUNS).contains(&n) {
            return Err(INVALID);
        }
        let mut runs = Vec::with_capacity(n);
        for _ in 0..n {
            runs.push(Run {
                first: r.u64()?,
                last: r.u64()?,
            });
        }
        let departure = if r.bool()? {
            Some((r.u64()?, r.u64()?))
        } else {
            None
        };
        Ok(Self { runs, departure })
    }
    pub(super) fn validate_runs(&self, after: u64, now: u64) -> Result<(), SaveError> {
        let mut end = 0_u64;
        for run in &self.runs {
            if run.first <= after
                || (end != 0 && run.first <= end.saturating_add(1))
                || run.first > run.last
                || run.last > now
                || run.last - run.first > 7200
            {
                return Err(INVALID);
            }
            end = run.last;
        }
        Ok(())
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        self.validate_runs(0, w.state.tick)?;
        let end = self.runs.last().map_or(0, |r| r.last);
        if let Some((tick, clock)) = self.departure {
            let opening = w.c08.leg().opening.ok_or(INVALID)?;
            if end != tick
                || tick <= opening.tick
                || clock <= opening.clock
                || clock - opening.clock > 7200
                || clock > w.combat.physical_tick()
            {
                return Err(INVALID);
            }
            let data = w.station_data.as_ref().ok_or(INVALID)?;
            let origin = station_pose(data).ok_or(INVALID)?;
            let radius = hull_radius().ok_or(INVALID)?;
            let threshold = self.distance_at(opening.tick) + (radius * 4.0).max(500.0);
            if self.distance_at(tick - 1) >= threshold
                || self.distance_at(tick) < threshold
                || !origin.orientation.is_valid_rotation()
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
impl World {
    pub(super) fn ark_translation_clear(
        &self,
        system: SystemId,
        before: RigidPose,
        after: RigidPose,
        radius: f64,
    ) -> bool {
        let Some(hull) = geometry() else {
            return false;
        };
        self.custodian_translation_clear(system, before, after, radius, hull.pieces())
    }
    pub(super) fn custodian_translation_clear(
        &self,
        system: SystemId,
        before: RigidPose,
        after: RigidPose,
        radius: f64,
        pieces: &[crate::mule::SmoothPiece],
    ) -> bool {
        let Some(station) = self.station_data.as_ref() else {
            return false;
        };
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return false;
        };
        // Hold the pilot at its attained pose. Express the moving ark sweep in the ark's start frame.
        let relative = RigidPose {
            position: Vec3::new(
                player.position.x - (after.position.x - before.position.x),
                player.position.y - (after.position.y - before.position.y),
                player.position.z - (after.position.z - before.position.z),
            ),
            ..player
        };
        let p = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
        station.rounded_station_motion_clear(pieces, before, after, 0.0)
            && station.rounded_ordinary_player_clear(pieces, before, player, relative, 0.0)
            && self
                .traffic
                .player_motion_clear(system, before.position, after.position, radius)
            && self.celestial_snapshot().is_some_and(|scene| {
                !scene.blocks_motion(p(before.position), p(after.position), radius)
            })
    }
    pub(in crate::flight) fn advance_ark_motion(&mut self) {
        if self.c08.leg().motion.departure.is_some() {
            return;
        }
        let Some(opening) = self.c08.leg().opening else {
            return;
        };
        let tick = self.state.tick;
        if tick <= opening.tick || !self.pulse.alive() {
            return;
        }
        let Some(before) = self.wayfarer_ark_pose() else {
            return;
        };
        let Some((disk, aperture, _)) = self.wayfarer_ark_entrance() else {
            return;
        };
        let Some(step) = self.c08.leg().motion.next_step(tick, SPEED) else {
            return;
        };
        let after = RigidPose {
            position: forward(before, step),
            ..before
        };
        let Some(radius) = hull_radius() else {
            return;
        };
        let Some((source, _)) = self.c08.leg_route() else {
            return;
        };
        if !self.ark_translation_clear(source, before, after, radius) {
            return;
        }
        let crossed = swept_entry(disk, aperture, before.position, after.position, radius);
        if crossed && self.ready_ark_leg().is_none() {
            return;
        }
        self.c08.leg_mut().motion.record(tick);
        if crossed {
            self.c08.leg_mut().motion.departure = Some((tick, self.combat.physical_tick()));
            self.c08.leg_mut().charge = None;
        }
    }
    /// Original actor reservoir in light-years. Billing later uses the custodian's account.
    pub fn wayfarer_ark_fuel_ly(&self) -> Option<f64> {
        if self.wayfarer_ark_destroyed() {
            return None;
        }
        let registration = self.c08.ark.as_ref()?;
        let mut fuel = 13.0;
        let cat = self.navigation_catalogue.as_ref()?;
        if self.c08.first_leg.motion.departed().is_some() {
            fuel -= cat
                .distance_ly(SystemId::ENLIRIN, *registration.route.get(1)?)
                .ok()?;
        }
        if let Some(sale) = self.wayfarer_ark_fuel_purchase() {
            fuel += f64::from(sale.billed_tenths) / 10.0;
        }
        if self.c08.final_leg.motion.departed().is_some() {
            fuel -= cat
                .distance_ly(*registration.route.get(1)?, *registration.route.get(2)?)
                .ok()?;
        }
        Some(fuel)
    }
}
