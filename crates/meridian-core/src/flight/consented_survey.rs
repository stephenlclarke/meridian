//! G10. Avenor issues permission and receives the three ordered, witnessed Renas readings.
use super::modular::outlook::{Hit, MarkerImpacts, Sample, marker_pose};
use super::{AccountEffect, AccountEvent, ModuleSlot, World};
use crate::docking::RigidPose;
use crate::orbital_observation::{marker_surface_distance_up_to, within_view};
use crate::{
    navigation::{DockContext, DockOrigin, OriginalNavigation, SystemId, stock_jump_fuel_cost},
    orbital_observation::{ObservationClock, ReadingWindow},
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("consented orbital survey");
pub(crate) const REWARD: u32 = 7300;
pub const SURVEY_TARGETS: [&str; 3] = ["calibration-a", "calibration-b", "calibration-c"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurveyAction {
    Accept,
    Receive,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurveyReview {
    action: SurveyAction,
    dock: DockContext,
    epoch: u64,
    account_revision: u64,
    measurements: u8,
}

impl SurveyReview {
    pub fn action(self) -> SurveyAction {
        self.action
    }
}

#[derive(Debug, Clone, Copy)]
struct Permission {
    dock: DockContext,
    tick: u64,
    account_revision: u64,
    computer: u64,
    fuel: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScanKey {
    owner: u64,
    hull: u64,
    visit: u64,
    computer: u64,
    fit_revision: u64,
    ordinal: u8,
}

#[derive(Debug, Clone, Copy)]
struct Reading {
    key: ScanKey,
    window: ReadingWindow,
    first: Sample,
    last: Sample,
}

#[derive(Debug, Clone, Copy)]
struct Terminal {
    dock: DockContext,
    tick: u64,
    // Only reception changes the wallet; cancellation leaves the revision alone.
    receipt_revision: Option<u64>,
}

#[derive(Debug, Clone)]
pub(super) struct State {
    permission: Permission,
    readings: Vec<Reading>,
    hits: MarkerImpacts,
    terminal: Option<Terminal>,
    clock: ObservationClock<ScanKey>,
    first: Option<Sample>,
}

impl State {
    pub(super) fn received(&self) -> bool {
        self.terminal
            .is_some_and(|terminal| terminal.receipt_revision.is_some())
    }
    pub(super) fn active(&self) -> bool {
        self.terminal.is_none()
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> {
        let accepted = AccountEvent {
            revision: self.permission.account_revision,
            effect: AccountEffect::ObserveFuel(self.permission.fuel),
        };
        std::iter::once(accepted).chain(self.receiving_event())
    }
    fn receiving_event(&self) -> Option<AccountEvent> {
        Some(AccountEvent {
            revision: self.terminal?.receipt_revision?,
            effect: AccountEffect::Reward(REWARD),
        })
    }
    fn can_receive(&self, dock: DockContext) -> bool {
        self.readings.len() == 3
            && dock.ship() == self.permission.dock.ship()
            && self
                .readings
                .last()
                .is_some_and(|r| dock.visit() > r.key.visit)
            && dock.sequence() > self.permission.dock.sequence()
            && dock.origin() == DockOrigin::PhysicalEntry
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let p = self.permission;
        let account = world.commander_account.as_ref().ok_or(INVALID)?;
        let owner = world.commander_id().ok_or(INVALID)?.seed();
        let hull = p.dock.ship().ordinal();
        let validate_dock = |dock: DockContext, tick: u64| {
            let nav = world.navigation.ok_or(INVALID)?;
            if dock.system() != SystemId::AVENOR
                || dock.owner() != nav.owner()
                || dock.ship() != nav.ship()
                || dock.tick() > tick
                || tick > world.state.tick
                || dock.sequence() > nav.dock_sequence()
                || world.modular.rejects_historical_berth(dock)
                || world
                    .current_dock_context()
                    .is_some_and(|now| now.sequence() == dock.sequence() && now != dock)
            {
                return Err(INVALID);
            }
            match dock.origin() {
                DockOrigin::InitialStart
                    if dock.sequence() == 1 && dock.visit() == 1 && dock.tick() == 0 => {}
                DockOrigin::PhysicalEntry
                    if dock.sequence() > 1
                        && dock.tick() > 0
                        && (!world.damage.enabled()
                            || world.damage.berth_clock(dock.sequence()).is_some()) => {}
                _ => return Err(INVALID),
            }
            world.jump_journal.validate_passenger_berth(dock, tick)
        };
        validate_dock(p.dock, p.tick)?;
        if p.account_revision > account.revision()
            || p.computer == 0
            || world
                .modular
                .survey_computer_at_account_revision(owner, p.account_revision)?
                != Some(p.computer)
            || !reachable(world, p.fuel, p.account_revision)
        {
            return Err(INVALID);
        }
        let mut previous_end = p.tick;
        for (ordinal, r) in self.readings.iter().enumerate() {
            let k = r.key;
            if usize::from(k.ordinal) != ordinal
                || k.owner != owner
                || k.hull != hull
                || k.visit <= p.dock.visit()
                || r.window.start_tick < previous_end
                || r.window.end_tick > world.state.tick
                || r.window.end_tick.checked_sub(r.window.start_tick) != Some(720)
                || world
                    .jump_journal
                    .system_at_visit(k.visit, r.window.start_tick)?
                    != SystemId::RENAS
                || world
                    .jump_journal
                    .system_at_visit(k.visit, r.window.end_tick)?
                    != SystemId::RENAS
                || world
                    .modular
                    .survey_computer_at_tick(owner, r.window.start_tick, k.visit)
                    != Some((k.computer, k.fit_revision))
                || world
                    .modular
                    .survey_computer_at_tick(owner, r.window.end_tick, k.visit)
                    != Some((k.computer, k.fit_revision))
            {
                return Err(INVALID);
            }
            let marker = marker_pose(ordinal);
            for sample in [r.first, r.last] {
                let ray = sample.ray().ok_or(INVALID)?;
                let distance = marker_surface_distance_up_to(ray, marker, 1500.).ok_or(INVALID)?;
                if !within_view(ray, marker, distance) {
                    return Err(INVALID);
                }
            }
            previous_end = r.window.end_tick;
        }
        if !self.hits.valid(
            p.account_revision,
            p.dock,
            world.combat_identity().ok_or(INVALID)?.visit,
            self.terminal.map_or(world.snapshot().tick, |t| t.tick),
            &world.jump_journal,
            |i| self.readings.get(i).map(|r| r.window.end_tick),
        ) {
            return Err(INVALID);
        }
        if let Some(t) = self.terminal {
            validate_dock(t.dock, t.tick)?;
            if t.tick < previous_end
                || t.dock.sequence() < p.dock.sequence()
                || t.receipt_revision.is_some_and(|r| {
                    r <= p.account_revision || r > account.revision() || !self.can_receive(t.dock)
                })
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        let p = self.permission;
        p.dock.encode_save(w);
        w.u64(p.tick);
        w.u64(p.account_revision);
        w.u64(p.computer);
        w.u16(p.fuel);
        w.u8(self.readings.len() as u8);
        for r in &self.readings {
            let k = r.key;
            w.u64(k.owner);
            w.u64(k.hull);
            w.u64(k.visit);
            w.u64(k.computer);
            w.u64(k.fit_revision);
            w.u8(k.ordinal);
            w.u64(r.window.start_tick);
            w.u64(r.window.end_tick);
            r.first.encode(w);
            r.last.encode(w);
        }
        self.hits.encode(w);
        w.option(self.terminal.as_ref(), |w, t| {
            t.dock.encode_save(w);
            w.u64(t.tick);
            w.option(t.receipt_revision.as_ref(), |w, n| w.u64(*n));
        });
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let permission = Permission {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            account_revision: r.u64()?,
            computer: r.u64()?,
            fuel: r.u16()?,
        };
        let count = r.u8()?;
        if count > 3 {
            return Err(INVALID);
        }
        let mut readings = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let key = ScanKey {
                owner: r.u64()?,
                hull: r.u64()?,
                visit: r.u64()?,
                computer: r.u64()?,
                fit_revision: r.u64()?,
                ordinal: r.u8()?,
            };
            readings.push(Reading {
                key,
                window: ReadingWindow {
                    start_tick: r.u64()?,
                    end_tick: r.u64()?,
                },
                first: Sample::decode(r)?,
                last: Sample::decode(r)?,
            });
        }
        let hits = MarkerImpacts::decode(r)?;
        let terminal = r.option(|r| {
            Ok(Terminal {
                dock: DockContext::decode_save(r)?,
                tick: r.u64()?,
                receipt_revision: r.option(|r| r.u64())?,
            })
        })?;
        Ok(Self {
            permission,
            readings,
            hits,
            terminal,
            clock: ObservationClock::default(),
            first: None,
        })
    }
}

fn reachable(world: &World, fuel: u16, revision: u64) -> bool {
    let Some(owner) = world.commander_id() else {
        return false;
    };
    let Ok((drive_reach, capacity)) = world
        .modular
        .survey_reach_at_revision(owner.seed(), revision)
    else {
        return false;
    };
    let Ok(nav) = OriginalNavigation::bundled() else {
        return false;
    };
    let Ok(distance) = nav.distance_ly(SystemId::AVENOR, SystemId::RENAS) else {
        return false;
    };
    distance <= drive_reach
        && stock_jump_fuel_cost(distance).is_ok_and(|cost| cost <= fuel && fuel <= capacity)
}

impl World {
    pub(crate) fn survey_receipt_earned(&self) -> bool {
        self.survey.as_ref().is_some_and(State::received)
    }
    pub fn survey_permission_hint(&self) -> Option<&'static str> {
        if self.survey.is_some() || self.current_dock_context()?.system() != SystemId::AVENOR {
            return None;
        }
        if self.targeting_tier().is_none() {
            Some("Orbital survey: fit a targeting computer to request permission.")
        } else if !self.original_service_has_capacity() {
            Some("Orbital survey: complete another contract to free a slot.")
        } else {
            Some("Orbital survey: check your fuel and fitted drive for Renas.")
        }
    }
    pub fn survey_readings(&self) -> usize {
        self.survey.as_ref().map_or(0, |s| s.readings.len())
    }
    pub fn review_consented_survey(&self, action: SurveyAction) -> Option<SurveyReview> {
        let session = self.station_command_admission(self.state.tick).ok()?;
        let dock = self.current_dock_context()?;
        if dock.system() != SystemId::AVENOR || dock.origin() == DockOrigin::RemoteUtilityEntry {
            return None;
        }
        let account = self.commander_account.as_ref()?;
        match (action, self.survey.as_ref()) {
            (SurveyAction::Accept, None) => {
                self.targeting_tier()?;
                if !self.original_service_has_capacity()
                    || !reachable(self, account.fuel_tenths(), account.revision())
                {
                    return None;
                }
            }
            (SurveyAction::Receive, Some(s)) if s.terminal.is_none() && s.can_receive(dock) => {}
            (SurveyAction::Cancel, Some(s)) if s.terminal.is_none() => {}
            _ => return None,
        }
        Some(SurveyReview {
            action,
            dock,
            epoch: session.epoch(),
            account_revision: account.revision(),
            measurements: self.survey_readings() as u8,
        })
    }

    pub fn publish_consented_survey<T, E: core::fmt::Display>(
        &mut self,
        review: SurveyReview,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        if self.review_consented_survey(review.action) != Some(review) {
            return Err("Survey review is no longer current".into());
        }
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let tick = self.state.tick;
        let account = candidate
            .commander_account
            .as_ref()
            .ok_or("Commander account unavailable")?;
        match review.action {
            SurveyAction::Accept => {
                let computer = candidate
                    .modular
                    .ledger(&candidate, account)
                    .map_err(|e| e.to_string())?
                    .fitted(ModuleSlot::Targeting)
                    .ok_or("Fit a targeting computer")?
                    .id;
                let issued = account
                    .prepare_debit(0)
                    .map_err(|e| format!("Survey permission refused: {e:?}"))?;
                candidate.survey = Some(State {
                    permission: Permission {
                        dock: review.dock,
                        tick,
                        account_revision: issued.revision(),
                        computer,
                        fuel: account.fuel_tenths(),
                    },
                    readings: Vec::new(),
                    hits: MarkerImpacts::default(),
                    terminal: None,
                    clock: ObservationClock::default(),
                    first: None,
                });
                candidate.commander_account = Some(issued);
            }
            SurveyAction::Receive | SurveyAction::Cancel => {
                let r = if review.action == SurveyAction::Receive {
                    let paid = account
                        .prepare_survey_reward()
                        .map_err(|e| format!("Survey settlement refused: {e:?}"))?;
                    let r = paid.revision();
                    candidate.commander_account = Some(paid);
                    Some(r)
                } else {
                    None
                };
                candidate
                    .survey
                    .as_mut()
                    .ok_or("Survey permission unavailable")?
                    .terminal = Some(Terminal {
                    dock: review.dock,
                    tick,
                    receipt_revision: r,
                });
            }
        }
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let result = writer(&bytes).map_err(|e| e.to_string())?;
        self.survey = candidate.survey;
        self.commander_account = candidate.commander_account;
        Ok(result)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurveyMarkerId {
    pub permission_revision: u64,
    pub ordinal: u8,
    pub carrier: crate::CombatIdentity,
}

impl SurveyMarkerId {
    pub fn label(self) -> &'static str {
        SURVEY_TARGETS
            .get(usize::from(self.ordinal))
            .copied()
            .unwrap_or("Unknown survey marker")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurveyMarker {
    pub id: SurveyMarkerId,
    pub pose: RigidPose,
}

impl World {
    pub(in crate::flight) fn survey_stock_at(
        &self,
        tick: u64,
        visit: u64,
        emission: u64,
    ) -> Option<(u64, [u16; 3])> {
        let survey = self.survey.as_ref()?;
        (survey.permission.tick <= tick
            && visit > survey.permission.dock.visit()
            && survey
                .terminal
                .is_none_or(|t| t.tick >= tick || t.dock.visit() >= visit))
        .then(|| {
            (
                survey.permission.account_revision,
                std::array::from_fn(|ordinal| survey.hits.energy_at(ordinal, emission)),
            )
        })
    }
    pub fn survey_markers(&self) -> Vec<SurveyMarker> {
        let Some(s) = self.survey.as_ref().filter(|s| s.active()) else {
            return Vec::new();
        };
        let Some(carrier) = self
            .combat_identity()
            .filter(|c| c.system == SystemId::RENAS)
        else {
            return Vec::new();
        };
        let opening = s.permission.dock;
        if self.state.mode != crate::FlightMode::Flight
            || carrier.hull != opening.ship().ordinal()
            || carrier.owner != opening.owner().seed()
            || carrier.visit <= opening.visit()
        {
            return Vec::new();
        }
        (0..3)
            .filter(|i| s.hits.energy(usize::from(*i)) > 0)
            .map(|ordinal| SurveyMarker {
                id: SurveyMarkerId {
                    ordinal,
                    permission_revision: s.permission.account_revision,
                    carrier,
                },
                pose: marker_pose(usize::from(ordinal)),
            })
            .collect()
    }
    pub(super) fn interrupt_orbital_reading(&mut self) {
        self.interrupt_outlook_reading();
        self.glass_readings.interrupt();
        if let Some(survey) = self.survey.as_mut() {
            survey.clock = ObservationClock::default();
            survey.first = None;
        }
    }

    pub(super) fn nearest_orbital_marker(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(crate::TargetIdentity, RigidPose, f64)> {
        let outlook = self
            .nearest_outlook_marker(ray, limit)
            .map(|(marker, distance)| {
                (
                    crate::TargetIdentity::Outlook(marker.id),
                    marker.pose,
                    distance,
                    marker.id.admission_revision(),
                    marker.id.ordinal(),
                )
            });
        let survey = self
            .nearest_survey_marker(ray, limit)
            .map(|(marker, distance)| {
                (
                    crate::TargetIdentity::Survey(marker.id),
                    marker.pose,
                    distance,
                    marker.id.permission_revision,
                    marker.id.ordinal,
                )
            });
        let clock = self
            .nearest_glass_clock(ray, limit)
            .map(|(clock, distance)| {
                (
                    crate::TargetIdentity::GlassClock(clock.id),
                    clock.pose,
                    distance,
                    self.glass_meridian.map_or(0, |p| p.revision()),
                    clock.id.lineage as u8,
                )
            });
        outlook
            .into_iter()
            .chain(survey)
            .chain(clock)
            .min_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| (a.3, a.4).cmp(&(b.3, b.4)))
            })
            .map(|(id, pose, distance, _, _)| (id, pose, distance))
    }
    pub(super) fn survey_laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, crate::FlightView, u64, crate::OrdinaryWeapon)> + '_ {
        self.survey
            .iter()
            .flat_map(|survey| survey.hits.laser_receipts())
    }

    pub(super) fn survey_hit_has_room(&self, remaining: usize) -> bool {
        self.survey.as_ref().is_some_and(|s| s.hits.has_room())
            && remaining >= MarkerImpacts::HIT_SAVE_BYTES
    }
    pub(super) fn record_survey_laser_hit(
        &mut self,
        id: SurveyMarkerId,
        weapon: crate::OrdinaryWeapon,
        facing: crate::FlightView,
        emission: u64,
    ) {
        let hit = Hit::capture(
            self,
            id.permission_revision,
            id.carrier.visit,
            id.ordinal,
            weapon,
            facing,
            emission,
        );
        if let Some(s) = self.survey.as_mut() {
            s.hits.push(hit);
        }
    }
    pub(super) fn nearest_survey_marker(
        &self,
        ray: RigidPose,
        limit: f64,
    ) -> Option<(SurveyMarker, f64)> {
        self.survey_markers()
            .into_iter()
            .filter_map(|m| marker_surface_distance_up_to(ray, m.pose, limit).map(|d| (m, d)))
            .min_by(|(a, d), (b, e)| d.total_cmp(e).then(a.id.ordinal.cmp(&b.id.ordinal)))
    }
    pub(super) fn survey_opening(&self) -> Option<(ScanKey, Sample)> {
        if self.survey.as_ref()?.terminal.is_some()
            || self.is_paused()
            || self.flight_view() != crate::FlightView::Front
            || self.emp.electrical_disabled()
            || self.state.mode != crate::FlightMode::Flight
            || self.navigation?.snapshot(0).travel.is_some()
            || self.combat_snapshot()?.player.destroyed
        {
            return None;
        }
        let crate::TargetIdentity::Survey(id) = self.selected_orbital_target()? else {
            return None;
        };
        if usize::from(id.ordinal) != self.survey_readings() {
            return None;
        }
        let sample = Sample::capture(self);
        let ray = sample.ray()?;
        let (selected, pose, distance) = self.nearest_orbital_marker(ray, 1500.0)?;
        if selected != crate::TargetIdentity::Survey(id)
            || !within_view(ray, pose, distance)
            || !self.orbital_surface_unobstructed(ray, distance)
        {
            return None;
        }
        let ledger = self
            .modular
            .ledger(self, self.commander_account.as_ref()?)
            .ok()?;
        Some((
            ScanKey {
                owner: id.carrier.owner,
                hull: id.carrier.hull,
                visit: id.carrier.visit,
                ordinal: id.ordinal,
                computer: ledger.fitted(ModuleSlot::Targeting)?.id,
                fit_revision: ledger.revision,
            },
            sample,
        ))
    }
    pub(super) fn advance_survey(&mut self, start: Option<(ScanKey, Sample)>) {
        let end = self.survey_opening();
        let Some(s) = self.survey.as_mut() else {
            return;
        };
        let completed = s
            .clock
            .advance(start.map(|v| v.0), end.map(|v| v.0), self.state.tick);
        if let (Some(window), Some((key, last))) = (completed, end) {
            let Some(first) = s.first.take() else {
                return;
            };
            let reading = Reading {
                key,
                window,
                first,
                last,
            };
            if self.mission_has_room(
                crate::save::Mission::Survey,
                7 * size_of::<u64>() + 1 + 2 * Sample::SAVE_BYTES,
            ) && let Some(s) = self.survey.as_mut()
            {
                s.readings.push(reading);
            }
        } else if s.clock.elapsed_ticks() == 1 {
            s.first = start.map(|v| v.1);
        } else if s.clock.elapsed_ticks() == 0 {
            s.first = None;
        }
    }
    pub fn survey_unread_loss(&self) -> Option<&'static str> {
        let state = self.survey.as_ref().filter(|s| s.active())?;
        (state.readings.len()..SURVEY_TARGETS.len())
            .find(|i| state.hits.energy(*i) == 0)
            .map(|i| SURVEY_TARGETS[i])
    }
    pub fn survey_elapsed_ticks(&self) -> u64 {
        self.survey.as_ref().map_or(0, |s| s.clock.elapsed_ticks())
    }
}

#[cfg(test)]
pub(in crate::flight) mod tests;
