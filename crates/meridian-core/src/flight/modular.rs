//! Paid modular equipment custody. Effects live in the actual weapon/work owners, not menu rows.
use super::{FlightMode, FlightView, ShieldGrade, World};
use crate::{
    equipment::TargetingTier,
    freight::g02::CommanderAccount,
    navigation::{DockContext, DriveGrade, NavigationFitChange, NavigationGrade, SystemId},
    save::{Reader, SaveError, Writer},
};
use core::fmt;
mod bonded;
mod cabins;
pub use bonded::{BondedAction, BondedOffer, BondedRecord, BondedUnit};
mod dispatch;
pub use dispatch::{DispatchAction, DispatchOffer, DispatchRecord, DispatchTerminal};
mod evacuation;
#[cfg(test)]
pub(in crate::flight) use evacuation::tests::funded as funded_passenger_world;
mod rescue;
pub use rescue::{RescueAction, RescueActor, RescueReply, RescueSnapshot};
mod fuel_history;
mod history;
pub(super) mod laser_slots;
pub(super) mod outlook;
mod passenger_loss;
pub use evacuation::{EvacuationReply, EvacuationSnapshot, EvacuationTerminal};
pub(super) use laser_slots::issued_laser_id;
mod naval_berth;
use naval_berth::NavalBerth;
mod salvage;
pub(super) use cabins::add_contract_hold_mass;
pub use cabins::{
    CABIN_TONNES, CabinGrade, CabinStatus, PASSAGE_CLUE_ID, PASSAGE_REWARD_TENTHS, PassageStatus,
    PassageTerminalReceipt, PassengerAction, PassengerIdentity, PassengerJourneySnapshot,
};
pub use passenger_loss::PassengerLossReceipt;
mod scoops;
mod shields;
pub(super) use shields::ResourceFitChange;
mod work;
pub use scoops::{FittedFuelScoops, FuelScoopsSnapshot};
pub const MINING_LASER_PRICE_TENTHS: u32 = 33_000;
pub const MINING_LASER_REQUIRED_TL: u8 = 6;
const DISPATCH_COLLECT_TAG: u8 = 28;
const DISPATCH_OPEN_BOARD_TAG: u8 = 30;
const BONDED_OPEN_BOARD_TAG: u8 = 31;
const NAVAL_BERTH_TAG: u8 = 32;
const OUTLOOK_REQUEST_TAG: u8 = 40;
const INVALID: SaveError = SaveError::InvalidState("modular equipment ownership or fitting");
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleKind {
    PulseLaser,
    MiningLaser,
    BeamLaser,
    MilitaryLaser,
    NavalLaser,
    AlienLaser,
    AlienTargeting,
    BasicEnergySystem,
    ExtraEnergyUnit,
    NavalEnergyUnit,
    EliteEnergyUnit,
    FuelScoops,
    SalvageCutter,
    Ecm,
    FuelStorage,
    BasicNavigation,
    IntermediateNavigation,
    AdvancedNavigation,
    Targeting(TargetingTier),
    MiningTargeting,
    SalvageTargeting,
    Drive(DriveGrade),
    Shield(ShieldGrade),
    Cabin(CabinGrade),
}
impl ModuleKind {
    pub(super) fn targeting_tier(self) -> Option<TargetingTier> {
        match self {
            Self::Targeting(tier) => Some(tier),
            Self::AlienTargeting => Some(TargetingTier::Military),
            _ => None,
        }
    }

    pub fn family(self) -> &'static str {
        match self {
            Self::PulseLaser
            | Self::MiningLaser
            | Self::BeamLaser
            | Self::MilitaryLaser
            | Self::NavalLaser
            | Self::AlienLaser => "laser",
            Self::FuelScoops => "utility-fuelScoops",
            Self::SalvageCutter => "utility-salvageCutter",
            Self::Ecm => "utility-ecm",
            Self::FuelStorage => "fuel-storage",
            Self::BasicNavigation | Self::IntermediateNavigation | Self::AdvancedNavigation => {
                "navigation"
            }
            Self::Targeting(_) | Self::AlienTargeting => "targeting-core",
            Self::MiningTargeting => "targeting-mining",
            Self::SalvageTargeting => "targeting-salvage",
            Self::Drive(_) => "hyperspace-drive",
            Self::Shield(_) => "shields",
            Self::Cabin(_) => "passenger-cabins",
            _ => "energy",
        }
    }
    pub fn node(self) -> &'static str {
        match self {
            Self::BasicNavigation => "Navigation: Basic",
            Self::IntermediateNavigation => "Navigation: Advanced",
            Self::AdvancedNavigation => "Navigation: Military",
            Self::Targeting(tier) => match tier {
                TargetingTier::Basic => "Targeting: Basic",
                TargetingTier::Advanced => "Targeting: Advanced",
                TargetingTier::Docking => "Targeting: Docking",
                TargetingTier::Identification => "Targeting: Identification",
                TargetingTier::Pirate => "Targeting: Pirate",
                TargetingTier::Military => "Targeting: Military",
            },
            Self::MiningTargeting => "Targeting: Mining Module",
            Self::SalvageTargeting => "Targeting: Salvage Module",
            Self::Shield(grade) => grade.node(),
            _ => self.name(),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::PulseLaser => "Pulse Laser",
            Self::MiningLaser => "Mining Laser",
            Self::FuelScoops => "Fuel Scoops",
            Self::SalvageCutter => "Salvage Cutter",
            Self::Ecm => "E.C.M. System",
            Self::FuelStorage => "Fuel Storage Unit",
            Self::MiningTargeting => "Mining Targeting Module",
            Self::SalvageTargeting => "Salvage Targeting Module",
            Self::Drive(DriveGrade::Basic) => "Basic Hyperspace Drive",
            Self::Drive(DriveGrade::Intermediate) => "Intermediate Hyperspace Drive",
            Self::Drive(DriveGrade::Advanced) => "Advanced Hyperspace Drive",
            Self::Drive(DriveGrade::Alien) => "Alien Warp Drive",
            Self::Shield(grade) => grade.name(),
            Self::Cabin(grade) => grade.name(),
            Self::BeamLaser => "Beam Laser",
            Self::MilitaryLaser => "Military Laser",
            Self::NavalLaser => "Naval Laser",
            Self::AlienLaser => "Alien Laser",
            Self::AlienTargeting => "Alien Targeting Computer",
            Self::BasicEnergySystem => "Basic Energy System",
            Self::ExtraEnergyUnit => "Extra Energy Unit",
            Self::NavalEnergyUnit => "Naval Energy Unit",
            Self::EliteEnergyUnit => "Elite Energy Unit",
            Self::BasicNavigation => "Basic Navigation Computer",
            Self::IntermediateNavigation => "Intermediate Navigation Module",
            Self::AdvancedNavigation => "Advanced Navigation Module",
            Self::Targeting(tier) => match tier {
                TargetingTier::Basic => "Basic Targeting Module",
                TargetingTier::Advanced => "Advanced Targeting Module",
                TargetingTier::Docking => "Docking Targeting Module",
                TargetingTier::Identification => "Identification Targeting Module",
                TargetingTier::Pirate => "Pirate Targeting Module",
                TargetingTier::Military => "Military Targeting Module",
            },
        }
    }
    pub fn laser_profile(self) -> Option<super::OrdinaryWeapon> {
        super::OrdinaryWeapon::from_module(self)
    }
    pub fn slot(self) -> ModuleSlot {
        match self {
            Self::PulseLaser
            | Self::MiningLaser
            | Self::BeamLaser
            | Self::MilitaryLaser
            | Self::NavalLaser
            | Self::AlienLaser => ModuleSlot::FrontLaser,
            Self::FuelScoops => ModuleSlot::UtilityFuelScoops,
            Self::SalvageCutter => ModuleSlot::UtilitySalvageCutter,
            Self::Ecm => ModuleSlot::UtilityEcm,
            Self::FuelStorage => ModuleSlot::FuelStorage(0),
            Self::BasicNavigation | Self::IntermediateNavigation | Self::AdvancedNavigation => {
                ModuleSlot::Navigation
            }
            Self::Targeting(_) | Self::AlienTargeting => ModuleSlot::Targeting,
            Self::MiningTargeting => ModuleSlot::MiningTargeting,
            Self::SalvageTargeting => ModuleSlot::SalvageTargeting,
            Self::Drive(_) => ModuleSlot::Drive,
            Self::Shield(_) => ModuleSlot::Shield,
            Self::Cabin(_) => ModuleSlot::PassengerCabin,
            _ => ModuleSlot::Energy,
        }
    }
    pub fn energy_recharge_multiplier(self) -> Option<u16> {
        match self {
            Self::BasicEnergySystem => Some(1),
            Self::ExtraEnergyUnit => Some(2),
            Self::NavalEnergyUnit => Some(3),
            Self::EliteEnergyUnit => Some(4),
            _ => None,
        }
    }
    fn navigation_grade(self) -> Option<NavigationGrade> {
        match self {
            Self::BasicNavigation => Some(NavigationGrade::Basic),
            Self::IntermediateNavigation => Some(NavigationGrade::Intermediate),
            Self::AdvancedNavigation => Some(NavigationGrade::Advanced),
            _ => None,
        }
    }
    fn xyzzy_supported(self) -> bool {
        matches!(
            self,
            Self::NavalLaser
                | Self::AlienLaser
                | Self::AlienTargeting
                | Self::EliteEnergyUnit
                | Self::MiningLaser
                | Self::AdvancedNavigation
                | Self::FuelScoops
                | Self::SalvageCutter
                | Self::Ecm
                | Self::FuelStorage
                | Self::Targeting(TargetingTier::Military)
                | Self::MiningTargeting
                | Self::SalvageTargeting
                | Self::Drive(DriveGrade::Advanced | DriveGrade::Alien)
                | Self::Shield(_)
        )
    }
    pub fn navigation_reach_ly(self) -> Option<u8> {
        self.navigation_grade()
            .and_then(NavigationGrade::module_reach_ly)
    }
    pub fn equipment_units(self) -> u16 {
        match self {
            Self::ExtraEnergyUnit => 2,
            Self::NavalEnergyUnit => 3,
            Self::EliteEnergyUnit => 4,
            Self::Targeting(_)
            | Self::AlienTargeting
            | Self::MiningTargeting
            | Self::SalvageTargeting => 1,
            Self::Drive(DriveGrade::Intermediate | DriveGrade::Advanced | DriveGrade::Alien) => 1,
            Self::FuelStorage | Self::Ecm | Self::SalvageCutter => 1,
            Self::Shield(grade) => grade.equipment_units(),
            Self::Cabin(_) => 1,
            _ => 0,
        }
    }
    fn shop(self) -> Option<(u32, u8)> {
        match self {
            Self::FuelScoops => Some((scoops::PRICE_TENTHS, scoops::REQUIRED_TL)),
            Self::SalvageCutter => Some((25_000, 7)),
            Self::Ecm => Some((21_000, 5)),
            Self::FuelStorage => Some((20_000, 1)),
            Self::PulseLaser => Some((14500, 3)),
            Self::MiningLaser => Some((MINING_LASER_PRICE_TENTHS, MINING_LASER_REQUIRED_TL)),
            Self::BeamLaser => Some((47000, 7)),
            Self::MilitaryLaser => Some((164000, 14)),
            Self::NavalLaser | Self::AlienLaser | Self::AlienTargeting => None,
            Self::ExtraEnergyUnit => Some((72000, 9)),
            Self::NavalEnergyUnit => Some((196000, 17)),
            Self::EliteEnergyUnit => Some((135000, 14)),
            Self::BasicEnergySystem | Self::BasicNavigation => None,
            Self::IntermediateNavigation => Some((30_000, 8)),
            Self::AdvancedNavigation => Some((90_000, 11)),
            Self::Targeting(tier) => Some((tier.price_tenths(), tier.required_technology())),
            // Frozen original shop, in credit tenths and displayed technology levels.
            Self::MiningTargeting => Some((20_000, 6)),
            Self::SalvageTargeting => Some((40_000, 8)),
            Self::Drive(DriveGrade::Basic | DriveGrade::Alien) => None,
            Self::Drive(DriveGrade::Intermediate) => Some((50_000, 10)),
            Self::Drive(DriveGrade::Advanced) => Some((150_000, 13)),
            Self::Shield(grade) => grade.ordinary_offer(),
            Self::Cabin(grade) => Some((grade.price_tenths(), 1)),
        }
    }
    fn prerequisite(self) -> Option<Self> {
        match self {
            Self::ExtraEnergyUnit => Some(Self::BasicEnergySystem),
            Self::NavalEnergyUnit => Some(Self::ExtraEnergyUnit),
            Self::EliteEnergyUnit => Some(Self::NavalEnergyUnit),
            Self::IntermediateNavigation => Some(Self::BasicNavigation),
            Self::AdvancedNavigation => Some(Self::IntermediateNavigation),
            Self::Targeting(tier) => tier.predecessor().map(Self::Targeting),
            Self::MiningTargeting | Self::SalvageTargeting => {
                Some(Self::Targeting(TargetingTier::Basic))
            }
            Self::Drive(DriveGrade::Intermediate) => Some(Self::Drive(DriveGrade::Basic)),
            Self::Drive(DriveGrade::Advanced) => Some(Self::Drive(DriveGrade::Intermediate)),
            Self::Shield(grade) => grade.predecessor().map(Self::Shield),
            _ => None,
        }
    }
    fn maximum_owned(self) -> usize {
        match self {
            Self::PulseLaser
            | Self::BeamLaser
            | Self::MilitaryLaser
            | Self::NavalLaser
            | Self::AlienLaser => 4,
            Self::MiningLaser => 5,
            Self::FuelStorage => usize::from(crate::navigation::MAX_FUEL_STORAGE_UNITS),
            // The shared inventory limit is stricter than the legacy ownership cap.
            Self::Cabin(_) => 256,
            _ => 1,
        }
    }
    fn tag(self) -> u8 {
        match self {
            Self::PulseLaser => 0,
            Self::MiningLaser => 1,
            Self::BasicEnergySystem => 2,
            Self::ExtraEnergyUnit => 3,
            Self::NavalEnergyUnit => 4,
            Self::EliteEnergyUnit => 5,
            Self::BeamLaser => 6,
            Self::MilitaryLaser => 7,
            Self::NavalLaser => 8,
            Self::FuelScoops => 9,
            Self::BasicNavigation => 10,
            Self::IntermediateNavigation => 11,
            Self::AdvancedNavigation => 12,
            Self::Targeting(tier) => 12 + tier as u8,
            Self::MiningTargeting => 19,
            Self::SalvageTargeting => 20,
            Self::Drive(DriveGrade::Basic) => 21,
            Self::Drive(DriveGrade::Intermediate) => 22,
            Self::Drive(DriveGrade::Advanced) => 23,
            Self::Shield(ShieldGrade::Alien) => 35,
            Self::Shield(grade) => 24 + grade as u8,
            Self::FuelStorage => 31,
            Self::Ecm => 32,
            Self::SalvageCutter => 33,
            Self::Drive(DriveGrade::Alien) => 34,
            Self::AlienLaser => 36,
            Self::AlienTargeting => 37,
            Self::Cabin(grade) => 40 + grade as u8,
        }
    }
    fn from_tag(tag: u8) -> Result<Self, SaveError> {
        match tag {
            0 => Ok(Self::PulseLaser),
            1 => Ok(Self::MiningLaser),
            2 => Ok(Self::BasicEnergySystem),
            3 => Ok(Self::ExtraEnergyUnit),
            4 => Ok(Self::NavalEnergyUnit),
            5 => Ok(Self::EliteEnergyUnit),
            6 => Ok(Self::BeamLaser),
            7 => Ok(Self::MilitaryLaser),
            8 => Ok(Self::NavalLaser),
            9 => Ok(Self::FuelScoops),
            10 => Ok(Self::BasicNavigation),
            11 => Ok(Self::IntermediateNavigation),
            12 => Ok(Self::AdvancedNavigation),
            13..=18 => Ok(Self::Targeting(TargetingTier::ALL[usize::from(tag - 13)])),
            19 => Ok(Self::MiningTargeting),
            20 => Ok(Self::SalvageTargeting),
            21 => Ok(Self::Drive(DriveGrade::Basic)),
            22 => Ok(Self::Drive(DriveGrade::Intermediate)),
            23 => Ok(Self::Drive(DriveGrade::Advanced)),
            24..=30 => Ok(Self::Shield(ShieldGrade::from_tag(tag - 24)?)),
            31 => Ok(Self::FuelStorage),
            32 => Ok(Self::Ecm),
            33 => Ok(Self::SalvageCutter),
            34 => Ok(Self::Drive(DriveGrade::Alien)),
            35 => Ok(Self::Shield(ShieldGrade::Alien)),
            36 => Ok(Self::AlienLaser),
            37 => Ok(Self::AlienTargeting),
            40..=45 => Ok(Self::Cabin(CabinGrade::ALL[usize::from(tag - 40)])),
            _ => Err(SaveError::InvalidEncoding),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleSlot {
    FrontLaser,
    LeftLaser,
    RightLaser,
    RearLaser,
    Energy,
    UtilityFuelScoops,
    UtilitySalvageCutter,
    UtilityEcm,
    FuelStorage(u8),
    Navigation,
    Targeting,
    MiningTargeting,
    SalvageTargeting,
    Drive,
    Shield,
    PassengerCabin,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleProvenance {
    StandardBirth,
    MedusaIssue {
        dock: DockContext,
        tick: u64,
        account_revision: u64,
    },
    XYZzy {
        grant: u32,
        dock: DockContext,
        tick: u64,
        account_revision: u64,
    },
    Paid {
        transaction: u32,
        dock: DockContext,
        tick: u64,
        account_revision: u64,
        paid_tenths: u32,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedModule {
    pub id: u64,
    pub kind: ModuleKind,
    pub slot: Option<ModuleSlot>,
    pub provenance: ModuleProvenance,
}
/// Read-only owned equipment and physical fit, without station shop offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModularFitSnapshot {
    pub items: Vec<OwnedModule>,
    pub fit_revision: u64,
    pub equipment_units_used: u16,
    pub equipment_units_capacity: u16,
    pub utility_mounts_used: u16,
    pub utility_mounts_capacity: u16,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModularEquipmentSnapshot {
    pub items: Vec<OwnedModule>,
    pub fit_revision: u64,
    pub mining_offer: Option<ModuleOffer>,
    pub offers: Vec<ModuleOffer>,
    pub equipment_units_used: u16,
    pub equipment_units_capacity: u16,
    pub utility_mounts_used: u16,
    pub utility_mounts_capacity: u16,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleOffer {
    pub kind: ModuleKind,
    pub price_tenths: u32,
    pub required_technology: u8,
    pub technology: u8,
    pub available: bool,
    pub slot: ModuleSlot,
    pub equipment_units: u16,
    pub prerequisite: Option<ModuleKind>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleAction {
    PurchaseMiningLaser,
    Purchase {
        kind: ModuleKind,
    },
    PurchaseLaser {
        kind: ModuleKind,
        facing: FlightView,
    },
    InstallLaser {
        item: u64,
        replacing: Option<u64>,
        facing: FlightView,
    },
    PurchaseFuelScoops,
    /// Reserved for the explicit XYZZY outfit; ordinary reviews refuse it.
    GrantStoredSalvageCutter,
    /// Internal reversible utility placement for an admitted external recovery.
    FlightSalvageExchange {
        source: crate::traffic::NpcId,
        cutter: u64,
        displaced_emp: Option<u64>,
        visit: u64,
        clock: u64,
        restoring: bool,
    },
    Store {
        item: u64,
    },
    Install {
        item: u64,
        replacing: Option<u64>,
    },
    Passenger(PassengerAction),
    Dispatch(DispatchAction),
    Bonded(BondedAction),
    OrbitalOutlook(PassengerAction),
    OrbitalEvacuation(PassengerAction),
    Rescue(RescueAction),
    #[doc(hidden)]
    GrantStoredMiningLaser,
    #[doc(hidden)]
    FlightLaserExchange {
        item: u64,
        replacing: u64,
        visit: u64,
        clock: u64,
        emission: u64,
        restoring: bool,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PassengerFamily {
    Journey,
    Outlook,
    Evacuation,
}

impl PassengerFamily {
    fn reward(self) -> u32 {
        match self {
            Self::Journey => PASSAGE_REWARD_TENTHS,
            Self::Outlook => outlook::REWARD_TENTHS,
            Self::Evacuation => evacuation::REWARD_TENTHS,
        }
    }
}

impl ModuleAction {
    fn passenger_action(self) -> Option<(PassengerAction, PassengerFamily)> {
        match self {
            Self::Passenger(action) => Some((action, PassengerFamily::Journey)),
            Self::OrbitalOutlook(action) => Some((action, PassengerFamily::Outlook)),
            Self::OrbitalEvacuation(action) => Some((action, PassengerFamily::Evacuation)),
            _ => None,
        }
    }

    fn purchase_kind(self) -> Option<ModuleKind> {
        match self {
            Self::PurchaseFuelScoops => Some(ModuleKind::FuelScoops),
            Self::GrantStoredSalvageCutter => Some(ModuleKind::SalvageCutter),
            Self::PurchaseMiningLaser | Self::GrantStoredMiningLaser => {
                Some(ModuleKind::MiningLaser)
            }
            Self::Purchase { kind } | Self::PurchaseLaser { kind, .. } => Some(kind),
            _ => None,
        }
    }
}
fn validate_purchase(kind: ModuleKind, technology: u8, credits: u32) -> Result<(), ModuleError> {
    let (price, required) = kind.shop().ok_or(ModuleError::NotForSale)?;
    if technology < required {
        return Err(if kind == ModuleKind::FuelScoops {
            ModuleError::BerthRequired
        } else {
            ModuleError::TechnologyUnavailable
        });
    }
    if credits < price {
        return Err(ModuleError::InsufficientCredits);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleError {
    DispatchUnavailable,
    BondedUnavailable,
    NoCommander,
    StaleReview,
    Paused,
    BerthRequired,
    MissingItem,
    NotForSale,
    TechnologyUnavailable,
    MissingPrerequisite,
    StaleOccupant,
    LowerTargetingGrade,
    DriveRequired,
    ShieldRequired,
    FuelCapacityOccupied,
    CabinOccupied,
    PassageConsent,
    PassageClosed,
    PassageHistory,
    NoChange,
    Capacity,
    InsufficientCredits,
    SequenceExhausted,
    Save(SaveError),
}
impl fmt::Display for ModuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::BondedUnavailable {
            return f.write_str(
                "TOREN cannot accept this transaction for the current ship or consignment",
            );
        }
        if *self == Self::DispatchUnavailable {
            return f
                .write_str("This sealed dispatch is unavailable for the current ship or berth");
        }
        write!(f, "Equipment refused: {self:?}")
    }
}
impl std::error::Error for ModuleError {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleReview {
    action: ModuleAction,
    dock: DockContext,
    tick: u64,
    epoch: u64,
    revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Event {
    xyzzy: bool,
    action: ModuleAction,
    item: u64,
    dock: DockContext,
    tick: u64,
    revision: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct State {
    // Derived from the first authenticated hull issue at world restore.
    mount_issue: Option<(DockContext, u64, u64)>,
    events: Vec<Event>,
    cargo_fit_history: Vec<fuel_history::CargoFit>,
    history: history::History,
    naval_berth: Option<NavalBerth>,
    salvage: salvage::State,
    outlook: outlook::State,
    rescue_flight: rescue::RescueFlight,
}
pub struct PreparedModule<'a> {
    world: &'a mut World,
    state: State,
    account: CommanderAccount,
    combat: super::combat::State,
    bytes: Vec<u8>,
    item: u64,
}
impl PreparedModule<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn item(&self) -> u64 {
        self.item
    }
    pub fn publish_with<E>(self, writer: impl FnOnce(&[u8]) -> Result<(), E>) -> Result<u64, E> {
        writer(&self.bytes)?;
        Ok(self.commit())
    }
    pub fn commit(self) -> u64 {
        self.world.commander_account = Some(self.account);
        self.world.modular = self.state;
        self.world.combat = self.combat;
        self.item
    }
}
/// An immutable readout, not a public work capability. Root mints MC1's opaque authority from
/// a fresh read of this actual fit and the same account revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FittedMiningTool {
    pub owner: u64,
    pub hull: u64,
    pub account_revision: u64,
    pub epoch: u64,
    pub item: u64,
    pub damage: u16,
    pub range: u16,
    pub energy_cost_hundredths: u16,
    pub heat_cost_fifths: u16,
    pub cooldown_ticks: u8,
}
#[derive(Default)]
pub(super) struct Ledger {
    pub(super) items: Vec<OwnedModule>,
    pub(super) paid: u32,
    pub(super) revision: u64,
    pub(super) navigation_changes: Vec<NavigationFitChange>,
    test_tank_items: Vec<u64>,
    passage: cabins::Passage,
    dispatch: dispatch::Dispatch,
    bonded: bonded::Bonded,
    outlook: cabins::Passage,
    evacuation: evacuation::Evacuation,
    rescue: rescue::Rescue,
    auto_return: Option<u64>,
    salvage_return: Option<salvage::Exchange>,
    pending_mount_issue: Option<(DockContext, u64, u64)>,
    has_side_mounts: bool,
}
impl Ledger {
    pub(super) fn contract_totals(&self) -> (u32, u64) {
        (
            self.dispatch.earnings + self.bonded.credited,
            self.dispatch.events + self.bonded.events,
        )
    }
    pub(super) fn bonds_paid(&self) -> u32 {
        self.bonded.records.len() as u32 * bonded::BOND
    }

    pub(super) fn passenger_totals(&self) -> (u32, u64) {
        (
            self.passage.reward(PASSAGE_REWARD_TENTHS)
                + self.outlook.reward(outlook::REWARD_TENTHS)
                + self.evacuation.reward()
                + self.rescue.reward(),
            self.passage.events + self.outlook.events + self.evacuation.events + self.rescue.events,
        )
    }
    fn birth_laser(owner: u64) -> Result<OwnedModule, SaveError> {
        Ok(OwnedModule {
            id: owner.checked_add(7).ok_or(INVALID)?,
            kind: ModuleKind::PulseLaser,
            slot: Some(ModuleSlot::FrontLaser),
            provenance: ModuleProvenance::StandardBirth,
        })
    }
    fn born(owner: u64) -> Result<Self, SaveError> {
        Ok(Self {
            items: vec![
                Self::birth_laser(owner)?,
                OwnedModule {
                    id: owner.checked_add(5).ok_or(INVALID)?,
                    kind: ModuleKind::BasicEnergySystem,
                    slot: Some(ModuleSlot::Energy),
                    provenance: ModuleProvenance::StandardBirth,
                },
                OwnedModule {
                    id: owner.checked_add(4).ok_or(INVALID)?,
                    kind: ModuleKind::BasicNavigation,
                    slot: Some(ModuleSlot::Navigation),
                    provenance: ModuleProvenance::StandardBirth,
                },
                OwnedModule {
                    id: owner.checked_add(6).ok_or(INVALID)?,
                    kind: ModuleKind::Drive(DriveGrade::Basic),
                    slot: Some(ModuleSlot::Drive),
                    provenance: ModuleProvenance::StandardBirth,
                },
                OwnedModule {
                    id: owner.checked_add(3).ok_or(INVALID)?,
                    kind: ModuleKind::Shield(ShieldGrade::Basic),
                    slot: Some(ModuleSlot::Shield),
                    provenance: ModuleProvenance::StandardBirth,
                },
            ],
            ..Self::default()
        })
    }
    pub(super) fn fitted(&self, slot: ModuleSlot) -> Option<OwnedModule> {
        self.items.iter().find(|i| i.slot == Some(slot)).copied()
    }
    fn front(&self) -> Option<OwnedModule> {
        self.fitted(ModuleSlot::FrontLaser)
    }
    pub(super) fn navigation_grade(&self) -> NavigationGrade {
        self.fitted(ModuleSlot::Navigation)
            .and_then(|item| item.kind.navigation_grade())
            .unwrap_or(NavigationGrade::Empty)
    }
    pub(super) fn jump_reach_ly(&self) -> f64 {
        self.navigation_grade().reach_ly()
    }
    pub(super) fn drive(&self) -> Option<(u64, DriveGrade)> {
        let item = self.fitted(ModuleSlot::Drive)?;
        match item.kind {
            ModuleKind::Drive(grade) => Some((item.id, grade)),
            _ => None,
        }
    }
    fn fitted_units(&self) -> u16 {
        self.items
            .iter()
            .filter(|i| i.slot.is_some())
            .map(|i| i.kind.equipment_units())
            .sum()
    }
    fn awake_cabin_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| cabins::fitted_cabin(item).is_some_and(CabinGrade::supports_awake))
            .count()
    }
    pub(super) fn fuel_storage_count(&self) -> u8 {
        self.items
            .iter()
            .filter(|item| matches!(item.slot, Some(ModuleSlot::FuelStorage(_))))
            .count() as u8
    }
    fn ordinary_tank_mounts(&self) -> u16 {
        u16::from(self.fuel_storage_count())
            + u16::from(self.fitted(ModuleSlot::UtilityFuelScoops).is_some())
            + u16::from(self.fitted(ModuleSlot::UtilitySalvageCutter).is_some())
            + u16::from(self.fitted(ModuleSlot::UtilityEcm).is_some())
    }
    fn replay_with_test_tanks(
        &mut self,
        world: &World,
        event: Event,
        counters: &mut [u32; 2],
    ) -> Result<(), SaveError> {
        let previous = self.fuel_storage_count();
        self.replay(event, counters).map_err(|_| INVALID)?;
        let fitted = self.fuel_storage_count();
        if (fitted > previous
            && world
                .xyzzy
                .authorizes_max_tanks(event.dock, event.tick, event.revision))
            || world
                .xyzzy
                .authorizes_alien_outfit(event.dock, event.tick, event.revision)
        {
            self.mark_test_tanks();
        }
        Ok(())
    }

    fn mark_test_tanks(&mut self) {
        self.test_tank_items = self
            .items
            .iter()
            .filter(|item| matches!(item.slot, Some(ModuleSlot::FuelStorage(_))))
            .map(|item| item.id)
            .collect();
    }
    pub(super) fn test_fit_allowance(&self, maximum_medusa: bool) -> u16 {
        self.test_tank_items.len() as u16 + self.test_cutter_allowance(maximum_medusa)
    }
    pub(super) fn test_cutter_allowance(&self, maximum_medusa: bool) -> u16 {
        u16::from(maximum_medusa && self.fitted(ModuleSlot::UtilitySalvageCutter).is_some())
    }
    fn budget_usage(
        &self,
        account: &CommanderAccount,
        emp_mounts: u16,
    ) -> Result<(u16, u16), ModuleError> {
        Ok((
            self.fitted_units() + account.equipment_state().units_used(),
            scoops::mounts_used(&self.items, account, emp_mounts)?,
        ))
    }
    fn validate_budgets(
        &self,
        account: &CommanderAccount,
        emp_mounts: u16,
        allowance: u16,
    ) -> Result<(), ModuleError> {
        let definition = account
            .equipment_definition()
            .map_err(|_| ModuleError::BerthRequired)?;
        let (units, mounts) = self.budget_usage(account, emp_mounts)?;
        if units.saturating_sub(allowance) > definition.equipment_units_capacity
            || mounts.saturating_sub(allowance) > definition.utility_mounts_capacity
        {
            return Err(ModuleError::Capacity);
        }
        Ok(())
    }
    fn install(&mut self, index: usize, replacing: Option<u64>) -> Result<(), ModuleError> {
        self.install_at(index, replacing, None)
    }
    fn install_at(
        &mut self,
        index: usize,
        replacing: Option<u64>,
        facing: Option<FlightView>,
    ) -> Result<(), ModuleError> {
        let slot = if let Some(facing) = facing {
            self.laser_slot(self.items[index].kind, facing)?
        } else if self.items[index].kind == ModuleKind::FuelStorage {
            if replacing.is_some() {
                return Err(ModuleError::StaleOccupant);
            }
            (0..crate::navigation::MAX_FUEL_STORAGE_UNITS)
                .map(ModuleSlot::FuelStorage)
                .find(|&slot| self.fitted(slot).is_none())
                .ok_or(ModuleError::Capacity)?
        } else {
            self.items[index].kind.slot()
        };
        // A cabin is a separate physical module; fitting one never ejects another.
        if slot == ModuleSlot::PassengerCabin {
            if replacing.is_some() {
                return Err(ModuleError::StaleOccupant);
            }
            self.items[index].slot = Some(slot);
            return Ok(());
        }
        if matches!(
            slot,
            ModuleSlot::MiningTargeting | ModuleSlot::SalvageTargeting
        ) && self.fitted(ModuleSlot::Targeting).is_none()
        {
            return Err(ModuleError::MissingPrerequisite);
        }
        let fitted = self.fitted(slot);
        if fitted.map(|i| i.id) != replacing {
            return Err(ModuleError::StaleOccupant);
        }
        if let (
            ModuleKind::Targeting(next),
            Some(OwnedModule {
                kind: ModuleKind::Targeting(current),
                ..
            }),
        ) = (self.items[index].kind, fitted)
            && next < current
        {
            return Err(ModuleError::LowerTargetingGrade);
        }
        for item in &mut self.items {
            if item.slot == Some(slot) {
                item.slot = None;
            }
        }
        self.items[index].slot = Some(slot);
        Ok(())
    }
    fn replay(&mut self, event: Event, counters: &mut [u32; 2]) -> Result<(), ModuleError> {
        let index = usize::from(event.xyzzy);
        if event.action.purchase_kind().is_some() {
            counters[index] = counters[index]
                .checked_add(1)
                .ok_or(ModuleError::SequenceExhausted)?;
        }
        self.apply(event, counters[index])
    }
    fn prerequisites_satisfied(&self, kind: ModuleKind) -> bool {
        kind.prerequisite().is_none_or(|required| {
            self.items.iter().any(|item| {
                item.kind == required
                    && (!matches!(kind, ModuleKind::Drive(_))
                        || item.slot == Some(ModuleSlot::Drive))
            })
        })
    }
    fn apply(&mut self, event: Event, transaction: u32) -> Result<(), ModuleError> {
        self.issue_mounts_through(event.revision)?;
        let facing = match event.action {
            ModuleAction::PurchaseLaser { facing, .. }
            | ModuleAction::InstallLaser { facing, .. } => {
                if event.xyzzy && event.action.purchase_kind() != Some(ModuleKind::AlienLaser) {
                    return Err(ModuleError::NotForSale);
                }
                Some(facing)
            }
            _ => None,
        };
        if self.salvage_return.is_some()
            && !matches!(event.action, ModuleAction::FlightSalvageExchange { .. })
        {
            return Err(ModuleError::Capacity);
        }
        if let ModuleAction::FlightLaserExchange {
            item,
            replacing,
            restoring,
            ..
        } = event.action
        {
            return self.apply_flight_laser_exchange(event, item, replacing, restoring);
        }
        if matches!(
            event.action,
            ModuleAction::GrantStoredMiningLaser | ModuleAction::GrantStoredSalvageCutter
        ) && !event.xyzzy
        {
            return Err(ModuleError::NotForSale);
        }
        if let Some(kind) = event.action.purchase_kind() {
            self.apply_purchase(event, transaction, kind, facing)?;
        } else {
            match event.action {
                ModuleAction::FlightSalvageExchange { .. } => self.apply_salvage_exchange(event)?,
                ModuleAction::Store { item } => self.store_fitted_item(item)?,
                ModuleAction::Install { item, replacing }
                | ModuleAction::InstallLaser {
                    item, replacing, ..
                } => {
                    self.refit_owned_item(item, replacing, facing)?;
                }
                ModuleAction::PurchaseMiningLaser
                | ModuleAction::GrantStoredMiningLaser
                | ModuleAction::FlightLaserExchange { .. }
                | ModuleAction::PurchaseFuelScoops
                | ModuleAction::GrantStoredSalvageCutter
                | ModuleAction::Purchase { .. }
                | ModuleAction::PurchaseLaser { .. } => {
                    return Err(ModuleError::NotForSale);
                }
                ModuleAction::Bonded(action) => return self.apply_bonded(event, action),
                ModuleAction::Dispatch(action) => return self.apply_dispatch(event, action),
                ModuleAction::Rescue(action) => return self.apply_rescue(event, action),
                ModuleAction::OrbitalEvacuation(action) => {
                    return self.apply_evacuation(event, action);
                }
                ModuleAction::Passenger(action) => return self.apply_passage(event, action, false),
                ModuleAction::OrbitalOutlook(action) => {
                    return self.apply_passage(event, action, true);
                }
            }
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(ModuleError::SequenceExhausted)?;
        Ok(())
    }

    fn apply_flight_laser_exchange(
        &mut self,
        event: Event,
        item: u64,
        replacing: u64,
        restoring: bool,
    ) -> Result<(), ModuleError> {
        if event.xyzzy
            || event.item != item
            || self.front().is_none_or(|front| front.id != replacing)
        {
            return Err(ModuleError::StaleOccupant);
        }
        let index = self
            .items
            .iter()
            .position(|i| i.id == item && i.slot.is_none())
            .ok_or(ModuleError::MissingItem)?;
        let current = self.front().ok_or(ModuleError::MissingItem)?;
        let target = self.items[index];
        let combat = |kind| {
            kind != ModuleKind::MiningLaser && super::OrdinaryWeapon::from_module(kind).is_some()
        };
        let adopting = !restoring
            && current.kind == ModuleKind::MiningLaser
            && combat(target.kind)
            && self.auto_return.is_none();
        if adopting {
            self.auto_return = Some(item);
        } else if !restoring
            && target.kind == ModuleKind::MiningLaser
            && combat(current.kind)
            && self.auto_return.is_none()
        {
            self.auto_return = Some(replacing);
        } else if restoring
            && current.kind == ModuleKind::MiningLaser
            && combat(target.kind)
            && self.auto_return == Some(item)
        {
            self.auto_return = None;
        } else {
            return Err(ModuleError::StaleOccupant);
        }
        if !adopting {
            self.install(index, Some(replacing))?;
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(ModuleError::SequenceExhausted)?;
        Ok(())
    }

    fn apply_purchase(
        &mut self,
        event: Event,
        transaction: u32,
        kind: ModuleKind,
        facing: Option<FlightView>,
    ) -> Result<(), ModuleError> {
        let price = if event.xyzzy {
            0
        } else {
            kind.shop().ok_or(ModuleError::NotForSale)?.0
        };
        if self.items.iter().filter(|i| i.kind == kind).count() >= kind.maximum_owned() {
            return Err(ModuleError::Capacity);
        }
        if !event.xyzzy && !self.prerequisites_satisfied(kind) {
            return Err(ModuleError::MissingPrerequisite);
        }
        let replacing =
            if kind == ModuleKind::FuelStorage || kind.slot() == ModuleSlot::PassengerCabin {
                None
            } else {
                self.fitted(if let Some(facing) = facing {
                    self.laser_slot(kind, facing)?
                } else {
                    kind.slot()
                })
                .map(|i| i.id)
            };
        self.items.push(OwnedModule {
            id: event.item,
            kind,
            slot: None,
            provenance: if event.xyzzy {
                ModuleProvenance::XYZzy {
                    grant: transaction,
                    dock: event.dock,
                    tick: event.tick,
                    account_revision: event.revision,
                }
            } else {
                ModuleProvenance::Paid {
                    transaction,
                    dock: event.dock,
                    tick: event.tick,
                    account_revision: event.revision,
                    paid_tenths: price,
                }
            },
        });
        if !matches!(
            event.action,
            ModuleAction::GrantStoredMiningLaser | ModuleAction::GrantStoredSalvageCutter
        ) {
            self.install_at(self.items.len() - 1, replacing, facing)?;
            if self.items.last().and_then(|i| i.slot) == Some(ModuleSlot::FrontLaser) {
                self.auto_return = None;
            }
        }
        self.paid = self
            .paid
            .checked_add(if event.xyzzy { 0 } else { price })
            .ok_or(ModuleError::SequenceExhausted)?;
        Ok(())
    }

    fn store_fitted_item(&mut self, item: u64) -> Result<(), ModuleError> {
        if self
            .salvage_return
            .is_some_and(|exchange| exchange.cutter == item)
        {
            return Err(ModuleError::Capacity);
        }
        if self.passage.occupied(item)
            || self.outlook.occupied(item)
            || self.evacuation.occupied(item)
            || self.rescue.reserved(item)
        {
            return Err(ModuleError::CabinOccupied);
        }
        let i = self
            .items
            .iter_mut()
            .find(|i| i.id == item)
            .ok_or(ModuleError::MissingItem)?;
        if i.slot.is_none() {
            return Err(ModuleError::NoChange);
        }
        if i.slot == Some(ModuleSlot::Drive) {
            return Err(ModuleError::DriveRequired);
        }
        if i.slot == Some(ModuleSlot::Shield) {
            return Err(ModuleError::ShieldRequired);
        }
        if i.slot == Some(ModuleSlot::FrontLaser) {
            self.auto_return = None;
        }
        i.slot = None;
        self.test_tank_items.retain(|&id| id != item);
        Ok(())
    }

    fn refit_owned_item(
        &mut self,
        item: u64,
        replacing: Option<u64>,
        facing: Option<FlightView>,
    ) -> Result<(), ModuleError> {
        let index = self
            .items
            .iter()
            .position(|i| i.id == item)
            .ok_or(ModuleError::MissingItem)?;
        if self.items[index].slot.is_some() {
            return Err(ModuleError::NoChange);
        }
        self.install_at(index, replacing, facing)?;
        if self.items[index].slot == Some(ModuleSlot::FrontLaser) {
            self.auto_return = None;
        }
        Ok(())
    }
}

// OriginalWorlds/catalogue.json at a11fe169 lists G01-S235 at TL17.
fn module_shop_technology(system: SystemId, kind: ModuleKind) -> Option<u8> {
    if system == SystemId::AELAVIA {
        return (kind == ModuleKind::NavalEnergyUnit).then_some(17);
    }
    let site = super::services::service_site(system)?;
    Some(crate::equipment::definition().ok()?.offer(site).technology)
}

fn aelavia_naval_purchase(system: SystemId, action: ModuleAction) -> bool {
    system == SystemId::AELAVIA && action.purchase_kind() == Some(ModuleKind::NavalEnergyUnit)
}

fn validate_module_purchase(e: &Event, owner: u64, mut transaction: u32) -> Result<u32, SaveError> {
    if let Some(kind) = e.action.purchase_kind() {
        if !e.xyzzy {
            let (_, required) = kind.shop().ok_or(INVALID)?;
            if module_shop_technology(e.dock.system(), kind).ok_or(INVALID)? < required {
                return Err(INVALID);
            }
            transaction = transaction.checked_add(1).ok_or(INVALID)?;
            // Ammo owns the preceding 100000 paid identity positions. This domain never
            // aliases a born item or a finite missile receipt on the same owner.
            if transaction > 100000
                || e.item
                    != owner
                        .checked_add(100010 + u64::from(transaction))
                        .ok_or(INVALID)?
            {
                return Err(INVALID);
            }
        }
    } else if match e.action {
        ModuleAction::Store { item }
        | ModuleAction::Install { item, .. }
        | ModuleAction::InstallLaser { item, .. } => item != e.item,
        _ => false,
    } {
        return Err(INVALID);
    }
    Ok(transaction)
}

impl State {
    pub(super) fn recovery_fit_at(
        &self,
        revision: u64,
        owner: u64,
    ) -> Result<Option<[u64; 3]>, SaveError> {
        let ledger = self.ledger_at_revision(owner, revision)?;
        Ok((|| {
            Some([
                ledger.fitted(ModuleSlot::Targeting)?.id,
                ledger.fitted(ModuleSlot::SalvageTargeting)?.id,
                ledger.fitted(ModuleSlot::UtilityFuelScoops)?.id,
            ])
        })())
    }

    pub(super) fn extraction_scoop_at(
        &self,
        revision: u64,
        owner: u64,
    ) -> Result<Option<u64>, SaveError> {
        let ledger = self.ledger_at_revision(owner, revision)?;
        Ok((|| {
            ledger.fitted(ModuleSlot::Targeting)?;
            ledger.fitted(ModuleSlot::MiningTargeting)?;
            Some(ledger.fitted(ModuleSlot::UtilityFuelScoops)?.id)
        })())
    }
    pub(super) fn extraction_fit_at(
        &self,
        revision: u64,
        owner: u64,
    ) -> Result<Option<[u64; 4]>, SaveError> {
        let ledger = self.ledger_at_revision(owner, revision)?;
        let items = (|| {
            Some([
                ledger.fitted(ModuleSlot::Targeting)?.id,
                ledger.fitted(ModuleSlot::MiningTargeting)?.id,
                ledger
                    .fitted(ModuleSlot::FrontLaser)
                    .filter(|i| i.kind == ModuleKind::MiningLaser)?
                    .id,
                ledger.fitted(ModuleSlot::UtilityFuelScoops)?.id,
            ])
        })();
        Ok(items)
    }
    pub(super) fn ledger_at_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<Ledger, SaveError> {
        let mut ledger = self.born_ledger(owner)?;
        let mut counters = [0; 2];
        for event in self
            .events
            .iter()
            .take_while(|event| event.revision <= revision)
        {
            ledger.replay(*event, &mut counters).map_err(|_| INVALID)?;
        }
        Ok(ledger)
    }
    pub(super) fn fitted_jump_reach_at(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<Option<f64>, SaveError> {
        let ledger = self.ledger_at_revision(owner, revision)?;
        Ok(ledger.drive().map(|_| ledger.jump_reach_ly()))
    }

    pub(super) fn survey_reach_at_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<(f64, u16), SaveError> {
        let ledger = self.ledger_at_revision(owner, revision)?;
        ledger.drive().ok_or(INVALID)?;
        Ok((
            ledger.jump_reach_ly(),
            crate::navigation::fuel_capacity(ledger.fuel_storage_count()),
        ))
    }
    pub(super) fn survey_computer_at_account_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<Option<u64>, SaveError> {
        Ok(self
            .ledger_at_revision(owner, revision)?
            .fitted(ModuleSlot::Targeting)
            .map(|item| item.id))
    }
    pub(super) fn survey_computer_at_tick(
        &self,
        owner: u64,
        tick: u64,
        visit: u64,
    ) -> Option<(u64, u64)> {
        let ledger = self.ledger_at(owner, tick, visit)?;
        Some((ledger.fitted(ModuleSlot::Targeting)?.id, ledger.revision))
    }
    pub(super) fn fuel_capacity_at_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<u16, SaveError> {
        Ok(crate::navigation::fuel_capacity(
            self.ledger_at_revision(owner, revision)?
                .fuel_storage_count(),
        ))
    }
    pub(super) fn jump_reach_at_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<f64, SaveError> {
        Ok(self.ledger_at_revision(owner, revision)?.jump_reach_ly())
    }
    pub(super) fn ecm_fitted_at_revision(
        &self,
        owner: u64,
        revision: u64,
    ) -> Result<bool, SaveError> {
        Ok(self
            .ledger_at_revision(owner, revision)?
            .fitted(ModuleSlot::UtilityEcm)
            .is_some())
    }
    pub(super) fn storage_count_possible_at_visit(
        &self,
        owner: u64,
        visit: u64,
        count: u8,
    ) -> Result<bool, SaveError> {
        let mut ledger = self.born_ledger(owner)?;
        let mut counters = [0; 2];
        let mut possible = false;
        for event in self
            .events
            .iter()
            .take_while(|event| event.dock.visit() <= visit)
        {
            if event.dock.visit() == visit && ledger.fuel_storage_count() == count {
                possible = true;
            }
            ledger.replay(*event, &mut counters).map_err(|_| INVALID)?;
        }
        Ok(possible || ledger.fuel_storage_count() == count)
    }
    pub(super) fn account_events(&self, owner: u64) -> Result<Vec<super::AccountEvent>, SaveError> {
        let mut ledger = self.born_ledger(owner)?;
        let mut counters = [0; 2];
        let mut events = Vec::new();
        for e in &self.events {
            let previous = ledger.fuel_storage_count();
            let previous_credit = ledger.bonded.credited;
            let previous_earnings = ledger.dispatch.earnings;
            ledger.replay(*e, &mut counters).map_err(|_| INVALID)?;
            let count = ledger.fuel_storage_count();
            let paid = e.action.purchase_kind().map(|kind| {
                if e.xyzzy {
                    0
                } else {
                    kind.shop().map_or(0, |s| s.0)
                }
            });
            let effect = if previous != count {
                super::AccountEffect::TankFit {
                    count,
                    paid: paid.unwrap_or(0),
                }
            } else if let Some(paid) = paid {
                super::AccountEffect::Debit(paid)
            } else if let ModuleAction::Bonded(action) = e.action {
                if action == BondedAction::OpenBoard {
                    super::AccountEffect::ObserveFuel(
                        dispatch::collection_terms(e.item).ok_or(INVALID)?.0,
                    )
                } else if matches!(action, BondedAction::Accept(_)) {
                    super::AccountEffect::Bond {
                        fuel: dispatch::collection_terms(e.item).ok_or(INVALID)?.0,
                        paid: bonded::BOND,
                    }
                } else {
                    super::AccountEffect::Reward(ledger.bonded.credited - previous_credit)
                }
            } else if let ModuleAction::Dispatch(action) = e.action {
                match action {
                    DispatchAction::OpenBoard | DispatchAction::Collect(_) => {
                        super::AccountEffect::ObserveFuel(
                            dispatch::collection_terms(e.item).ok_or(INVALID)?.0,
                        )
                    }
                    DispatchAction::Receive => {
                        super::AccountEffect::Reward(ledger.dispatch.earnings - previous_earnings)
                    }
                    DispatchAction::Abandon => super::AccountEffect::Debit(0),
                }
            } else if let ModuleAction::Rescue(action) = e.action {
                match action {
                    RescueAction::Accept
                    | RescueAction::RequestReplies
                    | RescueAction::BoardBoth => super::AccountEffect::ObserveFuel(
                        cabins::receipt_fuel(e.item).ok_or(INVALID)?,
                    ),
                    RescueAction::ReceiveAll => super::AccountEffect::Reward(rescue::REWARD),
                    _ => super::AccountEffect::Debit(0),
                }
            } else if let Some((action, family)) = e.action.passenger_action() {
                match action {
                    PassengerAction::RequestReplies | PassengerAction::Board => {
                        super::AccountEffect::ObserveFuel(
                            cabins::receipt_fuel(e.item).ok_or(INVALID)?,
                        )
                    }
                    PassengerAction::Receive => super::AccountEffect::Reward(family.reward()),
                    PassengerAction::Cancel if family == PassengerFamily::Evacuation => {
                        super::AccountEffect::ObserveFuel(
                            cabins::receipt_fuel(e.item).ok_or(INVALID)?,
                        )
                    }
                    PassengerAction::Cancel => super::AccountEffect::Debit(0),
                }
            } else if matches!(
                e.action,
                ModuleAction::FlightSalvageExchange { .. }
                    | ModuleAction::FlightLaserExchange { .. }
            ) || (self.history.tracks_revision(e.revision)
                && matches!(
                    e.action,
                    ModuleAction::Store { .. }
                        | ModuleAction::Install { .. }
                        | ModuleAction::InstallLaser { .. }
                ))
            {
                super::AccountEffect::Debit(0)
            } else {
                continue;
            };
            events.push(super::AccountEvent {
                revision: e.revision,
                effect,
            });
        }
        events.extend(self.cargo_account_events());
        Ok(events)
    }

    pub(super) fn fleet_records(&self) -> std::collections::BTreeSet<&'static str> {
        self.events
            .iter()
            .filter_map(|e| match e.action {
                ModuleAction::Dispatch(DispatchAction::Collect(_)) => Some("G01"),
                ModuleAction::Bonded(BondedAction::Accept(_)) => Some("G03"),
                ModuleAction::Passenger(PassengerAction::Board) => Some("G04"),
                ModuleAction::OrbitalOutlook(PassengerAction::Board) => Some("G05"),
                ModuleAction::Rescue(RescueAction::Accept) => Some("G08"),
                ModuleAction::OrbitalEvacuation(PassengerAction::Board) => Some("G14"),
                _ => None,
            })
            .collect()
    }

    pub(super) fn contract_occupancy(&self, carrier_destroyed: bool) -> (usize, usize) {
        let (passenger_records, passenger_active) = self.passenger_counts_at(u64::MAX);
        let (bonded_records, bonded_hold) = self.bonded_occupancy(carrier_destroyed);
        let (dispatch_records, dispatch_active) = self.dispatch_occupancy(carrier_destroyed);
        (
            passenger_records + dispatch_records + bonded_records,
            if carrier_destroyed {
                0
            } else {
                passenger_active
            } + dispatch_active
                + usize::from(bonded_hold > 0),
        )
    }

    pub(in crate::flight) fn evacuation_aboard_at(&self, revision: u64) -> bool {
        self.events
            .iter()
            .rev()
            .find_map(|event| match event.action {
                ModuleAction::OrbitalEvacuation(action) if event.revision <= revision => {
                    Some(action == PassengerAction::Board)
                }
                _ => None,
            })
            .unwrap_or(false)
    }

    pub(super) fn boarding_jump_count(&self, action: ModuleAction) -> Option<u64> {
        let dock = self.events.iter().find(|e| e.action == action)?.dock;
        dock.visit().checked_sub(dock.sequence())
    }

    pub(super) fn passenger_aboard_at(&self, revision: u64) -> bool {
        self.passenger_counts_at(revision).1 > 0
    }

    fn passenger_counts_at(&self, revision: u64) -> (usize, usize) {
        let mut boarded = [false; 4];
        let mut aboard = [false; 4];
        for event in self
            .events
            .iter()
            .take_while(|event| event.revision <= revision)
        {
            if let ModuleAction::Rescue(action) = event.action {
                match action {
                    RescueAction::Accept => {
                        boarded[3] = true;
                        aboard[3] = true;
                    }
                    RescueAction::ReceiveAll | RescueAction::ReturnSafely => aboard[3] = false,
                    _ => {}
                }
            }
            match event.action.passenger_action() {
                Some((PassengerAction::Board, family)) => {
                    boarded[family as usize] = true;
                    aboard[family as usize] = true;
                }
                Some((PassengerAction::Receive | PassengerAction::Cancel, family)) => {
                    aboard[family as usize] = false
                }
                _ => {}
            }
        }
        (
            boarded.into_iter().filter(|v| *v).count(),
            aboard.into_iter().filter(|v| *v).count(),
        )
    }

    fn purchase_count(&self) -> usize {
        self.events
            .iter()
            .filter(|e| !e.xyzzy && e.action.purchase_kind().is_some())
            .count()
    }

    /// Read-only historical actual item/fit proof for a retained work emission.
    pub(super) fn mining_was_fitted(&self, hit: &crate::mining::MiningStroke) -> bool {
        let Ok(mut ledger) = self.born_ledger(hit.owner.owner) else {
            return false;
        };
        let mut counters = [0; 2];
        for e in self
            .events
            .iter()
            .filter(|e| e.revision <= hit.account_revision)
        {
            if e.dock.owner().seed() != hit.owner.owner
                || e.dock.ship().ordinal() != hit.owner.hull
                || e.dock.visit() >= hit.owner.visit
                || e.tick > hit.world_tick
            {
                return false;
            }
            if ledger.replay(*e, &mut counters).is_err() {
                return false;
            }
        }
        ledger.front().is_some_and(|i| {
            i.id == hit.item
                && i.kind == ModuleKind::MiningLaser
                && matches!(
                    i.provenance,
                    ModuleProvenance::Paid { .. } | ModuleProvenance::XYZzy { .. }
                )
        })
    }
    fn grant_count(&self) -> usize {
        self.events
            .iter()
            .filter(|e| e.xyzzy && e.action.purchase_kind().is_some())
            .count()
    }
    pub(super) fn paid_count(&self) -> usize {
        self.events
            .iter()
            .filter(|e| e.action.purchase_kind().is_some())
            .count()
    }
    pub(super) fn ledger(
        &self,
        world: &World,
        account: &CommanderAccount,
    ) -> Result<Ledger, SaveError> {
        let owner = world.combat_identity().ok_or(INVALID)?.owner;
        self.validate_outlook_replay(world)?;
        let mut ledger = self.born_ledger(owner)?;
        let mut transaction = 0_u32;
        let mut grants = 0_u32;
        let mut previous: Option<Event> = None;
        let mut previous_exchange: Option<(u64, u64, u64)> = None;
        let stock = crate::equipment::definition().map_err(|_| INVALID)?;
        for e in &self.events {
            let budget = stock.for_player(world.xyzzy.medusa_at(e.revision));
            self.validate_replay_berth(world, account, e, previous)?;
            previous_exchange =
                Self::validate_laser_exchange(world, &ledger, e, previous, previous_exchange)?;
            if let Some(exchange) = salvage::Exchange::from_action(e.action) {
                self.validate_salvage_exchange(world, account, *e, previous, exchange)?;
            }
            if e.xyzzy {
                grants = Self::validate_replay_grant(world, e, owner, grants)?;
            }
            transaction = validate_module_purchase(e, owner, transaction)?;
            self.validate_contract_replay(world, &ledger, e)?;
            self.validate_passenger_replay(world, &ledger, budget, e)?;
            let previous_grade = ledger.navigation_grade();
            let previous_drive = ledger.drive();
            let previous_tanks = ledger.fuel_storage_count();
            ledger
                .apply(*e, if e.xyzzy { grants } else { transaction })
                .map_err(|_| INVALID)?;
            let grade = ledger.navigation_grade();
            let drive = ledger.drive().ok_or(INVALID)?;
            let tanks = ledger.fuel_storage_count();
            self.validate_replayed_fit(
                world,
                account,
                &mut ledger,
                budget,
                e,
                (previous_tanks, tanks),
            )?;
            if grade != previous_grade || Some(drive) != previous_drive || tanks != previous_tanks {
                ledger.navigation_changes.push(NavigationFitChange {
                    dock: e.dock,
                    tick: e.tick,
                    grade,
                    drive: drive.1,
                    fuel_storage_count: tanks,
                });
            }
            previous = Some(*e);
        }
        self.finish_ledger_replay(world, account, &mut ledger, owner)?;
        Ok(ledger)
    }
    fn validate_outlook_replay(&self, world: &World) -> Result<(), SaveError> {
        if !self.outlook.is_empty() {
            let boarding = self
                .events
                .iter()
                .find(|event| event.action == ModuleAction::OrbitalOutlook(PassengerAction::Board))
                .ok_or(INVALID)?;
            let visit = world.combat_identity().ok_or(INVALID)?.visit;
            if !self.outlook.valid(
                boarding.revision,
                boarding.dock,
                visit,
                world.state.tick,
                &world.jump_journal,
            ) {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_replay_berth(
        &self,
        world: &World,
        account: &CommanderAccount,
        e: &Event,
        previous: Option<Event>,
    ) -> Result<(), SaveError> {
        // Flight exchanges reuse the preceding modular event's berth. Their own
        // validators below check that exact predecessor, flight visit and clock.
        let flight_exchange = matches!(
            e.action,
            ModuleAction::FlightLaserExchange { .. } | ModuleAction::FlightSalvageExchange { .. }
        );
        let validate_berth = if !e.xyzzy
            && e.dock.system() == SystemId::AELAVIA
            && (e.action.purchase_kind() == Some(ModuleKind::NavalEnergyUnit) || flight_exchange)
        {
            if !flight_exchange {
                self.validate_naval_berth(world, e)?;
            }
            super::ammunition::validate_physical_berth_event
        } else if matches!(e.action, ModuleAction::Rescue(_)) {
            super::ammunition::validate_physical_berth_event
        } else {
            super::ammunition::validate_berth_event
        };
        validate_berth(
            world,
            account,
            e.dock,
            e.tick,
            e.revision,
            previous.map(|p| (p.dock.sequence(), p.tick, p.revision)),
        )?;
        if matches!(
            e.action,
            ModuleAction::PurchaseLaser { .. } | ModuleAction::InstallLaser { .. }
        ) {
            world
                .jump_journal
                .validate_passenger_berth(e.dock, e.tick)?;
            if let Some((issue_dock, issue_tick, issue_revision)) = self.mount_issue
                && e.revision >= issue_revision
                && (e.tick < issue_tick || e.dock.sequence() < issue_dock.sequence())
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_laser_exchange(
        world: &World,
        ledger: &Ledger,
        e: &Event,
        previous: Option<Event>,
        previous_exchange: Option<(u64, u64, u64)>,
    ) -> Result<Option<(u64, u64, u64)>, SaveError> {
        if let ModuleAction::FlightLaserExchange {
            visit,
            clock,
            emission,
            restoring,
            ..
        } = e.action
        {
            let prior_dock = previous.map(|event| event.dock).ok_or(INVALID)?;
            let system = world.jump_journal.system_at_visit(visit, e.tick)?;
            let (jumps, arrival) = world.jump_journal.visit_origin(visit);
            let launch = visit
                .checked_sub(1)
                .and_then(|v| v.checked_sub(jumps))
                .ok_or(INVALID)?;
            let berth = world.damage.berth_clock(launch).ok_or(INVALID)?;
            if e.dock != prior_dock
                || visit <= e.dock.visit()
                || visit > world.combat_identity().ok_or(INVALID)?.visit
                || clock == 0
                || clock > world.combat.physical_tick()
                || clock > e.tick
                || emission > world.combat.emissions
                || (e.tick - clock)
                    > world
                        .state
                        .tick
                        .checked_sub(world.combat.physical_tick())
                        .ok_or(INVALID)?
                || (!restoring
                    && (system != crate::navigation::SystemId::AVENOR
                        || ledger.fitted(ModuleSlot::MiningTargeting).is_none()
                        || ledger.fitted(ModuleSlot::Targeting).is_none()))
                || arrival.map_or(clock <= berth, |arrival| clock < arrival)
                || world
                    .damage
                    .berth_clock(launch.checked_add(1).ok_or(INVALID)?)
                    .is_some_and(|next| clock > next || (!restoring && clock == next))
                || previous_exchange.is_some_and(|(prior_visit, prior_clock, prior_emission)| {
                    visit < prior_visit || clock < prior_clock || emission < prior_emission
                })
            {
                return Err(INVALID);
            }
            return Ok(Some((visit, clock, emission)));
        }
        Ok(previous_exchange)
    }

    fn validate_replay_grant(
        world: &World,
        e: &Event,
        owner: u64,
        grants: u32,
    ) -> Result<u32, SaveError> {
        let kind = e
            .action
            .purchase_kind()
            .filter(|kind| kind.xyzzy_supported())
            .ok_or(INVALID)?;
        if kind == ModuleKind::MiningLaser && e.action != ModuleAction::GrantStoredMiningLaser {
            return Err(INVALID);
        }
        let authorized = match kind {
            ModuleKind::Shield(grade) => world
                .xyzzy
                .authorizes_shield(grade, e.dock, e.tick, e.revision),
            ModuleKind::FuelStorage => world.xyzzy.authorizes_max_tanks(e.dock, e.tick, e.revision),
            ModuleKind::FuelScoops => world.xyzzy.authorizes_scoops(e.dock, e.tick, e.revision),
            ModuleKind::Ecm => world.xyzzy.authorizes_ecm(e.dock, e.tick, e.revision),
            ModuleKind::Drive(DriveGrade::Alien)
            | ModuleKind::AlienLaser
            | ModuleKind::AlienTargeting => world
                .xyzzy
                .authorizes_alien_outfit(e.dock, e.tick, e.revision),
            _ => world.xyzzy.authorizes(e.dock, e.tick, e.revision),
        };
        if !authorized {
            return Err(INVALID);
        }
        let grants = grants.checked_add(1).ok_or(INVALID)?;
        if grants > 100000
            || e.item
                != owner
                    .checked_add(200010 + u64::from(grants))
                    .ok_or(INVALID)?
        {
            return Err(INVALID);
        }
        Ok(grants)
    }

    fn validate_contract_replay(
        &self,
        world: &World,
        ledger: &Ledger,
        e: &Event,
    ) -> Result<(), SaveError> {
        if let ModuleAction::Rescue(action) = e.action {
            world
                .jump_journal
                .validate_passenger_berth(e.dock, e.tick)?;
            if self.history.current_berth_at(e.tick) != Some(e.dock) {
                return Err(INVALID);
            }
            ledger
                .rescue
                .validate_context(world, *e, action)
                .map_err(|_| INVALID)?;
        }
        if let ModuleAction::Bonded(action) = e.action {
            world
                .jump_journal
                .validate_passenger_berth(e.dock, e.tick)?;
            let active = ledger.bonded.active();
            if !self.history.owns_berth(e.dock)
                || !world.xyzzy.dispatch_fuel_is_ordinary(
                    active.map_or(e.revision, |r| r.issue_revision),
                    e.revision,
                )
                || (action.receiving()
                    && !active.is_some_and(|r| {
                        world.jump_journal.flown_dispatch(
                            r.issuer,
                            e.dock,
                            &r.offer.path,
                            r.issue_revision,
                            e.revision,
                        )
                    }))
            {
                return Err(INVALID);
            }
        }
        if let ModuleAction::Dispatch(action) = e.action {
            let start = ledger
                .dispatch
                .active()
                .map_or(e.revision, |record| record.issue_revision);
            if !world.xyzzy.dispatch_fuel_is_ordinary(start, e.revision) {
                return Err(INVALID);
            }
            world
                .jump_journal
                .validate_passenger_berth(e.dock, e.tick)?;
            if !self.history.owns_berth(e.dock)
                || (action == DispatchAction::Receive
                    && !ledger.dispatch.active().is_some_and(|r| {
                        world.jump_journal.flown_dispatch(
                            r.issuer,
                            e.dock,
                            &r.offer.path,
                            r.issue_revision,
                            e.revision,
                        )
                    }))
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_passenger_replay(
        &self,
        world: &World,
        ledger: &Ledger,
        budget: crate::equipment::Definition,
        e: &Event,
    ) -> Result<(), SaveError> {
        if let Some((action, family)) = e.action.passenger_action() {
            if family == PassengerFamily::Journey {
                world.jump_journal.validate_berth_at(e.dock, e.tick)?;
            } else {
                world
                    .jump_journal
                    .validate_passenger_berth(e.dock, e.tick)?;
            }
            if !self.history.owns_berth(e.dock) {
                return Err(INVALID);
            }
            if family == PassengerFamily::Evacuation {
                if self.history.current_berth_at(e.tick) != Some(e.dock) {
                    return Err(INVALID);
                }
                ledger
                    .evacuation
                    .validate_context(world, *e)
                    .map_err(|_| INVALID)?;
            }
            if family == PassengerFamily::Outlook && action == PassengerAction::Receive {
                let (revision, boarding) = ledger.outlook.boarding().ok_or(INVALID)?;
                if !self
                    .outlook
                    .permits_receiving(revision, boarding, e.dock, &world.jump_journal)
                {
                    return Err(INVALID);
                }
            }
            if matches!(
                action,
                PassengerAction::RequestReplies | PassengerAction::Board
            ) && cabins::receipt_epoch(e.item)
                > world.freight_session.as_ref().ok_or(INVALID)?.epoch()
            {
                return Err(INVALID);
            }
            if matches!(
                action,
                PassengerAction::RequestReplies | PassengerAction::Board
            ) {
                self.validate_passenger_fit_at(world, ledger, budget, e.revision, action, family)?;
            }
        }
        Ok(())
    }

    fn validate_passenger_fit_at(
        &self,
        world: &World,
        ledger: &Ledger,
        budget: crate::equipment::Definition,
        revision: u64,
        action: PassengerAction,
        family: PassengerFamily,
    ) -> Result<(), SaveError> {
        let cargo = self.history.bay_fitted_at(revision).ok_or(INVALID)?;
        let mounts = u16::from(ledger.fuel_storage_count())
            + u16::from(ledger.fitted(ModuleSlot::UtilityFuelScoops).is_some())
            + u16::from(ledger.fitted(ModuleSlot::UtilitySalvageCutter).is_some())
            + u16::from(ledger.fitted(ModuleSlot::UtilityEcm).is_some())
            + cargo
            + world.emp.utility_mounts_at_revision(revision);
        let ordinary = mounts <= budget.utility_mounts_capacity
            && ledger.fitted_units() + cargo <= budget.equipment_units_capacity;
        if !ordinary
            && (action == PassengerAction::Board
                || ledger.awake_cabin_count()
                    >= if family == PassengerFamily::Evacuation {
                        4
                    } else {
                        2
                    })
        {
            return Err(INVALID);
        }
        Ok(())
    }

    fn validate_replayed_fit(
        &self,
        world: &World,
        account: &CommanderAccount,
        ledger: &mut Ledger,
        budget: crate::equipment::Definition,
        e: &Event,
        (previous_tanks, tanks): (u8, u8),
    ) -> Result<(), SaveError> {
        if tanks > previous_tanks {
            if world.xyzzy.authorizes_max_tanks(e.dock, e.tick, e.revision) {
                if !e.xyzzy && !matches!(e.action, ModuleAction::Install { .. }) {
                    return Err(INVALID);
                }
                ledger.mark_test_tanks();
            } else if ledger.ordinary_tank_mounts() > budget.utility_mounts_capacity {
                return Err(INVALID);
            }
        } else if world
            .xyzzy
            .authorizes_alien_outfit(e.dock, e.tick, e.revision)
        {
            ledger.mark_test_tanks();
        }
        let issuing_freight = matches!(
            e.action,
            ModuleAction::Dispatch(DispatchAction::Collect(_))
                | ModuleAction::Bonded(BondedAction::Accept(_))
        );
        let allowance = if issuing_freight || self.passenger_aboard_at(e.revision) {
            0
        } else {
            ledger.test_fit_allowance(world.xyzzy.full_medusa_at(e.revision))
        };
        let has_cutter = ledger.fitted(ModuleSlot::UtilitySalvageCutter).is_some();
        if issuing_freight || has_cutter {
            let cargo = self.known_cargo_mounts_at(account, e.revision);
            let mounts = u16::from(tanks)
                + u16::from(ledger.fitted(ModuleSlot::UtilityFuelScoops).is_some())
                + u16::from(ledger.fitted(ModuleSlot::UtilityEcm).is_some())
                + u16::from(has_cutter)
                + cargo
                + world.emp.utility_mounts_at_revision(e.revision);
            if mounts.saturating_sub(allowance) > budget.utility_mounts_capacity
                || (issuing_freight
                    && ledger.fitted_units() + cargo > budget.equipment_units_capacity)
            {
                return Err(INVALID);
            }
        }
        if ledger.fitted_units().saturating_sub(allowance) > budget.equipment_units_capacity
            || ledger.contract_hold_tonnes() > crate::equipment::EXPANDED_HOLD_TONNES
        {
            return Err(INVALID);
        }
        Ok(())
    }

    fn finish_ledger_replay(
        &self,
        world: &World,
        account: &CommanderAccount,
        ledger: &mut Ledger,
        owner: u64,
    ) -> Result<(), SaveError> {
        ledger
            .issue_mounts_through(account.revision())
            .map_err(|_| INVALID)?;
        for (offset, slot, component) in [
            (
                7,
                ModuleSlot::FrontLaser,
                super::StarterComponent::FrontPulseLaser,
            ),
            (5, ModuleSlot::Energy, super::StarterComponent::BasicEnergy),
            (
                4,
                ModuleSlot::Navigation,
                super::StarterComponent::BasicNavigation,
            ),
            (6, ModuleSlot::Drive, super::StarterComponent::BasicDrive),
            (3, ModuleSlot::Shield, super::StarterComponent::BasicShield),
        ] {
            let born = account
                .starter_items()
                .ok_or(INVALID)?
                .iter()
                .find(|i| i.id() == owner + offset)
                .copied()
                .ok_or(INVALID)?;
            if born.owner() != owner || !born.is_standard_birth() || born.component() != component {
                return Err(INVALID);
            }
            let fitted = ledger.item_is_fitted(owner + offset, slot);
            if born.fitted_hull() != fitted.then_some(world.combat_identity().ok_or(INVALID)?.hull)
            {
                return Err(INVALID);
            }
        }
        if ledger.fuel_storage_count() != account.fuel_storage_count() {
            return Err(INVALID);
        }
        let carrier_destroyed = world.dispatch_carrier_destroyed();
        if world.xyzzy.alien_outfit_in_progress(account.revision()) {
            ledger.mark_test_tanks();
        }
        let allowance = if world.test_tank_custody_clear()
            && self.contract_occupancy(carrier_destroyed).1 == 0
        {
            ledger.test_fit_allowance(world.xyzzy.full_medusa_at(account.revision()))
        } else {
            0
        };
        ledger
            .validate_budgets(account, world.emp.utility_mounts(), allowance)
            .map_err(|_| INVALID)?;
        if ledger.bonded.active().is_some_and(|r| {
            !world
                .xyzzy
                .dispatch_fuel_is_ordinary(r.issue_revision, account.revision())
        }) {
            return Err(INVALID);
        }
        if ledger.dispatch.active().is_some_and(|r| {
            !world
                .xyzzy
                .dispatch_fuel_is_ordinary(r.issue_revision, account.revision())
        }) {
            return Err(INVALID);
        }
        if ledger.revision != account.modular_revision() {
            return Err(INVALID);
        }
        ledger.dispatch.settle_carrier_loss(world)?;
        ledger.bonded.settle_carrier_loss(world)?;
        if self
            .contract_hold_tonnes(carrier_destroyed)
            .map_err(|_| INVALID)?
            != ledger.contract_hold_tonnes()
        {
            return Err(INVALID);
        }
        if ledger.contract_hold_tonnes() != 0 {
            let projection = account
                .service_projection(&world.freight_session.as_ref().ok_or(INVALID)?.state)
                .map_err(|_| INVALID)?;
            add_contract_hold_mass(projection, ledger.contract_hold_tonnes())
                .map_err(|_| INVALID)?;
        }
        ledger.rescue.validate_captures(world)?;
        Ok(())
    }

    fn ledger_at(&self, owner: u64, tick: u64, visit: u64) -> Option<Ledger> {
        let mut ledger = self.born_ledger(owner).ok()?;
        let mut transaction = 0;
        let mut grants = 0;
        for event in self.events.iter().filter(|e| e.tick <= tick) {
            if event.dock.visit() >= visit {
                return None;
            }
            if event.action.purchase_kind().is_some() {
                if event.xyzzy {
                    grants += 1;
                } else {
                    transaction += 1;
                }
            }
            ledger
                .apply(*event, if event.xyzzy { grants } else { transaction })
                .ok()?;
        }
        if let Some((dock, issue_tick, revision)) = self.mount_issue
            && dock.visit() < visit
            && issue_tick < tick
        {
            ledger.issue_mounts_through(revision).ok()?;
        }
        Some(ledger)
    }
    fn item_at(&self, owner: u64, item: u64, tick: u64, visit: u64) -> Option<OwnedModule> {
        self.ledger_at(owner, tick, visit)?
            .items
            .into_iter()
            .find(|i| i.id == item)
    }
    pub(super) fn outer_scanner(&self, owner: u64, tick: u64, visit: u64) -> Option<OwnedModule> {
        self.ledger_at(owner, tick, visit)?
            .fitted(ModuleSlot::Targeting)
    }
    pub(super) fn identification_item_at(
        &self,
        owner: u64,
        tick: u64,
        visit: u64,
    ) -> Option<OwnedModule> {
        let item = self
            .ledger_at(owner, tick, visit)?
            .fitted(ModuleSlot::Targeting)?;
        matches!(item.kind, ModuleKind::AlienTargeting)
            .then_some(item)
            .or_else(|| matches!(item.kind, ModuleKind::Targeting(tier) if tier >= TargetingTier::Identification).then_some(item))
    }
    pub(super) fn scoop_item_at(&self, owner: u64, tick: u64, visit: u64) -> Option<OwnedModule> {
        self.ledger_at(owner, tick, visit)?
            .fitted(ModuleSlot::UtilityFuelScoops)
    }
    pub(in crate::flight) fn scoop_was_fitted_for_collection(
        &self,
        receipt: &crate::mining::Collection,
    ) -> bool {
        self.ledger_at_revision(receipt.owner.owner, receipt.revision.saturating_sub(1))
            .ok()
            .and_then(|ledger| ledger.fitted(ModuleSlot::UtilityFuelScoops))
            .is_some_and(|item| item.id == receipt.item)
            && self
                .scoop_item_at(receipt.owner.owner, receipt.world_tick, receipt.owner.visit)
                .is_some_and(|item| item.id == receipt.item)
    }
    pub(super) fn ecm_item_at(&self, owner: u64, tick: u64, visit: u64) -> Option<OwnedModule> {
        self.ledger_at(owner, tick, visit)?
            .fitted(ModuleSlot::UtilityEcm)
    }
    pub(super) fn salvage_cut_fit_at(
        &self,
        owner: u64,
        tick: u64,
        visit: u64,
        target: crate::traffic::NpcId,
    ) -> Option<OwnedModule> {
        let ledger = self.ledger_at(owner, tick, visit)?;
        if ledger
            .salvage_return
            .is_some_and(|exchange| exchange.source != target)
        {
            return None;
        }
        ledger.fitted(ModuleSlot::UtilityFuelScoops)?;
        ledger.fitted(ModuleSlot::UtilitySalvageCutter)
    }
    pub(super) fn drive_at_visit(&self, owner: u64, tick: u64, visit: u64) -> Option<DriveGrade> {
        self.ledger_at(owner, tick, visit)?
            .drive()
            .map(|(_, grade)| grade)
    }
    pub(super) fn validate_utility_test_record(
        &self,
        world: &World,
        dock: DockContext,
        revisions: (u64, u64),
        account: &CommanderAccount,
        commerce: &super::persistence::Commerce<'_>,
        kind: ModuleKind,
    ) -> Result<(), SaveError> {
        let (start, end) = revisions;
        let fit_at = |revision| -> Result<Ledger, SaveError> {
            let mut ledger = self.born_ledger(dock.owner().seed())?;
            let mut counters = [0; 2];
            for event in self
                .events
                .iter()
                .take_while(|event| event.revision <= revision)
            {
                ledger.replay_with_test_tanks(world, *event, &mut counters)?;
            }
            Ok(ledger)
        };
        let slot = kind.slot();
        let before = fit_at(start)?.fitted(slot);
        let after_ledger = fit_at(end)?;
        let after = after_ledger.fitted(slot).ok_or(INVALID)?;
        if start == end {
            return if before == Some(after) {
                Ok(())
            } else {
                Err(INVALID)
            };
        }
        if before.is_some() || start.checked_add(1) != Some(end) {
            return Err(INVALID);
        }
        let event = self
            .events
            .iter()
            .find(|event| event.revision == end)
            .ok_or(INVALID)?;
        let budget = crate::equipment::definition()
            .map_err(|_| INVALID)?
            .for_player(world.xyzzy.medusa_at(start));
        let maximum_medusa = world.xyzzy.full_medusa_at(start);
        let allowance = if maximum_medusa
            && !self.passenger_aboard_at(start)
            && after_ledger.dispatch.active().is_none()
            && after_ledger.bonded.active().is_none()
            && !commerce.lesson.known_active_at(event.tick, start)
            && world
                .mission_cargo_mass_events()
                .filter(|(revision, _)| *revision <= start)
                .map(|(_, tonnes)| i64::from(tonnes))
                .sum::<i64>()
                == 0
            && world
                .freight_session
                .as_ref()
                .ok_or(INVALID)?
                .state
                .custody_clear_at(start, dock.sequence())
        {
            after_ledger.test_fit_allowance(true)
        } else {
            0
        };
        let cargo = self.known_cargo_mounts_at(account, end);
        let mounts = u16::from(after_ledger.fuel_storage_count())
            + u16::from(after_ledger.fitted(ModuleSlot::UtilityFuelScoops).is_some())
            + u16::from(
                after_ledger
                    .fitted(ModuleSlot::UtilitySalvageCutter)
                    .is_some(),
            )
            + u16::from(after_ledger.fitted(ModuleSlot::UtilityEcm).is_some())
            + cargo
            + commerce.emp.utility_mounts_at_revision(end);
        if event.item != after.id
            || mounts.saturating_sub(allowance) > budget.utility_mounts_capacity
            || (after_ledger.fitted_units() + cargo).saturating_sub(allowance)
                > budget.equipment_units_capacity
        {
            return Err(INVALID);
        }
        match event.action {
            ModuleAction::Purchase { kind: purchased } if event.xyzzy && purchased == kind => {
                Ok(())
            }
            ModuleAction::Install {
                item,
                replacing: None,
            } if !event.xyzzy && item == after.id => Ok(()),
            _ => Err(INVALID),
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        let flags = (u32::from(!self.cargo_fit_history.is_empty()) << 31)
            | (u32::from(self.history.active()) << 30)
            | (u32::from(!self.salvage.is_empty()) << 29)
            | (u32::from(!self.outlook.is_empty()) << 28);
        use crate::save::Mission;
        w.u32(self.events.len() as u32 | flags);
        for e in &self.events {
            let start = w.bytes.len();
            match e.action {
                ModuleAction::Rescue(action) => w.u8(64 + action as u8),
                ModuleAction::PurchaseLaser { kind, facing } => {
                    w.u8(21);
                    w.u8(kind.tag());
                    w.u8(laser_slots::tag(facing));
                }
                ModuleAction::InstallLaser {
                    replacing, facing, ..
                } => {
                    w.u8(22);
                    w.u8(laser_slots::tag(facing));
                    w.option(replacing.as_ref(), |w, i| w.u64(*i));
                }
                ModuleAction::PurchaseMiningLaser => w.u8(0),
                ModuleAction::GrantStoredMiningLaser => w.u8(19),
                ModuleAction::FlightLaserExchange {
                    replacing,
                    visit,
                    clock,
                    emission,
                    restoring,
                    ..
                } => {
                    w.u8(18);
                    for value in [replacing, visit, clock, emission] {
                        w.u64(value);
                    }
                    w.bool(restoring);
                }
                ModuleAction::Purchase { kind } => {
                    if let Some(berth) = self
                        .naval_berth
                        .filter(|_| kind == ModuleKind::NavalEnergyUnit)
                    {
                        w.u8(NAVAL_BERTH_TAG);
                        w.u64(berth.encoded_tick());
                    } else {
                        w.u8(3);
                        w.u8(kind.tag());
                    }
                }
                ModuleAction::PurchaseFuelScoops => w.u8(16),
                ModuleAction::GrantStoredSalvageCutter => w.u8(17),
                ModuleAction::FlightSalvageExchange {
                    source,
                    displaced_emp,
                    visit,
                    clock,
                    restoring,
                    ..
                } => {
                    w.u8(20);
                    source.encode(w);
                    w.option(displaced_emp.as_ref(), |w, item| w.u64(*item));
                    w.u64(visit);
                    w.u64(clock);
                    w.bool(restoring);
                }
                ModuleAction::Dispatch(DispatchAction::Collect(row)) => {
                    w.u8(DISPATCH_COLLECT_TAG);
                    w.u8(row);
                }
                ModuleAction::Bonded(BondedAction::Accept(tier)) => {
                    w.u8(24);
                    w.u8(tier);
                }
                ModuleAction::Bonded(BondedAction::ReceiveOne) => w.u8(25),
                ModuleAction::Bonded(BondedAction::ReceiveAll) => w.u8(26),
                ModuleAction::Bonded(BondedAction::Abandon) => w.u8(27),
                ModuleAction::Bonded(BondedAction::OpenBoard) => w.u8(BONDED_OPEN_BOARD_TAG),
                ModuleAction::Dispatch(DispatchAction::Receive) => w.u8(29),
                ModuleAction::Dispatch(DispatchAction::Abandon) => w.u8(23),
                ModuleAction::Dispatch(DispatchAction::OpenBoard) => w.u8(DISPATCH_OPEN_BOARD_TAG),
                ModuleAction::Store { .. } => w.u8(1),
                ModuleAction::Install { replacing, .. } => {
                    w.u8(2);
                    w.option(replacing.as_ref(), |w, i| w.u64(*i));
                }
                ModuleAction::Passenger(action) => w.u8(match action {
                    PassengerAction::RequestReplies => 4,
                    PassengerAction::Board => 5,
                    PassengerAction::Receive => 6,
                    PassengerAction::Cancel => 7,
                }),
                ModuleAction::OrbitalEvacuation(action) => w.u8(match action {
                    PassengerAction::RequestReplies => 36,
                    PassengerAction::Board => 37,
                    PassengerAction::Receive => 38,
                    PassengerAction::Cancel => 39,
                }),
                ModuleAction::OrbitalOutlook(action) => w.u8(match action {
                    PassengerAction::RequestReplies => OUTLOOK_REQUEST_TAG,
                    PassengerAction::Board => 33,
                    PassengerAction::Receive => 34,
                    PassengerAction::Cancel => 35,
                }),
            }
            w.u64(e.item);
            e.dock.encode_save(w);
            w.u64(e.tick);
            w.u64(e.revision);
            w.bool(e.xyzzy);
            let mission = match e.action {
                ModuleAction::Dispatch(_) => Mission::Dispatch,
                ModuleAction::Bonded(_) => Mission::Bonded,
                ModuleAction::Passenger(_) => Mission::Passenger,
                ModuleAction::OrbitalOutlook(_) => Mission::Outlook,
                ModuleAction::OrbitalEvacuation(_) => Mission::Evacuation,
                ModuleAction::Rescue(_) => Mission::Rescue,
                _ => continue,
            };
            w.record_mission(mission, start);
        }
        if !self.cargo_fit_history.is_empty() {
            self.encode_cargo_history(w);
        }
        self.history.encode(w);
        if !self.salvage.is_empty() {
            self.salvage.encode(w);
        }
        if !self.outlook.is_empty() {
            w.mission(Mission::Outlook, |w| self.outlook.encode(w));
        }
        if self
            .events
            .iter()
            .any(|e| e.action == ModuleAction::Rescue(RescueAction::Accept))
        {
            w.mission(Mission::Rescue, |w| self.rescue_flight.write(w));
        }
    }
    pub(super) fn decode(
        r: &mut Reader<'_>,
        version: u16,
        navigation: crate::navigation::NavigationState,
    ) -> Result<Self, SaveError> {
        if version != crate::save::SAVE_VERSION {
            return Err(SaveError::UnsupportedVersion);
        }
        let raw_count = r.u32()?;
        let count = (raw_count & 0x0fff_ffff) as usize;
        // Six contract ledgers interleave with the equipment history. Reject
        // impossible counts before reading events. Per-owner limits are
        // checked again using the actual widths when restoring the World.
        const MIN_EVENT_BYTES: usize = DockContext::SAVE_BYTES + 3 * size_of::<u64>() + 2;
        const MAX_EVENTS: usize =
            (crate::save::MAX_SAVE_BYTES + 6 * crate::save::MAX_MISSION_BYTES) / MIN_EVENT_BYTES;
        if count > MAX_EVENTS {
            return Err(SaveError::TooLarge);
        }
        let mut events = Vec::new();
        let mut naval_berth = None;
        for _ in 0..count {
            let tag = r.u8()?;
            let naval_receipt = match tag {
                // Both original branches used 32. An Outlook event's second word is
                // the dock owner, whereas a naval receipt requires a paid item ID.
                NAVAL_BERTH_TAG | 21 => NavalBerth::decode_purchase(r, navigation),
                _ => None,
            };
            if let Some((berth, event)) = naval_receipt {
                if naval_berth.replace(berth).is_some() {
                    return Err(INVALID);
                }
                events.push(event);
                continue;
            }
            events.push(decode_standard_event(r, tag, version, navigation)?);
        }
        let cargo_fit_history = if raw_count & (1 << 31) != 0 {
            Self::decode_cargo_history(r)?
        } else {
            Vec::new()
        };
        let history = if raw_count & (1 << 30) != 0 {
            history::History::decode(r)?
        } else {
            history::History::default()
        };
        let salvage = if raw_count & (1 << 29) != 0 {
            salvage::State::decode(r)?
        } else {
            salvage::State::default()
        };
        let outlook = if raw_count & (1 << 28) != 0 {
            outlook::State::decode(r)?
        } else {
            outlook::State::default()
        };
        let rescue_flight = if events
            .iter()
            .any(|e| e.action == ModuleAction::Rescue(RescueAction::Accept))
        {
            rescue::RescueFlight::read(r)?
        } else {
            Default::default()
        };
        if events
            .iter()
            .any(|event| history::requires_history(event.action))
            != history.active()
        {
            return Err(SaveError::InvalidEncoding);
        }
        Ok(Self {
            mount_issue: None,
            events,
            cargo_fit_history,
            naval_berth,
            history,
            salvage,
            outlook,
            rescue_flight,
        })
    }
}

fn decode_standard_event(
    r: &mut Reader<'_>,
    tag: u8,
    version: u16,
    navigation: crate::navigation::NavigationState,
) -> Result<Event, SaveError> {
    let kind = if matches!(tag, 3 | 21) && version >= 16 {
        let kind = ModuleKind::from_tag(r.u8()?)?;
        if version < 17 && kind.navigation_reach_ly().is_some() {
            return Err(SaveError::InvalidEncoding);
        }
        Some(kind)
    } else {
        None
    };
    let facing = if matches!(tag, 21 | 22) {
        Some(laser_slots::facing(r.u8()?)?)
    } else {
        None
    };
    let replacing = if matches!(tag, 2 | 22) {
        r.option(|r| r.u64())?
    } else {
        None
    };
    let exchange = if tag == 18 {
        Some((r.u64()?, r.u64()?, r.u64()?, r.u64()?, r.bool()?))
    } else {
        None
    };
    let salvage_exchange = if tag == 20 {
        Some((
            crate::traffic::NpcId::decode(r)?,
            r.option(|r| r.u64())?,
            r.u64()?,
            r.u64()?,
            r.bool()?,
        ))
    } else {
        None
    };
    let board_row = if matches!(tag, DISPATCH_COLLECT_TAG | 24) {
        Some(r.u8()?)
    } else {
        None
    };
    let item = r.u64()?;
    let dock = DockContext::decode_save(r)?;
    let tick = r.u64()?;
    let revision = r.u64()?;
    let xyzzy = r.bool()?;
    let action = match tag {
        21 => ModuleAction::PurchaseLaser {
            kind: kind.ok_or(INVALID)?,
            facing: facing.ok_or(INVALID)?,
        },
        22 => ModuleAction::InstallLaser {
            item,
            replacing,
            facing: facing.ok_or(INVALID)?,
        },
        0 => ModuleAction::PurchaseMiningLaser,
        19 => ModuleAction::GrantStoredMiningLaser,
        18 => {
            let (replacing, visit, clock, emission, restoring) =
                exchange.ok_or(SaveError::InvalidEncoding)?;
            ModuleAction::FlightLaserExchange {
                item,
                replacing,
                visit,
                clock,
                emission,
                restoring,
            }
        }
        16 if version >= 16 => ModuleAction::PurchaseFuelScoops,
        17 => ModuleAction::GrantStoredSalvageCutter,
        20 => {
            let (source, displaced_emp, visit, clock, restoring) =
                salvage_exchange.ok_or(SaveError::InvalidEncoding)?;
            ModuleAction::FlightSalvageExchange {
                source,
                cutter: item,
                displaced_emp,
                visit,
                clock,
                restoring,
            }
        }
        1 => ModuleAction::Store { item },
        2 => ModuleAction::Install { item, replacing },
        3 if version >= 16 => ModuleAction::Purchase {
            kind: kind.ok_or(SaveError::InvalidEncoding)?,
        },
        4 => ModuleAction::Passenger(PassengerAction::RequestReplies),
        5 => ModuleAction::Passenger(PassengerAction::Board),
        6 => ModuleAction::Passenger(PassengerAction::Receive),
        7 => ModuleAction::Passenger(PassengerAction::Cancel),
        DISPATCH_COLLECT_TAG => ModuleAction::Dispatch(DispatchAction::Collect(
            board_row.ok_or(SaveError::InvalidEncoding)?,
        )),
        24 => ModuleAction::Bonded(BondedAction::Accept(
            board_row.ok_or(SaveError::InvalidEncoding)?,
        )),
        25 => ModuleAction::Bonded(BondedAction::ReceiveOne),
        26 => ModuleAction::Bonded(BondedAction::ReceiveAll),
        27 => ModuleAction::Bonded(BondedAction::Abandon),
        BONDED_OPEN_BOARD_TAG => ModuleAction::Bonded(BondedAction::OpenBoard),
        29 => ModuleAction::Dispatch(DispatchAction::Receive),
        23 => ModuleAction::Dispatch(DispatchAction::Abandon),
        DISPATCH_OPEN_BOARD_TAG => ModuleAction::Dispatch(DispatchAction::OpenBoard),
        36 => ModuleAction::OrbitalEvacuation(PassengerAction::RequestReplies),
        37 => ModuleAction::OrbitalEvacuation(PassengerAction::Board),
        38 => ModuleAction::OrbitalEvacuation(PassengerAction::Receive),
        39 => ModuleAction::OrbitalEvacuation(PassengerAction::Cancel),
        64..=69 => ModuleAction::Rescue(RescueAction::ALL[usize::from(tag - 64)]),
        NAVAL_BERTH_TAG | OUTLOOK_REQUEST_TAG
            if !xyzzy
                && dock.owner() == navigation.owner()
                && dock.system() == SystemId::AVENOR
                && cabins::receipt_fuel(item).is_some() =>
        {
            ModuleAction::OrbitalOutlook(PassengerAction::RequestReplies)
        }
        33 => ModuleAction::OrbitalOutlook(PassengerAction::Board),
        34 => ModuleAction::OrbitalOutlook(PassengerAction::Receive),
        35 => ModuleAction::OrbitalOutlook(PassengerAction::Cancel),
        _ => return Err(SaveError::InvalidEncoding),
    };
    Ok(Event {
        xyzzy,
        action,
        item,
        dock,
        tick,
        revision,
    })
}

impl World {
    pub(super) fn test_tank_overfit(&self) -> bool {
        let Some(account) = self.commander_account.as_ref() else {
            return false;
        };
        self.modular.ledger(self, account).is_ok_and(|ledger| {
            ledger.test_fit_allowance(self.xyzzy.full_medusa_at(account.revision())) > 0
                && ledger
                    .validate_budgets(account, self.emp.utility_mounts(), 0)
                    .is_err()
        })
    }
    pub(super) fn maximum_medusa_fit_allowance(
        &self,
        account: &CommanderAccount,
    ) -> Result<u16, SaveError> {
        if !self.xyzzy.full_medusa_at(account.revision()) || !self.test_tank_custody_clear() {
            return Ok(0);
        }
        Ok(self.modular.ledger(self, account)?.test_fit_allowance(true))
    }

    /// The actual fitted fictional inventory grade, or no installed module.
    pub fn targeting_tier(&self) -> Option<TargetingTier> {
        self.fitted_targeting()?.targeting_tier()
    }

    /// Fitted targeting hardware, independent of station equipment offers.
    pub fn fitted_targeting(&self) -> Option<ModuleKind> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        Some(ledger.fitted(ModuleSlot::Targeting)?.kind)
    }

    pub(super) fn has_fitted_alien_targeting(&self) -> bool {
        self.fitted_targeting() == Some(ModuleKind::AlienTargeting)
    }

    pub fn modular_fit_snapshot(&self) -> Option<ModularFitSnapshot> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        let definition = account.equipment_definition().ok()?;
        Some(ModularFitSnapshot {
            equipment_units_used: ledger.fitted_units() + account.equipment_state().units_used(),
            equipment_units_capacity: definition.equipment_units_capacity,
            utility_mounts_used: scoops::mounts_used(
                &ledger.items,
                account,
                self.emp.utility_mounts(),
            )
            .ok()?,
            utility_mounts_capacity: definition.utility_mounts_capacity,
            items: ledger.items,
            fit_revision: ledger.revision,
        })
    }

    pub fn modular_equipment_snapshot(&self) -> Option<ModularEquipmentSnapshot> {
        let fit = self.modular_fit_snapshot()?;
        let offers = self.module_offers();
        let mining_offer = offers
            .iter()
            .find(|offer| offer.kind == ModuleKind::MiningLaser)
            .copied();
        Some(ModularEquipmentSnapshot {
            equipment_units_used: fit.equipment_units_used,
            equipment_units_capacity: fit.equipment_units_capacity,
            utility_mounts_used: fit.utility_mounts_used,
            utility_mounts_capacity: fit.utility_mounts_capacity,
            items: fit.items,
            fit_revision: fit.fit_revision,
            mining_offer,
            offers,
        })
    }
    pub fn module_offers(&self) -> Vec<ModuleOffer> {
        let Some(dock) = self.current_dock_context() else {
            return Vec::new();
        };
        [
            ModuleKind::PulseLaser,
            ModuleKind::MiningLaser,
            ModuleKind::BeamLaser,
            ModuleKind::MilitaryLaser,
            ModuleKind::ExtraEnergyUnit,
            ModuleKind::NavalEnergyUnit,
            ModuleKind::EliteEnergyUnit,
            ModuleKind::IntermediateNavigation,
            ModuleKind::AdvancedNavigation,
            ModuleKind::FuelStorage,
            ModuleKind::SalvageCutter,
            ModuleKind::Ecm,
            ModuleKind::Drive(DriveGrade::Intermediate),
            ModuleKind::Drive(DriveGrade::Advanced),
            ModuleKind::Shield(ShieldGrade::BasicII),
            ModuleKind::Shield(ShieldGrade::Intermediate),
            ModuleKind::Shield(ShieldGrade::IntermediateII),
            ModuleKind::Shield(ShieldGrade::Advanced),
            ModuleKind::Targeting(TargetingTier::Basic),
            ModuleKind::Targeting(TargetingTier::Advanced),
            ModuleKind::Targeting(TargetingTier::Docking),
            ModuleKind::Targeting(TargetingTier::Identification),
            ModuleKind::Targeting(TargetingTier::Pirate),
            ModuleKind::Targeting(TargetingTier::Military),
            ModuleKind::MiningTargeting,
            ModuleKind::SalvageTargeting,
            ModuleKind::Cabin(CabinGrade::PackedStasis),
            ModuleKind::Cabin(CabinGrade::Economy),
            ModuleKind::Cabin(CabinGrade::Standard),
            ModuleKind::Cabin(CabinGrade::Luxury),
            ModuleKind::Cabin(CabinGrade::SingleStateroom),
            ModuleKind::Cabin(CabinGrade::DoubleStateroom),
        ]
        .into_iter()
        .filter_map(|kind| {
            let technology = module_shop_technology(dock.system(), kind)?;
            let (price_tenths, required_technology) = kind.shop()?;
            Some(ModuleOffer {
                kind,
                price_tenths,
                required_technology,
                technology,
                available: self
                    .review_module(ModuleAction::Purchase { kind }, self.state.tick)
                    .is_ok(),
                slot: kind.slot(),
                equipment_units: kind.equipment_units(),
                prerequisite: kind.prerequisite(),
            })
        })
        .collect()
    }
    pub(super) fn owned_laser_at(
        &self,
        item: u64,
        tick: u64,
        owner: super::CombatIdentity,
    ) -> Option<(FlightView, super::OrdinaryWeapon)> {
        let current = self.combat_identity()?;
        if current.owner != owner.owner || current.hull != owner.hull || owner.visit > current.visit
        {
            return None;
        }
        let item = self.modular.item_at(owner.owner, item, tick, owner.visit)?;
        let facing = item.slot?.laser_facing()?;
        if facing != FlightView::Front {
            let (dock, issue_tick, _) = self.modular.mount_issue?;
            if tick <= issue_tick || owner.visit <= dock.visit() {
                return None;
            }
        }
        Some((facing, item.kind.laser_profile()?))
    }
    pub(super) fn energy_recharge_hundredths(&self) -> u16 {
        let multiplier = self
            .commander_account
            .as_ref()
            .and_then(|a| self.modular.ledger(self, a).ok())
            .and_then(|l| l.fitted(ModuleSlot::Energy))
            .and_then(|i| i.kind.energy_recharge_multiplier())
            .unwrap_or(1);
        super::weapons::ENERGY_RECHARGE_HUNDREDTHS * multiplier
    }
    pub(super) fn modular_front(&self) -> Option<OwnedModule> {
        self.fitted_laser_item(FlightView::Front)
    }
    pub(super) fn fitted_laser_item(&self, facing: FlightView) -> Option<OwnedModule> {
        self.modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?
            .fitted(ModuleSlot::laser(facing))
    }
    pub fn fitted_mining_tool(&self) -> Option<FittedMiningTool> {
        let account = self.commander_account.as_ref()?;
        let item = self.modular_front().filter(|i| {
            i.kind == ModuleKind::MiningLaser
                && matches!(
                    i.provenance,
                    ModuleProvenance::Paid { .. } | ModuleProvenance::XYZzy { .. }
                )
        })?;
        let owner = self.combat_identity()?;
        Some(FittedMiningTool {
            owner: owner.owner,
            hull: owner.hull,
            account_revision: account.revision(),
            epoch: self.freight_session.as_ref()?.epoch(),
            item: item.id,
            damage: 50,
            range: 6000,
            energy_cost_hundredths: 100,
            heat_cost_fifths: 50,
            cooldown_ticks: 18,
        })
    }
    /// The actual mining scene/cargo owner calls this only after sealed ray/source admission.
    /// A resource candidate confers no extraction, target, cash or fitting authority.
    pub(super) fn prepare_mining_resources(
        &self,
        item: u64,
        tick: u64,
    ) -> Result<super::weapons::PulseResources, super::FireError> {
        use super::FireError;
        if tick != self.state.tick {
            return Err(FireError::StaleCommand);
        }
        if self.is_paused() {
            return Err(FireError::Paused);
        }
        if self.state.mode != FlightMode::Flight {
            return Err(FireError::NotInFlight);
        }
        if self
            .fitted_mining_tool()
            .is_none_or(|tool| tool.item != item)
        {
            return Err(FireError::NoCompatibleMiningTool);
        }
        self.pulse.prepare_mining_discharge()
    }
    fn owned_fitted_mining_item(&self) -> Option<u64> {
        self.fitted_mining_tool().map(|tool| tool.item)
    }
    pub fn mining_resources_ready(&self, tick: u64) -> Result<(), super::FireError> {
        let item = self
            .owned_fitted_mining_item()
            .ok_or(super::FireError::NoCompatibleMiningTool)?;
        self.prepare_mining_resources(item, tick).map(|_| ())
    }
    pub fn review_module(
        &self,
        action: ModuleAction,
        tick: u64,
    ) -> Result<ModuleReview, ModuleError> {
        if matches!(
            action,
            ModuleAction::GrantStoredSalvageCutter
                | ModuleAction::GrantStoredMiningLaser
                | ModuleAction::FlightLaserExchange { .. }
                | ModuleAction::FlightSalvageExchange { .. }
        ) {
            return Err(ModuleError::NotForSale);
        }
        if self.modular.salvage_exchange_pending() {
            return Err(ModuleError::Capacity);
        }
        if tick != self.state.tick {
            return Err(ModuleError::StaleReview);
        }
        if self.is_paused() {
            return Err(ModuleError::Paused);
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(ModuleError::NoCommander)?;
        self.station_command_admission(tick)
            .map_err(|_| ModuleError::BerthRequired)?;
        let dock = self
            .current_dock_context()
            .ok_or(ModuleError::BerthRequired)?;
        if self.state.mode != FlightMode::Docked
            || self.combat_snapshot().is_none_or(|s| s.player.destroyed)
        {
            return Err(ModuleError::BerthRequired);
        }
        if super::services::service_site(dock.system()).is_none()
            && !aelavia_naval_purchase(dock.system(), action)
            && !matches!(action, ModuleAction::Rescue(rescue) if rescue::station_allows_action(rescue, dock))
        {
            return Err(ModuleError::BerthRequired);
        }
        self.validate_module_shop_resources(action, dock, account)?;
        let mut ledger = self
            .modular
            .ledger(self, account)
            .map_err(ModuleError::Save)?;
        let was_outside_ordinary_budget = ledger
            .validate_budgets(account, self.emp.utility_mounts(), 0)
            .is_err();
        if history::requires_history(action) && !self.modular.history.active() {
            let mut history = history::History::default();
            history.activate(self, account, dock, action)?;
        }
        if (matches!(action.passenger_action(), Some((PassengerAction::Board, _)))
            || matches!(
                action,
                ModuleAction::Rescue(RescueAction::Accept)
                    | ModuleAction::Dispatch(DispatchAction::Collect(_))
                    | ModuleAction::Bonded(BondedAction::Accept(_))
            ))
            && !self.original_service_has_capacity()
        {
            return Err(ModuleError::Capacity);
        }
        let item = self.module_review_receipt_data(action, dock, account, &ledger)?;
        if action == ModuleAction::OrbitalOutlook(PassengerAction::Receive) {
            let (revision, boarding) = ledger
                .outlook
                .boarding()
                .ok_or(ModuleError::PassageConsent)?;
            if !self
                .modular
                .outlook
                .permits_receiving(revision, boarding, dock, &self.jump_journal)
            {
                return Err(ModuleError::PassageConsent);
            }
        }
        let event = Event {
            xyzzy: false,
            action,
            item,
            dock,
            tick,
            revision: account.revision(),
        };
        if matches!(action, ModuleAction::OrbitalEvacuation(_)) {
            ledger.evacuation.validate_context(self, event)?;
        }
        if let ModuleAction::Rescue(rescue) = action {
            ledger.rescue.validate_context(self, event, rescue)?;
        }
        let previous_tanks = ledger.fuel_storage_count();
        ledger.apply(event, 0)?;
        if ledger.fuel_storage_count() > previous_tanks
            && ledger.ordinary_tank_mounts()
                > account
                    .equipment_definition()
                    .map_err(|_| ModuleError::Capacity)?
                    .utility_mounts_capacity
        {
            return Err(ModuleError::Capacity);
        }
        if action == ModuleAction::OrbitalEvacuation(PassengerAction::RequestReplies)
            && !ledger.evacuation.has_withdrawal_room()
        {
            return Err(ModuleError::Capacity);
        }
        let maximum_medusa = self.xyzzy.full_medusa_at(account.revision());
        let fitting = matches!(
            action,
            ModuleAction::PurchaseLaser { .. }
                | ModuleAction::InstallLaser { .. }
                | ModuleAction::Purchase { .. }
                | ModuleAction::Install { .. }
                | ModuleAction::PurchaseMiningLaser
                | ModuleAction::PurchaseFuelScoops
        );
        let allowance = if (maximum_medusa && fitting && self.test_tank_custody_clear())
            || (was_outside_ordinary_budget
                && (matches!(action, ModuleAction::Store { .. })
                    || (action == ModuleAction::Passenger(PassengerAction::RequestReplies)
                        && ledger.awake_cabin_count() < 2)))
        {
            ledger.test_fit_allowance(maximum_medusa)
        } else {
            0
        };
        self.validate_reviewed_module_space(account, &ledger, allowance)?;
        Ok(ModuleReview {
            action,
            dock,
            tick,
            epoch: self
                .freight_session
                .as_ref()
                .ok_or(ModuleError::NoCommander)?
                .epoch(),
            revision: account.revision(),
        })
    }
    fn validate_module_shop_resources(
        &self,
        action: ModuleAction,
        dock: DockContext,
        account: &CommanderAccount,
    ) -> Result<(), ModuleError> {
        let resource_slot = |slot| matches!(slot, ModuleSlot::Energy | ModuleSlot::Shield);
        let changes_resources = action
            .purchase_kind()
            .is_some_and(|kind| resource_slot(kind.slot()))
            || match action {
                ModuleAction::Store { item }
                | ModuleAction::Install { item, .. }
                | ModuleAction::InstallLaser { item, .. } => self
                    .modular
                    .ledger(self, account)
                    .map_err(ModuleError::Save)?
                    .items
                    .iter()
                    .any(|i| i.id == item && resource_slot(i.kind.slot())),
                _ => false,
            };
        if changes_resources && !self.damage.enabled() {
            return Err(ModuleError::Save(SaveError::InvalidState(
                "energy or shield fitting requires resource birth provenance",
            )));
        }
        if action.purchase_kind() == Some(ModuleKind::Ecm) && !self.damage.enabled() {
            return Err(ModuleError::Save(SaveError::InvalidState(
                "ECM fitting requires resource birth provenance",
            )));
        }
        if let Some(kind) = action.purchase_kind() {
            if matches!(
                kind,
                ModuleKind::BeamLaser | ModuleKind::MilitaryLaser | ModuleKind::NavalLaser
            ) && !self.damage.enabled()
            {
                return Err(ModuleError::Save(SaveError::InvalidState(
                    "fast lasers require fresh resource history",
                )));
            }
            let technology =
                module_shop_technology(dock.system(), kind).ok_or(ModuleError::BerthRequired)?;
            validate_purchase(kind, technology, account.credits_tenths())?;
        }
        Ok(())
    }

    fn module_review_receipt_data(
        &self,
        action: ModuleAction,
        dock: DockContext,
        account: &CommanderAccount,
        ledger: &Ledger,
    ) -> Result<u64, ModuleError> {
        Ok(match action {
            ModuleAction::Bonded(action @ (BondedAction::OpenBoard | BondedAction::Accept(_))) => {
                if self.active_freight_job().is_some()
                    || !self
                        .xyzzy
                        .dispatch_fuel_is_ordinary(account.revision(), account.revision())
                {
                    return Err(ModuleError::BondedUnavailable);
                }
                if action != BondedAction::OpenBoard && account.credits_tenths() < bonded::BOND {
                    return Err(ModuleError::InsufficientCredits);
                }
                dispatch::collection_fuel(
                    account.fuel_tenths(),
                    ledger.bonded.board(dock).is_some(),
                )
            }
            ModuleAction::Bonded(action) => {
                let record = ledger
                    .bonded
                    .active()
                    .ok_or(ModuleError::BondedUnavailable)?;
                if action.receiving()
                    && !self.jump_journal.flown_dispatch(
                        record.issuer,
                        dock,
                        &record.offer.path,
                        record.issue_revision,
                        account
                            .revision()
                            .checked_add(1)
                            .ok_or(ModuleError::SequenceExhausted)?,
                    )
                {
                    return Err(ModuleError::BerthRequired);
                }
                record.issue_revision
            }
            ModuleAction::Dispatch(DispatchAction::OpenBoard | DispatchAction::Collect(_)) => {
                if !self
                    .xyzzy
                    .dispatch_fuel_is_ordinary(account.revision(), account.revision())
                {
                    return Err(ModuleError::DispatchUnavailable);
                }
                dispatch::collection_fuel(
                    account.fuel_tenths(),
                    ledger.dispatch.board(dock).is_some(),
                )
            }
            ModuleAction::Dispatch(action) => {
                let record = ledger
                    .dispatch
                    .active()
                    .ok_or(ModuleError::DispatchUnavailable)?;
                if action == DispatchAction::Receive
                    && !self.jump_journal.flown_dispatch(
                        record.issuer,
                        dock,
                        &record.offer.path,
                        record.issue_revision,
                        account
                            .revision()
                            .checked_add(1)
                            .ok_or(ModuleError::SequenceExhausted)?,
                    )
                {
                    return Err(ModuleError::BerthRequired);
                }
                record.issue_revision
            }
            ModuleAction::Rescue(action) => rescue::receipt_data(self, action)?,
            ModuleAction::OrbitalEvacuation(action) => evacuation::receipt_data(self, action)?,
            ModuleAction::Passenger(action) | ModuleAction::OrbitalOutlook(action) => {
                cabins::receipt_data(self, action)?
            }
            _ => 0,
        })
    }

    fn validate_reviewed_module_space(
        &self,
        account: &CommanderAccount,
        ledger: &Ledger,
        allowance: u16,
    ) -> Result<(), ModuleError> {
        ledger.validate_budgets(account, self.emp.utility_mounts(), allowance)?;
        if account.fuel_tenths() > crate::navigation::fuel_capacity(ledger.fuel_storage_count()) {
            return Err(ModuleError::FuelCapacityOccupied);
        }
        let ammo = self
            .ammunition
            .ledger(self, account)
            .map_err(ModuleError::Save)?;
        if ammo.items.iter().filter(|i| !i.consumed).count()
            + 4
            + usize::from(account.equipment_state().owned().is_some())
            + usize::from(self.emp.owned().ok().flatten().is_some())
            + ledger
                .items
                .iter()
                .filter(|item| {
                    matches!(
                        item.provenance,
                        ModuleProvenance::Paid { .. } | ModuleProvenance::XYZzy { .. }
                    )
                })
                .count()
            > 256
        {
            return Err(ModuleError::Capacity);
        }
        if ledger.contract_hold_tonnes() != 0 {
            let projection = account
                .service_projection(
                    &self
                        .freight_session
                        .as_ref()
                        .ok_or(ModuleError::NoCommander)?
                        .state,
                )
                .map_err(|_| ModuleError::Capacity)?;
            let projection = add_contract_hold_mass(projection, ledger.contract_hold_tonnes())
                .map_err(|_| ModuleError::Capacity)?;
            self.navigation_trade
                .reservations()
                .apply(projection)
                .map_err(|_| ModuleError::Capacity)?;
        }
        Ok(())
    }

    pub fn prepare_module(
        &mut self,
        review: ModuleReview,
        tick: u64,
    ) -> Result<PreparedModule<'_>, ModuleError> {
        if self.review_module(review.action, tick)? != review {
            return Err(ModuleError::StaleReview);
        }
        let current = self
            .commander_account
            .as_ref()
            .ok_or(ModuleError::NoCommander)?;
        let mut ledger = self
            .modular
            .ledger(self, current)
            .map_err(ModuleError::Save)?;
        let item = if review.action.purchase_kind().is_some() {
            review
                .dock
                .owner()
                .seed()
                .checked_add(100011 + self.modular.purchase_count() as u64)
                .ok_or(ModuleError::SequenceExhausted)?
        } else {
            match review.action {
                ModuleAction::Rescue(action) => rescue::receipt_data(self, action)?,
                ModuleAction::OrbitalEvacuation(action) => evacuation::receipt_data(self, action)?,
                ModuleAction::Store { item }
                | ModuleAction::Install { item, .. }
                | ModuleAction::InstallLaser { item, .. } => item,
                ModuleAction::Bonded(BondedAction::OpenBoard | BondedAction::Accept(_)) => {
                    dispatch::collection_fuel(
                        current.fuel_tenths(),
                        ledger.bonded.board(review.dock).is_some(),
                    )
                }
                ModuleAction::Dispatch(DispatchAction::OpenBoard | DispatchAction::Collect(_)) => {
                    dispatch::collection_fuel(
                        current.fuel_tenths(),
                        ledger.dispatch.board(review.dock).is_some(),
                    )
                }
                ModuleAction::Bonded(_) => {
                    self.modular
                        .ledger(self, current)
                        .map_err(ModuleError::Save)?
                        .bonded
                        .active()
                        .ok_or(ModuleError::BondedUnavailable)?
                        .issue_revision
                }
                ModuleAction::Dispatch(_) => {
                    ledger
                        .dispatch
                        .active()
                        .ok_or(ModuleError::DispatchUnavailable)?
                        .issue_revision
                }
                ModuleAction::Passenger(action) | ModuleAction::OrbitalOutlook(action) => {
                    cabins::receipt_data(self, action)?
                }
                _ => return Err(ModuleError::NotForSale),
            }
        };
        let paid = review
            .action
            .purchase_kind()
            .map(|kind| {
                kind.shop()
                    .map(|offer| offer.0)
                    .ok_or(ModuleError::NotForSale)
            })
            .transpose()?
            .unwrap_or(0);
        let revision = current
            .revision()
            .checked_add(1)
            .ok_or(ModuleError::SequenceExhausted)?;
        let event = Event {
            xyzzy: false,
            action: review.action,
            item,
            dock: review.dock,
            tick,
            revision,
        };
        let old_credit = ledger.bonded.credited;
        let old_earnings = ledger.dispatch.earnings;
        ledger.apply(event, (self.modular.purchase_count() + 1) as u32)?;
        let owner = review.dock.owner().seed();
        let pulse_fitted = ledger.item_is_fitted(owner + 7, ModuleSlot::FrontLaser);
        let energy_fitted = ledger
            .fitted(ModuleSlot::Energy)
            .is_some_and(|i| i.id == owner + 5);
        let navigation_fitted = ledger
            .fitted(ModuleSlot::Navigation)
            .is_some_and(|item| item.id == owner + 4);
        let drive_fitted = ledger.drive().is_some_and(|(id, _)| id == owner + 6);
        let shield_fitted = ledger
            .fitted(ModuleSlot::Shield)
            .is_some_and(|item| item.id == owner + 3);
        let shield_grade = ledger.shield_grade().ok_or(ModuleError::ShieldRequired)?;
        let account = if let ModuleAction::Rescue(action) = review.action {
            current.prepare_passage_action(if action == RescueAction::ReceiveAll {
                rescue::REWARD
            } else {
                0
            })
        } else if let Some((action, family)) = review.action.passenger_action() {
            current.prepare_passage_action(if action == PassengerAction::Receive {
                family.reward()
            } else {
                0
            })
        } else if let ModuleAction::Bonded(action) = review.action {
            current.prepare_contract_action(
                if matches!(action, BondedAction::Accept(_)) {
                    bonded::BOND
                } else {
                    0
                },
                ledger.bonded.credited - old_credit,
            )
        } else if matches!(review.action, ModuleAction::Dispatch(_)) {
            current.prepare_contract_action(0, ledger.dispatch.earnings - old_earnings)
        } else {
            current.prepare_module(
                paid,
                [
                    pulse_fitted,
                    energy_fitted,
                    navigation_fitted,
                    drive_fitted,
                    shield_fitted,
                ],
                ledger.fuel_storage_count(),
            )
        }
        .map_err(|_| ModuleError::SequenceExhausted)?;
        let mut state = self.modular.clone();
        if history::requires_history(review.action) && !state.history.active() {
            state
                .history
                .activate(self, current, review.dock, review.action)?;
            if state.can_migrate_legacy_cargo_anchor(current, review.action) {
                state
                    .record_test_cargo_fit(current, review.dock, tick)
                    .map_err(ModuleError::Save)?;
            }
        }
        if aelavia_naval_purchase(review.dock.system(), review.action) {
            state.naval_berth = Some(NavalBerth::Occupied);
        }
        state.events.push(event);
        let mut combat = self.combat;
        let (account, state, bytes) = if shield_grade != combat.shields().grade() {
            combat.refit_shields(shield_grade);
            self.shield_fit_save(account, state, combat)
                .map_err(ModuleError::Save)?
        } else {
            let bytes = self
                .save_bytes_with_modules(&account, &state)
                .map_err(ModuleError::Save)?;
            (account, state, bytes)
        };
        Ok(PreparedModule {
            world: self,
            state,
            account,
            combat,
            bytes,
            item: if review.action.passenger_action().is_some()
                || matches!(
                    review.action,
                    ModuleAction::Rescue(_) | ModuleAction::Dispatch(_) | ModuleAction::Bonded(_)
                ) {
                0
            } else {
                item
            },
        })
    }
}

#[cfg(test)]
mod cabin_tests;
#[cfg(test)]
mod drive_tests;
#[cfg(test)]
mod fuel_storage_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod shield_tests;
#[cfg(test)]
pub(super) mod tests;

impl State {
    pub(super) fn laser_at_physical(
        &self,
        world: &World,
        facing: FlightView,
        clock: u64,
        firing_emission: u64,
    ) -> Option<OwnedModule> {
        // With no refits or mount issue every emission uses the original front laser.
        if facing == FlightView::Front && self.events.is_empty() && self.mount_issue.is_none() {
            return Ledger::birth_laser(world.combat_identity()?.owner).ok();
        }
        if facing != FlightView::Front {
            let (dock, _, _) = self.mount_issue?;
            if clock <= world.damage.berth_clock(dock.sequence())? {
                return None;
            }
        }
        self.laser_ledger_at_clock(world, clock, firing_emission)?
            .fitted(ModuleSlot::laser(facing))
    }

    pub(super) fn alien_targeting_at_clock(
        &self,
        world: &World,
        clock: u64,
        firing_emission: u64,
    ) -> bool {
        self.laser_ledger_at_clock(world, clock, firing_emission)
            .and_then(|ledger| ledger.fitted(ModuleSlot::Targeting))
            .is_some_and(|item| item.kind == ModuleKind::AlienTargeting)
    }

    fn laser_ledger_at_clock(
        &self,
        world: &World,
        clock: u64,
        firing_emission: u64,
    ) -> Option<Ledger> {
        let mut ledger = self.born_ledger(world.combat_identity()?.owner).ok()?;
        let mut counters = [0; 2];
        for event in &self.events {
            if let ModuleAction::FlightLaserExchange {
                clock: at,
                emission,
                ..
            } = event.action
            {
                if at > clock || (at == clock && emission >= firing_emission) {
                    break;
                }
            } else if world.damage.berth_clock(event.dock.sequence())? > clock {
                break;
            }
            ledger.replay(*event, &mut counters).ok()?;
        }
        if let Some((dock, _, revision)) = self.mount_issue
            && world.damage.berth_clock(dock.sequence())? < clock
        {
            ledger.issue_mounts_through(revision).ok()?;
        }
        Some(ledger)
    }
}

impl World {
    fn laser_ledger_at_tick(&self, tick: u64, firing_emission: u64) -> Option<Ledger> {
        let mut ledger = self
            .modular
            .born_ledger(self.combat_identity()?.owner)
            .ok()?;
        let mut counters = [0; 2];
        for event in self
            .modular
            .events
            .iter()
            .filter(|event| event.tick <= tick)
        {
            if matches!(event.action, ModuleAction::FlightLaserExchange { emission, .. } if event.tick == tick && emission >= firing_emission)
            {
                break;
            }
            ledger.replay(*event, &mut counters).ok()?;
        }
        if let Some((_, issue_tick, revision)) = self.modular.mount_issue
            && issue_tick < tick
        {
            ledger.issue_mounts_through(revision).ok()?;
        }
        Some(ledger)
    }
    pub(super) fn historical_laser_at_tick(
        &self,
        facing: FlightView,
        tick: u64,
        emission: u64,
    ) -> Option<OwnedModule> {
        if facing != FlightView::Front && tick <= self.modular.mount_issue?.1 {
            return None;
        }
        self.laser_ledger_at_tick(tick, emission)?
            .fitted(ModuleSlot::laser(facing))
    }
    pub(super) fn historical_fitted_laser_item(
        &self,
        item: u64,
        tick: u64,
        emission: u64,
    ) -> Option<OwnedModule> {
        self.laser_ledger_at_tick(tick, emission)?
            .items
            .into_iter()
            .find(|i| {
                i.id == item
                    && i.slot
                        .and_then(ModuleSlot::laser_facing)
                        .is_some_and(|facing| {
                            facing == FlightView::Front
                                || self
                                    .modular
                                    .mount_issue
                                    .is_some_and(|(_, issue_tick, _)| tick > issue_tick)
                        })
            })
    }
    pub(super) fn front_cadence_at_tick(&self, tick: u64) -> Option<u8> {
        super::OrdinaryWeapon::from_module(
            self.historical_laser_at_tick(FlightView::Front, tick, u64::MAX)?
                .kind,
        )
        .map(super::OrdinaryWeapon::cooldown_ticks)
    }
}

impl World {
    /// Select an actual owned work tool in the original front laser mount. No purchase,
    /// new item, resource refill or extra mount is implied by selecting a rock.
    pub(in crate::flight) fn select_auto_mining_tool(
        &mut self,
    ) -> Result<(), crate::mining::MiningError> {
        use crate::mining::MiningError;
        if self.state.mode != super::FlightMode::Flight || self.is_paused() || !self.pulse.alive() {
            return Err(MiningError::NotInFlight);
        }
        if self.emp.input_blocked() {
            return Err(MiningError::Resources);
        }
        if self
            .selected_work_target()
            .is_none_or(|target| !matches!(target.id, crate::equipment::WorkTargetId::Asteroid(_)))
        {
            return Err(MiningError::NoTarget);
        }
        if self.flight_reception.occupancy().1 > 0
            || self.navigation_trade.occupancy().1 > 0
            || self.practice.is_some_and(|p| !p.reception_is_terminal())
            || self
                .mission_snapshot()
                .is_some_and(|s| s.freight.held_tonnes > 0)
        {
            return Err(MiningError::ProtectedActivity);
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MiningError::NoCommander)?;
        let ledger = self
            .modular
            .ledger(self, account)
            .map_err(|_| MiningError::InvalidState)?;
        let front = ledger.front().ok_or(MiningError::NoCompatibleFittedTool)?;
        if front.kind == ModuleKind::MiningLaser {
            if ledger.auto_return.is_some() {
                return Ok(());
            }
            let combat = ledger
                .items
                .iter()
                .filter(|i| {
                    i.slot.is_none()
                        && i.kind != ModuleKind::MiningLaser
                        && super::OrdinaryWeapon::from_module(i.kind).is_some()
                })
                .max_by_key(|i| {
                    (
                        super::OrdinaryWeapon::from_module(i.kind).map(|w| w.damage_hundredths()),
                        i.id,
                    )
                })
                .copied();
            return if let Some(combat) = combat {
                self.exchange_auto_mining_tool(ledger, front, combat, false)
            } else {
                Ok(())
            };
        }
        let mining = ledger
            .items
            .iter()
            .find(|i| {
                i.slot.is_none()
                    && i.kind == ModuleKind::MiningLaser
                    && matches!(
                        i.provenance,
                        ModuleProvenance::Paid { .. } | ModuleProvenance::XYZzy { .. }
                    )
            })
            .copied()
            .ok_or(MiningError::NoCompatibleFittedTool)?;
        self.exchange_auto_mining_tool(ledger, front, mining, false)
    }

    pub(in crate::flight) fn restore_auto_mining_tool(
        &mut self,
    ) -> Result<(), crate::mining::MiningError> {
        use crate::mining::MiningError;
        // No full ledger replay on ordinary flight before automatic mining is used.
        if !self
            .modular
            .events
            .iter()
            .rev()
            .find_map(|e| match e.action {
                ModuleAction::FlightLaserExchange { restoring, .. } => Some(!restoring),
                _ => None,
            })
            .unwrap_or(false)
        {
            return Ok(());
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MiningError::NoCommander)?;
        let ledger = self
            .modular
            .ledger(self, account)
            .map_err(|_| MiningError::InvalidState)?;
        let Some(item) = ledger.auto_return else {
            return Ok(());
        };
        if self.is_paused() || self.emp.input_blocked() || !self.pulse.alive() {
            return Err(MiningError::Resources);
        }
        let front = ledger.front().ok_or(MiningError::InvalidState)?;
        let combat = ledger
            .items
            .iter()
            .find(|i| i.id == item && i.slot.is_none())
            .copied()
            .ok_or(MiningError::InvalidState)?;
        self.exchange_auto_mining_tool(ledger, front, combat, true)
    }

    fn exchange_auto_mining_tool(
        &mut self,
        mut ledger: Ledger,
        front: OwnedModule,
        next: OwnedModule,
        restoring: bool,
    ) -> Result<(), crate::mining::MiningError> {
        use crate::mining::MiningError;
        let owner = self.combat_identity().ok_or(MiningError::NoCommander)?;
        let current = self
            .commander_account
            .as_ref()
            .ok_or(MiningError::NoCommander)?;
        let dock = self
            .modular
            .events
            .last()
            .ok_or(MiningError::InvalidState)?
            .dock;
        let event = Event {
            xyzzy: false,
            action: ModuleAction::FlightLaserExchange {
                item: next.id,
                replacing: front.id,
                visit: owner.visit,
                clock: self.combat.physical_tick(),
                emission: self.combat.emissions,
                restoring,
            },
            item: next.id,
            dock,
            tick: self.state.tick,
            revision: current
                .revision()
                .checked_add(1)
                .ok_or(MiningError::ProofCapacity)?,
        };
        ledger
            .apply(event, 0)
            .map_err(|_| MiningError::InvalidState)?;
        let allowance = if self.test_tank_custody_clear() {
            ledger.test_fit_allowance(self.xyzzy.full_medusa_at(current.revision()))
        } else {
            0
        };
        ledger
            .validate_budgets(current, self.emp.utility_mounts(), allowance)
            .map_err(|_| MiningError::InvalidState)?;
        let born = |slot, offset| ledger.item_is_fitted(owner.owner + offset, slot);
        let account = current
            .prepare_module(
                0,
                [
                    born(ModuleSlot::FrontLaser, 7),
                    born(ModuleSlot::Energy, 5),
                    born(ModuleSlot::Navigation, 4),
                    born(ModuleSlot::Drive, 6),
                    born(ModuleSlot::Shield, 3),
                ],
                ledger.fuel_storage_count(),
            )
            .map_err(|_| MiningError::InvalidState)?;
        let mut modules = self.modular.clone();
        modules.events.push(event);
        self.save_bytes_with_modules(&account, &modules)
            .map_err(|_| MiningError::ProofCapacity)?;
        self.modular = modules;
        self.commander_account = Some(account);
        Ok(())
    }

    pub(super) fn grant_xyzzy_module(
        &mut self,
        dock: DockContext,
        tick: u64,
        kind: ModuleKind,
    ) -> Result<(), SaveError> {
        self.grant_xyzzy_module_at(dock, tick, kind, None)
    }

    pub(super) fn grant_xyzzy_alien_lasers(
        &mut self,
        dock: DockContext,
        tick: u64,
    ) -> Result<(), SaveError> {
        for facing in [
            FlightView::Front,
            FlightView::Rear,
            FlightView::Left,
            FlightView::Right,
        ] {
            self.grant_xyzzy_module_at(dock, tick, ModuleKind::AlienLaser, Some(facing))?;
        }
        Ok(())
    }

    fn grant_xyzzy_module_at(
        &mut self,
        dock: DockContext,
        tick: u64,
        kind: ModuleKind,
        facing: Option<FlightView>,
    ) -> Result<(), SaveError> {
        if !kind.xyzzy_supported() {
            return Err(INVALID);
        }
        let current = self.commander_account.as_ref().ok_or(INVALID)?;
        let mut ledger = self.modular.ledger(self, current)?;
        let tank = kind == ModuleKind::FuelStorage;
        if tank && ledger.fuel_storage_count() == crate::navigation::MAX_FUEL_STORAGE_UNITS {
            return Ok(());
        }
        let slot = facing.map_or_else(|| kind.slot(), ModuleSlot::laser);
        let existing = if kind == ModuleKind::AlienLaser {
            ledger
                .fitted(slot)
                .filter(|item| item.kind == kind)
                .or_else(|| {
                    ledger
                        .items
                        .iter()
                        .find(|item| item.kind == kind && item.slot.is_none())
                        .copied()
                })
        } else if kind == ModuleKind::NavalLaser {
            // The front grant must leave every other emplacement in place.
            ledger.front().filter(|item| item.kind == kind).or_else(|| {
                ledger
                    .items
                    .iter()
                    .find(|item| item.kind == kind && item.slot.is_none())
                    .copied()
            })
        } else {
            ledger
                .items
                .iter()
                .find(|item| item.kind == kind && (!tank || item.slot.is_none()))
                .copied()
        };
        let cutter_stored = if kind == ModuleKind::SalvageCutter
            && !self.xyzzy.authorizes_alien_outfit(
                dock,
                tick,
                current.revision().checked_add(1).ok_or(INVALID)?,
            ) {
            let definition = current.equipment_definition().map_err(|_| INVALID)?;
            let (units, mounts) = ledger
                .budget_usage(current, self.emp.utility_mounts())
                .map_err(|_| INVALID)?;
            units >= definition.equipment_units_capacity
                || mounts >= definition.utility_mounts_capacity
        } else {
            false
        };
        if (cutter_stored || kind == ModuleKind::MiningLaser) && existing.is_some() {
            return Ok(());
        }
        if !tank && existing.is_some_and(|item| item.slot == Some(slot)) {
            return Ok(());
        }
        let grant = u32::try_from(self.modular.grant_count() + 1).map_err(|_| INVALID)?;
        if grant > 100000 {
            return Err(INVALID);
        }
        let (action, item, xyzzy) = if let Some(item) = existing {
            (
                if let Some(facing) = facing {
                    ModuleAction::InstallLaser {
                        item: item.id,
                        replacing: ledger.fitted(slot).map(|item| item.id),
                        facing,
                    }
                } else {
                    ModuleAction::Install {
                        item: item.id,
                        replacing: if tank {
                            None
                        } else {
                            ledger.fitted(slot).map(|item| item.id)
                        },
                    }
                },
                item.id,
                false,
            )
        } else {
            (
                if cutter_stored {
                    ModuleAction::GrantStoredSalvageCutter
                } else if kind == ModuleKind::MiningLaser {
                    ModuleAction::GrantStoredMiningLaser
                } else if let Some(facing) = facing {
                    ModuleAction::PurchaseLaser { kind, facing }
                } else {
                    ModuleAction::Purchase { kind }
                },
                dock.owner()
                    .seed()
                    .checked_add(200010 + u64::from(grant))
                    .ok_or(INVALID)?,
                true,
            )
        };
        let event = Event {
            xyzzy,
            action,
            item,
            dock,
            tick,
            revision: current.revision().checked_add(1).ok_or(INVALID)?,
        };
        ledger.apply(event, grant).map_err(|_| INVALID)?;
        let owner = dock.owner().seed();
        let born_fitted = |slot, offset| ledger.item_is_fitted(owner + offset, slot);
        let account = current
            .prepare_module(
                0,
                [
                    born_fitted(ModuleSlot::FrontLaser, 7),
                    born_fitted(ModuleSlot::Energy, 5),
                    born_fitted(ModuleSlot::Navigation, 4),
                    born_fitted(ModuleSlot::Drive, 6),
                    born_fitted(ModuleSlot::Shield, 3),
                ],
                ledger.fuel_storage_count(),
            )
            .map_err(|_| INVALID)?;
        if let ModuleKind::Shield(grade) = kind {
            if !self.damage.enabled() {
                return Err(INVALID);
            }
            self.combat.refit_shields(grade);
        }
        self.commander_account = Some(account);
        self.modular.events.push(event);
        Ok(())
    }
}

#[cfg(test)]
mod xyzzy_tests;

impl State {
    pub(super) fn emp_energy_changes(
        &self,
        world: &World,
    ) -> Result<Vec<(u64, Option<u8>)>, SaveError> {
        let owner = world.combat_identity().ok_or(INVALID)?.owner;
        let mut ledger = self.born_ledger(owner)?;
        let mut counters = [0; 2];
        let mut changes = vec![(0, Some(0))];
        for event in &self.events {
            ledger.replay(*event, &mut counters).map_err(|_| INVALID)?;
            let stage = ledger
                .fitted(ModuleSlot::Energy)
                .and_then(|item| match item.kind {
                    ModuleKind::BasicEnergySystem => Some(0),
                    ModuleKind::ExtraEnergyUnit => Some(1),
                    ModuleKind::NavalEnergyUnit => Some(2),
                    ModuleKind::EliteEnergyUnit => Some(3),
                    _ => None,
                });
            if changes
                .last()
                .is_none_or(|(_, previous)| *previous != stage)
            {
                changes.push((
                    world
                        .damage
                        .berth_clock(event.dock.sequence())
                        .ok_or(INVALID)?,
                    stage,
                ));
            }
        }
        Ok(changes)
    }
}
