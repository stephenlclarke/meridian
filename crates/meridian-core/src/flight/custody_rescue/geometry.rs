//! G08's three stationary, spin-free SH040 bodies in the Cedamar main orbital frame.
use crate::docking::{RigidPose, Vec3};
use crate::hull_package::HullPackage;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescueBody {
    NeriCapsule,
    IlanCapsule,
    EmergencyRecord,
}

impl RescueBody {
    pub const ALL: [Self; 3] = [Self::NeriCapsule, Self::IlanCapsule, Self::EmergencyRecord];

    pub fn name(self) -> &'static str {
        match self {
            Self::NeriCapsule => "Neri Voss capsule",
            Self::IlanCapsule => "Ilan Rook capsule",
            Self::EmergencyRecord => "Original emergency record",
        }
    }

    pub fn station_pose(self, station: RigidPose) -> RigidPose {
        let offset = match self {
            Self::NeriCapsule => Vec3::new(-5000., 0., 20000.),
            Self::IlanCapsule => Vec3::new(5000., 0., 20000.),
            Self::EmergencyRecord => Vec3::new(0., 4000., 24000.),
        };
        let d = station.orientation.apply(offset);
        RigidPose {
            position: Vec3::new(
                station.position.x + d.x,
                station.position.y + d.y,
                station.position.z + d.z,
            ),
            orientation: station.orientation,
        }
    }
}

// The original intake tests a sphere enclosing the WHOLE calibrated collision shell.
// G05 reads the unscaled detailed artwork for its different, optical observation.
struct RescueShell {
    triangles: Vec<[Vec3; 3]>,
    radius: f64,
}

static SHELL: LazyLock<Option<RescueShell>> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../../../integration/sh040-newt-escape-pod/NEWT-STUDIO.json");
    let hull = HullPackage::from_json(bytes).ok()?;
    let vertices: Vec<_> = hull
        .native
        .vertices
        .iter()
        .map(|v| {
            let [x, y, z] = v.map(|n| n * hull.metres_per_unit);
            Vec3::new(x, y, z)
        })
        .collect();
    let radius = vertices.iter().map(|v| v.dot(*v).sqrt()).fold(0., f64::max);
    let triangles = hull
        .native
        .triangles
        .iter()
        .map(|t| t.map(|i| vertices[i]))
        .collect();
    Some(RescueShell { radius, triangles })
});

pub(in crate::flight) fn rescue_surface_distance(
    ray: RigidPose,
    actor: RigidPose,
    limit: f64,
) -> Option<f64> {
    crate::orbital_observation::mesh_ray_distance(ray, actor, limit, &SHELL.as_ref()?.triangles)
}

/// Original G08 post-motion aperture. All three authored targets have zero
/// velocity and zero spin. The pilot's angular motion moves the intake arm.
pub(in crate::flight) fn inside_aperture(
    local: Vec3,
    relative_speed: f64,
    pilot_angular_speed: f64,
) -> bool {
    let Some(radius) = SHELL.as_ref().map(|s| s.radius) else {
        return false;
    };
    const INTAKE: Vec3 = Vec3::new(0., -45., 55.);
    let speed = relative_speed + pilot_angular_speed * INTAKE.dot(INTAKE).sqrt();
    radius > 0.
        && radius <= 16.
        && local.z > 0.
        && local.y < 0.
        && local.dot(local) < 85. * 85.
        && (local.x - INTAKE.x).abs() + radius <= 16.
        && (local.y - INTAKE.y).abs() + radius <= 16.
        && (local.z - INTAKE.z).abs() + radius <= 16.
        && relative_speed >= 0.
        && pilot_angular_speed >= 0.
        && speed <= 15.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custody_rescue_beam_hits_the_calibrated_native_shell_outside_the_optical_marker() {
        let pose = |x, z| RigidPose {
            position: Vec3::new(x, 0., z),
            orientation: crate::docking::Basis3::IDENTITY,
        };
        let actor = pose(0., 100.);
        let distance = rescue_surface_distance(pose(0., 0.), actor, 100.).expect("native shell");
        assert!((distance - 98.8).abs() < 1e-8);
        let off_axis = pose(0.30, 0.);
        assert!(crate::orbital_observation::marker_surface_distance(off_axis, actor).is_none());
        assert!(rescue_surface_distance(off_axis, actor, 101.).is_some());
        assert!(rescue_surface_distance(off_axis, actor, 98.).is_none());
    }

    #[test]
    fn three_attained_cedamar_intakes_use_the_original_calibrated_shell() {
        assert!(
            SHELL
                .as_ref()
                .is_some_and(|shell| (shell.radius - 1.2937968346334285).abs() < 1e-12)
        );
        for p in [
            Vec3::new(-0.25537372483135523, -44.99661254801714, 69.58007811586788),
            Vec3::new(0.25537372483135523, -44.99661254801714, 69.58007811586788),
            Vec3::new(0., -44.78124896279768, 69.60546941729261),
        ] {
            assert!(inside_aperture(p, 13.5, 0.));
        }
        let centre = Vec3::new(0., -45., 55.);
        assert!(inside_aperture(centre, 15., 0.));
        assert!(!inside_aperture(centre, 15.001, 0.));
        assert!(!inside_aperture(centre, 13.5, 0.1));
        assert!(!inside_aperture(Vec3::new(15., -45., 55.), 13.5, 0.));
        assert!(!inside_aperture(Vec3::new(0., 45., -55.), 0., 0.));
    }
}
