//! Front-ray and uninterrupted observation used by the original G05 and G10 markers.
//! These functions measure geometry and ticks. The world supplies the selected actor and
//! checks all nearer contacts, equipment, crew and mission authority at both endpoints.

use crate::docking::{RigidPose, Vec3};
use crate::hull_package::HullPackage;
use crate::station::beam::triangle_distance;
use std::sync::LazyLock;

const MAX_RANGE: f64 = 1500.0;
const DWELL_TICKS: u64 = 12 * 60;

// ScriptNPC uses the original catalogue design.rawMesh with its declared actor scale of 1.
// The SH040 Studio detail mesh preserves every original vertex and triangulates the one
// convex planar quad in the same vertex fan as GameplayRaycast. Neither the native LOD nor
// the stock hull's metre calibration is part of this mission actor's ray query.
static MARKER_TRIANGLES: LazyLock<Vec<[Vec3; 3]>> = LazyLock::new(|| {
    let source = include_bytes!("../../../integration/sh040-newt-escape-pod/NEWT-STUDIO.json");
    let mesh = HullPackage::from_json(source)
        .unwrap_or_else(|error| panic!("invalid bundled SH040 geometry: {error}"))
        .detail;
    mesh.triangles
        .iter()
        .map(|indices| {
            indices.map(|i| {
                let [x, y, z] = mesh.vertices[i];
                Vec3::new(x, y, z)
            })
        })
        .collect()
});

fn offset(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

/// Surface distance in the original mission frame, including hits inside the minimum scan range.
pub fn marker_surface_distance(ray: RigidPose, marker: RigidPose) -> Option<f64> {
    marker_surface_distance_up_to(ray, marker, MAX_RANGE)
}

/// Shared physical marker mesh also blocks ordinary beams before their farther contacts.
pub(crate) fn marker_surface_distance_up_to(
    ray: RigidPose,
    marker: RigidPose,
    limit: f64,
) -> Option<f64> {
    mesh_ray_distance(ray, marker, limit, &MARKER_TRIANGLES)
}

pub(crate) fn mesh_ray_distance(
    ray: RigidPose,
    marker: RigidPose,
    limit: f64,
    triangles: &[[Vec3; 3]],
) -> Option<f64> {
    if !ray.orientation.is_valid_rotation() || !marker.orientation.is_valid_rotation() {
        return None;
    }
    let origin = marker
        .orientation
        .inverse_coordinates(offset(ray.position, marker.position));
    let direction = marker.orientation.inverse_coordinates(ray.orientation.z);
    let length = direction.dot(direction).sqrt();
    let direction = Vec3::new(
        direction.x / length,
        direction.y / length,
        direction.z / length,
    );
    triangles
        .iter()
        .filter_map(|&[a, b, c]| triangle_distance(origin, direction, a, b, c, limit))
        .min_by(f64::total_cmp)
}

/// Accept only a verified forward surface hit and centre bearing within the two-degree cone.
pub fn within_view(ray: RigidPose, marker: RigidPose, surface_distance: f64) -> bool {
    if !(250.0..=MAX_RANGE).contains(&surface_distance) || !ray.orientation.is_valid_rotation() {
        return false;
    }
    let displacement = offset(marker.position, ray.position);
    let length = displacement.dot(displacement).sqrt();
    length.is_finite()
        && length > 0.0
        && displacement.dot(ray.orientation.z) / length >= 2.0_f64.to_radians().cos()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct ReadingWindow {
    pub start_tick: u64,
    pub end_tick: u64,
}

/// Runtime-only dwell. The caller provides its complete mission, actor, visit, fit and epoch key.
/// Pause advances no world tick. Cold loading starts a fresh clock.
#[derive(Debug, Clone)]
pub struct ObservationClock<K> {
    pending: Option<(K, ReadingWindow)>,
}

impl<K> Default for ObservationClock<K> {
    fn default() -> Self {
        Self { pending: None }
    }
}

impl<K: Copy + Eq> ObservationClock<K> {
    pub fn elapsed_ticks(&self) -> u64 {
        self.pending.map_or(0, |(_, w)| w.end_tick - w.start_tick)
    }

    /// Called once per physical step with samples from before and after motion.
    pub fn advance(
        &mut self,
        start: Option<K>,
        end: Option<K>,
        end_tick: u64,
    ) -> Option<ReadingWindow> {
        let previous = self.pending.take();
        let key = start?;
        let beginning = end_tick.checked_sub(1)?;
        if Some(key) != end {
            return None;
        }
        let start_tick = previous
            .filter(|(old, w)| *old == key && w.end_tick == beginning)
            .map_or(beginning, |(_, w)| w.start_tick);
        let window = ReadingWindow {
            start_tick,
            end_tick,
        };
        if end_tick - start_tick == DWELL_TICKS {
            return Some(window);
        }
        self.pending = Some((key, window));
        None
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
    fn raw_catalogue_surface_and_inclusive_limits() {
        let ray = pose(0., 0., 0.);
        let marker = pose(0., 0., 1000.);
        let distance =
            marker_surface_distance(ray, marker).unwrap_or_else(|| panic!("missing capsule"));
        assert!((distance - 999.62).abs() < 1e-9, "{distance}");
        assert!(within_view(ray, marker, distance));
        assert!(marker_surface_distance(ray, pose(1., 0., 1000.)).is_none());
        assert!(within_view(ray, marker, 250.) && within_view(ray, marker, 1500.));
        assert!(!within_view(ray, marker, 249.999) && !within_view(ray, marker, 1500.001));
        assert!(!within_view(ray, pose(36., 0., 1000.), distance));
        assert!(!within_view(ray, pose(0., 0., -1000.), distance));
    }
    #[test]
    fn dwell_requires_the_same_authority_across_every_physical_interval() {
        let mut clock = ObservationClock::default();
        for tick in 1..720 {
            assert!(clock.advance(Some(1), Some(1), tick).is_none());
        }
        assert_eq!(clock.elapsed_ticks(), 719);
        assert!(clock.advance(Some(1), Some(2), 720).is_none());
        assert_eq!(clock.elapsed_ticks(), 0);
        assert!(clock.advance(Some(2), Some(2), 721).is_none());
        for tick in 723..1442 {
            assert!(clock.advance(Some(2), Some(2), tick).is_none());
        }
        assert_eq!(
            clock.advance(Some(2), Some(2), 1442),
            Some(ReadingWindow {
                start_tick: 722,
                end_tick: 1442
            })
        );
        assert_eq!(clock.elapsed_ticks(), 0);
    }
}
