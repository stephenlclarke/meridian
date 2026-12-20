//! Observe the escort's actual station-local position and velocity on a shared flight tick.
use super::{
    Carrier, ConvoyDelivery, ConvoyRegistration, ConvoyTransport, DISTANCE_PER_SPEED_UNIT,
    DockContext, DockOrigin, MotionFrame, SystemId, Vec3, World, flight_pose,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormationStatus {
    #[default]
    Rendezvous,
    OnStation,
    Separated,
    Rejoined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormationChange {
    pub status: FormationStatus,
    pub tick: u64,
    pub system: SystemId,
    pub player_visit: u64,
}

/// Physical evidence for the development receiver; gathering it never changes credits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceivingRecord {
    pub escort: DockContext,
    pub contact: FormationChange,
    pub carriers: [ConvoyDelivery; 2],
}

/// Geometric tracking uses the original formation controller's position and
/// relative-velocity bounds. The sequential formation uses the 198 m separation
/// flown in the first-issue moving-port qualification.
pub struct ConvoyEscort {
    registration: ConvoyRegistration,
    status: FormationStatus,
    previous_tick: u64,
    first_contact: Option<FormationChange>,
    escorted_departure: bool,
    last_change: Option<FormationChange>,
}
impl ConvoyEscort {
    pub fn new(transport: &ConvoyTransport) -> Self {
        Self {
            registration: transport.registration,
            status: FormationStatus::Rendezvous,
            previous_tick: transport.start_tick,
            first_contact: None,
            escorted_departure: false,
            last_change: None,
        }
    }
    pub fn status(&self) -> FormationStatus {
        self.status
    }
    pub fn last_change(&self) -> Option<FormationChange> {
        self.last_change
    }
    pub fn first_contact(&self) -> Option<FormationChange> {
        self.first_contact
    }

    /// The native desk observes three real berths and the original consignments.
    /// Commerce admission and the funded service account are separate authorities.
    pub fn receiving_record(
        &self,
        world: &World,
        transport: &ConvoyTransport,
    ) -> Option<ReceivingRecord> {
        let berth = world.current_dock_context()?;
        let contact = self.first_contact?;
        if !self.escorted_departure
            || self.registration != transport.registration
            || self.previous_tick != transport.tick
            || world.snapshot().tick != transport.tick
            || !world.pulse.alive()
            || world.is_paused()
            || berth.owner() != self.registration.origin.owner()
            || berth.ship() != self.registration.origin.ship()
            || berth.system() != SystemId::NAVIDOR
            || berth.actor_entity() != 1
            || berth.origin() != DockOrigin::PhysicalEntry
            || berth.visit() <= self.registration.origin.visit()
            || berth.tick() <= contact.tick
        {
            return None;
        }
        Some(ReceivingRecord {
            escort: berth,
            contact,
            carriers: [
                transport.delivery(Carrier::Lead)?,
                transport.delivery(Carrier::Trail)?,
            ],
        })
    }

    pub fn observe(
        &mut self,
        world: &World,
        transport: &ConvoyTransport,
    ) -> Result<FormationStatus, &'static str> {
        let s = world.snapshot();
        if transport.registration != self.registration
            || world.commander_id() != Some(self.registration.origin.owner())
            || world.player_ship_id() != Some(self.registration.origin.ship())
            || s.tick != transport.tick
            || self.previous_tick.checked_add(1) != Some(s.tick)
        {
            return Err("Escort observation belongs to another flight or tick");
        }
        let nav = s.navigation.ok_or("Commander navigation unavailable")?;
        if transport.vessels.iter().any(|v| v.loss.is_some()) {
            return Ok(self.update(FormationStatus::Separated, s.tick, nav.system, nav.visit));
        }
        if nav
            .travel
            .is_some_and(|t| t.destination == SystemId::NAVIDOR)
            && nav.system == SystemId::AVENOR
            && nav.visit == self.registration.origin.visit() + 1
            && matches!(
                self.status,
                FormationStatus::OnStation | FormationStatus::Rejoined
            )
        {
            self.escorted_departure = true;
        }
        // A docked ship or a pilot in transit has no formation slot to track.
        // Keep each last flight observation until all three can share a local frame.
        if s.mode != crate::FlightMode::Flight
            || nav.travel.is_some()
            || transport.vessels.iter().any(|v| {
                v.frame.is_none()
                    || v.navigation.snapshot(v.fuel).travel.is_some()
                    || v.navigation.snapshot(v.fuel).system != nav.system
            })
        {
            self.previous_tick = s.tick;
            return Ok(self.status);
        }
        let stock = world
            .station_at_visit(nav.visit)
            .ok_or("Carrier geometry unavailable")?
            .npc_geometry();
        let player = MotionFrame::from(s);
        let frames = transport.vessels.map(|v| v.frame);
        let tracking = if let [Some(lead), Some(trail)] = frames {
            world.pulse.alive()
                && !world.is_paused()
                && tracks_slot(player, lead, 198., stock.player_radius())
                && tracks_slot(trail, lead, -198., stock.player_radius())
        } else {
            false
        };
        let next = match (self.status, tracking) {
            (FormationStatus::Rendezvous, true) => FormationStatus::OnStation,
            (FormationStatus::OnStation | FormationStatus::Rejoined, false) => {
                FormationStatus::Separated
            }
            (FormationStatus::Separated, true) => FormationStatus::Rejoined,
            (phase, _) => phase,
        };
        Ok(self.update(next, s.tick, nav.system, nav.visit))
    }
    fn update(
        &mut self,
        next: FormationStatus,
        tick: u64,
        system: SystemId,
        player_visit: u64,
    ) -> FormationStatus {
        if next != self.status {
            let change = FormationChange {
                status: next,
                tick,
                system,
                player_visit,
            };
            if next == FormationStatus::OnStation {
                self.first_contact = Some(change);
            }
            self.last_change = Some(change);
            self.status = next;
        }
        self.previous_tick = tick;
        self.status
    }
}
fn tracks_slot(member: MotionFrame, lead: MotionFrame, offset: f64, radius: f64) -> bool {
    let Some(base) = flight_pose(lead.position, lead.orientation) else {
        return false;
    };
    let Some(p) = flight_pose(member.position, member.orientation) else {
        return false;
    };
    let desired = base.orientation.z;
    let goal_speed = f64::from(lead.speed * DISTANCE_PER_SPEED_UNIT);
    let speed = f64::from(member.speed * DISTANCE_PER_SPEED_UNIT);
    let distance = Vec3::new(
        p.position.x - base.position.x - offset * desired.x,
        p.position.y - base.position.y - offset * desired.y,
        p.position.z - base.position.z - offset * desired.z,
    );
    let dv = Vec3::new(
        p.orientation.z.x * speed - desired.x * goal_speed,
        p.orientation.z.y * speed - desired.y * goal_speed,
        p.orientation.z.z * speed - desired.z * goal_speed,
    );
    distance.dot(distance).sqrt() <= (radius * 0.25).max(1.)
        && dv.dot(dv).sqrt() <= (goal_speed * 0.05).max(1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        OriginalStationData,
        convoy::{ConvoyPilotLog, EscortCourse},
        flight::FlightInput,
        navigation::OriginalNavigation,
    };
    #[test]
    fn earned_player_separates_and_physically_rejoins_two_original_carriers() -> Result<(), String>
    {
        use crate::flight::equipment::tests::{earned_world, journey};
        let mut world = earned_world(19427);
        let tick = world.snapshot().tick;
        world.request_refuel(tick).map_err(|e| e.to_string())?;
        let targeting = world
            .review_module(
                crate::ModuleAction::Purchase {
                    kind: crate::ModuleKind::Targeting(crate::equipment::TargetingTier::Basic),
                },
                tick,
            )
            .map_err(|e| e.to_string())?;
        world
            .prepare_module(targeting, tick)
            .map_err(|e| e.to_string())?
            .commit();
        journey(&mut world, SystemId::AVENOR);
        let station = OriginalStationData::bundled().map_err(|e| e.to_string())?;
        world
            .request_refuel(world.snapshot().tick)
            .map_err(|e| e.to_string())?;
        let opening = world.save_bytes().map_err(|e| e.to_string())?;
        let mut transport = ConvoyTransport::source_replay(&world)?;
        let mut escort = ConvoyEscort::new(&transport);
        let mut pilot = ConvoyPilotLog::default();
        pilot.set_course(&mut world, EscortCourse::Launch)?;
        let mut step = |w: &mut World,
                        t: &mut ConvoyTransport,
                        e: &mut ConvoyEscort,
                        speed: f32|
         -> Result<FormationStatus, String> {
            let throttle = ((speed - w.snapshot().speed)
                / (super::super::super::ACCELERATION * super::super::super::FIXED_DELTA_SECONDS))
                .clamp(-1., 1.);
            pilot.fly(
                w,
                FlightInput {
                    throttle,
                    ..Default::default()
                },
            )?;
            t.step(&station, [FlightInput::default(); 2])?;
            Ok(e.observe(w, t)?)
        };
        for _ in 0..82 {
            step(&mut world, &mut transport, &mut escort, 8.)?;
        }
        transport.launch(Carrier::Lead, &station)?;
        for _ in 0..82 {
            step(&mut world, &mut transport, &mut escort, 8.)?;
        }
        transport.launch(Carrier::Trail, &station)?;
        assert_eq!(
            step(&mut world, &mut transport, &mut escort, 8.)?,
            FormationStatus::OnStation
        );
        let first = escort.first_contact();
        for _ in 0..100 {
            step(&mut world, &mut transport, &mut escort, 9.)?;
        }
        assert_eq!(escort.status(), FormationStatus::Separated);
        assert!(escort.observe(&world, &transport).is_err());
        for _ in 0..87 {
            step(&mut world, &mut transport, &mut escort, 7.)?;
        }
        for _ in 0..35 {
            step(&mut world, &mut transport, &mut escort, 8.)?;
        }
        assert_eq!(escort.status(), FormationStatus::Rejoined);
        assert_eq!(first, escort.first_contact());
        assert!(
            escort
                .last_change()
                .is_some_and(|c| c.tick <= world.snapshot().tick)
        );
        let chart = OriginalNavigation::bundled().map_err(|e| e.to_string())?;
        let cash = world.credits_tenths();
        let mut partial = false;
        for i in 0..9500 {
            if i == 100 {
                transport.begin_transit(Carrier::Lead, &chart)?;
            }
            if i == 210 {
                transport.begin_transit(Carrier::Trail, &chart)?;
            }
            let snap = world.snapshot();
            let target = if snap
                .navigation
                .is_some_and(|n| n.system == SystemId::NAVIDOR && snap.position[2] < 2500.)
            {
                4.
            } else {
                8.
            };
            if i == 0 {
                pilot.set_course(&mut world, EscortCourse::JumpToNavidor)?;
            }
            pilot
                .fly(
                    &mut world,
                    FlightInput {
                        throttle: ((target - snap.speed)
                            / (super::super::super::ACCELERATION
                                * super::super::super::FIXED_DELTA_SECONDS))
                            .clamp(-1., 1.),
                        ..Default::default()
                    },
                )
                .map_err(|e| e.to_string())?;
            let controls = Carrier::BOTH.map(|r| {
                let speed = transport.vessels[r.index()].frame.map_or(0., |f| f.speed);
                FlightInput {
                    throttle: ((7. - speed)
                        / (super::super::super::ACCELERATION
                            * super::super::super::FIXED_DELTA_SECONDS))
                        .clamp(-1., 1.),
                    ..Default::default()
                }
            });
            transport.step(&station, controls)?;
            escort.observe(&world, &transport)?;
            if transport.delivery(Carrier::Lead).is_some()
                && transport.delivery(Carrier::Trail).is_none()
                && !partial
            {
                assert!(escort.receiving_record(&world, &transport).is_none());
                let flight_bytes = transport.checkpoint();
                let player_bytes = pilot.checkpoint();
                let saved_contact = escort.first_contact();
                world = World::from_save_bytes(&world.save_bytes().map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
                assert!(
                    ConvoyPilotLog::restore(&opening, &world, &player_bytes[..8], &flight_bytes)
                        .is_err()
                );
                (pilot, transport, escort) =
                    ConvoyPilotLog::restore(&opening, &world, &player_bytes, &flight_bytes)?;
                assert_eq!(escort.first_contact(), saved_contact);
                assert!(escort.receiving_record(&world, &transport).is_none());
                partial = true;
            }
            if let Some(record) = escort.receiving_record(&world, &transport) {
                assert!(partial);
                world = World::from_save_bytes(&world.save_bytes().map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
                let (_, cold_transport, cold_escort) = ConvoyPilotLog::restore(
                    &opening,
                    &world,
                    &pilot.checkpoint(),
                    &transport.checkpoint(),
                )?;
                assert_eq!(
                    cold_escort.receiving_record(&world, &cold_transport),
                    Some(record)
                );
                assert_eq!(record.escort.system(), SystemId::NAVIDOR);
                assert_eq!(record.carriers.map(|v| v.fuel_spent), [75, 75]);
                assert_eq!(cash, world.credits_tenths());
                eprintln!(
                    "Escort receipt {:?}; carrier berths {:?}; original units {:?}",
                    record.escort,
                    record.carriers.map(|v| v.berth),
                    record
                        .carriers
                        .map(|v| v.units.map(|u| (u.carrier, u.ordinal)))
                );
                world
                    .request_launch(world.snapshot().tick)
                    .map_err(|e| e.to_string())?;
                assert!(matches!(
                    ConvoyPilotLog::restore(
                        &opening,
                        &world,
                        &pilot.checkpoint(),
                        &transport.checkpoint()
                    ),
                    Err("Escort journey does not match current commander")
                ));
                return Ok(());
            }
        }
        Err(format!(
            "No joint Navidor receiving record: {:?} {:?}",
            world.current_dock_context(),
            Carrier::BOTH.map(|r| transport.delivery(r))
        ))
    }
}
