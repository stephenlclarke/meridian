use super::{FlightMode, World, flight_pose, forward, persistence, solar};
use crate::{celestial::Snapshot, docking::Vec3, station::remote_utility, traffic};

// Original local travel distance and mass lock, pinned in docs/WORLD-NAVIGATION.md.
const JUMP_DISTANCE: f32 = 3000.0;
const ACTOR_LOCK_RADIUS: f64 = 600.0;

pub(super) fn destination(position: [f32; 3], orientation: [f32; 4]) -> [f32; 3] {
    let nose = forward(orientation);
    std::array::from_fn(|axis| position[axis] + nose[axis] * JUMP_DISTANCE)
}

pub(super) fn within_actor_lock(before: Vec3, after: Vec3, center: Vec3) -> bool {
    traffic::segment_distance(before, after, center) <= ACTOR_LOCK_RADIUS
}

pub(super) fn traffic_mass_locked(
    scene: &traffic::MissileScene,
    before: Vec3,
    after: Vec3,
) -> bool {
    scene.bodies.iter().any(|body| {
        body.phase != traffic::NpcPhase::Destroyed
            && within_actor_lock(before, after, body.pose.position)
    })
}

pub(super) fn gravity_clear(
    scene: &Snapshot,
    before: [f32; 3],
    after: [f32; 3],
    hull_radius: f64,
) -> bool {
    [scene.sun, scene.planet]
        .into_iter()
        .all(|body| !body.blocks_motion(before, after, body.radius * 3.0 + hull_radius))
}

impl World {
    /// Move 3 km along the ship's nose without changing system, fuel or selected view.
    pub fn request_local_jump(&mut self, expected_tick: u64) -> Result<(), &'static str> {
        if expected_tick != self.state.tick {
            return Err("Local jump command expired");
        }
        let Some(navigation) = self.snapshot().navigation else {
            return Err("An owned commander is required for a local jump");
        };
        if self.is_paused()
            || self.state.mode != FlightMode::Flight
            || navigation.travel.is_some()
            || self.emp.electrical_disabled()
            || self
                .combat_snapshot()
                .is_some_and(|state| state.player.destroyed)
        {
            return Err("Local jump requires clear, active flight");
        }
        if self.defensive.beacons_live() {
            return Err("Finish or close the defensive flight course before jumping");
        }
        let data = self
            .station_data
            .as_ref()
            .ok_or("Local geometry unavailable")?;
        let station = self
            .state
            .station
            .ok_or("Local station position unavailable")?;
        let scene = self
            .celestial_snapshot()
            .ok_or("Local gravity data unavailable")?;
        let mut next = self.state;
        next.position = destination(next.position, next.orientation);
        if next.position == self.state.position || !next.position.into_iter().all(f32::is_finite) {
            return Err("No valid local jump destination");
        }
        let before = flight_pose(self.state.position, self.state.orientation)
            .ok_or("Invalid flight pose")?;
        let after =
            flight_pose(next.position, next.orientation).ok_or("Invalid jump destination")?;
        let utility = self.current_utility_present();
        let locked = |center| within_actor_lock(before.position, after.position, center);
        if !gravity_clear(
            &scene,
            self.state.position,
            next.position,
            data.player_radius(),
        ) {
            return Err("Local jump mass locked by a gravity well");
        }
        if locked(station.pose.position) || (utility && locked(remote_utility::OFFSET)) {
            return Err("Local jump mass locked by a station");
        }
        let traffic = self.traffic.missile_scene(
            navigation.system,
            self.state.tick,
            traffic::SceneStage::Command(self.combat.emissions),
        );
        if traffic_mass_locked(&traffic, before.position, after.position)
            || self
                .active_renas_mule()
                .is_some_and(|mule| locked(mule.pose().position))
            || self
                .wayfarer_ark_pose()
                .is_some_and(|pose| locked(pose.position))
            || self
                .warrant_actor()
                .is_some_and(|actor| locked(actor.pose.position))
        {
            return Err("Local jump mass locked by a ship");
        }
        next.tick = next.tick.checked_add(1).ok_or("Flight clock exhausted")?;
        next.motion_refusal = None;
        if self
            .actor_motion_refusal(data, next.tick, before, after, 0.0)
            .is_some()
            || !matches!(
                data.station_contact(utility, before, after, 0.0, 0.0, 0.0),
                Ok(remote_utility::Contact::Clear)
            )
        {
            return Err("Local jump path obstructed");
        }
        let clock = self
            .combat
            .physical_tick()
            .checked_add(1)
            .ok_or("Flight clock exhausted")?;
        if !solar::local_jump_in_travel_envelope(self, navigation.visit, clock, next.position)
            || persistence::validate_flight(self, &next).is_err()
        {
            return Err("Local jump is not ready. Allow the drive time to recover");
        }
        let isolation = self.isolation_sample().map(|(owner, _)| (owner, None));
        self.publish_step(next, Some(solar::Motion::LocalJump))
            .map_err(|_| "Local jump could not be committed")?;
        self.cancel_targeting();
        self.cancel_auto_docking();
        self.advance_selected_work();
        self.advance_feeders(isolation);
        self.interrupt_charter_observation("Trial interrupted by a local jump.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlightInput;

    #[test]
    fn local_jump_preserves_visit_fuel_velocity_and_cold_position() {
        let mut world = World::new_commander(92012).unwrap_or_else(|error| panic!("{error}"));
        assert!(world.request_local_jump(0).is_err());
        world
            .request_launch(0)
            .unwrap_or_else(|error| panic!("{error}"));
        while world.snapshot().mode == FlightMode::Launching {
            world
                .step(FlightInput::default())
                .unwrap_or_else(|error| panic!("{error}"));
        }
        let pitch_rate = world.flight_dynamics().flight_rates().2;
        let turn_ticks = (core::f32::consts::FRAC_PI_2
            / (pitch_rate * super::super::FIXED_DELTA_SECONDS))
            .ceil() as u16;
        for _ in 0..turn_ticks {
            world
                .step(FlightInput {
                    pitch: 1.0,
                    ..FlightInput::default()
                })
                .unwrap_or_else(|error| panic!("{error}"));
        }
        let mut refusal = "launch in progress";
        let jumped = (0..1200)
            .find_map(|_| {
                world
                    .step(FlightInput {
                        throttle: 0.12,
                        ..FlightInput::default()
                    })
                    .unwrap_or_else(|error| panic!("{error}"));
                let before = world.snapshot();
                match world.request_local_jump(before.tick) {
                    Ok(()) => Some(before),
                    Err(error) => {
                        refusal = error;
                        assert_eq!(world.snapshot(), before);
                        None
                    }
                }
            })
            .unwrap_or_else(|| panic!("no clear 3 km jump after launch: {refusal}"));
        let after = world.snapshot();
        assert_eq!(
            after.position,
            destination(jumped.position, jumped.orientation)
        );
        assert_eq!(after.orientation, jumped.orientation);
        assert_eq!(after.speed, jumped.speed);
        assert_eq!(after.navigation, jumped.navigation);
        assert_eq!(after.tick, jumped.tick + 1);
        assert!(world.request_local_jump(jumped.tick).is_err());
        assert_eq!(world.snapshot(), after);
        let saved = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
        let restored = World::from_save_bytes(&saved).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(restored.snapshot(), after);
    }

    #[test]
    fn local_jump_clearance_covers_the_path_between_safe_endpoints() {
        assert!(within_actor_lock(
            Vec3::new(0.0, 0.0, -1500.0),
            Vec3::new(0.0, 0.0, 1500.0),
            Vec3::new(0.0, 0.0, 0.0),
        ));
        assert!(!within_actor_lock(
            Vec3::new(0.0, 0.0, -1500.0),
            Vec3::new(0.0, 0.0, 1500.0),
            Vec3::new(601.0, 0.0, 0.0),
        ));
    }
}
