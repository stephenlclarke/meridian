//! W06 native two-carrier transport. This state does not modify the commander's account.
mod escort;
#[cfg(test)]
mod loss_tests;
mod pilot;
mod replay;
use super::solar::{Motion, MotionFrame};
use super::{FlightInput, PlayerHullKind, World};
use crate::docking::{RigidPose, Vec3};
use crate::navigation::{
    DockContext, DockOrigin, DriveGrade, FUEL_CAPACITY, NavigationState, OriginalNavigation,
    STOCK_JUMP_REACH_LY, SystemId,
};
use crate::station::{DISTANCE_PER_SPEED_UNIT, OriginalStationData, flight_pose};
pub use escort::{ConvoyEscort, FormationChange, FormationStatus, ReceivingRecord};
pub use pilot::{ConvoyPilotLog, EscortCourse};
use replay::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carrier {
    Lead,
    Trail,
}
impl Carrier {
    fn index(self) -> usize {
        match self {
            Self::Lead => 0,
            Self::Trail => 1,
        }
    }
    const BOTH: [Self; 2] = [Self::Lead, Self::Trail];
}

/// The pilot, drive and both units belong to the registered carrier for the whole issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvoyRegistration {
    pub origin: DockContext,
    pub issue_revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvoyUnit {
    pub registration: ConvoyRegistration,
    pub carrier: Carrier,
    pub ordinal: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvoyPilot {
    pub registration: ConvoyRegistration,
    pub carrier: Carrier,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvoyBerth {
    pub carrier: Carrier,
    pub system: SystemId,
    pub visit: u64,
    pub station: u64,
    pub sequence: u64,
    pub tick: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConvoyDelivery {
    pub pilot: ConvoyPilot,
    pub units: [ConvoyUnit; 2],
    pub berth: ConvoyBerth,
    pub fuel_spent: u16,
}
/// The fatal exposure binds the two original units to their own carrier and pilot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarrierLoss {
    pub pilot: ConvoyPilot,
    pub units: [ConvoyUnit; 2],
    pub sun: crate::celestial::BodyId,
    pub position: [f32; 3],
    pub tick: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Vessel {
    pilot: ConvoyPilot,
    cargo: Option<[ConvoyUnit; 2]>,
    navigation: NavigationState,
    fuel: u16,
    drive: u64,
    frame: Option<MotionFrame>,
    delivered: Option<ConvoyDelivery>,
    cabin_temperature: f64,
    loss: Option<CarrierLoss>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ConvoyTransport {
    registration: ConvoyRegistration,
    vessels: [Vessel; 2],
    route: [crate::navigation::OriginalSystem; 2],
    commands: Vec<Command>,
    encoded_len: usize,
    start_tick: u64,
    tick: u64,
}
impl ConvoyTransport {
    /// Only the physical issue site can supply the registration. Commerce and C08
    /// admission belong to the mission desk. Transport observations alone never pay.
    pub fn source_replay(w: &World) -> Result<Self, &'static str> {
        let origin = w
            .current_dock_context()
            .filter(|d| d.system() == SystemId::AVENOR && d.actor_entity() == 1)
            .ok_or("Senn issues at Avenor main orbital")?;
        if w.is_paused() || !w.pulse.alive() {
            return Err("Active commander required");
        }
        let registration = ConvoyRegistration {
            origin,
            issue_revision: w
                .commander_account
                .as_ref()
                .ok_or("Commander required")?
                .revision(),
        };
        let vessels = Carrier::BOTH.map(|role| {
            // Ordinals are local to this finite issue. The commander's equipment
            // ledger and the other carrier have distinct item and actor namespaces.
            let ordinal = 1 + role.index() as u64;
            let drive = ordinal + 2;
            Vessel {
                pilot: ConvoyPilot {
                    registration,
                    carrier: role,
                },
                cargo: Some([1, 2].map(|ordinal| ConvoyUnit {
                    registration,
                    carrier: role,
                    ordinal,
                })),
                navigation: NavigationState::new(origin.owner().seed(), ordinal, drive),
                drive,
                fuel: FUEL_CAPACITY,
                frame: None,
                delivered: None,
                loss: None,
                cabin_temperature: 0.,
            }
        });
        let chart = w
            .navigation_catalogue
            .as_ref()
            .ok_or("Convoy chart unavailable")?;
        let route = [
            chart
                .system(SystemId::AVENOR)
                .map_err(|_| "Unknown convoy origin")?,
            chart
                .system(SystemId::NAVIDOR)
                .map_err(|_| "Unknown convoy destination")?,
        ];
        Ok(Self {
            route,
            registration,
            vessels,
            commands: vec![],
            encoded_len: replay::HEADER_BYTES,
            start_tick: w.snapshot().tick,
            tick: w.snapshot().tick,
        })
    }
    pub fn on_board(&self, role: Carrier) -> Option<[ConvoyUnit; 2]> {
        self.vessels[role.index()].cargo
    }
    pub fn pilot(&self, role: Carrier) -> ConvoyPilot {
        self.vessels[role.index()].pilot
    }
    pub fn delivery(&self, role: Carrier) -> Option<ConvoyDelivery> {
        self.vessels[role.index()].delivered
    }
    pub fn loss(&self, role: Carrier) -> Option<CarrierLoss> {
        self.vessels[role.index()].loss
    }
    pub fn pose(&self, role: Carrier) -> Option<RigidPose> {
        let f = self.vessels[role.index()].frame?;
        flight_pose(f.position, f.orientation)
    }
    pub fn fuel(&self, role: Carrier) -> u16 {
        self.vessels[role.index()].fuel
    }
    pub fn system(&self, role: Carrier) -> SystemId {
        self.vessels[role.index()].navigation.snapshot(0).system
    }
    pub fn launch(
        &mut self,
        role: Carrier,
        station: &OriginalStationData,
    ) -> Result<(), &'static str> {
        let i = role.index();
        if self.vessels[i].navigation.launches() != 0 {
            return Err("Carrier already launched");
        }
        let stock = station.npc_geometry();
        let s = stock
            .launch_start()
            .map_err(|_| "Original SH025 launch unavailable")?;
        if !stock.initial_flight_is_clear(s) {
            return Err("Launch corridor obstructed");
        }
        let frame = MotionFrame {
            position: s.position,
            orientation: s.orientation,
            speed: s.speed,
        };
        if let Some(peer) = self.vessels[1 - i].frame
            && self.system(Carrier::BOTH[1 - i]) == SystemId::AVENOR
            && !peer_clear(frame, frame, peer, peer, stock.player_radius())
        {
            return Err("First carrier still occupies the launch corridor");
        }
        self.require_journal_room(1)?;
        self.vessels[i]
            .navigation
            .launch()
            .map_err(|_| "Carrier launch refused")?;
        self.vessels[i].frame = Some(frame);
        self.encoded_len += 1;
        self.commands.push(Command::Launch(role));
        Ok(())
    }
    pub fn begin_transit(
        &mut self,
        role: Carrier,
        chart: &OriginalNavigation,
    ) -> Result<(), &'static str> {
        self.require_journal_room(1)?;
        let v = &mut self.vessels[role.index()];
        let position = v
            .frame
            .ok_or("Launch the registered carrier first")?
            .position;
        let station_distance = position
            .iter()
            .map(|x| f64::from(*x).powi(2))
            .sum::<f64>()
            .sqrt();
        v.navigation
            .begin_jump(
                chart,
                SystemId::NAVIDOR,
                station_distance,
                v.fuel,
                STOCK_JUMP_REACH_LY,
                (v.drive, DriveGrade::Basic),
            )
            .map_err(|_| "Carrier drive refused transit")?;
        self.encoded_len += 1;
        self.commands.push(Command::Transit(role));
        Ok(())
    }
    /// Advance both recorded pilots at the same simulation boundary. A refusal
    /// leaves both frames, tank debits and receiver custody as they were.
    pub fn step(
        &mut self,
        station: &OriginalStationData,
        inputs: [FlightInput; 2],
    ) -> Result<(), &'static str> {
        for input in inputs {
            input.validate().map_err(|_| "Invalid pilot input")?;
        }
        let next_tick = self.tick.checked_add(1).ok_or("Clock exhausted")?;
        let stock = station.npc_geometry();
        let mut next = self.vessels;
        let mut segments = [None; 2];
        for role in Carrier::BOTH {
            let i = role.index();
            let v = &mut next[i];
            let Some(before) = v.frame else { continue };
            let input = inputs[i];
            let after = before
                .advance(Motion::Active(input), PlayerHullKind::Peregrine)
                .ok_or("Invalid pilot input")?;
            let start = flight_pose(before.position, before.orientation)
                .ok_or("Invalid initial attitude")?;
            let end =
                flight_pose(after.position, after.orientation).ok_or("Invalid final attitude")?;
            let (_, _, pitch, yaw, roll) = PlayerHullKind::Peregrine.flight_rates();
            let angular = f64::from(
                (input.pitch.abs() * pitch + input.yaw.abs() * yaw + input.roll.abs() * roll)
                    * super::FIXED_DELTA_SECONDS,
            );
            let source = self.system(role);
            let nav = v.navigation.snapshot(v.fuel);
            let site = self
                .route
                .iter()
                .find(|s| s.id == nav.system)
                .copied()
                .ok_or("Carrier outside registered route")?;
            let scene = crate::celestial::scene(
                site,
                nav.visit,
                next_tick,
                stock.station_pose().pose.position,
            );
            if scene.blocks_motion(before.position, after.position, stock.player_radius()) {
                return Err("Celestial body obstructs carrier flight path");
            }
            let entry = stock.crosses_aperture(start, end);
            if entry
                && (source != SystemId::NAVIDOR
                    || !stock.entry_clear(
                        start,
                        end,
                        f64::from(after.speed * DISTANCE_PER_SPEED_UNIT),
                        f64::from(input.roll * roll),
                        angular,
                    ))
            {
                return Err("Original SH028 aperture refused the carrier");
            }
            if !stock.motion_clear(start, end, angular) {
                return Err("Carrier hit the original station");
            }
            segments[i] = Some((source, before, after));
            let debit = v
                .navigation
                .step_at_station(
                    entry.then_some(DockOrigin::PhysicalEntry),
                    next_tick,
                    v.fuel,
                    Some((v.drive, DriveGrade::Basic)),
                )
                .map_err(|_| "Invalid carrier transit")?;
            if let Some(units) = debit {
                v.cabin_temperature = 0.;
                v.fuel = v.fuel.checked_sub(units).ok_or("Fuel exhausted")?;
                v.frame = Some(MotionFrame {
                    position: [0., 0., 16000.],
                    orientation: [0., 1., 0., 0.],
                    speed: after.speed,
                });
            } else if entry {
                let berth = v.navigation.dock().ok_or("Missing receiving berth")?;
                if v.navigation.jump_sequence() != 1
                    || berth.system() != SystemId::NAVIDOR
                    || v.delivered.is_some()
                {
                    return Err("Receiver refuses unmatched cargo");
                }
                let units = v.cargo.take().ok_or("No original depot spares aboard")?;
                if units.iter().enumerate().any(|(index, u)| {
                    u.registration != self.registration
                        || u.carrier != role
                        || usize::from(u.ordinal) != index + 1
                }) {
                    return Err("Navidor refuses substituted depot spares");
                }
                v.delivered = Some(ConvoyDelivery {
                    pilot: v.pilot,
                    units,
                    berth: ConvoyBerth {
                        carrier: role,
                        system: berth.system(),
                        visit: berth.visit(),
                        station: berth.actor_entity(),
                        sequence: berth.sequence(),
                        tick: berth.tick(),
                    },
                    fuel_spent: FUEL_CAPACITY - v.fuel,
                });
                v.frame = None;
            } else {
                let ratio = after.ratio_and_nose(scene.sun).0;
                v.cabin_temperature =
                    super::solar::cabin_after_exposure(v.cabin_temperature, ratio);
                if v.cabin_temperature >= 1. {
                    v.loss = Some(CarrierLoss {
                        pilot: v.pilot,
                        units: v.cargo.take().ok_or("Carrier originals missing")?,
                        sun: scene.sun.id,
                        position: after.position,
                        tick: next_tick,
                    });
                    v.frame = None;
                } else {
                    v.frame = Some(after);
                }
            }
        }
        if let [Some((a, from_a, to_a)), Some((b, from_b, to_b))] = segments
            && a == b
            && !peer_clear(from_a, to_a, from_b, to_b, stock.player_radius())
        {
            return Err("Occupied carrier flight path");
        }
        if let [Some(a), Some(b)] = next.map(|v| v.frame)
            && next[0].navigation.snapshot(0).system == next[1].navigation.snapshot(0).system
            && !peer_clear(a, a, b, b, stock.player_radius())
        {
            return Err("Occupied arrival path");
        }
        self.record_step(inputs)?;
        self.vessels = next;
        self.tick = next_tick;
        Ok(())
    }
}
fn peer_clear(a: MotionFrame, b: MotionFrame, c: MotionFrame, d: MotionFrame, radius: f64) -> bool {
    let relative = |x: [f32; 3], y: [f32; 3]| {
        Vec3::new(
            f64::from(x[0]) - f64::from(y[0]),
            f64::from(x[1]) - f64::from(y[1]),
            f64::from(x[2]) - f64::from(y[2]),
        )
    };
    let start = relative(a.position, c.position);
    let end = relative(b.position, d.position);
    let delta = Vec3::new(end.x - start.x, end.y - start.y, end.z - start.z);
    let q = delta.dot(delta);
    let t = if q > 0. {
        (-start.dot(delta) / q).clamp(0., 1.)
    } else {
        0.
    };
    let gap = Vec3::new(
        start.x + delta.x * t,
        start.y + delta.y * t,
        start.z + delta.z * t,
    );
    gap.dot(gap) > (2. * radius).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_loaded_carriers_use_their_own_drives_and_real_navidor_berths() -> Result<(), String> {
        let world = World::new_commander(19426).map_err(|e| e.to_string())?;
        let station = OriginalStationData::bundled().map_err(|e| e.to_string())?;
        let chart = OriginalNavigation::bundled().map_err(|e| e.to_string())?;
        let cash = world.credits_tenths();
        let mut flight = ConvoyTransport::source_replay(&world)?;
        let original = Carrier::BOTH.map(|r| flight.on_board(r));
        assert_ne!(original[0], original[1]);
        assert_ne!(flight.pilot(Carrier::Lead), flight.pilot(Carrier::Trail));
        flight.launch(Carrier::Lead, &station)?;
        let before = flight.clone();
        assert!(flight.launch(Carrier::Trail, &station).is_err());
        assert_eq!(flight, before);
        let pilot = [FlightInput::default(); 2];
        for _ in 0..100 {
            flight.step(&station, pilot)?;
        }
        flight.launch(Carrier::Trail, &station)?;
        flight.begin_transit(Carrier::Lead, &chart)?;
        for _ in 0..110 {
            flight.step(&station, pilot)?;
        }
        flight.begin_transit(Carrier::Trail, &chart)?;
        let mut partial = false;
        for _ in 0..8200 {
            let inputs = Carrier::BOTH.map(|r| {
                let speed = flight.vessels[r.index()].frame.map_or(0., |f| f.speed);
                // Hold 7 native units, 126 m/s, inside the stock port entry limit.
                FlightInput {
                    throttle: ((7. - speed)
                        / (super::super::ACCELERATION * super::super::FIXED_DELTA_SECONDS))
                        .clamp(-1., 1.),
                    ..Default::default()
                }
            });
            flight.step(&station, inputs)?;
            if flight.delivery(Carrier::Lead).is_some() && flight.delivery(Carrier::Trail).is_none()
            {
                assert_eq!(flight.on_board(Carrier::Trail), original[1]);
                if !partial {
                    let bytes = flight.checkpoint();
                    assert!(
                        ConvoyTransport::from_checkpoint(&world, &bytes, flight.tick - 1).is_err()
                    );
                    let cold = ConvoyTransport::from_checkpoint(&world, &bytes, flight.tick)?;
                    assert_eq!(cold, flight);
                    eprintln!(
                        "First Navidor receipt at tick {}: {:?}. The trail still holds {:?}. Cold replay {} bytes.",
                        flight.tick,
                        flight.delivery(Carrier::Lead),
                        flight.on_board(Carrier::Trail),
                        bytes.len()
                    );
                    flight = cold;
                }
                partial = true;
            }
            if flight.delivery(Carrier::Trail).is_some() {
                break;
            }
        }
        assert!(partial);
        for role in Carrier::BOTH {
            let delivery = flight.delivery(role).ok_or("Carrier failed to dock")?;
            assert_eq!(Some(delivery.units), original[role.index()]);
            assert_eq!(delivery.pilot, flight.pilot(role));
            assert_eq!(delivery.berth.system, SystemId::NAVIDOR);
            assert_eq!(delivery.berth.station, 1);
            assert_eq!(delivery.berth.carrier, role);
            assert_eq!(delivery.fuel_spent, 75);
            eprintln!(
                "Navidor delivered {:?}: station {}, visit {}, berth {}, tick {}, fuel {} -> {}, spares {:?}.",
                role,
                delivery.berth.station,
                delivery.berth.visit,
                delivery.berth.sequence,
                delivery.berth.tick,
                FUEL_CAPACITY,
                flight.fuel(role),
                delivery.units.map(|u| (u.carrier, u.ordinal))
            );
            assert_eq!(flight.fuel(role), 55);
            assert!(flight.on_board(role).is_none());
        }
        assert_ne!(
            flight.delivery(Carrier::Lead).map(|d| d.berth),
            flight.delivery(Carrier::Trail).map(|d| d.berth)
        );
        assert_eq!(world.credits_tenths(), cash);
        Ok(())
    }
}
