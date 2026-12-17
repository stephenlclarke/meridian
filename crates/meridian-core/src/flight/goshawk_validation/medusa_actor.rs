use super::{Approach, GoshawkApproachStatus, HullSource, World, medusa};
use crate::{
    FlightInput, FlightStart, OriginalStationData, StationError, StepError,
    docking::{RigidPose, Vec3},
    mule::rounded_maximum_origin_radius,
    station::flight_pose,
};
use std::sync::Arc;

const INBOUND: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

impl Approach {
    pub(super) fn advance_medusa(
        &mut self,
        input: FlightInput,
        data: &OriginalStationData,
        observer: RigidPose,
    ) -> Result<(), StepError> {
        if input.pitch != 0.0 || input.yaw != 0.0 || input.roll != 0.0 {
            return Err(StepError::InvalidMode);
        }
        let HullSource::Medusa(run) = &mut self.source else {
            return Err(StepError::InvalidMode);
        };
        if run.status != medusa::Status::Approaching {
            return Ok(());
        }
        let speed = medusa::next_speed(self.speed, input);
        if run.ray.is_some() {
            if speed > 0.0 {
                run.advance_probe(speed)?;
            }
            self.speed = if run.status == medusa::Status::Approaching {
                speed
            } else {
                0.0
            };
            return Ok(());
        }

        self.speed = speed;
        if speed == 0.0 {
            return Ok(());
        }
        self.advance(data, observer);
        let HullSource::Medusa(run) = &mut self.source else {
            unreachable!("Medusa approach source is fixed for the life of the World");
        };
        run.status = match self.status {
            GoshawkApproachStatus::Approaching => medusa::Status::Approaching,
            GoshawkApproachStatus::Entered => medusa::Status::Entered,
            GoshawkApproachStatus::StationContact => medusa::Status::StationContact,
            GoshawkApproachStatus::ObserverContact => medusa::Status::ObserverContact,
            GoshawkApproachStatus::EntryConditions => medusa::Status::EntryRefused,
        };
        Ok(())
    }
}

impl World {
    /// Build a no-save World containing the SH025 observer and the pinned SH171 candidate.
    pub fn medusa_contact_validation(scenario: medusa::Scenario) -> Result<Self, StationError> {
        let run = medusa::Run::load(scenario)?;
        let station = OriginalStationData::bundled()?;
        let port = station.port().center();
        let separation =
            (station.player_radius() + rounded_maximum_origin_radius(run.pieces.as_ref())) * 1.001
                + 4.0;
        let (observer, approach) = if let Some(ray) = run.ray {
            let actor = Vec3::new(300.0, 0.0, 1200.0);
            let (origin, direction) = probe_line(actor, ray);
            let reserve = separation + ray.origin.dot(ray.origin).sqrt();
            let observer = medusa::observer(medusa::shift(origin, direction, -reserve), origin);
            (
                observer,
                FlightStart {
                    position: [300.0, 0.0, 1200.0],
                    orientation: INBOUND,
                    speed: 20.0,
                },
            )
        } else {
            let x = port.x + scenario.dock_offset().ok_or(StationError::InvalidPose)?;
            let start = port.z + 62.0;
            let location = Vec3::new(x - separation, port.y + 15.0, port.z + 64.0);
            let aim = Vec3::new(x, port.y, port.z + 30.0);
            (
                medusa::observer(location, aim),
                FlightStart {
                    position: [x as f32, port.y as f32, start as f32],
                    orientation: INBOUND,
                    speed: 4.0,
                },
            )
        };
        // The physical SH025 observer always passes the same safety check. The optical
        // camera for a probe is separate and has no collision surface.
        Self::goshawk_source_scenario(observer, approach, HullSource::Medusa(run))
    }

    pub fn medusa_validation_frame(&self) -> Option<medusa::Frame> {
        let approach = self.goshawk_validation.as_ref()?;
        let HullSource::Medusa(run) = &approach.source else {
            return None;
        };
        let observer = flight_pose(self.state.position, self.state.orientation)?;
        let camera = if let Some(ray) = run.ray {
            let (origin, direction) = probe_line(approach.pose.position, ray);
            let camera = medusa::observer(origin, medusa::shift(origin, direction, 1.0));
            flight_pose(camera.position, camera.orientation)?
        } else {
            observer
        };
        Some(medusa::Frame {
            scenario: run.scenario,
            status: run.status,
            actor: approach.pose,
            observer,
            camera,
            tick: self.state.tick,
            speed_units: approach.speed,
            probe_distance_metres: run.ray.map(|_| run.distance),
            shield_banks: run.banks,
            pieces: run.pieces.clone(),
            scope: Arc::downgrade(&approach.scope),
        })
    }

    pub fn medusa_validation_frame_is_current(&self, frame: &medusa::Frame) -> bool {
        self.medusa_validation_frame().is_some_and(|current| {
            frame.scope.ptr_eq(&current.scope)
                && Arc::ptr_eq(&frame.pieces, &current.pieces)
                && frame.tick == current.tick
                && frame.status == current.status
                && frame.actor == current.actor
                && frame.observer == current.observer
                && frame.camera == current.camera
                && frame.speed_units == current.speed_units
                && frame.probe_distance_metres == current.probe_distance_metres
                && frame.scenario == current.scenario
                && frame.shield_banks == current.shield_banks
        })
    }

    /// Switch only the fixture's own banks. Collision geometry and contact stay independent.
    pub fn toggle_medusa_validation_shields(&mut self) -> Result<(), StepError> {
        let Some(Approach {
            source: HullSource::Medusa(run),
            ..
        }) = self.goshawk_validation.as_mut()
        else {
            return Err(StepError::InvalidMode);
        };
        run.banks = if run.banks == [0, 0] {
            [medusa::BANK_CAPACITY; 2]
        } else {
            [0, 0]
        };
        Ok(())
    }
}

fn probe_line(actor: Vec3, ray: medusa::Ray) -> (Vec3, Vec3) {
    // The fixed inbound actor is rotated 180 degrees around the Y axis.
    (
        Vec3::new(
            actor.x - ray.origin.x,
            actor.y + ray.origin.y,
            actor.z - ray.origin.z,
        ),
        Vec3::new(-ray.direction.x, ray.direction.y, -ray.direction.z),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::SaveError;
    use medusa::{Scenario, Status};

    fn terminal(world: &mut World, input: FlightInput) -> medusa::Frame {
        for _ in 0..320 {
            world
                .step(input)
                .unwrap_or_else(|error| panic!("{error:?}"));
            let frame = world
                .medusa_validation_frame()
                .unwrap_or_else(|| panic!("missing validation frame"));
            if frame.status != Status::Approaching {
                return frame;
            }
        }
        panic!("validation route did not finish");
    }

    #[test]
    fn medusa_actual_contact_and_crown_probes_follow_world_ticks() {
        for (scenario, expected) in [
            (Scenario::Corner, 4.980),
            (Scenario::Carapace, 5.247),
            (Scenario::Dot, 1.880),
            (Scenario::Gap, 1.880),
        ] {
            let mut world = World::medusa_contact_validation(scenario)
                .unwrap_or_else(|error| panic!("{error:?}"));
            let before = world
                .medusa_validation_frame()
                .unwrap_or_else(|| panic!("missing validation frame"));
            assert_ne!(before.camera, before.observer);
            assert!(world.medusa_validation_frame_is_current(&before));
            world
                .step(FlightInput {
                    throttle: 1.0,
                    ..FlightInput::default()
                })
                .unwrap_or_else(|error| panic!("{error:?}"));
            let running = world
                .medusa_validation_frame()
                .unwrap_or_else(|| panic!("missing validation frame"));
            assert!(running.speed_units > before.speed_units);
            assert_eq!(running.tick, before.tick + 1);
            assert!(!world.medusa_validation_frame_is_current(&before));
            let end = terminal(&mut world, FlightInput::default());
            let Status::ProbeContact {
                distance_metres, ..
            } = end.status
            else {
                panic!("{scenario:?}: {:?}", end.status);
            };
            assert!((distance_metres - expected).abs() < 0.001);
            assert_eq!(end.actor, before.actor);
            assert_eq!(end.speed_units, 0.0);
        }
        for quadrant in 1..=4 {
            let mut world = World::medusa_contact_validation(Scenario::Crown(quadrant))
                .unwrap_or_else(|error| panic!("{error:?}"));
            let end = terminal(&mut world, FlightInput::default());
            assert_eq!(end.status, Status::ProbeClear);
            assert_eq!(end.probe_distance_metres, Some(1.628_365_854));
        }
    }

    #[test]
    fn medusa_docking_publishes_real_sh028_results_without_commander_arrival() {
        for (route, expected) in [
            (Scenario::Dock, Status::Entered),
            (Scenario::DockOffset, Status::Entered),
            (Scenario::DockLip, Status::StationContact),
            (Scenario::DockOutside, Status::EntryRefused),
        ] {
            let mut world =
                World::medusa_contact_validation(route).unwrap_or_else(|error| panic!("{error:?}"));
            let before = world
                .medusa_validation_frame()
                .unwrap_or_else(|| panic!("missing validation frame"));
            assert_eq!(before.observer, before.camera);
            let after = terminal(&mut world, FlightInput::default());
            assert_eq!(after.status, expected, "{route:?}");
            assert_eq!(after.speed_units, 0.0);
            assert_eq!(world.snapshot().mode, crate::FlightMode::Flight);
            assert!(world.current_dock_context().is_none());
        }
    }

    #[test]
    fn medusa_world_has_no_command_or_persistence_authority() {
        let mut world = World::medusa_contact_validation(Scenario::Corner)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let frame = world
            .medusa_validation_frame()
            .unwrap_or_else(|| panic!("missing validation frame"));
        let other = World::medusa_contact_validation(Scenario::Corner)
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(!other.medusa_validation_frame_is_current(&frame));
        assert!(world.goshawk_approach_snapshot().is_none());
        assert!(world.goshawk_custom_approach_snapshot().is_none());
        assert!(world.commander_id().is_none());
        assert!(world.player_ship_id().is_none());
        assert!(world.traffic_snapshot().is_none());
        assert!(world.current_dock_context().is_none());
        assert_eq!(world.save_bytes(), Err(SaveError::NoCommander));
        assert_eq!(
            world.request_launch(world.snapshot().tick),
            Err(StepError::InvalidMode)
        );
        assert_eq!(
            world.step(FlightInput {
                yaw: 1.0,
                ..FlightInput::default()
            }),
            Err(StepError::InvalidMode)
        );
        assert!(world.medusa_validation_frame_is_current(&frame));

        world
            .toggle_medusa_validation_shields()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let depleted = world
            .medusa_validation_frame()
            .unwrap_or_else(|| panic!("missing validation frame"));
        assert_eq!(depleted.shield_banks, [0; 2]);
        assert_eq!(depleted.tick, frame.tick);
        assert!(Arc::ptr_eq(depleted.pieces(), frame.pieces()));
        assert!(!world.medusa_validation_frame_is_current(&frame));
        let stop = terminal(&mut world, FlightInput::default());
        assert!(matches!(stop.status, Status::ProbeContact { .. }));
        assert_eq!(stop.shield_banks, [0; 2]);
        assert_eq!(world.save_bytes(), Err(SaveError::NoCommander));

        let mut normal = World::new_commander(64171).unwrap_or_else(|error| panic!("{error:?}"));
        assert!(normal.medusa_validation_frame().is_none());
        assert_eq!(
            normal.toggle_medusa_validation_shields(),
            Err(StepError::InvalidMode)
        );
        let save = normal
            .save_bytes()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let persisted = World::from_save_bytes(&save).unwrap_or_else(|error| panic!("{error:?}"));
        assert!(persisted.medusa_validation_frame().is_none());
        normal
            .request_launch(normal.snapshot().tick)
            .unwrap_or_else(|error| panic!("{error:?}"));
        assert!(normal.medusa_validation_frame().is_none());
    }
}
