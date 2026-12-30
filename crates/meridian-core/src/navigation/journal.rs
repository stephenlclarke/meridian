//! Exact completed hyperspace legs from the initial commander state.
use super::{
    DockContext, DriveGrade, FUEL_CAPACITY, NavigationState, OriginalNavigation,
    STOCK_JUMP_REACH_LY, SystemId,
    persistence::{read_system, write_system},
    stock_jump_fuel_cost,
};
use crate::save::{MAX_SAVE_BYTES, Reader, SaveError, Writer};

const INVALID: SaveError = SaveError::InvalidState("completed jump journal");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationGrade {
    Empty,
    Basic,
    Intermediate,
    Advanced,
}
impl NavigationGrade {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Empty => "No computer",
            Self::Basic => "Basic",
            Self::Intermediate => "Intermediate",
            Self::Advanced => "Advanced",
        }
    }

    pub fn planning_radius_ly(self) -> Option<f64> {
        self.planning_radius_with_capacity(FUEL_CAPACITY)
    }
    pub fn planning_radius_with_capacity(self, capacity: u16) -> Option<f64> {
        let tank = f64::from(capacity) / 10.0;
        match self {
            Self::Empty => Some(0.0),
            Self::Basic => Some(tank + 7.0),
            Self::Intermediate => Some(tank + 14.0),
            Self::Advanced => None,
        }
    }

    pub(crate) fn module_reach_ly(self) -> Option<u8> {
        match self {
            Self::Empty => None,
            Self::Basic => Some(7),
            Self::Intermediate => Some(14),
            Self::Advanced => Some(21),
        }
    }
    pub(crate) fn reach_ly(self) -> f64 {
        self.module_reach_ly().map_or(STOCK_JUMP_REACH_LY, |reach| {
            f64::from(reach).max(STOCK_JUMP_REACH_LY)
        })
    }
    pub(super) fn tag(self) -> u8 {
        match self {
            Self::Empty => 0,
            Self::Basic => 1,
            Self::Intermediate => 2,
            Self::Advanced => 3,
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Self::from_tag(r.u8()?)
    }
    fn from_tag(tag: u8) -> Result<Self, SaveError> {
        match tag {
            0 => Ok(Self::Empty),
            1 => Ok(Self::Basic),
            2 => Ok(Self::Intermediate),
            3 => Ok(Self::Advanced),
            _ => Err(SaveError::InvalidEncoding),
        }
    }
}

pub(crate) struct NavigationFitChange {
    pub(crate) dock: DockContext,
    pub(crate) tick: u64,
    pub(crate) grade: NavigationGrade,
    pub(crate) drive: DriveGrade,
    pub(crate) fuel_storage_count: u8,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CompletedJump {
    source: SystemId,
    destination: SystemId,
    debit: u16,
    source_visit: u64,
    arrival_tick: u64,
    grade: NavigationGrade,
    drive: DriveGrade,
    account_revision: u64,
    physical_tick: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JumpTiming {
    pub(crate) source: SystemId,
    pub(crate) destination: SystemId,
    pub(crate) visit: u64,
    pub(crate) departure_tick: u64,
    pub(crate) departure_clock: u64,
    pub(crate) arrival_tick: u64,
    pub(crate) arrival_clock: u64,
    pub(crate) spool: u32,
}
/// Navigation seals this at its actual accepted command, independently of
/// the local ECM visit history. It remains even when a physical berth cancels
/// the spool, so a later receipt cannot move the original departure clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EcmJumpStart {
    pub(crate) source: SystemId,
    pub(crate) destination: SystemId,
    pub(crate) visit: u64,
    pub(crate) tick: u64,
    pub(crate) clock: u64,
    pub(crate) spool: u32,
    pub(crate) before_activation: Option<u16>,
}
impl EcmJumpStart {
    const ENCODED_SIZE: usize = 36;
    fn encode(self, w: &mut Writer) {
        write_system(w, self.source);
        write_system(w, self.destination);
        w.u64(self.visit);
        w.u64(self.tick);
        w.u64(self.clock);
        w.u32(self.spool);
        w.u16(self.before_activation.unwrap_or(0));
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            source: read_system(r)?,
            destination: read_system(r)?,
            visit: r.u64()?,
            tick: r.u64()?,
            clock: r.u64()?,
            spool: r.u32()?,
            before_activation: match r.u16()? {
                0 => None,
                n => Some(n),
            },
        })
    }
    fn matches(self, timing: JumpTiming) -> bool {
        self.source == timing.source
            && self.destination == timing.destination
            && self.visit == timing.visit
            && self.tick == timing.departure_tick
            && self.clock == timing.departure_clock
            && self.spool == timing.spool
    }
}
impl CompletedJump {
    pub(crate) const ENCODED_SIZE: usize = 41;

    pub(crate) fn arrived(
        source: NavigationState,
        arrived: NavigationState,
        debit: u16,
        tick: u64,
        grades: (NavigationGrade, DriveGrade),
        account_revision: u64,
        physical_tick: u64,
    ) -> Self {
        Self {
            source: source.system,
            destination: arrived.system,
            debit,
            source_visit: source.visit,
            arrival_tick: tick,
            grade: grades.0,
            drive: grades.1,
            account_revision,
            physical_tick,
        }
    }
    fn encode(self, w: &mut Writer) {
        write_system(w, self.source);
        write_system(w, self.destination);
        w.u16(self.debit);
        w.u64(self.source_visit);
        w.u64(self.arrival_tick);
        // Basic drive is tag zero; retain the existing v17 record length and stock bytes.
        w.u8(self.grade.tag() | (self.drive.tag() << 2));
        w.u64(self.account_revision);
        w.u64(self.physical_tick);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let source = read_system(r)?;
        let destination = read_system(r)?;
        let debit = r.u16()?;
        let source_visit = r.u64()?;
        let arrival_tick = r.u64()?;
        let grades = r.u8()?;
        Ok(Self {
            source,
            destination,
            debit,
            source_visit,
            arrival_tick,
            grade: NavigationGrade::from_tag(grades & 3)?,
            drive: DriveGrade::from_tag(grades >> 2)?,
            account_revision: r.u64()?,
            physical_tick: r.u64()?,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct JumpJournal {
    legs: Vec<CompletedJump>,
    ecm_starts: Vec<EcmJumpStart>,
}
impl JumpJournal {
    const MAX_LEGS: usize = MAX_SAVE_BYTES / CompletedJump::ENCODED_SIZE;
    const MAX_ECM_STARTS: usize = MAX_SAVE_BYTES / EcmJumpStart::ENCODED_SIZE;
    const ECM_START_FLAG: u16 = 1 << 15;

    pub(crate) fn has_room(&self) -> bool {
        self.legs.len() < Self::MAX_LEGS
    }
    pub(crate) fn append(&mut self, leg: CompletedJump) {
        self.legs.push(leg);
    }
    pub(crate) fn ecm_starts(&self) -> impl Iterator<Item = EcmJumpStart> + '_ {
        self.ecm_starts.iter().copied()
    }
    pub(crate) fn ecm_start_growth(&self) -> Option<usize> {
        (self.ecm_starts.len() < Self::MAX_ECM_STARTS)
            .then_some(EcmJumpStart::ENCODED_SIZE + if self.ecm_starts.is_empty() { 2 } else { 0 })
    }
    pub(crate) fn append_ecm_start(&mut self, start: EcmJumpStart) {
        self.ecm_starts.push(start);
    }
    /// Original main orbitals loaded on this career, in first-visit order.
    /// A completed jump installs the original station scene before publishing the leg.
    pub(crate) fn visited_systems(&self, through: u64) -> Vec<SystemId> {
        let mut seen = std::collections::HashSet::from([SystemId::AVENOR]);
        std::iter::once(SystemId::AVENOR)
            .chain(
                self.legs
                    .iter()
                    .take_while(|leg| leg.arrival_tick <= through)
                    .map(|leg| leg.destination)
                    .filter(|id| seen.insert(*id)),
            )
            .collect()
    }

    /// The original calendar advances by d² hours on each completed original-world jump.
    pub(crate) fn travel_seconds_between(
        &self,
        clock: u64,
        end_clock: u64,
        catalogue: &super::OriginalNavigation,
    ) -> Option<f64> {
        self.legs
            .iter()
            .filter(|leg| leg.physical_tick > clock && leg.physical_tick <= end_clock)
            .try_fold(0.0, |total, leg| {
                let distance = catalogue
                    .travel_distance(leg.source, leg.destination)
                    .ok()?;
                Some(total + distance.powi(2) * 3600.0)
            })
    }

    pub(crate) fn completed_timing(&self, visit: u64) -> Result<Option<JumpTiming>, SaveError> {
        let Some(leg) = self.legs.iter().find(|leg| leg.source_visit == visit) else {
            return Ok(None);
        };
        let spool = leg.drive.spool_ticks();
        Ok(Some(JumpTiming {
            source: leg.source,
            destination: leg.destination,
            visit,
            departure_tick: leg
                .arrival_tick
                .checked_sub(u64::from(spool))
                .ok_or(INVALID)?,
            departure_clock: leg
                .physical_tick
                .checked_sub(u64::from(spool))
                .ok_or(INVALID)?,
            arrival_tick: leg.arrival_tick,
            arrival_clock: leg.physical_tick,
            spool,
        }))
    }
    pub(crate) fn encode(&self, w: &mut Writer) {
        w.u16(
            self.legs.len() as u16
                | if self.ecm_starts.is_empty() {
                    0
                } else {
                    Self::ECM_START_FLAG
                },
        );
        for leg in &self.legs {
            leg.encode(w);
        }
        if !self.ecm_starts.is_empty() {
            w.u16(self.ecm_starts.len() as u16);
            for start in &self.ecm_starts {
                start.encode(w);
            }
        }
    }
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let tagged = r.u16()?;
        let count = usize::from(tagged & !Self::ECM_START_FLAG);
        if count > Self::MAX_LEGS {
            return Err(SaveError::TooLarge);
        }
        let legs = (0..count)
            .map(|_| CompletedJump::decode(r))
            .collect::<Result<Vec<_>, _>>()?;
        let ecm_starts = if tagged & Self::ECM_START_FLAG != 0 {
            let count = usize::from(r.u16()?);
            if count == 0 || count > Self::MAX_ECM_STARTS {
                return Err(INVALID);
            }
            (0..count)
                .map(|_| EcmJumpStart::decode(r))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        Ok(Self { legs, ecm_starts })
    }

    pub(crate) fn matches_route_prefix(&self, start: u64, travelled: &[SystemId]) -> bool {
        let Ok(start) = usize::try_from(start) else {
            return false;
        };
        let Some(legs) = self.legs.get(start..) else {
            return false;
        };
        let origin = start
            .checked_sub(1)
            .map_or(SystemId::AVENOR, |index| self.legs[index].destination);
        travelled.first() == Some(&origin)
            && legs.len() == travelled.len().saturating_sub(1)
            && legs
                .iter()
                .zip(travelled.windows(2))
                .all(|(leg, hop)| leg.source == hop[0] && leg.destination == hop[1])
    }

    fn legs_between_berths(&self, from: DockContext, to: DockContext) -> Option<&[CompletedJump]> {
        let prefix =
            |dock: DockContext| usize::try_from(dock.visit().checked_sub(dock.sequence())?).ok();
        self.legs.get(prefix(from)?..prefix(to)?)
    }

    /// Account revisions of occupied direct jumps between the offered and receiving orbitals.
    pub(crate) fn direct_leg_revisions(
        &self,
        from: DockContext,
        to: DockContext,
    ) -> impl Iterator<Item = u64> + '_ {
        self.legs_between_berths(from, to)
            .into_iter()
            .flatten()
            .filter(move |leg| {
                leg.source == from.system() && leg.destination == to.system() && leg.debit > 0
            })
            .map(|leg| leg.account_revision)
    }

    pub(crate) fn flown_dispatch(
        &self,
        from: DockContext,
        to: DockContext,
        path: &[SystemId],
        issue_revision: u64,
        receipt_revision: u64,
    ) -> bool {
        let cut = |d: DockContext| usize::try_from(d.visit().checked_sub(d.sequence())?).ok();
        let (Some(start), Some(end)) = (cut(from), cut(to)) else {
            return false;
        };
        let Some(legs) = self.legs.get(start..end) else {
            return false;
        };
        let mut edges = path.windows(2).peekable();
        for leg in legs {
            if edges.peek().is_some_and(|edge| {
                edge[0] == leg.source
                    && edge[1] == leg.destination
                    && issue_revision < leg.account_revision
                    && leg.account_revision < receipt_revision
            }) {
                edges.next();
            }
        }
        edges.next().is_none() && path.last() == Some(&to.system())
    }

    pub(crate) fn local_flight_ticks(&self, target: SystemId, start: u64, end: u64) -> u64 {
        if start >= end {
            return 0;
        }
        let mut elapsed = 0;
        let mut system = SystemId::AVENOR;
        let mut cursor = start;
        for leg in self.legs.iter().take_while(|leg| leg.physical_tick <= end) {
            if leg.physical_tick > cursor {
                if system == target {
                    elapsed += leg.physical_tick - cursor;
                }
                cursor = leg.physical_tick;
            }
            system = leg.destination;
        }
        elapsed + if system == target { end - cursor } else { 0 }
    }

    pub(crate) fn matches_docked_route(
        &self,
        from: DockContext,
        to: DockContext,
        path: &[SystemId],
    ) -> bool {
        let Some(legs) = self.legs_between_berths(from, to) else {
            return false;
        };
        path.first() == Some(&from.system())
            && path.last() == Some(&to.system())
            && legs.len() + 1 == path.len()
            && legs
                .iter()
                .zip(path.windows(2))
                .all(|(leg, hop)| leg.source == hop[0] && leg.destination == hop[1])
    }

    pub(crate) fn emp_arrival_clocks(&self) -> Vec<u64> {
        self.legs.iter().map(|leg| leg.physical_tick).collect()
    }
    pub(crate) fn crossings(&self) -> impl Iterator<Item = (SystemId, u64, u64, u64)> + '_ {
        self.legs
            .iter()
            .filter(|l| l.source.galaxy != l.destination.galaxy)
            .map(|l| (l.source, l.source_visit, l.account_revision, l.arrival_tick))
    }
    pub(crate) fn account_events(&self) -> Vec<crate::flight::AccountEvent> {
        self.legs
            .iter()
            .map(|leg| crate::flight::AccountEvent {
                revision: leg.account_revision,
                effect: if leg.source.galaxy != leg.destination.galaxy {
                    crate::flight::AccountEffect::Galactic
                } else {
                    crate::flight::AccountEffect::Jump(leg.debit)
                },
            })
            .collect()
    }
    /// A physical sample's system must belong to its actual retained visit,
    /// not merely to any system in the original catalogue.
    pub(crate) fn system_at_visit(&self, visit: u64, tick: u64) -> Result<SystemId, SaveError> {
        let mut system = SystemId::AVENOR;
        for leg in &self.legs {
            if visit <= leg.source_visit {
                if tick >= leg.arrival_tick {
                    return Err(INVALID);
                }
                break;
            }
            if tick < leg.arrival_tick {
                return Err(INVALID);
            }
            system = leg.destination;
        }
        Ok(system)
    }
    /// Completed legs before this visit and, for an actual arrival visit, its
    /// accepted physical clock. Other visits start at a physical launch.
    pub(crate) fn visit_origin(&self, visit: u64) -> (u64, Option<u64>) {
        let mut count = 0;
        let mut arrival = None;
        for leg in self.legs.iter().take_while(|leg| leg.source_visit < visit) {
            count += 1;
            if leg.source_visit.checked_add(1) == Some(visit) {
                arrival = Some(leg.physical_tick);
            }
        }
        (count, arrival)
    }

    /// Exact completed prefix at this physical berth, independent of secret annotations.
    pub(crate) fn spent_at(&self, dock: DockContext, tick: u64) -> Result<u64, SaveError> {
        let count = usize::try_from(dock.visit().checked_sub(dock.sequence()).ok_or(INVALID)?)
            .map_err(|_| INVALID)?;
        if count > self.legs.len() {
            return Err(INVALID);
        }
        let mut spent = 0_u64;
        for leg in &self.legs[..count] {
            if leg.arrival_tick >= dock.tick()
                || leg.arrival_tick > tick
                || leg.source_visit >= dock.visit()
            {
                return Err(INVALID);
            }
            spent = spent.checked_add(u64::from(leg.debit)).ok_or(INVALID)?;
        }
        if self.legs.get(count).is_some_and(|leg| {
            dock.visit() >= leg.source_visit
                || leg
                    .arrival_tick
                    .checked_sub(u64::from(leg.drive.spool_ticks()))
                    .is_none_or(|departure| tick > departure)
        }) {
            return Err(INVALID);
        }
        Ok(spent)
    }

    /// Verify the system and completed jump prefix at the berth and at the later station action.
    pub(crate) fn validate_berth_at(&self, dock: DockContext, tick: u64) -> Result<(), SaveError> {
        self.validate_passenger_berth(dock, tick)
    }

    pub(crate) fn validate_passenger_berth(
        &self,
        dock: DockContext,
        tick: u64,
    ) -> Result<(), SaveError> {
        self.spent_at(dock, tick)?;
        let count = usize::try_from(dock.visit().checked_sub(dock.sequence()).ok_or(INVALID)?)
            .map_err(|_| INVALID)?;
        let system = if count == 0 {
            SystemId::AVENOR
        } else {
            self.legs.get(count - 1).ok_or(INVALID)?.destination
        };
        if dock.system() != system {
            return Err(INVALID);
        }
        Ok(())
    }

    pub(crate) fn validate(
        &self,
        nav: NavigationState,
        catalogue: &OriginalNavigation,
        tick: u64,
        physical_end: u64,
        changes: &[NavigationFitChange],
        fitted_drive: DriveGrade,
    ) -> Result<(), SaveError> {
        let pending_departure = nav
            .pending
            .map(|pending| -> Result<_, SaveError> {
                let arrival = tick
                    .checked_add(u64::from(pending.remaining_ticks))
                    .ok_or(INVALID)?;
                Ok((
                    pending.source_visit,
                    arrival
                        .checked_sub(u64::from(fitted_drive.spool_ticks()))
                        .ok_or(INVALID)?,
                ))
            })
            .transpose()?;
        let mut previous_account_revision = 0;
        let mut previous_physical_tick: u64 = 0;
        let mut previous_clock_offset = 0;
        let mut previous_launch = 0;
        let mut system = SystemId::AVENOR;
        let mut spent = 0_u64;
        let mut jumps = 0_u64;
        let mut earliest_visit = 1;
        let mut earliest_tick = 0;
        let mut grade = NavigationGrade::Basic;
        let mut drive = DriveGrade::Basic;
        let mut tank = FUEL_CAPACITY;
        let mut changes = changes.iter().peekable();
        let end_offset = tick.checked_sub(physical_end);

        for (index, next) in self
            .legs
            .iter()
            .map(Some)
            .chain(std::iter::once(None))
            .enumerate()
        {
            let departure = match next {
                Some(leg) => Some((
                    leg.source_visit,
                    leg.arrival_tick
                        .checked_sub(u64::from(leg.drive.spool_ticks()))
                        .ok_or(INVALID)?,
                )),
                None => pending_departure,
            };
            if departure.is_some_and(|(_, start)| start < earliest_tick) {
                return Err(INVALID);
            }
            while let Some(change) = changes.peek().copied() {
                let berth_jumps = change
                    .dock
                    .visit()
                    .checked_sub(change.dock.sequence())
                    .ok_or(INVALID)?;
                if berth_jumps > jumps {
                    break;
                }
                if berth_jumps != jumps
                    || change.dock.system() != system
                    || change.dock.visit() < earliest_visit
                    || change.tick < earliest_tick
                    || (index > 0 && change.dock.tick() <= earliest_tick)
                    || departure.is_some_and(|(visit, start)| {
                        change.dock.visit() >= visit || change.tick > start
                    })
                {
                    return Err(INVALID);
                }
                grade = change.grade;
                drive = change.drive;
                tank = super::fuel_capacity(change.fuel_storage_count);
                let _ = changes.next();
            }
            let Some(leg) = next else {
                break;
            };

            let distance = catalogue
                .travel_distance(leg.source, leg.destination)
                .map_err(|_| INVALID)?;
            let offset = leg
                .arrival_tick
                .checked_sub(leg.physical_tick)
                .ok_or(INVALID)?;
            // Visit 1 is birth. Each launch and each completed jump adds one visit.
            let launch = leg
                .source_visit
                .checked_sub(jumps)
                .and_then(|visit| visit.checked_sub(1))
                .ok_or(INVALID)?;
            let minimum_physical = previous_physical_tick
                .checked_add(u64::from(drive.spool_ticks()))
                .and_then(|clock| clock.checked_add(u64::from(index == 0)))
                .ok_or(INVALID)?;
            if launch == 0
                || offset < previous_clock_offset
                || (launch == previous_launch && offset != previous_clock_offset)
                || end_offset.is_none_or(|end| end < offset)
                || leg.physical_tick < minimum_physical
                || leg.physical_tick > physical_end
                || leg.physical_tick > leg.arrival_tick
                || leg.account_revision <= previous_account_revision
                || leg.source != system
                || leg.source == leg.destination
                || leg.grade != grade
                || leg.drive != drive
                || (distance <= 0.0 && leg.source.galaxy == leg.destination.galaxy)
                || distance > grade.reach_ly().min(f64::from(tank) / 10.0)
                || stock_jump_fuel_cost(distance).map_err(|_| INVALID)? != leg.debit
                || leg.source_visit < earliest_visit
                || leg.arrival_tick <= earliest_tick
                || leg.arrival_tick > tick
            {
                return Err(INVALID);
            }
            previous_account_revision = leg.account_revision;
            previous_physical_tick = leg.physical_tick;
            previous_clock_offset = offset;
            previous_launch = launch;
            spent = spent.checked_add(u64::from(leg.debit)).ok_or(INVALID)?;
            jumps = jumps.checked_add(1).ok_or(INVALID)?;
            earliest_visit = leg.source_visit.checked_add(1).ok_or(INVALID)?;
            earliest_tick = leg.arrival_tick;
            system = leg.destination;
        }
        if changes.next().is_some()
            || jumps != nav.completed_jumps
            || spent != nav.fuel_spent
            || system != nav.system
            || earliest_visit > nav.visit
            || drive != fitted_drive
            || (jumps != 0
                && nav.dock.is_none()
                && nav.launches == previous_launch
                && end_offset != Some(previous_clock_offset))
        {
            return Err(INVALID);
        }
        self.validate_ecm_starts(nav, catalogue, tick, physical_end, fitted_drive)?;
        Ok(())
    }
    fn validate_ecm_starts(
        &self,
        nav: NavigationState,
        catalogue: &OriginalNavigation,
        tick: u64,
        physical_end: u64,
        drive: DriveGrade,
    ) -> Result<(), SaveError> {
        if self.ecm_starts.is_empty() {
            return Ok(());
        }
        let pending = nav.pending_timing(tick, physical_end, drive)?;
        let mut previous: Option<EcmJumpStart> = None;
        for start in self.ecm_starts() {
            if start.visit < 2
                || start.visit > nav.visit
                || start.tick > tick
                || start.clock > physical_end
                || start.clock > start.tick
                || start.tick - start.clock > tick.checked_sub(physical_end).ok_or(INVALID)?
                || start.source == start.destination
                || self.system_at_visit(start.visit, start.tick)? != start.source
                || catalogue
                    .travel_distance(start.source, start.destination)
                    .is_err()
                || ![
                    DriveGrade::Basic,
                    DriveGrade::Intermediate,
                    DriveGrade::Advanced,
                    DriveGrade::Alien,
                ]
                .into_iter()
                .any(|grade| grade.spool_ticks() == start.spool)
                || previous.is_some_and(|p| {
                    p.visit >= start.visit
                        || p.tick >= start.tick
                        || p.clock >= start.clock
                        || p.tick - p.clock > start.tick - start.clock
                        || p.before_activation
                            .zip(start.before_activation)
                            .is_some_and(|(a, b)| a >= b)
                })
            {
                return Err(INVALID);
            }
            if let Some(timing) = self.completed_timing(start.visit)? {
                if !start.matches(timing) {
                    return Err(INVALID);
                }
            } else if start.visit == nav.visit
                && nav.dock.is_none()
                && pending.is_none_or(|timing| !start.matches(timing))
            {
                return Err(INVALID);
            }
            previous = Some(start);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_ecm_start_codec_preserves_legacy_empty_journal_and_fixed_receipt_width() {
        let mut journal = JumpJournal::default();
        let mut writer = Writer::new();
        journal.encode(&mut writer);
        assert_eq!(writer.bytes, [0, 0]);
        let start = EcmJumpStart {
            source: SystemId::AVENOR,
            destination: SystemId::RENAS,
            visit: 2,
            tick: 31,
            clock: 29,
            spool: 600,
            before_activation: Some(1),
        };
        assert_eq!(journal.ecm_start_growth(), Some(38));
        journal.append_ecm_start(start);
        let mut writer = Writer::new();
        journal.encode(&mut writer);
        assert_eq!(writer.bytes.len(), 40);
        let mut reader = Reader::new(&writer.bytes);
        let cold = JumpJournal::decode(&mut reader).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(reader.finished());
        assert_eq!(cold.ecm_starts().collect::<Vec<_>>(), [start]);
        assert_eq!(cold.ecm_start_growth(), Some(36));
        assert!(JumpJournal::decode(&mut Reader::new(&[0, 128, 0, 0])).is_err());
    }

    #[test]
    fn shorter_leg_cannot_be_relabelled_as_a_drive_never_fitted_at_departure() {
        let catalogue = OriginalNavigation::bundled().unwrap_or_else(|e| panic!("{e:?}"));
        let mut nav = NavigationState::new(18101, 18102, 18107);
        nav.launches = 1;
        nav.completed_jumps = 1;
        nav.fuel_spent = 34;
        nav.visit = 3;
        nav.system = SystemId::RENAS;
        nav.dock = None;
        let leg = CompletedJump {
            source: SystemId::AVENOR,
            destination: SystemId::RENAS,
            debit: 34,
            source_visit: 2,
            arrival_tick: 61,
            grade: NavigationGrade::Basic,
            drive: DriveGrade::Advanced,
            account_revision: 1,
            physical_tick: 61,
        };
        let journal = JumpJournal {
            legs: vec![leg],
            ..JumpJournal::default()
        };
        assert_eq!(
            journal.validate(nav, &catalogue, 61, 61, &[], DriveGrade::Basic),
            Err(INVALID)
        );
        let birth = NavigationState::new(18101, 18102, 18107)
            .dock()
            .unwrap_or_else(|| panic!("missing birth berth"));
        let fit = NavigationFitChange {
            dock: birth,
            tick: 0,
            grade: NavigationGrade::Basic,
            drive: DriveGrade::Advanced,
            fuel_storage_count: 0,
        };
        assert_eq!(
            journal.validate(nav, &catalogue, 61, 61, &[fit], DriveGrade::Advanced),
            Ok(())
        );
        let mut writer = Writer::new();
        leg.encode(&mut writer);
        assert_eq!(writer.bytes.len(), CompletedJump::ENCODED_SIZE);
        let mut corrupted = writer.bytes;
        corrupted[24] |= 0x80;
        assert!(CompletedJump::decode(&mut Reader::new(&corrupted)).is_err());
    }

    #[test]
    fn completed_jumps_keep_the_clock_offset_until_a_new_launch() {
        let catalogue = OriginalNavigation::bundled().unwrap_or_else(|e| panic!("{e:?}"));
        let mut nav = NavigationState::new(18101, 18102, 18107);
        nav.launches = 1;
        nav.completed_jumps = 2;
        nav.fuel_spent = 68;
        nav.visit = 4;
        nav.dock = None;
        let outbound = CompletedJump {
            source: SystemId::AVENOR,
            destination: SystemId::RENAS,
            debit: 34,
            source_visit: 2,
            arrival_tick: 611,
            grade: NavigationGrade::Basic,
            drive: DriveGrade::Basic,
            account_revision: 1,
            physical_tick: 601,
        };
        let inbound = CompletedJump {
            source: SystemId::RENAS,
            destination: SystemId::AVENOR,
            source_visit: 3,
            arrival_tick: 1211,
            account_revision: 2,
            physical_tick: 1201,
            ..outbound
        };
        let validate = |nav, inbound, tick| {
            let journal = JumpJournal {
                legs: vec![outbound, inbound],
                ..JumpJournal::default()
            };
            journal.validate(nav, &catalogue, tick, 1210, &[], DriveGrade::Basic)
        };
        assert_eq!(validate(nav, inbound, 1220), Ok(()));
        assert_eq!(validate(nav, inbound, 1221), Err(INVALID));
        let delayed = CompletedJump {
            arrival_tick: 1221,
            ..inbound
        };
        assert_eq!(validate(nav, delayed, 1230), Err(INVALID));
        nav.dock_sequence = 2;
        nav.dock = Some(nav.context(1220, super::super::DockOrigin::PhysicalEntry));
        assert_eq!(validate(nav, inbound, 1230), Ok(()));
        nav.dock = None;
        nav.launches = 2;
        nav.visit = 5;
        assert_eq!(validate(nav, inbound, 1230), Ok(()));
        assert_eq!(
            validate(
                nav,
                CompletedJump {
                    source_visit: 4,
                    ..delayed
                },
                1230
            ),
            Ok(())
        );
    }

    #[test]
    fn a_later_paid_fit_cannot_authorize_a_long_earlier_stock_leg() {
        // This forged route's two stock debits total 172. The old pooled
        // allowance gave them 180, even though the first leg alone needs 99.
        const LARERIA: SystemId = SystemId {
            galaxy: 0,
            system: 91,
        };
        let catalogue = OriginalNavigation::bundled().unwrap_or_else(|e| panic!("{e:?}"));
        let mut nav = NavigationState::new(15901, 15902, 15907);
        nav.launches = 2;
        nav.completed_jumps = 3;
        nav.fuel_spent = 206;
        nav.visit = 6;
        nav.system = SystemId::AVENOR;
        nav.dock_sequence = 2;
        nav.dock = None;
        let mut berth_nav = nav;
        berth_nav.system = SystemId::RENAS;
        berth_nav.visit = 4;
        let dock = berth_nav.context(1300, super::super::DockOrigin::PhysicalEntry);
        let change = NavigationFitChange {
            dock,
            tick: 1300,
            grade: NavigationGrade::Intermediate,
            drive: DriveGrade::Basic,
            fuel_storage_count: 0,
        };
        let journal = JumpJournal {
            legs: vec![
                CompletedJump {
                    source: SystemId::AVENOR,
                    destination: LARERIA,
                    debit: 99,
                    source_visit: 2,
                    account_revision: 1,
                    physical_tick: 601,
                    arrival_tick: 601,
                    grade: NavigationGrade::Basic,
                    drive: DriveGrade::Basic,
                },
                CompletedJump {
                    source: LARERIA,
                    destination: SystemId::RENAS,
                    debit: 73,
                    source_visit: 3,
                    account_revision: 2,
                    physical_tick: 1201,
                    arrival_tick: 1201,
                    grade: NavigationGrade::Basic,
                    drive: DriveGrade::Basic,
                },
                CompletedJump {
                    source: SystemId::RENAS,
                    destination: SystemId::AVENOR,
                    debit: 34,
                    source_visit: 5,
                    account_revision: 4,
                    physical_tick: 1801,
                    arrival_tick: 1901,
                    grade: NavigationGrade::Intermediate,
                    drive: DriveGrade::Basic,
                },
            ],
            ..JumpJournal::default()
        };
        assert_eq!(
            journal.validate(nav, &catalogue, 1901, 1801, &[change], DriveGrade::Basic),
            Err(INVALID)
        );
    }
}
