//! Original T03 station consent and separately received, non-firing flight practice.
use super::{FlightMode, World, practice};
use crate::navigation::{DockContext, DockOrigin, SystemId};
use crate::save::SaveError;

mod geometry;
mod progress;
mod runtime;
mod save;
use progress::{Interval, Progress};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefensiveAction {
    Accept,
    Receive,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefensiveOutcome {
    Complete,
    Abandoned,
    Failed,
    /// A V1 save could not prove reception in the ship which flew the course.
    UnverifiedReception,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefensiveFailure {
    Discharge,
    OrdinaryHit,
    Collision,
    NearPass,
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefensiveError {
    StaleReview,
    Paused,
    AvenorRequired,
    CarrierUnavailable,
    CourseDoesNotFit,
    RangeOccupied,
    LiveProjectile,
    FullBoard,
    ServiceCapacity,
    NoAttempt,
    NotReady,
    Save(SaveError),
}

impl core::fmt::Display for DefensiveError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::StaleReview => "The commander or berth changed. Open a fresh review.",
            Self::Paused => "Resume before reviewing defensive flight.",
            Self::AvenorRequired => "Dock at Avenor main orbital for defensive flight.",
            Self::CarrierUnavailable => "A live owned ship is required.",
            Self::CourseDoesNotFit => "This hull does not clear the full defensive course.",
            Self::RangeOccupied => "Finish or close the current practice range first.",
            Self::LiveProjectile => "Resolve your live projectiles before consenting.",
            Self::FullBoard => "The defensive flight board has all 16 attempts on record.",
            Self::ServiceCapacity => {
                "The original mission board has reached its record or active limit."
            }
            Self::NoAttempt => "There is no open defensive flight attempt.",
            Self::NotReady => {
                "Complete all four phases and return in the original ship through Avenor's doorway."
            }
            Self::Save(e) => return write!(f, "Could not prepare the defensive flight save: {e}"),
        })
    }
}
impl std::error::Error for DefensiveError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefensiveReview {
    pub(crate) action: DefensiveAction,
    dock: DockContext,
    tick: u64,
    epoch: u64,
    material: u64,
}
impl DefensiveReview {
    pub fn action(self) -> DefensiveAction {
        self.action
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Attempt {
    dock: DockContext,
    accepted: u64,
    account_revision: u64,
    launch: Option<u64>,
    course: Option<(u64, practice::RecordedPose)>,
    radius: f64,
    progress: Progress,
    failure: Option<(DefensiveFailure, u64)>,
    near_pass: Option<Interval>,
    impact: Option<super::OrdinaryImpact>,
    reception_revision: Option<u64>,
    terminal: Option<(DefensiveOutcome, u64, Option<DockContext>)>,
}
impl Attempt {
    fn verified(&self) -> bool {
        self.progress.windows.len() == 4 && self.failure.is_none()
    }
    fn ready(&self, dock: DockContext, revision: u64, issue: Option<u64>) -> bool {
        revision >= self.account_revision
            && issue
                .is_none_or(|exchange| (self.account_revision < exchange) == (revision < exchange))
            && self.qualifying_return(dock)
    }
    fn qualifying_return(&self, dock: DockContext) -> bool {
        self.verified()
            && dock.system() == self.dock.system()
            && dock.owner() == self.dock.owner()
            && dock.ship() == self.dock.ship()
            && dock.origin() == DockOrigin::PhysicalEntry
            && dock.sequence() > self.dock.sequence()
            && dock.visit() > self.dock.visit()
            && self
                .progress
                .windows
                .last()
                .is_some_and(|end| end.last.reading.tick < dock.tick())
    }
    fn fail(&mut self, cause: DefensiveFailure, tick: u64) {
        if !self.verified() && self.failure.is_none() && self.terminal.is_none() {
            self.failure = Some((cause, tick));
            self.terminal = Some((DefensiveOutcome::Failed, tick, None));
            self.progress.reset_window();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct State {
    attempts: Vec<Attempt>,
}
impl State {
    fn active(&self) -> Option<&Attempt> {
        self.attempts.last().filter(|a| a.terminal.is_none())
    }
    fn active_mut(&mut self) -> Option<&mut Attempt> {
        self.attempts.last_mut().filter(|a| a.terminal.is_none())
    }
    pub(super) fn occupancy(&self) -> (usize, usize) {
        (self.attempts.len(), usize::from(self.active().is_some()))
    }
    pub(super) fn beacons_live(&self) -> bool {
        self.active()
            .is_some_and(|a| a.course.is_some() && !a.verified())
    }
    pub(super) fn is_empty(&self) -> bool {
        self.attempts.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefensiveSnapshot {
    pub attempts: usize,
    pub active: bool,
    pub course_open: bool,
    pub obstructed: bool,
    pub assisted: bool,
    pub completed_phases: usize,
    pub held_ticks: u64,
    pub crossed: bool,
    pub failure: Option<DefensiveFailure>,
    pub ready: bool,
    pub last_outcome: Option<DefensiveOutcome>,
    pub first_success: Option<usize>,
}

pub struct PreparedDefensive<'a> {
    world: &'a mut World,
    next: State,
    bytes: Vec<u8>,
}
impl PreparedDefensive<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn commit(self) {
        self.world.defensive = self.next;
    }
}

pub(super) const ATTEMPT_LIMIT: usize = 16;

impl World {
    fn defensive_reception_ready(&self, attempt: &Attempt, dock: DockContext) -> bool {
        self.commander_account.as_ref().is_some_and(|account| {
            attempt.ready(
                dock,
                account.revision(),
                self.xyzzy_medusa_issue().map(|issue| issue.2),
            )
        })
    }

    pub fn defensive_snapshot(&self) -> DefensiveSnapshot {
        let last = self.defensive.attempts.last();
        let active = self.defensive.active();
        DefensiveSnapshot {
            attempts: self.defensive.attempts.len(),
            active: active.is_some(),
            course_open: self.defensive.beacons_live(),
            obstructed: active
                .and_then(|a| a.progress.previous)
                .is_some_and(|s| !s.clear),
            assisted: active
                .and_then(|a| a.progress.previous)
                .is_some_and(|s| !s.manual),
            completed_phases: last.map_or(0, |a| a.progress.windows.len()),
            held_ticks: active
                .and_then(|a| a.progress.pending)
                .and_then(Interval::ticks)
                .unwrap_or(0),
            crossed: last.is_some_and(|a| a.progress.crossing.is_some()),
            failure: last.and_then(|a| a.failure.map(|f| f.0)),
            ready: active
                .zip(self.current_dock_context())
                .is_some_and(|(a, d)| self.defensive_reception_ready(a, d)),
            last_outcome: last.and_then(|a| a.terminal.map(|t| t.0)),
            first_success: self.defensive.attempts.iter().position(|a| {
                a.terminal
                    .is_some_and(|t| t.0 == DefensiveOutcome::Complete)
            }),
        }
    }

    pub fn review_defensive(
        &self,
        action: DefensiveAction,
        tick: u64,
    ) -> Result<DefensiveReview, DefensiveError> {
        if tick != self.state.tick {
            return Err(DefensiveError::StaleReview);
        }
        if self.is_paused() {
            return Err(DefensiveError::Paused);
        }
        let dock = self
            .current_dock_context()
            .filter(|d| d.system() == SystemId::AVENOR && self.state.mode == FlightMode::Docked)
            .ok_or(DefensiveError::AvenorRequired)?;
        if self.combat_snapshot().is_none_or(|s| s.player.destroyed) {
            return Err(DefensiveError::CarrierUnavailable);
        }
        if action == DefensiveAction::Accept {
            if self.defensive.active().is_some()
                || self
                    .practice
                    .is_some_and(practice::Practice::has_live_beacons)
            {
                return Err(DefensiveError::RangeOccupied);
            }
            if self.missile_projectiles().any(|p| {
                p.ended.is_none()
                    && p.origin.owner.owner == dock.owner().seed()
                    && p.origin.owner.hull == dock.ship().ordinal()
            }) {
                return Err(DefensiveError::LiveProjectile);
            }
            if self.defensive.attempts.len() >= ATTEMPT_LIMIT {
                return Err(DefensiveError::FullBoard);
            }
            if !self.original_service_has_capacity() {
                return Err(DefensiveError::ServiceCapacity);
            }
            if !self
                .station_data
                .as_ref()
                .is_some_and(|s| geometry::fits(s.player_radius()))
            {
                return Err(DefensiveError::CourseDoesNotFit);
            }
        } else {
            let attempt = self.defensive.active().ok_or(DefensiveError::NoAttempt)?;
            if attempt.dock.owner() != dock.owner()
                || attempt.dock.ship() != dock.ship()
                || (action == DefensiveAction::Receive
                    && !self.defensive_reception_ready(attempt, dock))
            {
                return Err(DefensiveError::NotReady);
            }
        }
        Ok(DefensiveReview {
            action,
            dock,
            tick,
            epoch: self
                .freight_session
                .as_ref()
                .ok_or(DefensiveError::CarrierUnavailable)?
                .epoch(),
            material: self
                .flight_reception_material_fingerprint()
                .map_err(DefensiveError::Save)?,
        })
    }

    pub fn prepare_defensive(
        &mut self,
        review: DefensiveReview,
        tick: u64,
    ) -> Result<PreparedDefensive<'_>, DefensiveError> {
        let current = self.review_defensive(review.action, tick)?;
        if current.dock != review.dock
            || current.epoch != review.epoch
            || current.material != review.material
            || review.tick > tick
        {
            return Err(DefensiveError::StaleReview);
        }
        let mut next = self.defensive.clone();
        if review.action == DefensiveAction::Accept {
            let radius = self
                .station_data
                .as_ref()
                .ok_or(DefensiveError::CarrierUnavailable)?
                .player_radius();
            next.attempts.push(Attempt {
                dock: current.dock,
                accepted: tick,
                account_revision: self
                    .commander_account
                    .as_ref()
                    .ok_or(DefensiveError::CarrierUnavailable)?
                    .revision(),
                radius,
                launch: None,
                course: None,
                progress: Progress::default(),
                failure: None,
                near_pass: None,
                impact: None,
                reception_revision: None,
                terminal: None,
            });
        } else {
            let attempt = next.active_mut().ok_or(DefensiveError::NoAttempt)?;
            let outcome = match (review.action, attempt.failure) {
                (DefensiveAction::Receive, _) => DefensiveOutcome::Complete,
                (_, Some(_)) => DefensiveOutcome::Failed,
                _ => DefensiveOutcome::Abandoned,
            };
            if outcome == DefensiveOutcome::Complete {
                attempt.reception_revision = self.commander_account.as_ref().map(|a| a.revision());
            }
            attempt.terminal = Some((outcome, tick, Some(current.dock)));
            attempt.progress.reset_window();
        }
        // Encode the entire checked commerce/flight state, then restore it before handing
        // the host a proposal. A refused write or dropped proposal retains the old attempt.
        std::mem::swap(&mut self.defensive, &mut next);
        let bytes = self.save_bytes();
        std::mem::swap(&mut self.defensive, &mut next);
        Ok(PreparedDefensive {
            world: self,
            next,
            bytes: bytes.map_err(DefensiveError::Save)?,
        })
    }
}

#[cfg(test)]
mod tests;
