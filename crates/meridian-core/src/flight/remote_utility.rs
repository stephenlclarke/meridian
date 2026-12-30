//! Physical SH102 entry records distinguish its berth from the Mamanar main orbital.
use super::{DISTANCE_PER_SPEED_UNIT, Snapshot, World};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::{Reader, SaveError, Writer};
use crate::station::{FlightStart, OriginalStationData, StationError, flight_pose};
// DockContext occupies 52 bytes. Each recorded swept pose occupies another 72.
const RECORD_BYTES: usize = 124;
const MAX_RECEIPTS: usize = crate::save::MAX_SAVE_BYTES / RECORD_BYTES;
const INVALID: SaveError = SaveError::InvalidState("remote utility berth");
#[derive(Clone, Copy, Debug)]
pub(super) struct Sweep {
    from: [f32; 3],
    from_q: [f32; 4],
    to: [f32; 3],
    to_q: [f32; 4],
    speed: f32,
    roll: f32,
    angular: f64,
}
impl Sweep {
    pub(super) fn capture(before: Snapshot, after: Snapshot, roll: f32, angular: f64) -> Self {
        Self {
            from: before.position,
            from_q: before.orientation,
            to: after.position,
            to_q: after.orientation,
            speed: after.speed,
            roll,
            angular,
        }
    }
    fn validate(
        self,
        data: &OriginalStationData,
        hull: super::FlightDynamics,
    ) -> Result<(), SaveError> {
        let before = flight_pose(self.from, self.from_q).ok_or(INVALID)?;
        let after = flight_pose(self.to, self.to_q).ok_or(INVALID)?;
        let (_, _, pitch, yaw, roll) = hull.flight_rates();
        for q in [self.from_q, self.to_q] {
            if (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() > 1e-5 {
                return Err(INVALID);
            }
        }
        if self.angular > f64::from(pitch + yaw + roll) * f64::from(super::FIXED_DELTA_SECONDS)
            || !self.angular.is_finite()
            || self.angular < 0.0
            || !self.speed.is_finite()
            || self.speed <= 0.0
            || !self.roll.is_finite()
        {
            return Err(INVALID);
        }
        let distance = self.speed * DISTANCE_PER_SPEED_UNIT * super::FIXED_DELTA_SECONDS;
        for (axis, forward) in [
            after.orientation.z.x,
            after.orientation.z.y,
            after.orientation.z.z,
        ]
        .into_iter()
        .enumerate()
        {
            if (self.from[axis] + distance * forward as f32 - self.to[axis]).abs() > 0.001 {
                return Err(INVALID);
            }
        }
        if data
            .station_contact(
                true,
                before,
                after,
                f64::from(self.speed * DISTANCE_PER_SPEED_UNIT),
                f64::from(self.roll),
                self.angular,
            )
            .map_err(|_| INVALID)?
            != crate::station::remote_utility::Contact::Enter(DockOrigin::RemoteUtilityEntry)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Default, Clone, Debug)]
pub(super) struct Berths(Vec<(DockContext, Sweep)>);
impl Berths {
    pub(super) fn entry_growth(&self) -> usize {
        RECORD_BYTES + if self.is_empty() { 16 } else { 0 }
    }
    pub(super) fn has_room(&self) -> bool {
        self.0.len() < MAX_RECEIPTS
    }
    pub(super) fn contains(&self, dock: DockContext) -> bool {
        self.0.iter().any(|(d, _)| *d == dock)
    }
    pub(super) fn conflicts_with_main(&self, dock: DockContext) -> bool {
        self.0.iter().any(|(remote, _)| {
            remote.sequence() == dock.sequence() || remote.visit() == dock.visit()
        })
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn record(&mut self, dock: DockContext, sweep: Sweep) {
        self.0.push((dock, sweep));
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u64(self.0.len() as u64);
        for (dock, s) in &self.0 {
            dock.encode_save(w);
            for value in s
                .from
                .iter()
                .chain(&s.from_q)
                .chain(&s.to)
                .chain(&s.to_q)
                .chain([&s.speed, &s.roll])
            {
                w.f32(*value);
            }
            w.u64(s.angular.to_bits());
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let n = r.u64()?;
        if n == 0 || n > MAX_RECEIPTS as u64 {
            return Err(INVALID);
        }
        let mut records = Self::default();
        for _ in 0..n {
            let dock = DockContext::decode_save(r)?;
            let sweep = Sweep {
                from: r.array(Reader::f32)?,
                from_q: r.array(Reader::f32)?,
                to: r.array(Reader::f32)?,
                to_q: r.array(Reader::f32)?,
                speed: r.f32()?,
                roll: r.f32()?,
                angular: f64::from_bits(r.u64()?),
            };
            records.record(dock, sweep);
        }
        Ok(records)
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let current = world.current_dock_context();
        let mut prior = (0, 0, 0);
        for &(dock, sweep) in &self.0 {
            if !world.utility_alive_at_world_tick(dock.tick().saturating_sub(1))
                || dock.origin() != DockOrigin::RemoteUtilityEntry
                || dock.system() != SystemId::MAMANAR
                || Some(dock.owner()) != world.commander_id()
                || Some(dock.ship()) != world.player_ship_id()
                || world.modular.rejects_historical_berth(dock)
                || dock.tick() > world.state.tick
                || dock.visit() <= prior.0
                || dock.sequence() <= prior.1
                || dock.tick() <= prior.2
                || (world.damage.enabled() && world.damage.berth_clock(dock.sequence()).is_none())
            {
                return Err(INVALID);
            }
            world
                .jump_journal
                .validate_passenger_berth(dock, dock.tick())?;
            sweep.validate(
                world.station_at_visit(dock.visit()).ok_or(INVALID)?,
                world.flight_dynamics_at_visit(dock.visit()),
            )?;
            if current.is_some_and(|now| now.visit() == dock.visit() && now != dock) {
                return Err(INVALID);
            }
            if current == Some(dock)
                && (world.state.position != sweep.to || world.state.orientation != sweep.to_q)
            {
                return Err(INVALID);
            }
            prior = (dock.visit(), dock.sequence(), dock.tick());
        }
        if current.is_some_and(|now| {
            now.origin() == DockOrigin::RemoteUtilityEntry
                && !self.0.last().is_some_and(|(dock, _)| *dock == now)
        }) {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl World {
    pub(super) fn launch_at_berth(
        &self,
        data: &OriginalStationData,
        dock: Option<DockContext>,
    ) -> Result<FlightStart, StationError> {
        if !dock.is_some_and(|d| d.origin() == DockOrigin::RemoteUtilityEntry) {
            return data.launch_start();
        }
        let mut start = data.remote_utility_geometry()?.launch_start()?;
        start.position[1] += crate::station::remote_utility::OFFSET.y as f32;
        Ok(start)
    }
    pub(super) fn historic_launch_start(&self, visit: u64) -> Result<FlightStart, SaveError> {
        let dock =
            self.utility_berths.0.iter().find_map(|(dock, _)| {
                (dock.visit().checked_add(1) == Some(visit)).then_some(*dock)
            });
        self.launch_at_berth(self.station_at_visit(visit).ok_or(INVALID)?, dock)
            .map_err(|_| INVALID)
    }
}
