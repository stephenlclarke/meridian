use super::{
    CommanderAccount, DISTANCE_PER_SPEED_UNIT, FIXED_DELTA_SECONDS, FlightMode, MAX_SPEED,
    MotionRefusal, NavigationState, OriginalNavigation, OriginalStationData, Snapshot, World,
    combat, flight_reception, missiles, mission, navigation_trade, practice, weapons,
};
#[cfg(test)]
use super::{
    FlightInput, MissionError, MissionSnapshot, ServiceSnapshot, StationNpc, StepError, SystemId,
};
use crate::freight::g02::SavedDomainSummary;
use crate::save::{
    MAX_COMBAT_HISTORY_BYTES, MAX_ESCORT_HISTORY_BYTES, MAX_MISSION_HISTORY_BYTES, MAX_SAVE_BYTES,
    MAX_SAVE_FILE_BYTES, MAX_SOLAR_HISTORY_BYTES, Mission, MissionBudget, Reader, SAVE_VERSION,
    SaveError, Writer, checksum,
};
use crate::station_services::{SavedServiceSummary, StationMarkets};

const INDUCTION_EXCHANGE: &[u8; 8] = b"MERIND21";
const INDUCTION_UTILITY: &[u8; 8] = b"MERIND20";
const INDUCTION_RESCUE_FLIGHT: &[u8; 8] = b"MERIND19";
const INDUCTION_RESCUE: &[u8; 8] = b"MERIND18";
const INDUCTION_RECORDER: &[u8; 8] = b"MERIND17";
const INDUCTION_CREW_LOG: &[u8; 8] = b"MERIND16";
const INDUCTION_ARK_ONWARD: &[u8; 8] = b"MERIND15";
const INDUCTION_ARK_EGRESS: &[u8; 8] = b"MERIND14";
const INDUCTION_ARK_RELAUNCH: &[u8; 8] = b"MERIND13";
const INDUCTION_ARK_FUEL: &[u8; 8] = b"MERIND12";
const INDUCTION_ARK_BERTH: &[u8; 8] = b"MERIND11";
const INDUCTION_ARK_ARRIVAL: &[u8; 8] = b"MERIND10";
const INDUCTION_ARK_MOTION: &[u8; 8] = b"MERIND09";
const INDUCTION_ARK_OPENING: &[u8; 8] = b"MERIND08";
const INDUCTION_ARK_CHARGE: &[u8; 8] = b"MERIND07";
const INDUCTION_ARK_BODY: &[u8; 8] = b"MERIND06";
const INDUCTION_ARK: &[u8; 8] = b"MERIND05";
const INDUCTION_KEY: &[u8; 8] = b"MERIND04";
const INDUCTION_CASSETTE: &[u8; 8] = b"MERIND03";
const INDUCTION_SAMPLE: &[u8; 8] = b"MERIND02";
const INDUCTION_DAMAGE: &[u8; 8] = b"MERIND22";
const INDUCTION_COMMISSION: &[u8; 8] = b"MERIND01";

// Stage order follows the original save prefixes. A later stage contains the earlier records.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum InductionStage {
    Commission,
    Sample,
    Cassette,
    SeedKey,
    Ark,
    ArkBody,
    Charge,
    Opening,
    Motion,
    Arrival,
    Berth,
    Fuel,
    Relaunch,
    Egress,
    Onward,
    CrewLog,
    Recorder,
    Rescue,
    RescueFlight,
    Utility,
    Exchange,
    Damage,
}

fn induction_stage(magic: &[u8; 8]) -> Option<InductionStage> {
    Some(match magic {
        INDUCTION_COMMISSION => InductionStage::Commission,
        INDUCTION_DAMAGE => InductionStage::Damage,
        INDUCTION_SAMPLE => InductionStage::Sample,
        INDUCTION_CASSETTE => InductionStage::Cassette,
        INDUCTION_KEY => InductionStage::SeedKey,
        INDUCTION_ARK => InductionStage::Ark,
        INDUCTION_ARK_BODY => InductionStage::ArkBody,
        INDUCTION_ARK_CHARGE => InductionStage::Charge,
        INDUCTION_ARK_OPENING => InductionStage::Opening,
        INDUCTION_ARK_MOTION => InductionStage::Motion,
        INDUCTION_ARK_ARRIVAL => InductionStage::Arrival,
        INDUCTION_ARK_BERTH => InductionStage::Berth,
        INDUCTION_ARK_FUEL => InductionStage::Fuel,
        INDUCTION_ARK_RELAUNCH => InductionStage::Relaunch,
        INDUCTION_ARK_EGRESS => InductionStage::Egress,
        INDUCTION_ARK_ONWARD => InductionStage::Onward,
        INDUCTION_CREW_LOG => InductionStage::CrewLog,
        INDUCTION_RECORDER => InductionStage::Recorder,
        INDUCTION_RESCUE => InductionStage::Rescue,
        INDUCTION_RESCUE_FLIGHT => InductionStage::RescueFlight,
        INDUCTION_EXCHANGE => InductionStage::Exchange,
        INDUCTION_UTILITY => InductionStage::Utility,
        _ => return None,
    })
}
const MAGIC: &[u8; 8] = b"MERSAVE1";
// A route is optional in v17. The exact legacy encoding is retained when no
// route exists; a distinct tag separates the additive trailer from corruption.
const AUDIT_MAGIC: &[u8; 8] = b"MERC01A1";
const PORTFOLIO_MAGIC: &[u8; 8] = b"MERCHP01";
const CLOSED_MAGIC: &[u8; 8] = b"MERC01C1";
const TRIAL_MAGIC: &[u8; 8] = b"MERC01T1";
const BENCH_MAGIC: &[u8; 8] = b"MERC01B1";
const OBSERVATION_MAGIC: &[u8; 8] = b"MERC01O1";
const DEPLOYMENT_MAGIC: &[u8; 8] = b"MERC01F1";
const CHARTER_MAGIC: &[u8; 8] = b"MERC01Q1";
const CASE_EXTENSION: &[u8; 8] = b"MC01ARC1";
const CLOCK_EXTENSION: &[u8; 8] = b"MC01CLK2";
const GLASS_EXTENSION: &[u8; 8] = b"MC010001";
const WARRANT_EXTENSION: &[u8; 8] = b"MG060001";
const DISCOVERY_EXTENSION: &[u8; 8] = b"MFLD0001";
const RECORDER_EXTENSION: &[u8; 8] = b"MSEN0001";
const RELIEF_EXTENSION: &[u8; 8] = b"MFRL0001";
const REPAIR_EXTENSION: &[u8; 8] = b"MRPR0001";
const UTILITY_HITS_EXTENSION: &[u8; 8] = b"MUHI0001";
const UTILITY_BIRTH_EXTENSION: &[u8; 8] = b"MUBR0001";
const UTILITY_BERTH_EXTENSION: &[u8; 8] = b"MUTB0001";
const SEED_EXTENSION: &[u8; 8] = b"MSED0001";
const CLINIC_EXTENSION: &[u8; 8] = b"MCLN0001";
const DEFENSIVE_V1: &[u8; 8] = b"MT030001";
const DEFENSIVE_EXTENSION: &[u8; 8] = b"MT030002";
const ROUTE_EXTENSION: &[u8; 8] = b"MRTE0001";
const ESCORT_EXTENSION: &[u8; 8] = b"MERWAY01";
const SOLAR_EXTENSION: &[u8; 8] = b"MSOL0003";
const ECM_EXTENSION: &[u8; 8] = b"MECM0002";
const ECM_FIELD_EXTENSION: &[u8; 8] = b"MECM0003";
const MINING_INTAKE_EXTENSION: &[u8; 8] = b"MINT0001";
const CONTRIBUTION_EXTENSION: &[u8; 8] = b"MG130001";
const OCCUPIED_CUT_EXTENSION: &[u8; 8] = b"MCUT0002";
const CONTENT: &[u8] = concat!(
    "meridian-world/rules/17;explicit-xyzzy/account-prefix-replay-v2/a11fe169;distinct-emp/paid-defensive-local-v1/a11fe169;navigation-computer/exact-route-journal/a11fe169;lareria-main-services/station-combat-three-v1/a11fe169;rapid-lasers-energy/shared-nine-byte-resources-v1/a11fe169;mining/native-work-pending-v2;fuel-scoops/paid-utility-v1;npc-missiles/canonical-native-ray-v3;traffic/local-paid-sh025-v2;npc-player/exact-pools-journal-v1;modular-mining/front-paid-v1/a11fe169;paid-standard-missile/pylon-nine-retained-v1/a11fe169;t04/8c23ce72936e8bdfa47978f7d7d4240171babe05c2da5ac49727d2616e38d802/a11fe169/fuel-chain-v1;t01/native-main-berth-flight-v1/a11fe169;practice-attempts/a11fe169;durable-missiles/a11fe169;ordinary-impact/a11fe169;t02/4e55aeba14211b7b064088f1248602161a53c728f5447f1bd29a3f7cec6f81d7;",
    "37ca73ed1b3f3656c42baedaf8dbaa3ee8aa3798ccf23e376c3c25ceac9bd572;",
    "65d68f37ca2ad8552d35a54550651afa86ff7f60625c401bb79c7250c4167ca9;",
    "aa8fd7b22b8881d6c4bb1017d981fe8a29907ee8243e4bfe0dfd9215a5c80883;",
    "e1e97b33550c426db1a7e90a4dcea6fe05dbd09268a964189793ba2bab96d823;",
    "31b8273c6e8fb8afd4f43b4ec029857445fffb722c3870703707fe6d4fc98dff"
)
.as_bytes();

fn compiled_content_fingerprint(content: &[u8]) -> u64 {
    let mut bytes = content.to_vec();
    for part in [
        include_bytes!("../../../../assets/legacy/sh028.physics").as_slice(),
        include_bytes!("../../../../assets/legacy/sh025.physics").as_slice(),
        include_bytes!("../../../../assets/legacy/sh028.port").as_slice(),
        include_bytes!("../../../../assets/legacy/g01.navigation").as_slice(),
        include_bytes!("../../../../assets/legacy/g01-food.markets").as_slice(),
        include_bytes!("../../../../assets/legacy/commodities.catalogue").as_slice(),
        include_bytes!("../../../../assets/legacy/g01-commodities.markets").as_slice(),
        include_bytes!("../../../../assets/legacy/sh025-cargo-bay.equipment").as_slice(),
    ] {
        bytes.extend((part.len() as u64).to_le_bytes());
        bytes.extend(part);
    }
    if content == CONTENT {
        bytes.extend(crate::traffic::CONTENT_RULES);
        bytes.extend(crate::mining::content_bytes());
    }
    checksum(&bytes)
}

/// Distinguish genuine pre-solar v17 saves from current saves independently of the trailer.
fn solar_content_fingerprint(has_history: bool) -> u64 {
    let mut bytes = compiled_content_fingerprint(CONTENT).to_le_bytes().to_vec();
    bytes.extend(b"solar-history/v3-refusals");
    bytes.push(u8::from(has_history));
    checksum(&bytes)
}
fn escort_content_fingerprint(has_solar: bool) -> u64 {
    let mut bytes = solar_content_fingerprint(has_solar).to_le_bytes().to_vec();
    bytes.extend(ESCORT_EXTENSION);
    checksum(&bytes)
}
fn ecm_content_fingerprint(base: u64, field: bool) -> u64 {
    let mut bytes = base.to_le_bytes().to_vec();
    bytes.extend(if field {
        b"stock-ecm-history/v3-local-field".as_slice()
    } else {
        b"stock-ecm-history/v2-local-flight".as_slice()
    });
    checksum(&bytes)
}

fn occupied_cut_fingerprint(base: u64) -> u64 {
    let mut bytes = base.to_le_bytes().to_vec();
    bytes.extend(b"occupied-salvage-contact/v2-motion-witness");
    checksum(&bytes)
}

/// Immutable candidate references for a joint ordinary commerce/lesson save.
/// World remains the sole live owner; these parts have no public constructor.
pub(super) struct Commerce<'a> {
    pub(super) account: Option<&'a CommanderAccount>,
    pub(super) markets: Option<&'a StationMarkets>,
    pub(super) lesson: &'a navigation_trade::State,
    pub(super) ammunition: &'a super::ammunition::State,
    pub(super) modular: &'a super::modular::State,
    pub(super) emp: &'a super::emp::State,
}
impl<'a> Commerce<'a> {
    fn current(world: &'a World) -> Self {
        Self {
            account: world.commander_account.as_ref(),
            markets: world.station_markets.as_ref(),
            lesson: &world.navigation_trade,
            ammunition: &world.ammunition,
            modular: &world.modular,
            emp: &world.emp,
        }
    }
}
const CHARTER_STAGES: [&[u8; 8]; 7] = [
    CHARTER_MAGIC,
    DEPLOYMENT_MAGIC,
    OBSERVATION_MAGIC,
    BENCH_MAGIC,
    TRIAL_MAGIC,
    AUDIT_MAGIC,
    CLOSED_MAGIC,
];
fn charter_tag(case: &super::charter_inquiry::State) -> &'static [u8; 8] {
    if case.closed.is_some() {
        CLOSED_MAGIC
    } else if case.audit.is_some() {
        AUDIT_MAGIC
    } else if case.proof.is_some() {
        TRIAL_MAGIC
    } else if !case.bench.is_empty() {
        BENCH_MAGIC
    } else if !case.measurements.is_empty() {
        OBSERVATION_MAGIC
    } else if case.deployment.is_some() {
        DEPLOYMENT_MAGIC
    } else if case.mandate.is_some() {
        CHARTER_MAGIC
    } else {
        MAGIC
    }
}
fn encode_charter(case: &super::charter_inquiry::State, w: &mut Writer) {
    if let Some(mandate) = case.mandate {
        w.bytes.extend(CHARTER_MAGIC);
        mandate.encode(w);
        if let Some(deployment) = &case.deployment {
            w.bytes.extend(DEPLOYMENT_MAGIC);
            deployment.encode(w);
            if !case.measurements.is_empty() {
                w.bytes.extend(OBSERVATION_MAGIC);
                case.measurements.encode(w);
                if !case.bench.is_empty() {
                    w.bytes.extend(BENCH_MAGIC);
                    case.bench.encode(w);
                    if let Some(proof) = &case.proof {
                        w.bytes.extend(TRIAL_MAGIC);
                        proof.encode(w);
                        if let Some(a) = case.audit {
                            w.bytes.extend(AUDIT_MAGIC);
                            a.encode(w);
                        }
                        if let Some(c) = case.closed {
                            w.bytes.extend(CLOSED_MAGIC);
                            c.encode(w);
                        }
                    }
                }
            }
        }
    }
}
fn next_tag(reader: &mut Reader<'_>) -> Result<Option<[u8; 8]>, SaveError> {
    if reader.finished() {
        Ok(None)
    } else {
        Ok(Some(reader.fixed::<8>()?))
    }
}
struct SavedLayout<'a> {
    body: &'a [u8],
    header_end: usize,
    base_end: usize,
    solar_end: usize,
    magic: [u8; 8],
    version: u16,
    charter_expected: bool,
    induction: Option<InductionStage>,
    legacy_stop: super::solar::LegacyStop,
    has_discovery: bool,
    glass_tag: Option<[u8; 8]>,
    defensive: Option<[u8; 8]>,
    cut_expected: bool,
    ecm_version: Option<bool>,
    ecm_tag: &'static [u8; 8],
    solar_expected: Option<bool>,
    escort_expected: bool,
}

struct SavedContentMarkers {
    cut_expected: bool,
    ecm_version: Option<bool>,
    ecm_tag: &'static [u8; 8],
    solar_expected: Option<bool>,
    escort_expected: bool,
}

fn decode_content_markers(fingerprint: u64) -> Result<SavedContentMarkers, SaveError> {
    let (fingerprint, cut_expected) = [
        compiled_content_fingerprint(CONTENT),
        solar_content_fingerprint(true),
        solar_content_fingerprint(false),
        escort_content_fingerprint(false),
        escort_content_fingerprint(true),
    ]
    .into_iter()
    .flat_map(|base| {
        [
            base,
            ecm_content_fingerprint(base, false),
            ecm_content_fingerprint(base, true),
        ]
    })
    .find(|&base| occupied_cut_fingerprint(base) == fingerprint)
    .map_or((fingerprint, false), |base| (base, true));
    let (fingerprint, ecm_version) = [
        compiled_content_fingerprint(CONTENT),
        solar_content_fingerprint(true),
        solar_content_fingerprint(false),
        escort_content_fingerprint(false),
        escort_content_fingerprint(true),
    ]
    .into_iter()
    .find_map(|base| {
        [false, true]
            .into_iter()
            .find(|&field| ecm_content_fingerprint(base, field) == fingerprint)
            .map(|field| (base, Some(field)))
    })
    .unwrap_or((fingerprint, None));
    let ecm_tag = if ecm_version == Some(true) {
        ECM_FIELD_EXTENSION
    } else {
        ECM_EXTENSION
    };
    let escort_expected = [
        escort_content_fingerprint(false),
        escort_content_fingerprint(true),
    ]
    .contains(&fingerprint);
    let solar_expected = if escort_expected {
        Some(fingerprint == escort_content_fingerprint(true))
    } else if fingerprint == solar_content_fingerprint(true) {
        Some(true)
    } else if fingerprint == solar_content_fingerprint(false) {
        Some(false)
    } else if fingerprint == compiled_content_fingerprint(CONTENT) {
        None
    } else {
        return Err(SaveError::ContentMismatch);
    };
    Ok(SavedContentMarkers {
        cut_expected,
        ecm_version,
        ecm_tag,
        solar_expected,
        escort_expected,
    })
}

fn decode_saved_layout(
    bytes: &[u8],
    legacy_contract_stop: bool,
) -> Result<SavedLayout<'_>, SaveError> {
    if bytes.len() > MAX_SAVE_FILE_BYTES {
        return Err(SaveError::TooLarge);
    }
    let end = bytes.len().checked_sub(8).ok_or(SaveError::Truncated)?;
    let (body, tail) = bytes.split_at(end);
    let stored = Reader::new(tail).u64()?;
    if checksum(body) != stored {
        return Err(SaveError::ChecksumMismatch);
    }
    let mut header = Reader::new(body);
    let magic = header.fixed::<8>()?;
    let charter_expected = &magic == PORTFOLIO_MAGIC || CHARTER_STAGES.contains(&&magic);
    if &magic != MAGIC && !charter_expected && induction_stage(&magic).is_none() {
        return Err(SaveError::InvalidEncoding);
    }
    let version = header.u16()?;
    if version != SAVE_VERSION {
        return Err(SaveError::UnsupportedVersion);
    }
    if header.fixed::<{ CONTENT.len() }>()?.as_slice() != CONTENT {
        return Err(SaveError::ContentMismatch);
    }
    let first = header.u64()?;
    let combined_induction = charter_expected && induction_stage(&first.to_le_bytes()).is_some();
    let induction_magic = if combined_induction {
        first.to_le_bytes()
    } else {
        magic
    };
    let induction = induction_stage(&induction_magic);
    let legacy_stop = if legacy_contract_stop {
        super::solar::LegacyStop::ContractFixture
    } else if charter_expected {
        super::solar::LegacyStop::CharterFixture
    } else if induction.is_some_and(|stage| stage >= InductionStage::ArkBody) {
        super::solar::LegacyStop::Ark
    } else {
        super::solar::LegacyStop::Recorder
    };
    let first = if combined_induction {
        header.u64()?
    } else {
        first
    };
    let has_discovery = first.to_le_bytes() == *DISCOVERY_EXTENSION;
    let fingerprint = if has_discovery { header.u64()? } else { first };
    let tag = fingerprint.to_le_bytes();
    let has_glass = tag == *GLASS_EXTENSION || tag == *CLOCK_EXTENSION || tag == *CASE_EXTENSION;
    let glass_tag = has_glass.then_some(tag);
    let fingerprint = if has_glass {
        header.u64()?
    } else {
        fingerprint
    };
    let defensive_tag = fingerprint.to_le_bytes();
    let has_defensive = defensive_tag == *DEFENSIVE_EXTENSION || defensive_tag == *DEFENSIVE_V1;
    let fingerprint = if has_defensive {
        header.u64()?
    } else {
        fingerprint
    };
    let SavedContentMarkers {
        cut_expected,
        ecm_version,
        ecm_tag,
        solar_expected,
        escort_expected,
    } = decode_content_markers(fingerprint)?;
    let (base_end, solar_end) = if escort_expected || solar_expected == Some(true) {
        let solar_end = body.len().checked_sub(4).ok_or(SaveError::Truncated)?;
        let base_end = Reader::new(&body[solar_end..]).u32()? as usize;
        if base_end < header.consumed()
            || base_end >= solar_end
            || solar_end - base_end + 4
                > MAX_SOLAR_HISTORY_BYTES * usize::from(solar_expected == Some(true))
                    + MAX_ESCORT_HISTORY_BYTES * usize::from(escort_expected)
        {
            return Err(SaveError::InvalidEncoding);
        }
        (base_end, solar_end)
    } else {
        (body.len(), body.len())
    };
    if base_end + 8 > MAX_SAVE_BYTES + MAX_MISSION_HISTORY_BYTES + MAX_COMBAT_HISTORY_BYTES {
        return Err(SaveError::TooLarge);
    }
    Ok(SavedLayout {
        body,
        header_end: header.consumed(),
        base_end,
        solar_end,
        magic,
        version,
        charter_expected,
        induction,
        legacy_stop,
        has_discovery,
        glass_tag,
        defensive: has_defensive.then_some(defensive_tag),
        cut_expected,
        ecm_version,
        ecm_tag,
        solar_expected,
        escort_expected,
    })
}

fn decode_charter(
    case: &mut super::charter_inquiry::State,
    magic: &[u8; 8],
    mut tag: Option<[u8; 8]>,
    r: &mut Reader<'_>,
) -> Result<Option<[u8; 8]>, SaveError> {
    let closed_expected = magic == CLOSED_MAGIC;
    let audit_expected = magic == AUDIT_MAGIC || closed_expected;
    let trial_expected = magic == TRIAL_MAGIC || audit_expected;
    let bench_expected = magic == BENCH_MAGIC || trial_expected;
    let observation_expected = magic == OBSERVATION_MAGIC || bench_expected;
    let deployment_expected = magic == DEPLOYMENT_MAGIC || observation_expected;
    let charter_expected = magic == CHARTER_MAGIC || deployment_expected;
    if !charter_expected || tag != Some(*CHARTER_MAGIC) {
        return Err(SaveError::InvalidEncoding);
    }
    case.mandate = Some(super::CharterMandate::decode(r)?);
    tag = next_tag(r)?;
    if deployment_expected {
        if tag != Some(*DEPLOYMENT_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.deployment = Some(super::charter_inquiry::Deployment::decode(r)?);
        tag = next_tag(r)?;
    }
    if observation_expected {
        if tag != Some(*OBSERVATION_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.measurements = super::charter_inquiry::Measurements::decode(r)?;
        tag = next_tag(r)?;
    }
    if bench_expected {
        if tag != Some(*BENCH_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.bench = super::charter_inquiry::Bench::decode(r)?;
        tag = next_tag(r)?;
    }
    if trial_expected {
        if tag != Some(*TRIAL_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.proof = Some(super::charter_inquiry::Proof::decode(r)?);
        tag = next_tag(r)?;
    }
    if audit_expected {
        if tag != Some(*AUDIT_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.audit = Some(super::charter_inquiry::Reception::decode(r)?);
        tag = next_tag(r)?;
    }
    if closed_expected {
        if tag != Some(*CLOSED_MAGIC) {
            return Err(SaveError::InvalidEncoding);
        }
        case.closed = Some(super::charter_inquiry::Reception::decode(r)?);
        tag = next_tag(r)?;
    }
    Ok(tag)
}
impl World {
    fn glass_save_tag(&self) -> &'static [u8; 8] {
        if self.glass_case.has_evidence() {
            CASE_EXTENSION
        } else if self.glass_hits.is_empty() && self.glass_readings.is_empty() {
            GLASS_EXTENSION
        } else {
            CLOCK_EXTENSION
        }
    }
    pub(super) fn encoded_current_size(&self) -> Result<usize, SaveError> {
        self.current_budgets().map(|(ordinary, _)| ordinary)
    }
    pub(super) fn current_budgets(&self) -> Result<(usize, MissionBudget), SaveError> {
        self.projected_budgets(self.practice, &self.navigation_trade, self.navigation)
    }

    pub(super) fn projected_budgets(
        &self,
        practice: Option<practice::Practice>,
        trade: &navigation_trade::State,
        projected_navigation: Option<NavigationState>,
    ) -> Result<(usize, MissionBudget), SaveError> {
        self.encode_saved_base(
            practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &Commerce {
                lesson: trade,
                ..Commerce::current(self)
            },
            projected_navigation,
        )
        .map(|(w, ordinary)| (ordinary, w.missions))
    }

    pub(super) fn mission_has_room(&self, id: Mission, growth: usize) -> bool {
        self.current_budgets()
            .is_ok_and(|(_, b)| b.check(id, growth).is_ok())
    }

    // Keep room for automatic events and terminal receipts in their owner's
    // budget. No placeholder bytes are written for these reservations.
    fn reserve_mission_outcomes(
        &self,
        budgets: &mut MissionBudget,
        practice: Option<practice::Practice>,
        trade: &navigation_trade::State,
        projected_navigation: Option<NavigationState>,
    ) -> Result<(), SaveError> {
        budgets.reserve(Mission::Defensive, self.defensive.remaining_bytes())?;
        budgets.reserve(Mission::Clinic, self.cold_chain.outcome_reserve_bytes())?;
        budgets.reserve(Mission::Seeds, self.seeds.outcome_reserve_bytes())?;
        budgets.reserve(Mission::Warrant, self.warrant.outcome_reserve_bytes())?;
        // On arrival the new journey is already encoded. Only a pending
        // jump still needs its future receipt reserved.
        let pending = projected_navigation.is_some_and(|n| n.snapshot(0).travel.is_some());
        budgets.reserve(Mission::Trade, trade.outcome_reserve_bytes(pending))?;
        budgets.reserve(
            Mission::Practice,
            practice.map_or(0, practice::Practice::arrival_save_growth),
        )?;
        Ok(())
    }

    /// A pending travel payload is replaced by the arrival receipts. Protect any
    /// excess while the player can still make other save-growing commands.
    pub(super) fn pending_arrival_reserve(
        &self,
        navigation: Option<NavigationState>,
        ecm: &super::ecm::State,
    ) -> usize {
        self.pending_arrival_reserve_for(navigation, ecm, &self.mining, &self.missiles)
    }

    pub(super) fn pending_arrival_reserve_for(
        &self,
        navigation: Option<NavigationState>,
        ecm: &super::ecm::State,
        mining: &crate::mining::State,
        missiles: &super::missiles::State,
    ) -> usize {
        self.arrival_budget(
            navigation,
            ecm,
            mining,
            missiles,
            &self.traffic,
            &self.combat,
        )
    }

    pub(super) fn arrival_budget(
        &self,
        navigation: Option<NavigationState>,
        ecm: &super::ecm::State,
        mining: &crate::mining::State,
        missiles: &super::missiles::State,
        projected: &crate::traffic::State,
        combat: &combat::State,
    ) -> usize {
        let Some(nav) = navigation.map(|n| n.snapshot(0)) else {
            return 0;
        };
        // Keep the space after arrival until activity expands the codec.
        let local = if nav.system == crate::navigation::SystemId::LARERIA {
            projected
                .lareria_growth(self.traffic_offence(combat, crate::navigation::SystemId::LARERIA))
        } else {
            0
        };
        let Some(travel) = nav.travel else {
            return local;
        };
        let traffic = if travel.destination == crate::navigation::SystemId::LARERIA {
            projected
                .lareria_growth(self.traffic_offence(combat, crate::navigation::SystemId::LARERIA))
        } else {
            0
        };
        let utility = usize::from(
            travel.destination == crate::navigation::SystemId::MAMANAR
                && self.utility_birth.is_none(),
        ) * super::field_relief::Birth::EXTENSION_BYTES;
        let receipts = crate::navigation::CompletedJump::ENCODED_SIZE
            + ecm.jump_arrival_save_bytes(nav.visit)
            + mining.departure_save_growth(nav.system, travel.destination)
            + missiles.cull_save_growth()
            + traffic
            + utility;
        // Arrival also clears the current visit's missile lock.
        local
            + receipts.saturating_sub(
                NavigationState::PENDING_PAYLOAD_BYTES + missiles.locked_payload_bytes(),
            )
    }

    pub(super) fn ordinary_save_has_room(&self, growth: usize) -> bool {
        self.encoded_current_size().is_ok_and(|size| {
            crate::save::MAX_SAVE_BYTES
                .checked_sub(size)
                .is_some_and(|remaining| growth <= remaining)
        })
    }

    /// Return a complete checked memory save. The host must atomically publish these bytes itself.
    pub fn save_bytes(&self) -> Result<Vec<u8>, SaveError> {
        self.save_bytes_with_practice(self.practice)
    }

    pub(super) fn save_bytes_with_practice(
        &self,
        practice: Option<practice::Practice>,
    ) -> Result<Vec<u8>, SaveError> {
        self.save_bytes_with_practice_history(practice, &self.practice_history, self.practice_trace)
    }
    pub(super) fn save_bytes_with_practice_history(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
        trace: Option<practice::PracticeAttemptId>,
    ) -> Result<Vec<u8>, SaveError> {
        self.validate_saved_world(
            practice,
            history,
            trace,
            &self.flight_reception,
            &Commerce::current(self),
        )?;
        self.encode_saved_world(
            practice,
            history,
            trace,
            &self.flight_reception,
            &Commerce::current(self),
        )
    }
    /// Bind all checked saved state except the current simulation tick. A docked redraw
    /// advances only that clock; historical permission/reading/dock/terminal clocks stay bound.
    /// The normalized bytes are fingerprint input only, never a save or a mutated World.
    pub(super) fn flight_reception_material_fingerprint(&self) -> Result<u64, SaveError> {
        let mut bytes = self.save_bytes()?;
        let induction_prefix = if self.charter_mandate().is_some() && self.c08.commission.is_some()
        {
            INDUCTION_COMMISSION.len()
        } else {
            0
        };
        let defensive_header = usize::from(!self.defensive.is_empty()) * DEFENSIVE_EXTENSION.len();
        let flight_start = defensive_header
            + induction_prefix
            + if self.glass_meridian.is_some() {
                GLASS_EXTENSION.len()
            } else {
                0
            }
            + MAGIC.len()
            + size_of::<u16>()
            + CONTENT.len()
            + size_of::<u64>()
            + if self.discovery.is_empty() {
                0
            } else {
                DISCOVERY_EXTENSION.len()
            };
        let mut material = self.state;
        material.tick = 0;
        let mut encoded = Writer::new();
        write_flight(&mut encoded, &material);
        bytes[flight_start..flight_start + encoded.bytes.len()].copy_from_slice(&encoded.bytes);
        // The stored checksum also derives from the ordinary tick; hash its checked body.
        Ok(checksum(&bytes[..bytes.len() - size_of::<u64>()]))
    }
    pub(super) fn save_bytes_with_flight_reception(
        &self,
        lesson: &flight_reception::State,
    ) -> Result<Vec<u8>, SaveError> {
        self.validate_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            lesson,
            &Commerce::current(self),
        )?;
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            lesson,
            &Commerce::current(self),
        )
    }
    pub(super) fn save_bytes_with_navigation_trade(
        &self,
        lesson: &navigation_trade::State,
        account: &CommanderAccount,
        markets: &StationMarkets,
    ) -> Result<Vec<u8>, SaveError> {
        let commerce = Commerce {
            account: Some(account),
            markets: Some(markets),
            lesson,
            ammunition: &self.ammunition,
            modular: &self.modular,
            emp: &self.emp,
        };
        self.validate_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )?;
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )
    }
    pub(super) fn save_bytes_with_ammunition(
        &self,
        account: &CommanderAccount,
        ammunition: &super::ammunition::State,
    ) -> Result<Vec<u8>, SaveError> {
        let commerce = Commerce {
            account: Some(account),
            markets: self.station_markets.as_ref(),
            lesson: &self.navigation_trade,
            ammunition,
            modular: &self.modular,
            emp: &self.emp,
        };
        self.validate_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )?;
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )
    }
    pub(super) fn save_bytes_with_emp(
        &self,
        account: &CommanderAccount,
        emp: &super::emp::State,
    ) -> Result<Vec<u8>, SaveError> {
        let commerce = Commerce {
            account: Some(account),
            markets: self.station_markets.as_ref(),
            lesson: &self.navigation_trade,
            ammunition: &self.ammunition,
            modular: &self.modular,
            emp,
        };
        self.validate_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )?;
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )
    }
    pub(super) fn save_bytes_with_modules(
        &self,
        account: &CommanderAccount,
        modular: &super::modular::State,
    ) -> Result<Vec<u8>, SaveError> {
        let commerce = Commerce {
            account: Some(account),
            markets: self.station_markets.as_ref(),
            lesson: &self.navigation_trade,
            ammunition: &self.ammunition,
            modular,
            emp: &self.emp,
        };
        self.validate_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )?;
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &commerce,
        )
    }
    // Encoding is separate so negative tests can exercise the loader with coherent checksums.
    fn encode_saved_world(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
        trace: Option<practice::PracticeAttemptId>,
        lesson: &flight_reception::State,
        commerce: &Commerce<'_>,
    ) -> Result<Vec<u8>, SaveError> {
        let (mut w, _) =
            self.encode_saved_base(practice, history, trace, lesson, commerce, self.navigation)?;
        self.encode_solar_extension(&mut w, self.solar.file_limit())?;
        let digest = checksum(&w.bytes);
        w.u64(digest);
        if w.bytes.len() > MAX_SAVE_FILE_BYTES {
            return Err(SaveError::TooLarge);
        }
        Ok(w.bytes)
    }

    // Bound every automatic escort sample independently of older ordinary
    // saves and the pre-existing solar history limit.
    pub(super) fn escort_budget(&self) -> usize {
        let extra = self.outer.track_bytes() + self.outer.escort_reserve();
        if extra == 0 {
            0
        } else {
            extra + ESCORT_EXTENSION.len() + 6 + 4
        }
    }
    fn encode_solar_extension(&self, w: &mut Writer, limit: usize) -> Result<(), SaveError> {
        if self.solar.encoded_len() > limit || self.escort_budget() > MAX_ESCORT_HISTORY_BYTES {
            return Err(SaveError::TooLarge);
        }
        if !self.solar.is_empty() || self.outer.track_bytes() != 0 {
            let base_len = u32::try_from(w.bytes.len()).map_err(|_| SaveError::TooLarge)?;
            if self.outer.track_bytes() != 0 {
                w.bytes.extend(ESCORT_EXTENSION);
                self.outer.encode_tracks(w);
            }
            if !self.solar.is_empty() {
                w.bytes.extend(SOLAR_EXTENSION);
                self.solar.encode(w)?;
            }
            // Locate the bounded base before parsing any of its variable-length domains.
            w.u32(base_len);
        }
        Ok(())
    }

    fn encode_saved_base(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
        trace: Option<practice::PracticeAttemptId>,
        lesson: &flight_reception::State,
        commerce: &Commerce<'_>,
        projected_navigation: Option<NavigationState>,
    ) -> Result<(Writer, usize), SaveError> {
        let mut w = Writer::new();
        let paired = self.other_charter.mandate.is_some();
        self.encode_saved_header(&mut w, paired);
        write_flight(&mut w, &self.state);
        self.navigation
            .ok_or(SaveError::NoCommander)?
            .encode_save(&mut w);
        commerce
            .account
            .ok_or(SaveError::NoCommander)?
            .encode_save(&mut w);
        self.freight_session
            .as_ref()
            .ok_or(SaveError::NoCommander)?
            .encode_save(&mut w);
        commerce
            .markets
            .ok_or(SaveError::NoCommander)?
            .encode_save(&mut w);
        self.xyzzy.encode(&mut w);
        commerce.emp.encode(&mut w);
        commerce.modular.encode(&mut w);
        commerce.ammunition.encode(&mut w);
        w.mission(Mission::Trade, |w| commerce.lesson.encode(w));
        w.mission(Mission::FlightReception, |w| lesson.encode(w));
        self.missiles.encode(&mut w);
        w.mission(Mission::Practice, |w| {
            practice::lifecycle::encode_history(w, history, trace);
            w.option(practice.as_ref(), |w, practice| {
                practice.encode_reception(w)
            });
            w.option(practice.as_ref(), |w, practice| practice.encode(w));
        });
        let combat_start = w.bytes.len();
        self.combat.encode(&mut w);
        let incident_bytes = w.bytes.len() - combat_start;
        w.mission(Mission::Practice, |w| {
            w.option(practice.and_then(|p| p.ordinary_hit).as_ref(), |w, hit| {
                hit.encode(w)
            })
        });
        self.pulse.encode_save(&mut w);
        let history_start = w.bytes.len();
        self.traffic.encode(&mut w);
        self.damage.encode(&mut w);
        let combat_bytes = incident_bytes + (w.bytes.len() - history_start);
        if combat_bytes > MAX_COMBAT_HISTORY_BYTES {
            return Err(SaveError::TooLarge);
        }
        #[cfg(test)]
        w.bytes
            .resize(w.bytes.len() + self.damage.ordinary_padding, 0);
        self.mining.encode(&mut w);
        self.jump_journal.encode(&mut w);
        self.outer.encode(&mut w);
        self.encode_navigation_extensions(&mut w);
        self.encode_charter_extensions(&mut w, paired)?;
        self.encode_contract_extensions(&mut w)?;
        w.mission(Mission::Induction, |w| self.encode_induction(w))?;
        // The checksum remains part of the original fixed ordinary budget.
        let ordinary = w
            .bytes
            .len()
            .checked_sub(w.missions.encoded_bytes()?)
            .and_then(|n| n.checked_sub(combat_bytes))
            .ok_or(SaveError::InvalidEncoding)?
            + 8
            + self.pending_arrival_reserve(self.navigation, &self.ecm);
        self.reserve_mission_outcomes(
            &mut w.missions,
            practice,
            commerce.lesson,
            projected_navigation,
        )?;
        if ordinary > MAX_SAVE_BYTES {
            return Err(SaveError::TooLarge);
        }
        Ok((w, ordinary))
    }

    fn induction_tag(&self) -> &'static [u8; 8] {
        [
            (self.c08.exchange.started(), INDUCTION_EXCHANGE),
            (self.c08.utility.is_some(), INDUCTION_UTILITY),
            (self.c08.rescue_flight.started(), INDUCTION_RESCUE_FLIGHT),
            (self.c08.rescue.is_some(), INDUCTION_RESCUE),
            (self.c08.recorder.is_some(), INDUCTION_RECORDER),
            (self.c08.crew_log.is_some(), INDUCTION_CREW_LOG),
            (self.c08.final_leg.started(), INDUCTION_ARK_ONWARD),
            (!self.c08.ark_egress.empty(), INDUCTION_ARK_EGRESS),
            (self.c08.ark_relaunch.is_some(), INDUCTION_ARK_RELAUNCH),
            (self.c08.ark_purchase.is_some(), INDUCTION_ARK_FUEL),
            (!self.c08.first_leg.course.empty(), INDUCTION_ARK_BERTH),
            (self.c08.first_leg.arrival.is_some(), INDUCTION_ARK_ARRIVAL),
            (!self.c08.first_leg.motion.empty(), INDUCTION_ARK_MOTION),
            (self.c08.first_leg.opening.is_some(), INDUCTION_ARK_OPENING),
            (self.c08.first_leg.charge.is_some(), INDUCTION_ARK_CHARGE),
            (self.c08.ark_body.is_some(), INDUCTION_ARK_BODY),
            (self.c08.ark.is_some(), INDUCTION_ARK),
            (self.c08.seed_key.is_some(), INDUCTION_KEY),
            (self.c08.cassette.is_some(), INDUCTION_CASSETTE),
            (self.c08.sample.is_some(), INDUCTION_SAMPLE),
            (self.c08.commission.is_some(), INDUCTION_COMMISSION),
        ]
        .into_iter()
        .find_map(|(present, tag)| present.then_some(tag))
        .unwrap_or(MAGIC)
    }
    fn encode_saved_header(&self, w: &mut Writer, paired: bool) {
        let induction_stage = if self.c08.losses.started() {
            INDUCTION_DAMAGE
        } else {
            self.induction_tag()
        };
        let primary = charter_tag(&self.charter_inquiry);
        w.bytes.extend(if paired {
            PORTFOLIO_MAGIC
        } else if primary == MAGIC {
            induction_stage
        } else {
            primary
        });
        w.u16(SAVE_VERSION);
        w.bytes.extend(CONTENT);
        // With both missions active, keep the charter stage in the header
        // and use a second tag for the C08 stage. Single-mission saves keep their original encoding.
        if self.charter_mandate().is_some() && self.c08.commission.is_some() {
            w.mission(Mission::Induction, |w| w.bytes.extend(induction_stage));
        }
        if !self.discovery.is_empty() {
            w.bytes.extend(DISCOVERY_EXTENSION);
        }
        if self.glass_meridian.is_some() {
            w.mission(Mission::Glass, |w| w.bytes.extend(self.glass_save_tag()));
        }
        if !self.defensive.is_empty() {
            w.mission(Mission::Defensive, |w| w.bytes.extend(DEFENSIVE_EXTENSION));
        }
        let base_fingerprint = if self.outer.track_bytes() != 0 {
            escort_content_fingerprint(!self.solar.is_empty())
        } else if self.solar.legacy_header() {
            compiled_content_fingerprint(CONTENT)
        } else {
            solar_content_fingerprint(!self.solar.is_empty())
        };
        let fingerprint = if self.ecm.is_empty() {
            base_fingerprint
        } else {
            ecm_content_fingerprint(base_fingerprint, self.ecm.has_field_history())
        };
        w.u64(if self.occupied_salvage.is_empty() {
            fingerprint
        } else {
            occupied_cut_fingerprint(fingerprint)
        });
    }

    fn encode_navigation_extensions(&self, w: &mut Writer) {
        if !self.mining.collections().is_empty() {
            w.bytes.extend(MINING_INTAKE_EXTENSION);
            self.mining.encode_collections(w);
        }
        if let Some(route) = &self.navigation_route {
            w.bytes.extend(ROUTE_EXTENSION);
            route.encode_save(w);
        }
        if !self.ecm.is_empty() {
            w.bytes.extend(if self.ecm.has_field_history() {
                ECM_FIELD_EXTENSION
            } else {
                ECM_EXTENSION
            });
            self.ecm.encode(w);
        }
    }

    fn encode_charter_extensions(&self, w: &mut Writer, paired: bool) -> Result<(), SaveError> {
        if paired {
            w.mission(Mission::OtherCharter, |w| w.bytes.extend(PORTFOLIO_MAGIC));
            for (id, case) in [
                (Mission::Charter, &self.charter_inquiry),
                (Mission::OtherCharter, &self.other_charter),
            ] {
                w.mission(id, |w| {
                    w.bytes.extend(charter_tag(case));
                    encode_charter(case, w);
                });
            }
        } else {
            w.mission(Mission::Charter, |w| {
                encode_charter(&self.charter_inquiry, w)
            });
        }
        if !self.discovery.is_empty() {
            w.bytes.extend(DISCOVERY_EXTENSION);
            self.discovery.encode(w);
        }
        if let Some(permission) = self.glass_meridian {
            let start = w.bytes.len();
            w.bytes.extend(self.glass_save_tag());
            permission.encode(w);
            if self.glass_save_tag() != GLASS_EXTENSION {
                self.glass_hits.encode(w);
                self.glass_readings.encode(w);
                if self.glass_case.has_evidence() {
                    self.glass_case.encode(w)?;
                }
            }
            w.record_mission(Mission::Glass, start);
        }
        if !self.utility_berths.is_empty() {
            w.bytes.extend(UTILITY_BERTH_EXTENSION);
            self.utility_berths.encode(w);
        }
        if let Some(birth) = self.utility_birth {
            w.bytes.extend(UTILITY_BIRTH_EXTENSION);
            birth.encode(w);
        }
        if !self.utility_condition.strikes().is_empty() {
            w.bytes.extend(UTILITY_HITS_EXTENSION);
            self.utility_condition.encode(w);
        }
        Ok(())
    }

    fn encode_contract_extensions(&self, w: &mut Writer) -> Result<(), SaveError> {
        if self.cold_chain.issued() > 0 {
            w.tagged_mission(Mission::Clinic, CLINIC_EXTENSION, |w| {
                self.cold_chain.encode(w)
            });
        }
        if self.seeds.issued() > 0 {
            w.tagged_mission(Mission::Seeds, SEED_EXTENSION, |w| self.seeds.encode(w));
        }
        if self.record_recovery.issued() > 0 {
            w.tagged_mission(Mission::Recorder, RECORDER_EXTENSION, |w| {
                self.record_recovery.encode(w)
            });
        }
        if self.field_relief.issued() > 0 {
            w.tagged_mission(Mission::Relief, RELIEF_EXTENSION, |w| {
                self.field_relief.encode(w)
            });
        }
        if self.repair_loop.issued() > 0 {
            w.tagged_mission(Mission::Repair, REPAIR_EXTENSION, |w| {
                self.repair_loop.encode(w)
            });
        }
        if !self.defensive.is_empty() {
            w.tagged_mission(Mission::Defensive, DEFENSIVE_EXTENSION, |w| {
                self.defensive.encode(w)
            });
        }
        if !self.warrant.empty() {
            w.tagged_mission(Mission::Warrant, WARRANT_EXTENSION, |w| {
                self.warrant.encode(w)
            });
        }
        if !self.occupied_salvage.is_empty() {
            w.tagged_mission(Mission::OccupiedSalvage, OCCUPIED_CUT_EXTENSION, |w| {
                self.occupied_salvage.encode(w)
            });
        }
        if let Some(s) = &self.survey {
            w.tagged_mission(Mission::Survey, b"MG100001", |w| s.encode(w));
        }
        if let Some(s) = &self.extraction {
            w.tagged_mission(Mission::Extraction, b"MG120003", |w| s.encode_record(w))?;
        }
        if let Some(pell) = &self.pell {
            w.tagged_mission(Mission::Pell, b"MG090003", |w| pell.write(w))?;
        }
        if let Some(s) = &self.isolation {
            w.tagged_mission(Mission::Isolation, b"MG110003", |w| {
                s.write(w, self.navigation)
            })?;
        }
        if !self.contribution.is_empty() {
            w.tagged_mission(Mission::Contribution, CONTRIBUTION_EXTENSION, |w| {
                self.contribution.encode(w)
            });
        }
        Ok(())
    }

    fn encode_induction(&self, w: &mut Writer) -> Result<(), SaveError> {
        let Some(commission) = self.c08.commission else {
            return Ok(());
        };
        w.bytes.extend(INDUCTION_COMMISSION);
        if self.c08.losses.started() {
            w.bytes.extend(self.induction_tag());
            self.c08.losses.encode(w)?;
        }
        commission.encode(w);
        if let Some(sample) = self.c08.sample {
            sample.encode(w);
        }
        if let Some(cassette) = self.c08.cassette {
            cassette.encode(w);
        }
        if let Some(key) = self.c08.seed_key {
            key.encode(w);
        }
        self.encode_ark_history(w)
    }
    pub(super) fn archive_ark(&self) -> Result<Vec<u8>, SaveError> {
        let mut w = Writer::new();
        w.bytes.extend(self.induction_tag());
        self.encode_ark_history(&mut w)?;
        Ok(w.bytes)
    }
    fn encode_ark_history(&self, w: &mut Writer) -> Result<(), SaveError> {
        if let Some(ark) = &self.c08.ark {
            ark.encode(w);
        }
        if let Some(body) = self.c08.ark_body {
            body.encode(w);
        }
        if self.c08.first_leg.opening.is_some() || !self.c08.first_leg.motion.empty() {
            w.option(self.c08.first_leg.charge.as_ref(), |w, c| c.encode(w));
        } else if let Some(charge) = self.c08.first_leg.charge {
            charge.encode(w);
        }

        if self.c08.first_leg.motion.empty() {
            if let Some(opening) = self.c08.first_leg.opening {
                opening.encode(w);
            }
            return Ok(());
        }
        w.option(self.c08.first_leg.opening.as_ref(), |w, opening| {
            opening.encode(w);
        });
        self.c08.first_leg.motion.encode(w)?;
        let Some(arrival) = self.c08.first_leg.arrival else {
            return Ok(());
        };
        arrival.encode(w);
        if self.c08.first_leg.course.empty() {
            return Ok(());
        }
        self.c08.first_leg.course.encode(w)?;
        self.encode_induction_outbound(w)
    }

    fn encode_induction_outbound(&self, w: &mut Writer) -> Result<(), SaveError> {
        let Some(sale) = self.c08.ark_purchase else {
            return Ok(());
        };
        sale.encode(w);
        let Some(launch) = self.c08.ark_relaunch else {
            return Ok(());
        };
        launch.encode(w);
        if self.c08.ark_egress.empty() {
            return Ok(());
        }
        self.c08.ark_egress.encode(w)?;
        if !self.c08.final_leg.started() {
            return Ok(());
        }
        self.c08.final_leg.encode(w)?;
        let Some(log) = self.c08.crew_log else {
            return Ok(());
        };
        log.encode(w);
        w.option(self.c08.crew_admission.as_ref(), |w, admission| {
            admission.encode(w);
        });
        let Some(row) = self.c08.recorder else {
            return Ok(());
        };
        row.encode(w);
        let Some(escort) = &self.c08.rescue else {
            return Ok(());
        };
        escort.encode(w);
        if self.c08.rescue_flight.started() {
            self.encode_rescue_journey(w)?;
            if let Some(auth) = self.c08.utility {
                auth.encode(w);
                if self.c08.exchange.started() {
                    self.c08.exchange.encode(w);
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn unchecked_test_save(&self) -> Result<Vec<u8>, SaveError> {
        self.encode_saved_world(
            self.practice,
            &self.practice_history,
            self.practice_trace,
            &self.flight_reception,
            &Commerce::current(self),
        )
    }

    /// Decode and validate a whole candidate without touching another World or repairing data.
    pub fn from_save_bytes(bytes: &[u8]) -> Result<Self, SaveError> {
        let mut candidate = Self::decode_saved_world(bytes)?;
        candidate.close_restored_ecm();
        candidate
            .freight_session
            .as_mut()
            .ok_or(SaveError::NoCommander)?
            .invalidate_after_continue((0, 0))?;
        Ok(candidate)
    }

    /// Replace this World only after complete candidate validation and UI sequence invalidation.
    pub fn restore_bytes(&mut self, bytes: &[u8]) -> Result<(), SaveError> {
        let mut candidate = Self::decode_saved_world(bytes)?;
        candidate.close_restored_ecm();
        let floor = self
            .freight_session
            .as_ref()
            .map(mission::FreightSession::continue_floor)
            .unwrap_or((0, 0));
        candidate
            .freight_session
            .as_mut()
            .ok_or(SaveError::NoCommander)?
            .invalidate_after_continue(floor)?;
        *self = candidate;
        Ok(())
    }

    fn close_restored_ecm(&mut self) {
        if self.state.mode == FlightMode::Flight
            && let Some(owner) = self.combat_identity()
        {
            self.ecm.close_restored(
                owner,
                self.state.tick,
                self.combat.physical_tick(),
                self.combat.emissions,
            );
        }
    }

    pub(super) fn decode_saved_world(bytes: &[u8]) -> Result<Self, SaveError> {
        let current = Self::decode_saved_world_with_stop(bytes, false);
        match current {
            Err(error)
                if bytes.len() <= MAX_SAVE_FILE_BYTES
                    && bytes
                        .windows(8)
                        .any(|window| window == b"MG090001" || window == b"MG110001") =>
            {
                Self::decode_saved_world_with_stop(bytes, true).or(Err(error))
            }
            result => result,
        }
    }

    fn decode_saved_world_with_stop(
        bytes: &[u8],
        legacy_contract_stop: bool,
    ) -> Result<Self, SaveError> {
        let layout = decode_saved_layout(bytes, legacy_contract_stop)?;
        let mut r = Reader::new(&layout.body[layout.header_end..layout.base_end]);
        let mut candidate = Self::decode_base_history(&mut r, layout.version)?;
        let tag = candidate.decode_saved_charter_extensions(&mut r, &layout)?;
        let mut tag = candidate.decode_saved_contract_extensions(
            &mut r,
            tag,
            &layout,
            legacy_contract_stop,
        )?;
        if let Some(stage) = layout.induction {
            if tag != Some(*INDUCTION_COMMISSION) {
                return Err(SaveError::InvalidEncoding);
            }
            candidate.decode_induction_history(&mut r, stage)?;
            tag = None;
        }
        if (!candidate.pulse.alive()
            && candidate.c08.recorder.is_some_and(|r| r.lost.is_none())
            && candidate.c08.crew_received.is_none())
            || tag.is_some()
            || !r.finished()
            || layout.ecm_version.is_some() == candidate.ecm.is_empty()
            || layout.cut_expected == candidate.occupied_salvage.is_empty()
        {
            return Err(SaveError::InvalidEncoding);
        }
        if layout.escort_expected || layout.solar_expected == Some(true) {
            let mut solar = Reader::new(&layout.body[layout.base_end..layout.solar_end]);
            if layout.escort_expected {
                if solar.fixed::<8>()? != *ESCORT_EXTENSION {
                    return Err(SaveError::InvalidEncoding);
                }
                candidate.outer.decode_tracks(&mut solar)?;
                if candidate.outer.track_bytes() == 0 {
                    return Err(SaveError::InvalidEncoding);
                }
            }
            if layout.solar_expected == Some(true) {
                if layout.solar_end - layout.base_end - solar.consumed() + 4
                    > MAX_SOLAR_HISTORY_BYTES
                    || solar.fixed::<8>()? != *SOLAR_EXTENSION
                {
                    return Err(SaveError::InvalidEncoding);
                }
                candidate.solar = super::solar::State::decode(&mut solar, layout.legacy_stop)?;
            }
            if !solar.finished() {
                return Err(SaveError::InvalidEncoding);
            }
        }
        if layout.solar_expected.is_none() {
            let mut solar = super::solar::State::default();
            solar.initialize_legacy_origin(&candidate)?;
            candidate.solar = solar;
        }
        // Historical fuel at the charter audit includes the restored solar receipts.
        if candidate.c08.exchange.started() {
            candidate.c08.exchange.validate(&candidate)?;
        }
        let nav = candidate.validate_saved_world(
            candidate.practice,
            &candidate.practice_history,
            candidate.practice_trace,
            &candidate.flight_reception,
            &Commerce::current(&candidate),
        )?;
        if candidate.other_charter.mandate.is_some() {
            std::mem::swap(&mut candidate.charter_inquiry, &mut candidate.other_charter);
            candidate.validate_charter_case(nav)?;
            std::mem::swap(&mut candidate.charter_inquiry, &mut candidate.other_charter);
        }
        // Check the canonical records with exactly the same ownership and
        // reservation rules as a live save, before publishing any restored state.
        candidate.current_budgets()?;
        candidate.traffic.compact_volleys();
        candidate
            .restore_renas_mule()
            .map_err(|_| SaveError::ContentMismatch)?;
        Ok(candidate)
    }

    fn decode_base_history(r: &mut Reader<'_>, version: u16) -> Result<Self, SaveError> {
        let mut state = read_flight(r, version)?;
        let navigation = NavigationState::decode_save(r)?;
        let mut commander_account = CommanderAccount::decode_save(r, version)?;
        let freight_session = mission::FreightSession::decode_save(r)?;
        let station_markets = StationMarkets::decode_save(r)?;
        let xyzzy = super::xyzzy::State::decode(r)?;
        let medusa = xyzzy.medusa_at(u64::MAX);
        commander_account.set_medusa(medusa, xyzzy.full_medusa_at(u64::MAX));
        let station_data = if medusa {
            OriginalStationData::medusa_bundled()
        } else {
            OriginalStationData::bundled()
        }
        .map_err(|_| SaveError::ContentMismatch)?;
        state.station = Some(station_data.station_pose());
        let emp = super::emp::State::decode(r)?;
        let modular = super::modular::State::decode(r, version, navigation)?;
        let ammunition = super::ammunition::State::decode(r)?;
        let navigation_trade = navigation_trade::State::decode(r)?;
        let flight_reception = flight_reception::State::decode(r, version)?;
        let missiles = missiles::State::decode(r, version)?;
        let (practice_history, practice_trace) = practice::lifecycle::decode_history(r, version)?;
        let mut candidate = Self {
            state,
            traffic: crate::traffic::State::default(),
            targeting: super::targeting::State::default(),
            warrant: Default::default(),
            discovery: Default::default(),
            glass_meridian: None,
            auto_docking: None,
            goshawk_validation: None,
            mule_validation: None,
            mule_renas: None,
            mining: crate::mining::State::legacy_absent(),
            mining_scope: std::sync::Arc::new(()),
            damage: super::damage::State::default(),
            solar: super::solar::State::default(),
            station_data: Some(station_data),
            medusa_preview_fit: None,
            navigation_catalogue: Some(
                OriginalNavigation::world().map_err(|_| SaveError::ContentMismatch)?,
            ),
            navigation: Some(navigation),
            contribution: super::mutual_contribution::State::default(),
            navigation_route: None,
            outer: Default::default(),
            glass_case: Default::default(),
            glass_hits: Default::default(),
            glass_readings: Default::default(),
            survey: None,
            jump_journal: crate::navigation::JumpJournal::default(),
            commander_account: Some(commander_account),
            utility_berths: Default::default(),
            utility_birth: None,
            utility_condition: Default::default(),
            cold_chain: super::cold_chain::State::default(),
            seeds: super::cold_chain::State::seeds(),
            recorder_pending: None,
            record_recovery: Default::default(),
            field_relief: Default::default(),
            repair_loop: super::repair_loop::State::default(),
            freight_session: Some(freight_session),
            station_markets: Some(station_markets),
            missiles,
            ammunition,
            modular,
            outlook_runtime: super::modular::outlook::Runtime::default(),
            rescue_motion: None,
            xyzzy,
            emp,
            ecm: super::ecm::State::default(),
            extraction: None,
            pell: None,
            isolation: None,
            isolation_session: Default::default(),
            occupied_salvage: super::occupied_salvage::State::default(),
            charter_inquiry: Default::default(),
            other_charter: Default::default(),
            flight_reception,
            c08: Default::default(),
            navigation_trade,
            defensive: Default::default(),
            practice_history,
            practice_trace,
            practice: read_practice(r, version)?,
            pulse: weapons::PulseResources::default(),
            combat: combat::State::default(),
        };
        candidate
            .modular
            .bind_mount_issue(candidate.xyzzy_medusa_issue());
        candidate.combat = combat::State::decode(r, version)?;
        let ordinary_hit = r.option(|r| combat::OrdinaryImpact::decode_version(r, version))?;
        match (candidate.practice.as_mut(), ordinary_hit) {
            (Some(practice), hit) => practice.ordinary_hit = hit,
            (None, None) => {}
            _ => return Err(SaveError::InvalidEncoding),
        }
        candidate.pulse = weapons::PulseResources::decode_save(r)?;
        candidate.traffic = crate::traffic::State::decode_version(r, version)?;
        candidate.damage = super::damage::State::decode(r, version)?;
        candidate
            .damage
            .restore_legacy_right_naval(&candidate.traffic, &candidate.missiles)?;
        candidate.mining = crate::mining::State::decode_base(r)?;
        candidate.jump_journal = crate::navigation::JumpJournal::decode(r)?;
        candidate.outer = Box::new(super::outer::Log::decode(r)?);
        Ok(candidate)
    }

    fn decode_saved_charter_extensions(
        &mut self,
        r: &mut Reader<'_>,
        layout: &SavedLayout<'_>,
    ) -> Result<Option<[u8; 8]>, SaveError> {
        let mut tag = next_tag(r)?;
        if tag == Some(*MINING_INTAKE_EXTENSION) {
            self.mining.decode_collections(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*ROUTE_EXTENSION) {
            self.navigation_route = Some(crate::navigation::RoutePlan::decode_save(r)?);
            tag = next_tag(r)?;
        }
        if let Some(field) = layout.ecm_version {
            if tag != Some(*layout.ecm_tag) {
                return Err(SaveError::InvalidEncoding);
            }
            self.ecm = super::ecm::State::decode(r, field, layout.legacy_stop)?;
            tag = next_tag(r)?;
        }
        if &layout.magic == PORTFOLIO_MAGIC {
            if tag != Some(*PORTFOLIO_MAGIC) {
                return Err(SaveError::InvalidEncoding);
            }
            let stage = r.fixed::<8>()?;
            let first = next_tag(r)?;
            tag = decode_charter(&mut self.charter_inquiry, &stage, first, r)?;
            let stage = tag.ok_or(SaveError::InvalidEncoding)?;
            let first = next_tag(r)?;
            tag = decode_charter(&mut self.other_charter, &stage, first, r)?;
            if self.charter_mandate().map(|m| m.source())
                == self.other_charter.mandate.map(|m| m.source())
            {
                return Err(SaveError::InvalidEncoding);
            }
        } else if layout.charter_expected {
            tag = decode_charter(&mut self.charter_inquiry, &layout.magic, tag, r)?;
        }
        if layout.has_discovery {
            if tag != Some(*DISCOVERY_EXTENSION) {
                return Err(SaveError::InvalidEncoding);
            }
            self.discovery = super::targeting::discovery::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if let Some(glass_tag) = layout.glass_tag {
            if tag != Some(glass_tag) {
                return Err(SaveError::InvalidEncoding);
            }
            self.glass_meridian = Some(super::glass_meridian::Permission::decode(r)?);
            if glass_tag != *GLASS_EXTENSION {
                self.glass_hits = super::glass_meridian::clocks::impacts::Hits::decode(r)?;
                *self.glass_readings =
                    super::glass_meridian::clocks::readings::Readings::decode(r)?;
                if glass_tag == *CASE_EXTENSION {
                    *self.glass_case = super::glass_meridian::case::Case::decode(r, self)?;
                }
                if *self.glass_save_tag() != glass_tag {
                    return Err(SaveError::InvalidEncoding);
                }
            }
            tag = next_tag(r)?;
        }
        Ok(tag)
    }

    fn decode_saved_contract_extensions(
        &mut self,
        r: &mut Reader<'_>,
        mut tag: Option<[u8; 8]>,
        layout: &SavedLayout<'_>,
        legacy_contract_stop: bool,
    ) -> Result<Option<[u8; 8]>, SaveError> {
        if tag == Some(*UTILITY_BERTH_EXTENSION) {
            self.utility_berths = super::remote_utility::Berths::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*UTILITY_BIRTH_EXTENSION) {
            self.utility_birth = Some(super::field_relief::Birth::decode(r)?);
            tag = next_tag(r)?;
        }
        if tag == Some(*UTILITY_HITS_EXTENSION) {
            self.utility_condition = super::field_relief::condition::Condition::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*CLINIC_EXTENSION) {
            self.cold_chain = super::cold_chain::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*SEED_EXTENSION) {
            self.seeds = super::cold_chain::State::decode_seeds(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*RECORDER_EXTENSION) {
            self.record_recovery = super::record_recovery::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*RELIEF_EXTENSION) {
            self.field_relief = super::field_relief::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*REPAIR_EXTENSION) {
            self.repair_loop = super::repair_loop::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if let Some(defensive_tag) = layout.defensive {
            if tag != Some(defensive_tag) {
                return Err(SaveError::InvalidEncoding);
            }
            self.defensive = super::defensive::State::decode(
                r,
                defensive_tag == *DEFENSIVE_EXTENSION,
                self.xyzzy_medusa_issue(),
            )?;
            tag = next_tag(r)?;
        }
        if tag == Some(*WARRANT_EXTENSION) {
            self.warrant = super::warrant::State::decode(r)?;
            self.restore_warrant_motion()?;
            tag = next_tag(r)?;
        }
        if layout.cut_expected {
            if tag != Some(*OCCUPIED_CUT_EXTENSION) {
                return Err(SaveError::InvalidEncoding);
            }
            self.occupied_salvage = super::occupied_salvage::State::decode(r)?;
            tag = next_tag(r)?;
        }
        if tag == Some(*b"MG100001") {
            self.survey = Some(super::consented_survey::State::decode(r)?);
            tag = next_tag(r)?;
        }
        if tag == Some(*b"MG120003") || tag == Some(*b"MG120002") {
            self.extraction = Some(super::measured_extraction::State::decode_record(
                r,
                tag == Some(*b"MG120002"),
            )?);
            tag = next_tag(r)?;
        } else if tag == Some(*b"MG120001") {
            self.extraction = Some(super::measured_extraction::State::decode(r)?);
            tag = next_tag(r)?;
        }
        let old_pell_format = tag == Some(*b"MG090001");
        if old_pell_format || tag == Some(*b"MG090002") || tag == Some(*b"MG090003") {
            self.pell = Some(super::identified_salvage::State::read(
                r,
                tag != Some(*b"MG090003"),
            )?);
            tag = next_tag(r)?;
        }
        let old_isolation_format = tag == Some(*b"MG110001");
        let padded = old_isolation_format || tag == Some(*b"MG110002");
        if padded || tag == Some(*b"MG110003") {
            self.isolation = Some(super::isolation::State::read(r, padded, self.navigation)?);
            tag = next_tag(r)?;
        }
        if legacy_contract_stop
            && (!(old_pell_format || old_isolation_format)
                || layout.charter_expected
                || self.record_recovery.issued() != 0)
        {
            return Err(SaveError::InvalidEncoding);
        }
        if tag == Some(*CONTRIBUTION_EXTENSION) {
            self.contribution = super::mutual_contribution::State::decode(r)?;
            tag = next_tag(r)?;
        }
        Ok(tag)
    }

    fn decode_induction_history(
        &mut self,
        r: &mut Reader<'_>,
        stage: InductionStage,
    ) -> Result<(), SaveError> {
        use super::c08_induction as c08;

        let stage = if stage == InductionStage::Damage {
            let actual = induction_stage(&r.fixed::<8>()?)
                .filter(|s| *s >= InductionStage::Ark && *s < InductionStage::Damage)
                .ok_or(SaveError::InvalidState("C08 damage stage"))?;
            self.c08.losses = c08::loss::Losses::decode(r)?;
            actual
        } else {
            stage
        };
        self.c08.commission = Some(c08::Commission::decode(r)?);
        if stage >= InductionStage::Sample {
            self.c08.sample = Some(c08::clinic::Consignment::decode(r)?);
        }
        if stage >= InductionStage::Cassette {
            self.c08.cassette = Some(c08::clinic::Consignment::decode(r)?);
        }
        if stage >= InductionStage::SeedKey {
            self.c08.seed_key = Some(c08::clinic::Consignment::decode(r)?);
        }
        if self.c08.losses.reserve() {
            let invalid = SaveError::InvalidState("C08 retired ark");
            let mut active = std::mem::take(&mut self.c08);
            let mut old = Reader::new(&active.losses.retired);
            let previous = induction_stage(&old.fixed::<8>()?)
                .filter(|s| *s >= InductionStage::ArkBody && *s <= InductionStage::Onward)
                .ok_or(invalid)?;
            self.c08.seed_key = active.seed_key;
            self.c08.losses = active.losses.original();
            self.decode_ark_history(&mut old, previous)?;
            if !old.finished() || !self.wayfarer_ark_destroyed() {
                return Err(invalid);
            }
            let ark = self.c08.ark.as_ref().ok_or(invalid)?;
            ark.validate(active.seed_key.ok_or(invalid)?, self)?;
            self.c08.ark_body.ok_or(invalid)?.validate(ark, self)?;
            self.validate_active_ark_leg()?;
            self.validate_induction_hits(true)?;
            active.losses.refund = self
                .wayfarer_ark_fuel_purchase()
                .map_or(10_000, |p| p.escrow_after);
            self.c08 = active;
        }
        self.decode_ark_history(r, stage)
    }
    fn decode_ark_history(
        &mut self,
        r: &mut Reader<'_>,
        stage: InductionStage,
    ) -> Result<(), SaveError> {
        use super::c08_induction as c08;
        if stage >= InductionStage::Ark {
            self.c08.ark = Some(c08::ark::Registration::decode(r)?);
        }
        if stage >= InductionStage::ArkBody {
            self.c08.ark_body = Some(c08::ark_body::Admission::decode(r)?);
        }
        if stage >= InductionStage::Charge && (stage < InductionStage::Opening || r.bool()?) {
            self.c08.first_leg.charge = Some(c08::ark_drive::Charge::decode(r)?);
        }
        if stage >= InductionStage::Opening && (stage < InductionStage::Motion || r.bool()?) {
            self.c08.first_leg.opening = Some(c08::ark_passage::Opening::decode(r)?);
        }
        if stage >= InductionStage::Motion {
            self.c08.first_leg.motion = c08::ark_motion::Motion::decode(r)?;
        }
        if stage >= InductionStage::Arrival {
            self.c08.first_leg.arrival = Some(c08::ark_arrival::Arrival::decode(r)?);
        }
        if stage >= InductionStage::Berth {
            self.c08.first_leg.course = c08::ark_berth::Course::decode(r, self)?;
        }
        self.decode_induction_outbound(r, stage)
    }

    fn decode_induction_outbound(
        &mut self,
        r: &mut Reader<'_>,
        stage: InductionStage,
    ) -> Result<(), SaveError> {
        use super::c08_induction as c08;

        if stage >= InductionStage::Fuel {
            self.c08.ark_purchase = Some(c08::ark_fuel::Purchase::decode(r, self)?);
        }
        if stage >= InductionStage::Relaunch {
            self.validate_active_ark_leg()?;
            self.c08.ark_relaunch = Some(c08::ark_relaunch::Relaunch::decode(r, self)?);
        }
        if stage >= InductionStage::Egress {
            self.c08.ark_egress = c08::ark_motion::Motion::decode(r)?;
            self.validate_ark_egress()?;
        }
        if stage >= InductionStage::Onward {
            self.decode_final_ark_leg(r)?;
        }
        if stage >= InductionStage::CrewLog {
            let first = c08::crew_log::Registration::decode(r, self)?;
            self.c08.crew_log = Some(first);
            if r.bool()? {
                let admission = c08::crew_log::Registration::decode(r, self)?;
                if !admission.follows(first) {
                    return Err(SaveError::InvalidState("C08 Cevilis local admission"));
                }
                self.c08.crew_admission = Some(admission);
            }
        }
        if stage >= InductionStage::Recorder {
            self.c08.recorder = Some(c08::recorder::Capture::decode(r, self)?);
        }
        if stage >= InductionStage::Rescue {
            self.c08.rescue = Some(c08::rescue::Escort::decode(r, self)?);
        }
        if stage >= InductionStage::RescueFlight {
            self.decode_rescue_journey(r)?;
        }
        if stage >= InductionStage::Utility {
            self.c08.utility = Some(c08::utility::Authorization::decode(r, self)?);
            if stage >= InductionStage::Exchange {
                self.decode_exchange(r)?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_practice_incidents(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
    ) -> Result<(), SaveError> {
        for attempt in practice::lifecycle::lessons(practice, history) {
            if let Some(last) = self.combat_snapshot().and_then(|s| s.last_ordinary_impact)
                && attempt.accepts_incident(last)
                && attempt.ordinary_hit.is_none()
            {
                return Err(SaveError::InvalidState("ordinary hit was removed from T02"));
            }
            if let Some(hit) = attempt.ordinary_hit {
                hit.validate(self)?;
                if self
                    .combat_snapshot()
                    .and_then(|s| s.last_ordinary_impact)
                    .is_none_or(|last| {
                        hit.incident > last.incident
                            || hit.physical_tick > last.physical_tick
                            || (hit.incident == last.incident && hit != last)
                    })
                {
                    return Err(SaveError::InvalidState(
                        "T02 ordinary hit has no accepted incident",
                    ));
                }
            }
        }
        Ok(())
    }
    fn validate_saved_world(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
        trace: Option<practice::PracticeAttemptId>,
        lesson: &flight_reception::State,
        commerce: &Commerce<'_>,
    ) -> Result<crate::navigation::SavedNavigationSummary, SaveError> {
        if self.solar.encoded_len() > self.solar.file_limit()
            || self.escort_budget() > MAX_ESCORT_HISTORY_BYTES
        {
            return Err(SaveError::TooLarge);
        }
        let navigation = self.navigation.ok_or(SaveError::NoCommander)?;
        let account = commerce.account.ok_or(SaveError::NoCommander)?;
        let session = self
            .freight_session
            .as_ref()
            .ok_or(SaveError::NoCommander)?;
        let markets = commerce.markets.ok_or(SaveError::NoCommander)?;
        self.warrant.validate(self)?;
        self.discovery.validate(self)?;
        self.glass_hits.validate(self)?;
        self.glass_readings.validate(self)?;
        self.glass_case.validate(self)?;
        self.outer.validate(self)?;
        if let Some(permission) = self.glass_meridian {
            permission.validate(self)?;
        }
        let catalogue = self
            .navigation_catalogue
            .as_ref()
            .ok_or(SaveError::NoCommander)?;
        let station = self.station_data.as_ref().ok_or(SaveError::NoCommander)?;
        self.validate_saved_pose(station)?;
        let nav = navigation.validate_save(
            catalogue,
            self.state.mode,
            self.state.tick,
            account.fuel_tenths(),
        )?;
        if self.state.motion_refusal == Some(MotionRefusal::CharterFixtureContact)
            && self.charter_fixtures().iter().all(Option::is_none)
        {
            return Err(SaveError::InvalidState(
                "charter fixture contact without apparatus",
            ));
        }
        self.validate_charter_case(nav)?;
        self.validate_saved_induction(nav)?;
        if let Some(s) = &self.survey {
            s.validate(self)?;
        }
        self.solar.validate(self, account, commerce.modular)?;
        self.ecm.validate(self, commerce.modular)?;
        self.validate_saved_navigation_route()?;
        if !self.damage.enabled() {
            self.damage.validate_resources(self, nav.dock_sequence)?;
        }
        // Refuse unbound reducer damage with its established boundary before the
        // missile graph checks the numeric shield result against retained origins.
        self.combat.validate_damage_boundary(self)?;
        // Use all candidate owners together before publishing or opening the save.
        let (records, active) = self.projected_service_occupancy(
            lesson,
            practice,
            history,
            commerce.lesson,
            commerce.modular,
        );
        if records > super::flight_reception::MAX_RECORDS
            || active > super::flight_reception::MAX_ACTIVE
        {
            return Err(SaveError::InvalidState("original service capacity"));
        }
        self.validate_practice_ledger(practice, history, trace, nav)?;
        // Preserve the established lesson-specific refusal before the newly exact
        // shared player-pool replay checks the same altered weapon resources.
        for attempt in practice::lifecycle::lessons(practice, history) {
            attempt.validate(nav, navigation, self.state, station, self)?;
        }
        if self.defensive.beacons_live()
            && practice.is_some_and(practice::Practice::has_live_beacons)
        {
            return Err(SaveError::InvalidState("two live practice ranges"));
        }
        self.defensive.validate(self, nav)?;
        lesson.validate(self, nav)?;
        commerce.lesson.validate(self, commerce, nav)?;
        let modular = commerce.modular.ledger(self, account)?;
        if modular.shield_grade() != Some(self.combat.shields().grade()) {
            return Err(SaveError::InvalidState(
                "shield banks do not match the fitted module",
            ));
        }
        let fitted_drive = modular
            .drive()
            .ok_or(SaveError::InvalidState("missing fitted drive"))?;
        navigation.validate_pending_reach(catalogue, modular.jump_reach_ly(), fitted_drive)?;
        self.jump_journal.validate(
            navigation,
            catalogue,
            self.state.tick,
            self.combat.physical_tick(),
            &modular.navigation_changes,
            fitted_drive.1,
        )?;
        self.validate_refuel_berths(navigation, nav, markets)?;
        let ammunition = commerce.ammunition.ledger_with_module_count(
            self,
            account,
            commerce.modular.paid_count(),
        )?;
        if self.xyzzy_medusa_active()
            && ammunition
                .items
                .iter()
                .any(|item| item.pylon.is_some_and(|p| p >= 5))
        {
            return Err(SaveError::InvalidState("missile outside Medusa rack"));
        }
        self.validate_saved_weapons(practice, history, nav, &modular)?;
        session.validate_save(navigation.dock())?;
        self.validate_saved_services()?;
        let domain = account.validate_saved_domain(
            &session.state,
            nav,
            session.epoch(),
            self.cold_chain.active()
                + self.seeds.tonnes()
                + self.repair_loop.tonnes()
                + self.field_relief.tonnes()
                + self.record_recovery.reserved()
                + self.extraction.as_ref().map_or(0, |s| s.tonnes())
                + self.pell_tonnes()
                + self.isolation_cargo()
                + self.c08.active_tonnes()
                + self.outer.tonnes()
                + self.glass_case.tonnes(),
        )?;
        self.validate_saved_traffic(nav, station, markets, commerce.modular)?;
        if markets
            .bulk_trade_revisions()
            .any(|revision| !self.xyzzy.full_medusa_at(revision))
        {
            return Err(SaveError::InvalidState(
                "bulk trade before Singularity Store",
            ));
        }
        let intakes = self.cargo_intakes(commerce.modular);
        let services = markets.validate_save_with_intakes(
            nav.owner,
            account.hold_capacity(),
            if self.xyzzy.full_medusa_at(account.revision()) {
                crate::medusa_tuning::SINGULARITY_TONNES
            } else {
                account.equipment_state().historical_capacity()
            },
            if self.traffic.enabled() {
                self.traffic.flows()
            } else {
                crate::traffic::Flows::default()
            },
            &intakes,
        )?;
        let emp = commerce.emp.validate(self, account, commerce.modular)?;
        commerce.modular.validate_salvage(self, account)?;
        commerce
            .modular
            .validate_capacity_history(self, account, markets, commerce.lesson)?;
        self.contribution.validate(self)?;
        let secret = self.xyzzy.validate(self, account, commerce)?;
        let pending_jump = navigation.pending_timing(
            self.state.tick,
            self.combat.physical_tick(),
            fitted_drive.1,
        )?;
        commerce.modular.validate_pending_freight(pending_jump)?;
        commerce.modular.validate_test_custody_history(
            self,
            account,
            commerce.emp,
            commerce.lesson,
            pending_jump,
        )?;
        validate_accounting(
            domain,
            services,
            nav,
            self.combat.penalties(),
            intakes.len() as u64,
            (
                (self.contribution.count() * super::mutual_contribution::DONATION_TENTHS)
                    .checked_add(ammunition.paid + self.outer.spent())
                    .ok_or(SaveError::InvalidState("contribution total"))?
                    .checked_add(modular.paid)
                    .and_then(|paid| paid.checked_add(modular.bonds_paid()))
                    .and_then(|paid| paid.checked_add(emp.0))
                    .ok_or(SaveError::InvalidState("paid equipment overflow"))?,
                ammunition
                    .extra_revisions
                    .checked_add(self.warrant.revisions())
                    .and_then(|n| n.checked_add(u64::from(self.contribution.count())))
                    .ok_or(SaveError::SequenceExhausted)?
                    .checked_add(modular.revision)
                    .and_then(|revisions| revisions.checked_add(modular.contract_totals().1))
                    .and_then(|revisions| revisions.checked_add(modular.passenger_totals().1))
                    .and_then(|revisions| revisions.checked_add(emp.1))
                    .and_then(|revisions| {
                        revisions.checked_add(
                            self.cold_chain.revisions()
                                + self.seeds.revisions()
                                + self.repair_loop.revisions()
                                + self.field_relief.account_events().count() as u64
                                + self.record_recovery.account_events().count() as u64
                                + self.extraction.as_ref().map_or(0, |s| s.revisions())
                                + self
                                    .isolation
                                    .as_ref()
                                    .map_or(0, |s| s.events().count() as u64)
                                + self.pell.as_ref().map_or(0, |s| s.events().count() as u64)
                                + self
                                    .survey
                                    .as_ref()
                                    .map_or(0, |s| 1 + u64::from(s.received())),
                        )
                    })
                    .and_then(|revisions| {
                        revisions.checked_add(
                            self.c08.account_events().count() as u64
                                + self.outer.events().count() as u64
                                + self.glass_case.account_events().count() as u64,
                        )
                    })
                    .ok_or(SaveError::SequenceExhausted)?,
                modular
                    .passenger_totals()
                    .0
                    .checked_add(
                        self.c08.exchange.reward()
                            + self.outer.reward()
                            + self.glass_case.reward()
                            + self.cold_chain.income()
                            + self.seeds.income()
                            + self.repair_loop.income()
                            + self.field_relief.income()
                            + 6500 * u32::from(self.recorder_complete()),
                    )
                    .and_then(|income| income.checked_add(modular.contract_totals().0))
                    .and_then(|income| {
                        income.checked_add(self.extraction.as_ref().map_or(0, |s| s.income()))
                    })
                    .and_then(|income| {
                        income.checked_add(self.pell.as_ref().map_or(0, |s| s.reward()))
                    })
                    .and_then(|income| {
                        income.checked_add(self.isolation.as_ref().map_or(0, |s| s.reward()))
                    })
                    .and_then(|income| {
                        income.checked_add(if self.survey.as_ref().is_some_and(|s| s.received()) {
                            super::consented_survey::REWARD
                        } else {
                            0
                        })
                    })
                    .and_then(|income| income.checked_add(self.warrant.rewards()))
                    .ok_or(SaveError::SequenceExhausted)?,
            ),
            (
                secret,
                (
                    self.solar
                        .receipts()
                        .map(|receipt| u64::from(receipt.added))
                        .sum(),
                    self.solar.receipt_count() as u64,
                ),
            ),
        )?;
        self.validate_saved_berth_pose(navigation)?;
        Ok(nav)
    }

    fn validate_saved_pose(&self, station: &OriginalStationData) -> Result<(), SaveError> {
        validate_flight_speed(&self.state, self.flight_dynamics().flight_rates().0)?;
        if self.celestial_snapshot().is_some_and(|scene| {
            [scene.planet, scene.sun].into_iter().any(|body| {
                body.blocks_motion(
                    self.state.position,
                    self.state.position,
                    station.player_radius(),
                )
            })
        }) {
            return Err(SaveError::InvalidState(
                "player intersects physical celestial surface",
            ));
        }
        if self.state.station != Some(station.station_pose()) || self.state.navigation.is_some() {
            return Err(SaveError::InvalidState(
                "immutable station or derived navigation",
            ));
        }
        Ok(())
    }

    fn validate_refuel_berths(
        &self,
        navigation: NavigationState,
        nav: crate::navigation::SavedNavigationSummary,
        markets: &StationMarkets,
    ) -> Result<(), SaveError> {
        for (berth, tick) in markets.orbital_refuel_berths() {
            if berth.owner() != navigation.owner()
                || berth.ship() != navigation.ship()
                || berth.sequence() > nav.dock_sequence
                || berth.visit() > nav.visit
                || tick > self.state.tick
            {
                return Err(SaveError::InvalidState("orbital refuel berth"));
            }
            self.jump_journal.validate_passenger_berth(berth, tick)?;
        }
        Ok(())
    }

    fn validate_saved_weapons(
        &self,
        practice: Option<practice::Practice>,
        history: &[practice::Practice],
        nav: crate::navigation::SavedNavigationSummary,
        modular: &super::modular::Ledger,
    ) -> Result<(), SaveError> {
        self.missiles
            .validate(self, practice, history, nav.dock_sequence)?;
        self.combat.validate(self)?;
        modular.validate_passenger_hull_losses(self)?;
        if !self.damage.enabled() {
            self.validate_practice_incidents(practice, history)?;
            if self
                .missiles
                .has_undocked_player_hit(practice, history, nav.dock_sequence)
            {
                self.pulse
                    .validate_damaged_save(self.state.tick, self.state.mode, nav.launches)?;
            } else {
                self.pulse
                    .validate_save(self.state.tick, self.state.mode, nav.launches)?;
            }
        }
        Ok(())
    }

    fn validate_saved_services(&self) -> Result<(), SaveError> {
        self.utility_berths.validate(self)?;
        self.utility_condition.validate(self)?;
        if let Some(birth) = self.utility_birth {
            birth.validate(self)?;
        }
        self.cold_chain.validate(self)?;
        self.seeds.validate(self)?;
        self.repair_loop.validate(self)?;
        self.record_recovery.validate(self)?;
        self.field_relief.validate(self)?;
        if let Some(s) = &self.isolation {
            s.validate(self)?;
        }
        if let Some(pell) = &self.pell {
            pell.validate(self)?;
        }
        if let Some(s) = &self.extraction {
            s.validate(self)?;
        }
        Ok(())
    }

    fn validate_saved_traffic(
        &self,
        nav: crate::navigation::SavedNavigationSummary,
        station: &OriginalStationData,
        markets: &StationMarkets,
        modular: &super::modular::State,
    ) -> Result<(), SaveError> {
        if !self.damage.enabled() && !self.traffic.player_hits().is_empty() {
            return Err(SaveError::InvalidState(
                "NPC player hit has no resource birth provenance",
            ));
        }
        self.traffic.validate_with_hull_change(
            nav.owner,
            self.state.tick,
            self.combat.emissions,
            station,
            markets,
            self.xyzzy_medusa_issue().map(|(dock, _, _)| dock.visit()),
        )?;
        self.validate_traffic_player_scenes()?;
        self.occupied_salvage.validate(self, modular)?;
        self.validate_npc_missile_receipts()?;
        self.validate_mining_work(modular)?;
        if self.state.mode != FlightMode::Docked {
            let pose = super::flight_pose(self.state.position, self.state.orientation)
                .ok_or(SaveError::InvalidState("traffic player pose"))?;
            if !self.traffic_motion_clear(pose, pose) {
                return Err(SaveError::InvalidState(
                    "saved player hull intersects traffic",
                ));
            }
        }
        Ok(())
    }

    fn validate_saved_berth_pose(&self, navigation: NavigationState) -> Result<(), SaveError> {
        if navigation
            .dock()
            .is_some_and(|dock| dock.origin() == crate::navigation::DockOrigin::InitialStart)
            && (self.state.position != [0.0; 3] || self.state.orientation != [0.0, 0.0, 0.0, 1.0])
        {
            return Err(SaveError::InvalidState("initial dock pose"));
        }
        if self.state.mode == FlightMode::Docked && self.state.speed != 0.0 {
            return Err(SaveError::InvalidState("docked speed"));
        }
        Ok(())
    }

    fn validate_saved_induction(
        &self,
        nav: crate::navigation::SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        let Some(commission) = self.c08.commission else {
            return Ok(());
        };
        commission.validate(self, nav)?;
        let Some(sample) = self.c08.sample else {
            return Ok(());
        };
        sample.validate(commission, self)?;
        let Some(cassette) = self.c08.cassette else {
            return Ok(());
        };
        cassette.validate_workshop(sample, self)?;
        let Some(key) = self.c08.seed_key else {
            return Ok(());
        };
        key.validate_key(cassette, self)?;
        let Some(ark) = &self.c08.ark else {
            return Ok(());
        };
        ark.validate(key, self)?;
        if self.c08.losses.reserve() {
            self.validate_replacement()?;
        }
        self.validate_induction_hits(false)?;
        if let Some(body) = self.c08.ark_body {
            body.validate(ark, self)?;
            self.validate_active_ark_leg()?;
        }
        Ok(())
    }

    fn validate_charter_case(
        &self,
        nav: crate::navigation::SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        if let Some(mandate) = self.charter_mandate() {
            mandate.validate(self, nav)?;
            if let Some(deployment) = &self.charter_inquiry.deployment {
                deployment.validate(self, mandate)?;
                self.charter_inquiry.measurements.validate(self)?;
                self.charter_inquiry.bench.validate(self)?;
                if let Some(proof) = &self.charter_inquiry.proof {
                    proof.validate(self)?;
                    if let Some(a) = self.charter_inquiry.audit {
                        a.validate(self, false)?;
                    }
                    if let Some(c) = self.charter_inquiry.closed {
                        c.validate(self, true)?;
                    }
                }
            }
        }
        Ok(())
    }
}
fn read_practice(
    r: &mut Reader<'_>,
    version: u16,
) -> Result<Option<practice::Practice>, SaveError> {
    let reception = r.option(practice::reception::Reception::decode)?;
    let mut practice = r.option(|r| practice::Practice::decode(r, version))?;
    match (practice.as_mut(), reception) {
        (Some(practice), Some(reception)) => practice.reception = reception,
        (None, None) => {}
        _ => return Err(SaveError::InvalidEncoding),
    }
    Ok(practice)
}

fn validate_accounting(
    d: SavedDomainSummary,
    s: SavedServiceSummary,
    nav: crate::navigation::SavedNavigationSummary,
    penalties: u8,
    intake_revisions: u64,
    equipment_and_contracts: (u32, u64, u32),
    (secret, solar): (super::xyzzy::Terms, (u64, u64)),
) -> Result<(), SaveError> {
    let (ammunition_paid, ammunition_revisions, station_contract_reward) = equipment_and_contracts;
    let income = 7200_u128
        + u128::from(station_contract_reward)
        + u128::from(d.completed) * u128::from(crate::freight::REWARD_TENTHS)
        + u128::from(s.credited);
    let income = adjust_secret_cash(income, secret.cash_adjustment)?;
    let fuel = 130_u128 + u128::from(s.refilled_units) + secret.fuel_supplied + u128::from(solar.0);
    let available_gross = 7200_u128
        + u128::from(station_contract_reward)
        + u128::from(d.completed) * u128::from(crate::freight::REWARD_TENTHS)
        + s.gross_credit;
    let available_gross = adjust_secret_cash(available_gross, secret.cash_adjustment)?;
    if s.gross_credit != u128::from(s.credited) && available_gross <= u128::from(u32::MAX) {
        return Err(SaveError::InvalidState(
            "unjustified market credit saturation",
        ));
    }
    let paid = u128::from(s.paid) + u128::from(d.equipment_paid) + u128::from(ammunition_paid);
    if income < paid
        || income - paid != u128::from(d.credits)
        || fuel < u128::from(nav.fuel_spent)
        || fuel - u128::from(nav.fuel_spent) != u128::from(d.fuel)
        || u64::from(d.food) != s.food
        || d.other_commodities != s.other_commodities
        || !combat::legal_reachable(d.legal, s.possible_legal_bits, penalties)
        || (d.legal != 0 && d.launches == 0)
        || u128::from(d.revision)
            != u128::from(d.freight_revision)
                + u128::from(secret.revisions)
                + u128::from(solar.1)
                + u128::from(intake_revisions)
                + u128::from(s.revision)
                + u128::from(nav.jumps)
                + u128::from(d.equipment_revision)
                + u128::from(d.consumed_missiles)
                + u128::from(
                    ammunition_revisions
                        .checked_sub(u64::from(d.consumed_missiles))
                        .ok_or(SaveError::InvalidState("missile fit revision"))?,
                )
    {
        return Err(SaveError::InvalidState(
            "wallet, cargo, fuel or payment chronology",
        ));
    }
    Ok(())
}
fn adjust_secret_cash(value: u128, adjustment: i128) -> Result<u128, SaveError> {
    if adjustment >= 0 {
        value.checked_add(adjustment as u128)
    } else {
        value.checked_sub(adjustment.unsigned_abs())
    }
    .ok_or(SaveError::InvalidState("XYZZY cash reset chronology"))
}
pub(super) fn write_flight(w: &mut Writer, s: &Snapshot) {
    for p in s.position {
        w.f32(p);
    }
    for q in s.orientation {
        w.f32(q);
    }
    w.f32(s.speed);
    w.u64(s.tick);
    w.u8(match s.mode {
        FlightMode::Docked => 0,
        FlightMode::Launching => 1,
        FlightMode::Flight => 2,
    });
    w.u8(match s.motion_refusal {
        None => 0,
        Some(MotionRefusal::StationContact) => 1,
        Some(MotionRefusal::EntryConditions) => 2,
        Some(MotionRefusal::CelestialContact) => 3,
        Some(MotionRefusal::NpcContact) => 4,
        Some(MotionRefusal::AsteroidContact) => 5,
        Some(MotionRefusal::CharterFixtureContact) => 6,
    });
}
pub(super) fn read_flight(r: &mut Reader<'_>, version: u16) -> Result<Snapshot, SaveError> {
    let position = r.array(|r| r.f32())?;
    let orientation = r.array(|r| r.f32())?;
    let speed = r.f32()?;
    let tick = r.u64()?;
    let mode = match r.u8()? {
        0 => FlightMode::Docked,
        1 => FlightMode::Launching,
        2 => FlightMode::Flight,
        _ => return Err(SaveError::InvalidEncoding),
    };
    let motion_refusal = match r.u8()? {
        0 => None,
        1 => Some(MotionRefusal::StationContact),
        2 => Some(MotionRefusal::EntryConditions),
        3 => Some(MotionRefusal::CelestialContact),
        4 if version >= 15 => Some(MotionRefusal::NpcContact),
        5 if version >= 16 => Some(MotionRefusal::AsteroidContact),
        6 if version >= 16 => Some(MotionRefusal::CharterFixtureContact),
        _ => return Err(SaveError::InvalidEncoding),
    };
    Ok(Snapshot {
        position,
        orientation,
        speed,
        tick,
        mode,
        station: None,
        navigation: None,
        motion_refusal,
    })
}
pub(super) fn validate_flight(world: &World, s: &Snapshot) -> Result<(), SaveError> {
    let maximum = if world
        .xyzzy
        .first_alien_outfit()
        .is_some_and(|(_, tick)| s.tick > tick)
    {
        crate::medusa_tuning::IMPULSE_RATES.0
    } else if world
        .xyzzy_medusa_issue()
        .is_some_and(|(_, tick, _)| s.tick > tick)
    {
        super::PlayerHullKind::Medusa.flight_rates().0
    } else {
        MAX_SPEED
    };
    validate_flight_speed(s, maximum)
}
pub(super) fn validate_flight_speed(s: &Snapshot, max_speed: f32) -> Result<(), SaveError> {
    let norm = s.orientation.iter().map(|v| v * v).sum::<f32>();
    let travel_bound = 16000.0
        + s.tick as f64
            * f64::from(max_speed * DISTANCE_PER_SPEED_UNIT * FIXED_DELTA_SECONDS)
            * 1.1;
    if !s.speed.is_finite()
        || !(0.0..=max_speed).contains(&s.speed)
        || s.position
            .iter()
            .any(|v| !v.is_finite() || f64::from(v.abs()) > travel_bound)
        || !norm.is_finite()
        || (norm - 1.0).abs() > 1e-5
    {
        return Err(SaveError::InvalidState("flight pose/speed"));
    }
    Ok(())
}

/// Build an unsupported-version refusal input with the current payload and checksum.
#[cfg(test)]
pub(in crate::flight) fn unsupported_version_test_input(
    world: &World,
    version: u16,
) -> Result<Vec<u8>, SaveError> {
    assert_ne!(version, SAVE_VERSION);
    let mut bytes = world.save_bytes()?;
    bytes[8..10].copy_from_slice(&version.to_le_bytes());
    let end = bytes.len() - 8;
    let digest = checksum(&bytes[..end]);
    bytes[end..].copy_from_slice(&digest.to_le_bytes());
    Ok(bytes)
}

#[cfg(test)]
pub(in crate::flight) fn solar_trailer_removed_test_input(
    world: &World,
    genuine_legacy_header: bool,
) -> Result<Vec<u8>, SaveError> {
    let mut bytes = world.save_bytes()?;
    let length = world.solar.encoded_len();
    assert!(length > 0);
    let end = bytes.len() - 8 - length;
    assert_eq!(&bytes[end..end + 8], SOLAR_EXTENSION);
    bytes.truncate(end);
    if genuine_legacy_header {
        let start = 10 + CONTENT.len();
        bytes[start..start + 8]
            .copy_from_slice(&compiled_content_fingerprint(CONTENT).to_le_bytes());
    }
    let digest = checksum(&bytes);
    bytes.extend(digest.to_le_bytes());
    Ok(bytes)
}

/// Locate the current pulse field for semantic corruption tests without assuming
/// that the private NPC/resource extensions are absent. Verify both actual bytes.
#[cfg(test)]
pub(super) fn pulse_save_start(world: &World, bytes: &[u8]) -> usize {
    let mut extension = Writer::new();
    world.traffic.encode(&mut extension);
    world.damage.encode(&mut extension);
    world.mining.encode(&mut extension);
    world.jump_journal.encode(&mut extension);
    let extension_end = bytes.len() - 8;
    let extension_start = extension_end - extension.bytes.len();
    assert_eq!(
        &bytes[extension_start..extension_end],
        extension.bytes.as_slice()
    );
    let mut pulse = Writer::new();
    world.pulse.encode_save(&mut pulse);
    let start = extension_start - pulse.bytes.len();
    assert_eq!(&bytes[start..extension_start], pulse.bytes.as_slice());
    start
}

#[cfg(test)]
pub(super) fn combat_save_len(world: &World) -> usize {
    let mut w = Writer::new();
    world.combat.encode(&mut w);
    w.option(
        world.practice.and_then(|p| p.ordinary_hit).as_ref(),
        |w, hit| hit.encode(w),
    );
    w.bytes.len()
}

#[cfg(test)]
pub(super) use tests::assert_resealed_enlirin_fuel_refusal;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod paid_missile_format_tests {
    use super::*;
    #[test]
    fn unsupported_v11_label_refuses_without_replacing_current_state() {
        let world = World::new_commander(8401).unwrap_or_else(|e| panic!("{e:?}"));
        let old = unsupported_version_test_input(&world, 11).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(u16::from_le_bytes([old[8], old[9]]), 11);
        assert!(matches!(
            World::from_save_bytes(&old),
            Err(SaveError::UnsupportedVersion)
        ));
        let before = world.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
        let mut world = world;
        assert_eq!(
            world.restore_bytes(&old),
            Err(SaveError::UnsupportedVersion)
        );
        assert_eq!(
            world.save_bytes().unwrap_or_else(|e| panic!("{e:?}")),
            before
        );
    }
}
