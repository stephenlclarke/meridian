//! The Enron crew authorises one set of three original, locally owned service kits.
use super::InductionReview;
use crate::{
    flight::{World, cold_chain::Contact},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("C08 Enron utility consent");

#[derive(Clone, Copy, Debug)]
pub(in crate::flight) struct Authorization {
    berth: Contact,
    revision: u64,
}
impl Authorization {
    fn issue(world: &World, berth: Contact, revision: u64) -> Result<Self, SaveError> {
        let receiving = world.c08.crew_received.ok_or(INVALID)?;
        berth.validate(SystemId::ENRON, world)?;
        if receiving.berth.tick >= berth.dock.tick()
            || receiving.berth.dock.visit() >= berth.dock.visit()
            || receiving.revision > revision
            || revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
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
        Self::issue(world, Contact::decode(r)?, r.u64()?)
    }
}
impl World {
    pub(super) fn confirm_utility<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let consent = Authorization::issue(
            self,
            Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
            review.account_revision,
        )
        .map_err(|e| e.to_string())?;
        self.c08.utility = Some(consent);
        let bytes = self.save_bytes();
        self.c08.utility = None;
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08.utility = Some(consent);
        Ok(result)
    }
}
