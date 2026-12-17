//! Physical observations of the two stationary SENN actors in Celalen.
use crate::docking::{RigidPose, Vec3};
use crate::station::recovery::RecoveryModel;

#[derive(Clone, Copy)]
pub struct Scene {
    pub cradle: RigidPose,
    pub recorder: RigidPose,
}

impl Scene {
    /// The encounter script supplies offsets in the local frame at deployment.
    pub fn deploy(frame: RigidPose) -> Self {
        let actor = |offset| {
            let v = frame.orientation.apply(offset);
            RigidPose {
                position: Vec3::new(
                    frame.position.x + v.x,
                    frame.position.y + v.y,
                    frame.position.z + v.z,
                ),
                orientation: frame.orientation,
            }
        };
        Self {
            cradle: actor(Vec3::new(0., 0., 24_000.)),
            recorder: actor(Vec3::new(-2_000., 0., 24_000.)),
        }
    }

    fn recorder_offset(self, player: RigidPose) -> Option<Vec3> {
        player.orientation.is_valid_rotation().then(|| {
            let p = self.recorder.position;
            let s = player.position;
            player
                .orientation
                .inverse_coordinates(Vec3::new(p.x - s.x, p.y - s.y, p.z - s.z))
        })
    }

    pub fn sight_distance(self, player: RigidPose, other_surface: Option<f64>) -> Option<f64> {
        let offset = self.recorder_offset(player)?;
        let distance = offset.dot(offset).sqrt();
        if distance <= 0. || offset.z < distance * 2_f64.to_radians().cos() {
            return None;
        }
        let hit =
            RecoveryModel::MuskoxPackage
                .mesh()?
                .ray_distance(self.recorder, player, 1500.)?;
        if !(250.0..=1500.0).contains(&hit)
            || other_surface.is_some_and(|d| !d.is_finite() || d <= hit)
        {
            return None;
        }
        RecoveryModel::SalamanderCradle
            .mesh()?
            .ray_distance(self.cradle, player, hit)
            .is_none()
            .then_some(hit)
    }

    pub fn scoop_speed(
        self,
        player: RigidPose,
        linear_speed: f64,
        angular_speed: f64,
    ) -> Option<f64> {
        let p = self.recorder_offset(player)?;
        let radius = RecoveryModel::MuskoxPackage.mesh()?.radius;
        let speed = linear_speed + angular_speed * 45_f64.hypot(55.);
        (linear_speed >= 0.
            && angular_speed >= 0.
            && (0.0..=15.0).contains(&speed)
            && p.z > 0.
            && p.y < 0.
            && p.dot(p) < 85.0_f64.powi(2)
            && [p.x, p.y + 45., p.z - 55.]
                .iter()
                .all(|d| d.abs() + radius <= 16.))
        .then_some(speed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::docking::Basis3;
    fn pose(x: f64, y: f64, z: f64) -> RigidPose {
        RigidPose {
            position: Vec3::new(x, y, z),
            orientation: Basis3::IDENTITY,
        }
    }
    #[test]
    fn celalen_physical_sight_and_later_scoop_require_distinct_attained_poses()
    -> Result<(), &'static str> {
        let scene = Scene::deploy(pose(0., 0., 0.));
        let scan = pose(-2000., 0., 23_400.);
        let d = scene
            .sight_distance(scan, None)
            .ok_or("CDR-001 surface missing")?;
        assert!((590.0..610.0).contains(&d));
        assert!(scene.sight_distance(scan, Some(d - 0.1)).is_none());
        assert!(
            scene
                .sight_distance(pose(-2000., 0., 23900.), None)
                .is_none()
        );
        assert!(scene.scoop_speed(scan, 0., 0.).is_none());
        let scoop = pose(-2000., 45., 23945.);
        assert_eq!(scene.scoop_speed(scoop, 15., 0.), Some(15.));
        assert!(scene.scoop_speed(scoop, 15., 0.001).is_none());
        assert!(
            scene
                .scoop_speed(pose(-1990., 45., 23945.), 0., 0.)
                .is_none()
        );
        assert!(scene.sight_distance(scoop, None).is_none());
        Ok(())
    }
}
