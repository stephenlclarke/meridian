use super::sight::Sight;
use super::{ClockId, ClockLineage, World};
use crate::{
    FlightView, TargetIdentity,
    flight::modular::outlook::Sample,
    navigation::SystemId,
    orbital_observation::{
        ObservationClock, ReadingWindow, marker_surface_distance_up_to, within_view,
    },
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("Glass Meridian clock evidence");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::flight) struct Key {
    actor: ClockId,
    item: u64,
    fit_revision: u64,
}
#[derive(Clone, Debug)]
struct Reading {
    key: Key,
    window: ReadingWindow,
    first: Sight,
    last: Sight,
}
#[derive(Clone, Debug, Default)]
pub(in crate::flight) struct Readings {
    records: Vec<Reading>,
    clock: ObservationClock<Key>,
    first: Option<Sight>,
    pending: Option<Reading>,
}

impl Readings {
    pub(super) fn read(&self, lineage: ClockLineage) -> bool {
        self.records.iter().any(|r| r.key.actor.lineage == lineage)
    }

    pub(in crate::flight) fn read_tick(&self, lineage: ClockLineage) -> Option<u64> {
        self.records
            .iter()
            .find(|r| r.key.actor.lineage == lineage)
            .map(|r| r.window.end_tick)
    }

    pub(in crate::flight) fn interrupt(&mut self) {
        self.clock = Default::default();
        self.first = None;
    }

    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.records.len() as u8);
        for reading in &self.records {
            let k = reading.key;
            w.u8(k.actor.lineage as u8);
            w.u8(k.actor.generation);
            w.u64(k.actor.contents);
            w.u64(k.actor.carrier.owner);
            w.u64(k.actor.carrier.hull);
            w.u64(k.actor.carrier.visit);
            w.u64(k.item);
            w.u64(k.fit_revision);
            w.u64(reading.window.start_tick);
            w.u64(reading.window.end_tick);
            for e in [&reading.first, &reading.last] {
                e.encode(w);
            }
        }
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let n = r.u8()?;
        if n > 2 {
            return Err(INVALID);
        }
        let mut state = Self::default();
        for _ in 0..n {
            let actor = ClockId {
                lineage: ClockLineage::decode(r.u8()?)?,
                generation: r.u8()?,
                contents: r.u64()?,
                carrier: crate::CombatIdentity {
                    owner: r.u64()?,
                    hull: r.u64()?,
                    system: SystemId::RENAS,
                    visit: r.u64()?,
                },
            };
            let key = Key {
                actor,
                item: r.u64()?,
                fit_revision: r.u64()?,
            };
            let window = ReadingWindow {
                start_tick: r.u64()?,
                end_tick: r.u64()?,
            };
            let [first, last] = r.array(Sight::decode)?;
            state.records.push(Reading {
                key,
                window,
                first,
                last,
            });
        }
        Ok(state)
    }

    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        if self.records.is_empty() {
            return Ok(());
        }
        let p = world.glass_meridian.ok_or(INVALID)?;
        let station = world
            .station_data
            .as_ref()
            .ok_or(INVALID)?
            .station_pose()
            .model_pose()
            .map_err(|_| INVALID)?;
        let mut previous = (p.tick, p.physical_tick);
        let mut seen = [false; 2];
        for r in &self.records {
            let a = r.key.actor;
            let l = a.lineage;
            if std::mem::replace(&mut seen[l as usize], true)
                || a.carrier.owner != p.dock.owner().seed()
                || a.carrier.hull != p.dock.ship().ordinal()
                || a.carrier.visit <= p.dock.visit()
                || a.carrier.visit > world.combat_identity().ok_or(INVALID)?.visit
                || a.contents != l.contents(p)
                || r.window.start_tick < previous.0
                || r.first.flight.physical_tick < previous.1
                || r.window.end_tick.checked_sub(r.window.start_tick) != Some(720)
                || r.last
                    .flight
                    .physical_tick
                    .checked_sub(r.first.flight.physical_tick)
                    != Some(720)
                || r.window.end_tick > world.state.tick
                || r.last.flight.physical_tick > world.combat.physical_tick()
            {
                return Err(INVALID);
            }
            let pose = l.station_relative_pose(station);
            for (tick, end) in [
                (r.window.start_tick, &r.first),
                (r.window.end_tick, &r.last),
            ] {
                let ray = end.ray(world, tick, a.carrier.visit, tick == r.window.end_tick)?;
                let distance = marker_surface_distance_up_to(ray, pose, 1500.0).ok_or(INVALID)?;
                if world.jump_journal.system_at_visit(a.carrier.visit, tick)? != SystemId::RENAS
                    || world
                        .modular
                        .survey_computer_at_tick(a.carrier.owner, tick, a.carrier.visit)
                        != Some((r.key.item, r.key.fit_revision))
                    || !within_view(ray, pose, distance)
                    || !end.clock_first(world, l, a.generation, ray, distance)?
                    || end.flight.physical_tick > tick
                    || tick - end.flight.physical_tick
                        > world.state.tick - world.combat.physical_tick()
                {
                    return Err(INVALID);
                }
            }
            previous = (r.window.end_tick, r.last.flight.physical_tick);
        }
        Ok(())
    }
}

impl World {
    pub fn glass_clock_read(&self, lineage: ClockLineage) -> bool {
        self.glass_readings.read(lineage)
    }
    pub fn glass_clock_elapsed_ticks(&self) -> u64 {
        self.glass_readings.clock.elapsed_ticks()
    }
    pub fn glass_clock_reading_pending(&self) -> bool {
        self.glass_readings.pending.is_some()
    }

    pub(in crate::flight) fn glass_clock_opening(&self) -> Option<(Key, Sight)> {
        if self.glass_meridian.is_none()
            || self.glass_readings.pending.is_some()
            || self.is_paused()
            || self.emp.electrical_disabled()
            || self.flight_view() != FlightView::Front
        {
            return None;
        }
        let TargetIdentity::GlassClock(id) = self.selected_orbital_target()? else {
            return None;
        };
        if self.glass_clock_read(id.lineage) {
            return None;
        }
        let sample = Sample::capture(self);
        let ray = sample.ray()?;
        let (selected, pose, d) = self.nearest_orbital_marker(ray, 1500.0)?;
        if selected != TargetIdentity::GlassClock(id)
            || !within_view(ray, pose, d)
            || !self.orbital_surface_unobstructed(ray, d)
        {
            return None;
        }
        if let Some(mule) = self.active_renas_mule()
            && !mule
                .source()
                .ray_contact(mule.pose(), ray.position, ray.orientation.z, d)
                .is_ok_and(|contact| contact.lower_bound().is_none_or(|distance| distance > d))
        {
            return None;
        }
        let point = crate::docking::Vec3::new(
            ray.position.x + ray.orientation.z.x * d,
            ray.position.y + ray.orientation.z.y * d,
            ray.position.z + ray.orientation.z.z * d,
        );
        if !self.traffic_beam_celestial_clear(SystemId::RENAS, self.state.tick, ray.position, point)
            || self.practice.is_some_and(|p| {
                p.flight_sight_blocked(self.state.tick, id.carrier.visit, ray, d, None)
            })
        {
            return None;
        }
        let (item, fit_revision) = self.modular.survey_computer_at_tick(
            id.carrier.owner,
            self.state.tick,
            id.carrier.visit,
        )?;
        Some((
            Key {
                actor: id,
                item,
                fit_revision,
            },
            Sight::capture(self, id.carrier.visit)?,
        ))
    }

    pub(in crate::flight) fn advance_glass_clock(&mut self, opening: Option<(Key, Sight)>) {
        let end = self.glass_clock_opening();
        let state = &mut self.glass_readings;
        let window = state.clock.advance(
            opening.as_ref().map(|s| s.0),
            end.as_ref().map(|s| s.0),
            self.state.tick,
        );
        if let (Some(window), Some((key, last))) = (window, end)
            && let Some(first) = state.first.take()
        {
            state.pending = Some(Reading {
                window,
                key,
                first,
                last,
            });
        } else if state.clock.elapsed_ticks() == 1 {
            state.first = opening.map(|s| s.1);
        } else if state.clock.elapsed_ticks() == 0 {
            state.first = None;
        }
    }

    pub fn publish_glass_clock_reading<T>(
        &mut self,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<(ClockLineage, T), String> {
        let reading = self
            .glass_readings
            .pending
            .take()
            .ok_or("No measured clock reading.")?;
        let lineage = reading.key.actor.lineage;
        self.glass_readings.records.push(reading);
        let publication = self
            .save_bytes()
            .map_err(|e| e.to_string())
            .and_then(|bytes| publish(&bytes));
        match publication {
            Ok(published) => Ok((lineage, published)),
            Err(error) => {
                self.glass_readings.pending = self.glass_readings.records.pop();
                Err(error)
            }
        }
    }
}
