//! Original G01 coordinates and stock SH025/Basic-drive travel rules from immutable a11.
//! Descriptive catalogue/route values never constitute docking or mission authority.
mod journal;
mod persistence;
mod route;
use core::fmt;
pub use journal::NavigationGrade;
pub(crate) use journal::{
    CompletedJump, EcmJumpStart, JumpJournal, JumpTiming, NavigationFitChange,
};
pub(crate) use persistence::SavedNavigationSummary;
pub use route::{
    BenchmarkRoute, DirectTradeBenchmark, ROUTE_SYSTEMS, RouteAlternative, RouteError, RoutePlan,
    RoutePreference, RouteProgress, RouteStatus, RouteTradeLeg, TradeBenchmark,
    TradeExportEstimate,
};
pub(crate) use route::{
    RouteEconomy, TradeRouteScoring, route_alternatives, route_feasible, route_hop,
    route_station_index, scoped_route_alternatives,
};
use std::collections::VecDeque;

const CATALOGUE: &[u8] = include_bytes!("../../../assets/legacy/g01.navigation");
const GALAXY_CATALOGUES: [&[u8]; 8] = [
    CATALOGUE,
    include_bytes!("../../../assets/legacy/g02.navigation"),
    include_bytes!("../../../assets/legacy/g03.navigation"),
    include_bytes!("../../../assets/legacy/g04.navigation"),
    include_bytes!("../../../assets/legacy/g05.navigation"),
    include_bytes!("../../../assets/legacy/g06.navigation"),
    include_bytes!("../../../assets/legacy/g07.navigation"),
    include_bytes!("../../../assets/legacy/g08.navigation"),
];
pub const FUEL_CAPACITY: u16 = 130;
pub const FUEL_STORAGE_UNIT_CAPACITY: u16 = 70;
pub const MAX_FUEL_STORAGE_UNITS: u8 = 4;
pub const MAX_FUEL_CAPACITY: u16 = fuel_capacity(MAX_FUEL_STORAGE_UNITS);
pub const fn fuel_capacity(storage_units: u8) -> u16 {
    FUEL_CAPACITY + FUEL_STORAGE_UNIT_CAPACITY * storage_units as u16
}

// Retain the existing two-byte stock save field. Fuel occupies nine bits; the
// next three carry the installed count, and the remaining bits are reserved.
pub(crate) const fn pack_fuel(units: u16, storage_units: u8) -> u16 {
    units | ((storage_units as u16) << 9)
}
pub(crate) fn unpack_fuel(encoded: u16) -> Result<(u16, u8), crate::save::SaveError> {
    let units = encoded & 511;
    let count = (encoded >> 9) as u8;
    if count > MAX_FUEL_STORAGE_UNITS || units > fuel_capacity(count) {
        return Err(crate::save::SaveError::InvalidEncoding);
    }
    Ok((units, count))
}
pub const STOCK_JUMP_REACH_LY: f64 = 9.0;
// HyperspaceDriveTier.basic.activationSeconds (not the old ship [game].spool value).
pub const BASIC_SPOOL_TICKS: u32 = 600;
pub const BASIC_MASS_LOCK_DISTANCE: f64 = 600.0;

/// Fitted drive policies from the original ordinary and alien drive definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveGrade {
    Basic,
    Intermediate,
    Advanced,
    Alien,
}
impl DriveGrade {
    pub const fn spool_ticks(self) -> u32 {
        match self {
            Self::Basic => BASIC_SPOOL_TICKS,
            Self::Intermediate => 300,
            Self::Advanced => 60,
            // The alien drive commits on the next simulation boundary without a countdown.
            Self::Alien => 1,
        }
    }
    pub const fn mass_lock_distance(self) -> f64 {
        match self {
            Self::Basic => BASIC_MASS_LOCK_DISTANCE,
            Self::Intermediate => 480.0,
            Self::Advanced => 360.0,
            Self::Alien => 0.0,
        }
    }
    pub(super) const fn tag(self) -> u8 {
        match self {
            Self::Basic => 0,
            Self::Intermediate => 1,
            Self::Advanced => 2,
            Self::Alien => 3,
        }
    }
    pub(super) fn from_tag(tag: u8) -> Result<Self, crate::save::SaveError> {
        match tag {
            0 => Ok(Self::Basic),
            1 => Ok(Self::Intermediate),
            2 => Ok(Self::Advanced),
            3 => Ok(Self::Alien),
            _ => Err(crate::save::SaveError::InvalidEncoding),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SystemId {
    pub galaxy: u8,
    pub system: u16,
}
impl SystemId {
    pub fn next_galaxy(self) -> Self {
        Self {
            galaxy: self.galaxy.wrapping_add(1) % 8,
            ..self
        }
    }
    pub const ORVIA: Self = Self {
        galaxy: 0,
        system: 128,
    };
    pub const MAMANAR: Self = Self {
        galaxy: 0,
        system: 237,
    };
    pub const CEDAMAR: Self = Self {
        galaxy: 0,
        system: 85,
    };
    pub const CELALEN: Self = Self {
        galaxy: 0,
        system: 241,
    };

    pub const VERASEL: Self = Self {
        galaxy: 0,
        system: 69,
    };
    pub const RESARIA: Self = Self {
        galaxy: 0,
        system: 146,
    };
    pub const NAVIDOR: Self = Self {
        galaxy: 0,
        system: 164,
    };
    pub const ENMADAN: Self = Self {
        galaxy: 0,
        system: 0,
    };
    pub const ENLIRIN: Self = Self {
        galaxy: 0,
        system: 162,
    };
    pub const CEVILIS: Self = Self {
        galaxy: 0,
        system: 211,
    };
    pub const ENRON: Self = Self {
        galaxy: 0,
        system: 190,
    };

    pub const AELAVIA: Self = Self {
        galaxy: 0,
        system: 235,
    };
    pub const LARERIA: Self = Self {
        galaxy: 0,
        system: 91,
    };

    pub const AVENOR: Self = Self {
        galaxy: 0,
        system: 7,
    };
    pub const RENAS: Self = Self {
        galaxy: 0,
        system: 185,
    };
}

/// Admitted physical destinations, including the stock-drive corridor from Lareria to Cedamar.
/// Multi-stop market estimates continue to use their own original market catalogue.
pub const CHART_DESTINATIONS: [SystemId; 19] = [
    SystemId::AVENOR,
    SystemId::RENAS,
    SystemId::LARERIA,
    SystemId {
        galaxy: 0,
        system: 109,
    }, // Ilris
    SystemId {
        galaxy: 0,
        system: 61,
    }, // Cesarin
    SystemId {
        galaxy: 0,
        system: 152,
    }, // Vavetha
    SystemId {
        galaxy: 0,
        system: 98,
    }, // Celis
    SystemId::CEDAMAR,
    SystemId::CELALEN,
    SystemId::NAVIDOR,
    SystemId::ENMADAN,
    SystemId::ENLIRIN,
    SystemId::CEVILIS,
    SystemId::ENRON,
    SystemId::ORVIA,
    SystemId::MAMANAR,
    SystemId::AELAVIA,
    SystemId::RESARIA,
    SystemId::VERASEL,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OriginalSystem {
    pub id: SystemId,
    pub name: &'static str,
    pub x_ly: f64,
    pub y_ly: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationError {
    ContentMismatch,
    InvalidCatalogue,
    UnknownSystem,
    TradeLessonAboard,
    InvalidReach,
    InvalidDistance,
    NoRoute,
    WrongMode,
    StaleCommand,
    AlreadyTravelling,
    MassLocked,
    OutOfRange,
    InsufficientFuel,
    SequenceExhausted,
    StationUnavailable,
    InvalidProfileIdentity,
    ServiceUnavailable,
}
impl fmt::Display for NavigationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ContentMismatch => "navigation bytes differ from the original catalogue",
            Self::InvalidCatalogue => "invalid original galaxy catalogue",
            Self::UnknownSystem => "system is outside the selected original galaxy catalogue",
            Self::TradeLessonAboard => {
                "complete or cancel the trade lesson before changing galaxies"
            }
            Self::InvalidReach => "jump reach must be finite and positive",
            Self::InvalidDistance => "jump distance must be finite and nonnegative",
            Self::NoRoute => "no route within the supplied reach",
            Self::WrongMode => "travel is unavailable in the current flight mode",
            Self::StaleCommand => "travel command does not match the current tick",
            Self::AlreadyTravelling => "a jump is already spooling",
            Self::MassLocked => "actual station geometry is within mass-lock distance",
            Self::OutOfRange => "target exceeds the fitted navigation reach",
            Self::InsufficientFuel => "the current tank cannot fund this journey",
            Self::SequenceExhausted => "travel or actor sequence exhausted",
            Self::StationUnavailable => "original station content is unavailable",
            Self::ServiceUnavailable => "original station service content is unavailable",
            Self::InvalidProfileIdentity => {
                "fresh profile IDs must be nonzero, distinct and unexhausted"
            }
        })
    }
}
impl std::error::Error for NavigationError {}

#[derive(Debug)]
pub struct OriginalNavigation {
    galaxy: u8,
    systems: Vec<OriginalSystem>,
    world: bool,
}
impl OriginalNavigation {
    pub fn bundled() -> Result<Self, NavigationError> {
        Self::for_galaxy(0)
    }
    /// Load pinned descriptive data for one galaxy. World owns travel admission.
    pub fn for_galaxy(galaxy: u8) -> Result<Self, NavigationError> {
        let bytes = GALAXY_CATALOGUES
            .get(usize::from(galaxy))
            .copied()
            .ok_or(NavigationError::UnknownSystem)?;
        Self::decode(galaxy, bytes)
    }
    pub fn from_bytes(input: &[u8]) -> Result<Self, NavigationError> {
        if input != CATALOGUE {
            return Err(NavigationError::ContentMismatch);
        }
        Self::bundled()
    }
    fn decode(galaxy: u8, bytes: &'static [u8]) -> Result<Self, NavigationError> {
        if bytes.get(..10) != Some(b"MNAV0001\x00\x01".as_slice()) {
            return Err(NavigationError::InvalidCatalogue);
        }
        let mut offset = 10usize;
        let mut systems = Vec::with_capacity(256);
        for expected in 0..256u16 {
            let row = bytes
                .get(offset..offset + 19)
                .ok_or(NavigationError::InvalidCatalogue)?;
            let id = u16::from_le_bytes([row[0], row[1]]);
            let x = f64::from_le_bytes([
                row[2], row[3], row[4], row[5], row[6], row[7], row[8], row[9],
            ]);
            let y = f64::from_le_bytes([
                row[10], row[11], row[12], row[13], row[14], row[15], row[16], row[17],
            ]);
            let length = usize::from(row[18]);
            offset += 19;
            let name = std::str::from_utf8(
                bytes
                    .get(offset..offset + length)
                    .ok_or(NavigationError::InvalidCatalogue)?,
            )
            .map_err(|_| NavigationError::InvalidCatalogue)?;
            offset += length;
            if id != expected || !x.is_finite() || !y.is_finite() || name.is_empty() {
                return Err(NavigationError::InvalidCatalogue);
            }
            systems.push(OriginalSystem {
                id: SystemId { galaxy, system: id },
                name,
                x_ly: x,
                y_ly: y,
            });
        }
        if offset != bytes.len() {
            return Err(NavigationError::InvalidCatalogue);
        }
        Ok(Self {
            galaxy,
            systems,
            world: false,
        })
    }
    pub(crate) fn world() -> Result<Self, NavigationError> {
        let mut catalog = Self::bundled()?;
        catalog.world = true;
        Ok(catalog)
    }
    pub(crate) fn travel_distance(
        &self,
        from: SystemId,
        to: SystemId,
    ) -> Result<f64, NavigationError> {
        if self.world && from.next_galaxy() == to && from.galaxy < 8 && from.system < 256 {
            return Ok(0.);
        }
        self.distance_ly(from, to)
    }
    pub fn system(&self, id: SystemId) -> Result<OriginalSystem, NavigationError> {
        if id.galaxy != self.galaxy {
            if self.world && id.galaxy < 8 {
                static OTHER: [std::sync::OnceLock<Result<OriginalNavigation, NavigationError>>;
                    8] = [const { std::sync::OnceLock::new() }; 8];
                return OTHER[id.galaxy as usize]
                    .get_or_init(|| Self::for_galaxy(id.galaxy))
                    .as_ref()
                    .map_err(|_| NavigationError::InvalidCatalogue)?
                    .system(id);
            }
            return Err(NavigationError::UnknownSystem);
        }
        self.systems
            .get(usize::from(id.system))
            .copied()
            .ok_or(NavigationError::UnknownSystem)
    }
    /// OriginalWorldCatalogue.distanceLY: Cartesian coordinates, no classic anisotropic conversion.
    pub fn distance_ly(&self, from: SystemId, to: SystemId) -> Result<f64, NavigationError> {
        if from.galaxy != to.galaxy {
            return Err(NavigationError::UnknownSystem);
        }
        let a = self.system(from)?;
        let b = self.system(to)?;
        Ok((a.x_ly - b.x_ly).hypot(a.y_ly - b.y_ly))
    }
    /// Minimum hops in stable original-system order. Later legs explicitly assume refuelling.
    pub fn fewest_jumps(
        &self,
        from: SystemId,
        to: SystemId,
        first_reach: f64,
        full_tank_reach: f64,
    ) -> Result<Vec<SystemId>, NavigationError> {
        self.system(from)?;
        self.system(to)?;
        if !first_reach.is_finite()
            || first_reach <= 0.0
            || !full_tank_reach.is_finite()
            || full_tank_reach <= 0.0
        {
            return Err(NavigationError::InvalidReach);
        }
        let mut previous = [None; 256];
        let mut seen = [false; 256];
        let mut queue = VecDeque::new();
        queue.push_back(from.system);
        seen[usize::from(from.system)] = true;
        while let Some(current) = queue.pop_front() {
            if current == to.system {
                let mut path = vec![to];
                let mut node = to.system;
                while node != from.system {
                    node = previous[usize::from(node)].ok_or(NavigationError::NoRoute)?;
                    path.push(SystemId {
                        galaxy: self.galaxy,
                        system: node,
                    });
                }
                path.reverse();
                return Ok(path);
            }
            let reach = if current == from.system {
                first_reach
            } else {
                full_tank_reach
            };
            for next in 0..256u16 {
                if !seen[usize::from(next)]
                    && self.distance_ly(
                        SystemId {
                            galaxy: self.galaxy,
                            system: current,
                        },
                        SystemId {
                            galaxy: self.galaxy,
                            system: next,
                        },
                    )? <= reach
                {
                    seen[usize::from(next)] = true;
                    previous[usize::from(next)] = Some(current);
                    queue.push_back(next);
                }
            }
        }
        Err(NavigationError::NoRoute)
    }

    /// Search in hop order. A later path to a dry port is useful only if it
    /// leaves more fuel. Each path keeps its own predecessor for that reason.
    pub(crate) fn route_via(
        &self,
        from: SystemId,
        to: SystemId,
        reach: f64,
        (fuel, capacity): (u16, u16),
        refuel: impl Fn(SystemId) -> bool,
        unlimited: bool,
    ) -> Result<Vec<SystemId>, NavigationError> {
        self.system(from)?;
        self.system(to)?;
        if !reach.is_finite() || reach <= 0. || fuel > capacity {
            return Err(NavigationError::InvalidReach);
        }
        let mut best = [None; 256];
        best[usize::from(from.system)] = Some(capacity);
        let mut paths = vec![(from, fuel, None::<usize>)];
        let mut cursor = 0;
        while let Some(&(here, left, _)) = paths.get(cursor) {
            if here == to {
                let mut route = Vec::new();
                loop {
                    route.push(paths[cursor].0);
                    let Some(parent) = paths[cursor].2 else { break };
                    cursor = parent;
                }
                route.reverse();
                return Ok(route);
            }
            for next in self.systems.iter().map(|s| s.id) {
                let previous = &mut best[usize::from(next.system)];
                if *previous == Some(capacity) {
                    continue;
                }
                let distance = self.distance_ly(here, next)?;
                if distance > reach || distance > f64::from(left) / 10. {
                    continue;
                }
                let Some(remaining) = left.checked_sub(stock_jump_fuel_cost(distance)?) else {
                    continue;
                };
                let available = if refuel(next) {
                    capacity
                } else if unlimited {
                    left
                } else {
                    remaining
                };
                if previous.is_none_or(|prior| available > prior) {
                    *previous = Some(available);
                    paths.push((next, available, Some(cursor)));
                }
            }
            cursor += 1;
        }
        Err(NavigationError::NoRoute)
    }
}

/// FuelStorage.jumpFuelCost for the actual stock multiplier1. Positive ties round away from zero.
pub fn stock_jump_fuel_cost(distance_ly: f64) -> Result<u16, NavigationError> {
    let cost = (distance_ly * 10.0).round();
    if !distance_ly.is_finite()
        || distance_ly < 0.0
        || !cost.is_finite()
        || cost > f64::from(u16::MAX)
    {
        return Err(NavigationError::InvalidDistance);
    }
    Ok(cost as u16)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TravelProgress {
    pub destination: SystemId,
    pub remaining_ticks: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationSnapshot {
    pub system: SystemId,
    pub fuel_units: u16,
    pub fuel_capacity_units: u16,
    pub visit: u64,
    pub travel: Option<TravelProgress>,
}

/// Deterministic new-profile identity. The host supplies a unique seed per new commander.
/// Reusing a seed deliberately recreates the same replay, not a second independent profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommanderId(u64);
impl CommanderId {
    pub fn seed(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerShipId {
    owner: CommanderId,
    ordinal: u64,
}
impl PlayerShipId {
    pub fn owner(self) -> CommanderId {
        self.owner
    }
    pub fn ordinal(self) -> u64 {
        self.ordinal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockOrigin {
    InitialStart,
    PhysicalEntry,
    RemoteUtilityEntry,
}

/// A World-created binding, never reconstructed from a snapshot or caller-supplied location.
/// A retained value must be checked against the owning World's current context before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockContext {
    owner: CommanderId,
    ship: PlayerShipId,
    system: SystemId,
    visit: u64,
    sequence: u64,
    tick: u64,
    origin: DockOrigin,
}
impl DockContext {
    pub fn owner(self) -> CommanderId {
        self.owner
    }
    pub fn ship(self) -> PlayerShipId {
        self.ship
    }
    pub fn system(self) -> SystemId {
        self.system
    }
    /// NativeMainStationDockReceipt uses actor entity1, distinct from SpaceBody index0.
    pub fn actor_entity(self) -> u64 {
        if self.origin == DockOrigin::RemoteUtilityEntry {
            2
        } else {
            1
        }
    }
    pub fn visit(self) -> u64 {
        self.visit
    }
    pub fn sequence(self) -> u64 {
        self.sequence
    }
    pub fn tick(self) -> u64 {
        self.tick
    }
    pub fn origin(self) -> DockOrigin {
        self.origin
    }
    #[cfg(test)]
    pub(crate) fn with_test_chronology(self, sequence: u64, tick: u64) -> Self {
        Self {
            sequence,
            tick,
            ..self
        }
    }
    pub fn station_class(self) -> &'static str {
        if self.origin == DockOrigin::RemoteUtilityEntry {
            "remote-utility-sh102-g0-s237"
        } else {
            "main-orbital"
        }
    }
}

// The navigation header retains the actual born drive identity. Pending travel separately
// binds the currently fitted item, which may instead be a paid or explicit test grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StarterBasicDrive {
    owner: CommanderId,
    ship: PlayerShipId,
    item_ordinal: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingJump {
    destination: SystemId,
    remaining_ticks: u32,
    fuel_debit: u16,
    source: SystemId,
    source_visit: u64,
    drive: StarterBasicDrive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NavigationState {
    owner: CommanderId,
    ship: PlayerShipId,
    drive: StarterBasicDrive,
    system: SystemId,
    visit: u64,
    dock_sequence: u64,
    dock: Option<DockContext>,
    pending: Option<PendingJump>,
    launches: u64,
    completed_jumps: u64,
    fuel_spent: u64,
}
impl NavigationState {
    pub(crate) fn new(seed: u64, hull: u64, drive_item: u64) -> Self {
        let owner = CommanderId(seed);
        let ship = PlayerShipId {
            owner,
            ordinal: hull,
        };
        let mut state = Self {
            owner,
            ship,
            drive: StarterBasicDrive {
                owner,
                ship,
                item_ordinal: drive_item,
            },
            system: SystemId::AVENOR,
            visit: 1,
            dock_sequence: 1,
            dock: None,
            pending: None,
            launches: 0,
            completed_jumps: 0,
            fuel_spent: 0,
        };
        state.dock = Some(state.context(0, DockOrigin::InitialStart));
        state
    }
    fn context(self, tick: u64, origin: DockOrigin) -> DockContext {
        DockContext {
            owner: self.owner,
            ship: self.ship,
            system: self.system,
            visit: self.visit,
            sequence: self.dock_sequence,
            tick,
            origin,
        }
    }
    pub(crate) fn snapshot(self, fuel: u16) -> NavigationSnapshot {
        self.snapshot_with_capacity(fuel, FUEL_CAPACITY)
    }
    pub(crate) fn snapshot_with_capacity(self, fuel: u16, capacity: u16) -> NavigationSnapshot {
        NavigationSnapshot {
            system: self.system,
            fuel_units: fuel,
            fuel_capacity_units: capacity,
            visit: self.visit,
            travel: self.pending.map(|jump| TravelProgress {
                destination: jump.destination,
                remaining_ticks: jump.remaining_ticks,
            }),
        }
    }
    pub(crate) fn launches(self) -> u64 {
        self.launches
    }
    pub(crate) fn dock_sequence(self) -> u64 {
        self.dock_sequence
    }
    pub(crate) fn dock(self) -> Option<DockContext> {
        self.dock
    }
    pub(crate) fn owner(self) -> CommanderId {
        self.owner
    }
    pub(crate) fn visit(self) -> u64 {
        self.visit
    }
    pub(crate) fn ship(self) -> PlayerShipId {
        self.ship
    }
    pub(crate) fn fuel_spent(self) -> u64 {
        self.fuel_spent
    }
    pub(crate) fn jump_sequence(self) -> u64 {
        self.completed_jumps
    }
    pub(crate) fn drive_item_id(self) -> u64 {
        self.drive.item_ordinal
    }
    // Destination and source IDs, countdown, fuel debit, visit, and bound starting drive.
    pub(crate) const PENDING_PAYLOAD_BYTES: usize = 2 * 3 + 4 + 2 + 8 + 32;

    pub(crate) fn pending_timing(
        self,
        tick: u64,
        clock: u64,
        drive: DriveGrade,
    ) -> Result<Option<JumpTiming>, crate::save::SaveError> {
        let Some(pending) = self.pending else {
            return Ok(None);
        };
        let invalid = crate::save::SaveError::InvalidState("pending jump timing");
        let remaining = u64::from(pending.remaining_ticks);
        let duration = u64::from(drive.spool_ticks());
        if remaining == 0 || remaining > duration {
            return Err(invalid);
        }
        let arrival_tick = tick.checked_add(remaining).ok_or(invalid)?;
        let arrival_clock = clock.checked_add(remaining).ok_or(invalid)?;
        Ok(Some(JumpTiming {
            source: pending.source,
            destination: pending.destination,
            visit: pending.source_visit,
            departure_tick: arrival_tick.checked_sub(duration).ok_or(invalid)?,
            departure_clock: arrival_clock.checked_sub(duration).ok_or(invalid)?,
            arrival_tick,
            arrival_clock,
            spool: drive.spool_ticks(),
        }))
    }
    pub(crate) fn launch(&mut self) -> Result<(), NavigationError> {
        let visit = self
            .visit
            .checked_add(1)
            .ok_or(NavigationError::SequenceExhausted)?;
        let launches = self
            .launches
            .checked_add(1)
            .ok_or(NavigationError::SequenceExhausted)?;
        self.visit = visit;
        self.launches = launches;
        self.dock = None;
        self.pending = None;
        Ok(())
    }
    pub(crate) fn begin_jump(
        &mut self,
        catalogue: &OriginalNavigation,
        target: SystemId,
        station_distance: f64,
        fuel: u16,
        fitted_reach_ly: f64,
        fitted_drive: (u64, DriveGrade),
    ) -> Result<(), NavigationError> {
        if self.pending.is_some() {
            return Err(NavigationError::AlreadyTravelling);
        }
        if self.drive.owner != self.owner || self.drive.ship != self.ship {
            return Err(NavigationError::WrongMode);
        }
        let distance = catalogue.travel_distance(self.system, target)?;
        if target == self.system {
            return Err(NavigationError::InvalidDistance);
        }
        if !station_distance.is_finite() || station_distance < fitted_drive.1.mass_lock_distance() {
            return Err(NavigationError::MassLocked);
        }
        if distance > fitted_reach_ly {
            return Err(NavigationError::OutOfRange);
        }
        // Source admission uses unrounded current-fuel reach as well as rounded debit.
        let debit = stock_jump_fuel_cost(distance)?;
        if distance > f64::from(fuel) / 10.0 || debit > fuel {
            return Err(NavigationError::InsufficientFuel);
        }
        self.visit
            .checked_add(1)
            .ok_or(NavigationError::SequenceExhausted)?;
        self.pending = Some(PendingJump {
            destination: target,
            remaining_ticks: fitted_drive.1.spool_ticks(),
            fuel_debit: debit,
            source: self.system,
            source_visit: self.visit,
            drive: StarterBasicDrive {
                item_ordinal: fitted_drive.0,
                ..self.drive
            },
        });
        Ok(())
    }
    /// Advance a candidate only. World publishes flight and this state together after success.
    /// Returns the once-only fuel debit for this tick's actual hyperspace transition.
    #[cfg(test)]
    pub(crate) fn step(
        &mut self,
        physical_entry: bool,
        tick: u64,
        fuel: u16,
        fitted_drive: Option<(u64, DriveGrade)>,
    ) -> Result<Option<u16>, NavigationError> {
        self.step_at_station(
            physical_entry.then_some(DockOrigin::PhysicalEntry),
            tick,
            fuel,
            fitted_drive,
        )
    }
    pub(crate) fn step_at_station(
        &mut self,
        entry: Option<DockOrigin>,
        tick: u64,
        fuel: u16,
        fitted_drive: Option<(u64, DriveGrade)>,
    ) -> Result<Option<u16>, NavigationError> {
        if let Some(origin) = entry {
            if origin == DockOrigin::InitialStart
                || (origin == DockOrigin::RemoteUtilityEntry && self.system != SystemId::MAMANAR)
            {
                return Err(NavigationError::WrongMode);
            }
            self.dock_sequence = self
                .dock_sequence
                .checked_add(1)
                .ok_or(NavigationError::SequenceExhausted)?;
            self.dock = Some(self.context(tick, origin));
            self.pending = None; // Game.dock cancels the countdown without charging fuel.
            return Ok(None);
        }
        let Some(mut jump) = self.pending else {
            return Ok(None);
        };
        if jump.source != self.system
            || jump.source_visit != self.visit
            || jump.drive.owner != self.owner
            || jump.drive.ship != self.ship
        {
            return Err(NavigationError::WrongMode);
        }
        if jump.remaining_ticks > 1 {
            jump.remaining_ticks -= 1;
            self.pending = Some(jump);
            return Ok(None);
        }
        let fitted_drive = fitted_drive.ok_or(NavigationError::WrongMode)?;
        if jump.drive.item_ordinal != fitted_drive.0 {
            return Err(NavigationError::WrongMode);
        }
        fuel.checked_sub(jump.fuel_debit)
            .ok_or(NavigationError::InsufficientFuel)?;
        let visit = self
            .visit
            .checked_add(1)
            .ok_or(NavigationError::SequenceExhausted)?;
        let completed_jumps = self
            .completed_jumps
            .checked_add(1)
            .ok_or(NavigationError::SequenceExhausted)?;
        let fuel_spent = self
            .fuel_spent
            .checked_add(u64::from(jump.fuel_debit))
            .ok_or(NavigationError::SequenceExhausted)?;
        self.completed_jumps = completed_jumps;
        self.fuel_spent = fuel_spent;
        self.visit = visit;
        self.system = jump.destination;
        self.pending = None;
        self.dock = None;
        Ok(Some(jump.fuel_debit))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{FlightInput, FlightMode, StepError, World};

    #[test]
    fn galaxy_two_catalogue_routes_only_among_its_pinned_systems() {
        let catalogue = OriginalNavigation::for_galaxy(1).unwrap();
        let system = |system| SystemId { galaxy: 1, system };
        let narargan = system(120);
        let haldator = system(182);
        let durenran = system(34);
        assert_eq!(catalogue.system(narargan).unwrap().name, "Narargan");
        let distance = catalogue.distance_ly(haldator, durenran).unwrap();
        assert!((distance - 6.872_417).abs() < 0.000_001);
        assert_eq!(stock_jump_fuel_cost(distance), Ok(69));
        let path = catalogue
            .fewest_jumps(haldator, durenran, 5.0, 5.0)
            .unwrap();
        assert_eq!(path.first(), Some(&haldator));
        assert_eq!(path.last(), Some(&durenran));
        assert!(path.len() >= 3);
        assert!(
            path.windows(2)
                .all(|leg| catalogue.distance_ly(leg[0], leg[1]).unwrap() <= 5.0)
        );
        assert_eq!(
            catalogue.distance_ly(haldator, SystemId::AVENOR),
            Err(NavigationError::UnknownSystem)
        );
        assert_eq!(
            OriginalNavigation::bundled().unwrap().system(narargan),
            Err(NavigationError::UnknownSystem)
        );
        assert!(matches!(
            OriginalNavigation::for_galaxy(8),
            Err(NavigationError::UnknownSystem)
        ));
        assert!(matches!(
            OriginalNavigation::from_bytes(GALAXY_CATALOGUES[1]),
            Err(NavigationError::ContentMismatch)
        ));
    }

    #[test]
    fn stock_drive_mass_lock_boundaries_and_spool_admission() {
        let catalogue = OriginalNavigation::bundled().unwrap();
        for (grade, distance, ticks) in [
            (DriveGrade::Basic, 600.0, 600),
            (DriveGrade::Intermediate, 480.0, 300),
            (DriveGrade::Advanced, 360.0, 60),
        ] {
            let mut navigation = NavigationState::new(91, 92, 97);
            navigation.launch().unwrap();
            let before = navigation;
            assert_eq!(
                navigation.begin_jump(
                    &catalogue,
                    SystemId::RENAS,
                    distance - 0.01,
                    130,
                    9.0,
                    (111, grade)
                ),
                Err(NavigationError::MassLocked)
            );
            assert_eq!(navigation, before);
            navigation
                .begin_jump(
                    &catalogue,
                    SystemId::RENAS,
                    distance,
                    130,
                    9.0,
                    (111, grade),
                )
                .unwrap();
            assert_eq!(
                navigation.snapshot(130).travel.unwrap().remaining_ticks,
                ticks
            );
            for tick in 1..ticks {
                assert_eq!(navigation.step(false, u64::from(tick), 130, None), Ok(None));
            }
            let pending = navigation;
            assert_eq!(
                navigation.step(false, u64::from(ticks), 130, Some((112, grade))),
                Err(NavigationError::WrongMode)
            );
            assert_eq!(navigation, pending);
            assert_eq!(
                navigation.step(false, u64::from(ticks), 130, Some((111, grade))),
                Ok(Some(34))
            );
        }
    }

    fn navigation(world: &World) -> NavigationSnapshot {
        world.snapshot().navigation.unwrap()
    }

    fn launched(seed: u64) -> World {
        let mut world = World::new_commander(seed).unwrap();
        world.request_launch(0).unwrap();
        world.step(FlightInput::default()).unwrap();
        world
    }

    fn jump(world: &mut World, target: SystemId) {
        world.request_jump(target, world.snapshot().tick).unwrap();
        for _ in 0..BASIC_SPOOL_TICKS {
            world.step(FlightInput::default()).unwrap();
        }
    }

    fn approach(world: &mut World, stop_z: f32) {
        for _ in 0..9000 {
            let before = world.snapshot();
            if before.mode == FlightMode::Docked || before.position[2] <= stop_z {
                return;
            }
            let target_speed = if before.position[2] > 2500.0 {
                34.3
            } else {
                4.0
            };
            world
                .step(FlightInput {
                    throttle: ((target_speed - before.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
                    ..FlightInput::default()
                })
                .unwrap();
            assert_eq!(world.snapshot().motion_refusal, None);
        }
        panic!("public flight controls did not reach the approach target");
    }

    fn turn_inward(world: &mut World) {
        for _ in 0..80 {
            world
                .step(FlightInput {
                    brake: true,
                    ..FlightInput::default()
                })
                .unwrap();
        }
        for _ in 0..400 {
            let q = world.snapshot().orientation;
            let angle = 2.0 * q[1].atan2(q[3]);
            let remaining = std::f32::consts::PI - angle;
            if remaining.abs() < 1e-6 {
                return;
            }
            world
                .step(FlightInput {
                    yaw: (remaining / (0.65 / 60.0)).clamp(-1.0, 1.0),
                    ..FlightInput::default()
                })
                .unwrap();
        }
        panic!("public controls did not turn toward the actual port");
    }

    #[test]
    fn exact_g01_coordinates_route_and_stock_fuel_rules() {
        let catalogue = OriginalNavigation::bundled().unwrap();
        let a = catalogue.system(SystemId::AVENOR).unwrap();
        let r = catalogue.system(SystemId::RENAS).unwrap();
        assert_eq!((a.name, a.x_ly, a.y_ly), ("Avenor", 52.4955, 51.0662));
        assert_eq!((r.name, r.x_ly, r.y_ly), ("Renas", 54.3368, 48.2497));
        let distance = catalogue.distance_ly(a.id, r.id).unwrap();
        assert!((distance - 1.8413_f64.hypot(2.8165)).abs() < 1e-12);
        assert_eq!(stock_jump_fuel_cost(distance), Ok(34));
        assert_eq!(stock_jump_fuel_cost(0.05), Ok(1));
        assert_eq!(stock_jump_fuel_cost(0.0), Ok(0));
        for distance in [-1.0, f64::NAN, f64::INFINITY, 6554.0] {
            assert_eq!(
                stock_jump_fuel_cost(distance),
                Err(NavigationError::InvalidDistance)
            );
        }
        assert_eq!(
            catalogue.fewest_jumps(a.id, r.id, 9.0, 9.0).unwrap(),
            vec![a.id, r.id]
        );
        assert_eq!(
            catalogue.fewest_jumps(a.id, a.id, 9.0, 9.0).unwrap(),
            vec![a.id]
        );
        assert_eq!(
            catalogue.fewest_jumps(a.id, r.id, 0.00001, 9.0),
            Err(NavigationError::NoRoute)
        );
        for reach in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                catalogue.fewest_jumps(a.id, r.id, reach, 9.0),
                Err(NavigationError::InvalidReach)
            );
        }
        for id in [
            SystemId {
                galaxy: 1,
                system: 7,
            },
            SystemId {
                galaxy: 0,
                system: 256,
            },
        ] {
            assert_eq!(catalogue.system(id), Err(NavigationError::UnknownSystem));
        }
        let mut forged = CATALOGUE.to_vec();
        forged[10] ^= 1;
        assert!(matches!(
            OriginalNavigation::from_bytes(&forged),
            Err(NavigationError::ContentMismatch)
        ));
    }

    #[test]
    fn new_profile_binds_source_location_ship_and_initial_context_only() {
        for seed in [0, u64::MAX - 9, u64::MAX] {
            assert!(matches!(
                World::new_commander(seed),
                Err(NavigationError::InvalidProfileIdentity)
            ));
        }
        let mut world = World::new_commander(17).unwrap();
        assert_eq!(world.credits_tenths(), Some(7200));
        let context = world.current_dock_context().unwrap();
        assert_eq!(context.owner(), world.commander_id().unwrap());
        assert_eq!(context.owner().seed(), 17);
        assert_eq!(context.ship(), world.player_ship_id().unwrap());
        assert_eq!(context.ship().ordinal(), 18);
        assert_eq!(context.ship().owner(), context.owner());
        assert_eq!(context.system(), SystemId::AVENOR);
        assert_eq!(
            (context.actor_entity(), context.visit(), context.sequence()),
            (1, 1, 1)
        );
        assert_eq!(
            (context.station_class(), context.origin(), context.tick()),
            ("main-orbital", DockOrigin::InitialStart, 0)
        );
        assert_eq!(navigation(&world).fuel_units, FUEL_CAPACITY);
        assert!(world.dock_context_is_current(&context));
        let mut snapshot = world.snapshot();
        snapshot.navigation.as_mut().unwrap().system = SystemId::RENAS;
        assert_eq!(navigation(&world).system, SystemId::AVENOR);
        assert!(
            !World::new_commander(18)
                .unwrap()
                .dock_context_is_current(&context)
        );
        assert_eq!(
            world.request_jump(SystemId::RENAS, 0),
            Err(NavigationError::WrongMode)
        );
        world.request_launch(0).unwrap();
        assert_eq!(world.current_dock_context(), None);
        assert!(!world.dock_context_is_current(&context));
        assert_eq!(navigation(&world).visit, 2);
        for prototype in [World::new(), World::at_original_station().unwrap()] {
            assert_eq!(prototype.commander_id(), None);
            assert_eq!(prototype.player_ship_id(), None);
            assert_eq!(prototype.current_dock_context(), None);
            assert_eq!(prototype.snapshot().navigation, None);
        }
    }

    #[test]
    fn actual_jump_countdown_debits_once_and_arrives_in_flight_without_dock_authority() {
        let mut world = launched(31);
        let before = world.snapshot();
        assert_eq!(
            world.request_jump(SystemId::RENAS, 0),
            Err(NavigationError::StaleCommand)
        );
        assert_eq!(world.snapshot(), before);
        world.request_jump(SystemId::RENAS, before.tick).unwrap();
        let spooling = world.snapshot();
        assert_eq!(
            world.request_jump(SystemId::RENAS, before.tick),
            Err(NavigationError::AlreadyTravelling)
        );
        assert_eq!(world.snapshot(), spooling);
        assert_eq!(
            world.step(FlightInput {
                yaw: f32::NAN,
                ..FlightInput::default()
            }),
            Err(StepError::NonFiniteInput)
        );
        assert_eq!(world.snapshot(), spooling);
        for _ in 1..BASIC_SPOOL_TICKS {
            world.step(FlightInput::default()).unwrap();
        }
        let pending = navigation(&world);
        assert_eq!(
            (pending.system, pending.fuel_units),
            (SystemId::AVENOR, 130)
        );
        assert_eq!(pending.travel.unwrap().remaining_ticks, 1);
        world.step(FlightInput::default()).unwrap();
        let arrived = world.snapshot();
        assert_eq!(arrived.mode, FlightMode::Flight);
        assert_eq!(arrived.position, [0.0, 0.0, 16000.0]);
        assert_eq!(arrived.orientation, [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(arrived.speed, before.speed);
        assert_eq!(
            navigation(&world),
            NavigationSnapshot {
                system: SystemId::RENAS,
                fuel_units: 96,
                fuel_capacity_units: FUEL_CAPACITY,
                visit: 3,
                travel: None
            }
        );
        assert_eq!(world.current_dock_context(), None);
        world.step(FlightInput::default()).unwrap();
        assert_eq!(navigation(&world).fuel_units, 96);
        assert_eq!(world.credits_tenths(), Some(7200));
        assert!(world.snapshot().position[2] < 16000.0);
    }

    #[test]
    fn station_log_counts_distinct_loaded_systems_and_survives_continue() {
        assert_eq!(World::new().logged_main_station_systems(), None);
        let mut world = launched(51);
        assert_eq!(
            world.logged_main_station_systems().unwrap(),
            [SystemId::AVENOR]
        );
        world
            .request_jump(SystemId::RENAS, world.snapshot().tick)
            .unwrap();
        assert_eq!(
            world.logged_main_station_systems().unwrap(),
            [SystemId::AVENOR]
        );
        for _ in 0..BASIC_SPOOL_TICKS {
            world.step(FlightInput::default()).unwrap();
        }
        assert!(world.current_dock_context().is_none());
        let systems = [SystemId::AVENOR, SystemId::RENAS];
        assert_eq!(world.logged_main_station_systems().unwrap(), systems);
        let mut restored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(restored.logged_main_station_systems().unwrap(), systems);
        jump(&mut restored, SystemId::AVENOR);
        assert_eq!(restored.logged_main_station_systems().unwrap(), systems);
        let navidor = SystemId {
            galaxy: 0,
            system: 164,
        };
        jump(&mut world, navidor);
        let three = [SystemId::AVENOR, SystemId::RENAS, navidor];
        assert_eq!(world.logged_main_station_systems().unwrap(), three);
        let restored = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(restored.logged_main_station_systems().unwrap(), three);
    }

    #[test]
    fn destination_context_requires_actual_public_flight_and_physical_entry() {
        let mut world = World::new_commander(41).unwrap();
        let source = world.current_dock_context().unwrap();
        world.request_launch(0).unwrap();
        world.step(FlightInput::default()).unwrap();
        jump(&mut world, SystemId::RENAS);
        assert_eq!(world.current_dock_context(), None);
        approach(&mut world, 0.0);
        assert_eq!(world.snapshot().mode, FlightMode::Docked);
        let destination = world.current_dock_context().unwrap();
        assert_eq!(destination.system(), SystemId::RENAS);
        assert_eq!(destination.origin(), DockOrigin::PhysicalEntry);
        assert_eq!(
            (destination.owner(), destination.ship()),
            (source.owner(), source.ship())
        );
        assert_eq!(
            (
                destination.actor_entity(),
                destination.visit(),
                destination.sequence()
            ),
            (1, 3, 2)
        );
        assert_eq!(destination.tick(), world.snapshot().tick);
        assert!(world.dock_context_is_current(&destination));
        assert!(!world.dock_context_is_current(&source));
        assert_eq!(navigation(&world).fuel_units, 96);
        world.request_launch(world.snapshot().tick).unwrap();
        assert!(!world.dock_context_is_current(&destination));
        assert_eq!(navigation(&world).visit, 4);
    }

    #[test]
    fn physical_docking_cancels_spool_before_fuel_debit() {
        let mut world = launched(51);
        turn_inward(&mut world);
        approach(&mut world, 700.0);
        assert!(world.snapshot().position[2] >= BASIC_MASS_LOCK_DISTANCE as f32);
        world
            .request_jump(SystemId::RENAS, world.snapshot().tick)
            .unwrap();
        let start = world.snapshot().tick;
        approach(&mut world, 0.0);
        assert!(world.snapshot().tick - start < u64::from(BASIC_SPOOL_TICKS));
        assert_eq!(world.snapshot().mode, FlightMode::Docked);
        assert_eq!(
            (
                navigation(&world).system,
                navigation(&world).fuel_units,
                navigation(&world).travel
            ),
            (SystemId::AVENOR, 130, None)
        );
        assert_eq!(
            world.current_dock_context().unwrap().origin(),
            DockOrigin::PhysicalEntry
        );
    }

    #[test]
    fn actual_station_mass_lock_range_unknown_target_and_tank_exhaustion_refuse_atomically() {
        let mut world = launched(61);
        let before = world.snapshot();
        assert_eq!(
            world.request_jump(SystemId::AVENOR, before.tick),
            Err(NavigationError::InvalidDistance)
        );
        assert_eq!(world.snapshot(), before);
        assert_eq!(
            world.request_jump(
                SystemId {
                    galaxy: 1,
                    system: 185
                },
                before.tick
            ),
            Err(NavigationError::UnknownSystem)
        );
        let catalogue = OriginalNavigation::bundled().unwrap();
        let far = catalogue
            .systems
            .iter()
            .find(|system| catalogue.distance_ly(SystemId::AVENOR, system.id).unwrap() > 9.0)
            .unwrap()
            .id;
        assert_eq!(
            world.request_jump(far, before.tick),
            Err(NavigationError::OutOfRange)
        );
        assert_eq!(world.snapshot(), before);
        turn_inward(&mut world);
        approach(&mut world, 590.0);
        let near = world.snapshot();
        assert_eq!(
            world.request_jump(SystemId::RENAS, near.tick),
            Err(NavigationError::MassLocked)
        );
        assert_eq!(world.snapshot(), near);
        // A second actual profile performs three charged journeys without free refuelling.
        let mut world = launched(62);
        for target in [SystemId::RENAS, SystemId::AVENOR, SystemId::RENAS] {
            jump(&mut world, target);
        }
        assert_eq!(navigation(&world).fuel_units, 28);
        let before = world.snapshot();
        assert_eq!(
            world.request_jump(SystemId::AVENOR, before.tick),
            Err(NavigationError::InsufficientFuel)
        );
        assert_eq!(world.snapshot(), before);
    }

    #[test]
    fn route_uses_first_leg_fuel_and_stable_minimum_hops_without_minting_refuels() {
        let catalogue = OriginalNavigation::bundled().unwrap();
        let target = SystemId {
            galaxy: 0,
            system: 0,
        };
        let route = catalogue
            .fewest_jumps(SystemId::AVENOR, target, 4.0, 9.0)
            .unwrap();
        assert!(route.len() > 2);
        assert_eq!(
            (route[0], *route.last().unwrap()),
            (SystemId::AVENOR, target)
        );
        for (index, leg) in route.windows(2).enumerate() {
            assert!(
                catalogue.distance_ly(leg[0], leg[1]).unwrap()
                    <= if index == 0 { 4.0 } else { 9.0 }
            );
        }
        assert_eq!(
            route,
            catalogue
                .fewest_jumps(SystemId::AVENOR, target, 4.0, 9.0)
                .unwrap()
        );
        let mut state = NavigationState::new(1, 2, 7);
        state.launch().unwrap();
        let before = state;
        assert_eq!(
            state.begin_jump(
                &catalogue,
                SystemId::RENAS,
                700.0,
                33,
                STOCK_JUMP_REACH_LY,
                (state.drive_item_id(), DriveGrade::Basic)
            ),
            Err(NavigationError::InsufficientFuel)
        );
        assert_eq!(state, before);
    }
}
