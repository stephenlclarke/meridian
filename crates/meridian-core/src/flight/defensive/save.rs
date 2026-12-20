use super::{
    Attempt, DefensiveFailure, DefensiveOutcome, DockContext, SaveError, State, SystemId, World,
    geometry::{self, Reading},
    practice,
    progress::{HOLD_TICKS, Interval, Progress, Sample},
};
use crate::{
    docking::Vec3,
    navigation::SavedNavigationSummary,
    save::{Reader, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("T03 defensive flight evidence");
const FAILURES: [DefensiveFailure; 5] = [
    DefensiveFailure::Discharge,
    DefensiveFailure::OrdinaryHit,
    DefensiveFailure::Collision,
    DefensiveFailure::NearPass,
    DefensiveFailure::Interrupted,
];
const OUTCOMES: [DefensiveOutcome; 4] = [
    DefensiveOutcome::Complete,
    DefensiveOutcome::Abandoned,
    DefensiveOutcome::Failed,
    DefensiveOutcome::UnverifiedReception,
];

fn write_vector(w: &mut Writer, v: Vec3) {
    for n in [v.x, v.y, v.z] {
        w.u64(n.to_bits());
    }
}
fn read_vector(r: &mut Reader<'_>) -> Result<Vec3, SaveError> {
    let [x, y, z] = r.array(|r| r.u64().map(f64::from_bits))?;
    let v = Vec3::new(x, y, z);
    v.finite().then_some(v).ok_or(INVALID)
}
impl Sample {
    fn write(self, w: &mut Writer) {
        w.u64(self.reading.tick);
        for v in [
            self.reading.position,
            self.reading.velocity,
            self.reading.forward,
        ] {
            write_vector(w, v);
        }
        w.bool(self.manual);
        w.bool(self.clear);
        w.bool(self.centre_visible);
    }
    fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let reading = Reading {
            tick: r.u64()?,
            position: read_vector(r)?,
            velocity: read_vector(r)?,
            forward: read_vector(r)?,
        };
        if !reading.position.length().is_finite()
            || !reading.velocity.length().is_finite()
            || (reading.forward.length() - 1.0).abs() >= 1e-6
        {
            return Err(INVALID);
        }
        Ok(Self {
            reading,
            manual: r.bool()?,
            clear: r.bool()?,
            centre_visible: r.bool()?,
        })
    }
}
impl Interval {
    fn write(&self, w: &mut Writer) {
        self.first.write(w);
        self.last.write(w);
    }
    fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            first: Sample::read(r)?,
            last: Sample::read(r)?,
        })
    }
    fn between(self, start: u64, end: u64) -> bool {
        start <= self.first.reading.tick
            && self.first.reading.tick < self.last.reading.tick
            && self.last.reading.tick <= end
    }
    fn manual_clear(self) -> bool {
        self.first.manual && self.first.clear && self.last.manual && self.last.clear
    }
}

fn exchange_could_precede_reception(
    consent_revision: u64,
    received: u64,
    issue: Option<(DockContext, u64, u64)>,
) -> bool {
    issue.is_some_and(|(_, exchanged, revision)| {
        consent_revision < revision && exchanged <= received
    })
}

fn revision_valid_at(world: &World, revision: u64, tick: u64) -> bool {
    world
        .commander_account
        .as_ref()
        .is_some_and(|a| revision <= a.revision())
        && world.xyzzy_medusa_issue().is_none_or(|(_, exchanged, at)| {
            if revision < at {
                tick <= exchanged
            } else {
                tick >= exchanged
            }
        })
}

impl State {
    /// Reserve room at consent for the longest remaining flight record. Other ordinary
    /// actions can use the free part of the save while the exercise is active.
    pub(in crate::flight) fn remaining_bytes(&self) -> usize {
        let Some(a) = self.active() else { return 0 };
        let g = &a.progress;
        // Four phase windows, two gate entries and the centre crossing. At most three
        // phases are complete when a partial window or a near-pass pair exists.
        let intervals = g.windows.len()
            + g.gate_entries.iter().flatten().count()
            + usize::from(g.pending.is_some())
            + usize::from(g.crossing.is_some());
        // Seven interval payloads plus one sample is the high point during withdrawal.
        // Completion replaces the last sample with a smaller dated berth. A failure
        // discards the pending endpoints and retains either a near pass or an impact.
        // Option tags are already present even when their payloads are absent.
        const SAMPLE: usize = 10 * size_of::<u64>() + 3;
        (7_usize.saturating_sub(intervals)) * 2 * SAMPLE
            + usize::from(g.previous.is_none()) * SAMPLE
            + usize::from(a.launch.is_none()) * size_of::<u64>()
            + usize::from(a.course.is_none()) * (size_of::<u64>() + 7 * size_of::<f32>())
    }

    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.attempts.len() as u8);
        for a in &self.attempts {
            a.dock.encode_save(w);
            w.u64(a.accepted);
            w.u64(a.account_revision);
            w.u64(a.radius.to_bits());
            w.option(a.launch.as_ref(), |w, t| w.u64(*t));
            w.option(a.course.as_ref(), |w, (t, p)| {
                w.u64(*t);
                p.encode(w);
            });
            w.u8(a.progress.windows.len() as u8);
            for interval in &a.progress.windows {
                interval.write(w);
            }
            for entry in &a.progress.gate_entries {
                w.option(entry.as_ref(), |w, s| s.write(w));
            }
            w.option(a.progress.crossing.as_ref(), |w, s| s.write(w));
            w.option(a.progress.pending.as_ref(), |w, s| s.write(w));
            w.option(a.progress.previous.as_ref(), |w, s| s.write(w));
            w.option(a.failure.as_ref(), |w, (f, t)| {
                w.u8(*f as u8);
                w.u64(*t);
            });
            w.option(a.impact.as_ref(), |w, hit| hit.encode(w));
            w.option(a.near_pass.as_ref(), |w, s| s.write(w));
            w.option(a.terminal.as_ref(), |w, (o, t, d)| {
                w.u8(*o as u8);
                w.u64(*t);
                w.option(d.as_ref(), |w, d| d.encode_save(w));
            });
            w.option(a.reception_revision.as_ref(), |w, rev| w.u64(*rev));
        }
    }
    pub(in crate::flight) fn decode(
        r: &mut Reader<'_>,
        records_carrier: bool,
        issue: Option<(DockContext, u64, u64)>,
    ) -> Result<Self, SaveError> {
        let count = r.u8()?;
        if !(1..=16).contains(&count) {
            return Err(INVALID);
        }
        let mut attempts = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let dock = DockContext::decode_save(r)?;
            let accepted = r.u64()?;
            let account_revision = r.u64()?;
            let radius = f64::from_bits(r.u64()?);
            let launch = r.option(Reader::u64)?;
            let course = r.option(|r| Ok((r.u64()?, practice::RecordedPose::decode(r)?)))?;
            let n = r.u8()?;
            if n > 4 {
                return Err(INVALID);
            }
            let windows = (0..n)
                .map(|_| Interval::read(r))
                .collect::<Result<_, _>>()?;
            let gate_entries = r.array(|r| r.option(Interval::read))?;
            let crossing = r.option(Interval::read)?;
            let progress = Progress {
                windows,
                gate_entries,
                crossing,
                pending: r.option(Interval::read)?,
                previous: r.option(Sample::read)?,
            };
            let failure = r.option(|r| {
                Ok((
                    *FAILURES.get(usize::from(r.u8()?)).ok_or(INVALID)?,
                    r.u64()?,
                ))
            })?;
            let impact = r.option(|r| {
                super::super::OrdinaryImpact::decode_version(r, crate::save::SAVE_VERSION)
            })?;
            let near_pass = r.option(Interval::read)?;
            let mut terminal = r.option(|r| {
                Ok((
                    *OUTCOMES.get(usize::from(r.u8()?)).ok_or(INVALID)?,
                    r.u64()?,
                    r.option(DockContext::decode_save)?,
                ))
            })?;
            let reception_revision = if records_carrier {
                r.option(Reader::u64)?
            } else {
                match &mut terminal {
                    Some((outcome @ DefensiveOutcome::Complete, received, _)) => {
                        // V1 omitted the account revision at reception. Keep the pilot's
                        // measured return, but grant a trace only for a provable carrier.
                        if exchange_could_precede_reception(account_revision, *received, issue) {
                            *outcome = DefensiveOutcome::UnverifiedReception;
                            None
                        } else {
                            Some(account_revision)
                        }
                    }
                    Some((DefensiveOutcome::UnverifiedReception, _, _)) => return Err(INVALID),
                    _ => None,
                }
            };
            attempts.push(Attempt {
                dock,
                accepted,
                account_revision,
                launch,
                course,
                radius,
                progress,
                failure,
                near_pass,
                impact,
                reception_revision,
                terminal,
            });
        }
        Ok(Self { attempts })
    }
    pub(in crate::flight) fn validate(
        &self,
        world: &World,
        nav: SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        let mut previous_end = None;
        for (index, a) in self.attempts.iter().enumerate() {
            super::super::flight_reception::persistence::validate_dock(a.dock, world, nav)?;
            if a.dock.system() != SystemId::AVENOR
                || a.accepted < a.dock.tick()
                || a.accepted > world.state.tick
                || previous_end.is_some_and(|t| a.accepted < t)
                || (a.terminal.is_none() && index + 1 != self.attempts.len())
            {
                return Err(INVALID);
            }
            if !revision_valid_at(world, a.account_revision, a.accepted) {
                return Err(INVALID);
            }
            let radius = a.consent_geometry(world)?.player_radius();
            if a.radius.to_bits() != radius.to_bits() || !geometry::fits(radius) {
                return Err(INVALID);
            }
            if a.failure.is_some() && a.terminal.is_none() {
                return Err(INVALID);
            }
            if a.failure
                .is_some_and(|f| f.0 == DefensiveFailure::OrdinaryHit)
                != a.impact.is_some()
            {
                return Err(INVALID);
            }
            if let Some(hit) = a.impact {
                if hit.attacker.owner != a.dock.owner().seed()
                    || hit.attacker.hull != a.dock.ship().ordinal()
                    || hit.attacker.system != a.dock.system()
                    || a.dock.visit().checked_add(1) != Some(hit.attacker.visit)
                    || a.failure.is_none_or(|f| f.1 != hit.tick)
                    || a.launch.is_none_or(|t| t > hit.tick)
                {
                    return Err(INVALID);
                }
                hit.validate(world)?;
            }
            if a.terminal
                .is_some_and(|t| t.0 == DefensiveOutcome::Complete)
                != a.reception_revision.is_some()
            {
                return Err(INVALID);
            }
            a.validate_progress(world, nav)?;
            if let Some(end) = a.validate_saved_terminal(world, nav)? {
                previous_end = Some(end);
            }
        }
        Ok(())
    }
}
impl Attempt {
    fn validate_saved_terminal(
        &self,
        world: &World,
        nav: SavedNavigationSummary,
    ) -> Result<Option<u64>, SaveError> {
        if let Some((outcome, t, dock)) = self.terminal {
            if t < self.accepted
                || t > world.state.tick
                || (outcome == DefensiveOutcome::Failed) != self.failure.is_some()
            {
                return Err(INVALID);
            }
            if let Some(dock) = dock {
                super::super::flight_reception::persistence::validate_dock(dock, world, nav)?;
                if dock.owner() != self.dock.owner()
                    || dock.ship() != self.dock.ship()
                    || dock.system() != self.dock.system()
                    || t < dock.tick()
                    || outcome == DefensiveOutcome::Failed
                    || (outcome == DefensiveOutcome::UnverifiedReception
                        && (!self.qualifying_return(dock)
                            || !exchange_could_precede_reception(
                                self.account_revision,
                                t,
                                world.xyzzy_medusa_issue(),
                            )))
                    || self.reception_revision.is_some_and(|revision| {
                        !revision_valid_at(world, revision, t)
                            || !self.ready(dock, revision, world.xyzzy_medusa_issue().map(|i| i.2))
                    })
                {
                    return Err(INVALID);
                }
            } else if outcome != DefensiveOutcome::Failed || self.failure.map(|f| f.1) != Some(t) {
                return Err(INVALID);
            }
            return Ok(Some(t));
        }
        Ok(None)
    }

    fn consent_geometry<'a>(
        &self,
        world: &'a World,
    ) -> Result<&'a crate::station::OriginalStationData, SaveError> {
        let current = world.station_data.as_ref().ok_or(INVALID)?;
        Ok(
            if world
                .xyzzy_medusa_issue()
                .is_some_and(|(_, _, at)| self.account_revision < at)
            {
                current.npc_geometry()
            } else {
                current
            },
        )
    }
    fn validate_progress(
        &self,
        world: &World,
        nav: SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        let limit = self.terminal.map_or(world.state.tick, |t| t.1);
        if self
            .launch
            .is_some_and(|t| t < self.accepted || t > limit || nav.visit <= self.dock.visit())
        {
            return Err(INVALID);
        }
        let g = &self.progress;
        let Some((opened, pose)) = self.course else {
            if g.previous.is_some()
                || g.pending.is_some()
                || !g.windows.is_empty()
                || g.gate_entries.iter().any(Option::is_some)
                || g.crossing.is_some()
                || self.near_pass.is_some()
            {
                return Err(INVALID);
            }
            return self.validate_failure(self.accepted, limit, None);
        };
        if self.launch.is_none_or(|t| t > opened) || opened > limit {
            return Err(INVALID);
        }
        let source = pose.checked_pose_at(opened, world.state)?;
        let data = self.consent_geometry(world)?;
        if !practice::geometry::range_clear(data, data.station_pose(), source) {
            return Err(INVALID);
        }
        let centre = practice::geometry::beacon_pose(source, 1);
        let end = self.failure.map_or(limit, |f| f.1);
        let mut start = opened;
        for (phase, window) in g.windows.iter().enumerate() {
            if !window.between(start, end)
                || window.ticks() != Some(HOLD_TICKS[phase])
                || !window.first.qualifies(phase, self.radius)
                || !window.last.qualifies(phase, self.radius)
            {
                return Err(INVALID);
            }
            start = window.last.reading.tick;
        }
        self.validate_course_gates(centre, end)?;
        if g.previous.is_some_and(|previous| {
            previous.reading.tick < start
                || previous.reading.tick > end
                || self.terminal.is_some()
                || self.verified()
        }) {
            return Err(INVALID);
        }
        if let Some(pending) = g.pending {
            let phase = g.windows.len();
            if phase >= 4
                || !pending.between(start, end)
                || pending.ticks().is_none_or(|t| t >= HOLD_TICKS[phase])
                || !pending.first.qualifies(phase, self.radius)
                || !pending.last.qualifies(phase, self.radius)
                || g.previous != Some(pending.last)
                || ((1..=2).contains(&phase) && g.gate_entries[phase - 1].is_none())
            {
                return Err(INVALID);
            }
        }
        self.validate_failure(start, limit, Some(centre))
    }
    fn validate_course_gates(
        &self,
        centre: crate::docking::RigidPose,
        end: u64,
    ) -> Result<(), SaveError> {
        let g = &self.progress;
        for (index, entry) in g.gate_entries.iter().enumerate() {
            let phase = index + 1;
            if g.windows.len() > phase && entry.is_none() {
                return Err(INVALID);
            }
            if let Some(s) = entry {
                let prior = g.windows.get(index).ok_or(INVALID)?.last.reading.tick;
                let boundary = g.windows.get(phase).map_or(end, |w| w.first.reading.tick);
                if !s.between(prior, boundary)
                    || !s.continuous(centre)
                    || !s.manual_clear()
                    || !s.entered(phase)
                {
                    return Err(INVALID);
                }
            }
        }
        if let Some(c) = g.crossing {
            let after = g.windows.get(1).ok_or(INVALID)?.last.reading.tick;
            let before = g.gate_entries[1].map_or(end, |e| e.first.reading.tick);
            if !c.between(after, before)
                || !c.continuous(centre)
                || !c.manual_clear()
                || !c.crossed()
            {
                return Err(INVALID);
            }
        } else if g.gate_entries[1].is_some() {
            return Err(INVALID);
        }
        Ok(())
    }

    fn validate_failure(
        &self,
        start: u64,
        end: u64,
        centre: Option<crate::docking::RigidPose>,
    ) -> Result<(), SaveError> {
        if let Some((reason, tick)) = self.failure {
            if tick < start
                || tick > end
                || self.progress.windows.len() == 4
                || (reason == DefensiveFailure::NearPass) != self.near_pass.is_some()
            {
                return Err(INVALID);
            }
        } else if self.near_pass.is_some() {
            return Err(INVALID);
        }
        if let Some(s) = self.near_pass {
            let travel = s
                .first
                .reading
                .velocity
                .length()
                .max(s.last.reading.velocity.length())
                / 60.0;
            if centre.is_none_or(|c| !s.continuous(c))
                || !s.between(start, end)
                || self.failure.is_none_or(|f| f.1 != s.last.reading.tick)
                || geometry::swept_clear(
                    s.first.reading.position,
                    s.last.reading.position,
                    self.radius,
                    travel,
                )
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
