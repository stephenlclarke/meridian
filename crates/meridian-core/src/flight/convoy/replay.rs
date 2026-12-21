//! Replay both pilots on the same native ticks. Loading cannot inject a receipt or refuel a ship.
use super::{
    Carrier, ConvoyTransport, FlightInput, OriginalNavigation, OriginalStationData, World,
};
use crate::save::{Reader, Writer};
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Command {
    Launch(Carrier),
    Transit(Carrier),
    Fly([FlightInput; 2], u32),
}

const FLY_BYTES: usize = 1 + 4 + 2 * (4 * 4 + 1);
pub(super) const HEADER_BYTES: usize = 8 + 7 * 8;
impl ConvoyTransport {
    pub(super) fn require_journal_room(&self, extra: usize) -> Result<(), &'static str> {
        if self
            .encoded_len
            .checked_add(extra)
            .is_none_or(|n| n > crate::save::MAX_SAVE_BYTES)
        {
            return Err("Convoy journal exceeds save budget");
        }
        Ok(())
    }
    pub(super) fn record_step(&mut self, controls: [FlightInput; 2]) -> Result<(), &'static str> {
        if let Some(Command::Fly(previous, n)) = self.commands.last_mut()
            && *previous == controls
            && *n < u32::MAX
        {
            *n += 1;
        } else {
            self.require_journal_room(FLY_BYTES)?;
            self.encoded_len += FLY_BYTES;
            self.commands.push(Command::Fly(controls, 1));
        }
        Ok(())
    }
    /// A transport journal is independent of the paid-service settlement and the commander file.
    pub fn checkpoint(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes.extend(*b"MW06RUN1");
        let dock = self.registration.origin;
        for n in [
            dock.owner().seed(),
            dock.ship().ordinal(),
            dock.visit(),
            dock.sequence(),
            self.registration.issue_revision,
            self.start_tick,
            self.tick,
        ] {
            w.u64(n);
        }
        for command in &self.commands {
            match command {
                Command::Launch(r) => w.u8(r.index() as u8),
                Command::Transit(r) => w.u8(2 + r.index() as u8),
                Command::Fly(controls, n) => {
                    w.u8(4);
                    w.u32(*n);
                    for control in controls {
                        for axis in [control.pitch, control.yaw, control.roll, control.throttle] {
                            w.f32(axis);
                        }
                        w.bool(control.brake);
                    }
                }
            }
        }
        debug_assert_eq!(w.bytes.len(), self.encoded_len);
        w.bytes
    }
    /// Verify the launch registration and replay within the caller's actual physical clock.
    pub fn from_checkpoint(
        world_at_issue: &World,
        bytes: &[u8],
        through_tick: u64,
    ) -> Result<Self, &'static str> {
        Self::replay_observed(world_at_issue, bytes, through_tick, |_| Ok(()))
    }
    pub(super) fn replay_observed(
        world_at_issue: &World,
        bytes: &[u8],
        through_tick: u64,
        mut after_tick: impl FnMut(&Self) -> Result<(), &'static str>,
    ) -> Result<Self, &'static str> {
        if bytes.len() > crate::save::MAX_SAVE_BYTES {
            return Err("Transport journal exceeds save budget");
        }
        let mut r = Reader::new(bytes);
        let invalid = |_| "Invalid convoy journal";
        if r.fixed::<8>().map_err(invalid)? != *b"MW06RUN1" {
            return Err("Unsupported convoy journal");
        }
        let mut restored = Self::source_replay(world_at_issue)?;
        let dock = restored.registration.origin;
        for n in [
            dock.owner().seed(),
            dock.ship().ordinal(),
            dock.visit(),
            dock.sequence(),
            restored.registration.issue_revision,
            restored.start_tick,
        ] {
            if n != r.u64().map_err(invalid)? {
                return Err("Convoy journal belongs to another registration");
            }
        }
        let end = r.u64().map_err(invalid)?;
        if end > through_tick || end < restored.start_tick {
            return Err("Convoy journal exceeds physical clock");
        }
        let station = OriginalStationData::bundled().map_err(|_| "Missing original port")?;
        let chart =
            OriginalNavigation::bundled().map_err(|_| "Missing original navigation chart")?;
        while !r.finished() {
            match r.u8().map_err(invalid)? {
                tag @ 0..=1 => restored.launch(Carrier::BOTH[usize::from(tag)], &station)?,
                tag @ 2..=3 => {
                    restored.begin_transit(Carrier::BOTH[usize::from(tag - 2)], &chart)?
                }
                4 => {
                    let n = r.u32().map_err(invalid)?;
                    if n == 0
                        || restored
                            .tick
                            .checked_add(u64::from(n))
                            .is_none_or(|v| v > end)
                    {
                        return Err("Invalid convoy tick count");
                    }
                    let inputs = r
                        .array(|r| {
                            Ok(FlightInput {
                                pitch: r.f32()?,
                                yaw: r.f32()?,
                                roll: r.f32()?,
                                throttle: r.f32()?,
                                brake: r.bool()?,
                            })
                        })
                        .map_err(invalid)?;
                    for _ in 0..n {
                        restored.step(&station, inputs)?;
                        after_tick(&restored)?;
                    }
                }
                _ => return Err("Unknown convoy journal command"),
            }
        }
        if restored.tick != end || restored.checkpoint() != bytes {
            return Err("Incomplete or noncanonical convoy journal");
        }
        Ok(restored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_pilot_inputs_cannot_publish_an_unloadable_checkpoint() -> Result<(), String> {
        let w = World::new_commander(19428).map_err(|e| e.to_string())?;
        let station = OriginalStationData::bundled().map_err(|e| e.to_string())?;
        let mut transport = ConvoyTransport::source_replay(&w)?;
        transport.launch(Carrier::Lead, &station)?;
        for i in 0..2000 {
            let controls = [
                FlightInput {
                    roll: if i % 2 == 0 { 0.1 } else { -0.1 },
                    ..Default::default()
                },
                FlightInput::default(),
            ];
            let before = transport.tick;
            let last = if transport.encoded_len + FLY_BYTES > crate::save::MAX_SAVE_BYTES {
                Some(transport.checkpoint())
            } else {
                None
            };
            if let Err(reason) = transport.step(&station, controls) {
                assert_eq!(reason, "Convoy journal exceeds save budget");
                assert_eq!(before, transport.tick);
                let bytes = transport.checkpoint();
                assert_eq!(Some(&bytes), last.as_ref());
                assert_eq!(bytes.len(), transport.encoded_len);
                assert!(bytes.len() <= crate::save::MAX_SAVE_BYTES);
                assert_eq!(
                    ConvoyTransport::from_checkpoint(&w, &bytes, before)?,
                    transport
                );
                return Ok(());
            }
        }
        Err("Expected the bounded journal to refuse an additional changing input".into())
    }
}
