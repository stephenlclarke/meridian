//! Original common-project passenger accommodation layouts.
use super::passenger_loss::{CABIN_JOURNEY, ORBITAL_OUTLOOK};
use super::{
    Event, Ledger, ModuleAction, ModuleError, ModuleKind, ModuleSlot, OwnedModule,
    PassengerLossReceipt, State, World,
};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::SaveError;
use crate::station_services::{self as services, AccountProjection, Reservations};

pub const CABIN_TONNES: u16 = 5;
pub const PASSAGE_REWARD_TENTHS: u32 = 6_100;
pub const PASSAGE_CLUE_ID: &str = "l337.unwritten-route/clue/cabin-journey-family-trace";
const MAX_PASSAGE_FUEL: u16 = 410;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassengerAction {
    RequestReplies,
    Board,
    Receive,
    Cancel,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PassageStatus {
    #[default]
    Waiting,
    Refused,
    Accepted,
    Aboard,
    Delivered,
    Cancelled,
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassengerIdentity {
    pub owner: u64,
    pub batch: &'static str,
    pub person: &'static str,
    pub name: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassengerJourneySnapshot {
    pub people: [PassengerIdentity; 2],
    pub status: PassageStatus,
    pub requests: u8,
    /// One private place (ordinal zero) in each separately identified cabin.
    pub cabins: Option<[u64; 2]>,
    pub reply_is_current: bool,
    pub terminal: Option<PassageTerminalReceipt>,
    pub clue: Option<PassageTerminalReceipt>,
    pub loss: Option<PassengerLossReceipt<2>>,
}

/// An owner-bound receipt reconstructed only from validated accepted boarding and terminal
/// events, including the independent accepted berth proofs and the exact private cabin IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassageTerminalReceipt {
    pub owner: u64,
    pub hull: u64,
    pub boarding_revision: u64,
    pub terminal_revision: u64,
    pub boarding: DockContext,
    pub receiving: DockContext,
    pub cabins: [u64; 2],
    pub status: PassageStatus,
    outlook: bool,
}

impl PassageTerminalReceipt {
    pub const fn clue_id(self) -> Option<&'static str> {
        if matches!(self.status, PassageStatus::Delivered) {
            Some(if self.outlook {
                super::outlook::CLUE
            } else {
                PASSAGE_CLUE_ID
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CabinStatus {
    pub item: u64,
    pub grade: CabinGrade,
    pub fitted: bool,
    pub life_support_working: bool,
    pub stasis_working: bool,
    pub passenger: Option<PassengerIdentity>,
    pub free_awake_places: u16,
    pub free_stasis_places: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offer {
    dock: DockContext,
    epoch: u64,
    fit_revision: u64,
}

#[derive(Debug, Default)]
pub(super) struct Passage {
    status: PassageStatus,
    requests: u8,
    cabins: Option<[u64; 2]>,
    offer: Option<Offer>,
    boarding: Option<(u64, DockContext)>,
    terminal: Option<PassageTerminalReceipt>,
    pub(super) events: u64,
}

impl Passage {
    pub(super) fn boarding(&self) -> Option<(u64, DockContext)> {
        (self.status == PassageStatus::Aboard)
            .then_some(self.boarding)
            .flatten()
    }

    pub(super) fn occupied(&self, item: u64) -> bool {
        self.status == PassageStatus::Aboard && self.cabins.is_some_and(|ids| ids.contains(&item))
    }

    pub(super) fn expire_conflicting_offer(&mut self, occupied: &[u64]) {
        if self.status == PassageStatus::Accepted
            && self
                .cabins
                .is_some_and(|cabins| cabins.iter().any(|id| occupied.contains(id)))
        {
            self.offer = None;
        }
    }

    pub(super) fn reward(&self, fee: u32) -> u32 {
        if self.status == PassageStatus::Delivered {
            fee
        } else {
            0
        }
    }

    fn current(&self, dock: Option<DockContext>, epoch: u64, revision: u64) -> bool {
        self.offer.is_some_and(|offer| {
            Some(offer.dock) == dock && offer.epoch == epoch && offer.fit_revision == revision
        })
    }

    fn snapshot(
        &self,
        world: &World,
        revision: u64,
        outlook: bool,
    ) -> Option<PassengerJourneySnapshot> {
        let owner = world.combat_identity()?.owner;
        let dock = world.current_dock_context();
        let epoch = world.freight_session.as_ref()?.epoch();
        let (batch, people) = if outlook {
            ORBITAL_OUTLOOK
        } else {
            CABIN_JOURNEY
        };
        let people = people.map(|(person, name)| PassengerIdentity {
            owner,
            batch,
            person,
            name,
        });
        let loss =
            self.boarding()
                .zip(self.cabins)
                .and_then(|((boarding_revision, boarding), cabins)| {
                    world.original_passenger_hull_loss(boarding_revision, boarding, people, cabins)
                });
        Some(PassengerJourneySnapshot {
            people,
            status: if loss.is_some() {
                PassageStatus::Lost
            } else {
                self.status
            },
            requests: self.requests,
            cabins: self.cabins,
            reply_is_current: matches!(
                self.status,
                PassageStatus::Accepted | PassageStatus::Refused
            ) && self.current(dock, epoch, revision),
            terminal: self.terminal,
            clue: self.terminal.filter(|receipt| receipt.clue_id().is_some()),
            loss,
        })
    }
}

/// Passage actions need no caller-supplied passenger, cabin, fuel or epoch.
/// Receipt data uses the existing event item field only for this event family.
pub(super) fn receipt_data(world: &World, action: PassengerAction) -> Result<u64, ModuleError> {
    if matches!(action, PassengerAction::Receive | PassengerAction::Cancel) {
        return Ok(0);
    }
    let epoch = world
        .freight_session
        .as_ref()
        .ok_or(ModuleError::NoCommander)?
        .epoch();
    let fuel = world
        .commander_account
        .as_ref()
        .ok_or(ModuleError::NoCommander)?
        .fuel_tenths();
    pack_receipt(epoch, fuel)
}

pub(super) fn pack_receipt(epoch: u64, fuel: u16) -> Result<u64, ModuleError> {
    if epoch == 0 || fuel > MAX_PASSAGE_FUEL {
        return Err(ModuleError::PassageConsent);
    }
    epoch
        .checked_mul(1 << 16)
        .and_then(|value| value.checked_add(u64::from(fuel)))
        .ok_or(ModuleError::SequenceExhausted)
}

pub(super) fn receipt_epoch(item: u64) -> u64 {
    item >> 16
}

pub(super) fn receipt_fuel(item: u64) -> Option<u16> {
    let fuel = item as u16;
    (receipt_epoch(item) > 0 && fuel <= MAX_PASSAGE_FUEL).then_some(fuel)
}

impl Ledger {
    pub(in crate::flight) fn validate_passenger_hull_losses(
        &self,
        world: &World,
    ) -> Result<(), SaveError> {
        if world.original_passenger_carrier_destroyed() {
            self.evacuation.validate_loss(world)?;
            for (passage, outlook) in [(&self.passage, false), (&self.outlook, true)] {
                if passage.boarding().is_some()
                    && passage
                        .snapshot(world, self.revision, outlook)
                        .and_then(|snapshot| snapshot.loss)
                        .is_none()
                {
                    return Err(SaveError::InvalidState("original passenger carrier loss"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_passage(
        &mut self,
        event: Event,
        action: PassengerAction,
        outlook: bool,
    ) -> Result<(), ModuleError> {
        use PassageStatus as Status;
        use PassengerAction as Action;
        let reach = self.jump_reach_ly();
        let has_targeting = self.fitted(ModuleSlot::Targeting).is_some();
        let (passage, other) = if outlook {
            (&mut self.outlook, &self.passage)
        } else {
            (&mut self.passage, &self.outlook)
        };
        if matches!(passage.status, Status::Delivered | Status::Cancelled) {
            return Err(ModuleError::PassageClosed);
        }
        match action {
            Action::RequestReplies | Action::Board => {
                if event.dock.system() != SystemId::AVENOR || passage.status == Status::Aboard {
                    return Err(ModuleError::BerthRequired);
                }
                let fuel = receipt_fuel(event.item).ok_or(ModuleError::PassageConsent)?;
                let epoch = receipt_epoch(event.item);
                let mut ids = self
                    .items
                    .iter()
                    .filter(|item| fitted_cabin(item).is_some_and(CabinGrade::supports_awake))
                    .filter(|item| {
                        !other.occupied(item.id)
                            && !self.evacuation.occupied(item.id)
                            && !self.rescue.reserved(item.id)
                    })
                    .map(|item| item.id);
                let eligible = ids.next().zip(ids.next()).map(|(a, b)| [a, b]);
                let eligible = eligible.filter(|_| {
                    fuel >= crate::freight::g02::DEPARTURE_FUEL_TENTHS * if outlook { 2 } else { 1 }
                        && reach >= crate::freight::g02::ROUTE_DISTANCE_LY
                        && (!outlook || has_targeting)
                });
                if action == Action::RequestReplies {
                    if passage.requests >= 64 {
                        return Err(ModuleError::Capacity);
                    }
                    passage.requests += 1;
                    passage.cabins = eligible;
                    passage.status = if eligible.is_some() {
                        Status::Accepted
                    } else {
                        Status::Refused
                    };
                    passage.offer = Some(Offer {
                        dock: event.dock,
                        epoch,
                        fit_revision: self.revision,
                    });
                } else if passage.status != Status::Accepted
                    || passage.cabins != eligible
                    || !passage.current(Some(event.dock), epoch, self.revision)
                {
                    return Err(ModuleError::PassageConsent);
                } else {
                    self.evacuation
                        .expire_conflicting_offer(&eligible.ok_or(ModuleError::PassageConsent)?);
                    passage.status = Status::Aboard;
                    passage.boarding = Some((event.revision, event.dock));
                }
            }
            Action::Receive | Action::Cancel => {
                if event.item != 0 || passage.status != Status::Aboard {
                    return Err(ModuleError::PassageConsent);
                }
                let source = passage.offer.ok_or(ModuleError::PassageConsent)?.dock;
                let system = if action == Action::Receive && !outlook {
                    SystemId::RENAS
                } else {
                    SystemId::AVENOR
                };
                if event.dock.system() != system
                    || (action == Action::Receive && event.dock.visit() <= source.visit())
                    || (outlook
                        && (event.dock.origin() != DockOrigin::PhysicalEntry
                            || event.dock.sequence() <= source.sequence()))
                {
                    return Err(ModuleError::BerthRequired);
                }
                passage.status = if action == Action::Receive {
                    Status::Delivered
                } else {
                    Status::Cancelled
                };
                let (boarding_revision, boarding) =
                    passage.boarding.ok_or(ModuleError::PassageConsent)?;
                passage.terminal = Some(PassageTerminalReceipt {
                    owner: event.dock.owner().seed(),
                    hull: event.dock.ship().ordinal(),
                    boarding_revision,
                    terminal_revision: event.revision,
                    boarding,
                    receiving: event.dock,
                    cabins: passage.cabins.ok_or(ModuleError::PassageConsent)?,
                    status: passage.status,
                    outlook,
                });
            }
        }
        passage.events = passage
            .events
            .checked_add(1)
            .ok_or(ModuleError::SequenceExhausted)?;
        Ok(())
    }
}

impl State {
    /// The World only keeps admitted events. This inexpensive projection avoids full account,
    /// station and navigation validation every time flight or trading reads the remaining hold.
    /// Candidate saves separately reconcile the complete ledger before publication.
    pub(in crate::flight) fn contract_hold_tonnes(
        &self,
        carrier_destroyed: bool,
    ) -> Result<u16, services::Error> {
        let mut fitted = std::collections::BTreeMap::new();
        for event in &self.events {
            match event.action {
                ModuleAction::Purchase {
                    kind: ModuleKind::Cabin(_),
                } => {
                    fitted.insert(event.item, true);
                }
                ModuleAction::Store { item } => {
                    if let Some(value) = fitted.get_mut(&item) {
                        *value = false;
                    }
                }
                ModuleAction::Install { item, .. } => {
                    if let Some(value) = fitted.get_mut(&item) {
                        *value = true;
                    }
                }
                _ => {}
            }
        }
        u16::try_from(fitted.values().filter(|value| **value).count())
            .ok()
            .and_then(|count| count.checked_mul(CABIN_TONNES))
            .and_then(|mass| mass.checked_add(self.dispatch_occupancy(carrier_destroyed).1 as u16))
            .and_then(|mass| mass.checked_add(self.bonded_occupancy(carrier_destroyed).1))
            .and_then(|mass| mass.checked_add(u16::from(self.rescue_active())))
            .ok_or(services::Error::InvalidAccount)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CabinGrade {
    PackedStasis,
    Economy,
    Standard,
    Luxury,
    SingleStateroom,
    DoubleStateroom,
}

impl CabinGrade {
    pub const ALL: [Self; 6] = [
        Self::PackedStasis,
        Self::Economy,
        Self::Standard,
        Self::Luxury,
        Self::SingleStateroom,
        Self::DoubleStateroom,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::PackedStasis => "Packed Stasis Cabin",
            Self::Economy => "Economy Cabin",
            Self::Standard => "Standard Cabin",
            Self::Luxury => "Luxury Cabin",
            Self::SingleStateroom => "Single Stateroom",
            Self::DoubleStateroom => "Double Stateroom",
        }
    }

    pub const fn places(self) -> u16 {
        [20, 8, 4, 2, 1, 2][self as usize]
    }

    pub const fn price_tenths(self) -> u32 {
        [10_000, 25_000, 50_000, 100_000, 200_000, 200_000][self as usize]
    }

    pub const fn supports_awake(self) -> bool {
        !matches!(self, Self::PackedStasis)
    }
}

pub(super) fn fitted_cabin(item: &OwnedModule) -> Option<CabinGrade> {
    if item.slot != Some(ModuleSlot::PassengerCabin) {
        return None;
    }
    match item.kind {
        ModuleKind::Cabin(grade) => Some(grade),
        _ => None,
    }
}

impl Ledger {
    pub(in crate::flight) fn contract_hold_tonnes(&self) -> u16 {
        self.items.iter().filter_map(fitted_cabin).count() as u16 * CABIN_TONNES
            + u16::from(self.dispatch.active().is_some())
            + self.bonded.active().map_or(0, |r| r.remaining())
            + u16::from(self.rescue.active())
    }
}

pub(in crate::flight) fn add_contract_hold_mass(
    projection: AccountProjection,
    tonnes: u16,
) -> Result<AccountProjection, services::Error> {
    Reservations {
        capacity: tonnes,
        commodity: None,
    }
    .apply(projection)
}

impl World {
    pub(in crate::flight) fn contract_hold_tonnes(&self) -> Result<u16, services::Error> {
        self.modular
            .contract_hold_tonnes(self.dispatch_carrier_destroyed())
    }

    pub fn passenger_journey_snapshot(&self) -> Option<PassengerJourneySnapshot> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        ledger.passage.snapshot(self, ledger.revision, false)
    }

    /// The original life-support and stasis flags are healthy at purchase. A destroyed carrier
    /// has no working cabin systems. Independent cabin-component deterioration remains separate.
    pub fn passenger_cabins(&self) -> Option<Vec<CabinStatus>> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        let journey = ledger.passage.snapshot(self, ledger.revision, false)?;
        let outlook = ledger.outlook.snapshot(self, ledger.revision, true)?;
        let working = self.pulse.alive();
        Some(
            ledger
                .items
                .iter()
                .filter_map(|item| {
                    let ModuleKind::Cabin(grade) = item.kind else {
                        return None;
                    };
                    let fitted = item.slot == Some(ModuleSlot::PassengerCabin);
                    let passenger = if working && ledger.passage.occupied(item.id) {
                        journey
                            .cabins
                            .and_then(|ids| ids.iter().position(|id| *id == item.id))
                            .map(|index| journey.people[index])
                    } else if working && ledger.outlook.occupied(item.id) {
                        outlook
                            .cabins
                            .and_then(|ids| ids.iter().position(|id| *id == item.id))
                            .map(|index| outlook.people[index])
                    } else if working {
                        ledger
                            .evacuation
                            .occupant(item.id)
                            .or_else(|| ledger.rescue.occupant(item.id))
                    } else {
                        None
                    };
                    let available = if working
                        && fitted
                        && passenger.is_none()
                        && !ledger.rescue.reserved(item.id)
                    {
                        grade.places()
                    } else {
                        0
                    };
                    Some(CabinStatus {
                        item: item.id,
                        grade,
                        fitted,
                        life_support_working: working,
                        stasis_working: working,
                        passenger,
                        free_awake_places: if grade.supports_awake() { available } else { 0 },
                        free_stasis_places: available,
                    })
                })
                .collect(),
        )
    }

    pub fn outlook_passengers(&self) -> Option<PassengerJourneySnapshot> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        ledger.outlook.snapshot(self, ledger.revision, true)
    }
}
