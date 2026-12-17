//! Fixed source geometry and main-station-relative placement of the adopted Mamanar utility.
use super::{OriginalStationData, StationError};
use crate::docking::{RigidPose, Vec3};
use crate::navigation::DockOrigin;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Contact {
    Clear,
    Obstruction,
    UnsafeEntry,
    Enter(DockOrigin),
}
impl OriginalStationData {
    fn classify_motion(
        &self,
        origin: DockOrigin,
        before: RigidPose,
        after: RigidPose,
        speed: f64,
        roll: f64,
        angular: f64,
    ) -> Contact {
        if self.crosses_aperture(before, after) {
            if self.entry_clear(before, after, speed, roll, angular) {
                Contact::Enter(origin)
            } else {
                Contact::UnsafeEntry
            }
        } else if self.motion_clear(before, after, angular) {
            Contact::Clear
        } else {
            Contact::Obstruction
        }
    }

    pub(crate) fn station_contact(
        &self,
        utility_present: bool,
        before: RigidPose,
        after: RigidPose,
        speed: f64,
        roll: f64,
        angular: f64,
    ) -> Result<Contact, StationError> {
        let main = self.classify_motion(
            DockOrigin::PhysicalEntry,
            before,
            after,
            speed,
            roll,
            angular,
        );
        if !utility_present || main != Contact::Clear {
            return Ok(main);
        }
        Ok(self.remote_utility_geometry()?.classify_motion(
            DockOrigin::RemoteUtilityEntry,
            local_pose(before),
            local_pose(after),
            speed,
            roll,
            angular,
        ))
    }
}

pub const OFFSET: Vec3 = Vec3::new(0.0, -6000.0, 0.0);
const NATIVE: &[u8] = include_bytes!("../../../../assets/legacy/sh102.physics");
const PORT: &[u8] = include_bytes!("../../../../assets/legacy/sh102.port");

pub fn local_pose(mut pose: RigidPose) -> RigidPose {
    pose.position.x -= OFFSET.x;
    pose.position.y -= OFFSET.y;
    pose.position.z -= OFFSET.z;
    pose
}

impl OriginalStationData {
    pub(crate) fn utility_beam_distance(
        &self,
        ray: RigidPose,
        range: f64,
    ) -> Result<Option<f64>, StationError> {
        let mut target = self.station_pose();
        target.pose.position = OFFSET;
        self.remote_utility_geometry()?.beam_block_distance(
            target,
            ray.position,
            ray.orientation.z,
            range,
        )
    }
    /// Validate the original eight-metre population margin against the arriving local scene.
    pub(crate) fn accepts_utility_population(
        &self,
        anchor: Vec3,
        sky: crate::celestial::Snapshot,
        player: Vec3,
        traffic: Option<crate::traffic::TrafficSnapshot>,
    ) -> Result<bool, StationError> {
        let radius = self.remote_utility_geometry()?.station.radius;
        let site = Vec3::new(
            anchor.x + OFFSET.x,
            anchor.y + OFFSET.y,
            anchor.z + OFFSET.z,
        );
        let separated = |body: Vec3, extent: f64| {
            let delta = Vec3::new(site.x - body.x, site.y - body.y, site.z - body.z);
            delta.dot(delta) > (radius + extent + 8.0).powi(2)
        };
        Ok(separated(anchor, self.station.radius)
            && separated(player, self.player_radius())
            && [sky.planet, sky.sun]
                .iter()
                .all(|body| separated(body.position, body.radius))
            && traffic
                .iter()
                .flat_map(|snapshot| &snapshot.actors)
                .filter(|actor| actor.energy_hundredths > 0)
                .all(|actor| separated(actor.pose.position, self.npc_geometry().player_radius())))
    }

    /// The station changes at this berth. The player retains the actual current carrier geometry.
    pub fn remote_utility_geometry(&self) -> Result<&Self, StationError> {
        self.utility_geometry
            .get_or_init(|| {
                Self::from_pinned_parts(NATIVE, self.hull.clone(), PORT, self.medusa.clone())
                    .map(Box::new)
            })
            .as_deref()
            .map_err(|err| *err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docking::Basis3;
    #[test]
    fn utility_population_refuses_an_occupied_site_before_admitting_the_engineer() {
        let data =
            OriginalStationData::bundled().unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"));
        let system = crate::navigation::OriginalNavigation::bundled()
            .unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"))
            .system(crate::navigation::SystemId::MAMANAR)
            .unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"));
        let anchor = data.station_pose().pose.position;
        let player = Vec3::new(0.0, 0.0, 16000.0);
        let mut sky = crate::celestial::scene(system, 2, 200, anchor);
        assert!(
            data.accepts_utility_population(anchor, sky, player, None)
                .unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"))
        );
        assert!(
            !data
                .accepts_utility_population(anchor, sky, OFFSET, None)
                .unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"))
        );
        sky.sun.position = OFFSET;
        assert!(
            !data
                .accepts_utility_population(anchor, sky, player, None)
                .unwrap_or_else(|e| panic!("Mamanar fixture: {e:?}"))
        );
    }
    #[test]
    fn sh102_centre_sweep_uses_the_installed_native_mesh_and_actual_aperture() {
        let main = OriginalStationData::bundled().unwrap_or_else(|err| panic!("SH028: {err}"));
        let site = main
            .remote_utility_geometry()
            .unwrap_or_else(|err| panic!("SH102: {err}"));
        assert_eq!(site.station_triangle_count(), 512);
        let port = site.port();
        assert_eq!(port.center(), Vec3::new(0.0, 0.0, 141.12));
        assert_eq!(port.tunnel_depth(), 60.21);
        let approach = |x, y, z| {
            local_pose(RigidPose {
                position: Vec3::new(x, y + OFFSET.y, z),
                orientation: Basis3 {
                    x: Vec3::new(-1.0, 0.0, 0.0),
                    y: Vec3::new(0.0, 1.0, 0.0),
                    z: Vec3::new(0.0, 0.0, -1.0),
                },
            })
        };
        let (before, after) = (approach(0.0, 0.0, 142.0), approach(0.0, 0.0, 140.9));
        assert!(site.crosses_aperture(before, after));
        assert!(site.entry_clear(before, after, 72.0, 0.0, 0.0));
        assert!(!site.entry_clear(before, after, 144.0, 0.0, 0.0));
        assert!(!site.entry_clear(
            approach(60.0, 0.0, 142.0),
            approach(60.0, 0.0, 140.9),
            72.0,
            0.0,
            0.0
        ));
        assert!(site.launch_start().is_ok());
    }
}

/// Read-only location of the originally admitted resident engineer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resident {
    pub owner: u64,
    pub engineer: u64,
    pub birth_visit: u64,
    pub birth_tick: u64,
    pub location: ResidentLocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidentLocation {
    AtDholeHaven,
    UnobservedAfterStationLoss(StationLoss),
}

/// First fatal contact with the bound Mamanar utility station, actor 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationLoss {
    pub visit: u64,
    pub tick: u64,
    pub physical_tick: u64,
    pub emission: u64,
    pub weapon: crate::OrdinaryWeapon,
}
