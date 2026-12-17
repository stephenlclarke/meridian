//! Live C01 broad-phase site survey. Source: NativeC01InquiryFixtureGeometry,
//! NativeC01InquiryFixturePlacementData and NativeC01InquiryProtectedPortPolicy
//! at a11fe169. A result describes this instant; it cannot publish a fixture.
use super::{World, apparatus::envelope};
use crate::docking::{RigidPose, Vec3};
use crate::station::FlightMode;

/// Coordinates of the first candidate whose padded envelope clears the current scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharterSurveySite {
    pub index: u8,
    pub frame: RigidPose,
    pub range_metres: f64,
    pub observed_tick: u64,
}

pub(super) fn distance(a: Vec3, b: Vec3) -> f64 {
    let delta = Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    delta.dot(delta).sqrt()
}

const ACTOR_CLEARANCE: f64 = 64.0;

fn outside(a: Vec3, radius: f64, b: Vec3, other_radius: f64) -> bool {
    let separation = distance(a, b);
    separation.is_finite() && separation.next_down() > (radius + other_radius).next_up()
}

pub(super) fn candidate_frame(station: RigidPose, outward: Vec3, index: u8) -> RigidPose {
    let offset = 5000.0 * (1.0 + f64::from(index));
    let side = station.orientation.x;
    RigidPose {
        position: Vec3::new(
            station.position.x + 20000.0 * outward.x + offset * side.x,
            station.position.y + 20000.0 * outward.y + offset * side.y,
            station.position.z + 20000.0 * outward.z + offset * side.z,
        ),
        orientation: station.orientation,
    }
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

        let traffic = self.traffic.missile_scene(
            identity.system,
            self.state.tick,
            crate::traffic::SceneStage::Command(self.combat.emissions),
        );
        self.charter_site_at(
            identity.visit,
            self.combat.physical_tick(),
            self.state.position,
            &traffic,
        )
    }

    pub(super) fn charter_site_at(
        &self,
        visit: u64,
        physical_tick: u64,
        position: [f32; 3],
        traffic: &crate::traffic::MissileScene,
    ) -> Option<CharterSurveySite> {
        let data = self.station_at_visit(visit)?;
        let station = data.station_pose();
        let frame = station.model_pose().ok()?;
        let port = station.entrance_frame(data.port()).ok()?;
        let outward = port.outward();
        let radius = envelope(frame.orientation)?;
        let [x, y, z] = position.map(f64::from);
        let player = Vec3::new(x, y, z);
        let system = self
            .navigation_catalogue
            .as_ref()?
            .system(traffic.system)
            .ok()?;
        let celestial =
            crate::celestial::scene(system, visit, traffic.world_tick, station.pose.position);
        let mut occupied = vec![(player, data.player_clearance_radius())];
        if self.mining.enabled() && crate::mining::belt_destination(traffic.system).is_some() {
            occupied.extend(
                self.mining
                    .bodies()
                    .map(|b| (b.position, b.bounding_radius())),
            );
            for ore in self
                .mining
                .physical_ore_at(traffic.world_tick, physical_tick, visit)
            {
                let radius = ore
                    .vertices()
                    .into_iter()
                    .map(|p| distance(p, ore.position))
                    .fold(0.0, f64::max);
                occupied.push((ore.position, radius));
            }
        }
        if let Some(beacons) = self.practice_bodies_at(visit, traffic.world_tick) {
            occupied
                .extend(beacons.map(|b| (b.position, 3.0_f64.sqrt() * crate::PRACTICE_HALF_SIDE)));
        }
        if let Some(mule) = self
            .historic_renas_mule_collider(traffic.system, visit)
            .ok()?
        {
            occupied.push(mule.bounding_sphere());
        }
        let missile_radius = crate::MISSILE_VERTICES
            .iter()
            .map(|p| p.dot(*p).sqrt())
            .fold(0.0, f64::max);
        occupied.extend(
            self.missile_projectiles()
                .filter(|p| {
                    p.origin.owner.visit == visit
                        && p.origin.launched_tick <= traffic.world_tick
                        && matches!(traffic.stage, crate::traffic::SceneStage::Command(count) if p.origin.emission <= count)
                        && (p.ended.is_none() || p.last_tick >= traffic.world_tick)
                })
                // The launch is retained even when a missile turns or ends after the
                // survey. Its total travel bounds every guided position at this tick.
                .map(|p| {
                    let age = physical_tick.saturating_sub(p.origin.physical_tick);
                    let travel = ((age as f64 + 1.0) * crate::MISSILE_SPEED / 60.0)
                        .min(crate::MISSILE_RANGE);
                    (p.origin.muzzle, missile_radius + travel + 1.0)
                }),
        );

        let start = u8::from(self.charter_mandate()?.source() == super::CharterSource::ConvoyWatch);
        (0..64u8).map(|n| (start + n) % 64).find_map(|index| {
            if self
                .other_charter
                .deployment
                .as_ref()
                .is_some_and(|d| d.occupied_site(traffic.system, physical_tick, index))
            {
                return None;
            }
            let site = candidate_frame(frame, outward, index);
            let p = site.position;
            // The protected approach extends 10 km outward from the port. Strict
            // separation on that single axis proves exclusion of the whole port box.
            let port_position = port.position();
            let axial = Vec3::new(
                p.x - port_position.x,
                p.y - port_position.y,
                p.z - port_position.z,
            )
            .dot(outward);
            if !outside(
                p,
                radius,
                celestial.sun.position,
                4.0 * celestial.sun.radius,
            ) || !outside(
                p,
                radius,
                celestial.planet.position,
                celestial.planet.radius,
            ) || axial.next_down() <= (10000.0 + radius).next_up()
                || !data.practice_sphere_clears_station(station, p, radius)
                || !traffic.player_motion_clear(
                    p,
                    p,
                    radius + ACTOR_CLEARANCE + data.npc_geometry().player_clearance_radius(),
                )
                || !occupied
                    .iter()
                    .all(|&(center, other)| outside(p, radius, center, other + ACTOR_CLEARANCE))
            {
                return None;
            }
            Some(CharterSurveySite {
                index,
                frame: site,
                range_metres: distance(player, p),
                observed_tick: traffic.world_tick,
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
        let radius =
            envelope(crate::docking::Basis3::IDENTITY).unwrap_or_else(|| panic!("closed geometry"));
        assert!(radius > 2405.0 && radius < 2_405.000_000_001);
        let zero = Vec3::new(0.0, 0.0, 0.0);
        assert!(!outside(zero, 100.0, Vec3::new(110.0, 0.0, 0.0), 10.0));
        assert!(outside(zero, 100.0, Vec3::new(111.0, 0.0, 0.0), 10.0));
    }
}
