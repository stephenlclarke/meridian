//! Reconstruct formation changes from native pilot inputs and both carrier flights.
use super::{ConvoyEscort, ConvoyTransport, FlightInput, SystemId, World};
use crate::save::{Reader, Writer};

const MAGIC: &[u8; 8] = b"MW06PIL1";
const RUN_BYTES: usize = 1 + 4 + 4 * 4 + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscortCourse {
    Launch,
    JumpToNavidor,
}

#[derive(Default)]
pub struct ConvoyPilotLog {
    commands: Vec<PilotCommand>,
    payload_bytes: usize,
}

#[derive(Clone, Copy)]
enum PilotCommand {
    Course(EscortCourse),
    Fly(FlightInput, u32),
}

impl ConvoyPilotLog {
    fn require_space(&self, bytes: usize) -> Result<(), &'static str> {
        if MAGIC.len() + self.payload_bytes + bytes > crate::save::MAX_SAVE_BYTES {
            Err("Escort pilot journal exceeds save budget")
        } else {
            Ok(())
        }
    }
    /// Commit each course command independently of the next flight tick.
    pub fn set_course(
        &mut self,
        world: &mut World,
        course: EscortCourse,
    ) -> Result<(), &'static str> {
        self.require_space(1)?;
        let tick = world.snapshot().tick;
        match course {
            EscortCourse::Launch => world
                .request_launch(tick)
                .map_err(|_| "Escort could not launch")?,
            EscortCourse::JumpToNavidor => world
                .request_jump(SystemId::NAVIDOR, tick)
                .map_err(|_| "Escort drive refused Navidor")?,
        }
        self.commands.push(PilotCommand::Course(course));
        self.payload_bytes += 1;
        Ok(())
    }
    pub fn fly(&mut self, world: &mut World, controls: FlightInput) -> Result<(), &'static str> {
        if let Some(PilotCommand::Fly(last, n)) = self.commands.last_mut()
            && *last == controls
            && *n < u32::MAX
        {
            world
                .step(controls)
                .map_err(|_| "Escort movement refused")?;
            *n += 1;
        } else {
            self.require_space(RUN_BYTES)?;
            world
                .step(controls)
                .map_err(|_| "Escort movement refused")?;
            self.commands.push(PilotCommand::Fly(controls, 1));
            self.payload_bytes += RUN_BYTES;
        }
        Ok(())
    }
    pub fn checkpoint(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes.extend(MAGIC);
        for command in &self.commands {
            match command {
                PilotCommand::Course(EscortCourse::Launch) => w.u8(1),
                PilotCommand::Course(EscortCourse::JumpToNavidor) => w.u8(2),
                PilotCommand::Fly(input, n) => {
                    w.u8(0);
                    w.u32(*n);
                    for x in [input.pitch, input.yaw, input.roll, input.throttle] {
                        w.f32(x);
                    }
                    w.bool(input.brake);
                }
            }
        }
        w.bytes
    }
    /// Rebuild the observer from its earned opening and native command evidence.
    /// Compare the complete restored commander with the actual continuing profile.
    pub fn restore(
        opening: &[u8],
        current: &World,
        pilot: &[u8],
        carriers: &[u8],
    ) -> Result<(Self, ConvoyTransport, ConvoyEscort), &'static str> {
        if pilot.len() > crate::save::MAX_SAVE_BYTES {
            return Err("Escort pilot journal exceeds save budget");
        }
        let read = |_| "Invalid escort pilot journal";
        let issue = World::from_save_bytes(opening).map_err(|_| "Invalid convoy opening save")?;
        let mut world =
            World::from_save_bytes(opening).map_err(|_| "Invalid convoy opening save")?;
        let mut escort = ConvoyEscort::new(&ConvoyTransport::source_replay(&issue)?);
        let mut log = Self::default();
        let mut r = Reader::new(pilot);
        if &r.fixed::<8>().map_err(read)? != MAGIC {
            return Err("Unsupported escort pilot journal");
        }
        let mut remaining = 0;
        let mut controls = FlightInput::default();
        let transport =
            ConvoyTransport::replay_observed(&issue, carriers, current.snapshot().tick, |t| {
                while remaining == 0 {
                    match r.u8().map_err(read)? {
                        1 => log.set_course(&mut world, EscortCourse::Launch)?,
                        2 => log.set_course(&mut world, EscortCourse::JumpToNavidor)?,
                        0 => {
                            remaining = r.u32().map_err(read)?;
                            if remaining == 0 {
                                return Err("Empty escort flight run");
                            }
                            controls = FlightInput {
                                pitch: r.f32().map_err(read)?,
                                yaw: r.f32().map_err(read)?,
                                roll: r.f32().map_err(read)?,
                                throttle: r.f32().map_err(read)?,
                                brake: r.bool().map_err(read)?,
                            };
                        }
                        _ => return Err("Unknown escort flight command"),
                    }
                }
                log.fly(&mut world, controls)?;
                escort.observe(&world, t)?;
                remaining -= 1;
                Ok(())
            })?;
        while !r.finished() {
            match r.u8().map_err(read)? {
                1 => log.set_course(&mut world, EscortCourse::Launch)?,
                2 => log.set_course(&mut world, EscortCourse::JumpToNavidor)?,
                _ => return Err("Pilot journal exceeds carrier clock"),
            }
        }
        if remaining != 0 || log.checkpoint() != pilot || transport.tick != current.snapshot().tick
        {
            return Err("Incomplete or noncanonical escort flight");
        }
        // Continue invalidates the previous UI review authority. Give both
        // comparison copies the same fresh epoch and sequence before encoding.
        let freight_floor = |w: &World| {
            w.freight_session
                .as_ref()
                .map(|s| s.continue_floor())
                .ok_or("Escort commander has no freight session")
        };
        let replay_floor = freight_floor(&world)?;
        let live_floor = freight_floor(current)?;
        let floor = (
            replay_floor.0.max(live_floor.0),
            replay_floor.1.max(live_floor.1),
        );
        let canonical = |w: &World| {
            let bytes = w
                .save_bytes()
                .map_err(|_| "Invalid escort commander state")?;
            let mut copy =
                World::decode_saved_world(&bytes).map_err(|_| "Invalid escort commander state")?;
            copy.freight_session
                .as_mut()
                .ok_or("Escort commander has no freight session")?
                .invalidate_after_continue(floor)
                .map_err(|_| "Escort review authority exhausted")?;
            copy.save_bytes()
                .map_err(|_| "Invalid escort commander state")
        };
        if canonical(&world)? != canonical(current)? {
            return Err("Escort journey does not match current commander");
        }
        Ok((log, transport, escort))
    }
}
