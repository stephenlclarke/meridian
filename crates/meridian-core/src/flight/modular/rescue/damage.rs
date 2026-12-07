//! Retained hits against the three finite SH040 actors. Each hit references one paid emission.
use super::super::{laser_slots, outlook::Sample};
use super::{INVALID, Rescue, RescueBody, World};
use crate::docking::RigidPose;
use crate::flight::{FlightView, OrdinaryWeapon};
use crate::navigation::SystemId;
use crate::orbital_observation::marker_surface_distance_up_to;
use crate::save::{Reader, SaveError, Writer};

const STARTING_ENERGY: u16 = 7_000;
// The weakest ordinary laser deals 1,500 hundredths. Five hits remove a full-energy actor.
const LIMIT: usize = 15;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Damage(Vec<Hit>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    body: RescueBody,
    tick: u64,
    visit: u64,
    emission: u64,
    weapon: OrdinaryWeapon,
    facing: FlightView,
    pose: Sample,
}
impl Damage {
    pub(super) fn alive(&self, body: RescueBody) -> bool {
        self.0
            .iter()
            .filter(|h| h.body == body)
            .fold(STARTING_ENERGY, |energy, h| {
                energy.saturating_sub(h.weapon.damage_hundredths())
            })
            > 0
    }
    pub(super) fn write(&self, w: &mut Writer) {
        w.u8(self.0.len() as u8);
        for h in &self.0 {
            w.u8(h.body as u8);
            w.u64(h.tick);
            w.u64(h.visit);
            w.u64(h.emission);
            w.u8(h.weapon.tag());
            w.u8(laser_slots::tag(h.facing));
            h.pose.encode(w);
        }
    }
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if count > LIMIT {
            return Err(INVALID);
        }
        (0..count)
            .map(|_| {
                Ok(Hit {
                    body: *RescueBody::ALL.get(usize::from(r.u8()?)).ok_or(INVALID)?,
                    tick: r.u64()?,
                    visit: r.u64()?,
                    emission: r.u64()?,
                    weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
                    facing: laser_slots::facing(r.u8()?)?,
                    pose: Sample::decode(r)?,
                })
            })
            .collect::<Result<Vec<_>, SaveError>>()
            .map(Self)
    }
    pub(super) fn validate(&self, w: &World, rescue: &Rescue) -> Result<(), SaveError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let issue = rescue.issue.ok_or(INVALID)?;
        let station = w
            .station_data
            .as_ref()
            .ok_or(INVALID)?
            .station_pose()
            .model_pose()
            .map_err(|_| INVALID)?;
        let mut energy = [STARTING_ENERGY; 3];
        let mut last = (issue.tick, 0);
        for h in &self.0 {
            let idx = h.body as usize;
            let captured = w.modular.rescue_flight.captures[idx];
            if h.tick <= issue.tick
                || h.tick < last.0
                || h.tick > w.state.tick
                || h.emission <= last.1
                || h.visit <= issue.dock.visit()
                || w.jump_journal.system_at_visit(h.visit, h.tick)? != SystemId::CEDAMAR
                || rescue.terminal.is_some_and(|e| e.tick <= h.tick)
                || captured.is_some_and(|c| c.tick <= h.tick)
                || energy[idx] == 0
                || !h.weapon.is_laser()
                || h.pose
                    .ray()
                    .and_then(|ray| {
                        marker_surface_distance_up_to(
                            h.facing.laser_ray(ray),
                            h.body.station_pose(station),
                            crate::PULSE_RANGE,
                        )
                    })
                    .is_none()
            {
                return Err(INVALID);
            }
            energy[idx] = energy[idx].saturating_sub(h.weapon.damage_hundredths());
            if energy[idx] == 0 && captured.is_some() {
                return Err(INVALID);
            }
            last = (h.tick, h.emission);
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn rescue_laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, FlightView, u64, OrdinaryWeapon)> + '_ {
        self.modular
            .rescue_flight
            .damage
            .0
            .iter()
            .map(|h| (h.tick, h.facing, h.emission, h.weapon))
    }
    pub(in crate::flight) fn rescue_hit_has_room(&self) -> bool {
        self.modular.rescue_flight.damage.0.len() < LIMIT
            && self
                .encoded_current_size()
                .is_ok_and(|n| n <= crate::save::MAX_SAVE_BYTES - 55)
    }
    pub(in crate::flight) fn nearest_rescue_body(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(RescueBody, f64)> {
        self.rescue_actors()
            .into_iter()
            .filter_map(|a| {
                marker_surface_distance_up_to(ray, a.pose, limit).map(|distance| (a.body, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
    pub(in crate::flight) fn record_rescue_hit(
        &mut self,
        body: RescueBody,
        weapon: OrdinaryWeapon,
        facing: FlightView,
        emission: u64,
    ) {
        let Some(identity) = self.combat_identity() else {
            return;
        };
        let pose = Sample::from_world(self);
        self.modular.rescue_flight.damage.0.push(Hit {
            body,
            visit: identity.visit,
            weapon,
            facing,
            emission,
            tick: self.state.tick,
            pose,
        });
    }
}
