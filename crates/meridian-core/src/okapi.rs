//! Source-bound SH029 rounded supports for explicit geometric qualification.
use crate::docking::{RigidPose, Vec3};
use crate::goshawk::{calibrated_pieces, source_sweep_clears};
use crate::mule::{EnvelopeError, SmoothPiece};
use std::sync::Arc;

pub const OKAPI_PIECES: usize = 26;
const DETAILED_VERTICES: usize = 1248;
const NATIVE_VERTICES: usize = 76;
const VERTICES: &[u8] = include_bytes!("../../../assets/fleet/sh029/source.vertices");
const MEMBERSHIP: &[u8] = include_bytes!("../../../assets/fleet/sh029/source-piece-membership.bin");

#[derive(Debug, Clone, PartialEq)]
pub struct OkapiHullSource {
    pieces: Arc<[SmoothPiece; OKAPI_PIECES]>,
}

impl OkapiHullSource {
    pub fn bundled() -> Result<Self, EnvelopeError> {
        Self::from_bytes(VERTICES, MEMBERSHIP)
    }

    /// Accepts only the calibrated SH029 encodings bundled for this hull.
    pub fn from_bytes(vertices: &[u8], membership: &[u8]) -> Result<Self, EnvelopeError> {
        if vertices != VERTICES || membership != MEMBERSHIP {
            return Err(EnvelopeError::ChangedSource);
        }
        Ok(Self {
            pieces: calibrated_pieces(
                vertices,
                membership,
                b"MSH029V1",
                DETAILED_VERTICES,
                NATIVE_VERTICES,
            )?,
        })
    }

    pub fn pieces(&self) -> &[SmoothPiece; OKAPI_PIECES] {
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
        source_sweep_clears(
            self.pieces.as_ref(),
            start,
            end,
            angular_travel,
            &[triangle],
        )
    }
}

#[cfg(test)]
mod tests;
