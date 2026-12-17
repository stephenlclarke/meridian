//! The arm belongs to the current commander session. A completed trial retains
//! four observed reference edges and one actual output in each intervening
//! cycle, separately for each of the three physical receiver faces.
use super::{
    World,
    bench::Control,
    exposure::Endpoint,
    measurements::{Measurement, Trace},
    sight::REFERENCE_PERIOD,
};
use crate::{
    FlightInput,
    save::{Reader, SaveError, Writer},
};
const INVALID: SaveError = SaveError::InvalidState("C01 charter repeater trial");

#[derive(Debug)]
struct Channel {
    sight: Measurement,
    output: [u64; 3],
}

#[derive(Debug)]
pub(in crate::flight) struct Proof {
    arm: Control,
    channels: Vec<Channel>,
}

impl Proof {
    pub(super) fn closing(&self) -> crate::flight::solar::Anchor {
        self.channels[2].sight.closing
    }
    pub(super) fn matches_archive(&self, idx: usize, degrees: u64) -> bool {
        if degrees >= 360 {
            return false;
        }
        let ch = &self.channels[idx];
        let start = ch.sight.opening().clock;
        ch.output.iter().enumerate().all(|(n, t)| {
            t.checked_sub(start + REFERENCE_PERIOD * n as u64)
                .filter(|dt| *dt < REFERENCE_PERIOD)
                .is_some_and(|dt| {
                    let d = (dt * 360).abs_diff(degrees * REFERENCE_PERIOD);
                    d.min(360 * REFERENCE_PERIOD - d) <= 2 * REFERENCE_PERIOD
                })
        })
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        self.arm.encode(w);
        for ch in &self.channels {
            ch.sight.encode(w);
            for clock in ch.output {
                w.u64(clock);
            }
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let arm = Control::decode(r)?;
        let mut channels = Vec::with_capacity(3);
        for _ in 0..3 {
            channels.push(Channel {
                sight: Measurement::decode(r)?,
                output: [r.u64()?, r.u64()?, r.u64()?],
            });
        }
        Ok(Self { arm, channels })
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let (tick, clock) = world
            .charter_inquiry
            .measurements
            .last_time()
            .ok_or(INVALID)?;
        if self.channels.len() != 3
            || self.arm.ordinal != 0
            || self.arm.increase
            || !self.arm.reads(world)
            || self.arm.observer.tick < tick
            || self.arm.observer.clock < clock
            || !world
                .charter_inquiry
                .bench
                .controls_latched(world, self.arm.observer.clock)
        {
            return Err(INVALID);
        }
        let birth = world
            .charter_inquiry
            .deployment
            .as_ref()
            .ok_or(INVALID)?
            .birth_clock();
        let mut last = self.arm.observer;
        for (i, ch) in self.channels.iter().enumerate() {
            let start = ch.sight.opening();
            if start.visit != last.visit
                || start.clock < last.clock
                || start.tick < last.tick
                || !(start.clock.checked_sub(birth).ok_or(INVALID)?)
                    .is_multiple_of(REFERENCE_PERIOD)
            {
                return Err(INVALID);
            }
            ch.sight.validate(world, i as u8)?;
            for (n, t) in ch.output.into_iter().enumerate() {
                let begin = start.clock + REFERENCE_PERIOD * n as u64;
                let off = t.checked_sub(begin).ok_or(INVALID)?;
                if off >= REFERENCE_PERIOD || !matches_offset(i, off) {
                    return Err(INVALID);
                }
                let head = world
                    .charter_inquiry
                    .bench
                    .repeaters(birth, t)
                    .ok_or(INVALID)?[i];
                if head.output_cycle == 0 || head.output_phase_ticks != 0 {
                    return Err(INVALID);
                }
            }
            last = ch.sight.closing;
        }
        Ok(())
    }
}

fn matches_offset(i: usize, offset: u64) -> bool {
    // Archive offsets 0, 45 and 90 degrees and the original 2-degree tolerance.
    let difference = (offset * 360).abs_diff([0, 45, 90][i] * REFERENCE_PERIOD);
    difference.min(360 * REFERENCE_PERIOD - difference) <= 2 * REFERENCE_PERIOD
}

#[derive(Debug)]
struct Run {
    trace: Trace,
    first: u64,
    next: u64,
    refs: u8,
    outputs: [Option<u64>; 3],
}
#[derive(Debug)]
pub(in crate::flight) struct Trial {
    proof: Proof,
    run: Option<Run>,
}

impl World {
    pub fn charter_trial_certified(&self) -> bool {
        self.charter_inquiry.proof.is_some()
    }
    pub fn charter_trial_progress(&self) -> Option<usize> {
        self.charter_inquiry
            .trial
            .as_ref()
            .map(|t| t.proof.channels.len())
    }
    pub fn charter_trial_message(&self) -> Option<&'static str> {
        self.charter_inquiry.trial_message
    }
    pub fn arm_charter_trial(&mut self) -> Result<(), &'static str> {
        if self.charter_trial_certified() {
            return Err("The three repeater channels are already certified.");
        }
        if self.charter_measured_receivers() != 3 {
            return Err("Measure all three receivers before arming a trial.");
        }
        if !self
            .charter_inquiry
            .bench
            .controls_latched(self, self.combat.physical_tick())
        {
            return Err("Wait for the pending control to latch on a reference pulse.");
        }
        let endpoint = self
            .charter_exposure_endpoint()
            .ok_or("Sight receiver 1 to arm the trial.")?;
        let (observer, peers, ordinal) = endpoint.control_parts();
        let arm = Control {
            observer,
            peers,
            ordinal,
            increase: false,
        };
        if ordinal != 0 || !arm.reads(self) {
            return Err("Sight receiver 1 to arm the trial.");
        }
        self.charter_inquiry.trial_message = None;
        self.charter_inquiry.trial = Some(Trial {
            proof: Proof {
                arm,
                channels: Vec::new(),
            },
            run: None,
        });
        Ok(())
    }
    pub(super) fn stop_charter_trial(&mut self, reason: &'static str) {
        if self.charter_inquiry.trial.take().is_some() {
            self.charter_inquiry.trial_message = Some(reason);
        }
    }
    pub(super) fn observe_charter_trial(&mut self, a: &Endpoint, b: &Endpoint, input: FlightInput) {
        let Some(mut trial) = self.charter_inquiry.trial.take() else {
            return;
        };
        let channel = trial.proof.channels.len();
        let open = a.anchor;
        if open.visit != trial.proof.arm.observer.visit
            || trial.run.as_ref().is_some_and(|run| {
                run.next != open.clock || usize::from(a.reading.ordinal) != channel
            })
        {
            self.charter_inquiry.trial_message =
                Some("Trial interrupted. Sight receiver 1 and arm a fresh trial.");
            return;
        }
        if usize::from(a.reading.ordinal) == channel
            && (trial.run.is_some() || a.pulse.just_emitted())
        {
            let r = trial.run.get_or_insert_with(|| Run {
                trace: Trace::new(open),
                first: open.clock,
                next: open.clock,
                refs: 1,
                outputs: [None; 3],
            });
            let n = ((open.clock - r.first) / REFERENCE_PERIOD) as usize;
            let Some(birth) = self
                .charter_inquiry
                .deployment
                .as_ref()
                .map(|d| d.birth_clock())
            else {
                return;
            };
            let Some(heads) = self.charter_inquiry.bench.repeaters(birth, open.clock) else {
                return;
            };
            let head = heads[channel];
            if head.output_cycle > 0
                && head.output_phase_ticks == 0
                && r.outputs[n].replace(open.clock).is_some()
            {
                self.charter_inquiry.trial_message =
                    Some("Two repeater outputs in one reference cycle. Trial failed.");
                return;
            }
            if !r
                .trace
                .clear_for_step(self, open, &a.peers, a.reading.surface_metres)
            {
                self.charter_inquiry.trial_message =
                    Some("Traffic interrupted the trial sight corridor. Arm a fresh trial.");
                return;
            }
            r.trace.push(input, a.peers.clone());
            r.next = b.anchor.clock;
            if b.pulse.just_emitted() && b.pulse.cycle == a.pulse.cycle + 1 {
                if r.outputs[n]
                    .is_none_or(|t| !matches_offset(channel, (t - r.first) % REFERENCE_PERIOD))
                {
                    self.charter_inquiry.trial_message = Some(
                        "Measured output differs from the archive offset. Adjust the repeater and arm again.",
                    );
                    return;
                }
                r.refs += 1;
            }
            if r.refs == 4 {
                let Some(run) = trial.run.take() else { return };
                let [Some(t0), Some(t1), Some(t2)] = run.outputs else {
                    return;
                };
                let sight = Measurement::from_cycle_trace(run.trace, b.anchor, run.first);
                trial.proof.channels.push(Channel {
                    sight,
                    output: [t0, t1, t2],
                });
                if trial.proof.channels.len() == 3 {
                    self.charter_inquiry.proof = Some(trial.proof);
                    if self.save_bytes().is_err() {
                        self.charter_inquiry.proof = None;
                        self.charter_inquiry.trial_message =
                            Some("Unable to retain the complete trial in this commander save.");
                    }
                    return;
                }
            }
        }
        self.charter_inquiry.trial = Some(trial);
    }
}
