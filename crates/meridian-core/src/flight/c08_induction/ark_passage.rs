//! The first opening belongs to the registered ark. It exists independently of the escort drive.
use super::{
    ark_body::station_pose,
    ark_drive::{ACTIVATION, Charge},
};
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::flight::World;
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};
use serde::Deserialize;
use std::sync::OnceLock;

const LIFETIME_SECONDS: f64 = 120.0;
const INVALID: SaveError = SaveError::InvalidState("Enlirin ark opening");
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Opening {
    pub(super) visit: u64,
    pub(super) tick: u64,
    pub(super) clock: u64,
}
#[derive(Deserialize)]
struct Archive {
    #[serde(rename = "nativeDesign")]
    design: Design,
}
#[derive(Deserialize)]
struct Design {
    vertices: Vec<[f64; 3]>,
}

pub(super) fn hull_radius() -> Option<f64> {
    static RADIUS: OnceLock<Option<f64>> = OnceLock::new();
    *RADIUS.get_or_init(|| {
        let archive: Archive = serde_json::from_slice(include_bytes!(
            "../../../../../assets/fleet/sh061/native-export.json"
        ))
        .ok()?;
        let radius = archive
            .design
            .vertices
            .iter()
            .map(|[x, y, z]| (x * x + y * y + z * z).sqrt() * 20.0)
            .reduce(f64::max)?;
        (radius.is_finite() && radius > 0.0).then_some(radius)
    })
}
fn scale(v: Vec3, k: f64) -> Vec3 {
    Vec3::new(v.x * k, v.y * k, v.z * k)
}
pub(super) fn forward(p: RigidPose, d: f64) -> Vec3 {
    let by = scale(p.orientation.z, d);
    Vec3::new(
        p.position.x + by.x,
        p.position.y + by.y,
        p.position.z + by.z,
    )
}
impl Opening {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.visit);
        w.u64(self.tick);
        w.u64(self.clock);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
        })
    }
    pub(super) fn elapsed_seconds(self, world: &World) -> Option<f64> {
        let calendar = world.jump_journal.travel_seconds_between(
            self.clock,
            world.combat.physical_tick(),
            world.navigation_catalogue.as_ref()?,
        )?;
        Some(world.combat.physical_tick().checked_sub(self.clock)? as f64 / 60.0 + calendar)
    }
    pub(in crate::flight) fn validate(self, world: &World) -> Result<(), SaveError> {
        let start = world
            .c08
            .ark_relaunch
            .map(|r| r.clock)
            .or_else(|| world.c08.ark_body.map(|b| b.clock))
            .ok_or(INVALID)?;
        let elapsed = self.elapsed_seconds(world).ok_or(INVALID)?;
        let (jumps, arrival) = world.jump_journal.visit_origin(self.visit);
        let berth = self
            .visit
            .checked_sub(jumps)
            .and_then(|v| v.checked_sub(1))
            .ok_or(INVALID)?;
        let origin = world
            .damage
            .berth_clock(berth)
            .ok_or(INVALID)?
            .max(arrival.unwrap_or(0))
            .max(start);
        if (elapsed > LIFETIME_SECONDS
            && !world.wayfarer_ark_destroyed()
            && world.c08.leg().motion.departed().is_none())
            || self
                .clock
                .checked_sub(origin)
                .is_none_or(|t| t < ACTIVATION)
            || self.tick > world.state.tick
            || self.tick < self.clock
            || self.tick - self.clock > world.state.tick - world.combat.physical_tick()
            || world
                .damage
                .berth_clock(berth + 1)
                .is_some_and(|c| self.clock >= c)
            || world.jump_journal.system_at_visit(self.visit, self.tick)?
                != world.c08.leg_route().ok_or(INVALID)?.0
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn advance_ark_opening(&mut self) {
        if self.c08.leg().motion.departed().is_some() {
            return;
        }
        if let Some(opening) = self.c08.leg().opening {
            if opening
                .elapsed_seconds(self)
                .is_some_and(|t| t > LIFETIME_SECONDS)
            {
                self.c08.leg_mut().opening = None;
                self.c08.leg_mut().charge = None;
            }
            return;
        }
        if let Some(Charge { visit, start, last }) = self.c08.leg().charge
            && last.checked_sub(start).is_some_and(|t| t >= ACTIVATION)
            && hull_radius().is_some()
        {
            self.c08.leg_mut().opening = Some(Opening {
                visit,
                tick: self.state.tick,
                clock: last,
            });
        }
    }
    /// Oriented entrance, aperture radius and destination for the active Enlirin opening.
    pub fn wayfarer_ark_entrance(&self) -> Option<(RigidPose, f64, SystemId)> {
        if self.wayfarer_ark_destroyed() {
            return None;
        }
        let opening = self.c08.leg().opening?;
        let nav = self.navigation?.snapshot(0);
        if nav.system != self.c08.leg_route()?.0
            || opening.elapsed_seconds(self)? > LIFETIME_SECONDS
        {
            return None;
        }
        let mut start = if self.c08.ark_relaunch.is_some() {
            self.ark_egress_pose(opening.tick)?
        } else {
            station_pose(self.station_data.as_ref()?)?
        };
        start.position = forward(start, self.c08.leg().motion.distance_at(opening.tick));
        let radius = hull_radius()?;
        Some((
            passage_disk(start, radius),
            (2.0 * radius).max(20.0),
            self.c08.leg_route()?.1,
        ))
    }
}
pub(super) fn passage_disk(start: RigidPose, radius: f64) -> RigidPose {
    let basis = Basis3 {
        x: scale(start.orientation.x, -1.0),
        y: start.orientation.y,
        z: scale(start.orientation.z, -1.0),
    };
    RigidPose {
        position: forward(start, (4.0 * radius).max(500.0)),
        orientation: basis,
    }
}
