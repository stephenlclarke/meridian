//! Manual output repeaters use the original four-second reference law. A
//! command latches at the next reference edge, after the previous setting's
//! output event at that same instant. Between edges the output runs freely.
use super::{World, sight::REFERENCE_PERIOD};
use crate::{
    flight::solar::Anchor,
    save::{Reader, SaveError, Writer},
    traffic::MissileScene,
};

const INVALID: SaveError = SaveError::InvalidState("C01 manual repeater control");

#[derive(Debug)]
pub(super) struct Control {
    pub(super) observer: Anchor,
    pub(super) peers: MissileScene,
    pub(super) ordinal: u8,
    pub(super) increase: bool,
}

impl Control {
    pub(super) fn encode(&self, w: &mut Writer) {
        self.observer.encode(w);
        self.peers.encode(w);
        w.u8(self.ordinal);
        w.u8(u8::from(self.increase));
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            observer: Anchor::decode(r)?,
            peers: MissileScene::decode(r)?,
            ordinal: r.u8()?,
            increase: match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(INVALID),
            },
        })
    }
    pub(super) fn reads(&self, world: &World) -> bool {
        let a = self.observer;
        let Some(pose) = a.observer() else {
            return false;
        };
        let Some(hit) = world
            .charter_apparatus_at(a.system, a.tick)
            .and_then(|f| f.receiver_along(pose))
        else {
            return false;
        };
        let Some(data) = world.station_at_visit(a.visit) else {
            return false;
        };
        let s = &self.peers;
        let valid_peers = s.system == a.system
            && s.world_tick == a.tick
            && matches!(s.stage,crate::traffic::SceneStage::Command(e) if e <= world.combat.emissions)
            && if matches!(
                s.system,
                crate::navigation::SystemId::AVENOR | crate::navigation::SystemId::RENAS
            ) {
                world
                    .traffic
                    .validate_missile_scene(s, world.state.tick, data)
                    .is_ok()
            } else {
                s.local_tick == 0 && s.bodies.is_empty()
            };
        let origin = pose.position;
        let dir = pose.orientation.z;
        let end = crate::docking::Vec3::new(
            origin.x + dir.x * hit.surface_metres,
            origin.y + dir.y * hit.surface_metres,
            origin.z + dir.z * hit.surface_metres,
        );
        valid_peers
            && self.ordinal == hit.ordinal
            && a.validate(world).is_ok()
            && world.charter_history_clear(a, s, 0, origin, end)
    }
}

#[derive(Default, Debug)]
pub(in crate::flight) struct Bench(Vec<Control>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CharterRepeater {
    pub requested_detent: u8,
    pub applied_detent: u8,
    pub output_phase_ticks: u8,
    pub output_cycle: u64,
}
impl CharterRepeater {
    fn advance(&mut self, ticks: u64) {
        let whole = ticks / REFERENCE_PERIOD;
        let remainder = ticks % REFERENCE_PERIOD + u64::from(self.output_phase_ticks);
        self.output_cycle += whole + remainder / REFERENCE_PERIOD;
        self.output_phase_ticks = (remainder % REFERENCE_PERIOD) as u8;
    }
    fn latch(&mut self) {
        self.applied_detent = self.requested_detent;
        self.output_phase_ticks =
            ((REFERENCE_PERIOD - u64::from(self.applied_detent) * 30) % REFERENCE_PERIOD) as u8;
    }
}

impl Bench {
    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u16(self.0.len() as u16);
        for c in &self.0 {
            c.encode(w);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = r.u16()?;
        if count == 0 || count > 16384 {
            return Err(INVALID);
        }
        let mut bench = Self::default();
        for _ in 0..count {
            bench.0.push(Control::decode(r)?);
        }
        Ok(bench)
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let mut prior = world
            .charter_inquiry
            .measurements
            .last_time()
            .ok_or(INVALID)?;
        for c in &self.0 {
            let next = (c.observer.tick, c.observer.clock);
            if next.0 < prior.0 || next.1 < prior.1 || !c.reads(world) {
                return Err(INVALID);
            }
            prior = next;
        }
        Ok(())
    }
    pub(super) fn controls_latched(&self, world: &World, clock: u64) -> bool {
        let Some(d) = world.charter_inquiry.deployment.as_ref() else {
            return false;
        };
        let birth = d.birth_clock();
        self.0.last().is_none_or(|c| {
            c.observer.clock >= birth
                && clock >= c.observer.clock
                && (clock - birth) / REFERENCE_PERIOD
                    > (c.observer.clock - birth) / REFERENCE_PERIOD
        })
    }
    pub(super) fn repeaters(&self, birth: u64, clock: u64) -> Option<[CharterRepeater; 3]> {
        let mut heads = [CharterRepeater::default(); 3];
        for (ordinal, head) in heads.iter_mut().enumerate() {
            let mut cursor = birth;
            let mut latch = None;
            for control in self
                .0
                .iter()
                .filter(|c| usize::from(c.ordinal) == ordinal && c.observer.clock <= clock)
            {
                if let Some(edge) = latch
                    && edge <= control.observer.clock
                {
                    head.advance(edge - cursor);
                    head.latch();
                    cursor = edge;
                }
                head.advance(control.observer.clock.checked_sub(cursor)?);
                cursor = control.observer.clock;
                head.requested_detent =
                    (head.requested_detent + if control.increase { 1 } else { 7 }) % 8;
                latch = cursor.checked_add(
                    REFERENCE_PERIOD - (cursor.checked_sub(birth)? % REFERENCE_PERIOD),
                );
            }
            if let Some(edge) = latch
                && edge <= clock
            {
                head.advance(edge - cursor);
                head.latch();
                cursor = edge;
            }
            head.advance(clock.checked_sub(cursor)?);
        }
        Some(heads)
    }
}

impl World {
    pub fn charter_repeaters(&self) -> Option<[CharterRepeater; 3]> {
        self.charter_inquiry.bench.repeaters(
            self.charter_inquiry.deployment.as_ref()?.birth_clock(),
            self.combat.physical_tick(),
        )
    }

    /// The commander adjusts the receiver currently under the physical sight.
    /// The save writer must acknowledge the control before a future reference
    /// edge can latch it. Loading a profile cannot issue an additional command.
    pub fn turn_charter_repeater<T>(
        &mut self,
        increase: bool,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.charter_trial_certified() {
            return Err("The three repeater channels are already certified.".into());
        }
        if self.charter_measured_receivers() != 3 {
            return Err("Record all three receiver observations first.".into());
        }
        let endpoint = self
            .charter_exposure_endpoint()
            .ok_or("Aim at a clear receiver in front view.")?;
        let (observer, peers, ordinal) = endpoint.control_parts();
        let c = Control {
            observer,
            peers,
            ordinal,
            increase,
        };
        if !c.reads(self) {
            return Err("The sight corridor is unavailable for this control.".into());
        }
        self.charter_inquiry.bench.0.push(c);
        let publication = self
            .save_bytes()
            .map_err(|e| e.to_string())
            .and_then(|b| publish(&b));
        if publication.is_err() {
            self.charter_inquiry.bench.0.pop();
        } else {
            self.stop_charter_trial("Trial interrupted by a repeater adjustment.");
        }
        publication
    }
}
