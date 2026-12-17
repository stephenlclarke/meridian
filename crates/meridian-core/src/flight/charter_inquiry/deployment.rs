//! World-owned admission of a screened orbital site. The case, flight epoch
//! and local traffic are retained so that Continue can repeat the admission.
use super::{
    CharterApparatus, CharterMandate, CharterSurveySite, World,
    placement::{candidate_frame, distance},
};
use crate::{
    docking::Vec3,
    flight::solar::{Anchor, State as SolarState},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    traffic::{MissileScene, SceneStage},
};
const INVALID: SaveError = SaveError::InvalidState("C01 charter orbital deployment");

#[derive(Debug)]
pub(in crate::flight) struct Deployment {
    opening: Anchor,
    traffic: MissileScene,
    index: u8,
}

impl Deployment {
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        self.opening.encode(w);
        self.traffic.encode(w);
        w.u8(self.index);
    }

    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            opening: Anchor::decode(r)?,
            traffic: MissileScene::decode(r)?,
            index: r.u8()?,
        })
    }

    pub(super) fn occupied_site(&self, system: SystemId, clock: u64, index: u8) -> bool {
        self.opening.system == system && self.opening.clock < clock && self.index == index
    }
    pub(super) fn birth_clock(&self) -> u64 {
        self.opening.clock
    }

    pub(super) fn age(&self, world: &World) -> Option<u64> {
        world.combat.physical_tick().checked_sub(self.opening.clock)
    }

    fn site(&self, world: &World) -> Option<CharterSurveySite> {
        let a = self.opening;
        world.charter_site_at(a.visit, a.clock, a.position(), &self.traffic)
    }

    pub(in crate::flight) fn validate(
        &self,
        world: &World,
        mandate: CharterMandate,
    ) -> Result<(), SaveError> {
        let a = self.opening;
        if world
            .other_charter
            .deployment
            .as_ref()
            .is_some_and(|other| other.opening.visit == a.visit)
            || a.system != mandate.host()
            || a.visit <= mandate.dock.visit()
            || a.tick <= mandate.issued_tick()
            || self.traffic.system != a.system
            || self.traffic.world_tick != a.tick
            || !matches!(self.traffic.stage, SceneStage::Command(e) if e <= world.combat.emissions)
        {
            return Err(INVALID);
        }
        a.validate(world)?;
        if matches!(a.system, SystemId::AVENOR | SystemId::RENAS) {
            world.traffic.validate_missile_scene(
                &self.traffic,
                world.state.tick,
                world.station_at_visit(a.visit).ok_or(INVALID)?,
            )?;
        } else if self.traffic.local_tick != 0 || !self.traffic.bodies.is_empty() {
            return Err(INVALID);
        }
        if self.site(world).is_none_or(|s| s.index != self.index) {
            return Err(INVALID);
        }
        Ok(())
    }
}

impl World {
    pub(in crate::flight) fn admit_charter_site(&mut self) {
        if self.charter_inquiry.deployment.is_some() || self.charter_mandate().is_none() {
            return;
        }
        let Some(site) = self.charter_survey_site() else {
            return;
        };
        let Some(id) = self.combat_identity() else {
            return;
        };
        let opening =
            SolarState::anchor(self.state, id.system, id.visit, self.combat.physical_tick());
        let traffic = self.traffic.missile_scene(
            id.system,
            opening.tick,
            SceneStage::Command(self.combat.emissions),
        );
        self.charter_inquiry.deployment = Some(Deployment {
            opening,
            traffic,
            index: site.index,
        });
        // A full ordinary save may already use its storage budget. Publish the
        // new admission only when the player can keep it across Continue.
        if self.save_bytes().is_err() {
            self.charter_inquiry.deployment = None;
        }
    }

    pub(in crate::flight) fn charter_apparatus_at(
        &self,
        system: SystemId,
        tick: u64,
    ) -> Option<CharterApparatus> {
        self.apparatus_for(self.charter_inquiry.deployment.as_ref()?, system, tick)
    }
    pub(in crate::flight) fn charter_fixtures_at(
        &self,
        system: SystemId,
        tick: u64,
    ) -> [Option<CharterApparatus>; 2] {
        [&self.charter_inquiry, &self.other_charter]
            .map(|case| self.apparatus_for(case.deployment.as_ref()?, system, tick))
    }
    pub fn charter_fixtures(&self) -> [Option<CharterApparatus>; 2] {
        self.combat_identity().map_or([None, None], |id| {
            self.charter_fixtures_at(id.system, self.state.tick)
        })
    }
    fn apparatus_for(
        &self,
        deployment: &Deployment,
        system: SystemId,
        tick: u64,
    ) -> Option<CharterApparatus> {
        if system != deployment.opening.system || tick < deployment.opening.tick {
            return None;
        }
        let station = self.station_at_visit(deployment.opening.visit)?;
        let pose = station.station_pose();
        let frame = candidate_frame(
            pose.model_pose().ok()?,
            pose.entrance_frame(station.port()).ok()?.outward(),
            deployment.index,
        );
        Some(CharterApparatus { frame })
    }
    pub fn charter_apparatus(&self) -> Option<CharterApparatus> {
        self.charter_apparatus_at(self.combat_identity()?.system, self.state.tick)
    }
    pub fn charter_deployment_site(&self) -> Option<CharterSurveySite> {
        let deployment = self.charter_inquiry.deployment.as_ref()?;
        let frame = self.charter_apparatus()?.frame();
        let [x, y, z] = self.state.position.map(f64::from);
        Some(CharterSurveySite {
            index: deployment.index,
            frame,
            observed_tick: deployment.opening.tick,
            range_metres: distance(Vec3::new(x, y, z), frame.position),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FlightInput;

    fn ok<T, E: std::fmt::Debug>(value: Result<T, E>) -> T {
        value.unwrap_or_else(|error| panic!("{error:?}"))
    }

    #[test]
    fn c01_charter_flight_reaches_source_apparatus_and_stops_before_contact() {
        let mut world = ok(World::new_commander(928));
        let review = ok(world.review_charter_inquiry());
        ok(world.confirm_charter_inquiry(review, |_| Ok(())));
        ok(world.request_launch(world.snapshot().tick));
        ok(world.step(FlightInput::default()));
        let fixture = world
            .charter_apparatus()
            .unwrap_or_else(|| panic!("fixture"));
        for _ in 0..200 {
            if world.snapshot().speed == 0.0 {
                break;
            }
            ok(world.step(FlightInput {
                brake: true,
                ..FlightInput::default()
            }));
        }
        crate::flight::practice::tests::aim_at(&mut world, fixture.frame().position);
        for _ in 0..5000 {
            let before = world.snapshot();
            ok(world.step(FlightInput {
                throttle: 1.0,
                ..FlightInput::default()
            }));
            let after = world.snapshot();
            if after.motion_refusal == Some(crate::MotionRefusal::CharterFixtureContact) {
                assert_eq!(after.position, before.position);
                assert_eq!(after.speed, 0.0);
                let restored = ok(World::from_save_bytes(&ok(world.save_bytes())));
                assert_eq!(restored.charter_apparatus(), Some(fixture));
                assert_eq!(restored.snapshot().motion_refusal, after.motion_refusal);
                return;
            }
        }
        panic!("flight did not reach its orbital survey apparatus");
    }

    #[test]
    fn c01_charter_site_retains_first_accepted_position_across_flight_and_cold_continue() {
        let mut world = ok(World::new_commander(927));
        let clues = world.unwritten_route_clue_progress();
        let review = ok(world.review_charter_inquiry());
        ok(world.confirm_charter_inquiry(review, |_| Ok(())));
        let docked = ok(world.save_bytes());
        assert_eq!(&docked[..8], b"MERC01Q1");
        assert!(world.charter_deployment_site().is_none());
        ok(world.request_launch(world.snapshot().tick));
        ok(world.step(FlightInput::default()));
        let birth = world
            .charter_deployment_site()
            .unwrap_or_else(|| panic!("deployment"));
        for _ in 0..20 {
            ok(world.step(FlightInput {
                throttle: 1.0,
                ..FlightInput::default()
            }));
        }
        let saved = ok(world.save_bytes());
        assert_eq!(&saved[..8], b"MERC01F1");
        // The checked decoder preserves the entire checkpoint. Public Continue
        // then deliberately advances the review epoch and retains the same site.
        let decoded = ok(World::decode_saved_world(&saved));
        assert_eq!(ok(decoded.save_bytes()), saved);
        let cold = ok(World::from_save_bytes(&saved));
        let kept = cold
            .charter_deployment_site()
            .unwrap_or_else(|| panic!("cold deployment"));
        assert_eq!(
            (kept.frame, kept.index, kept.observed_tick),
            (birth.frame, birth.index, birth.observed_tick)
        );
        assert_ne!(kept.range_metres, birth.range_metres);
        assert_eq!(cold.unwritten_route_clue_progress(), clues);

        let receipt = world
            .charter_inquiry
            .deployment
            .as_mut()
            .unwrap_or_else(|| panic!("receipt"));
        receipt.index += 1;
        assert!(world.save_bytes().is_err());
    }
}
