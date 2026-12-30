//! Serial custody of the original clinic sample and failed workshop cassette.
//! Stock index zero is the only original unit issued by the original pack.
use super::{Commission, State};
use crate::flight::cold_chain::Contact;
use crate::flight::{AccountEffect, AccountEvent, World};
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};

const BUDGET: u64 = 1800 * 60;
const INVALID: SaveError = SaveError::InvalidState("C08 original consignment custody");

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Consignment {
    pub(super) pickup: Contact,
    pub(super) revision: u64,
    end: Option<End>,
}
#[derive(Debug, Clone, Copy)]
enum End {
    Received(Contact, u64),
    Lost { clock: u64, revision: u64 },
}
impl End {
    fn revision(self) -> u64 {
        match self {
            Self::Received(_, r) | Self::Lost { revision: r, .. } => r,
        }
    }
}

impl Consignment {
    pub(super) fn new(pickup: Contact, revision: u64) -> Self {
        Self {
            pickup,
            revision,
            end: None,
        }
    }
    pub(super) fn receive(&mut self, contact: Contact, revision: u64) {
        self.end = Some(End::Received(contact, revision));
    }
    pub(super) fn receivable(self, clock: u64) -> bool {
        self.end.is_none()
            && clock
                .checked_sub(self.pickup.clock)
                .is_some_and(|elapsed| elapsed < BUDGET)
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.pickup.encode(w);
        w.u64(self.revision);
        match self.end {
            None => w.u8(0),
            Some(End::Received(at, r)) => {
                w.u8(1);
                at.encode(w);
                w.u64(r);
            }
            Some(End::Lost { clock, revision }) => {
                w.u8(2);
                w.u64(clock);
                w.u64(revision);
            }
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let pickup = Contact::decode(r)?;
        let revision = r.u64()?;
        let end = match r.u8()? {
            0 => None,
            1 => Some(End::Received(Contact::decode(r)?, r.u64()?)),
            2 => Some(End::Lost {
                clock: r.u64()?,
                revision: r.u64()?,
            }),
            _ => return Err(INVALID),
        };
        Ok(Self {
            pickup,
            revision,
            end,
        })
    }
    pub(in crate::flight) fn received(self) -> Option<(Contact, u64)> {
        if let Some(End::Received(at, revision)) = self.end {
            Some((at, revision))
        } else {
            None
        }
    }
    pub(super) fn aboard(self) -> bool {
        self.end.is_none()
    }
    pub(in crate::flight) fn validate(self, c: Commission, w: &World) -> Result<(), SaveError> {
        self.validate_leg(
            (c.dock, c.tick, c.account_revision),
            w,
            SystemId::RENAS,
            SystemId::NAVIDOR,
            Some(BUDGET),
        )
    }
    pub(in crate::flight) fn validate_workshop(
        self,
        clinic: Self,
        w: &World,
    ) -> Result<(), SaveError> {
        let (at, revision) = clinic.received().ok_or(INVALID)?;
        self.validate_leg(
            (at.dock, at.tick, revision),
            w,
            SystemId::ENMADAN,
            SystemId::RENAS,
            None,
        )
    }
    pub(in crate::flight) fn validate_key(
        self,
        cassette: Self,
        world: &World,
    ) -> Result<(), SaveError> {
        let (at, revision) = cassette.received().ok_or(INVALID)?;
        if let Some((receiver, _)) = self.received()
            && (!world.ark_ready_at_lareria()
                || receiver.dock.ship() != self.pickup.dock.ship()
                || world
                    .c08
                    .final_leg
                    .course
                    .berth
                    .is_none_or(|tick| tick > receiver.tick))
        {
            return Err(SaveError::InvalidState(
                "vault key return requires the ark reception",
            ));
        }
        self.validate_leg(
            (at.dock, at.tick, revision),
            world,
            SystemId::ENLIRIN,
            SystemId::LARERIA,
            None,
        )
    }
    fn validate_leg(
        self,
        (prior_dock, prior_tick, prior_revision): (crate::navigation::DockContext, u64, u64),
        w: &World,
        source: SystemId,
        receiver: SystemId,
        cooling: Option<u64>,
    ) -> Result<(), SaveError> {
        let p = self.pickup;
        p.validate(source, w)?;
        if p.tick <= prior_tick
            || p.dock.ship() != prior_dock.ship()
            || p.dock.visit() <= prior_dock.visit()
            || self.revision <= prior_revision
            || self.end.is_some_and(|end| end.revision() <= self.revision)
        {
            return Err(INVALID);
        }
        match self.end {
            None if !w.pulse.alive() => Err(INVALID),
            Some(End::Received(at, _)) => {
                at.validate(receiver, w)?;
                if at.dock.visit() <= p.dock.visit()
                    || at.tick <= p.tick
                    || at.clock <= p.clock
                    || cooling.is_some_and(|budget| at.clock - p.clock >= budget)
                {
                    return Err(INVALID);
                }
                Ok(())
            }
            Some(End::Lost { clock, .. })
                if w.pulse.alive() || clock < p.clock || clock != w.combat.physical_tick() =>
            {
                Err(INVALID)
            }
            _ => Ok(()),
        }
    }
}

impl State {
    pub(in crate::flight) fn active_tonnes(&self) -> u16 {
        u16::from(self.sample.is_some_and(Consignment::aboard))
            + u16::from(self.cassette.is_some_and(Consignment::aboard))
            + u16::from(self.seed_key.is_some_and(Consignment::aboard))
            + u16::from(
                self.recorder.is_some_and(|r| r.lost.is_none()) && self.crew_received.is_none(),
            )
    }
    pub(in crate::flight) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        self.sample
            .into_iter()
            .chain(self.cassette)
            .chain(self.seed_key)
            .flat_map(|s| std::iter::once((s.revision, 1)).chain(s.end.map(|e| (e.revision(), -1))))
            .chain(self.recorder.into_iter().flat_map(|r| r.mass()))
            .chain(self.crew_received.map(|received| (received.revision, -1)))
    }
    pub(in crate::flight) fn account_events(&self) -> impl Iterator<Item = AccountEvent> {
        self.mass_events()
            .map(|(revision, _)| AccountEvent {
                revision,
                effect: AccountEffect::Reward(0),
            })
            .chain(self.exchange.payment().map(|revision| AccountEvent {
                revision,
                effect: AccountEffect::Reward(self.exchange.reward()),
            }))
    }
}
impl World {
    pub fn wayfarer_clinic_ticks_remaining(&self) -> Option<u64> {
        let sample = self.c08.sample?;
        if sample.end.is_some() {
            return None;
        }
        Some(
            BUDGET.saturating_sub(
                self.combat
                    .physical_tick()
                    .checked_sub(sample.pickup.clock)?,
            ),
        )
    }

    pub fn wayfarer_clinic_state(&self) -> Option<&'static str> {
        let sample = self.c08.sample?;
        Some(match sample.end {
            Some(End::Received(..)) => {
                "Navidor received the original sealed sample. Report to Enmadan."
            }
            Some(End::Lost { .. }) => "The original clinic sample was lost with its carrier.",
            None if sample.receivable(self.combat.physical_tick()) => {
                "The sealed Renas sample is aboard. Deliver it to Navidor."
            }
            None => "The cooling allowance expired. Navidor refuses the spoiled sample.",
        })
    }
    pub fn wayfarer_vault_key_state(&self) -> Option<&'static str> {
        let key = self.c08.seed_key?;
        Some(if key.aboard() {
            "Enlirin's original 1 t vault key is on loan for the Lareria ark reception."
        } else if key.received().is_some() {
            "Lareria received forty seed tonnes and six crew. The original vault key and unused custodian escrow have been returned."
        } else {
            "Enlirin's original vault key was lost with its carrier."
        })
    }
    pub fn wayfarer_workshop_state(&self) -> Option<&'static str> {
        let cassette = self.c08.cassette?;
        Some(match cassette.end {
            None => "Enmadan owns this 1 t cassette. Diagnosis: FAILED, open relay.",
            Some(End::Received(..)) => {
                "Renas restored relay continuity. Enmadan's original unit was returned."
            }
            Some(End::Lost { .. }) => {
                "The original failed workshop cassette was lost with its carrier."
            }
        })
    }

    pub(in crate::flight) fn observe_c08_clinic(&mut self) {
        if self.pulse.alive() || self.c08.active_tonnes() == 0 {
            return;
        }
        if let (Some(r), Some(a)) = (&mut self.c08.recorder, &mut self.commander_account)
            && r.lost.is_none()
            && self.c08.crew_received.is_none()
        {
            r.lost = Some((self.combat.physical_tick(), a.release_service_cargo(1)));
            return;
        }
        let aboard = [
            &mut self.c08.sample,
            &mut self.c08.cassette,
            &mut self.c08.seed_key,
        ]
        .into_iter()
        .flatten()
        .find(|s| s.aboard());
        if let (Some(s), Some(a)) = (aboard, &mut self.commander_account) {
            s.end = Some(End::Lost {
                clock: self.combat.physical_tick(),
                revision: a.release_service_cargo(1),
            });
        }
    }
}
