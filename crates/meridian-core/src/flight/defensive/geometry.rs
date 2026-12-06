//! T03 measurements in the original practice frame, relative to its centre beacon.
use crate::docking::Vec3;
use crate::flight::practice::{OFFSETS, PRACTICE_HALF_SIDE, VOLUME_OFFSET, VOLUME_RADIUS};
use crate::traffic::segment_distance;

pub(super) const POSITIVE_GATE: Vec3 = Vec3::new(180.0, 0.0, -450.0);
pub(super) const NEGATIVE_GATE: Vec3 = Vec3::new(-180.0, 0.0, -450.0);
const GATE_RADIUS: f64 = 40.0;
const CLEARANCE: f64 = 32.0;

fn beacon_margin(radius: f64) -> f64 {
    radius + (3.0 * PRACTICE_HALF_SIDE.powi(2)).sqrt() + CLEARANCE
}

pub(super) fn swept_clear(start: Vec3, end: Vec3, radius: f64, travel_bound: f64) -> bool {
    OFFSETS.iter().all(|offset| {
        segment_distance(start, end, offset.subtract(VOLUME_OFFSET))
            > beacon_margin(radius) + travel_bound
    })
}

pub(super) fn fits(radius: f64) -> bool {
    let gates = [POSITIVE_GATE, NEGATIVE_GATE];
    let route = [
        Vec3::new(0.0, 0.0, -450.0),
        POSITIVE_GATE,
        NEGATIVE_GATE,
        Vec3::new(-180.0, 0.0, -1450.0),
    ];
    radius.is_finite()
        && radius > 0.0
        && gates.iter().all(|&gate| {
            gate.length() + GATE_RADIUS + radius + CLEARANCE <= VOLUME_RADIUS
                && swept_clear(gate, gate, radius, GATE_RADIUS)
        })
        && route
            .windows(2)
            .all(|pair| swept_clear(pair[0], pair[1], radius, 0.0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Reading {
    pub tick: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub forward: Vec3,
}

impl Reading {
    pub(super) fn acquisition(self) -> bool {
        let p = self.position;
        let distance = p.length();
        p.x.abs() <= 50.0
            && p.y.abs() <= 50.0
            && (-500.0..=-350.0).contains(&p.z)
            && (350.0..=500.0).contains(&distance)
            && self.velocity.length() <= 5.0
            && self.forward.dot(p.scale(-1.0 / distance)) >= 5_f64.to_radians().cos()
    }

    pub(super) fn within_gate(self, gate: Vec3) -> bool {
        self.position.subtract(gate).length() <= GATE_RADIUS
    }

    pub(super) fn gate(self, gate: Vec3) -> bool {
        let speed = self.velocity.length();
        self.within_gate(gate)
            && (5.0..=30.0).contains(&speed)
            && self.velocity.x * gate.x.signum() >= 3.0
            && self.forward.dot(self.velocity.scale(1.0 / speed)) >= 30_f64.to_radians().cos()
    }

    pub(super) fn withdrawal(self, radius: f64) -> bool {
        let p = self.position;
        let distance = p.length();
        let outward = p.scale(1.0 / distance);
        p.x.abs() <= 250.0
            && p.y.abs() <= 150.0
            && (-1450.0..=-1100.0).contains(&p.z)
            && (5.0..=30.0).contains(&self.velocity.length())
            && distance > VOLUME_RADIUS + radius + 128.0
            && self.forward.dot(outward.scale(-1.0)) <= 150_f64.to_radians().cos()
            && self.velocity.dot(outward) >= 5.0
    }
}
