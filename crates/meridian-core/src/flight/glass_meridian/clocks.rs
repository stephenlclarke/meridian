//! Original Renas clock sources and their two independent reservation lineages.
pub(in crate::flight) mod impacts;
pub(in crate::flight) mod readings;
mod sight;
use super::{Permission, World};
use crate::docking::{RigidPose, Vec3};
use crate::navigation::SystemId;
use crate::orbital_observation::marker_surface_distance_up_to;
use crate::{CombatIdentity, FlightMode};

const LOCAL_BUBBLE: f64 = 40_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockLineage {
    Clinic,
    Freight,
}

impl ClockLineage {
    fn decode(value: u8) -> Result<Self, crate::save::SaveError> {
        match value {
            0 => Ok(Self::Clinic),
            1 => Ok(Self::Freight),
            _ => Err(crate::save::SaveError::InvalidEncoding),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Clinic => "sedan-clock-a",
            Self::Freight => "sedan-clock-b",
        }
    }

    fn position(self) -> Vec3 {
        match self {
            Self::Clinic => Vec3::new(-5000.0, 0.0, 20000.0),
            Self::Freight => Vec3::new(5000.0, 0.0, 24000.0),
        }
    }

    fn contents(self, permission: Permission) -> u64 {
        match self {
            Self::Clinic => permission.case.clinic_prefix,
            Self::Freight => permission.case.freight_prefix,
        }
    }

    fn station_relative_pose(self, station: RigidPose) -> RigidPose {
        let offset = station.orientation.apply(self.position());
        RigidPose {
            position: Vec3::new(
                station.position.x + offset.x,
                station.position.y + offset.y,
                station.position.z + offset.z,
            ),
            orientation: station.orientation,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockId {
    pub lineage: ClockLineage,
    pub carrier: CombatIdentity,
    pub generation: u8,
    contents: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockBeacon {
    pub id: ClockId,
    pub pose: RigidPose,
}

impl World {
    pub fn glass_meridian_clocks(&self) -> Vec<ClockBeacon> {
        let Some(permission) = self.glass_meridian else {
            return Vec::new();
        };
        let Some(carrier) = self
            .combat_identity()
            .filter(|c| c.system == SystemId::RENAS && c.visit > permission.dock.visit())
        else {
            return Vec::new();
        };
        let Some(station) = self.state.station.and_then(|s| s.model_pose().ok()) else {
            return Vec::new();
        };
        if self.state.mode != FlightMode::Flight
            || self.combat_snapshot().is_none_or(|s| s.player.destroyed)
        {
            return Vec::new();
        }
        let player = self.state.position.map(f64::from);
        [ClockLineage::Clinic, ClockLineage::Freight]
            .into_iter()
            .filter_map(|lineage| {
                let pose = lineage.station_relative_pose(station);
                let p = pose.position;
                let range = (p.x - player[0])
                    .hypot(p.y - player[1])
                    .hypot(p.z - player[2]);
                (range <= LOCAL_BUBBLE).then_some(ClockBeacon {
                    id: ClockId {
                        lineage,
                        carrier,
                        generation: self.glass_hits.generation_at(
                            self,
                            lineage,
                            self.state.tick,
                            self.combat.emissions,
                        )?,
                        contents: lineage.contents(permission),
                    },
                    pose,
                })
            })
            .collect()
    }

    pub(in crate::flight) fn nearest_glass_clock(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(ClockBeacon, f64)> {
        self.glass_meridian_clocks()
            .into_iter()
            .filter_map(|clock| {
                marker_surface_distance_up_to(ray, clock.pose, limit).map(|d| (clock, d))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    }
}

#[cfg(test)]
mod tests;
