//! World-owned admission of a screened orbital site. The case, flight epoch
//! and local traffic are retained so that Continue can repeat the admission.
use super::{
    CharterMandate, CharterSurveySite, World,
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
        if a.system != mandate.host()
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

    pub fn charter_deployment_site(&self) -> Option<CharterSurveySite> {
        let deployment = self.charter_inquiry.deployment.as_ref()?;
        if self.combat_identity()?.system != deployment.opening.system {
            return None;
        }
        let station = self.station_at_visit(deployment.opening.visit)?;
        let pose = station.station_pose();
        let frame = candidate_frame(
            pose.model_pose().ok()?,
            pose.entrance_frame(station.port()).ok()?.outward(),
            deployment.index,
        );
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
        let cold = ok(World::from_save_bytes(&saved));
        assert_eq!(ok(cold.save_bytes()), saved);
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
