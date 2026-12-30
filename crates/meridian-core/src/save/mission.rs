//! Charge disjoint records to the mission that owns them. Some records must
//! stay interleaved with the ship ledger to preserve transaction order.
use super::{SaveError, Writer};

pub const MAX_MISSION_BYTES: usize = 65_536;
const COUNT: usize = Mission::Induction as usize + 1;
pub const MAX_MISSION_HISTORY_BYTES: usize = COUNT * MAX_MISSION_BYTES;

#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum Mission {
    FlightReception,
    Practice,
    Defensive,
    Trade,
    Freight,
    Dispatch,
    Bonded,
    Passenger,
    Outlook,
    Evacuation,
    Warrant,
    OccupiedSalvage,
    Rescue,
    Pell,
    Survey,
    Isolation,
    Extraction,
    Contribution,
    Clinic,
    Seeds,
    Recorder,
    Relief,
    Repair,
    Charter,
    OtherCharter,
    Glass,
    C02,
    C03,
    C04,
    C05,
    C06,
    C07,
    Induction,
}

pub(crate) struct MissionBudget {
    used: [usize; COUNT],
    written: usize,
}

impl Default for MissionBudget {
    fn default() -> Self {
        Self {
            used: [0; COUNT],
            written: 0,
        }
    }
}

impl MissionBudget {
    pub(crate) fn reserve(&mut self, id: Mission, growth: usize) -> Result<(), SaveError> {
        self.check(id, growth)?;
        self.used[id as usize] += growth;
        Ok(())
    }

    pub(crate) fn remaining(&self, id: Mission) -> usize {
        MAX_MISSION_BYTES.saturating_sub(self.used[id as usize])
    }
    pub(crate) fn check(&self, id: Mission, growth: usize) -> Result<(), SaveError> {
        if self.used[id as usize].saturating_add(growth) > MAX_MISSION_BYTES {
            return Err(SaveError::TooLarge);
        }
        Ok(())
    }

    /// Only bytes actually written can
    /// be deducted from the shared ship and commander allowance.
    pub(crate) fn encoded_bytes(&self) -> Result<usize, SaveError> {
        if self.used.iter().any(|&n| n > MAX_MISSION_BYTES) {
            return Err(SaveError::TooLarge);
        }
        Ok(self.written)
    }
}

impl Writer {
    pub(crate) fn mission<T>(&mut self, id: Mission, encode: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.bytes.len();
        let result = encode(self);
        self.record_mission(id, start);
        result
    }

    pub(crate) fn tagged_mission<T>(
        &mut self,
        id: Mission,
        tag: &[u8; 8],
        encode: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.mission(id, |w| {
            w.bytes.extend(tag);
            encode(w)
        })
    }
    pub(crate) fn record_mission(&mut self, id: Mission, start: usize) {
        let len = self.bytes.len() - start;
        self.missions.used[id as usize] += len;
        self.missions.written += len;
    }
}

#[test]
fn independent_mission_records_share_no_unused_capacity() -> Result<(), SaveError> {
    let mut w = Writer::new();
    for id in [
        Mission::FlightReception,
        Mission::Practice,
        Mission::Defensive,
        Mission::Trade,
        Mission::Freight,
        Mission::Dispatch,
        Mission::Bonded,
        Mission::Passenger,
        Mission::Outlook,
        Mission::Evacuation,
        Mission::Warrant,
        Mission::OccupiedSalvage,
        Mission::Rescue,
        Mission::Pell,
        Mission::Survey,
        Mission::Isolation,
        Mission::Extraction,
        Mission::Contribution,
        Mission::Clinic,
        Mission::Seeds,
        Mission::Recorder,
        Mission::Relief,
        Mission::Repair,
        Mission::Charter,
        Mission::OtherCharter,
        Mission::Glass,
        Mission::C02,
        Mission::C03,
        Mission::C04,
        Mission::C05,
        Mission::C06,
        Mission::C07,
        Mission::Induction,
    ] {
        w.mission(id, |w| w.bytes.extend(vec![1; MAX_MISSION_BYTES - 1]));
        w.mission(id, |w| w.u8(2));
        assert_eq!(w.missions.check(id, 1), Err(SaveError::TooLarge));
    }
    assert_eq!(w.missions.encoded_bytes()?, MAX_MISSION_HISTORY_BYTES);
    assert_eq!(w.bytes.len(), MAX_MISSION_HISTORY_BYTES);
    let mut w = Writer::new();
    w.missions.reserve(Mission::Warrant, MAX_MISSION_BYTES)?;
    assert!(w.bytes.is_empty());
    assert_eq!(w.missions.encoded_bytes()?, 0);
    w.missions.check(Mission::Glass, MAX_MISSION_BYTES)?;
    w.mission(Mission::Warrant, |w| w.u8(0));
    assert_eq!(w.missions.encoded_bytes(), Err(SaveError::TooLarge));
    Ok(())
}
