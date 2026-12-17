//! Opt-in SH171 contact trial. This module grants no commander or hull authority.
use crate::{
    FlightInput, FlightStart, StationError, StepError,
    docking::{RigidPose, Vec3},
    mule::{EnvelopeRayContact, MULE_CLEARANCE_METRES, SmoothPiece, rounded_ray_contact},
};
use std::sync::{Arc, Weak};

const FIXTURE: &[u8] =
    include_bytes!("../../../../integration/sh171-contact-trial/adapter-trial.bin");
const FIXTURE_FNV: u64 = 0xec16_dcf2_22ac_8858;
pub const GEOMETRY_SHA256: &str =
    "432e703c435b25ad13a6430a647c8c0d7995935d23c0cc469d202af579db2261";
pub const PIECES: usize = 70;
pub const BANK_CAPACITY: u16 = 300;
pub(crate) const MAX_SPEED: f32 = 50.3;
const ACCELERATION: f32 = 18.0;
const PROBE_MOVEMENT_SCALE: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    Corner,
    Carapace,
    Dot,
    Gap,
    Crown(u8),
    Dock,
    DockOffset,
    DockLip,
    DockOutside,
}

impl Scenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::Corner => "PROPULSION CORNER",
            Self::Carapace => "CARAPACE",
            Self::Dot => "REAR DOT",
            Self::Gap => "REAR DOT GAP",
            Self::Crown(1) => "CROWN SOUTHWEST",
            Self::Crown(2) => "CROWN NORTHWEST",
            Self::Crown(3) => "CROWN SOUTHEAST",
            Self::Crown(_) => "CROWN NORTHEAST",
            Self::Dock => "SH028 ALIGNED",
            Self::DockOffset => "SH028 OFFSET",
            Self::DockLip => "SH028 LIP",
            Self::DockOutside => "SH028 OUTSIDE",
        }
    }

    pub(crate) fn dock_offset(self) -> Option<f64> {
        match self {
            Self::Dock => Some(0.0),
            Self::DockOffset => Some(25.0),
            Self::DockLip => Some(60.809_685),
            Self::DockOutside => Some(100.0),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Approaching,
    ProbeContact {
        distance_metres: f64,
        local_point: Vec3,
    },
    ProbeUncertain {
        lower_bound_metres: f64,
    },
    ProbeClear,
    Entered,
    StationContact,
    ObserverContact,
    EntryRefused,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Approaching => "APPROACHING",
            Self::ProbeContact { .. } => "CONTACT",
            Self::ProbeUncertain { .. } => "OCCLUDED / CONTACT UNCERTAIN",
            Self::ProbeClear => "PROBE CLEAR",
            Self::Entered => "ENTRY ACCEPTED",
            Self::StationContact => "STATION CONTACT",
            Self::ObserverContact => "SH025 CONTACT",
            Self::EntryRefused => "ENTRY REFUSED",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub scenario: Scenario,
    pub status: Status,
    pub actor: RigidPose,
    pub observer: RigidPose,
    pub camera: RigidPose,
    pub tick: u64,
    pub speed_units: f32,
    pub probe_distance_metres: Option<f64>,
    pub shield_banks: [u16; 2],
    pub(crate) pieces: Arc<[SmoothPiece; PIECES]>,
    pub(crate) scope: Weak<()>,
}

impl Frame {
    pub fn pieces(&self) -> &Arc<[SmoothPiece; PIECES]> {
        &self.pieces
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
    pub range: f64,
}

#[derive(Debug)]
pub(crate) struct Run {
    pub scenario: Scenario,
    pub pieces: Arc<[SmoothPiece; PIECES]>,
    pub ray: Option<Ray>,
    pub distance: f64,
    pub status: Status,
    pub banks: [u16; 2],
}

impl Run {
    pub fn load(scenario: Scenario) -> Result<Self, StationError> {
        let fingerprint = FIXTURE
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
            });
        if fingerprint != FIXTURE_FNV {
            return Err(StationError::InvalidMesh);
        }
        let mut bytes = FIXTURE;
        if &take::<8>(&mut bytes)? != b"MDU512T1" {
            return Err(StationError::InvalidMesh);
        }
        let _ = take::<32>(&mut bytes)?;
        if u32::from_le_bytes(take(&mut bytes)?) as usize != PIECES {
            return Err(StationError::InvalidMesh);
        }
        let mut pieces = Vec::with_capacity(PIECES);
        for _ in 0..PIECES {
            let count = u32::from_le_bytes(take(&mut bytes)?);
            if !(4..=8).contains(&count) {
                return Err(StationError::InvalidMesh);
            }
            let points = (0..count)
                .map(|_| vec3(&mut bytes))
                .collect::<Result<Vec<_>, _>>()?;
            pieces.push(
                SmoothPiece::new(points, MULE_CLEARANCE_METRES)
                    .map_err(|_| StationError::InvalidMesh)?,
            );
        }
        let index = match scenario {
            Scenario::Corner => Some(4),
            Scenario::Carapace => Some(5),
            Scenario::Dot => Some(6),
            Scenario::Gap => Some(7),
            Scenario::Crown(n @ 1..=4) => Some(usize::from(n - 1)),
            Scenario::Crown(_) => return Err(StationError::InvalidPose),
            _ => None,
        };
        let mut ray = None;
        for i in 0..8 {
            let point = vec3(&mut bytes)?;
            let candidate = if i < 4 {
                Ray {
                    origin: Vec3::new(point.x, point.y, -3.741_012_195),
                    direction: Vec3::new(0.0, 0.0, 1.0),
                    range: 1.628_365_854,
                }
            } else {
                Ray {
                    origin: point,
                    direction: vec3(&mut bytes)?,
                    range: f64::from_le_bytes(take(&mut bytes)?),
                }
            };
            if index == Some(i) {
                ray = Some(candidate);
            }
        }
        if !bytes.is_empty() {
            return Err(StationError::InvalidMesh);
        }
        Ok(Self {
            scenario,
            pieces: Arc::new(pieces.try_into().map_err(|_| StationError::InvalidMesh)?),
            ray,
            distance: 0.0,
            status: Status::Approaching,
            banks: [BANK_CAPACITY; 2],
        })
    }

    pub fn advance_probe(&mut self, speed: f32) -> Result<(), StepError> {
        let Some(ray) = self.ray else {
            return Err(StepError::InvalidMode);
        };
        let delta = f64::from(speed * crate::FIXED_DELTA_SECONDS) * PROBE_MOVEMENT_SCALE;
        let end = (self.distance + delta).min(ray.range);
        let contact = rounded_ray_contact(
            self.pieces.as_ref(),
            RigidPose {
                position: Vec3::new(0.0, 0.0, 0.0),
                orientation: crate::docking::Basis3::IDENTITY,
            },
            shift(ray.origin, ray.direction, self.distance),
            ray.direction,
            end - self.distance,
        )
        .map_err(|_| StepError::InvalidMode)?;
        match contact {
            EnvelopeRayContact::Clear => {
                self.distance = end;
                if end == ray.range {
                    self.status = Status::ProbeClear;
                }
            }
            EnvelopeRayContact::Surface { distance, point } => {
                self.distance += distance;
                self.status = Status::ProbeContact {
                    distance_metres: self.distance,
                    local_point: point,
                };
            }
            EnvelopeRayContact::Uncertain { lower_bound } => {
                self.distance += lower_bound;
                self.status = Status::ProbeUncertain {
                    lower_bound_metres: self.distance,
                };
            }
        }
        Ok(())
    }
}

pub(crate) fn next_speed(speed: f32, input: FlightInput) -> f32 {
    let throttle = if input.brake { -1.0 } else { input.throttle };
    (speed + ACCELERATION * throttle * crate::FIXED_DELTA_SECONDS).clamp(0.0, MAX_SPEED)
}

pub(crate) fn shift(origin: Vec3, direction: Vec3, distance: f64) -> Vec3 {
    Vec3::new(
        origin.x + direction.x * distance,
        origin.y + direction.y * distance,
        origin.z + direction.z * distance,
    )
}

pub(crate) fn observer(position: Vec3, aim: Vec3) -> FlightStart {
    let dx = aim.x - position.x;
    let dy = aim.y - position.y;
    let dz = aim.z - position.z;
    let (sy, cy) = (dx.atan2(dz) * 0.5).sin_cos();
    let (sp, cp) = (-dy.atan2(dx.hypot(dz)) * 0.5).sin_cos();
    FlightStart {
        position: [position.x as f32, position.y as f32, position.z as f32],
        orientation: [
            (cy * sp) as f32,
            (sy * cp) as f32,
            (-sy * sp) as f32,
            (cy * cp) as f32,
        ],
        speed: 0.0,
    }
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], StationError> {
    let (head, tail) = bytes
        .split_first_chunk::<N>()
        .ok_or(StationError::InvalidMesh)?;
    *bytes = tail;
    Ok(*head)
}

fn vec3(bytes: &mut &[u8]) -> Result<Vec3, StationError> {
    Ok(Vec3::new(
        f64::from_le_bytes(take(bytes)?),
        f64::from_le_bytes(take(bytes)?),
        f64::from_le_bytes(take(bytes)?),
    ))
}
