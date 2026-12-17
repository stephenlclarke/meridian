//! Only contiguous fixed steps can contribute time. A saved endpoint cannot advance a lesson.
use super::geometry::{NEGATIVE_GATE, POSITIVE_GATE, Reading, swept_clear};
use crate::docking::{RigidPose, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::flight) struct Sample {
    pub(super) reading: Reading,
    pub(super) manual: bool,
    pub(super) clear: bool,
    pub(super) centre_visible: bool,
}

impl Sample {
    pub(super) fn qualifies(self, phase: usize, radius: f64) -> bool {
        self.manual
            && self.clear
            && match phase {
                0 => self.centre_visible && self.reading.acquisition(),
                1 => self.reading.gate(POSITIVE_GATE),
                2 => self.reading.gate(NEGATIVE_GATE),
                3 => self.reading.withdrawal(radius),
                _ => false,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Interval {
    pub first: Sample,
    pub last: Sample,
}

impl Interval {
    pub(super) fn ticks(self) -> Option<u64> {
        self.last.reading.tick.checked_sub(self.first.reading.tick)
    }
    fn travel_bound(self) -> f64 {
        self.first
            .reading
            .velocity
            .length()
            .max(self.last.reading.velocity.length())
            / 60.0
    }

    pub(super) fn continuous(self, centre: RigidPose) -> bool {
        let a = self.first.reading.position;
        let b = self.last.reading.position;
        // World publishes each attained coordinate as f32. Allow only its final rounding
        // and the f32 products in the fixed step when comparing the measured displacement.
        let end = centre.system_point(b);
        let half_ulp = |n: f64| {
            let magnitude = n.abs() as f32;
            f64::from(magnitude.next_up() - magnitude) * 0.5
        };
        let rounding = Vec3::new(half_ulp(end.x), half_ulp(end.y), half_ulp(end.z)).length();
        let travel = self.travel_bound();
        self.ticks() == Some(1)
            && travel.is_finite()
            && rounding.is_finite()
            && b.subtract(a).length()
                <= travel * (1.0 + 4.0 * f64::from(f32::EPSILON)) + rounding + 1e-6
    }

    pub(super) fn crossed(self) -> bool {
        self.first.reading.position.x > 0.0 && self.last.reading.position.x <= 0.0
    }
    pub(super) fn entered(self, phase: usize) -> bool {
        let gate = if phase == 1 {
            POSITIVE_GATE
        } else {
            NEGATIVE_GATE
        };
        !self.first.reading.within_gate(gate) && self.last.reading.within_gate(gate)
    }
}

pub(super) const HOLD_TICKS: [u64; 4] = [120, 30, 30, 180];

#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Progress {
    pub windows: Vec<Interval>,
    pub gate_entries: [Option<Interval>; 2],
    pub crossing: Option<Interval>,
    pub pending: Option<Interval>,
    pub previous: Option<Sample>,
}

impl Progress {
    pub(super) fn reset_window(&mut self) {
        self.pending = None;
        self.previous = None;
    }

    /// Return the precise tick pair for an unsafe approach, leaving ordinary flight intact.
    pub(super) fn observe(
        &mut self,
        before: Option<Sample>,
        after: Sample,
        radius: f64,
        centre: RigidPose,
    ) -> Option<Interval> {
        let phase = self.windows.len();
        let &required = HOLD_TICKS.get(phase)?;
        let previous = self.previous.replace(after);
        let Some(before) = before.filter(|s| previous.is_some_and(|p| p.reading == s.reading))
        else {
            self.pending = None;
            if (1..=2).contains(&phase) {
                self.gate_entries[phase - 1] = None;
            }
            return None;
        };
        let step = Interval {
            first: before,
            last: after,
        };
        if !step.continuous(centre) {
            self.pending = None;
            if (1..=2).contains(&phase) {
                self.gate_entries[phase - 1] = None;
            }
            return None;
        }
        if !swept_clear(
            before.reading.position,
            after.reading.position,
            radius,
            step.travel_bound(),
        ) {
            self.reset_window();
            return Some(step);
        }
        if !(before.manual && after.manual && before.clear && after.clear) {
            self.pending = None;
            return None;
        }
        if phase == 2 && self.crossing.is_none() && step.crossed() {
            self.crossing = Some(step);
        }
        if (phase == 1 || (phase == 2 && self.crossing.is_some())) && step.entered(phase) {
            self.gate_entries[phase - 1] = Some(step);
        }
        if ((1..=2).contains(&phase) && self.gate_entries[phase - 1].is_none())
            || !before.qualifies(phase, radius)
            || !after.qualifies(phase, radius)
        {
            self.pending = None;
            return None;
        }
        let window = Interval {
            first: self.pending.map_or(before, |w| w.first),
            last: after,
        };
        if window.ticks() == Some(required) {
            self.windows.push(window);
            self.pending = None;
            if self.windows.len() == 4 {
                self.previous = None;
            }
        } else {
            self.pending = Some(window);
        }
        None
    }
}
