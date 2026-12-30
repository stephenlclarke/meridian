//! A fitted Alien targeting computer directs one discharge at distinct visible hostiles.
use super::{FireError, FlightView, OrdinaryWeapon, PulseContact, PulseShot, World};
use crate::{
    docking::{RigidPose, Vec3},
    medusa_tuning::{ALIEN_TARGET_CONE_COSINE, ALIEN_TARGET_LIMIT},
};

pub(super) fn within_sight(mount: Vec3, direction: Vec3) -> bool {
    direction.finite()
        && (direction.length() - 1.0).abs() < 1e-8
        && mount.dot(direction) >= ALIEN_TARGET_CONE_COSINE
}

impl World {
    fn alien_rays(
        &self,
        mount: RigidPose,
        facing: FlightView,
    ) -> Vec<(RigidPose, PulseContact, f64)> {
        let Some(data) = self.station_data.as_ref() else {
            return Vec::new();
        };
        let mut rays: Vec<_> = self
            .traffic_snapshot()
            .into_iter()
            .flat_map(|traffic| traffic.actors)
            .filter(|ship| self.traffic.directed_fire_target(ship.id))
            .filter_map(|ship| {
                let hull = ship.id.geometry(data)?;
                if ship.pose.position.subtract(mount.position).length()
                    > super::PULSE_RANGE + hull.player_clearance_radius()
                {
                    return None;
                }
                hull.npc_aim_points(ship.pose).find_map(|point| {
                    let ray =
                        super::missiles::sight_ray(mount.position, point.subtract(mount.position))?;
                    if !within_sight(mount.orientation.z, ray.orientation.z) {
                        return None;
                    }
                    let (_, contact, distance) = self.pulse_scene_facing(ray, facing).ok()?;
                    matches!(contact, PulseContact::Npc { id, .. } if id == ship.id)
                        .then_some((ray, contact, distance))
                })
            })
            .collect();
        rays.sort_by(|left, right| left.2.total_cmp(&right.2));
        rays.truncate(ALIEN_TARGET_LIMIT);
        rays
    }

    pub(super) fn try_alien_volley(
        &mut self,
        fitted_item: u64,
        facing: FlightView,
        mount: RigidPose,
    ) -> Result<Option<PulseShot>, FireError> {
        if !self.has_fitted_alien_targeting()
            || self
                .practice
                .is_some_and(|practice| !practice.reception_is_terminal())
        {
            return Ok(None);
        }
        let shots = self.alien_rays(mount, facing);
        let Some((ray, contact, distance)) = shots.first().copied() else {
            return Ok(None);
        };
        let pulse = self
            .pulse
            .prepare_laser_discharge(OrdinaryWeapon::AlienLaser)?;
        let pose = super::damage::mounted_pose(self.state);
        let mut combat = self.combat;
        let mut damage = self.damage.clone();
        let mut traffic = self.traffic.clone();
        let mut missiles = self.missiles.clone();
        let make_shot = |ray: RigidPose, contact, distance| PulseShot {
            tick: self.state.tick,
            fitted_item_id: fitted_item,
            origin: ray.position,
            direction: ray.orientation.z,
            end: ray.position.add(ray.orientation.z.scale(distance)),
            contact,
            additional_ends: [None; 3],
        };
        let mut main_shot = make_shot(ray, contact, distance);
        for (index, (ray, contact, distance)) in shots.into_iter().enumerate() {
            let shot = make_shot(ray, contact, distance);
            let (next, emission) = combat.reserve_emission()?;
            combat = next;
            damage = damage.alien_directed(
                self.combat.physical_tick(),
                facing,
                self.state,
                index > 0,
            )?;
            traffic = self.prepare_traffic_pulse(&traffic, shot, emission, Some(pose))?;
            if index > 0 {
                main_shot.additional_ends[index - 1] = Some(shot.end);
            }
        }
        self.clear_missing_missile_lock(&mut missiles, &traffic, self.practice, pulse.alive());
        self.check_fire_combat_capacity(
            &traffic,
            &damage,
            &combat,
            &pulse,
            &missiles,
            self.practice,
        )
        .map_err(|_| FireError::SequenceExhausted)?;
        self.combat = combat;
        self.damage = damage;
        self.pulse = pulse;
        self.traffic = traffic;
        self.missiles = missiles;
        self.clear_isolation_arm();
        self.defensive_failure(super::DefensiveFailure::Discharge);
        Ok(Some(main_shot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::missiles::tests::{fly_axis, stop};
    use crate::flight::practice::tests::{aim_at, launch};
    use crate::traffic::{BeamSource, NpcPhase, Population};
    use crate::{FlightInput, XyzzyAction};

    fn expect<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
        value.unwrap_or_else(|error| panic!("{error:?}"))
    }

    #[test]
    fn alien_targeting_hits_an_off_axis_hunting_pirate_and_cold_replays_its_weapon() {
        let mut world = expect(World::new_commander(12001));
        let tick = world.snapshot().tick;
        let outfit = expect(world.review_xyzzy(XyzzyAction::MaximumMedusa, tick));
        expect(world.prepare_xyzzy(outfit, tick)).commit();
        expect(world.request_station_service(crate::station_services::Command::BuyFood, 0));
        launch(&mut world);
        stop(&mut world);
        fly_axis(&mut world, 0, -600.0, 10.0);

        let mut closest = f64::INFINITY;
        for _ in 0..24_000 {
            expect(world.step(FlightInput::default()));
            let Some(pirate) = world.traffic_snapshot().and_then(|scene| {
                scene.actors.into_iter().find(|npc| {
                    npc.population == Population::Pirate && npc.phase == NpcPhase::Hunting
                })
            }) else {
                continue;
            };
            let [x, y, z] = world.snapshot().position.map(f64::from);
            let player = Vec3::new(x, y, z);
            let toward = pirate.pose.position.subtract(player);
            closest = closest.min(toward.length());
            if toward.length() > 5_900.0 {
                continue;
            }
            let offset = Vec3::new(toward.z * 0.15, 0.0, -toward.x * 0.15);
            aim_at(&mut world, pirate.pose.position.add(offset));
            let flight = world.snapshot();
            let pose = super::super::flight_pose(flight.position, flight.orientation)
                .unwrap_or_else(|| panic!("physical flight pose"));
            let rays = world.alien_rays(pose, FlightView::Front);
            if rays.is_empty() || pose.orientation.z.dot(rays[0].0.orientation.z) > 0.999 {
                continue;
            }
            let before = world
                .flight_resources_snapshot()
                .unwrap_or_else(|| panic!("live resources"));
            let shot = expect(world.request_fire_selected_laser(flight.tick));
            assert!(matches!(shot.contact, PulseContact::Npc { id, .. } if id == pirate.id));
            assert_ne!(shot.direction, pose.orientation.z);
            let after = world
                .flight_resources_snapshot()
                .unwrap_or_else(|| panic!("live resources"));
            assert_eq!(after.energy_hundredths, before.energy_hundredths - 100);
            assert_eq!(
                after.cooldown_ticks,
                crate::medusa_tuning::ALIEN_LASER_COOLDOWN_TICKS
            );
            let cold = expect(World::from_save_bytes(&expect(world.save_bytes())));
            let beam = cold
                .traffic_snapshot()
                .and_then(|scene| scene.last_beam)
                .unwrap_or_else(|| panic!("retained contact"));
            assert!(
                matches!(beam.source, BeamSource::Player { item, .. } if item == shot.fitted_item_id)
            );
            assert_eq!(beam.weapon, OrdinaryWeapon::AlienLaser);
            assert_eq!(beam.victim, pirate.id);
            return;
        }
        panic!("no off-axis shot within the fitted targeting cone; closest range {closest}");
    }

    #[test]
    fn alien_sight_rejects_reverse_outside_and_non_unit_rays() {
        let forward = Vec3::new(0.0, 0.0, 1.0);
        for (degrees, visible) in [(0.0_f64, true), (29.9, true), (30.1, false), (180.0, false)] {
            let (x, z) = degrees.to_radians().sin_cos();
            assert_eq!(within_sight(forward, Vec3::new(x, 0.0, z)), visible);
        }
        assert!(!within_sight(forward, Vec3::new(0.0, 0.0, 2.0)));
    }
}
