//! Source-bound SH023 rounded supports for explicit geometric qualification.
use crate::docking::{RigidPose, Vec3};
use crate::mule::{EnvelopeError, MULE_CLEARANCE_METRES, SmoothPiece};
use std::sync::{Arc, LazyLock};

pub const PEREGRINE_MK3_PIECES: usize = 69;
pub const PEREGRINE_MK3_DETAILED_VERTICES: usize = 2072;
pub const PEREGRINE_MK3_NATIVE_VERTICES: usize = 310;
pub const PEREGRINE_MK3_DETAILED_FACES: usize = 3484;
const DETAILED_VERTICES: usize = PEREGRINE_MK3_DETAILED_VERTICES;
const NATIVE_VERTICES: usize = PEREGRINE_MK3_NATIVE_VERTICES;
const VERTICES: &[u8] = include_bytes!("../../../assets/fleet/sh023/source.vertices");
const MEMBERSHIP: &[u8] = include_bytes!("../../../assets/fleet/sh023/source-piece-membership.bin");

#[derive(Debug, Clone, PartialEq)]
pub struct PeregrineMk3HullSource {
    pieces: Arc<[SmoothPiece; PEREGRINE_MK3_PIECES]>,
}

impl PeregrineMk3HullSource {
    pub fn bundled() -> Result<Self, EnvelopeError> {
        Self::from_bytes(VERTICES, MEMBERSHIP)
    }

    /// Accepts only the calibrated SH023 encodings bundled for this hull.
    pub fn from_bytes(vertices: &[u8], membership: &[u8]) -> Result<Self, EnvelopeError> {
        if vertices != VERTICES || membership != MEMBERSHIP {
            return Err(EnvelopeError::ChangedSource);
        }
        let count = DETAILED_VERTICES + NATIVE_VERTICES;
        let header = vertices.get(..16).ok_or(EnvelopeError::InvalidContent)?;
        let data = vertices.get(16..).ok_or(EnvelopeError::InvalidContent)?;
        let (points, trailing) = data.as_chunks::<24>();
        if header.get(..8) != Some(b"MSH023V1")
            || header.get(8..12) != Some(&(DETAILED_VERTICES as u32).to_le_bytes())
            || header.get(12..16) != Some(&(NATIVE_VERTICES as u32).to_le_bytes())
            || !trailing.is_empty()
            || points.len() != count
            || membership.len() != count
        {
            return Err(EnvelopeError::InvalidContent);
        }
        let mut assigned: [Vec<Vec3>; PEREGRINE_MK3_PIECES] = core::array::from_fn(|_| Vec::new());
        for (point, slot) in points.iter().zip(membership) {
            let group = assigned
                .get_mut(usize::from(*slot))
                .ok_or(EnvelopeError::InvalidContent)?;
            group.push(decode_point(point));
        }
        let built = assigned
            .into_iter()
            .map(|points| SmoothPiece::new(points, MULE_CLEARANCE_METRES))
            .collect::<Result<Vec<_>, _>>()?;
        let pieces: [SmoothPiece; PEREGRINE_MK3_PIECES] = built
            .try_into()
            .map_err(|_| EnvelopeError::InvalidContent)?;
        Ok(Self {
            pieces: Arc::new(pieces),
        })
    }

    pub fn pieces(&self) -> &[SmoothPiece; PEREGRINE_MK3_PIECES] {
        &self.pieces
    }

    /// True only when every piece has strict swept clearance from the triangle.
    pub fn sweep_clears_triangle(
        &self,
        start: RigidPose,
        end: RigidPose,
        angular_travel: f64,
        triangle: [Vec3; 3],
    ) -> Result<bool, EnvelopeError> {
        for piece in self.pieces.iter() {
            if !piece.sweep_clears_triangle(start, end, angular_travel, triangle)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

static NATIVE: LazyLock<Vec<[Vec3; 3]>> = LazyLock::new(|| {
    let (points, _) = VERTICES[16..].as_chunks::<24>();
    let indices = include_bytes!("../../../assets/fleet/sh023/source-triangles.bin");
    let (faces, remainder) = indices[PEREGRINE_MK3_DETAILED_FACES * 12..].as_chunks::<12>();
    assert!(remainder.is_empty() && faces.len() == 512);
    faces
        .iter()
        .map(|face| {
            let (words, _) = face.as_chunks::<4>();
            std::array::from_fn(|i| {
                let word = words[i];
                let index = u32::from_le_bytes(word) as usize;
                assert!(index >= DETAILED_VERTICES);
                decode_point(&points[index])
            })
        })
        .collect()
});

/// Centre of the closest real native triangle. The centre-axis may pass through the bow gap.
pub fn native_sight_point(actor: RigidPose, observer: Vec3) -> Option<Vec3> {
    if !actor.orientation.is_valid_rotation() {
        return None;
    }
    let eye = actor.orientation.inverse_coordinates(Vec3::new(
        observer.x - actor.position.x,
        observer.y - actor.position.y,
        observer.z - actor.position.z,
    ));
    let (_, point) = NATIVE
        .iter()
        .map(|t| {
            let p = Vec3::new(
                (t[0].x + t[1].x + t[2].x) / 3.,
                (t[0].y + t[1].y + t[2].y) / 3.,
                (t[0].z + t[1].z + t[2].z) / 3.,
            );
            let d = Vec3::new(p.x - eye.x, p.y - eye.y, p.z - eye.z);
            (d.dot(d), p)
        })
        .filter(|(d, _)| d.is_finite())
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    let d = actor.orientation.apply(point);
    Some(Vec3::new(
        actor.position.x + d.x,
        actor.position.y + d.y,
        actor.position.z + d.z,
    ))
}

/// Nearest intersection with the original 512-face physical mesh. The source vertices
/// are already calibrated in metres; the scripted actor has scale one.
pub fn native_ray_distance(ray: RigidPose, actor: RigidPose, limit: f64) -> Option<f64> {
    if !limit.is_finite()
        || limit < 0.0
        || !actor.orientation.is_valid_rotation()
        || !ray.orientation.is_valid_rotation()
    {
        return None;
    }
    let delta = Vec3::new(
        ray.position.x - actor.position.x,
        ray.position.y - actor.position.y,
        ray.position.z - actor.position.z,
    );
    let origin = actor.orientation.inverse_coordinates(delta);
    let direction = actor.orientation.inverse_coordinates(ray.orientation.z);
    NATIVE
        .iter()
        .filter_map(|&[a, b, c]| {
            crate::station::beam::triangle_distance(origin, direction, a, b, c, limit)
        })
        .min_by(f64::total_cmp)
}

fn decode_point(point: &[u8; 24]) -> Vec3 {
    let mut coordinates = [0.0; 3];
    for (value, word) in coordinates.iter_mut().zip(point.as_chunks::<8>().0) {
        *value = f64::from_le_bytes(*word);
    }
    Vec3::new(coordinates[0], coordinates[1], coordinates[2])
}

#[cfg(test)]
mod tests;
