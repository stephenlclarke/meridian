//! The marked SH029 uses its own drive, physical opening and fuel.
use super::{
    ark_arrival::{Arrival, exit},
    ark_berth::{BerthingHull, Course},
    ark_drive::{ACTIVATION, Charge},
    ark_fuel::{CustodianFuelPurchase, Purchase},
    ark_motion::{Motion, swept_entry},
    ark_passage::{Opening, forward, passage_disk},
    crew_log::CevilisRole,
};
use crate::{
    docking::{RigidPose, Vec3},
    flight::World,
    navigation::{BASIC_MASS_LOCK_DISTANCE, SystemId},
    save::{Reader, SaveError, Writer},
    station::FlightMode,
};

const INVALID: SaveError = SaveError::InvalidState("C08 marked crew launch flight");
const ACCEL: f64 = 10.6 * 18.;
const SPEED: f64 = 37.8 * 18.;
const WORK_SPEED: f64 = 144.;
const RELEASE: f64 = 1_200. - 50.;
const RADIUS: f64 = 20.303_893_715_245_852;

#[derive(Clone, Debug, Default)]
pub(in crate::flight) struct Flight {
    egress: Motion,
    charge: Option<Charge>,
    opening: Option<Opening>,
    passage: Motion,
    arrival: Option<Arrival>,
    course: Course,
    sale: Option<Purchase>,
}
impl Flight {
    pub(in crate::flight) fn started(&self) -> bool {
        !self.egress.empty()
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        self.egress.encode(w)?;
        w.option(self.charge.as_ref(), |w, c| c.encode(w));
        w.option(self.opening.as_ref(), |w, o| o.encode(w));
        w.bool(!self.passage.empty());
        if !self.passage.empty() {
            self.passage.encode(w)?;
        }
        w.option(self.arrival.as_ref(), |w, a| a.encode(w));
        w.bool(!self.course.empty());
        if !self.course.empty() {
            self.course.encode(w)?;
        }
        w.option(self.sale.as_ref(), |w, p| p.encode(w));
        Ok(())
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let mut f = Self {
            egress: Motion::decode(r)?,
            charge: if r.bool()? {
                Some(Charge::decode(r)?)
            } else {
                None
            },
            opening: if r.bool()? {
                Some(Opening::decode(r)?)
            } else {
                None
            },
            passage: if r.bool()? {
                Motion::decode(r)?
            } else {
                Motion::default()
            },
            arrival: if r.bool()? {
                Some(Arrival::decode(r)?)
            } else {
                None
            },
            course: Course::default(),
            sale: None,
        };
        let escort = w.c08.rescue.as_ref().ok_or(INVALID)?;
        f.egress.validate_runs(escort.berth.tick, w.state.tick)?;
        let distance = f.egress.distance_with(w.state.tick, WORK_SPEED, ACCEL);
        if f.egress.departed().is_some() || distance >= RELEASE + WORK_SPEED / 60.0 {
            return Err(INVALID);
        }
        if let Some(c) = f.charge
            && (c.visit <= escort.berth.dock.visit()
                || c.start <= escort.berth.clock
                || c.last < c.start
                || c.last > w.combat.physical_tick()
                || f.passage.departed().is_some()
                || w.jump_journal.system_at_visit(c.visit, w.state.tick)? != SystemId::CEVILIS)
        {
            return Err(INVALID);
        }
        if let Some(o) = f.opening {
            if o.tick <= escort.berth.tick
                || o.tick > w.state.tick
                || o.clock > w.combat.physical_tick()
                || o.visit <= escort.berth.dock.visit()
                || w.jump_journal.system_at_visit(o.visit, o.tick)? != SystemId::CEVILIS
                || f.egress.distance_with(o.tick, WORK_SPEED, ACCEL) < RELEASE
            {
                return Err(INVALID);
            }

            if let Some((end, clock)) = f.passage.departed() {
                if clock <= o.clock
                    || clock - o.clock > 7200
                    || clock > w.combat.physical_tick()
                    || end <= o.tick
                    || f.passage.distance_with(end - 1, SPEED, ACCEL)
                        >= 500. + f.passage.distance_with(o.tick, SPEED, ACCEL)
                    || f.passage.distance_with(end, SPEED, ACCEL)
                        < 500. + f.passage.distance_with(o.tick, SPEED, ACCEL)
                {
                    return Err(INVALID);
                }
            } else if f.charge.is_none_or(|c| {
                c.visit != o.visit
                    || c.last != o.clock
                    || c.last.saturating_sub(c.start) != ACTIVATION
            }) {
                return Err(INVALID);
            }
        } else if f.departed().is_some() {
            return Err(INVALID);
        }
        f.passage.validate_runs(escort.berth.tick, w.state.tick)?;
        if let Some(a) = f.arrival {
            let (departed, _) = f.departed().ok_or(INVALID)?;
            let target = f.due_at(w, a.clock).ok_or(INVALID)?;
            a.validate_at(w, departed, target)?;
        }
        if r.bool()? {
            f.course = Course::decode_for(
                r,
                w,
                f.arrival.ok_or(INVALID)?.tick,
                f.passage.speed_with(ACCEL, SPEED).ok_or(INVALID)?,
                BerthingHull::Rescue,
            )?;
        }
        if r.bool()? {
            f.sale = Some(Purchase::decode_for(
                r,
                w,
                w.custodian_fuel_quote(&escort.route, f.course.berth.ok_or(INVALID)?)
                    .ok_or(INVALID)?,
            )?);
        }
        Ok(f)
    }
    fn due_at(&self, w: &World, clock: u64) -> Option<SystemId> {
        let (_, departed) = self.departed()?;
        let target = *w.c08.rescue.as_ref()?.route.get(1)?;
        let catalogue = w.navigation_catalogue.as_ref()?;
        let elapsed = clock.checked_sub(departed)? as f64 / 60.
            + w.jump_journal
                .travel_seconds_between(departed, clock, catalogue)?;
        let duration = catalogue
            .distance_ly(SystemId::CEVILIS, target)
            .ok()?
            .powi(2)
            * 3600.;
        (elapsed >= duration).then_some(target)
    }
    fn launch_pose(
        &self,
        data: &crate::station::OriginalStationData,
        tick: u64,
    ) -> Option<RigidPose> {
        let mut pose = CevilisRole::Launch.pose(data)?;
        let distance = self.egress.distance_with(tick, WORK_SPEED, ACCEL)
            + self.passage.distance_with(tick, SPEED, ACCEL);
        pose.position = forward(pose, distance);
        Some(pose)
    }
    fn disk(&self, data: &crate::station::OriginalStationData) -> Option<RigidPose> {
        Some(passage_disk(
            self.launch_pose(data, self.opening?.tick)?,
            RADIUS,
        ))
    }
    pub(super) fn departed(&self) -> Option<(u64, u64)> {
        self.passage.departed()
    }
}

fn near(a: Vec3, b: Vec3, d: f64) -> bool {
    let v = Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    v.dot(v) < d * d
}

impl World {
    pub(super) fn cevilis_actor_pose(
        &self,
        role: CevilisRole,
        system: SystemId,
        data: &crate::station::OriginalStationData,
        tick: u64,
    ) -> Option<RigidPose> {
        if system != SystemId::CEVILIS {
            let a = self.c08.rescue_flight.arrival?;
            if role != CevilisRole::Launch
                || tick < a.tick
                || self.c08.rescue.as_ref()?.route.get(1) != Some(&system)
            {
                return None;
            }
            return self.c08.rescue_flight.course.pose_at(tick);
        }
        if role != CevilisRole::Launch {
            return role.pose(data);
        }
        if self
            .c08
            .rescue_flight
            .departed()
            .is_some_and(|(t, _)| tick >= t)
        {
            return None;
        }
        self.c08.rescue_flight.launch_pose(data, tick)
    }
    pub fn wayfarer_rescue_fuel_ly(&self) -> Option<f64> {
        self.c08.crew_log?;
        let mut fuel = 13.;
        if self.c08.rescue_flight.departed().is_some() {
            let route = &self.c08.rescue.as_ref()?.route;
            fuel -= self
                .navigation_catalogue
                .as_ref()?
                .distance_ly(*route.first()?, *route.get(1)?)
                .ok()?;
        }
        Some(
            self.wayfarer_rescue_fuel_purchase()
                .map_or(fuel, |p| p.reservoir_after_ly),
        )
    }
    pub fn wayfarer_rescue_fuel_purchase(&self) -> Option<CustodianFuelPurchase> {
        self.c08.rescue_flight.sale?;
        self.custodian_fuel_quote(
            &self.c08.rescue.as_ref()?.route,
            self.c08.rescue_flight.course.berth?,
        )
    }
    pub fn wayfarer_rescue_berth(&self) -> Option<SystemId> {
        self.c08.rescue_flight.course.berth?;
        self.c08.rescue.as_ref()?.route.get(1).copied()
    }
    fn receive_rescue_hull(&mut self) {
        let flight = &self.c08.rescue_flight;
        let Some(a) = flight.arrival else { return };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        let Some(escort) = &self.c08.rescue else {
            return;
        };
        let Some(target) = escort.route.get(1).copied() else {
            return;
        };
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || nav.system != target
            || nav.travel.is_some()
        {
            return;
        }
        let tick = self.state.tick;
        if let Some(berth) = flight.course.berth {
            if tick > berth
                && flight.sale.is_none()
                && let Some(quote) = self.custodian_fuel_quote(&escort.route, berth)
            {
                self.c08.rescue_flight.sale = Some(Purchase {
                    tick,
                    visit: nav.visit,
                    units: quote.billed_tenths,
                });
            }
            return;
        }
        let Some(speed) = flight.passage.speed_with(ACCEL, SPEED) else {
            return;
        };
        if let Some((next, berth)) =
            self.custodian_berth_step(&flight.course, a.tick, speed, target, BerthingHull::Rescue)
        {
            self.c08.rescue_flight.course.accept(tick, next, berth);
        }
    }
    pub fn wayfarer_rescue_departure(&self) -> Option<(u64, u64)> {
        self.c08.rescue_flight.departed()
    }
    pub fn wayfarer_rescue_entrance(&self) -> Option<(RigidPose, f64, SystemId)> {
        let f = &self.c08.rescue_flight;
        if self.navigation?.snapshot(0).system != SystemId::CEVILIS
            || f.departed().is_some()
            || f.opening?.elapsed_seconds(self)? > 120.
        {
            return None;
        }
        Some((
            f.disk(self.station_data.as_ref()?)?,
            (2. * RADIUS).max(20.),
            *self.c08.rescue.as_ref()?.route.get(1)?,
        ))
    }
    fn crew_drive_clear(&self, body: RigidPose, target: SystemId) -> bool {
        let Some(data) = self.station_data.as_ref() else {
            return false;
        };
        let Some(distance) = self
            .navigation_catalogue
            .as_ref()
            .and_then(|cat| cat.distance_ly(SystemId::CEVILIS, target).ok())
        else {
            return false;
        };
        let Some(sky) = self.celestial_snapshot() else {
            return false;
        };
        let Some(player) = crate::station::flight_pose(self.state.position, self.state.orientation)
        else {
            return false;
        };
        let lock = BASIC_MASS_LOCK_DISTANCE;
        let tender = CevilisRole::Tender.pose(data);
        distance > 0.
            && distance <= 10.
            && self
                .wayfarer_rescue_fuel_ly()
                .is_some_and(|fuel| distance <= fuel)
            && !near(body.position, player.position, lock)
            && !near(body.position, data.station_pose().pose.position, lock)
            && tender.is_some_and(|t| !near(body.position, t.position, lock))
            && !self
                .traffic
                .drive_mass_locked(SystemId::CEVILIS, body.position, lock)
            && [sky.sun, sky.planet]
                .into_iter()
                .all(|b| !near(body.position, b.position, b.radius * 4.))
    }
    pub fn wayfarer_rescue_arrival(&self) -> Option<SystemId> {
        self.c08.rescue_flight.arrival?;
        self.c08.rescue.as_ref()?.route.get(1).copied()
    }
    fn admit_rescue_arrival(&mut self) {
        if self.c08.rescue_flight.arrival.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return;
        }
        let clock = self.combat.physical_tick();
        let Some(target) = self.c08.rescue_flight.due_at(self, clock) else {
            return;
        };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system != target || nav.travel.is_some() {
            return;
        }
        let Some(pieces) = CevilisRole::Launch.pieces() else {
            return;
        };
        let pose = exit();
        let radius = crate::mule::rounded_maximum_origin_radius(pieces);
        if self.custodian_translation_clear(target, pose, pose, radius, pieces) {
            self.c08.rescue_flight.arrival = Some(Arrival {
                visit: nav.visit,
                tick: self.state.tick,
                clock,
            });
        }
    }
    pub(in crate::flight) fn advance_rescue_flight(&mut self) {
        if !cfg!(c08_original_crew_log_pack) || self.c08.rescue.is_none() {
            return;
        }
        if self.c08.rescue_flight.departed().is_some() {
            self.admit_rescue_arrival();
            self.receive_rescue_hull();
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        let tick = self.state.tick;
        let clock = self.combat.physical_tick();
        let f = &self.c08.rescue_flight;
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || nav.system != SystemId::CEVILIS
            || nav.travel.is_some()
        {
            if f.opening.is_none() {
                self.c08.rescue_flight.charge = None;
            }
            return;
        }
        let Some(target) = self
            .c08
            .rescue
            .as_ref()
            .and_then(|e| e.route.get(1))
            .copied()
        else {
            return;
        };
        let Some(data) = self.station_data.as_ref() else {
            return;
        };
        let Some(before) = f.launch_pose(data, tick) else {
            return;
        };
        let Some(pieces) = CevilisRole::Launch.pieces() else {
            return;
        };
        if f.egress.distance_with(tick, WORK_SPEED, ACCEL) < RELEASE {
            let Some(step) = f.egress.step_with(tick, WORK_SPEED, ACCEL) else {
                return;
            };
            let after = RigidPose {
                position: forward(before, step),
                ..before
            };
            if self.custodian_translation_clear(SystemId::CEVILIS, before, after, RADIUS, pieces) {
                self.c08.rescue_flight.egress.record(tick);
            }
            return;
        }
        if let Some(o) = f.opening {
            if o.elapsed_seconds(self).is_none_or(|s| s > 120.) {
                // Keep the attained position on expiry. A fresh opening starts ahead of it.
                self.c08.rescue_flight.opening = None;
                self.c08.rescue_flight.charge = None;
                return;
            }
            let Some(disk) = f.disk(data) else { return };
            let Some(step) = f.passage.step_with(tick, SPEED, ACCEL) else {
                return;
            };
            let after = RigidPose {
                position: forward(before, step),
                ..before
            };
            if !self.custodian_translation_clear(SystemId::CEVILIS, before, after, RADIUS, pieces) {
                return;
            }
            let crossed = swept_entry(
                disk,
                (2. * RADIUS).max(20.),
                before.position,
                after.position,
                RADIUS,
            );
            if crossed && !self.crew_drive_clear(before, target) {
                return;
            }
            let f = &mut self.c08.rescue_flight;
            f.passage.record(tick);
            if crossed {
                f.passage.departure = Some((tick, clock));
                f.charge = None;
            }
        } else {
            let clear = self.crew_drive_clear(before, target);
            let f = &mut self.c08.rescue_flight;
            if !clear {
                f.charge = None;
                return;
            }
            let mut charge = f
                .charge
                .filter(|c| c.visit == nav.visit && c.last.checked_add(1) == Some(clock))
                .unwrap_or(Charge {
                    visit: nav.visit,
                    start: clock,
                    last: clock,
                });
            charge.last = clock;
            f.charge = Some(charge);
            if clock - charge.start >= ACTIVATION {
                f.opening = Some(Opening {
                    visit: nav.visit,
                    tick,
                    clock,
                });
            }
        }
    }
}
