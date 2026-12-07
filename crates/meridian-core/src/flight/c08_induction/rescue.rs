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
    /// The separately budgeted replacement hull has no crew and is not available for flight.
    pub fn wayfarer_cevilis_rescue(&self) -> Option<CevilisRescue> {
        Some(CevilisRescue {
            commander: self.commander_id()?.seed(),
            registration_tick: self.c08.crew_log?.tick,
            crew: [0, 1],
            fuel_tenths_ly: (self.wayfarer_rescue_fuel_ly()? * 10.).floor() as u16,
            custodian_escrow_tenths: self
                .wayfarer_rescue_fuel_purchase()
                .map_or(CUSTODIAN_TENTHS, |p| p.escrow_after),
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
