//! Avenor's finite field-five permit. Protected cargo uses the physical mining ledger's
//! original fragment indices and the real collecting carrier's paid equipment.
use super::{AccountEffect, AccountEvent, World};
use crate::mining::{AsteroidId, OreId};
use crate::navigation::{
    DockContext, DockOrigin, OriginalNavigation, SystemId, stock_jump_fuel_cost,
};
use crate::save::{Reader, SaveError, Writer};
use crate::station_services::CommodityId;

const INVALID: SaveError = SaveError::InvalidState("measured extraction custody");
const COUNT: usize = 12;
const REWARD: u32 = 8900;
const RELEASE: u8 = 20;
// Three desk receipts, the source work and twelve intakes, including their maximum
// motion and loss evidence, must fit before the pilot can accept the finite permit.
pub(super) const SAVE_RECORD_BYTES: usize = 493;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractionAction {
    Accept,
    Process,
    Receive,
    Return,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtractionReview {
    pub action: ExtractionAction,
    dock: DockContext,
    epoch: u64,
    revision: u64,
    captures: u8,
}
/// One graded tonne and the public transactions that produced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtractionProduct {
    pub carrier: crate::navigation::PlayerShipId,
    pub permission_revision: u64,
    pub input: OreId,
    pub intake_revision: u64,
    pub processing_revision: u64,
    pub mass_kg: u16,
    pub custody: ExtractionCustody,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractionCustody {
    Held,
    Received(u64),
    Returned(u64),
    Lost(u64),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Desk {
    pub(super) dock: DockContext,
    pub(super) tick: u64,
    pub(super) revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Work {
    emission: u64,
    designated: bool,
}
#[derive(Clone, Debug)]
pub(super) struct State {
    opening: Desk,
    fuel: u16,
    fit: [u64; 4],
    work: Option<Work>,
    // Each slot belongs to the corresponding physical field 5/rock 0 fragment.
    // A nonzero value names its actual scoop publication in the commander's account.
    captured: [u64; COUNT],
    lost_on_departure: Option<u64>,
    released_reservations: Option<u64>,
    hull_loss: Option<(u64, u64)>,
    turn_rate: f64,
    capture_turns: [f64; COUNT],
    processed: Option<Desk>,
    closed: Option<(Desk, bool)>,
}

impl State {
    pub(super) fn paid(&self) -> bool {
        self.closed.is_some_and(|(_, paid)| paid)
    }
    fn captures(&self) -> u16 {
        self.captured.iter().filter(|v| **v != 0).count() as u16
    }
    fn failed(&self) -> bool {
        self.work.is_some_and(|w| !w.designated)
            || self.lost_on_departure.is_some()
            || self.hull_loss.is_some()
    }
    pub(super) fn active(&self) -> bool {
        self.closed.is_none() && !self.failed()
    }
    pub(super) fn tonnes(&self) -> u16 {
        if self.closed.is_some() || self.hull_loss.is_some() {
            0
        } else if self.failed() {
            self.captures()
        } else {
            COUNT as u16
        }
    }
    fn input(id: OreId) -> Option<usize> {
        let n = usize::from(id.fragment());
        (original_rock(id.asteroid()) && n < COUNT).then_some(n)
    }
    pub(super) fn reserved_fragment(&self, id: OreId) -> Option<usize> {
        let n = Self::input(id)?;
        (self.active() && self.captured[n] == 0 && self.work.is_some_and(|w| w.designated))
            .then_some(n)
    }
    pub(super) fn owns_intake(&self, revision: u64) -> bool {
        revision != 0 && self.captured.contains(&revision)
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        let allocated = COUNT as i16;
        let held = self.captures() as i16;
        let prior = if self.released_reservations.is_some() {
            held
        } else {
            allocated
        };
        std::iter::once((self.opening.revision, allocated))
            .chain(self.released_reservations.map(|r| (r, held - allocated)))
            .chain(self.hull_loss.map(|(_, r)| (r, -prior)))
            .chain(self.closed.map(|(d, _)| (d.revision, -prior)))
    }
    pub(super) fn events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        std::iter::once(AccountEvent {
            revision: self.opening.revision,
            effect: AccountEffect::ObserveFuel(self.fuel),
        })
        .chain(
            self.captured
                .iter()
                .copied()
                .filter(|v| *v != 0)
                .map(|revision| AccountEvent {
                    revision,
                    effect: AccountEffect::Debit(0),
                }),
        )
        .chain(
            self.released_reservations
                .into_iter()
                .chain(self.hull_loss.map(|(_, r)| r))
                .map(|revision| AccountEvent {
                    revision,
                    effect: AccountEffect::Debit(0),
                }),
        )
        .chain(self.processed.into_iter().map(|s| AccountEvent {
            revision: s.revision,
            effect: AccountEffect::Debit(0),
        }))
        .chain(self.closed.into_iter().map(|(s, paid)| AccountEvent {
            revision: s.revision,
            effect: AccountEffect::Reward(if paid { REWARD } else { 0 }),
        }))
    }
    pub(super) fn revisions(&self) -> u64 {
        1 + u64::from(self.captures())
            + u64::from(self.released_reservations.is_some())
            + u64::from(self.hull_loss.is_some())
            + u64::from(self.processed.is_some())
            + u64::from(self.closed.is_some())
    }
    pub(super) fn income(&self) -> u32 {
        if self.paid() { REWARD } else { 0 }
    }
    pub(super) fn turn_rate(&self) -> f64 {
        self.turn_rate
    }
    pub(super) fn observe_rotation(&mut self, old: [f32; 4], new: [f32; 4]) {
        if old == new || !self.active() || self.captures() == COUNT as u16 {
            self.turn_rate = 0.;
            return;
        }
        self.turn_rate = rotation_rate(old, new);
    }
    pub(super) fn record_work(&mut self, emission: u64, designated: bool) {
        if self.active() && self.work.is_none() {
            self.work = Some(Work {
                emission,
                designated,
            });
        }
    }
    pub(super) fn record_departure(&mut self, tick: u64) {
        if self.active() && self.work.is_some() && self.captures() < COUNT as u16 {
            self.lost_on_departure = Some(tick);
        }
    }
    pub(super) fn capture(&mut self, index: usize, revision: u64) {
        self.captured[index] = revision;
        self.capture_turns[index] = self.turn_rate;
    }
}
pub(super) fn rotation_rate(old: [f32; 4], new: [f32; 4]) -> f64 {
    if old == new {
        return 0.;
    }
    // Quaternion sign does not affect orientation. Normalise the f32 values in f64
    // so that rounding does not create apparent rotation at low angular speeds.
    let a = old.map(f64::from);
    let b = new.map(f64::from);
    let norm = |v: [f64; 4]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let cos = a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / (norm(a) * norm(b));

    2.0 * cos.abs().clamp(0., 1.).acos() / f64::from(crate::flight::FIXED_DELTA_SECONDS)
}
fn original_rock(id: AsteroidId) -> bool {
    id.system() == SystemId::AVENOR && id.original_field() == 5 && id.original_rock() == 0
}
impl Desk {
    pub(super) fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
        w.u64(self.revision);
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            revision: r.u64()?,
        })
    }
}
impl State {
    pub(super) fn encode_record(&self, w: &mut Writer) -> Result<(), SaveError> {
        if w.bytes.len() + 2 + SAVE_RECORD_BYTES + 8 > crate::save::MAX_SAVE_BYTES {
            return Err(SaveError::TooLarge);
        }
        let mut payload = Writer::new();
        self.encode(&mut payload);
        if payload.bytes.len() > SAVE_RECORD_BYTES {
            return Err(SaveError::TooLarge);
        }
        w.u16(payload.bytes.len() as u16);
        payload.bytes.resize(SAVE_RECORD_BYTES, 0);
        w.bytes.extend(payload.bytes);
        Ok(())
    }
    pub(super) fn decode_record(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let used = usize::from(r.u16()?);
        let bytes = r.fixed::<SAVE_RECORD_BYTES>()?;
        if used > SAVE_RECORD_BYTES || bytes[used..].iter().any(|b| *b != 0) {
            return Err(INVALID);
        }
        let mut payload = Reader::new(&bytes[..used]);
        let state = Self::decode(&mut payload)?;
        if !payload.finished() {
            return Err(INVALID);
        }
        Ok(state)
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        self.opening.encode(w);
        w.u16(self.fuel);
        for v in self.fit {
            w.u64(v);
        }
        w.option(self.work.as_ref(), |w, x| {
            w.u64(x.emission);
            w.u8(u8::from(x.designated))
        });
        for revision in self.captured {
            w.u64(revision);
        }
        w.option(self.lost_on_departure.as_ref(), |w, v| w.u64(*v));
        if let Some(r) = self.released_reservations {
            w.u64(r);
        }
        w.option(self.processed.as_ref(), |w, d| d.encode(w));
        w.option(self.closed.as_ref(), |w, (d, paid)| {
            d.encode(w);
            w.u8(u8::from(*paid))
        });
        if self.hull_loss.is_some()
            || self.turn_rate != 0.
            || self.capture_turns.iter().any(|v| *v != 0.)
        {
            w.bytes.extend(b"MG12MOT1");
            w.option(self.hull_loss.as_ref(), |w, (tick, revision)| {
                w.u64(*tick);
                w.u64(*revision)
            });
            w.u64(self.turn_rate.to_bits());
            for rate in self.capture_turns {
                w.u64(rate.to_bits());
            }
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        fn flag(r: &mut Reader<'_>) -> Result<bool, SaveError> {
            match r.u8()? {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(INVALID),
            }
        }
        let opening = Desk::decode(r)?;
        let fuel = r.u16()?;
        let mut fit = [0; 4];
        for v in &mut fit {
            *v = r.u64()?;
        }
        let work = r.option(|r| {
            Ok(Work {
                emission: r.u64()?,
                designated: flag(r)?,
            })
        })?;
        let mut captured = [0; COUNT];
        for v in &mut captured {
            *v = r.u64()?;
        }
        let lost_on_departure = r.option(|r| r.u64())?;
        let released_reservations =
            if lost_on_departure.is_some() || work.is_some_and(|w| !w.designated) {
                Some(r.u64()?)
            } else {
                None
            };
        let processed = r.option(Desk::decode)?;
        let closed = r.option(|r| Ok((Desk::decode(r)?, flag(r)?)))?;
        let mut hull_loss = None;
        let mut turn_rate = 0.0;
        let mut capture_turns = [0.; COUNT];
        if !r.finished() {
            if r.fixed::<8>()? != *b"MG12MOT1" {
                return Err(INVALID);
            }
            hull_loss = r.option(|r| Ok((r.u64()?, r.u64()?)))?;
            turn_rate = f64::from_bits(r.u64()?);
            for v in &mut capture_turns {
                *v = f64::from_bits(r.u64()?);
            }
        }
        Ok(Self {
            opening,
            fuel,
            fit,
            work,
            captured,
            lost_on_departure,
            released_reservations,
            hull_loss,
            turn_rate,
            capture_turns,
            processed,
            closed,
        })
    }
}

impl World {
    pub(crate) fn extraction_clue(&self) -> bool {
        self.extraction.as_ref().is_some_and(State::paid)
    }
    pub(super) fn observe_extraction_departure(
        &mut self,
        previous: SystemId,
        new: SystemId,
        tick: u64,
    ) {
        if previous != SystemId::AVENOR || previous == new {
            return;
        }
        if let Some(s) = self.extraction.as_mut() {
            let before = s.tonnes();
            s.record_departure(tick);
            if before > s.tonnes()
                && let Some(a) = self.commander_account.as_mut()
            {
                s.released_reservations = Some(a.release_service_cargo(before - s.tonnes()));
            }
        }
    }
    pub(super) fn observe_extraction_hull_loss(&mut self, tick: u64) {
        let Some(s) = self.extraction.as_mut() else {
            return;
        };
        if !self.pulse.alive()
            && s.closed.is_none()
            && s.tonnes() > 0
            && let Some(a) = self.commander_account.as_mut()
        {
            s.hull_loss = Some((tick, a.release_service_cargo(s.tonnes())));
        }
    }
    pub(super) fn extraction_source_work(&mut self, emission: u64, designated: bool) {
        if let Some(s) = self.extraction.as_mut() {
            let before = s.tonnes();
            s.record_work(emission, designated);
            if before > s.tonnes()
                && let Some(a) = self.commander_account.as_mut()
            {
                s.released_reservations = Some(a.release_service_cargo(before - s.tonnes()));
            }
        }
    }
    pub fn measured_extraction_counts(&self) -> Option<(u16, u16)> {
        self.extraction.as_ref().map(|s| {
            (
                s.captures(),
                if s.processed.is_some() && s.closed.is_none() && s.hull_loss.is_none() {
                    COUNT as u16
                } else {
                    0
                },
            )
        })
    }
    /// Recover identities from the durable processing operation and its twelve original inputs.
    pub fn measured_extraction_products(&self) -> Vec<ExtractionProduct> {
        let Some((s, process)) = self
            .extraction
            .as_ref()
            .and_then(|s| Some((s, s.processed?)))
        else {
            return Vec::new();
        };
        let custody = match s.closed {
            None => s.hull_loss.map_or(ExtractionCustody::Held, |(_, rev)| {
                ExtractionCustody::Lost(rev)
            }),
            Some((desk, true)) => ExtractionCustody::Received(desk.revision),
            Some((desk, false)) => ExtractionCustody::Returned(desk.revision),
        };
        let mut products: Vec<_> = self
            .mining
            .collections()
            .iter()
            .filter(|c| s.owns_intake(c.revision))
            .map(|c| ExtractionProduct {
                carrier: s.opening.dock.ship(),
                permission_revision: s.opening.revision,
                input: c.id,
                intake_revision: c.revision,
                processing_revision: process.revision,
                mass_kg: 1000,
                custody,
            })
            .collect();
        products.sort_by_key(|p| p.input.fragment());
        products
    }
    fn actual_extraction_fit(&self) -> Option<[u64; 4]> {
        let account = self.commander_account.as_ref()?;
        self.modular
            .extraction_fit_at(account.revision(), self.commander_id()?.seed())
            .ok()
            .flatten()
    }
    pub(super) fn extraction_scoop_current(&self, item: u64) -> bool {
        self.commander_account
            .as_ref()
            .zip(self.commander_id())
            .is_some_and(|(account, owner)| {
                self.modular
                    .extraction_scoop_at(account.revision(), owner.seed())
                    .ok()
                    .flatten()
                    == Some(item)
            })
    }
    pub(super) fn extraction_occupancy(&self) -> (usize, usize) {
        (
            usize::from(self.extraction.is_some()),
            usize::from(self.extraction.as_ref().is_some_and(State::active)),
        )
    }
    pub(super) fn extraction_fit_current(&self) -> bool {
        self.actual_extraction_fit().is_some()
    }
    pub(super) fn extraction_reserves_mining_source(&self, id: AsteroidId) -> bool {
        original_rock(id)
            && self.extraction.as_ref().is_some_and(State::active)
            && self.extraction_fit_current()
    }
    pub fn next_extraction_review(&self) -> Option<ExtractionReview> {
        [
            ExtractionAction::Receive,
            ExtractionAction::Process,
            ExtractionAction::Accept,
        ]
        .into_iter()
        .find_map(|action| self.review_measured_extraction(action))
    }

    pub fn review_measured_extraction(&self, action: ExtractionAction) -> Option<ExtractionReview> {
        let tick = self.snapshot().tick;
        let epoch = self.station_command_admission(tick).ok()?.epoch();
        let dock = self.current_dock_context()?;
        let account = self.commander_account.as_ref()?;
        if !self.pulse.alive() {
            return None;
        }
        let captures = match (&self.extraction, action) {
            (None, ExtractionAction::Accept) if dock.system() == SystemId::AVENOR => {
                if !self.mining.enabled()
                    || self.test_tank_overfit()
                    || self.xyzzy_snapshot().is_some_and(|s| s.unlimited_fuel)
                {
                    return None;
                }
                self.actual_extraction_fit()?;
                let body = self
                    .mining
                    .bodies()
                    .into_iter()
                    .find(|b| original_rock(b.id))?;
                let range = OriginalNavigation::bundled()
                    .ok()?
                    .distance_ly(SystemId::AVENOR, SystemId::RENAS)
                    .ok()?;
                let cargo = self.service_snapshot()?;
                if body.initial_units != RELEASE
                    || body.commodity != CommodityId::Minerals
                    || body.remaining_energy != body.energy
                    || !self.original_service_has_capacity()
                    || range > self.jump_reach_ly()?
                    || stock_jump_fuel_cost(range).ok()? > account.fuel_tenths()
                    || cargo.used_tonnes.checked_add(COUNT as u16)? > cargo.hold_capacity_tonnes
                {
                    return None;
                }
                0
            }
            (Some(s), _) if s.closed.is_none() && s.opening.dock.ship() == dock.ship() => {
                let receiving = dock.system() == SystemId::RENAS
                    && dock.origin() == DockOrigin::PhysicalEntry
                    && dock.visit() > s.opening.dock.visit();
                match action {
                    ExtractionAction::Process
                        if receiving
                            && s.active()
                            && s.captures() == COUNT as u16
                            && s.processed.is_none() => {}
                    ExtractionAction::Receive
                        if receiving && s.active() && s.processed.is_some() => {}
                    ExtractionAction::Return
                        if dock.system() == SystemId::AVENOR
                            && s.hull_loss.is_none()
                            && (s.active() || s.captures() > 0) => {}
                    _ => return None,
                }
                s.captures() as u8
            }
            _ => return None,
        };
        Some(ExtractionReview {
            action,
            dock,
            epoch,
            revision: account.revision(),
            captures,
        })
    }

    pub fn publish_measured_extraction<T, E: std::fmt::Display>(
        &mut self,
        review: ExtractionReview,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        if self.review_measured_extraction(review.action) != Some(review) {
            return Err("The measured extraction review changed".into());
        }
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let desk = Desk {
            dock: review.dock,
            tick: self.state.tick,
            revision: review
                .revision
                .checked_add(1)
                .ok_or("Account revision exhausted")?,
        };
        let reward = if review.action == ExtractionAction::Receive {
            REWARD
        } else {
            0
        };
        match review.action {
            ExtractionAction::Accept => {
                candidate.extraction = Some(State {
                    opening: desk,
                    fuel: self
                        .commander_account
                        .as_ref()
                        .ok_or("Missing account")?
                        .fuel_tenths(),
                    fit: self
                        .actual_extraction_fit()
                        .ok_or("Missing extraction equipment")?,
                    work: None,
                    captured: [0; COUNT],
                    lost_on_departure: None,
                    released_reservations: None,
                    hull_loss: None,
                    turn_rate: 0.,
                    capture_turns: [0.; COUNT],
                    processed: None,
                    closed: None,
                });
            }
            ExtractionAction::Process => {
                candidate
                    .extraction
                    .as_mut()
                    .ok_or("Missing permit")?
                    .processed = Some(desk)
            }
            ExtractionAction::Receive | ExtractionAction::Return => {
                candidate
                    .extraction
                    .as_mut()
                    .ok_or("Missing permit")?
                    .closed = Some((desk, review.action == ExtractionAction::Receive))
            }
        }
        let before = self.extraction.as_ref().map_or(0, State::tonnes);
        let after = candidate.extraction.as_ref().map_or(0, State::tonnes);
        candidate.commander_account = Some(
            candidate
                .commander_account
                .as_ref()
                .ok_or("Missing account")?
                .prepare_service_cargo_delta(before, after, reward, desk.revision)
                .ok_or("Extraction account refused")?,
        );
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let ack = writer(&bytes).map_err(|e| e.to_string())?;
        self.extraction = candidate.extraction;
        self.commander_account = candidate.commander_account;
        Ok(ack)
    }
}

impl State {
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        if !world.mining.enabled()
            || !(0.0..=400.0).contains(&self.turn_rate)
            || self
                .capture_turns
                .iter()
                .zip(self.captured)
                .any(|(v, rev)| !(0.0..=400.0).contains(v) || rev == 0 && *v != 0.)
        {
            return Err(INVALID);
        }
        let owner = world.commander_id().ok_or(INVALID)?.seed();
        let fuel = stock_jump_fuel_cost(
            OriginalNavigation::bundled()
                .map_err(|_| INVALID)?
                .distance_ly(SystemId::AVENOR, SystemId::RENAS)
                .map_err(|_| INVALID)?,
        )
        .map_err(|_| INVALID)?;
        let validate_desk = |desk: Desk, system: SystemId| {
            if desk.dock.owner().seed() != owner
                || desk.dock.ship() != self.opening.dock.ship()
                || desk.dock.system() != system
                || desk.dock.tick() > desk.tick
                || desk.tick > world.state.tick
                || desk.revision == 0
                || desk.revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
            {
                return Err(INVALID);
            }
            world
                .jump_journal
                .validate_passenger_berth(desk.dock, desk.tick)
        };
        validate_desk(self.opening, SystemId::AVENOR)?;
        if self.fuel < fuel
            || world
                .modular
                .extraction_fit_at(self.opening.revision, owner)?
                != Some(self.fit)
        {
            return Err(INVALID);
        }
        let body = world
            .mining
            .bodies()
            .into_iter()
            .find(|b| original_rock(b.id))
            .ok_or(INVALID)?;
        if body.initial_units != RELEASE || body.commodity != CommodityId::Minerals {
            return Err(INVALID);
        }
        self.validate_work(world, owner, &body)?;
        let last = self.validate_captures(world, owner)?;
        if let Some(tick) = self.lost_on_departure
            && (self.captures() == COUNT as u16
                || world
                    .mining
                    .expiry_for(body.id)
                    .is_none_or(|(t, _)| t != tick)
                || self.work.is_none())
        {
            return Err(INVALID);
        }
        self.validate_terminal_receipts(world, last, validate_desk)
    }

    fn validate_terminal_receipts(
        &self,
        world: &World,
        mut last: u64,
        validate_desk: impl Fn(Desk, SystemId) -> Result<(), SaveError>,
    ) -> Result<(), SaveError> {
        if let Some(rev) = self.released_reservations {
            if rev <= last
                || (self.lost_on_departure.is_none() && !self.work.is_some_and(|w| !w.designated))
            {
                return Err(INVALID);
            }
            last = rev;
        }
        if let Some((tick, rev)) = self.hull_loss
            && (world.pulse.alive()
                || tick > world.state.tick
                || tick < self.opening.tick
                || self.closed.is_some()
                || rev <= last
                || self.processed.is_some_and(|p| rev <= p.revision))
        {
            return Err(INVALID);
        }
        if let Some(p) = self.processed {
            validate_desk(p, SystemId::RENAS)?;
            if self.released_reservations.is_some()
                || self.captures() != COUNT as u16
                || p.revision <= last
                || p.dock.origin() != DockOrigin::PhysicalEntry
                || p.dock.visit() <= self.opening.dock.visit()
            {
                return Err(INVALID);
            }
            last = p.revision;
        }
        if let Some((end, paid)) = self.closed {
            validate_desk(
                end,
                if paid {
                    SystemId::RENAS
                } else {
                    SystemId::AVENOR
                },
            )?;
            if end.revision <= last || paid && (self.processed.is_none() || self.failed()) {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_work(
        &self,
        world: &World,
        owner: u64,
        body: &crate::mining::AsteroidSnapshot,
    ) -> Result<(), SaveError> {
        let mut strokes = world
            .mining
            .strokes()
            .iter()
            .filter(|s| s.contact.asteroid == body.id);
        if strokes
            .clone()
            .any(|s| s.world_tick < self.opening.tick || s.account_revision < self.opening.revision)
        {
            return Err(INVALID);
        }
        if let Some(w) = self.work {
            let stroke = strokes.next_back().ok_or(INVALID)?;
            if stroke.emission != w.emission
                || body.extracted_units != RELEASE
                || stroke.owner.owner != owner
                || stroke.owner.hull != self.opening.dock.ship().ordinal()
                || stroke.owner.visit <= self.opening.dock.visit()
            {
                return Err(INVALID);
            }
            if w.designated
                && world
                    .modular
                    .extraction_fit_at(stroke.account_revision, owner)?
                    .is_none_or(|f| f[2] != stroke.item)
            {
                return Err(INVALID);
            }
        } else if body.extracted_units != 0 && self.closed.is_none() {
            return Err(INVALID);
        }
        Ok(())
    }

    fn validate_captures(&self, world: &World, owner: u64) -> Result<u64, SaveError> {
        let mut last = self.opening.revision;
        for (index, rev) in self
            .captured
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, v)| *v != 0)
        {
            let c = world
                .mining
                .collections()
                .iter()
                .find(|c| c.revision == rev && Self::input(c.id) == Some(index))
                .ok_or(INVALID)?;
            let work = self.work.filter(|w| w.designated).ok_or(INVALID)?;
            let stroke = world
                .mining
                .strokes()
                .iter()
                .find(|s| s.emission == work.emission)
                .ok_or(INVALID)?;
            if rev <= self.opening.revision
                || c.owner.owner != stroke.owner.owner
                || c.owner.hull != stroke.owner.hull
                || c.owner.system != stroke.owner.system
                || c.owner.visit < stroke.owner.visit
                || world
                    .jump_journal
                    .system_at_visit(c.owner.visit, c.world_tick)?
                    != c.owner.system
                || c.world_tick < stroke.world_tick
                || !c.full_aperture
                || world.modular.extraction_scoop_at(rev, owner)? != Some(c.item)
                || !world
                    .mining
                    .fragment_at(c.id, c.physical_tick)
                    .is_some_and(|ore| {
                        ore.measured_intake(c.pose, c.speed, self.capture_turns[index])
                    })
            {
                return Err(INVALID);
            }
            last = last.max(rev);
        }
        Ok(last)
    }
}

#[test]
fn measured_extraction_reserves_its_full_record_before_acceptance() -> Result<(), SaveError> {
    use crate::save::{MAX_SAVE_BYTES, Reader, SaveError, Writer};
    let bytes = include_bytes!(
        "../../../../integration/g12-measured-extraction/renas-before-grading.meridian"
    );
    let w = World::from_save_bytes(bytes)?;
    let mut state = w.extraction.ok_or(INVALID)?;
    // Exercise every optional field of the wire format, including mutually exclusive outcomes.
    state.processed = Some(state.opening);
    state.closed = Some((state.opening, false));
    state.lost_on_departure = Some(1);
    state.released_reservations = Some(1);
    state.hull_loss = Some((1, 1));
    let mut maximum = Writer::new();
    state.encode(&mut maximum);
    assert_eq!(maximum.bytes.len(), SAVE_RECORD_BYTES);
    state.hull_loss = None;
    let mut prefix = Writer::new();
    prefix
        .bytes
        .resize(MAX_SAVE_BYTES - 8 - 2 - SAVE_RECORD_BYTES, 0);
    let start = prefix.bytes.len();
    state.encode_record(&mut prefix)?;
    assert_eq!(prefix.bytes.len() + 8, MAX_SAVE_BYTES);
    State::decode_record(&mut Reader::new(&prefix.bytes[start..]))?;
    *prefix.bytes.last_mut().ok_or(INVALID)? = 1;
    assert!(State::decode_record(&mut Reader::new(&prefix.bytes[start..])).is_err());
    prefix.bytes.truncate(start + 1);
    assert_eq!(state.encode_record(&mut prefix), Err(SaveError::TooLarge));
    assert_eq!(prefix.bytes.len(), start + 1);
    Ok(())
}
