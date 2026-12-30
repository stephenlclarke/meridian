//! The Cevilis custodian's finite launch, two people and consented escort route.
use super::{InductionReview, ark::escort_course};
use crate::{
    flight::{World, cold_chain::Contact},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("C08 Cevilis rescue escort");
const RESCUE_DRIVE_LY: f64 = 10.;
const CUSTODIAN_TENTHS: u16 = 10_000;

#[derive(Debug, Clone)]
pub(in crate::flight) struct Escort {
    pub(super) berth: Contact,
    revision: u64,
    pub(super) route: Vec<SystemId>,
}

impl Escort {
    fn issue(world: &World, berth: Contact, revision: u64) -> Result<Self, SaveError> {
        berth.validate(SystemId::CEVILIS, world)?;
        let held = world.c08.recorder.ok_or(INVALID)?;
        if held.tick() >= berth.dock.tick()
            || held.revision > revision
            || revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
            || held.lost.is_some_and(|(_, rev)| rev <= revision)
        {
            return Err(INVALID);
        }
        let route = escort_course(
            world,
            berth,
            revision,
            SystemId::CEVILIS,
            SystemId::ENMADAN,
            RESCUE_DRIVE_LY,
        )?;
        Ok(Self {
            berth,
            revision,
            route,
        })
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        self.berth.encode(w);
        w.u64(self.revision);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, world: &World) -> Result<Self, SaveError> {
        Self::issue(world, Contact::decode(r)?, r.u64()?)
    }
}

/// Return the original one-tonne recorder and the two crew from their loaded launch.
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Receiving {
    pub(super) berth: Contact,
    pub(super) revision: u64,
}
impl Receiving {
    pub(super) fn issue(world: &World, berth: Contact, revision: u64) -> Result<Self, SaveError> {
        let escort = world.c08.rescue.as_ref().ok_or(INVALID)?;
        let recorder = world.c08.recorder.ok_or(INVALID)?;
        let launch_tick = world.c08.rescue_onward.berth_tick().ok_or(INVALID)?;
        berth.validate(SystemId::ENMADAN, world)?;
        if world.wayfarer_rescue_berth() != Some(SystemId::ENMADAN)
            || berth.dock.ship() != escort.berth.dock.ship()
            || berth.dock.owner() != escort.berth.dock.owner()
            || berth.tick < launch_tick
            || berth.dock.visit() <= escort.berth.dock.visit()
            || recorder.lost.is_some()
            || revision <= escort.revision
            || revision <= recorder.revision
        {
            return Err(INVALID);
        }
        Ok(Self { berth, revision })
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.berth.encode(w);
        w.u64(self.revision);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, world: &World) -> Result<Self, SaveError> {
        let berth = Contact::decode(r)?;
        let rev = r.u64()?;
        if rev > world.commander_account.as_ref().ok_or(INVALID)?.revision() {
            return Err(INVALID);
        }
        Self::issue(world, berth, rev)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CevilisRescue {
    pub commander: u64,
    pub registration_tick: u64,
    pub crew: [u8; 2],
    pub fuel_tenths_ly: u16,
    pub custodian_escrow_tenths: u16,
    pub authorised_route: Option<Vec<SystemId>>,
}

impl World {
    pub fn wayfarer_rescue_returned_escrow_tenths(&self) -> Option<u16> {
        self.c08.crew_received?;
        Some(self.wayfarer_rescue_fuel_purchase()?.escrow_after)
    }
    /// The separately budgeted replacement hull has no crew and is not available for flight.
    pub fn wayfarer_cevilis_rescue(&self) -> Option<CevilisRescue> {
        if self.wayfarer_launch_lost() {
            return None;
        }
        Some(CevilisRescue {
            commander: self.commander_id()?.seed(),
            registration_tick: self.c08.crew_log?.tick,
            crew: [0, 1],
            fuel_tenths_ly: (self.wayfarer_rescue_fuel_ly()? * 10.).floor() as u16,
            custodian_escrow_tenths: if self.c08.crew_received.is_some() {
                0
            } else {
                self.wayfarer_rescue_fuel_purchase()
                    .map_or(CUSTODIAN_TENTHS, |p| p.escrow_after)
            },
            authorised_route: self.c08.rescue.as_ref().map(|flight| flight.route.clone()),
        })
    }
    pub(super) fn rescue_quote(&self, review: &InductionReview) -> Result<Escort, SaveError> {
        Escort::issue(
            self,
            Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
            review.account_revision,
        )
    }
    pub(super) fn confirm_rescue<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let flight = self.rescue_quote(review).map_err(|e| e.to_string())?;
        self.c08.rescue = Some(flight);
        let bytes = self.save_bytes();
        let candidate = self.c08.rescue.take();
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08.rescue = candidate;
        Ok(result)
    }
}
