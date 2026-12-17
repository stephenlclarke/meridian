//! Original station-passenger loss is derived from the accepted terminal World.
use super::{PassengerIdentity, cabins::fitted_cabin};
use crate::flight::{CombatIdentity, FlightMode, World};
use crate::navigation::DockContext;

pub(super) static CABIN_JOURNEY: (&str, [(&str, &str); 2]) = (
    "avenor-cabin-journey-01",
    [("mira-talen", "Mira Talen"), ("oren-vey", "Oren Vey")],
);
pub(super) static ORBITAL_OUTLOOK: (&str, [(&str, &str); 2]) = (
    "avenor-orbital-outlook-01",
    [("lysa-renn", "Lysa Renn"), ("tovan-hale", "Tovan Hale")],
);
pub(super) static CUSTODY_RESCUE: (&str, [(&str, &str); 2]) = (
    "cedamar-rescue-01",
    [("neri-voss", "Neri Voss"), ("ilan-rook", "Ilan Rook")],
);
static ORBITAL_EVACUATION: (&str, [(&str, &str); 4]) = (
    "avenor-orbital-evacuation-01",
    [
        ("sera-venn", "Sera Venn"),
        ("tavi-noll", "Tavi Noll"),
        ("eren-pell", "Eren Pell"),
        ("mara-quill", "Mara Quill"),
    ],
);

/// Historical witness for the same original people and cabin assignments.
/// A receipt describes the accepted terminal state and grants no action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassengerLossReceipt<const N: usize> {
    pub boarding_revision: u64,
    pub boarding: DockContext,
    pub people: [PassengerIdentity; N],
    pub cabins: [u64; N],
    pub carrier: CombatIdentity,
    pub tick: u64,
    pub physical_tick: u64,
}

impl World {
    pub(in crate::flight) fn original_passenger_carrier_destroyed(&self) -> bool {
        self.state.mode != FlightMode::Docked && !self.pulse.alive()
    }

    /// Family ledgers supply an already validated active boarding and its exact roster.
    /// The common World owner checks its own fatal state, carrier and fitted cabins.
    pub(in crate::flight) fn original_passenger_hull_loss<const N: usize>(
        &self,
        boarding_revision: u64,
        boarding: DockContext,
        people: [PassengerIdentity; N],
        cabins: [u64; N],
    ) -> Option<PassengerLossReceipt<N>> {
        if !self.original_passenger_carrier_destroyed() {
            return None;
        }
        let carrier = self.combat_identity()?;
        let account = self.commander_account.as_ref()?;
        let tick = self.state.tick;
        let batch = people.first()?.batch;
        let original = if batch == CABIN_JOURNEY.0 {
            CABIN_JOURNEY.1.as_slice()
        } else if batch == ORBITAL_OUTLOOK.0 {
            ORBITAL_OUTLOOK.1.as_slice()
        } else if batch == CUSTODY_RESCUE.0 {
            CUSTODY_RESCUE.1.as_slice()
        } else if batch == ORBITAL_EVACUATION.0 {
            ORBITAL_EVACUATION.1.as_slice()
        } else {
            return None;
        };
        if boarding_revision == 0
            || boarding_revision > account.revision()
            || boarding.owner().seed() != carrier.owner
            || boarding.ship().ordinal() != carrier.hull
            || boarding.visit() >= carrier.visit
            || boarding.tick() >= tick
            || original.len() != N
            || self.jump_journal.system_at_visit(carrier.visit, tick).ok() != Some(carrier.system)
        {
            return None;
        }
        self.jump_journal
            .validate_passenger_berth(boarding, boarding.tick())
            .ok()?;
        let boarding_fit = self
            .modular
            .ledger_at_revision(carrier.owner, boarding_revision)
            .ok()?;
        let equipment = self.modular.ledger_at(carrier.owner, tick, carrier.visit)?;
        for (index, (person, cabin)) in people.iter().zip(cabins).enumerate() {
            if person.owner != carrier.owner
                || person.batch != batch
                || (person.person, person.name) != original[index]
                || cabins[..index].contains(&cabin)
                || [&boarding_fit, &equipment].into_iter().any(|fit| {
                    !fit.items.iter().any(|item| {
                        item.id == cabin
                            && fitted_cabin(item).is_some_and(super::CabinGrade::supports_awake)
                    })
                })
            {
                return None;
            }
        }
        Some(PassengerLossReceipt {
            boarding_revision,
            boarding,
            people,
            cabins,
            carrier,
            tick,
            physical_tick: self.combat.physical_tick(),
        })
    }
}
