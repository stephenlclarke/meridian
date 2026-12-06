//! Live C01 broad-phase site survey. Source: NativeC01InquiryFixtureGeometry,
//! NativeC01InquiryFixturePlacementData and NativeC01InquiryProtectedPortPolicy
//! at a11fe169. A result describes this instant; it cannot publish a fixture.
use super::World;
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::station::FlightMode;

/// Coordinates of the first candidate whose padded envelope clears the current scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharterSurveySite {
    pub index: u8,
    pub frame: RigidPose,
    pub range_metres: f64,
    pub observed_tick: u64,
}

// Local source metres. The support and the three heads retain their actual closed bounds.
const PARTS: [(Vec3, Vec3); 4] = [
    (Vec3::new(0.0, 50.0, 2.0), Vec3::new(301.0, 51.0, 1.0)),
    (Vec3::new(-300.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
    (Vec3::new(0.0, 100.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
    (Vec3::new(300.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
];

fn envelope(orientation: Basis3) -> f64 {
    let mut bound = 0.0_f64;
    for (centre, half) in PARTS {
        for x in [-half.x, half.x] {
            for y in [-half.y, half.y] {
                for z in [-half.z, half.z] {
                    let p = orientation.apply(Vec3::new(centre.x + x, centre.y + y, centre.z + z));
                    bound = bound.max(((p.x.abs() + p.y.abs()).next_up() + p.z.abs()).next_up());
                }
            }
        }
    }
    (bound + 2000.0_f64.next_up()).next_up()
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    let delta = Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    delta.dot(delta).sqrt()
}

fn outside(a: Vec3, radius: f64, b: Vec3, other_radius: f64) -> bool {
    let separation = distance(a, b);
    separation.is_finite() && separation.next_down() > (radius + other_radius).next_up()
}

impl World {
    pub fn charter_survey_site(&self) -> Option<CharterSurveySite> {
        let mandate = self.charter_mandate()?;
        let identity = self.combat_identity()?;
        let navigation = self.snapshot().navigation?;
        if self.state.mode != FlightMode::Flight
            || self.is_paused()
            || self.medusa_preview_fit.is_some()
            || self.combat_snapshot()?.player.destroyed
            || navigation.travel.is_some()
            || mandate.host() != navigation.system
            || identity.owner != mandate.dock.owner().seed()
            || identity.hull != mandate.dock.ship().ordinal()
        {
            return None;
        }

        let data = self.station_data.as_ref()?;
        let station = self.state.station?;
        let frame = station.model_pose().ok()?;
        let port = station.entrance_frame(data.port()).ok()?;
        let outward = port.outward();
        let radius = envelope(frame.orientation);
        let [x, y, z] = self.state.position.map(f64::from);
        let player = Vec3::new(x, y, z);
        let celestial = self.celestial_snapshot()?;
        let mut occupied = vec![
            (player, data.player_clearance_radius()),
            (celestial.planet.position, celestial.planet.radius),
            (celestial.sun.position, celestial.sun.radius),
        ];
        if let Some(belt) = self.mining_belt_snapshot() {
            occupied.extend(belt.bodies.map(|b| (b.position, b.bounding_radius())));
            for ore in belt.pending_ore {
                let radius = ore
                    .vertices()
                    .into_iter()
                    .map(|p| distance(p, ore.position))
                    .fold(0.0, f64::max);
                occupied.push((ore.position, radius));
            }
        }
        if let Some(beacons) = self.practice_snapshot().and_then(|p| p.beacons) {
            occupied.extend(
                beacons.map(|b| (b.pose.position, 3.0_f64.sqrt() * crate::PRACTICE_HALF_SIDE)),
            );
        }
        if let Some(mule) = self.mule_actor_snapshot() {
            let radius = mule
                .presentation()
                .pieces
                .iter()
                .map(|piece| {
                    piece
                        .source_points()
                        .iter()
                        .map(|p| p.dot(*p).sqrt())
                        .fold(0.0, f64::max)
                        + piece.rounding_metres()
                })
                .fold(0.0, f64::max);
            occupied.push((mule.actor().pose.position, radius));
        }
        let missile_radius = crate::MISSILE_VERTICES
            .iter()
            .map(|p| p.dot(*p).sqrt())
            .fold(0.0, f64::max);
        occupied.extend(
            self.missile_projectiles()
                .filter(|p| p.ended.is_none() && p.origin.owner.visit == identity.visit)
                .map(|p| (p.position, missile_radius)),
        );

        (0..64u8).find_map(|index| {
            let offset = 5000.0 * (1.0 + f64::from(index));
            let side = frame.orientation.x;
            let p = Vec3::new(
                frame.position.x + 20000.0 * outward.x + offset * side.x,
                frame.position.y + 20000.0 * outward.y + offset * side.y,
                frame.position.z + 20000.0 * outward.z + offset * side.z,
            );
            // The protected approach extends 10 km outward from the port. Strict
            // separation on that single axis proves exclusion of the whole port box.
            let port_position = port.position();
            let axial = Vec3::new(
                p.x - port_position.x,
                p.y - port_position.y,
                p.z - port_position.z,
            )
            .dot(outward);
            if axial.next_down() <= (10000.0 + radius).next_up()
                || !data.practice_sphere_clears_station(station, p, radius)
                || !self.traffic.player_motion_clear(
                    navigation.system,
                    p,
                    p,
                    radius + data.npc_geometry().player_clearance_radius(),
                )
                || !occupied
                    .iter()
                    .all(|&(center, other)| outside(p, radius, center, other))
            {
                return None;
            }
            Some(CharterSurveySite {
                index,
                frame: RigidPose {
                    position: p,
                    orientation: frame.orientation,
                },
                range_metres: distance(player, p),
                observed_tick: self.state.tick,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlightInput;

    #[test]
    fn c01_charter_site_uses_live_host_and_player_and_never_credits_observation() {
        let mut world = World::new_commander(925).unwrap_or_else(|e| panic!("commander: {e:?}"));
        assert!(world.charter_survey_site().is_none());
        let review = world
            .review_charter_inquiry()
            .unwrap_or_else(|e| panic!("desk: {e:?}"));
        world
            .confirm_charter_inquiry(review, |_| Ok(()))
            .unwrap_or_else(|e| panic!("accept: {e:?}"));
        let clues = world.unwritten_route_clue_progress();
        assert!(world.charter_survey_site().is_none());
        world
            .request_launch(world.snapshot().tick)
            .unwrap_or_else(|e| panic!("launch: {e:?}"));
        assert!(world.charter_survey_site().is_none());
        world
            .step(FlightInput::default())
            .unwrap_or_else(|e| panic!("flight: {e:?}"));
        let before = world
            .save_bytes()
            .unwrap_or_else(|e| panic!("opening save: {e:?}"));
        let site = world
            .charter_survey_site()
            .unwrap_or_else(|| panic!("screened site"));
        let cold = World::from_save_bytes(&before).unwrap_or_else(|e| panic!("continue: {e:?}"));
        assert_eq!(Some(site), cold.charter_survey_site());
        assert_eq!(
            before,
            world
                .save_bytes()
                .unwrap_or_else(|e| panic!("read only: {e:?}"))
        );
        assert_eq!(site.observed_tick, world.snapshot().tick);
        assert_eq!(site.frame.position.z, 20_000.0);
        assert_eq!(site.frame.position.x, 5000.0 * f64::from(site.index + 1));
        // Move only the test player into the first screened volume. Re-evaluation
        // must choose a different candidate; the displayed position is not retained.
        let point = site.frame.position;
        world.state.position = [point.x as f32, point.y as f32, point.z as f32];
        let next = world
            .charter_survey_site()
            .unwrap_or_else(|| panic!("different site"));
        assert!(next.index > site.index);
        assert_eq!(clues, world.unwritten_route_clue_progress());
    }

    #[test]
    fn c01_charter_site_encloses_source_parts_and_refuses_touching_volumes() {
        // Furthest support corner is (301,101,3), L1 radius 405 m,
        // plus the separately specified 2 km exclusion margin.
        let radius = envelope(Basis3::IDENTITY);
        assert!(radius > 2405.0 && radius < 2_405.000_000_001);
        let zero = Vec3::new(0.0, 0.0, 0.0);
        assert!(!outside(zero, 100.0, Vec3::new(110.0, 0.0, 0.0), 10.0));
        assert!(outside(zero, 100.0, Vec3::new(111.0, 0.0, 0.0), 10.0));
    }
}
