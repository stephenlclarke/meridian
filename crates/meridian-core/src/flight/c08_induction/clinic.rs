//! One commander-bound original Renas sample and its integral sealed cooler.
//! Stock index zero is the only original unit issued by the development pack.
use super::{Commission, State};
use crate::flight::cold_chain::Contact;
use crate::flight::{AccountEffect, AccountEvent, World};
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};

const BUDGET: u64 = 1800 * 60;
const INVALID: SaveError = SaveError::InvalidState("C08 original sealed clinic sample");

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Sample {
    pickup: Contact,
    revision: u64,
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

impl Sample {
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
    pub(in crate::flight) fn validate(self, c: Commission, w: &World) -> Result<(), SaveError> {
        let p = self.pickup;
        p.validate(SystemId::RENAS, w)?;
        if p.tick <= c.tick
            || p.dock.ship() != c.dock.ship()
            || p.dock.visit() <= c.dock.visit()
            || self.revision <= c.account_revision
            || self.end.is_some_and(|end| end.revision() <= self.revision)
        {
            return Err(INVALID);
        }
        match self.end {
            None if !w.pulse.alive() => Err(INVALID),
            Some(End::Received(at, _)) => {
                at.validate(SystemId::NAVIDOR, w)?;
                if at.dock.visit() <= p.dock.visit()
                    || at.tick <= p.tick
                    || at.clock <= p.clock
                    || at.clock - p.clock >= BUDGET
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
        u16::from(self.sample.is_some_and(|s| s.end.is_none()))
    }
    pub(in crate::flight) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        self.sample
            .into_iter()
            .flat_map(|s| std::iter::once((s.revision, 1)).chain(s.end.map(|e| (e.revision(), -1))))
    }
    pub(in crate::flight) fn account_events(&self) -> impl Iterator<Item = AccountEvent> {
        self.mass_events().map(|(revision, _)| AccountEvent {
            revision,
            effect: AccountEffect::Reward(0),
        })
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
    pub(in crate::flight) fn observe_c08_clinic(&mut self) {
        if self.pulse.alive() || self.c08.active_tonnes() == 0 {
            return;
        }
        if let (Some(s), Some(a)) = (&mut self.c08.sample, &mut self.commander_account) {
            s.end = Some(End::Lost {
                clock: self.combat.physical_tick(),
                revision: a.release_clinic_tonne(),
            });
        }
    }
}
