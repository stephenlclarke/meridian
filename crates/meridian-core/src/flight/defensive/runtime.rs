use super::{
    DefensiveFailure, FlightMode, SystemId, World, geometry::Reading, practice, progress::Sample,
};
use crate::{
    docking::{RigidPose, Vec3},
    flight::{DISTANCE_PER_SPEED_UNIT, FlightView, PracticeBeaconSnapshot, flight_pose},
    traffic::NpcPhase,
};

struct Region {
    centre: RigidPose,
    margin: f64,
}

impl Region {
    fn local(&self, point: Vec3) -> Vec3 {
        self.centre
            .orientation
            .inverse_coordinates(point.subtract(self.centre.position))
    }
    fn sphere_clear(&self, point: Vec3, radius: f64) -> bool {
        let p = self.local(point);
        let m = self.margin;
        let nearest = Vec3::new(
            p.x.clamp(-250.0 - m, 250.0 + m),
            p.y.clamp(-150.0 - m, 150.0 + m),
            p.z.clamp(-1450.0 - m, -450.0 + m),
        );
        p.finite()
            && radius.is_finite()
            && radius > 0.0
            && p.length() > practice::VOLUME_RADIUS + m + radius
            && p.subtract(nearest).length() > radius
    }
    fn ore_clear(&self, ore: crate::mining::OreSnapshot) -> bool {
        self.mesh_clear(ore.vertices().into_iter())
    }
    fn mesh_clear(&self, vertices: impl Iterator<Item = Vec3>) -> bool {
        let inf = f64::INFINITY;
        let mut low = Vec3::new(inf, inf, inf);
        let mut high = Vec3::new(-inf, -inf, -inf);
        for vertex in vertices {
            let p = self.local(vertex);
            if !p.finite() {
                return false;
            }
            low = Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
            high = Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
        }
        if !low.finite() {
            return false;
        }
        let nearest = Vec3::new(
            0.0_f64.clamp(low.x, high.x),
            0.0_f64.clamp(low.y, high.y),
            0.0_f64.clamp(low.z, high.z),
        );
        let m = self.margin;
        nearest.length() > practice::VOLUME_RADIUS + m
            && (high.x < -250.0 - m
                || low.x > 250.0 + m
                || high.y < -150.0 - m
                || low.y > 150.0 + m
                || high.z < -1450.0 - m
                || low.z > -450.0 + m)
    }
}

impl World {
    fn defensive_course_clear(&self, frame: RigidPose, radius: f64) -> bool {
        let region = Region {
            centre: practice::geometry::beacon_pose(frame, 1),
            margin: radius + 64.0,
        };
        let Some(data) = self.station_data.as_ref() else {
            return false;
        };
        let Some(station_pose) = self.state.station.and_then(|s| s.model_pose().ok()) else {
            return false;
        };
        let Some(sky) = self.celestial_snapshot() else {
            return false;
        };
        if !region.sphere_clear(sky.planet.position, sky.planet.radius)
            || !region.sphere_clear(sky.sun.position, 4.0 * sky.sun.radius)
            || !region.mesh_clear(data.practice_station_vertices(station_pose))
        {
            return false;
        }
        if let Some(traffic) = self.traffic_snapshot()
            && traffic
                .actors
                .iter()
                .filter(|a| a.energy_hundredths > 0 && a.phase != NpcPhase::Complete)
                .any(|a| {
                    a.id.geometry(data)
                        .is_none_or(|h| !region.mesh_clear(h.practice_npc_vertices(a.pose)))
                })
        {
            return false;
        }
        if let Some(belt) = self.mining_belt_snapshot() {
            if belt
                .bodies
                .iter()
                .any(|b| !region.mesh_clear(b.vertices.into_iter()))
            {
                return false;
            }
            if belt.physical_ore.iter().any(|&ore| !region.ore_clear(ore)) {
                return false;
            }
        }
        self.missile_projectiles()
            .filter(|p| p.ended.is_none())
            .all(|p| {
                region.mesh_clear(
                    super::super::MISSILE_VERTICES
                        .into_iter()
                        .map(|v| p.position.add(p.origin.orientation.apply(v))),
                )
            })
    }
    fn defensive_sample(&self) -> Option<Sample> {
        let a = self.defensive.active()?;
        if a.failure.is_some() || a.verified() || self.state.mode != FlightMode::Flight {
            return None;
        }
        let (_, source) = a.course?;
        let frame = source.pose()?;
        let centre = practice::geometry::beacon_pose(frame, 1);
        let pose = flight_pose(self.state.position, self.state.orientation)?;
        let direction = frame.orientation.inverse_coordinates(pose.orientation.z);
        let reading = Reading {
            tick: self.state.tick,
            position: frame
                .orientation
                .inverse_coordinates(pose.position.subtract(centre.position)),
            velocity: direction
                .scale(f64::from(self.state.speed) * f64::from(DISTANCE_PER_SPEED_UNIT)),
            forward: direction,
        };
        let nav = self.snapshot().navigation?;
        let manual = self.targeting_is_manual_for_practice()
            && !self.auto_docking_active()
            && !self.emp.electrical_disabled()
            && nav.travel.is_none();
        let clear = self.defensive_course_clear(frame, a.radius);
        let centre_visible = clear
            && self.flight_view() == FlightView::Front
            && reading.acquisition()
            && self.defensive_centre_visible(frame, pose, centre);
        Some(Sample {
            reading,
            manual,
            clear,
            centre_visible,
        })
    }
    fn defensive_centre_visible(
        &self,
        frame: RigidPose,
        pose: RigidPose,
        centre: RigidPose,
    ) -> bool {
        let to = centre.position.subtract(pose.position);
        let length = to.length();
        if length <= 1e-9 {
            return false;
        }
        let ray = RigidPose {
            position: pose.position,
            orientation: crate::docking::Basis3 {
                z: to.scale(1.0 / length),
                ..pose.orientation
            },
        };
        let Some(data) = self.station_data.as_ref() else {
            return false;
        };
        let limit = length + 6.0;
        let Ok(station) =
            data.beam_block_distance(data.station_pose(), ray.position, ray.orientation.z, limit)
        else {
            return false;
        };
        let Some((1, hit)) = practice::geometry::nearest_segment(frame, ray, limit, station) else {
            return false;
        };
        self.traffic_beam_contact(ray, hit).is_none() && self.nearest_missile(ray, hit).is_none()
    }
    pub(in crate::flight) fn defensive_before_step(&self) -> Option<Sample> {
        self.defensive_sample()
    }
    pub(in crate::flight) fn defensive_launched(&mut self) {
        if let Some(a) = self.defensive.active_mut()
            && a.launch.is_none()
        {
            a.launch = Some(self.state.tick);
        }
    }
    pub(in crate::flight) fn defensive_ordinary_impact(
        &mut self,
        hit: super::super::OrdinaryImpact,
    ) {
        if let Some(a) = self.defensive.active_mut()
            && !a.verified()
            && hit.attacker.owner == a.dock.owner().seed()
            && hit.attacker.hull == a.dock.ship().ordinal()
            && hit.attacker.system == a.dock.system()
            && a.dock.visit().checked_add(1) == Some(hit.attacker.visit)
        {
            a.impact = Some(hit);
            a.fail(DefensiveFailure::OrdinaryHit, hit.tick);
        }
    }

    pub(in crate::flight) fn defensive_failure(&mut self, reason: DefensiveFailure) {
        if let Some(a) = self.defensive.active_mut() {
            a.fail(reason, self.state.tick);
        }
    }
    pub(in crate::flight) fn interrupt_defensive_observation(&mut self) {
        if let Some(a) = self.defensive.active_mut() {
            a.progress.reset_window();
        }
    }
    pub(in crate::flight) fn advance_defensive(&mut self, before: Option<Sample>) {
        let Some(a) = self.defensive.active() else {
            return;
        };
        if a.failure.is_some() || a.verified() || a.launch.is_none() {
            return;
        }
        let expected = a.dock.visit().checked_add(1);
        let current = self.snapshot().navigation;
        if current.is_none_or(|n| n.system != SystemId::AVENOR || Some(n.visit) != expected)
            || self.state.mode == FlightMode::Docked
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            self.defensive_failure(DefensiveFailure::Interrupted);
            return;
        }
        if self.state.motion_refusal.is_some() {
            self.defensive_failure(DefensiveFailure::Collision);
            return;
        }
        if self.state.mode != FlightMode::Flight {
            return;
        }
        if a.course.is_none() {
            if self
                .practice
                .is_some_and(practice::Practice::has_live_beacons)
            {
                return;
            }
            let source = practice::RecordedPose::from_snapshot(self.state);
            let Some(frame) = source.pose() else {
                return;
            };
            if !self.station_data.as_ref().is_some_and(|data| {
                practice::geometry::range_clear(data, data.station_pose(), frame)
            }) || !self.defensive_course_clear(frame, a.radius)
            {
                return;
            }
            if let Some(a) = self.defensive.active_mut() {
                a.course = Some((self.state.tick, source));
            }
        }
        let centre = self
            .defensive
            .active()
            .and_then(|a| a.course?.1.pose())
            .map(|frame| practice::geometry::beacon_pose(frame, 1));
        let after = self.defensive_sample();
        if let Some(a) = self.defensive.active_mut() {
            if let Some((after, centre)) = after.zip(centre) {
                if let Some(near) = a.progress.observe(before, after, a.radius, centre) {
                    a.near_pass = Some(near);
                    a.fail(DefensiveFailure::NearPass, self.state.tick);
                }
            } else {
                a.progress.reset_window();
            }
        }
    }
    pub fn defensive_instruments(&self) -> Option<(Vec3, f64)> {
        let a = self.defensive.active()?;
        let centre = practice::geometry::beacon_pose(a.course?.1.pose()?, 1);
        let pose = flight_pose(self.state.position, self.state.orientation)?;
        Some((
            centre
                .orientation
                .inverse_coordinates(pose.position.subtract(centre.position)),
            f64::from(self.state.speed) * f64::from(DISTANCE_PER_SPEED_UNIT),
        ))
    }
    /// The cockpit and renderer share these poses. Only T02 beacons admit gunnery locks.
    pub fn visible_practice_beacons(&self) -> Option<[PracticeBeaconSnapshot; 3]> {
        self.practice_snapshot()
            .and_then(|p| p.beacons)
            .or_else(|| self.defensive_beacons())
    }
    pub fn defensive_beacons(&self) -> Option<[PracticeBeaconSnapshot; 3]> {
        let a = self.defensive.active()?;
        if a.failure.is_some() || a.verified() {
            return None;
        }
        let frame = a.course?.1.pose()?;
        Some(std::array::from_fn(|i| {
            practice::inert_beacon(a.dock, frame, i)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn released_ore_uses_its_world_vertices_once_in_the_course_frame() {
        let centre = Vec3::new(4000.0, 0.0, 8000.0);
        let region = Region {
            centre: RigidPose {
                position: centre,
                orientation: crate::docking::Basis3::IDENTITY,
            },
            margin: 73.0 + 64.0,
        };
        let mut ore = crate::flight::mining::tests::earn_ore_fragment();
        ore.position = centre;
        assert!(!region.ore_clear(ore));
        ore.position = centre.scale(0.5);
        assert!(region.ore_clear(ore));
    }
}
