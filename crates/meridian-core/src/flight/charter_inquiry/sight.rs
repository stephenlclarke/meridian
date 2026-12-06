//! Read the three physical receiver faces through the commander's current
//! forward sight. A single endpoint cannot credit the twelve-second dwell.
use super::{CharterApparatus, World};
use crate::{
    docking::{RigidPose, Vec3},
    flight::{FlightMode, flight_pose},
    mining::{ASTEROID_FACES, belt_destination},
    station::beam::triangle_distance,
};

// Source law c01-inquiry-apparatus-law-v1. A reference oscillator is
// installed at zero phase at birth. Fixed 60 Hz ticks give an exact period.
pub(super) const REFERENCE_PERIOD: u64 = 4 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharterReferencePulse {
    pub cycle: u64,
    pub ticks_since_pulse: u8,
}
impl CharterReferencePulse {
    fn at(age: u64) -> Self {
        Self {
            cycle: age / REFERENCE_PERIOD,
            ticks_since_pulse: (age % REFERENCE_PERIOD) as u8,
        }
    }
    pub fn just_emitted(self) -> bool {
        self.cycle > 0 && self.ticks_since_pulse == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharterReceiverReading {
    pub ordinal: u8,
    pub surface_metres: f64,
    pub aim_degrees: f64,
}

impl CharterApparatus {
    pub(super) fn receiver_along(self, ray: RigidPose) -> Option<CharterReceiverReading> {
        if super::placement::distance(ray.position, self.frame().position) > 1906.0 {
            return None;
        }
        let direction = ray.orientation.z;
        if direction.dot(self.frame().orientation.z) <= 0.0 {
            return None;
        }
        let mut nearest = None;
        for (member, face, corners) in self.local_faces() {
            let [a, b, c, d] = corners.map(|p| self.world_point(p));
            for [u, v, w] in [[a, b, c], [a, c, d]] {
                if let Some(range) = triangle_distance(ray.position, direction, u, v, w, 1500.0)
                    && nearest.is_none_or(|(prior, _, _, _)| range < prior)
                {
                    let center = Vec3::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0, (a.z + c.z) / 2.0);
                    nearest = Some((range, member, face, center));
                }
            }
        }
        let (surface_metres, member, face, center) = nearest?;
        if member == 0 || face != 0 || surface_metres < 250.0 {
            return None;
        }
        let delta = Vec3::new(
            center.x - ray.position.x,
            center.y - ray.position.y,
            center.z - ray.position.z,
        );
        let cosine = delta.dot(direction) / delta.dot(delta).sqrt();
        let aim_degrees = cosine.clamp(-1.0, 1.0).acos().to_degrees();
        (aim_degrees <= 2.0).then_some(CharterReceiverReading {
            ordinal: (member - 1) as u8,
            surface_metres,
            aim_degrees,
        })
    }
}

impl World {
    pub fn charter_reference_pulse(&self) -> Option<CharterReferencePulse> {
        self.charter_apparatus()?;
        Some(CharterReferencePulse::at(
            self.charter_inquiry.deployment.as_ref()?.age(self)?,
        ))
    }
    pub fn charter_receiver_reading(&self) -> Option<CharterReceiverReading> {
        if self.charter_inquiry.deployment.is_none()
            || self.flight_view() != crate::FlightView::Front
            || self.state.mode != FlightMode::Flight
            || self.is_paused()
            || self.medusa_preview_fit.is_some()
            || self.snapshot().navigation?.travel.is_some()
            || self.combat_snapshot()?.player.destroyed
        {
            return None;
        }
        let ray = flight_pose(self.state.position, self.state.orientation)?;
        let reading = self.charter_apparatus()?.receiver_along(ray)?;
        let limit = reading.surface_metres;
        // This read-only scene query includes the current station, solid traffic,
        // rocks, projectiles and practice beacons. It cannot commit a discharge.
        if self.pulse_scene(ray).ok()?.2 <= limit {
            return None;
        }
        let end = Vec3::new(
            ray.position.x + ray.orientation.z.x * limit,
            ray.position.y + ray.orientation.z.y * limit,
            ray.position.z + ray.orientation.z.z * limit,
        );
        if self.celestial_snapshot()?.blocks_motion(
            self.state.position,
            [end.x as f32, end.y as f32, end.z as f32],
            0.0,
        ) {
            return None;
        }
        if let Some(mule) = self.active_renas_mule()
            && mule
                .source()
                .ray_contact(mule.pose(), ray.position, ray.orientation.z, limit)
                .ok()?
                .lower_bound()
                .is_some()
        {
            return None;
        }
        if self.mining.enabled() && belt_destination(self.combat_identity()?.system).is_some() {
            for ore in self.mining.pending_ore(self.combat.physical_tick()) {
                let v = ore.vertices();
                if ASTEROID_FACES.into_iter().any(|[a, b, c]| {
                    triangle_distance(ray.position, ray.orientation.z, v[a], v[b], v[c], limit)
                        .is_some()
                }) {
                    return None;
                }
            }
        }
        Some(reading)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::docking::Basis3;

    fn ok<T, E: std::fmt::Debug>(v: Result<T, E>) -> T {
        v.unwrap_or_else(|e| panic!("{e:?}"))
    }
    fn brake(world: &mut World) {
        for _ in 0..400 {
            if world.snapshot().speed == 0.0 {
                return;
            }
            ok(world.step(crate::FlightInput {
                brake: true,
                ..crate::FlightInput::default()
            }));
        }
        panic!("ship did not stop");
    }
    pub(in crate::flight::charter_inquiry) fn reach_first_receiver() -> World {
        let mut world = ok(World::new_commander(936));
        let review = ok(world.review_charter_inquiry());
        ok(world.confirm_charter_inquiry(review, |_| Ok(())));
        ok(world.request_launch(world.snapshot().tick));
        ok(world.step(crate::FlightInput::default()));
        let fixture = world
            .charter_apparatus()
            .unwrap_or_else(|| panic!("fixture"));
        brake(&mut world);
        let target = fixture.world_point(Vec3::new(-300.0, 0.0, -1.0));
        crate::flight::practice::tests::aim_at(&mut world, target);
        for _ in 0..20000 {
            let snap = world.snapshot();
            let [x, y, z] = snap.position.map(f64::from);
            let dx = Vec3::new(target.x - x, target.y - y, target.z - z);
            if dx.dot(dx) < 1000.0 * 1000.0 {
                break;
            }
            ok(world.step(crate::FlightInput {
                throttle: if snap.speed < 12.0 { 1.0 } else { 0.0 },
                ..crate::FlightInput::default()
            }));
        }
        brake(&mut world);
        crate::flight::practice::tests::aim_at(&mut world, target);
        world
    }
    #[test]
    fn c01_charter_actual_launch_and_forward_approach_resolves_first_receiver_after_continue() {
        let world = reach_first_receiver();
        let clues = world.unwritten_route_clue_progress();
        let reading = world
            .charter_receiver_reading()
            .unwrap_or_else(|| panic!("receiver sight"));
        assert_eq!(reading.ordinal, 0);
        assert!((250.0..1500.0).contains(&reading.surface_metres));
        let bytes = ok(world.save_bytes());
        let cold = ok(World::from_save_bytes(&bytes));
        assert_eq!(cold.charter_receiver_reading(), Some(reading));
        assert_eq!(cold.unwritten_route_clue_progress(), clues);
    }

    #[test]
    fn c01_charter_accepted_exposure_observes_reference_period_and_resets_unfinished_on_continue() {
        let mut world = reach_first_receiver();
        let bytes = ok(world.save_bytes());
        world = ok(World::from_save_bytes(&bytes));
        let clues = world.unwritten_route_clue_progress();
        for _ in 0..720 {
            ok(world.step(crate::FlightInput::default()));
        }
        assert_eq!(world.charter_measured_receivers(), 1);
        let run = world
            .charter_reference_exposure()
            .unwrap_or_else(|| panic!("qualified dwell"));
        assert_eq!(
            (run.ordinal, run.qualified_ticks, run.measured_period_ticks),
            (0, 720, Some(240))
        );
        assert_eq!(
            run.last_pulse
                .zip(run.first_pulse)
                .map(|(last, first)| last - first),
            Some(480)
        );
        let tick = world.snapshot().tick;
        ok(world.request_pause(true, tick));
        assert_eq!(
            world.step(crate::FlightInput::default()),
            Err(crate::StepError::Paused)
        );
        assert_eq!(world.charter_reference_exposure(), Some(run));
        ok(world.request_pause(false, tick));
        let cold = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert!(cold.charter_reference_exposure().is_none());
        assert_eq!(cold.charter_measured_receivers(), 1);
        ok(world.request_flight_view(crate::FlightView::Rear, tick));
        ok(world.request_flight_view(crate::FlightView::Front, tick));
        assert!(world.charter_reference_exposure().is_none());
        ok(world.step(crate::FlightInput {
            yaw: 1.0,
            ..crate::FlightInput::default()
        }));
        assert!(world.charter_reference_exposure().is_none());
        assert_eq!(world.unwritten_route_clue_progress(), clues);
    }

    fn aim_receiver(world: &mut World, fixture: CharterApparatus, x: f64, y: f64) {
        let target = fixture.world_point(Vec3::new(x, y, -1.0));
        let (_, _, pitch_rate, yaw_rate, _) = world.player_hull_kind().flight_rates();
        for _ in 0..600 {
            let snapshot = world.snapshot();
            let pose = flight_pose(snapshot.position, snapshot.orientation)
                .unwrap_or_else(|| panic!("flight pose"));
            let aim = pose.orientation.inverse_coordinates(Vec3::new(
                target.x - pose.position.x,
                target.y - pose.position.y,
                target.z - pose.position.z,
            ));
            let yaw = aim.x.atan2(aim.z) as f32;
            let pitch = aim.y.atan2(aim.x.hypot(aim.z)) as f32;
            if yaw.abs().max(pitch.abs()) < 1e-5 {
                break;
            }
            ok(world.step(crate::FlightInput {
                pitch: (pitch * 60.0 / pitch_rate).clamp(-1.0, 1.0),
                yaw: (yaw * 60.0 / yaw_rate).clamp(-1.0, 1.0),
                ..crate::FlightInput::default()
            }));
        }
    }

    #[test]
    fn c01_charter_all_three_physical_receiver_observations_survive_continue_in_order() {
        let mut world = reach_first_receiver();
        let clues = world.unwritten_route_clue_progress();
        let fixture = world
            .charter_apparatus()
            .unwrap_or_else(|| panic!("fixture"));
        for (ordinal, (x, y)) in [(-300.0, 0.0), (0.0, 100.0), (300.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            aim_receiver(&mut world, fixture, x, y);
            assert_eq!(
                world
                    .charter_receiver_reading()
                    .map(|r| usize::from(r.ordinal)),
                Some(ordinal)
            );
            // Interrupt any dwell accumulated while aiming and start the full measurement cold.
            world = ok(World::from_save_bytes(&ok(world.save_bytes())));
            for _ in 0..719 {
                ok(world.step(crate::FlightInput::default()));
            }
            assert_eq!(world.charter_measured_receivers(), ordinal);
            ok(world.step(crate::FlightInput::default()));
            assert_eq!(world.charter_measured_receivers(), ordinal + 1);
            world = ok(World::from_save_bytes(&ok(world.save_bytes())));
            assert_eq!(world.charter_measured_receivers(), ordinal + 1);
            assert_eq!(world.unwritten_route_clue_progress(), clues);
        }
        assert!(
            world
                .turn_charter_repeater::<()>(true, |_| Err("write failure".into()))
                .is_err()
        );
        assert_eq!(
            world
                .charter_repeaters()
                .unwrap_or_else(|| panic!("installed repeaters"))[2]
                .requested_detent,
            0
        );
        ok(world.turn_charter_repeater(true, |_| Ok(())));
        ok(world.turn_charter_repeater(true, |_| Ok(())));
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        let head = world
            .charter_repeaters()
            .unwrap_or_else(|| panic!("installed repeaters"))[2];
        assert_eq!((head.applied_detent, head.requested_detent), (0, 2));
        loop {
            ok(world.step(crate::FlightInput::default()));
            if world
                .charter_reference_pulse()
                .unwrap_or_else(|| panic!("installed reference"))
                .just_emitted()
            {
                break;
            }
        }
        let head = world
            .charter_repeaters()
            .unwrap_or_else(|| panic!("installed repeaters"))[2];
        assert_eq!((head.applied_detent, head.output_phase_ticks), (2, 180));
        for _ in 0..59 {
            ok(world.step(crate::FlightInput::default()));
        }
        assert_eq!(
            world
                .charter_repeaters()
                .unwrap_or_else(|| panic!("installed repeaters"))[2]
                .output_cycle,
            head.output_cycle
        );
        ok(world.step(crate::FlightInput::default()));
        let pulse = world
            .charter_repeaters()
            .unwrap_or_else(|| panic!("installed repeaters"))[2];
        assert_eq!(
            (pulse.output_phase_ticks, pulse.output_cycle),
            (0, head.output_cycle + 1)
        );
        // The third channel is correct, the second remains uncalibrated.
        aim_receiver(&mut world, fixture, -300.0, 0.0);
        ok(world.arm_charter_trial());
        for _ in 0..970 {
            ok(world.step(crate::FlightInput::default()));
        }
        assert_eq!(world.charter_trial_progress(), Some(1));
        aim_receiver(&mut world, fixture, 0.0, 100.0);
        for _ in 0..970 {
            ok(world.step(crate::FlightInput::default()));
        }
        assert!(world.charter_trial_progress().is_none());
        assert!(!world.charter_trial_certified());
        ok(world.turn_charter_repeater(true, |_| Ok(())));
        for _ in 0..240 {
            ok(world.step(crate::FlightInput::default()));
        }
        aim_receiver(&mut world, fixture, -300.0, 0.0);
        ok(world.arm_charter_trial());
        // Continue retains the inputs but never starts a trial from decoded data.
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert!(world.charter_trial_progress().is_none());
        ok(world.arm_charter_trial());
        for (chan, (x, y)) in [(-300.0, 0.0), (0.0, 100.0), (300.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            aim_receiver(&mut world, fixture, x, y);
            for _ in 0..970 {
                ok(world.step(crate::FlightInput::default()));
            }
            if chan < 2 {
                assert_eq!(world.charter_trial_progress(), Some(chan + 1));
            }
        }
        assert!(
            world.charter_trial_certified(),
            "{:?}",
            world.charter_trial_message()
        );
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert!(world.charter_trial_certified());
        assert_eq!(world.unwritten_route_clue_progress(), clues);
        assert!(world.review_charter_reception().is_err());
        let cash = world.credits_tenths();
        ok(world.toggle_auto_docking());
        for _ in 0..60000 {
            if world.current_dock_context().is_some() {
                break;
            }
            ok(world.step(crate::FlightInput::default()));
        }
        assert!(
            world.current_dock_context().is_some(),
            "return to issuing berth: {:?}",
            world.snapshot()
        );
        let review = ok(world.review_charter_reception());
        assert!(!review.closing());
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert!(world.confirm_charter_reception(review, |_| Ok(())).is_err());
        let review = ok(world.review_charter_reception());
        assert!(
            world
                .confirm_charter_reception::<()>(review.clone(), |_| Err("write refused".into()))
                .is_err()
        );
        ok(world.confirm_charter_reception(review, |_| Ok(())));
        assert!(world.charter_clue_receipt().is_none());
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        let close = ok(world.review_charter_reception());
        assert!(close.closing());
        assert!(
            world
                .confirm_charter_reception::<()>(close.clone(), |_| Err("write refused".into()))
                .is_err()
        );
        assert!(world.charter_clue_receipt().is_none());
        ok(world.confirm_charter_reception(close.clone(), |_| Ok(())));
        assert!(world.confirm_charter_reception(close, |_| Ok(())).is_err());
        world = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert_eq!(
            world.charter_clue_receipt(),
            Some("l337.unwritten-route/clue/meridian-offset")
        );
        let progress = world
            .unwritten_route_clue_progress()
            .unwrap_or_else(|| panic!("commander clue progress"));
        assert_eq!(progress.earned.len(), 1);
        assert_eq!(progress.earned[0].source_id, "l337.glass-meridian");
        assert_eq!(world.credits_tenths(), cash);
    }

    #[test]
    fn c01_charter_receiver_needs_its_exposed_face_and_physical_surface_interval() {
        let ray = |x, y, z| RigidPose {
            position: Vec3::new(x, y, z),
            orientation: Basis3::IDENTITY,
        };
        let fixture = CharterApparatus {
            frame: ray(0.0, 0.0, 0.0),
        };
        for (i, (x, y)) in [(-300.0, 0.0), (0.0, 100.0), (300.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            for range in [250.0, 500.0, 1500.0] {
                let hit = fixture
                    .receiver_along(ray(x, y, -1.0 - range))
                    .unwrap_or_else(|| panic!("receiver {i}"));
                assert_eq!(hit.ordinal, i as u8);
                assert_eq!(hit.surface_metres, range);
                assert_eq!(hit.aim_degrees, 0.0);
            }
            assert!(fixture.receiver_along(ray(x, y, -250.9)).is_none());
            assert!(fixture.receiver_along(ray(x, y, -1501.1)).is_none());
            assert!(fixture.receiver_along(ray(x + 1.01, y, -501.0)).is_none());
        }
        assert!(fixture.receiver_along(ray(0.0, 50.0, -501.0)).is_none());
        assert!(fixture.receiver_along(ray(-300.0, 0.0, 5.0)).is_none());
    }
}
