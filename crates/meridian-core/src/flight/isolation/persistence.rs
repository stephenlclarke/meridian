//! The one-time loan, visited feeder pair and meters resume together. The live arm never resumes.
use super::{
    Desk, DockOrigin, End, Feeder, INVALID, Meter, OriginalNavigation, SaveError, State, SystemId,
    Visit, World, contact, stock_jump_fuel_cost,
};
use crate::save::{MAX_ISOLATION_BYTES, Reader, Writer};

const VISIT_BYTES: usize = 32;
impl World {
    pub(in crate::flight) fn feeder_visit_growth(
        &self,
        next: Option<crate::navigation::NavigationState>,
    ) -> usize {
        self.isolation.as_ref().map_or(0, |s| {
            VISIT_BYTES * usize::from(s.needs_slot(next) && !s.needs_slot(self.navigation))
        })
    }
}

impl End {
    fn write(&self, w: &mut Writer) {
        w.u64(self.tick);
        w.u64(self.revision);
    }
    fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            tick: r.u64()?,
            revision: r.u64()?,
        })
    }
}
impl State {
    fn needs_slot(&self, navigation: Option<crate::navigation::NavigationState>) -> bool {
        let Some(n) = navigation.map(|n| n.snapshot(0)) else {
            return false;
        };
        self.active()
            && (n.travel.is_some_and(|t| t.destination == SystemId::RENAS)
                || n.system == SystemId::RENAS
                    && self.visits.last().is_none_or(|v| v.visit != n.visit))
    }
    fn payload(&self) -> Writer {
        let mut w = Writer::new();
        self.issue.encode(&mut w);
        w.u64(self.issue_clock);
        w.u16(self.fuel);
        w.u64(self.sequence);
        for m in &self.meters {
            m.write(&mut w);
        }
        w.u8(self.hits.len() as u8);
        for hit in &self.hits {
            hit.write(&mut w);
        }
        w.option(self.unpaid.as_ref(), |w, e| e.write(w));
        w.option(self.lost_loan.as_ref(), |w, e| e.write(w));
        w.option(self.returned.as_ref(), |w, (d, paid)| {
            d.encode(w);
            w.bool(*paid)
        });
        w
    }
    pub(in crate::flight) fn payload_len(&self) -> usize {
        self.payload().bytes.len()
    }
    pub(in crate::flight) fn write(
        &self,
        out: &mut Writer,
        nav: Option<crate::navigation::NavigationState>,
    ) -> Result<usize, SaveError> {
        let w = self.payload();
        let used = w.bytes.len();
        if used > MAX_ISOLATION_BYTES {
            return Err(SaveError::TooLarge);
        }
        out.u16(used as u16);
        out.bytes.extend(w.bytes);
        out.u16(u16::try_from(self.visits.len()).map_err(|_| SaveError::TooLarge)?);
        for v in &self.visits {
            out.u64(v.visit);
            out.u64(v.first_tick);
            out.u64(v.last_tick);
            out.u64(v.ticks);
        }
        if self.needs_slot(nav) {
            out.bytes.extend([0u8; VISIT_BYTES]);
        }

        Ok(used)
    }
    pub(in crate::flight) fn read(
        input: &mut Reader<'_>,
        archived_fixture: bool,
        nav: Option<crate::navigation::NavigationState>,
    ) -> Result<Self, SaveError> {
        let used = usize::from(input.u16()?);
        if used > MAX_ISOLATION_BYTES {
            return Err(INVALID);
        }
        let mut r = input.subreader(used)?;
        // Original captured MG110001 fixtures include zero fill after the payload.
        if archived_fixture {
            let mut padding = input.subreader(MAX_ISOLATION_BYTES - used)?;
            while !padding.finished() {
                if padding.u8()? != 0 {
                    return Err(INVALID);
                }
            }
        }
        let issue = Desk::decode(&mut r)?;
        let issue_clock = r.u64()?;
        let fuel = r.u16()?;
        let sequence = r.u64()?;
        let count = usize::from(input.u16()?);
        let mut visit_reader = input.subreader(count.checked_mul(VISIT_BYTES).ok_or(INVALID)?)?;
        let mut visits = Vec::with_capacity(count);
        for _ in 0..count {
            visits.push(Visit {
                visit: visit_reader.u64()?,
                first_tick: visit_reader.u64()?,
                last_tick: visit_reader.u64()?,
                ticks: visit_reader.u64()?,
            });
        }
        let meters = [Meter::read(&mut r)?, Meter::read(&mut r)?];
        let n = r.u8()?;
        if n > 14 {
            return Err(INVALID);
        }
        let hits = (0..n)
            .map(|_| contact::Hit::read(&mut r))
            .collect::<Result<_, _>>()?;
        let unpaid = r.option(End::read)?;
        let lost_loan = r.option(End::read)?;
        let returned = r.option(|r| Ok((Desk::decode(r)?, r.bool()?)))?;
        if !r.finished() {
            return Err(INVALID);
        }
        let state = Self {
            issue,
            issue_clock,
            fuel,
            sequence,
            visits,
            meters,
            hits,
            unpaid,
            lost_loan,
            returned,
        };
        if state.needs_slot(nav) && input.fixed::<VISIT_BYTES>()? != [0; VISIT_BYTES] {
            return Err(INVALID);
        }
        Ok(state)
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        let dock = self.issue.dock;
        let owner = w.commander_id().ok_or(INVALID)?.seed();
        let account = w.commander_account.as_ref().ok_or(INVALID)?;
        let route = OriginalNavigation::bundled()
            .map_err(|_| INVALID)?
            .distance_ly(SystemId::AVENOR, SystemId::RENAS)
            .map_err(|_| INVALID)?;
        if w.modular
            .fitted_jump_reach_at(owner, self.issue.revision)?
            .is_none_or(|reach| reach < route)
            || dock.owner().seed() != owner
            || dock.system() != SystemId::AVENOR
            || w.player_ship_id() != Some(dock.ship())
            || self.issue.tick < dock.tick()
            || self.issue.tick > w.state.tick
            || self.issue_clock > self.issue.tick
            || self.issue_clock > w.combat.physical_tick()
            || self.issue.revision == 0
            || self.issue.revision > account.revision()
            || self.fuel < stock_jump_fuel_cost(route).map_err(|_| INVALID)?
            || self.fuel
                > w.modular
                    .fuel_capacity_at_revision(owner, self.issue.revision)?
        {
            return Err(INVALID);
        }
        w.jump_journal
            .validate_passenger_berth(dock, self.issue.tick)?;
        let mut total = 0u64;
        let mut last_tick = self.issue.tick;
        let mut visit = dock.visit();
        for v in &self.visits {
            if v.visit < visit
                || v.visit <= dock.visit()
                || v.first_tick <= last_tick
                || v.last_tick < v.first_tick
                || v.ticks > v.last_tick - v.first_tick
                || v.last_tick > w.state.tick
                || [v.first_tick, v.last_tick]
                    .into_iter()
                    .any(|t| w.jump_journal.system_at_visit(v.visit, t) != Ok(SystemId::RENAS))
            {
                return Err(INVALID);
            }
            total = total.checked_add(v.ticks).ok_or(INVALID)?;
            last_tick = v.last_tick;
            visit = v.visit;
        }
        if total != self.sequence || total > w.combat.physical_tick() - self.issue_clock {
            return Err(INVALID);
        }
        self.validate_hits(w)?;
        for role in Feeder::ALL {
            self.meters[role as usize].validate(self, w)?;
        }
        let mut last = self.issue.revision;
        for e in [
            self.unpaid,
            self.lost_loan,
            self.returned.map(|(d, _)| End {
                tick: d.tick,
                revision: d.revision,
            }),
        ]
        .into_iter()
        .flatten()
        {
            if e.revision <= last
                || e.revision > account.revision()
                || e.tick < last_tick
                || e.tick > w.state.tick
            {
                return Err(INVALID);
            }
            last = e.revision;
            last_tick = e.tick;
        }
        if self.lost_loan.is_some() && (w.pulse.alive() || self.returned.is_some()) {
            return Err(INVALID);
        }
        if let Some((d, paid)) = self.returned {
            if d.dock.system() != SystemId::AVENOR
                || d.dock.ship() != dock.ship()
                || d.dock.owner() != dock.owner()
                || paid
                    && (!self.verified()
                        || self.unpaid.is_some()
                        || d.dock.origin() != DockOrigin::PhysicalEntry
                        || d.dock.visit() <= visit)
            {
                return Err(INVALID);
            }
            w.jump_journal.validate_passenger_berth(d.dock, d.tick)?;
        }
        Ok(())
    }
}
