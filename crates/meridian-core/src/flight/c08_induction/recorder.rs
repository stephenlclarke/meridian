//! Physical pickup of the marked Cevilis recorder through the fitted scoop.
use super::crew_log::{CevilisRole, Registration};
use crate::{
    docking::Vec3,
    flight::{DISTANCE_PER_SPEED_UNIT, FlightInput, World, solar::Motion},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    station::{FlightMode, flight_pose},
};

const INVALID: SaveError = SaveError::InvalidState("C08 original crew recorder ingress");
// Maximum original native Muskox vertex radius, scaled by the script's 0.2.
const RADIUS: f64 = 6.438_658_555_941_602;
const MOUTH: Vec3 = Vec3::new(0., -45., 55.);

#[derive(Clone, Copy, Debug)]
pub(in crate::flight) struct Capture {
    scene: Registration,
    pub(super) revision: u64,
    scoop: u64,
    position: [f32; 3],
    orientation: [f32; 4],
    speed: f32,
    controls: [f32; 3],
    pub(in crate::flight) lost: Option<(u64, u64)>,
}

fn allows(point: Vec3, speed: f64) -> bool {
    point.z > 0.
        && point.y < 0.
        && point.dot(point) < 85.0 * 85.0
        && (point.x - MOUTH.x).abs() + RADIUS <= 16.
        && (point.y - MOUTH.y).abs() + RADIUS <= 16.
        && (point.z - MOUTH.z).abs() + RADIUS <= 16.
        && (0.0..=15.0).contains(&speed)
}

impl Capture {
    pub(in crate::flight) fn tick(self) -> u64 {
        self.scene.tick
    }
    pub(in crate::flight) fn mass(self) -> impl Iterator<Item = (u64, i16)> {
        std::iter::once((self.revision, 1)).chain(self.lost.map(|(_, rev)| (rev, -1)))
    }
    fn ingress(self, w: &World) -> bool {
        let norm = self
            .orientation
            .iter()
            .map(|a| f64::from(*a).powi(2))
            .sum::<f64>();
        if !norm.is_finite() || (norm - 1.0).abs() > 0.0001 {
            return false;
        }
        let Some(pose) = flight_pose(self.position, self.orientation) else {
            return false;
        };
        let Some(marker) = w
            .station_data
            .as_ref()
            .and_then(|d| CevilisRole::Recorder.pose(d))
        else {
            return false;
        };
        let p = marker.position;
        let local = pose.orientation.inverse_coordinates(Vec3::new(
            p.x - pose.position.x,
            p.y - pose.position.y,
            p.z - pose.position.z,
        ));
        let (max, _, pitch, yaw, roll) = w.hull_at_visit(self.scene.visit).flight_rates();
        if !(0.0..=max).contains(&self.speed)
            || self.controls.iter().any(|v| !(-1.0..=1.0).contains(v))
        {
            return false;
        }
        let [a, b, c] = self.controls;
        let omega = f64::from(a.abs() * pitch + b.abs() * yaw + c.abs() * roll);
        allows(
            local,
            f64::from(self.speed * DISTANCE_PER_SPEED_UNIT) + omega * MOUTH.dot(MOUTH).sqrt(),
        )
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.scene.encode(w);
        w.u64(self.revision);
        w.u64(self.scoop);
        for v in self
            .position
            .into_iter()
            .chain(self.orientation)
            .chain([self.speed])
            .chain(self.controls)
        {
            w.f32(v);
        }
        w.option(self.lost.as_ref(), |w, (clock, rev)| {
            w.u64(*clock);
            w.u64(*rev);
        });
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let row = Self {
            scene: Registration::decode(r, w)?,
            revision: r.u64()?,
            scoop: r.u64()?,
            position: r.array(|r| r.f32())?,
            orientation: r.array(|r| r.f32())?,
            speed: r.f32()?,
            controls: r.array(|r| r.f32())?,
            lost: if r.bool()? {
                Some((r.u64()?, r.u64()?))
            } else {
                None
            },
        };
        let admission = w.c08.crew_admission.ok_or(INVALID)?;
        let owner = w.commander_id().ok_or(INVALID)?.seed();
        if row.scene.visit < admission.visit
            || row.scene.tick <= admission.tick
            || row.scene.clock <= admission.clock
            || row.revision == 0
            || !row.ingress(w)
            || w.modular
                .scoop_item_at(owner, row.scene.tick, row.scene.visit)
                .is_none_or(|s| s.id != row.scoop)
            || row.lost.is_some_and(|(clock, rev)| {
                w.pulse.alive()
                    || clock != w.combat.physical_tick()
                    || clock < row.scene.clock
                    || rev <= row.revision
            })
            || (row.lost.is_none() && !w.pulse.alive())
        {
            return Err(INVALID);
        }
        Ok(row)
    }
}

impl World {
    pub(in crate::flight) fn sample_cevilis_recorder(&mut self, motion: Option<Motion>) {
        self.c08.pending_recorder = None;
        let Some(Motion::Active(FlightInput {
            pitch, yaw, roll, ..
        })) = motion
        else {
            return;
        };
        if !cfg!(c08_original_crew_log_pack)
            || self.c08.recorder.is_some()
            || self
                .c08
                .crew_admission
                .is_none_or(|a| a.tick >= self.state.tick)
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
            || self.auto_docking.is_some()
        {
            return;
        }
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system != SystemId::CEVILIS || nav.travel.is_some() {
            return;
        }
        let scene = Registration {
            visit: nav.visit,
            tick: self.state.tick,
            clock: self.combat.physical_tick(),
        };
        let mut capture = Capture {
            scene,
            revision: 0,
            scoop: 0,
            position: self.state.position,
            orientation: self.state.orientation,
            speed: self.state.speed,
            controls: [pitch, yaw, roll],
            lost: None,
        };
        if !capture.ingress(self) {
            return;
        }
        let Some(owner) = self.commander_id().map(|i| i.seed()) else {
            return;
        };
        let Some(item) = self.modular.scoop_item_at(owner, scene.tick, scene.visit) else {
            return;
        };
        let Some(revision) = self
            .commander_account
            .as_ref()
            .and_then(|a| a.revision().checked_add(1))
        else {
            return;
        };
        if self
            .service_snapshot()
            .is_none_or(|hold| hold.used_tonnes >= hold.hold_capacity_tonnes)
        {
            return;
        }
        capture.scoop = item.id;
        capture.revision = revision;
        self.c08.pending_recorder = Some(capture);
    }
    /// Publish the one-tonne pickup sealed by the last accepted physical step.
    pub fn publish_wayfarer_recorder<T>(
        &mut self,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        let Some(row) = self.c08.pending_recorder else {
            return Ok(None);
        };
        let Some(a) = self.commander_account.as_ref() else {
            return Ok(None);
        };
        if self.state.tick != row.scene.tick
            || a.revision().checked_add(1) != Some(row.revision)
            || !self.pulse.alive()
            || self.c08.recorder.is_some()
        {
            return Ok(None);
        }
        let account = a
            .prepare_clinic_account(
                self.cold_chain.active() + self.c08.active_tonnes() + 1,
                0,
                row.revision,
            )
            .ok_or("Recorder hold refused")?;
        let previous = self.commander_account.replace(account);
        self.c08.recorder = Some(row);
        let bytes = self.save_bytes();
        let candidate = std::mem::replace(&mut self.commander_account, previous);
        self.c08.recorder = None;
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.commander_account = candidate;
        self.c08.recorder = Some(row);
        self.c08.pending_recorder = None;
        Ok(Some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c08_recorder_ingress_checks_the_complete_mesh_at_the_original_scoop_speed() {
        #[derive(serde::Deserialize)]
        struct Archive {
            #[serde(rename = "nativeDesign")]
            design: Mesh,
        }
        #[derive(serde::Deserialize)]
        struct Mesh {
            vertices: Vec<[f64; 3]>,
        }
        let archive: Archive = serde_json::from_slice(include_bytes!(
            "../../../../../assets/fleet/sh058/native-export.json"
        ))
        .unwrap_or_else(|e| panic!("Invalid SH058 archive: {e}"));
        let source_radius = archive
            .design
            .vertices
            .iter()
            .map(|v| v.iter().map(|x| x * x).sum::<f64>().sqrt() * 0.2)
            .fold(0.0, f64::max);
        assert_eq!(source_radius, RADIUS);
        assert!(allows(MOUTH, 15.0));
        assert!(!allows(MOUTH, 15.01));
        assert!(!allows(Vec3::new(10., -45., 55.), 0.));
        assert!(!allows(Vec3::new(0., -34., 55.), 0.));
        assert!(!allows(Vec3::new(0., -45., 66.), 0.));
        assert!(!allows(Vec3::new(0., 45., 55.), 0.));
        assert!(!allows(Vec3::new(0., -45., -55.), 0.));
        assert!(!allows(MOUTH, f64::NAN));
    }
}
