pub mod convoy;
pub(crate) mod emp;
pub use emp::{
    EmpAxis, EmpChargePhase, EmpEquipmentAction, EmpEquipmentOffer, EmpEquipmentReview, EmpError,
    EmpGrades, EmpOrigin, EmpProvenance, EmpSnapshot, OwnedEmp, PreparedEmpEquipment,
};
mod ecm;
pub use ecm::{
    ECM_ENERGY_HUNDREDTHS, ECM_FIELD_TICKS, EcmActivation, EcmError, EcmSnapshot, EcmTermination,
    EcmTrigger, PreparedEcm,
};
mod celestial;
mod custody_rescue;
mod fleet;
mod local_jump;
pub use custody_rescue::RescueBody;
pub use fleet::FleetAccess;
mod medusa_preview;
use medusa_preview::FlightDynamics;
pub use medusa_preview::{MedusaPreviewFit, PlayerHullKind};
mod solar;
pub use solar::{SolarScoopStatus, SolarSnapshot};
pub(crate) mod consented_survey;
pub use consented_survey::{
    SURVEY_TARGETS, SurveyAction, SurveyMarker, SurveyMarkerId, SurveyReview,
};
mod damage;
mod goshawk_validation;
pub use goshawk_validation::GazelleApproachSnapshot;
pub use goshawk_validation::GoshawkCustomApproachSnapshot;
pub use goshawk_validation::MoleProspectorApproachSnapshot;
pub use goshawk_validation::PeregrineMkIApproachSnapshot;
pub use goshawk_validation::RavenApproachSnapshot;
pub use goshawk_validation::ZebraApproachSnapshot;
pub use goshawk_validation::{GoshawkApproachSnapshot, GoshawkApproachStatus};
mod mining;
mod mule_renas;
mod mule_validation;
mod xyzzy;
pub(crate) use xyzzy::{AccountEffect, AccountEvent, STARTING_CREDITS_TENTHS};
pub use xyzzy::{PreparedXyzzy, XyzzyAction, XyzzyError, XyzzyReview, XyzzySnapshot};
mod navigation_trade;
mod route;
pub use route::PreparedNavigationRoute;
mod auto_docking;
mod isolation;
pub use isolation::{
    Feeder, FeederActor, FeederId, FeederMeter, IsolationAction, IsolationProgrammer,
    IsolationReview,
};
mod identified_salvage;
pub use identified_salvage::{PellAction, PellActor, PellActorId, PellBody, PellReview};
mod measured_extraction;
pub use measured_extraction::{
    ExtractionAction, ExtractionCustody, ExtractionProduct, ExtractionReview,
};
mod occupied_salvage;
mod targeting;
mod traffic;
pub use navigation_trade::{
    NavigationTonneId, NavigationTradeAction, NavigationTradeAttemptSnapshot, NavigationTradeError,
    NavigationTradeId, NavigationTradeMarketSnapshot, NavigationTradeOutcome,
    NavigationTradePlanSnapshot, NavigationTradeReview, NavigationTradeSnapshot,
    NavigationTradeTrace, PreparedCommodityTrade, PreparedNavigationTrade, PreparedStationService,
};
pub use occupied_salvage::{
    OccupiedCutContact, OccupiedCutError, OccupiedCutReview, PreparedOccupiedCut,
};
pub use targeting::{
    TargetFilter, TargetIdentity, TargetMode, TargetingSnapshot, TargetingViewport,
};
mod charter_inquiry;
pub use charter_inquiry::{
    CharterApparatus, CharterAssignment, CharterChallenge, CharterDeskReview, CharterInquiryReview,
    CharterMandate, CharterReceiverReading, CharterReferenceExposure, CharterReferencePulse,
    CharterRepeater, CharterSource, CharterSurveySite,
};
mod defensive;
pub use defensive::{
    DefensiveAction, DefensiveError, DefensiveFailure, DefensiveOutcome, DefensiveReview,
    DefensiveSnapshot, PreparedDefensive,
};
mod flight_reception;
pub use flight_reception::{
    FLIGHT_RECEPTION_MAX_BERTH_RECORDS, FlightReceptionAction, FlightReceptionAttemptSnapshot,
    FlightReceptionError, FlightReceptionId, FlightReceptionOutcome, FlightReceptionReview,
    FlightReceptionSnapshot, FlightReceptionTrace, FlightView, PreparedFlightReception,
};
mod modular;
pub use modular::outlook::{Marker as OutlookMarker, MarkerId as OutlookMarkerId};
pub use modular::{
    BondedAction, BondedOffer, BondedRecord, BondedUnit, CABIN_TONNES, CabinGrade, CabinStatus,
    DispatchAction, DispatchOffer, DispatchRecord, DispatchTerminal, EvacuationReply,
    EvacuationSnapshot, EvacuationTerminal, FittedFuelScoops, FittedMiningTool, FuelScoopsSnapshot,
    ModularEquipmentSnapshot, ModularFitSnapshot, ModuleAction, ModuleError, ModuleKind,
    ModuleOffer, ModuleProvenance, ModuleReview, ModuleSlot, OwnedModule, PASSAGE_CLUE_ID,
    PASSAGE_REWARD_TENTHS, PassageStatus, PassageTerminalReceipt, PassengerAction,
    PassengerIdentity, PassengerJourneySnapshot, PassengerLossReceipt, PreparedModule,
    RescueAction, RescueActor, RescueReply, RescueSnapshot,
};
mod ammunition;
mod missiles;
pub use ammunition::{
    AmmunitionAction, AmmunitionError, AmmunitionItem, AmmunitionReview, AmmunitionSnapshot,
    MissilePurchase, PreparedAmmunition,
};
pub use missiles::{
    MISSILE_COOLDOWN_TICKS, MISSILE_FACES, MISSILE_LIFETIME_TICKS, MISSILE_MUZZLE_DISTANCE,
    MISSILE_RANGE, MISSILE_SPEED, MISSILE_VERTICES, MissileContact, MissileEnd, MissileError,
    MissileOrigin, MissileRound, MissileSnapshot, MissileTarget, ProjectileId, ProjectileSnapshot,
};
mod combat;
mod shield;
pub use combat::{
    CombatIdentity, CombatSnapshot, OrdinaryImpact, OrdinaryTarget, OrdinaryWeapon,
    PlayerCondition, SHIELD_CAPACITY,
};
pub use shield::ShieldGrade;
mod equipment;
pub use equipment::{EquipmentPreparationError, PreparedEquipment};
pub(crate) mod mutual_contribution;
pub use mutual_contribution::ContributionReview;
mod cold_chain;
mod field_relief;
mod glass_meridian;
mod outer;
pub use outer::{CampaignReview, ExpeditionPort};
pub mod record_recovery;
mod remote_utility;
pub use field_relief::{ReliefAction, ReliefReview};
mod repair_loop;
pub use cold_chain::{ClinicAction, ClinicReview, PreparedClinic};
pub use repair_loop::{RepairAction, RepairReview};
mod mission;
pub use glass_meridian::GlassMeridianReview;
pub use glass_meridian::case::{GlassDesk, GlassReview, LedgerRelease, scene::GlassBody};
pub use glass_meridian::clocks::{ClockBeacon, ClockId, ClockLineage};
mod persistence;
mod practice;
pub use practice::{
    PRACTICE_HALF_SIDE, PRACTICE_MAX_OFFERS, PRACTICE_QUIET_TICKS, PracticeAttemptId,
    PracticeAttemptSnapshot, PracticeBeaconId, PracticeBeaconSnapshot, PracticeClosureReview,
    PracticeError, PracticeLedgerSnapshot, PracticeOutcome, PracticeReceptionReview,
    PracticeReceptionSnapshot, PracticeReview, PracticeSnapshot, PracticeStatus, PracticeTrace,
    PreparedPracticeConfirmation,
};
mod c08_induction;
mod profit_scan;
mod services;
pub use c08_induction::{
    ArkFuelPurchase, ArkIdentity, ArkManifest, ArkStock, CevilisActor, CevilisRescue, CevilisRole,
    CharterPolicy, CustodianFuelPurchase, ExchangeAction, InductionAction, InductionReview,
    Operator,
};
pub use profit_scan::{ProfitDestination, ProfitDetail};
mod alien_weapons;
mod medusa_lasers;
mod weapons;
pub use mission::{MissionError, MissionSnapshot, StationNpc};
pub use services::ServiceSnapshot;
pub use weapons::{
    ENERGY_CAPACITY_HUNDREDTHS, FireError, FlightResourcesSnapshot, FrontLaserSnapshot,
    PULSE_COOLDOWN_TICKS, PULSE_RANGE, PulseContact, PulseLaserSnapshot, PulseShot,
};

use crate::docking::{RigidPose, StationPose};
use crate::freight::g02::{CommanderAccount, FreshCommanderIds, StarterComponent};
use crate::navigation::{
    CommanderId, CompletedJump, DockContext, DockOrigin, NavigationError, NavigationSnapshot,
    NavigationState, OriginalNavigation, PlayerShipId, SystemId,
};
use crate::station::remote_utility::Contact as StationContact;
use crate::station::{
    DISTANCE_PER_SPEED_UNIT, FlightMode, FlightStart, MotionRefusal, OriginalStationData,
    StationError, flight_pose,
};
use core::fmt;

pub const FIXED_DELTA_SECONDS: f32 = 1.0 / 60.0;

// SH025 [game], immutable legacy a11fe16924d87d06021816f9037952afcbac08db.
// These are reference gameplay units, not an asserted SI or renderer-space calibration.
pub const MAX_SPEED: f32 = 34.3;
const ACCELERATION: f32 = 9.1;
const PITCH_RATE: f32 = 0.7;
const YAW_RATE: f32 = 0.65;
const ROLL_RATE: f32 = 0.79;

/// Held controls. Zero throttle coasts; negative throttle slows without reversing.
/// Positive pitch raises the nose, positive yaw turns toward local +X, and roll is about +Z.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FlightInput {
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
    pub throttle: f32,
    pub brake: bool,
}

impl FlightInput {
    fn validate(self) -> Result<(), StepError> {
        let controls = [self.pitch, self.yaw, self.roll, self.throttle];
        if controls.iter().any(|value| !value.is_finite()) {
            return Err(StepError::NonFiniteInput);
        }
        if controls.iter().any(|value| !(-1.0..=1.0).contains(value)) {
            return Err(StepError::InputOutOfRange);
        }
        Ok(())
    }
}

/// Presentation value only. Quaternion order is xyzw, local forward +Z and up +Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
    pub speed: f32,
    pub tick: u64,
    pub mode: FlightMode,
    pub station: Option<StationPose>,
    pub motion_refusal: Option<MotionRefusal>,
    pub navigation: Option<NavigationSnapshot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepError {
    NonFiniteInput,
    InputOutOfRange,
    TickOverflow,
    NonFiniteState,
    StaleCommand,
    InvalidMode,
    Collision,
    UnsafeEntry,
    UnsafeLaunch,
    Paused,
}

impl fmt::Display for StepError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NonFiniteInput => "flight input must be finite",
            Self::InputOutOfRange => "held flight controls must be within [-1, 1]",
            Self::TickOverflow => "simulation tick exhausted",
            Self::NonFiniteState => "flight step cannot produce a valid finite pose",
            Self::StaleCommand => "command does not match the current simulation tick",
            Self::InvalidMode => "command is not available in the current flight mode",
            Self::Collision => "continuous native station clearance refused the flight step",
            Self::UnsafeEntry => "original station entry conditions are not satisfied",
            Self::Paused => "World is paused",
            Self::UnsafeLaunch => "source-defined original station launch is unavailable",
        })
    }
}

impl std::error::Error for StepError {}

pub(crate) mod warrant;
pub use warrant::{WarrantAction, WarrantActor, WarrantReview};

/// One owner mutates World; callers receive small immutable presentation values.
#[derive(Debug)]
pub struct World {
    warrant: warrant::State,
    state: Snapshot,
    traffic: crate::traffic::State,
    targeting: targeting::State,
    discovery: targeting::discovery::State,
    outer: Box<outer::Log>,
    glass_case: Box<glass_meridian::case::Case>,
    glass_hits: glass_meridian::clocks::impacts::Hits,
    glass_readings: Box<glass_meridian::clocks::readings::Readings>,
    glass_meridian: Option<glass_meridian::Permission>,
    auto_docking: Option<auto_docking::Phase>,
    goshawk_validation: Option<goshawk_validation::Approach>,
    mule_validation: Option<crate::traffic::mule_validation::State>,
    mule_renas: Option<crate::traffic::mule_validation::State>,
    mining: crate::mining::State,
    mining_scope: std::sync::Arc<()>,
    damage: damage::State,
    solar: solar::State,
    station_data: Option<OriginalStationData>,
    medusa_preview_fit: Option<MedusaPreviewFit>,
    navigation_catalogue: Option<OriginalNavigation>,
    navigation: Option<NavigationState>,
    navigation_route: Option<crate::navigation::RoutePlan>,
    contribution: mutual_contribution::State,
    survey: Option<consented_survey::State>,
    jump_journal: crate::navigation::JumpJournal,
    commander_account: Option<CommanderAccount>,
    utility_berths: remote_utility::Berths,
    utility_birth: Option<field_relief::Birth>,
    utility_condition: field_relief::condition::Condition,
    cold_chain: cold_chain::State,
    seeds: cold_chain::State,
    recorder_pending: Option<record_recovery::observations::Interval>,
    record_recovery: record_recovery::State,
    field_relief: field_relief::State,
    repair_loop: repair_loop::State,
    freight_session: Option<mission::FreightSession>,
    station_markets: Option<crate::station_services::StationMarkets>,
    pulse: weapons::PulseResources,
    combat: combat::State,
    missiles: missiles::State,
    ammunition: ammunition::State,
    modular: modular::State,
    outlook_runtime: modular::outlook::Runtime,
    rescue_motion: Option<(u64, f64)>,
    xyzzy: xyzzy::State,
    emp: emp::State,
    ecm: ecm::State,
    extraction: Option<measured_extraction::State>,
    isolation: Option<isolation::State>,
    isolation_session: isolation::Session,
    pell: Option<identified_salvage::State>,
    occupied_salvage: occupied_salvage::State,
    c08: c08_induction::State,
    navigation_trade: navigation_trade::State,
    charter_inquiry: charter_inquiry::State,
    defensive: defensive::State,
    other_charter: charter_inquiry::State,
    flight_reception: flight_reception::State,
    practice: Option<practice::Practice>,
    practice_history: Vec<practice::Practice>,
    practice_trace: Option<practice::PracticeAttemptId>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        Self {
            state: Snapshot {
                position: [0.0, 0.0, -600.0],
                orientation: [0.0, 0.0, 0.0, 1.0],
                speed: 0.0,
                tick: 0,
                mode: FlightMode::Flight,
                station: None,
                motion_refusal: None,
                navigation: None,
            },
            traffic: crate::traffic::State::default(),
            targeting: targeting::State::default(),
            warrant: Default::default(),
            discovery: Default::default(),
            glass_meridian: None,
            outer: Default::default(),
            glass_case: Default::default(),
            glass_hits: Default::default(),
            glass_readings: Default::default(),
            auto_docking: None,
            goshawk_validation: None,
            mule_validation: None,
            mule_renas: None,
            mining: crate::mining::State::legacy_absent(),
            mining_scope: std::sync::Arc::new(()),
            damage: damage::State::default(),
            solar: solar::State::default(),
            station_data: None,
            medusa_preview_fit: None,
            navigation_catalogue: None,
            navigation: None,
            navigation_route: None,
            contribution: mutual_contribution::State::default(),
            survey: None,
            jump_journal: crate::navigation::JumpJournal::default(),
            commander_account: None,
            utility_berths: Default::default(),
            utility_birth: None,
            utility_condition: Default::default(),
            cold_chain: cold_chain::State::default(),
            seeds: cold_chain::State::seeds(),
            recorder_pending: None,
            record_recovery: Default::default(),
            field_relief: Default::default(),
            repair_loop: repair_loop::State::default(),
            freight_session: None,
            station_markets: None,
            pulse: weapons::PulseResources::default(),
            combat: combat::State::default(),
            missiles: missiles::State::default(),
            ammunition: ammunition::State::default(),
            modular: modular::State::default(),
            outlook_runtime: modular::outlook::Runtime::default(),
            rescue_motion: None,
            xyzzy: xyzzy::State::default(),
            emp: emp::State::default(),
            ecm: ecm::State::default(),
            extraction: None,
            pell: None,
            isolation: None,
            isolation_session: Default::default(),
            occupied_salvage: occupied_salvage::State::default(),
            c08: Default::default(),
            navigation_trade: navigation_trade::State::default(),
            charter_inquiry: charter_inquiry::State::default(),
            defensive: defensive::State::default(),
            other_charter: Default::default(),
            flight_reception: flight_reception::State::default(),
            practice: None,
            practice_history: Vec::new(),
            practice_trace: None,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.state;
        snapshot.navigation =
            self.navigation
                .zip(self.commander_account.as_ref())
                .map(|(navigation, account)| {
                    navigation
                        .snapshot_with_capacity(account.fuel_tenths(), account.fuel_capacity())
                });
        snapshot
    }

    /// New profile using original Avenor/SH025/full-tank/owned Basic-drive defaults.
    /// The host owns unique profile seed allocation; the core has no global ID or wall clock.
    pub fn new_commander(seed: u64) -> Result<Self, NavigationError> {
        if seed == 0 || seed.checked_add(10).is_none() {
            return Err(NavigationError::InvalidProfileIdentity);
        }
        let ids = FreshCommanderIds {
            owner: seed,
            hull: seed + 1,
            inventory: seed + 2,
            items: core::array::from_fn(|index| seed + 3 + index as u64),
        };
        let account = CommanderAccount::born_sh025(ids)
            .map_err(|_| NavigationError::InvalidProfileIdentity)?;
        let drive = account
            .starter_items()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.component() == StarterComponent::BasicDrive)
            })
            .ok_or(NavigationError::InvalidProfileIdentity)?;
        let navigation = NavigationState::new(seed, ids.hull, drive.id());
        let mut world =
            Self::at_original_station().map_err(|_| NavigationError::StationUnavailable)?;
        world.traffic = crate::traffic::State::fresh(seed);
        world.mining = crate::mining::State::default();
        world.damage = damage::State::fresh();
        world.navigation_catalogue = Some(OriginalNavigation::world()?);
        world.commander_account = Some(account);
        world.navigation = Some(navigation);
        world.freight_session = navigation.dock().map(mission::FreightSession::fresh);
        world.station_markets = Some(
            crate::station_services::StationMarkets::new_commander(seed)
                .map_err(|_| NavigationError::ServiceUnavailable)?,
        );
        Ok(world)
    }

    pub fn credits_tenths(&self) -> Option<u32> {
        self.commander_account
            .as_ref()
            .map(CommanderAccount::credits_tenths)
    }

    fn has_bound_drive(navigation: NavigationState, account: &CommanderAccount) -> bool {
        let Some(items) = account.starter_items() else {
            return false;
        };
        let owned = |item: &&crate::freight::g02::OwnedStarterItem| {
            item.owner() == navigation.owner().seed() && item.is_standard_birth()
        };
        items.iter().filter(owned).any(|item| {
            item.component() == StarterComponent::BasicDrive
                && item.id() == navigation.drive_item_id()
        })
    }

    /// Fitted range before the current fuel limit, from the active hull's owned equipment.
    pub fn jump_reach_ly(&self) -> Option<f64> {
        let account = self.commander_account.as_ref()?;
        let navigation = self.navigation?;
        if !Self::has_bound_drive(navigation, account) {
            return None;
        }
        let ledger = self.modular.ledger(self, account).ok()?;
        ledger.drive()?;
        Some(ledger.jump_reach_ly())
    }

    pub fn commander_id(&self) -> Option<CommanderId> {
        self.navigation.map(NavigationState::owner)
    }

    pub fn player_ship_id(&self) -> Option<PlayerShipId> {
        self.navigation.map(NavigationState::ship)
    }

    pub fn current_dock_context(&self) -> Option<DockContext> {
        if self.state.mode != FlightMode::Docked {
            return None;
        }
        self.navigation.and_then(NavigationState::dock)
    }

    pub fn dock_context_is_current(&self, context: &DockContext) -> bool {
        self.current_dock_context().as_ref() == Some(context)
    }

    /// Begin a real fitted-drive jump. Fuel is charged once, only on actual arrival.
    pub fn request_jump(
        &mut self,
        target: SystemId,
        expected_tick: u64,
    ) -> Result<(), NavigationError> {
        if expected_tick != self.state.tick {
            return Err(NavigationError::StaleCommand);
        }
        if self.is_paused() {
            return Err(NavigationError::WrongMode);
        }
        if self.state.mode != FlightMode::Flight
            || self.emp.travel_blocked(&self.traffic)
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            return Err(NavigationError::WrongMode);
        }
        let catalogue = self
            .navigation_catalogue
            .as_ref()
            .ok_or(NavigationError::WrongMode)?;
        let mut navigation = self.navigation.ok_or(NavigationError::WrongMode)?;
        let station = self
            .state
            .station
            .ok_or(NavigationError::StationUnavailable)?;
        let position = self.state.position.map(f64::from);
        let distance_to = |center: crate::docking::Vec3| {
            (position[0] - center.x)
                .hypot(position[1] - center.y)
                .hypot(position[2] - center.z)
        };
        let mut distance = distance_to(station.pose.position);
        if self.current_utility_present() {
            distance = distance.min(distance_to(crate::station::remote_utility::OFFSET));
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(NavigationError::WrongMode)?;
        if !Self::has_bound_drive(navigation, account) {
            return Err(NavigationError::WrongMode);
        }
        let ledger = self
            .modular
            .ledger(self, account)
            .map_err(|_| NavigationError::WrongMode)?;
        let drive = ledger.drive().ok_or(NavigationError::WrongMode)?;
        let reach = ledger.jump_reach_ly();
        let origin = navigation.snapshot(0).system;
        if target.galaxy != origin.galaxy
            && (!self.galactic_drive_ready() || target != origin.next_galaxy())
        {
            return Err(NavigationError::UnknownSystem);
        }
        if target.galaxy != origin.galaxy && self.navigation_trade.carries_lesson() {
            return Err(NavigationError::TradeLessonAboard);
        }
        navigation.begin_jump(
            catalogue,
            target,
            distance,
            account.fuel_tenths(),
            reach,
            drive,
        )?;
        if !self.jump_journal.has_room() || !self.navigation_trade.has_jump_receipt_room() {
            return Err(NavigationError::SequenceExhausted);
        }
        let owner = self.combat_identity().ok_or(NavigationError::WrongMode)?;
        let tick = self.state.tick;
        let clock = self.combat.physical_tick();
        let ecm_start = ledger.fitted(ModuleSlot::UtilityEcm).is_some().then(|| {
            crate::navigation::EcmJumpStart {
                source: owner.system,
                destination: target,
                visit: owner.visit,
                tick,
                clock,
                spool: drive.1.spool_ticks(),
                before_activation: self.ecm.preceding_activation(owner, tick, clock),
            }
        });
        let journal_growth = if ecm_start.is_some() {
            self.jump_journal
                .ecm_start_growth()
                .ok_or(NavigationError::SequenceExhausted)?
        } else {
            0
        };
        let ecm = self
            .ecm
            .prepare_departure(owner, ecm_start)
            .map_err(|_| NavigationError::SequenceExhausted)?;
        let cancelled_route = self.take_route_on_manual_jump(origin, target);
        if self
            .check_ecm_command_capacity(&ecm, Some(navigation), journal_growth)
            .is_err()
        {
            if cancelled_route.is_some() {
                self.navigation_route = cancelled_route;
            }
            return Err(NavigationError::SequenceExhausted);
        }
        if let Some(start) = ecm_start {
            self.jump_journal.append_ecm_start(start);
        }
        self.navigation = Some(navigation);
        self.ecm = ecm;
        Ok(())
    }

    /// Explicit authored new-commander dock context; no in-flight arrival is inferred.
    pub fn at_original_station() -> Result<Self, StationError> {
        Self::at_station(OriginalStationData::bundled()?)
    }

    /// Desktop can supply the byte-exact original station/hull/port binding explicitly.
    pub fn at_station(data: OriginalStationData) -> Result<Self, StationError> {
        data.launch_start()?;
        let mut world = Self::new();
        world.state.position = [0.0; 3]; // No flight body exists while docked; this is not a bay.
        world.state.mode = FlightMode::Docked;
        world.state.station = Some(data.station_pose());
        world.station_data = Some(data);
        Ok(world)
    }

    /// Validated initial flight scenario/replay input, not a mutation/teleport command.
    pub fn in_flight_at_original_station(start: FlightStart) -> Result<Self, StationError> {
        let data = OriginalStationData::bundled()?;
        let norm = start.orientation.iter().map(|v| v * v).sum::<f32>();
        if !start.speed.is_finite()
            || !(0.0..=MAX_SPEED).contains(&start.speed)
            || !norm.is_finite()
            || (norm - 1.0).abs() > 1e-5
            || !data.initial_flight_is_clear(start)
        {
            return Err(StationError::InvalidPose);
        }
        let mut world = Self::at_station(data)?;
        world.state.position = start.position;
        world.state.orientation = normalize(start.orientation).ok_or(StationError::InvalidPose)?;
        world.state.speed = start.speed;
        world.state.mode = FlightMode::Flight;
        Ok(world)
    }

    pub fn station_port(&self) -> Option<&crate::docking::DockingPort> {
        let data = self.station_data.as_ref()?;
        if self.at_remote_utility() {
            Some(data.remote_utility_geometry().ok()?.port())
        } else {
            Some(data.port())
        }
    }

    pub fn at_remote_utility(&self) -> bool {
        self.current_dock_context()
            .is_some_and(|dock| dock.origin() == crate::navigation::DockOrigin::RemoteUtilityEntry)
    }

    /// Stage the source-derived safe exterior spawn, then normal ticks finish launch.
    /// Rejected, duplicate and stale commands leave the complete state unchanged.
    pub fn request_launch(&mut self, expected_tick: u64) -> Result<(), StepError> {
        self.launch(expected_tick, false)
    }

    /// Resume and depart from the current commander berth as one World transaction.
    /// A refused departure also preserves the original pause and review sequence.
    pub fn request_launch_from_commander(&mut self, expected_tick: u64) -> Result<(), StepError> {
        self.launch(expected_tick, true)
    }

    fn launch(&mut self, expected_tick: u64, from_commander: bool) -> Result<(), StepError> {
        if expected_tick != self.state.tick {
            return Err(StepError::StaleCommand);
        }
        if self.is_paused() && !from_commander {
            return Err(StepError::Paused);
        }
        if self.state.mode != FlightMode::Docked
            || (from_commander && self.current_dock_context().is_none())
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            return Err(StepError::InvalidMode);
        }
        let data = self.station_data.as_ref().ok_or(StepError::InvalidMode)?;
        let start = self
            .launch_at_berth(data, self.current_dock_context())
            .map_err(|_| StepError::UnsafeLaunch)?;
        let mut next = self.state;
        next.position = start.position;
        next.orientation = start.orientation;
        next.speed = start.speed;
        next.mode = FlightMode::Launching;
        next.motion_refusal = None;
        let launch_pose =
            flight_pose(next.position, next.orientation).ok_or(StepError::UnsafeLaunch)?;
        if !self.traffic_motion_clear(launch_pose, launch_pose) {
            return Err(StepError::UnsafeLaunch);
        }
        let mut navigation = self.navigation;
        if let Some(state) = &mut navigation {
            state.launch().map_err(|_| StepError::TickOverflow)?;
        }
        let mission_epoch = self
            .freight_session
            .as_ref()
            .map(mission::FreightSession::launch_epoch)
            .transpose()
            .map_err(|_| StepError::TickOverflow)?;
        let mule_renas = self
            .prepare_renas_mule(next.mode, navigation)
            .map_err(|_| StepError::UnsafeLaunch)?;
        if let Some(actor) = &mule_renas {
            self.validate_renas_mule_launch(actor, launch_pose)?;
        }
        let ecm = self
            .ecm
            .prepare_launch(self, navigation)
            .map_err(|_| StepError::TickOverflow)?;
        let naval_growth = self
            .modular
            .naval_launch_growth(self.current_dock_context());
        self.check_ecm_command_capacity(&ecm, navigation, naval_growth.unwrap_or(0))
            .map_err(|_| StepError::TickOverflow)?;
        if let Some(account) = &mut self.commander_account {
            account.record_departure_legality();
        }
        if naval_growth.is_some() {
            self.modular.record_naval_launch(expected_tick);
        }
        self.pell_rotation(self.state.orientation, next.orientation);
        self.rescue_motion = None;
        self.state = next;
        self.navigation = navigation;
        self.ecm = ecm;
        self.missiles.berth();
        self.mule_renas = mule_renas;
        self.defensive_launched();
        if let Some((session, epoch)) = self.freight_session.as_mut().zip(mission_epoch) {
            session.publish_launch(epoch);
        }
        Ok(())
    }

    /// Advance exactly one 1/60-second tick. Errors leave World unchanged.
    /// A motion refusal is an accepted safe stop at the last clear pose,
    /// reported through Snapshot.motion_refusal; damage/contact-response parity is pending.
    /// Rotation is local yaw, then pitch, then roll; translation uses the new pose/speed.
    /// Brake overrides throttle and uses the same reference deceleration magnitude.
    pub fn step(&mut self, input: FlightInput) -> Result<(), StepError> {
        if self.is_paused() {
            return Err(StepError::Paused);
        }
        if self.commander_account.as_ref().is_some_and(|a| {
            let pending_loss_revisions = u64::from(self.cold_chain.active())
                + u64::from(self.seeds.active())
                + u64::from(self.repair_loop.active())
                + u64::from(self.field_relief.active())
                + u64::from(self.record_recovery.reserved())
                + u64::from(self.c08.active_tonnes());
            a.revision().checked_add(pending_loss_revisions).is_none()
        }) {
            return Err(StepError::TickOverflow);
        }
        input.validate()?;
        if let Some(result) = self.controlled_hull_step(input) {
            return result;
        }
        let defensive_before = self.defensive_before_step();
        let utility_start = self.enron_sample();
        let isolation_start = self.isolation_sample();
        let previous_targeting = self.targeting.clone();
        let previous_docking = self.auto_docking;
        let occupied_motion = self.occupied_motion_opening();
        let outlook = self.outlook_opening();
        let survey = self.survey_opening();
        let clock = self.glass_clock_opening();
        let face = self.glass_open();
        let input = self.flight_computer_input(input);
        let input = if self.emp.electrical_disabled() {
            FlightInput::default()
        } else {
            input
        };
        let opening_receiver = self.charter_exposure_endpoint();
        let result = self.step_flight(input);
        if result.is_err() {
            self.targeting = previous_targeting;
            self.auto_docking = previous_docking;
        } else {
            self.advance_feeders(isolation_start);
            self.advance_enron(utility_start);
            self.occupied_salvage.before_motion = occupied_motion;
            if self.state.mode != FlightMode::Flight || self.state.motion_refusal.is_some() {
                self.cancel_targeting();
                self.cancel_auto_docking();
            }
            // A stop releases guidance and returns temporarily selected equipment on
            // the accepted tick, including when no further flight input follows.
            self.admit_mined_ore();
            self.admit_charter_site();
            self.advance_selected_work();
            self.advance_charter_exposure(opening_receiver, input);
            self.advance_defensive(defensive_before);
            self.advance_outlook(outlook);
            self.advance_survey(survey);
            self.advance_glass_clock(clock);
            self.advance_glass(face, input);
            self.advance_escort();
        }
        result
    }

    fn step_flight(&mut self, input: FlightInput) -> Result<(), StepError> {
        if self.combat_snapshot().is_some_and(|s| s.player.destroyed) {
            return Err(StepError::InvalidMode);
        }
        if !self.combat.can_advance(self.state.mode) {
            return Err(StepError::TickOverflow);
        }
        let mut next = self.state;
        next.tick = next.tick.checked_add(1).ok_or(StepError::TickOverflow)?;
        next.motion_refusal = None;
        if next.mode == FlightMode::Docked {
            return self.publish_step(next, None);
        }
        let hull = self.flight_dynamics();
        let (max_speed, acceleration, pitch_rate, yaw_rate, roll_rate) = hull.flight_rates();
        if !(0.0..=max_speed).contains(&self.state.speed) {
            return Err(StepError::NonFiniteState);
        }

        let yaw = axis_rotation(1, input.yaw * yaw_rate * FIXED_DELTA_SECONDS);
        let pitch = axis_rotation(0, -input.pitch * pitch_rate * FIXED_DELTA_SECONDS);
        let roll = axis_rotation(2, input.roll * roll_rate * FIXED_DELTA_SECONDS);
        next.orientation = normalize(multiply(
            multiply(multiply(next.orientation, yaw), pitch),
            roll,
        ))
        .ok_or(StepError::NonFiniteState)?;

        let throttle = if input.brake { -1.0 } else { input.throttle };
        next.speed =
            (next.speed + throttle * acceleration * FIXED_DELTA_SECONDS).clamp(0.0, max_speed);
        let forward = forward(next.orientation);
        let distance_scale = if self.station_data.is_some() {
            DISTANCE_PER_SPEED_UNIT
        } else {
            1.0
        };
        for (position, direction) in next.position.iter_mut().zip(forward) {
            *position += direction * next.speed * FIXED_DELTA_SECONDS * distance_scale;
        }
        if !next.speed.is_finite() || next.position.iter().any(|value| !value.is_finite()) {
            return Err(StepError::NonFiniteState);
        }
        if self.celestial_blocks_motion(next.position) {
            return self.publish_motion_refusal(
                next.tick,
                input,
                self.state.mode,
                MotionRefusal::CelestialContact,
                solar::StopKind::Celestial,
            );
        }
        let Some(data) = &self.station_data else {
            return self.publish_step(next, Some(solar::Motion::Active(input)));
        };
        let before = flight_pose(self.state.position, self.state.orientation)
            .ok_or(StepError::NonFiniteState)?;
        let after =
            flight_pose(next.position, next.orientation).ok_or(StepError::NonFiniteState)?;
        let angular_travel = f64::from(
            input.pitch.abs() * pitch_rate
                + input.yaw.abs() * yaw_rate
                + input.roll.abs() * roll_rate,
        ) * f64::from(FIXED_DELTA_SECONDS);
        if let Some((reason, kind)) =
            self.actor_motion_refusal(data, next.tick, before, after, angular_travel)
        {
            return self.publish_motion_refusal(next.tick, input, self.state.mode, reason, kind);
        }
        let roll_speed = input.roll * roll_rate;
        let contact = data
            .station_contact(
                self.current_utility_present(),
                before,
                after,
                f64::from(next.speed * DISTANCE_PER_SPEED_UNIT),
                f64::from(roll_speed),
                angular_travel,
            )
            .map_err(|_| StepError::InvalidMode)?;
        self.publish_station_contact(next, input, roll_speed, angular_travel, contact)
    }

    fn actor_motion_refusal(
        &self,
        data: &OriginalStationData,
        tick: u64,
        before: RigidPose,
        after: RigidPose,
        angular_travel: f64,
    ) -> Option<(MotionRefusal, solar::StopKind)> {
        use solar::StopKind;
        if !self.traffic_and_renas_mule_motion_clear(before, after, angular_travel) {
            let kind = if self.traffic_motion_clear(before, after) {
                StopKind::Mule
            } else {
                StopKind::Traffic
            };
            return Some((MotionRefusal::NpcContact, kind));
        }
        if self.glass_blocks_motion(None, data, before, after, angular_travel)
            || self.navigation.is_some_and(|nav| {
                self.induction_actor_blocks_motion(
                    nav.snapshot(0).system,
                    tick,
                    data,
                    before,
                    after,
                    angular_travel,
                )
            })
        {
            return Some((MotionRefusal::NpcContact, StopKind::Ark));
        }
        if !self.mining_motion_clear(before, after, angular_travel) {
            return Some((MotionRefusal::AsteroidContact, StopKind::Asteroid));
        }
        if self
            .charter_fixtures()
            .into_iter()
            .flatten()
            .any(|fixture| !fixture.motion_clear(data, before, after, angular_travel))
        {
            return Some((
                MotionRefusal::CharterFixtureContact,
                StopKind::CharterFixture,
            ));
        }
        if let Some(owner) = self.combat_identity()
            && !self.recorder_motion_clear(owner.system, tick, data, before, after, angular_travel)
        {
            return Some((MotionRefusal::NpcContact, StopKind::RecoveryActor));
        }
        if self.combat_identity().is_some_and(|owner| {
            !self.contract_sweep_clear(
                data,
                owner.system,
                self.state.tick,
                before,
                after,
                angular_travel,
            )
        }) {
            return Some((MotionRefusal::NpcContact, StopKind::ContractFixture));
        }
        None
    }

    fn publish_motion_refusal(
        &mut self,
        tick: u64,
        input: FlightInput,
        mode: FlightMode,
        reason: MotionRefusal,
        kind: solar::StopKind,
    ) -> Result<(), StepError> {
        let mut stopped = self.state;
        stopped.tick = tick;
        stopped.speed = 0.0;
        stopped.mode = mode;
        stopped.motion_refusal = Some(reason);
        self.publish_step(stopped, Some(solar::Motion::Stopped { input, kind }))
    }

    fn publish_station_contact(
        &mut self,
        mut next: Snapshot,
        input: FlightInput,
        roll_speed: f32,
        angular_travel: f64,
        contact: StationContact,
    ) -> Result<(), StepError> {
        let active_motion = Some(solar::Motion::Active(input));
        match contact {
            StationContact::Enter(origin) => {
                let sweep =
                    remote_utility::Sweep::capture(self.state, next, roll_speed, angular_travel);
                next.mode = FlightMode::Docked;
                next.speed = 0.0;
                self.publish_station_step(next, active_motion, Some((origin, sweep)))
            }
            StationContact::Obstruction => self.publish_motion_refusal(
                next.tick,
                input,
                FlightMode::Flight,
                MotionRefusal::StationContact,
                solar::StopKind::Station,
            ),
            StationContact::UnsafeEntry => self.publish_motion_refusal(
                next.tick,
                input,
                FlightMode::Flight,
                MotionRefusal::EntryConditions,
                solar::StopKind::Entry,
            ),
            StationContact::Clear => {
                next.mode = FlightMode::Flight;
                self.publish_step(next, active_motion)
            }
        }
    }

    fn celestial_blocks_motion(&self, position: [f32; 3]) -> bool {
        if let Some(scene) = self.celestial_snapshot() {
            let hull_radius = self
                .station_data
                .as_ref()
                .map_or(0.0, |data| data.player_radius());
            scene.blocks_motion(self.state.position, position, hull_radius)
        } else {
            false
        }
    }

    fn publish_step(
        &mut self,
        next: Snapshot,
        motion: Option<solar::Motion>,
    ) -> Result<(), StepError> {
        self.publish_station_step(next, motion, None)
    }
    fn prepare_station_navigation(
        &self,
        next: &mut Snapshot,
        entry: bool,
        origin: Option<DockOrigin>,
    ) -> Result<StationNavigation, StepError> {
        let Some(source) = self.navigation else {
            return Ok(StationNavigation::default());
        };
        let mut state = source;
        let account = self
            .commander_account
            .as_ref()
            .ok_or(StepError::NonFiniteState)?;
        if !Self::has_bound_drive(state, account) {
            return Err(StepError::NonFiniteState);
        }
        // Fitting is station-only. The pending binding is checked when opened, on
        // Continue, and once more before arrival; do not replay the ledger every tick.
        let fitted_drive = if state
            .snapshot(0)
            .travel
            .is_some_and(|travel| travel.remaining_ticks == 1)
            && !entry
        {
            self.modular
                .ledger(self, account)
                .map_err(|_| StepError::NonFiniteState)?
                .drive()
        } else {
            None
        };
        let planned_debit = state
            .step_at_station(origin, next.tick, account.fuel_tenths(), fitted_drive)
            .map_err(|_| StepError::NonFiniteState)?;
        let mission_epoch = if entry || planned_debit.is_some() {
            self.freight_session
                .as_ref()
                .map(|session| session.next_epoch())
                .transpose()
                .map_err(|_| StepError::TickOverflow)?
        } else {
            None
        };
        let completed_leg = if let Some(debit) = planned_debit {
            let grade = self
                .modular
                .ledger(self, account)
                .map_err(|_| StepError::NonFiniteState)?
                .navigation_grade();
            if !self.jump_journal.has_room() {
                return Err(StepError::TickOverflow);
            }
            let leg = CompletedJump::arrived(
                source,
                state,
                debit,
                next.tick,
                (grade, fitted_drive.ok_or(StepError::NonFiniteState)?.1),
                account
                    .revision()
                    .checked_add(1)
                    .ok_or(StepError::TickOverflow)?,
                self.combat
                    .physical_tick()
                    .checked_add(1)
                    .ok_or(StepError::TickOverflow)?,
            );
            // Arrival places the station 16000 units ahead in its local frame.
            // A separate physical entry earns the dock.
            next.position = [0.0, 0.0, 16000.0];
            next.orientation = [0.0, 1.0, 0.0, 0.0];
            next.mode = FlightMode::Flight;
            next.motion_refusal = None;
            Some(leg)
        } else {
            None
        };
        Ok(StationNavigation {
            navigation: Some(state),
            mission_epoch,
            planned_debit,
            completed_leg,
        })
    }

    fn prepare_utility_birth(
        &self,
        next: Snapshot,
        navigation: Option<NavigationState>,
        arrived: bool,
        prepared: &missiles::PreparedStep,
    ) -> Result<Option<field_relief::Birth>, StepError> {
        let Some(nav) = navigation.map(|state| state.snapshot(0)).filter(|nav| {
            arrived
                && nav.system == SystemId::MAMANAR
                && self.utility_energy_at(self.combat.physical_tick()) > 0
        }) else {
            return Ok(self.utility_birth);
        };
        let data = self
            .station_data
            .as_ref()
            .ok_or(StepError::NonFiniteState)?;
        let anchor = next.station.ok_or(StepError::NonFiniteState)?.pose.position;
        let system = self
            .navigation_catalogue
            .as_ref()
            .ok_or(StepError::NonFiniteState)?
            .system(nav.system)
            .map_err(|_| StepError::NonFiniteState)?;
        let sky = crate::celestial::scene(system, nav.visit, next.tick, anchor);
        let [x, y, z] = next.position.map(f64::from);
        if !data
            .accepts_utility_population(
                anchor,
                sky,
                crate::docking::Vec3::new(x, y, z),
                prepared.traffic.snapshot(nav.system),
            )
            .map_err(|_| StepError::NonFiniteState)?
        {
            return Err(StepError::NonFiniteState);
        }
        if self.utility_birth.is_some() {
            return Ok(self.utility_birth);
        }
        Ok(Some(field_relief::Birth::admitted(
            self.commander_id().ok_or(StepError::NonFiniteState)?.seed(),
            nav.visit,
            next.tick,
            prepared.combat.physical_tick(),
        )))
    }

    fn prepare_station_traffic(
        &self,
        next: Snapshot,
        navigation: Option<NavigationState>,
        prepared: &mut missiles::PreparedStep,
        allow_npc_fire: bool,
    ) -> Result<
        Option<(
            crate::traffic::State,
            crate::station_services::StationMarkets,
        )>,
        StepError,
    > {
        let result = self.prepare_traffic_step(next, navigation, prepared, allow_npc_fire)?;
        if let Some((traffic, _)) = &result {
            prepared.traffic = traffic.clone();
            for hit in traffic
                .player_hits()
                .iter()
                .skip(self.traffic.player_hits().len())
            {
                prepared
                    .combat
                    .apply_bound_player_damage(&mut prepared.pulse, hit.front, 1500);
            }
        }
        self.clear_missing_missile_lock(
            &mut prepared.missiles,
            &prepared.traffic,
            prepared.practice,
            prepared.pulse.alive(),
        );
        Ok(result)
    }

    fn prepare_station_solar_account(
        &self,
        gained_fuel: u16,
        planned_debit: Option<u16>,
    ) -> Result<Option<CommanderAccount>, StepError> {
        if gained_fuel == 0 {
            return Ok(None);
        }
        if planned_debit.is_some() {
            return Err(StepError::NonFiniteState);
        }
        self.commander_account
            .as_ref()
            .ok_or(StepError::NonFiniteState)?
            .prepare_solar_fuel(gained_fuel)
            .map(Some)
            .map_err(|_| StepError::NonFiniteState)
    }

    fn publish_station_step(
        &mut self,
        next: Snapshot,
        motion: Option<solar::Motion>,
        entry_contact: Option<(crate::navigation::DockOrigin, remote_utility::Sweep)>,
    ) -> Result<(), StepError> {
        self.try_station_step(next, motion, entry_contact, true)
    }

    fn try_station_step(
        &mut self,
        opening: Snapshot,
        motion: Option<solar::Motion>,
        entry_contact: Option<(crate::navigation::DockOrigin, remote_utility::Sweep)>,
        allow_npc_fire: bool,
    ) -> Result<(), StepError> {
        let mut next = opening;
        let recorder_start = self.recorder_sample(false);
        let flight_reception_start = self.flight_reception_start();
        let entry = next.mode == FlightMode::Docked && self.state.mode != FlightMode::Docked;
        let StationNavigation {
            navigation,
            mission_epoch,
            planned_debit,
            completed_leg,
        } = self.prepare_station_navigation(
            &mut next,
            entry,
            entry_contact.map(|(origin, _)| origin),
        )?;
        let previous_mining_system = self.combat_identity().map(|o| o.system);
        let mining = match (self.combat_identity(), navigation) {
            (Some(source), Some(nav)) => {
                self.mining
                    .prepare_departure(source, nav.snapshot(0).system, next.tick)
            }
            _ => self.mining.clone(),
        };
        let mut prepared = self.prepare_missile_step(next, navigation, &self.traffic)?;
        let mut traffic =
            self.prepare_station_traffic(next, navigation, &mut prepared, allow_npc_fire)?;
        let cancelled_ecm_jump = entry
            && self
                .navigation
                .is_some_and(|n| n.snapshot(0).travel.is_some())
            && self.fitted_ecm().is_some();
        let ecm_launch_admitted = self.state.mode == FlightMode::Launching
            && next.mode == FlightMode::Flight
            && self.fitted_ecm().is_some();
        let damage = self.damage.step(
            self.state.mode,
            next.mode,
            prepared.combat.physical_tick(),
            cancelled_ecm_jump,
            ecm_launch_admitted,
        )?;
        let emp = self.emp.prepare_step(
            self,
            emp::Frame {
                next,
                navigation,
                traffic: &prepared.traffic,
                missiles: &prepared.missiles,
                pulse: prepared.pulse,
                combat: prepared.combat,
            },
        )?;
        prepared.traffic = emp.traffic.clone();
        prepared.pulse = emp.pulse;
        prepared.combat = emp.combat;
        let (solar, gained_fuel) = self
            .solar
            .prepare(
                self,
                next,
                navigation,
                prepared.combat.physical_tick(),
                motion,
                prepared.pulse.alive(),
            )
            .map_err(|_| StepError::TickOverflow)?;
        if solar.fatal_clock() == Some(prepared.combat.physical_tick()) {
            prepared.pulse.damage_energy(u16::MAX);
            self.clear_missing_missile_lock(
                &mut prepared.missiles,
                &prepared.traffic,
                prepared.practice,
                false,
            );
        }
        let solar_account = self.prepare_station_solar_account(gained_fuel, planned_debit)?;
        if let Some((traffic, _)) = &mut traffic {
            *traffic = prepared.traffic.clone();
        }
        let utility_birth =
            self.prepare_utility_birth(next, navigation, completed_leg.is_some(), &prepared)?;
        let navigation_trade =
            self.prepare_navigation_trade_step(navigation, planned_debit, next.tick)?;
        if (entry && !self.modular.has_berth_room())
            || (entry_contact.is_some_and(|(origin, _)| {
                origin == crate::navigation::DockOrigin::RemoteUtilityEntry
            }) && !self.utility_berths.has_room())
        {
            return Err(StepError::TickOverflow);
        }
        let ecm = self
            .ecm
            .prepare_step(
                self,
                next,
                navigation,
                prepared.combat.physical_tick(),
                motion,
            )
            .map_err(|_| StepError::TickOverflow)?;
        if let (Some(practice), Some(nav), Some(data)) =
            (&mut prepared.practice, navigation, &self.station_data)
        {
            practice.after_step(
                self.state.mode,
                next,
                nav,
                data,
                !self.defensive.beacons_live(),
            );
        }
        // Launch increments the visit before this step. The local warrant scene
        // only becomes active when the ship finishes the launch.
        let previous_route = self
            .navigation
            .filter(|_| self.state.mode != FlightMode::Launching)
            .map(|n| n.snapshot(0));
        let next_route = navigation.map(|n| n.snapshot(0));
        let warrant_growth = self
            .warrant
            .step_growth(previous_route, next_route, next, motion);
        let capacity = |warrant_growth| {
            self.check_step_combat_capacity(
                (next, warrant_growth),
                navigation,
                &prepared,
                traffic.as_ref(),
                (&damage, &mining, &emp.state, &ecm),
                navigation_trade.as_ref(),
            )
        };
        if capacity(warrant_growth).is_ok() {
            self.warrant
                .step(previous_route, next_route, next, motion)
                .map_err(|_| StepError::NonFiniteState)?;
        } else if allow_npc_fire
            && prepared.traffic.added_beams_since(&self.traffic)
            && self.navigation.is_some_and(|nav| {
                self.damage
                    .validate_resources(self, nav.dock_sequence())
                    .is_ok()
            })
        {
            // Like the shot-count limit, the byte limit can prevent automatic
            // fire. Discard the entire unpublished candidate (including damage)
            // and check the same tick once more without new NPC beams.
            return self.try_station_step(opening, motion, entry_contact, false);
        } else if warrant_growth > 0 {
            // Ordinary flight may continue after the warrant recorder runs out of space.
            // The missed tick ends this sighting. Earlier witness history stays intact.
            capacity(0).map_err(|_| StepError::TickOverflow)?;
        } else {
            return Err(StepError::TickOverflow);
        }
        self.commit_station_account(planned_debit, solar_account, completed_leg)?;
        // No fallible operation follows the first account mutation.
        if let Some((_, markets)) = traffic {
            self.station_markets = Some(markets);
        }
        if let Some(navigation_trade) = navigation_trade {
            self.navigation_trade = navigation_trade;
        }
        self.utility_birth = utility_birth;
        self.traffic = prepared.traffic;
        self.missiles = prepared.missiles;
        self.combat = prepared.combat;
        self.pulse = prepared.pulse;
        self.damage = damage;
        self.solar = solar;
        let released_emp = emp.state.release_count() != self.emp.release_count();
        self.emp = emp.state;
        self.ecm = ecm;
        if let (Some(source), Some(nav)) = (previous_mining_system, navigation) {
            self.observe_extraction_departure(source, nav.snapshot(0).system, next.tick);
        }
        self.mining = mining;
        self.practice = prepared.practice;
        if let Some(account) = &mut self.commander_account {
            account.apply_ordinary_legal(prepared.legal);
        }
        if entry && self.medusa_preview_fit.is_some() {
            // Docked preview has no flight body. Do not save a pose inside station geometry.
            next.position = [0.0; 3];
            next.orientation = [0.0, 0.0, 0.0, 1.0];
        }
        if let Some(s) = self.extraction.as_mut() {
            s.observe_rotation(self.state.orientation, next.orientation);
        }
        self.pell_rotation(self.state.orientation, next.orientation);
        self.rescue_motion = self.station_rescue_motion(next, motion, completed_leg.is_some());
        self.state = next;
        self.navigation = navigation;
        if released_emp {
            self.defensive_failure(DefensiveFailure::Discharge);
        }
        if let Some(hit) = self.combat.last_impact().filter(|h| h.tick == next.tick) {
            self.defensive_ordinary_impact(hit);
        }
        self.finish_station_berth(navigation, entry, completed_leg.is_some(), entry_contact);
        self.refresh_deferred_renas_mule();
        self.observe_clinic();
        self.observe_repair_loan_loss();
        self.observe_relief_carrier_loss();
        self.observe_recorder_loss();
        self.observe_recorder(recorder_start, motion);
        self.observe_c08_clinic();
        if !self.wayfarer_ark_destroyed() {
            self.observe_enlirin_ark();
            self.advance_ark_drive();
            self.advance_ark_opening();
            self.advance_ark_motion();
            self.try_ark_arrival();
            self.advance_ark_berth();
            self.try_ark_fuel_purchase();
            self.try_ark_relaunch();
            self.advance_ark_egress();
        }
        self.observe_cevilis_custodian();
        if !self.wayfarer_launch_lost() {
            self.sample_cevilis_recorder(motion);
            self.advance_rescue_flight();
        }
        self.observe_flight_reception(flight_reception_start);
        self.observe_extraction_hull_loss(next.tick);
        self.observe_pell_hull_loss();
        self.observe_programmer_loss();
        if let Some((session, epoch)) = self.freight_session.as_mut().zip(mission_epoch) {
            session.rebind_dock(navigation.and_then(NavigationState::dock), epoch);
        }
        Ok(())
    }
    fn commit_station_account(
        &mut self,
        planned_debit: Option<u16>,
        solar_account: Option<CommanderAccount>,
        completed_leg: Option<CompletedJump>,
    ) -> Result<(), StepError> {
        if let Some(debit) = planned_debit {
            self.commander_account
                .as_mut()
                .ok_or(StepError::NonFiniteState)?
                .debit_fuel(debit)
                .map_err(|_| StepError::NonFiniteState)?;
        }
        if let Some(account) = solar_account {
            self.commander_account = Some(account);
        }
        // The receipt and the existing navigation, dock and wallet changes publish together.
        if let Some(leg) = completed_leg {
            self.jump_journal.append(leg);
            if self
                .jump_journal
                .crossings()
                .last()
                .is_some_and(|(_, _, revision, _)| {
                    self.commander_account
                        .as_ref()
                        .is_some_and(|a| a.revision() == revision)
                })
            {
                self.commander_account
                    .as_mut()
                    .ok_or(StepError::NonFiniteState)?
                    .restore_galactic_tank();
            }
        }
        Ok(())
    }

    fn station_rescue_motion(
        &self,
        next: Snapshot,
        motion: Option<solar::Motion>,
        arrived: bool,
    ) -> Option<(u64, f64)> {
        match motion {
            Some(solar::Motion::Active(input))
                if next.motion_refusal.is_none()
                    && self.state.mode == FlightMode::Flight
                    && next.mode == FlightMode::Flight
                    && !arrived =>
            {
                let (_, _, pitch, yaw, roll) = self.flight_dynamics().flight_rates();
                Some((
                    next.tick,
                    f64::from(
                        input.pitch.abs() * pitch + input.yaw.abs() * yaw + input.roll.abs() * roll,
                    ),
                ))
            }
            _ => None,
        }
    }

    fn finish_station_berth(
        &mut self,
        navigation: Option<NavigationState>,
        entry: bool,
        arrived: bool,
        entry_contact: Option<(DockOrigin, remote_utility::Sweep)>,
    ) {
        if entry && let Some(dock) = navigation.and_then(NavigationState::dock) {
            if let Some((DockOrigin::RemoteUtilityEntry, sweep)) = entry_contact {
                self.utility_berths.record(dock, sweep);
            }
            self.modular.record_berth(dock);
        }
        if entry || arrived {
            self.reconcile_navigation_route(entry);
        }
    }
}

#[derive(Default)]
struct StationNavigation {
    navigation: Option<NavigationState>,
    mission_epoch: Option<u64>,
    planned_debit: Option<u16>,
    completed_leg: Option<CompletedJump>,
}

fn axis_rotation(axis: usize, angle: f32) -> [f32; 4] {
    let (sin, cos) = (angle * 0.5).sin_cos();
    let mut quaternion = [0.0, 0.0, 0.0, cos];
    quaternion[axis] = sin;
    quaternion
}

fn multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn normalize(quaternion: [f32; 4]) -> Option<[f32; 4]> {
    let squared_length: f32 = quaternion.iter().map(|value| value * value).sum();
    if !squared_length.is_finite() || squared_length <= f32::MIN_POSITIVE {
        return None;
    }
    let inverse_length = squared_length.sqrt().recip();
    let result = quaternion.map(|value| value * inverse_length);
    result
        .iter()
        .all(|value| value.is_finite())
        .then_some(result)
}

fn forward([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn starts_stationary_facing_positive_z() {
        let mut world = World::new();
        let initial = world.snapshot();
        assert_eq!(initial.position, [0.0, 0.0, -600.0]);
        assert_eq!(initial.orientation, [0.0, 0.0, 0.0, 1.0]);
        world.step(FlightInput::default()).unwrap();
        assert_eq!(world.snapshot().position, initial.position);
        assert_eq!(world.snapshot().tick, 1);
    }

    #[test]
    fn invalid_controls_reject_the_whole_step_without_mutation() {
        let mut world = World::new();
        world
            .step(FlightInput {
                throttle: 1.0,
                ..FlightInput::default()
            })
            .unwrap();
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.01, -1.01] {
            for field in 0..4 {
                let mut input = FlightInput::default();
                match field {
                    0 => input.pitch = invalid,
                    1 => input.yaw = invalid,
                    2 => input.roll = invalid,
                    _ => input.throttle = invalid,
                }
                let before = world.snapshot();
                let expected = if invalid.is_finite() {
                    StepError::InputOutOfRange
                } else {
                    StepError::NonFiniteInput
                };
                assert_eq!(world.step(input), Err(expected));
                assert_eq!(world.snapshot(), before);
            }
        }
    }

    #[test]
    fn repeated_input_trace_is_deterministic() {
        let mut first = World::new();
        let mut second = World::new();
        for tick in 0..3600 {
            let input = FlightInput {
                pitch: if tick % 120 < 60 { 0.5 } else { -0.5 },
                yaw: 0.25,
                roll: -0.75,
                throttle: 0.8,
                brake: tick % 180 > 150,
            };
            first.step(input).unwrap();
            second.step(input).unwrap();
            assert_eq!(first.snapshot(), second.snapshot());
        }
    }

    #[test]
    fn combined_rotation_stays_normalized_and_finite() {
        let mut world = World::new();
        for _ in 0..10000 {
            world
                .step(FlightInput {
                    pitch: 1.0,
                    yaw: -1.0,
                    roll: 1.0,
                    throttle: 1.0,
                    brake: false,
                })
                .unwrap();
            let snapshot = world.snapshot();
            let norm: f32 = snapshot.orientation.iter().map(|v| v * v).sum();
            close(norm, 1.0, 0.000002);
            assert!(snapshot.position.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn reference_acceleration_reaches_bounded_speed_and_idle_coasts() {
        let mut world = World::new();
        let accelerate = FlightInput {
            throttle: 1.0,
            ..FlightInput::default()
        };
        for _ in 0..60 {
            world.step(accelerate).unwrap();
        }
        close(world.snapshot().speed, 9.1, 0.00002);
        assert_eq!(world.snapshot().position[0], 0.0);
        assert_eq!(world.snapshot().position[1], 0.0);
        assert!(world.snapshot().position[2] > -600.0);
        for _ in 0..600 {
            world.step(accelerate).unwrap();
        }
        close(world.snapshot().speed, 34.3, 0.00001);
        let cruising = world.snapshot();
        world.step(FlightInput::default()).unwrap();
        assert_eq!(world.snapshot().speed, cruising.speed);
        assert!(world.snapshot().position[2] > cruising.position[2]);
    }

    #[test]
    fn brake_overrides_throttle_stops_and_cannot_reverse() {
        let mut world = World::new();
        for _ in 0..120 {
            world
                .step(FlightInput {
                    throttle: 1.0,
                    ..FlightInput::default()
                })
                .unwrap();
        }
        let before = world.snapshot().speed;
        let brake = FlightInput {
            throttle: 1.0,
            brake: true,
            ..FlightInput::default()
        };
        world.step(brake).unwrap();
        close(world.snapshot().speed, before - 9.1 / 60.0, 0.00001);
        for _ in 0..300 {
            world.step(brake).unwrap();
        }
        assert_eq!(world.snapshot().speed, 0.0);
        let stopped = world.snapshot().position;
        world.step(brake).unwrap();
        assert_eq!(world.snapshot().position, stopped);
        world
            .step(FlightInput {
                throttle: -1.0,
                ..FlightInput::default()
            })
            .unwrap();
        assert_eq!(world.snapshot().speed, 0.0);
    }

    #[test]
    fn local_pitch_and_yaw_steer_forward_with_declared_signs() {
        let mut pitch = World::new();
        let mut yaw = World::new();
        for _ in 0..60 {
            pitch
                .step(FlightInput {
                    pitch: 1.0,
                    throttle: 1.0,
                    ..FlightInput::default()
                })
                .unwrap();
            yaw.step(FlightInput {
                yaw: 1.0,
                throttle: 1.0,
                ..FlightInput::default()
            })
            .unwrap();
        }
        assert!(pitch.snapshot().position[1] > 0.0);
        assert!(yaw.snapshot().position[0] > 0.0);
        assert_eq!(pitch.snapshot().position[0], 0.0);
        assert_eq!(yaw.snapshot().position[1], 0.0);
        close(
            pitch.snapshot().orientation[0],
            -(0.7_f32 / 2.0).sin(),
            0.000002,
        );
        close(
            yaw.snapshot().orientation[1],
            (0.65_f32 / 2.0).sin(),
            0.000002,
        );
    }

    #[test]
    fn overflow_or_nonfinite_candidate_does_not_publish() {
        let mut world = World::new();
        world.state.tick = u64::MAX;
        let before = world.snapshot();
        assert_eq!(
            world.step(FlightInput::default()),
            Err(StepError::TickOverflow)
        );
        assert_eq!(world.snapshot(), before);
        world.state.tick = 0;
        world.state.orientation = [0.0; 4];
        let before = world.snapshot();
        assert_eq!(
            world.step(FlightInput::default()),
            Err(StepError::NonFiniteState)
        );
        assert_eq!(world.snapshot(), before);
    }
}
