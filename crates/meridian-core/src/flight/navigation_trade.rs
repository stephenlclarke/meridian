//! Original T04. World-owned ordinary transactions create identified tonne and journey evidence.
use super::World;
use crate::freight::g02::CommanderAccount;
use crate::navigation::{DockContext, SystemId};
use crate::save::{Reader, SaveError, Writer};
use crate::station_services::{self as services, CommodityId, StationMarkets};

mod actions;
mod market;
mod persistence;
pub use market::PreparedCommodityTrade;
pub(super) use persistence::stock_at;

const MAX_RECORDS: usize = 128;
const MAX_ACTIVE: usize = 3;
const MAX_RECEIPTS: usize = 64;
const INVALID: SaveError =
    SaveError::InvalidState("T04 plan, identified tonne or transaction chronology");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationTradeAction {
    Accept,
    Plan {
        destination: SystemId,
        commodity: CommodityId,
    },
    Receive,
    Cancel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationTradeOutcome {
    Complete,
    Abandoned,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationTradeError {
    NoCommander,
    StaleReview,
    Paused,
    BerthRequired,
    AlreadyActive,
    NoActiveAttempt,
    AlreadyPlanned,
    PlanRequired,
    UnsupportedRoute,
    CommodityRequired,
    CargoPresent,
    Capacity,
    Stock,
    Credits,
    Fuel,
    TestFit,
    FitOrStockChanged,
    NotReady,
    ReceiptCapacity,
    CreditOverflow,
    SingleUnitRequired,
    Service(services::Error),
    Save(SaveError),
}
impl core::fmt::Display for NavigationTradeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "navigation trade practice refused: {self:?}")
    }
}
impl std::error::Error for NavigationTradeError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationTradeId {
    owner: u64,
    ordinal: u8,
}
impl NavigationTradeId {
    pub fn owner(self) -> u64 {
        self.owner
    }
    pub fn ordinal(self) -> u8 {
        self.ordinal
    }
}
/// Identity is the actual original purchase transaction, never an aggregate cargo label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationTonneId {
    owner: u64,
    attempt: u8,
    transaction: u64,
}
impl NavigationTonneId {
    pub fn owner(self) -> u64 {
        self.owner
    }
    pub fn attempt(self) -> u8 {
        self.attempt
    }
    pub fn transaction(self) -> u64 {
        self.transaction
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationTradeReview {
    action: NavigationTradeAction,
    dock: DockContext,
    tick: u64,
    epoch: u64,
    fingerprint: u64,
    plan: Option<Plan>,
}
impl NavigationTradeReview {
    pub fn action(self) -> NavigationTradeAction {
        self.action
    }
    pub fn plan(self) -> Option<NavigationTradePlanSnapshot> {
        self.plan.map(Plan::snapshot)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationTradePlanSnapshot {
    pub destination: SystemId,
    pub commodity: CommodityId,
    pub price_tenths: u32,
    pub stock: u64,
    pub distance_ly: f64,
    pub fuel_debit: u16,
    pub confirmed_tick: u64,
    pub capacity_tonnes: u16,
    pub cargo_tonnes: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationTradeTrace {
    pub source_id: &'static str,
    pub clue_id: &'static str,
    pub receipt_id: &'static str,
    pub attempt: NavigationTradeId,
    pub confirmed_tick: u64,
    pub dock_sequence: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationTradeMarketSnapshot {
    pub tonne: NavigationTonneId,
    pub dock: DockContext,
    pub tick: u64,
    pub transaction: u64,
    pub price_tenths: u32,
    pub stock_before: u64,
    pub stock_after: u64,
    pub cargo_before: u64,
    pub cargo_after: u64,
    pub credits_before: u32,
    pub credits_after: u32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationTradeAttemptSnapshot {
    pub id: NavigationTradeId,
    pub issuing_dock: DockContext,
    pub accepted_tick: u64,
    pub plan: Option<NavigationTradePlanSnapshot>,
    pub buy: Option<NavigationTradeMarketSnapshot>,
    pub held_tonne: Option<NavigationTonneId>,
    pub sale: Option<NavigationTradeMarketSnapshot>,
    pub journeys: usize,
    pub outbound_leg_recorded: bool,
    pub fuel_units_used: u32,
    pub fuel_paid_tenths: u32,
    pub cash_difference_tenths: Option<i64>,
    pub outcome: Option<NavigationTradeOutcome>,
    pub terminal_tick: Option<u64>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationTradeSnapshot {
    pub attempts: Vec<NavigationTradeAttemptSnapshot>,
    pub active: Option<NavigationTradeId>,
    pub reserved_capacity_tonnes: u16,
    pub ready: bool,
    pub sale_arrival_current: bool,
    pub return_arrival_current: bool,
    pub sale_berth_ready: bool,
    pub trace: Option<NavigationTradeTrace>,
    pub active_services: usize,
    pub retained_mission_records: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fit {
    inventory: u64,
    items: [Option<u64>; 8],
    equipment_revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    destination: SystemId,
    commodity: CommodityId,
    confirmed_tick: u64,
    fit: Fit,
    capacity: u16,
    cargo: u16,
    price: u32,
    stock: u64,
    distance: f64,
    fuel_debit: u16,
    fuel_at_plan: u16,
    refilled_at_plan: u64,
    credits_at_plan: u32,
    account_revision: u64,
    market_revision: u64,
    bought: u64,
    sold: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Balance {
    stock: u64,
    cargo: u64,
    credits: u32,
    bought: u64,
    sold: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trade {
    tonne: NavigationTonneId,
    dock: DockContext,
    tick: u64,
    transaction: u64,
    account_revision: u64,
    jump_sequence: u64,
    fuel_at_trade: u16,
    price: u32,
    before: Balance,
    after: Balance,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Journey {
    tick: u64,
    account_revision: u64,
    jump: u64,
    origin: SystemId,
    destination: SystemId,
    source_visit: u64,
    arrival_visit: u64,
    fuel_before: u16,
    fuel_after: u16,
    debit: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fuel {
    tick: u64,
    dock: DockContext,
    transaction: u64,
    account_revision: u64,
    ordinal: u64,
    units_before: u16,
    units_after: u16,
    credits_before: u32,
    credits_after: u32,
    paid: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FuelAnchor {
    refilled_units: u64,
    fuel: u16,
    jump: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Terminal {
    tick: u64,
    dock: DockContext,
    outcome: NavigationTradeOutcome,
    fuel: FuelAnchor,
    account_revision: Option<u64>,
}
#[derive(Debug, Clone, PartialEq)]
struct Attempt {
    dock: DockContext,
    accepted_tick: u64,
    accepted_account_revision: Option<u64>,
    plan: Option<Plan>,
    buy: Option<Trade>,
    journeys: Vec<Journey>,
    fuel: Vec<Fuel>,
    sale: Option<Trade>,
    terminal: Option<Terminal>,
}
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct State {
    attempts: Vec<Attempt>,
    trace: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct ReservationInterval {
    pub start: u64,
    pub end_exclusive: Option<u64>,
    pub cargo_at_plan: u16,
    pub capacity_at_plan: u16,
}

impl ReservationInterval {
    pub fn contains(self, revision: u64) -> bool {
        revision >= self.start && self.end_exclusive.is_none_or(|end| revision < end)
    }
}
impl State {
    #[cfg(test)]
    pub(in crate::flight) fn omit_last_reservation_release_for_test(&mut self) -> bool {
        self.attempts
            .last_mut()
            .and_then(|attempt| attempt.terminal.as_mut())
            .and_then(|terminal| terminal.account_revision.take())
            .is_some()
    }
    /// Plans reserve one tonne after their confirmed account prefix. Purchase transfers the
    /// reservation into actual cargo in the same transaction; cancellation releases it only
    /// after its recorded prefix, including any cargo or fit operation at that revision.
    pub(in crate::flight) fn reservation_intervals(
        &self,
        anchor_tick: u64,
    ) -> Result<Vec<ReservationInterval>, crate::save::SaveError> {
        let mut intervals = Vec::new();
        for attempt in &self.attempts {
            let Some(plan) = attempt.plan else {
                continue;
            };
            let end_exclusive = if let Some(buy) = attempt.buy {
                Some(buy.account_revision)
            } else if let Some(terminal) = attempt.terminal {
                match terminal.account_revision {
                    Some(revision) => Some(
                        revision
                            .checked_add(1)
                            .ok_or(crate::save::SaveError::SequenceExhausted)?,
                    ),
                    None if terminal.tick < anchor_tick => continue,
                    None => {
                        return Err(crate::save::SaveError::InvalidState(
                            "unbound historical T04 reservation release",
                        ));
                    }
                }
            } else {
                None
            };
            intervals.push(ReservationInterval {
                start: plan.account_revision,
                end_exclusive,
                cargo_at_plan: plan.cargo,
                capacity_at_plan: plan.capacity,
            });
        }
        Ok(intervals)
    }
    fn active(&self) -> Option<&Attempt> {
        self.attempts.last().filter(|a| a.terminal.is_none())
    }
    // The terminal option tag already exists. Keep room for its payload
    // (tick, dock, outcome, fuel anchor and account revision) and first trace.
    pub(super) fn outcome_reserve_bytes(&self, pending: bool) -> usize {
        const TERMINAL: usize =
            DockContext::SAVE_BYTES + 4 * size_of::<u64>() + 1 + size_of::<u16>();
        const JOURNEY_BYTES: usize = 5 * size_of::<u64>() + 2 * 3 + 3 * size_of::<u16>();
        self.active().map_or(0, |a| {
            TERMINAL
                + usize::from(self.trace.is_none())
                + JOURNEY_BYTES * usize::from(pending && a.buy.is_some())
        })
    }

    pub(super) fn carries_lesson(&self) -> bool {
        self.active().is_some_and(|a| a.buy.is_some())
    }
    pub(super) fn has_jump_receipt_room(&self) -> bool {
        self.active()
            .is_none_or(|attempt| attempt.buy.is_none() || attempt.journeys.len() < MAX_RECEIPTS)
    }

    pub(super) fn occupancy(&self) -> (usize, usize) {
        (self.attempts.len(), usize::from(self.active().is_some()))
    }
    /// T04 consent/closure do not advance the account or simulation tick; only
    /// a strictly interior retained tick proves a prior active interval.
    pub(super) fn known_active_at(&self, tick: u64, revision: u64) -> bool {
        self.attempts.iter().any(|attempt| {
            if let Some(accepted) = attempt.accepted_account_revision {
                accepted < revision
                    && attempt.terminal.is_none_or(|terminal| {
                        terminal
                            .account_revision
                            .map_or(terminal.tick > tick, |closed| closed >= revision)
                    })
            } else {
                attempt.accepted_tick < tick
                    && attempt.terminal.is_none_or(|terminal| terminal.tick > tick)
            }
        })
    }
    pub(super) fn known_acceptance_revisions(&self) -> impl Iterator<Item = u64> + '_ {
        self.attempts
            .iter()
            .filter_map(|attempt| attempt.accepted_account_revision)
    }
    pub(super) fn post_test_acceptances_have_markers(
        &self,
        first_dock_sequence: u64,
        first_tick: u64,
    ) -> bool {
        self.attempts.iter().all(|attempt| {
            let demonstrably_later =
                attempt.dock.sequence() > first_dock_sequence || attempt.accepted_tick > first_tick;
            !demonstrably_later
                || (attempt.accepted_account_revision.is_some()
                    && attempt
                        .terminal
                        .is_none_or(|terminal| terminal.account_revision.is_some()))
        })
    }
    #[cfg(test)]
    pub(super) fn clear_last_custody_markers_for_test(&mut self) {
        if let Some(attempt) = self.attempts.last_mut() {
            attempt.accepted_account_revision = None;
            if let Some(terminal) = attempt.terminal.as_mut() {
                terminal.account_revision = None;
            }
        }
    }
    pub(super) fn reservations(&self) -> services::Reservations {
        let Some(a) = self.active() else {
            return services::Reservations::default();
        };
        let Some(plan) = a.plan else {
            return services::Reservations::default();
        };
        services::Reservations {
            capacity: u16::from(a.buy.is_none()),
            commodity: a.held().then_some(plan.commodity),
        }
    }
    fn id(&self, ordinal: usize) -> NavigationTradeId {
        NavigationTradeId {
            owner: self.attempts[ordinal].dock.owner().seed(),
            ordinal: ordinal as u8,
        }
    }
    fn trace_snapshot(&self) -> Option<NavigationTradeTrace> {
        let i = usize::from(self.trace?);
        let t = self.attempts.get(i)?.terminal?;
        Some(NavigationTradeTrace {
            source_id: "l337.training/navigation-trade",
            clue_id: "navigation-trade-family-trace",
            receipt_id: "l337.unwritten-route/clue/navigation-trade-family-trace",
            attempt: self.id(i),
            confirmed_tick: t.tick,
            dock_sequence: t.dock.sequence(),
        })
    }
}
impl Attempt {
    fn held(&self) -> bool {
        self.buy.is_some() && self.sale.is_none() && self.terminal.is_none()
    }
    fn selected_journey(&self) -> Option<Journey> {
        let plan = self.plan?;
        let buy = self.buy?;
        self.journeys.iter().copied().find(|j| {
            j.origin == self.dock.system()
                && j.destination == plan.destination
                && j.debit == plan.fuel_debit
                && j.tick > buy.tick
        })
    }
    fn sale_arrival_current(&self, system: SystemId, visit: u64) -> bool {
        self.held()
            && self.plan.is_some_and(|plan| {
                system == plan.destination
                    && self.selected_journey().is_some()
                    && self.journeys.last().is_some_and(|journey| {
                        journey.destination == system && journey.arrival_visit == visit
                    })
            })
    }
    fn sale_berth_ready(&self, dock: DockContext) -> bool {
        self.sale_arrival_current(dock.system(), dock.visit())
    }
    fn ready(&self, dock: DockContext) -> bool {
        self.terminal.is_none() && self.return_receipt_ready(dock)
    }
    fn return_arrival_current(&self, system: SystemId, visit: u64) -> bool {
        self.sale
            .zip(self.journeys.last())
            .is_some_and(|(sale, last)| {
                system == self.dock.system()
                    && last.destination == system
                    && last.tick > sale.tick
                    && last.arrival_visit == visit
            })
    }
    fn return_receipt_ready(&self, dock: DockContext) -> bool {
        self.return_arrival_current(dock.system(), dock.visit())
            && same_carrier(self.dock, dock)
            && dock.origin() == crate::navigation::DockOrigin::PhysicalEntry
            && dock.sequence() > self.dock.sequence()
            && self
                .journeys
                .last()
                .is_some_and(|last| dock.tick() >= last.tick)
    }
    fn fuel_paid(&self) -> u32 {
        self.fuel.iter().map(|f| f.paid).sum()
    }
    fn fuel_used(&self) -> u32 {
        self.journeys.iter().map(|j| u32::from(j.debit)).sum()
    }
}
impl Plan {
    fn snapshot(self) -> NavigationTradePlanSnapshot {
        NavigationTradePlanSnapshot {
            destination: self.destination,
            commodity: self.commodity,
            price_tenths: self.price,
            stock: self.stock,
            distance_ly: self.distance,
            fuel_debit: self.fuel_debit,
            confirmed_tick: self.confirmed_tick,
            capacity_tonnes: self.capacity,
            cargo_tonnes: self.cargo,
        }
    }
}
impl Trade {
    fn snapshot(self) -> NavigationTradeMarketSnapshot {
        NavigationTradeMarketSnapshot {
            tonne: self.tonne,
            dock: self.dock,
            tick: self.tick,
            transaction: self.transaction,
            price_tenths: self.price,
            stock_before: self.before.stock,
            stock_after: self.after.stock,
            cargo_before: self.before.cargo,
            cargo_after: self.after.cargo,
            credits_before: self.before.credits,
            credits_after: self.after.credits,
        }
    }
}
fn same_carrier(a: DockContext, b: DockContext) -> bool {
    a.owner() == b.owner() && a.ship() == b.ship()
}
fn legal_tonne(id: CommodityId) -> bool {
    id.unit() == services::CargoUnit::Tonne
        && ![
            CommodityId::Slaves,
            CommodityId::Narcotics,
            CommodityId::Weapons,
            CommodityId::AlienItems,
        ]
        .contains(&id)
}
fn quantity(p: services::AccountProjection, id: CommodityId) -> u64 {
    if id == CommodityId::Food {
        u64::from(p.food_tonnes)
    } else {
        p.other_commodities[id.index() - 1]
    }
}
fn site(system: SystemId) -> Option<services::MarketSite> {
    super::services::service_site(system)
}

/// Complete lesson transition. The host atomically publishes bytes before committing live state.
pub struct PreparedNavigationTrade<'a> {
    world: &'a mut World,
    candidate: State,
    bytes: Vec<u8>,
}
impl PreparedNavigationTrade<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn commit(self) {
        self.world.navigation_trade = self.candidate;
    }
}
/// Ordinary commerce plus its exact lesson receipt, prepared under one exclusive World borrow.
pub struct PreparedStationService<'a> {
    world: &'a mut World,
    account: CommanderAccount,
    markets: StationMarkets,
    lesson: State,
    event: services::Event,
    bytes: Vec<u8>,
}
impl PreparedStationService<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn event(&self) -> services::Event {
        self.event
    }
    pub fn commit(self) -> services::Event {
        self.world.commander_account = Some(self.account);
        self.world.station_markets = Some(self.markets);
        self.world.navigation_trade = self.lesson;
        self.event
    }
}
#[cfg(test)]
mod tests;

impl World {
    fn navigation_trade_fuel_anchor(&self) -> Option<FuelAnchor> {
        Some(FuelAnchor {
            refilled_units: self.station_markets.as_ref()?.fuel_accounting().0,
            fuel: self.commander_account.as_ref()?.fuel_tenths(),
            jump: self.navigation?.jump_sequence(),
        })
    }
}
