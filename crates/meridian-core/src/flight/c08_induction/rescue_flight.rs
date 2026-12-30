//! The marked SH029 uses its own drive, physical opening and fuel.
use super::{
    ark_arrival::{Arrival, exit},
    ark_berth::{BerthingHull, Course},
    ark_drive::{ACTIVATION, Charge},
    ark_fuel::{CustodianFuelPurchase, Purchase},
    ark_motion::{Motion, swept_entry},
    ark_passage::{Opening, forward, passage_disk},
    ark_relaunch::Relaunch,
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
/// The consented first journey and the paid supplier departure share one physical drive.
#[derive(Clone, Copy)]
struct Leg {
    source: SystemId,
    target: SystemId,
    start: u64,
    clock: u64,
    first_visit: u64,
    supplier: Option<Relaunch>,
}
impl Leg {
    fn current(w: &World) -> Option<Self> {
        let escort = w.c08.rescue.as_ref()?;
        let [first, supplier, receiver] = escort.route.as_slice() else {
            return None;
        };
        Some(if let Some(launch) = w.c08.rescue_relaunch {
            Self {
                source: *supplier,
                target: *receiver,
                start: launch.tick,
                clock: launch.clock,
                first_visit: launch.visit,
                supplier: Some(launch),
            }
        } else {
            Self {
                source: *first,
                target: *supplier,
                start: escort.berth.tick,
                clock: escort.berth.clock,
                first_visit: escort.berth.dock.visit().checked_add(1)?,
                supplier: None,
            }
        })
    }
    fn release(self) -> f64 {
        if self.supplier.is_some() {
            RELEASE - 500.
        } else {
            RELEASE
        }
    }
}
impl Flight {
    pub(super) fn progressed_after(&self, tick: u64) -> bool {
        self.egress.moved_after(tick)
            || self.passage.moved_after(tick)
            || self.opening.is_some_and(|o| o.tick > tick)
            || self.arrival.is_some_and(|a| a.tick > tick)
            || self.course.moved_after(tick)
            || self.sale.is_some_and(|p| p.tick > tick)
    }
    pub(super) fn berth_tick(&self) -> Option<u64> {
        self.course.berth
    }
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
    fn decode_flight_prefix(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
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
        })
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let mut f = Self::decode_flight_prefix(r)?;
        let escort = w.c08.rescue.as_ref().ok_or(INVALID)?;
        let leg = Leg::current(w).ok_or(INVALID)?;
        f.egress.validate_runs(leg.start, w.state.tick)?;
        let distance = f.egress.distance_with(w.state.tick, WORK_SPEED, ACCEL);
        if f.egress.departed().is_some() || distance >= leg.release() + WORK_SPEED / 60.0 {
            return Err(INVALID);
        }
        if let Some(c) = f.charge
            && (c.visit < leg.first_visit
                || c.start <= leg.clock
                || c.last < c.start
                || c.last > w.combat.physical_tick()
                || f.passage.departed().is_some()
                || w.jump_journal
                    .system_at_visit(c.visit, w.c08.losses.launch_end().unwrap_or(w.state.tick))?
                    != leg.source)
        {
            return Err(INVALID);
        }
        if let Some(o) = f.opening {
            if o.tick <= leg.start
                || o.tick > w.state.tick
                || o.clock > w.combat.physical_tick()
                || o.visit < leg.first_visit
                || w.jump_journal.system_at_visit(o.visit, o.tick)? != leg.source
                || f.egress.distance_with(o.tick, WORK_SPEED, ACCEL) < leg.release()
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
        f.passage.validate_runs(leg.start, w.state.tick)?;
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
            if leg.supplier.is_some() {
                return Err(INVALID);
            }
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
        let leg = Leg::current(w)?;
        let catalogue = w.navigation_catalogue.as_ref()?;
        let elapsed = clock.checked_sub(departed)? as f64 / 60.
            + w.jump_journal
                .travel_seconds_between(departed, clock, catalogue)?;
        let duration = catalogue.distance_ly(leg.source, leg.target).ok()?.powi(2) * 3600.;
        (elapsed >= duration).then_some(leg.target)
    }
    fn launch_pose(
        &self,
        data: &crate::station::OriginalStationData,
        tick: u64,
        supplier: Option<Relaunch>,
    ) -> Option<RigidPose> {
        let mut pose = match supplier {
            Some(l) => l.pose_at(tick)?,
            None => CevilisRole::Launch.pose(data)?,
        };
        let distance = self.egress.distance_with(tick, WORK_SPEED, ACCEL)
            + self.passage.distance_with(tick, SPEED, ACCEL);
        pose.position = forward(pose, distance);
        Some(pose)
    }
    fn disk(
        &self,
        data: &crate::station::OriginalStationData,
        supplier: Option<Relaunch>,
    ) -> Option<RigidPose> {
        Some(passage_disk(
            self.launch_pose(data, self.opening?.tick, supplier)?,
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
    pub(in crate::flight) fn encode_rescue_journey(&self, w: &mut Writer) -> Result<(), SaveError> {
        let state = &self.c08;
        state.rescue_flight.encode(w)?;
        w.option(state.rescue_relaunch.as_ref(), |w, l| l.encode(w));
        if state.rescue_relaunch.is_some() {
            w.bool(state.rescue_onward.started());
            if state.rescue_onward.started() {
                state.rescue_onward.encode(w)?;
            }
            w.option(state.crew_received.as_ref(), |w, row| row.encode(w));
        }
        Ok(())
    }

    pub(in crate::flight) fn decode_rescue_journey(
        &mut self,
        r: &mut Reader<'_>,
    ) -> Result<(), SaveError> {
        self.c08.rescue_flight = Flight::decode(r, self)?;
        if r.bool()? {
            let paid = self.c08.rescue_flight.sale.ok_or(INVALID)?;
            self.c08.rescue_relaunch =
                Some(Relaunch::decode_for(r, self, paid.tick, SystemId::VERASEL)?);
            if r.bool()? {
                self.c08.rescue_onward = Flight::decode(r, self)?;
            }
            if r.bool()? {
                self.c08.crew_received = Some(super::rescue::Receiving::decode(r, self)?);
            }
        }
        Ok(())
    }
    fn rescue_leg(&self) -> &Flight {
        if self.c08.rescue_relaunch.is_some() {
            &self.c08.rescue_onward
        } else {
            &self.c08.rescue_flight
        }
    }
    fn rescue_leg_mut(&mut self) -> &mut Flight {
        if self.c08.rescue_relaunch.is_some() {
            &mut self.c08.rescue_onward
        } else {
            &mut self.c08.rescue_flight
        }
    }
    pub(super) fn cevilis_actor_pose(
        &self,
        role: CevilisRole,
        system: SystemId,
        data: &crate::station::OriginalStationData,
        tick: u64,
    ) -> Option<RigidPose> {
        if system != SystemId::CEVILIS {
            if role != CevilisRole::Launch {
                return None;
            }
            let route = &self.c08.rescue.as_ref()?.route;
            if route.get(2) == Some(&system) {
                let flight = &self.c08.rescue_onward;
                return (tick >= flight.arrival?.tick)
                    .then(|| flight.course.pose_at(tick))
                    .flatten();
            }
            if route.get(1) != Some(&system) || tick < self.c08.rescue_flight.arrival?.tick {
                return None;
            }
            if let Some(launch) = self.c08.rescue_relaunch.filter(|l| tick >= l.tick) {
                let flight = &self.c08.rescue_onward;
                if flight.departed().is_some_and(|(t, _)| tick >= t) {
                    return None;
                }
                return flight.launch_pose(data, tick, Some(launch));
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
        self.c08.rescue_flight.launch_pose(data, tick, None)
    }
    pub fn wayfarer_rescue_fuel_ly(&self) -> Option<f64> {
        if self.wayfarer_launch_lost() {
            return None;
        }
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
        fuel = self
            .wayfarer_rescue_fuel_purchase()
            .map_or(fuel, |p| p.reservoir_after_ly);
        if self.c08.rescue_onward.departed().is_some() {
            let leg = Leg::current(self)?;
            fuel -= self
                .navigation_catalogue
                .as_ref()?
                .distance_ly(leg.source, leg.target)
                .ok()?;
        }
        Some(fuel)
    }
    pub fn wayfarer_rescue_fuel_purchase(&self) -> Option<CustodianFuelPurchase> {
        self.c08.rescue_flight.sale?;
        self.custodian_fuel_quote(
            &self.c08.rescue.as_ref()?.route,
            self.c08.rescue_flight.course.berth?,
        )
    }
    pub fn wayfarer_rescue_berth(&self) -> Option<SystemId> {
        if self.c08.rescue_onward.course.berth.is_some() {
            return Some(Leg::current(self)?.target);
        }
        if self.c08.rescue_relaunch.is_some() {
            return None;
        }
        self.c08.rescue_flight.course.berth?;
        self.c08.rescue.as_ref()?.route.get(1).copied()
    }
    fn receive_rescue_hull(&mut self) {
        let flight = self.rescue_leg();
        let Some(a) = flight.arrival else { return };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        let Some(escort) = &self.c08.rescue else {
            return;
        };
        let Some(leg) = Leg::current(self) else {
            return;
        };
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || nav.system != leg.target
            || nav.travel.is_some()
        {
            return;
        }
        let tick = self.state.tick;
        if let Some(berth) = flight.course.berth {
            if leg.supplier.is_none()
                && tick > berth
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
        if let Some((next, berth)) = self.custodian_berth_step(
            &flight.course,
            a.tick,
            speed,
            leg.target,
            BerthingHull::Rescue,
        ) {
            self.rescue_leg_mut().course.accept(tick, next, berth);
        }
    }
    /// First physical Cevilis departure, retained through both legs.
    pub fn wayfarer_rescue_departure(&self) -> Option<(u64, u64)> {
        self.c08.rescue_flight.departed()
    }
    pub fn wayfarer_rescue_entrance(&self) -> Option<(RigidPose, f64, SystemId)> {
        if self.wayfarer_launch_lost() {
            return None;
        }
        let leg = Leg::current(self)?;
        let f = self.rescue_leg();
        if self.navigation?.snapshot(0).system != leg.source
            || f.departed().is_some()
            || f.opening?.elapsed_seconds(self)? > 120.
        {
            return None;
        }
        Some((
            f.disk(self.station_data.as_ref()?, leg.supplier)?,
            (2. * RADIUS).max(20.),
            leg.target,
        ))
    }
    fn crew_drive_clear(&self, body: RigidPose, leg: Leg) -> bool {
        let Some(data) = self.station_data.as_ref() else {
            return false;
        };
        let Some(distance) = self
            .navigation_catalogue
            .as_ref()
            .and_then(|cat| cat.distance_ly(leg.source, leg.target).ok())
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
            && (leg.supplier.is_some()
                || tender.is_some_and(|t| !near(body.position, t.position, lock)))
            && !self
                .traffic
                .drive_mass_locked(leg.source, body.position, lock)
            && [sky.sun, sky.planet]
                .into_iter()
                .all(|b| !near(body.position, b.position, b.radius * 4.))
    }
    pub fn wayfarer_rescue_arrival(&self) -> Option<SystemId> {
        if self.c08.rescue_onward.arrival.is_some() {
            return Some(Leg::current(self)?.target);
        }
        self.c08.rescue_flight.arrival?;
        self.c08.rescue.as_ref()?.route.get(1).copied()
    }
    fn admit_rescue_arrival(&mut self) {
        if self.rescue_leg().arrival.is_some()
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return;
        }
        let clock = self.combat.physical_tick();
        let Some(target) = self.rescue_leg().due_at(self, clock) else {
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
            self.rescue_leg_mut().arrival = Some(Arrival {
                visit: nav.visit,
                tick: self.state.tick,
                clock,
            });
        }
    }
    fn try_rescue_relaunch(&mut self) {
        let Some(paid) = self.c08.rescue_flight.sale else {
            return;
        };
        if self.c08.rescue_relaunch.is_some()
            || self.state.tick <= paid.tick
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system != SystemId::VERASEL || nav.travel.is_some() {
            return;
        }
        let l = Relaunch {
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
            visit: nav.visit,
        };
        if let Some(pose) = l.pose_at(l.tick)
            && let Some(hull) = CevilisRole::Launch.pieces()
            && self.custodian_translation_clear(nav.system, pose, pose, RADIUS, hull)
        {
            self.c08.rescue_relaunch = Some(l);
        }
    }
    pub(in crate::flight) fn advance_rescue_flight(&mut self) {
        if self.c08.rescue.is_none() {
            return;
        }
        self.try_rescue_relaunch();
        let Some(leg) = Leg::current(self) else {
            return;
        };
        if self.rescue_leg().departed().is_some() {
            self.admit_rescue_arrival();
            self.receive_rescue_hull();
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        let tick = self.state.tick;
        let clock = self.combat.physical_tick();
        let f = self.rescue_leg();
        if self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || nav.system != leg.source
            || nav.travel.is_some()
        {
            if f.opening.is_none() {
                self.rescue_leg_mut().charge = None;
            }
            return;
        }
        if tick <= leg.start {
            return;
        }
        let Some(data) = self.station_data.as_ref() else {
            return;
        };
        let Some(before) = f.launch_pose(data, tick, leg.supplier) else {
            return;
        };
        let Some(pieces) = CevilisRole::Launch.pieces() else {
            return;
        };
        if f.egress.distance_with(tick, WORK_SPEED, ACCEL) < leg.release() {
            let Some(step) = f.egress.step_with(tick, WORK_SPEED, ACCEL) else {
                return;
            };
            let after = RigidPose {
                position: forward(before, step),
                ..before
            };
            if self.custodian_translation_clear(leg.source, before, after, RADIUS, pieces) {
                self.rescue_leg_mut().egress.record(tick);
            }
            return;
        }
        if let Some(o) = f.opening {
            if o.elapsed_seconds(self).is_none_or(|s| s > 120.) {
                // Keep the attained position on expiry. A fresh opening starts ahead of it.
                self.rescue_leg_mut().opening = None;
                self.rescue_leg_mut().charge = None;
                return;
            }
            let Some(disk) = f.disk(data, leg.supplier) else {
                return;
            };
            let Some(step) = f.passage.step_with(tick, SPEED, ACCEL) else {
                return;
            };
            let after = RigidPose {
                position: forward(before, step),
                ..before
            };
            if !self.custodian_translation_clear(leg.source, before, after, RADIUS, pieces) {
                return;
            }
            let crossed = swept_entry(
                disk,
                (2. * RADIUS).max(20.),
                before.position,
                after.position,
                RADIUS,
            );
            if crossed && !self.crew_drive_clear(before, leg) {
                return;
            }
            let f = self.rescue_leg_mut();
            f.passage.record(tick);
            if crossed {
                f.passage.departure = Some((tick, clock));
                f.charge = None;
            }
        } else {
            let clear = self.crew_drive_clear(before, leg);
            let f = self.rescue_leg_mut();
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
