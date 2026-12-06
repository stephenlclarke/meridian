//! Fixed source geometry and main-station-relative placement of the adopted Mamanar utility.
use super::{OriginalStationData, StationError};
use crate::docking::{RigidPose, Vec3};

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
    fn sh102_centre_sweep_uses_the_installed_native_mesh_and_actual_aperture() {
        let main = OriginalStationData::bundled().expect("SH028");
        let site = main.remote_utility_geometry().expect("SH102");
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
