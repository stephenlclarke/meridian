//! Hits on physical escorts use the ordinary laser ledger. The retired ark retains its
//! original flight history, so the reserve cannot reuse its berth, fuel or progress.
use super::{CevilisRole, InductionReview, State, World, ark, ark_body};
use crate::docking::RigidPose;
use crate::flight::modular::{laser_slots, outlook::Sample};
use crate::flight::{FireError, FlightView, OrdinaryWeapon};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::{Reader, SaveError, Writer};

const INVALID: SaveError = SaveError::InvalidState("C08 escort loss");
// The weakest fitted laser deals 1,500 hundredths per discharge.
const LIMIT: usize = 18 + 18 + 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Original,
    Reserve,
    Launch,
}
impl Body {
    fn energy(self) -> u16 {
        if self == Self::Launch { 28_000 } else { 27_000 }
    }
}
#[derive(Clone, Copy, Debug)]
struct Hit {
    body: Body,
    tick: u64,
    visit: u64,
    emission: u64,
    weapon: OrdinaryWeapon,
    facing: FlightView,
    pose: Sample,
}
#[derive(Default, Clone, Debug)]
pub(in crate::flight) struct Losses {
    hits: Vec<Hit>,
    pub(in crate::flight) retired: Vec<u8>,
    pub(in crate::flight) refund: u16,
}
impl Losses {
    pub(in crate::flight) fn reserve(&self) -> bool {
        !self.retired.is_empty()
    }
    pub(in crate::flight) fn started(&self) -> bool {
        !self.hits.is_empty()
    }
    pub(super) fn launch_end(&self) -> Option<u64> {
        self.fatal(Body::Launch).map(|h| h.tick)
    }
    fn ark(&self) -> Body {
        if self.reserve() {
            Body::Reserve
        } else {
            Body::Original
        }
    }
    fn fatal(&self, body: Body) -> Option<Hit> {
        let mut hp = body.energy();
        self.hits
            .iter()
            .filter(|h| h.body == body)
            .find(|h| {
                hp = hp.saturating_sub(h.weapon.damage_hundredths());
                hp == 0
            })
            .copied()
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        w.u8(self.hits.len().try_into().map_err(|_| INVALID)?);
        for h in &self.hits {
            w.u8(h.body as u8);
            w.u64(h.tick);
            w.u64(h.visit);
            w.u64(h.emission);
            w.u8(h.weapon.tag());
            w.u8(laser_slots::tag(h.facing));
            h.pose.encode(w);
        }
        w.u16(
            self.retired
                .len()
                .try_into()
                .map_err(|_| SaveError::TooLarge)?,
        );
        w.bytes.extend(&self.retired);
        Ok(())
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if !(1..=LIMIT).contains(&count) {
            return Err(INVALID);
        }
        let mut hits = Vec::with_capacity(count);
        let mut last = (0, 0, 0);
        for _ in 0..count {
            let h = Hit {
                body: *[Body::Original, Body::Reserve, Body::Launch]
                    .get(usize::from(r.u8()?))
                    .ok_or(INVALID)?,
                tick: r.u64()?,
                visit: r.u64()?,
                emission: r.u64()?,
                weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
                facing: laser_slots::facing(r.u8()?)?,
                pose: Sample::decode(r)?,
            };
            if h.tick < last.0
                || h.emission <= last.1
                || (h.body as u8) < last.2
                || !h.weapon.is_laser()
            {
                return Err(INVALID);
            }
            last = (h.tick, h.emission, h.body as u8);
            hits.push(h);
        }
        let len = r.u16()?;
        let retired = (0..len).map(|_| r.u8()).collect::<Result<Vec<_>, _>>()?;
        if retired.is_empty() && hits.iter().any(|h| h.body == Body::Reserve) {
            return Err(INVALID);
        }
        Ok(Self {
            hits,
            retired,
            refund: 0,
        })
    }
    pub(in crate::flight) fn original(&self) -> Self {
        Self {
            hits: self
                .hits
                .iter()
                .copied()
                .filter(|h| h.body == Body::Original)
                .collect(),
            ..Self::default()
        }
    }
}
impl World {
    pub fn wayfarer_ark_destroyed(&self) -> bool {
        self.c08.losses.fatal(self.c08.losses.ark()).is_some()
    }
    pub fn wayfarer_launch_lost(&self) -> bool {
        self.c08.losses.fatal(Body::Launch).is_some()
    }
    pub(super) fn ark_lost_before(&self, tick: u64) -> bool {
        self.c08
            .losses
            .fatal(self.c08.losses.ark())
            .is_some_and(|h| h.tick < tick)
    }
    pub(super) fn launch_lost_before(&self, tick: u64) -> bool {
        self.c08
            .losses
            .fatal(Body::Launch)
            .is_some_and(|h| h.tick < tick)
    }
    pub fn wayfarer_lost_ark_refund_tenths(&self) -> u16 {
        self.c08.losses.refund
    }
    pub(in crate::flight) fn check_reserve_ark(
        &self,
        dock: DockContext,
    ) -> Result<(), &'static str> {
        if self.c08.losses.reserve() {
            return Err("Both seed arks were lost. No reserve remains.");
        }
        let loss = self
            .c08
            .losses
            .fatal(Body::Original)
            .ok_or("The original ark is still in service.")?;
        if dock.system() != SystemId::ENLIRIN
            || dock.origin() != DockOrigin::PhysicalEntry
            || dock.visit() <= loss.visit
            || self.state.tick <= loss.tick
            || !self
                .c08
                .seed_key
                .is_some_and(|k| k.aboard() && k.pickup.dock.ship() == dock.ship())
        {
            return Err(
                "Ark lost. Return the original key to Enlirin to request the last reserve.",
            );
        }
        if self.original_service_occupancy().0 >= crate::flight::flight_reception::MAX_RECORDS {
            return Err("The mission record capacity is full.");
        }
        Ok(())
    }
    pub(in crate::flight) fn validate_replacement(&self) -> Result<(), SaveError> {
        let loss = self.c08.losses.fatal(Body::Original).ok_or(INVALID)?;
        let issued = self.c08.ark.as_ref().ok_or(INVALID)?.authorization;
        if issued.tick <= loss.tick
            || issued.dock.visit() <= loss.visit
            || issued.dock.origin() != DockOrigin::PhysicalEntry
        {
            return Err(INVALID);
        }
        Ok(())
    }
    pub(super) fn confirm_reserve_ark<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut losses = self.c08.losses.clone();
        losses.retired = self.archive_ark().map_err(|e| e.to_string())?;
        losses.refund = self
            .wayfarer_ark_fuel_purchase()
            .map_or(10_000, |p| p.escrow_after);
        let next = State {
            scope: self.c08.scope.clone(),
            commission: self.c08.commission,
            sample: self.c08.sample,
            cassette: self.c08.cassette,
            seed_key: self.c08.seed_key,
            ark: Some(ark::Registration::issue(self, review).map_err(|e| e.to_string())?),
            losses,
            ..State::default()
        };
        let old = std::mem::replace(&mut self.c08, next);
        let candidate = self.save_bytes();
        let next = std::mem::replace(&mut self.c08, old);
        let result = publish(&candidate.map_err(|e| e.to_string())?)?;
        self.c08 = next;
        Ok(result)
    }
    fn escort_pose(&self, launch: bool, system: SystemId, tick: u64) -> Option<RigidPose> {
        let data = self.station_data.as_ref()?;
        if launch {
            if tick < self.c08.crew_admission?.tick
                || self.launch_lost_before(tick)
                || self.c08.crew_received.is_some_and(|r| r.berth.tick <= tick)
            {
                return None;
            }
            self.cevilis_actor_pose(CevilisRole::Launch, system, data, tick)
        } else {
            if self
                .c08
                .seed_key?
                .received()
                .is_some_and(|(r, _)| r.tick <= tick)
            {
                return None;
            }
            self.admitted_ark_pose_at(system, data, tick)
        }
    }
    fn escort_surface(
        launch: bool,
        pose: RigidPose,
        ray: RigidPose,
        limit: f64,
    ) -> Result<Option<f64>, FireError> {
        use crate::mule::EnvelopeRayContact;
        let pieces = if launch {
            CevilisRole::Launch.pieces()
        } else {
            ark_body::geometry().map(|g| g.pieces().as_slice())
        }
        .ok_or(FireError::InvalidGeometry)?;
        match crate::mule::rounded_ray_contact(pieces, pose, ray.position, ray.orientation.z, limit)
            .map_err(|_| FireError::InvalidGeometry)?
        {
            EnvelopeRayContact::Surface { distance, .. } => Ok(Some(distance)),
            EnvelopeRayContact::Clear => Ok(None),
            EnvelopeRayContact::Uncertain { .. } => Err(FireError::InvalidGeometry),
        }
    }
    pub(in crate::flight) fn nearest_induction_hull(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Result<Option<(bool, f64)>, FireError> {
        if self.c08.ark_body.is_none() {
            return Ok(None);
        }
        let Some(nav) = self.navigation else {
            return Ok(None);
        };
        let launch = self.c08.crew_admission.is_some();
        if self.wayfarer_ark_destroyed() || self.wayfarer_launch_lost() {
            return Ok(None);
        }
        let Some(pose) = self.escort_pose(launch, nav.snapshot(0).system, self.state.tick) else {
            return Ok(None);
        };
        Ok(Self::escort_surface(launch, pose, ray, limit)?.map(|d| (launch, d)))
    }
    pub(in crate::flight) fn induction_laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, FlightView, u64, OrdinaryWeapon)> + '_ {
        self.c08
            .losses
            .hits
            .iter()
            .map(|h| (h.tick, h.facing, h.emission, h.weapon))
    }
    pub(in crate::flight) fn induction_hit_has_room(&self, remaining: usize) -> bool {
        self.c08.losses.hits.len() < LIMIT
            && remaining >= 3 * size_of::<u64>() + 3 + Sample::SAVE_BYTES + 11
    }
    pub(in crate::flight) fn record_induction_hit(
        &mut self,
        launch: bool,
        weapon: OrdinaryWeapon,
        facing: FlightView,
        emission: u64,
    ) {
        let Some(identity) = self.combat_identity() else {
            return;
        };
        let body = if launch {
            Body::Launch
        } else {
            self.c08.losses.ark()
        };
        self.c08.losses.hits.push(Hit {
            body,
            tick: self.state.tick,
            visit: identity.visit,
            emission,
            weapon,
            facing,
            pose: Sample::capture(self),
        });
        if self.wayfarer_launch_lost() {
            self.c08.pending_recorder = None;
        }
        if self.wayfarer_ark_destroyed() {
            self.c08.leg_mut().charge = None;
        }
    }
    fn progressed_after_loss(&self, launch: bool, tick: u64) -> bool {
        let c = &self.c08;
        if launch {
            return c.crew_received.is_some()
                || c.recorder.is_some_and(|r| r.tick() > tick)
                || c.rescue.as_ref().is_some_and(|r| r.berth.tick > tick)
                || c.rescue_relaunch.is_some_and(|r| r.tick > tick)
                || c.rescue_flight.progressed_after(tick)
                || c.rescue_onward.progressed_after(tick);
        }
        c.ark_purchase.is_some_and(|p| p.tick > tick)
            || c.ark_relaunch.is_some_and(|r| r.tick > tick)
            || c.ark_egress.moved_after(tick)
            || [&c.first_leg, &c.final_leg].into_iter().any(|leg| {
                leg.motion.moved_after(tick)
                    || leg.opening.is_some_and(|o| o.tick > tick)
                    || leg.arrival.is_some_and(|a| a.tick > tick)
                    || leg.course.moved_after(tick)
            })
    }
    #[cfg(test)]
    pub(in crate::flight) fn check_induction_hit_integrity(&mut self) {
        let original = self.c08.losses.clone();
        self.c08.losses.hits[0].emission = 0;
        assert!(self.save_bytes().is_err());
        self.c08.losses = original.clone();
        self.c08.losses.hits[0].tick = 0;
        assert!(self.save_bytes().is_err());
        self.c08.losses = original;
    }
    pub(in crate::flight) fn validate_induction_hits(
        &self,
        archived: bool,
    ) -> Result<(), SaveError> {
        let losses = &self.c08.losses;
        if !losses.started() {
            return Ok(());
        }
        for body in [losses.ark(), Body::Launch] {
            let launch = body == Body::Launch;
            let mut hp = body.energy();
            for h in losses.hits.iter().filter(|h| h.body == body) {
                let system = self.jump_journal.system_at_visit(h.visit, h.tick)?;
                let pose = self.escort_pose(launch, system, h.tick).ok_or(INVALID)?;
                let ray = h.facing.laser_ray(h.pose.ray().ok_or(INVALID)?);
                if hp == 0
                    || h.tick > self.state.tick
                    || Self::escort_surface(launch, pose, ray, crate::PULSE_RANGE)
                        .map_err(|_| INVALID)?
                        .is_none()
                {
                    return Err(INVALID);
                }
                hp = hp.saturating_sub(h.weapon.damage_hundredths());
                if hp == 0 && self.progressed_after_loss(launch, h.tick) {
                    return Err(INVALID);
                }
            }
            if hp == 0
                && !launch
                && !archived
                && self
                    .c08
                    .seed_key
                    .and_then(super::clinic::Consignment::received)
                    .is_some()
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
