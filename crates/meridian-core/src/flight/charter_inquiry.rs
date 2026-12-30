//! Free charter intake. Only a confirmed main-orbital visit can establish
//! the two standing duties and the three challenges for this commander's case.
mod apparatus;
mod source;
pub use source::CharterSource;
mod audit;
pub use audit::CharterDeskReview;
pub(super) use audit::Reception;
mod bench;
pub(super) use bench::Bench;
pub use bench::CharterRepeater;
mod deployment;
mod exposure;
pub use exposure::CharterReferenceExposure;
mod measurements;
mod placement;
pub(super) use measurements::Measurements;
mod sight;
mod trial;
use super::World;
use crate::navigation::{DockContext, DockOrigin, SavedNavigationSummary, SystemId};
use crate::save::{Reader, SaveError, Writer, checksum};
pub use apparatus::CharterApparatus;
pub(super) use deployment::Deployment;
pub use placement::CharterSurveySite;
pub use sight::{CharterReceiverReading, CharterReferencePulse};
use std::sync::Arc;
pub(super) use trial::Proof;

const OBSERVATIONS: &[u8] =
    include_bytes!("../../../../integration/c01-charter-inquiry/charter-archive-observations.json");
const CALIBRATION: &[u8] =
    include_bytes!("../../../../integration/c01-charter-inquiry/recovery-policy.json");

#[derive(Debug, Default)]
pub(super) struct State {
    // Reviews are live capabilities. Reloading the same bytes creates a new scope.
    scope: Arc<()>,
    pub(super) mandate: Option<CharterMandate>,
    pub(super) deployment: Option<Deployment>,
    exposure: Option<CharterReferenceExposure>,
    capture: Option<measurements::Trace>,
    trial: Option<trial::Trial>,
    trial_message: Option<&'static str>,
    pub(super) audit: Option<Reception>,
    pub(super) closed: Option<Reception>,
    pub(super) proof: Option<Proof>,
    pub(super) bench: Bench,
    pub(super) measurements: Measurements,
}

#[derive(Debug, Clone)]
pub struct CharterInquiryReview {
    source: CharterSource,
    scope: Arc<()>,
    dock: DockContext,
    epoch: u64,
}

/// A first request has ordinal zero. The commander's identity, activation dock,
/// time and immutable policy distinguish its duties and archive challenges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharterMandate {
    source: CharterSource,
    dock: DockContext,
    issued_tick: u64,
}

// The policy assigns these two subjects together when the first living host receives
// a request. A subject identity contains its source birth; a bare ordinal is not
// a portable operator ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharterDuty {
    Intake,
    IndependentReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharterAssignment {
    birth: CharterMandate,
    duty: CharterDuty,
}

impl CharterAssignment {
    pub fn subject_key(self) -> &'static str {
        match self.duty {
            CharterDuty::Intake => "l337.glass-meridian/charter-subject/0",
            CharterDuty::IndependentReview => "l337.glass-meridian/charter-subject/1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharterChallenge {
    case: CharterMandate,
    pub record_id: &'static str,
    pub replica_id: &'static str,
    pub payload_sha256: &'static str,
    pub ordinal: u8,
}
impl CharterMandate {
    pub fn source(self) -> CharterSource {
        self.source
    }

    pub fn assignments(self) -> [CharterAssignment; 2] {
        [CharterDuty::Intake, CharterDuty::IndependentReview]
            .map(|duty| CharterAssignment { birth: self, duty })
    }

    /// Mandate references are public model inputs. Reading one is not a measurement.
    pub fn challenges(self) -> [CharterChallenge; 3] {
        const CHANNELS: [(&str, &str, &str); 3] = [
            (
                "l337.glass-meridian/archive/traffic-notice",
                "charter-replica-traffic",
                "65e420e62faecda10489da8dfb293742b60a317847b381eef21456d9af4062bc",
            ),
            (
                "l337.glass-meridian/archive/clock-notice",
                "charter-replica-certification",
                "c104ba048e4534998b3a41dcba2e1a31e9dd4ba39a57f54200eac9524b7bc8e0",
            ),
            (
                "l337.glass-meridian/archive/trace-reference",
                "charter-replica-reference",
                "138dbdc2e2c7aa35996fba42d11942a0f69ac13970f94863352bf3cddabf2b9f",
            ),
        ];
        let channels = match self.source {
            CharterSource::GlassMeridian => CHANNELS,
            CharterSource::ConvoyWatch => source::CONVOY_CHANNELS,
        };
        std::array::from_fn(|index| {
            let (record_id, replica_id, payload_sha256) = channels[index];
            CharterChallenge {
                case: self,
                record_id,
                replica_id,
                payload_sha256,
                ordinal: index as u8,
            }
        })
    }
    pub fn host(self) -> SystemId {
        self.dock.system()
    }
    pub fn issued_tick(self) -> u64 {
        self.issued_tick
    }
    pub(super) fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.issued_tick);
        w.u64(self.source.archive_identity());
        w.u64(self.source.calibration_identity());
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let dock = DockContext::decode_save(r)?;
        let issued_tick = r.u64()?;
        let archive = r.u64()?;
        let source = [CharterSource::GlassMeridian, CharterSource::ConvoyWatch]
            .into_iter()
            .find(|s| s.archive_identity() == archive)
            .ok_or(SaveError::ContentMismatch)?;
        if r.u64()? != source.calibration_identity() {
            return Err(SaveError::ContentMismatch);
        }
        Ok(Self {
            source,
            dock,
            issued_tick,
        })
    }
    pub(super) fn validate(
        self,
        world: &World,
        nav: SavedNavigationSummary,
    ) -> Result<(), SaveError> {
        let d = self.dock;
        let invalid = SaveError::InvalidState("C01 charter intake arrival");
        if d.owner().seed() != nav.owner
            || d.ship().owner() != d.owner()
            || d.ship().ordinal() != nav.hull
            || d.sequence() == 0
            || d.sequence() > nav.dock_sequence
            || d.visit() < d.sequence()
            || d.visit() > nav.visit
            || d.tick() > self.issued_tick
            || self.issued_tick > world.state.tick
            || world
                .current_dock_context()
                .is_some_and(|actual| actual.sequence() == d.sequence() && actual != d)
        {
            return Err(invalid);
        }
        match d.origin() {
            DockOrigin::InitialStart
                if d.sequence() == 1
                    && d.tick() == 0
                    && d.visit() == 1
                    && d.system() == SystemId::AVENOR => {}
            DockOrigin::PhysicalEntry if d.sequence() > 1 && d.visit() > 1 && d.tick() > 0 => {}
            _ => return Err(invalid),
        }
        world
            .jump_journal
            .validate_passenger_berth(d, self.issued_tick)
    }
}

impl World {
    pub fn has_charter_case(&self, source: CharterSource) -> bool {
        [&self.charter_inquiry, &self.other_charter]
            .iter()
            .any(|c| c.mandate.is_some_and(|m| m.source == source))
    }
    pub fn charter_mandate(&self) -> Option<CharterMandate> {
        self.charter_inquiry.mandate
    }
    pub fn review_charter_inquiry(&self) -> Result<CharterInquiryReview, &'static str> {
        self.review_charter_source(CharterSource::GlassMeridian)
    }

    pub fn review_charter_source(
        &self,
        source: CharterSource,
    ) -> Result<CharterInquiryReview, &'static str> {
        let dock = self
            .current_dock_context()
            .filter(|dock| dock.origin() != DockOrigin::RemoteUtilityEntry)
            .ok_or("Visit a main orbital station to request an inquiry.")?;
        if self.is_paused()
            || self.medusa_preview_fit.is_some()
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            return Err("A living commander at an operational main station is required.");
        }
        if self.charter_mandate().is_some_and(|m| m.source == source) {
            return Err("Your survey mandate is already recorded.");
        }
        let session = self
            .freight_session
            .as_ref()
            .ok_or("Open a commander profile first.")?;
        Ok(CharterInquiryReview {
            source,
            dock,
            scope: self.charter_inquiry.scope.clone(),
            epoch: session.epoch(),
        })
    }

    /// Encode and validate the candidate first, then publish it through the host's
    /// normal save writer. A failed write leaves the live case absent.
    pub fn confirm_charter_inquiry<T>(
        &mut self,
        review: CharterInquiryReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let actual = self.review_charter_source(review.source)?;
        if actual.dock != review.dock
            || actual.epoch != review.epoch
            || !Arc::ptr_eq(&actual.scope, &review.scope)
        {
            return Err("The intake review has expired. Review the current berth again.".into());
        }
        let switch = self.charter_mandate().is_some();
        if switch {
            std::mem::swap(&mut self.charter_inquiry, &mut self.other_charter);
        }
        let previous = self.charter_mandate();
        self.charter_inquiry.mandate = previous.or(Some(CharterMandate {
            source: actual.source,
            dock: actual.dock,
            issued_tick: self.state.tick,
        }));
        let saved = self
            .save_bytes()
            .map_err(|e| e.to_string())
            .and_then(|bytes| publish(&bytes));
        if saved.is_err() {
            self.charter_inquiry.mandate = previous;
            if switch {
                std::mem::swap(&mut self.charter_inquiry, &mut self.other_charter);
            }
        } else {
            self.charter_inquiry.scope = Arc::new(());
            self.other_charter.exposure = None;
            self.other_charter.capture = None;
            self.other_charter.trial = None;
        }
        let published = saved?;
        Ok(published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|e| panic!("{e:?}"))
    }
    #[test]
    fn charter_case_switch_rolls_back_a_failed_save_and_keeps_stale_reviews_expired() {
        use CharterSource::{ConvoyWatch, GlassMeridian};
        let mut world = ok(World::new_commander(584));
        let first = ok(world.review_charter_source(GlassMeridian));
        ok(world.confirm_charter_inquiry(first, |_| Ok(())));
        let old = ok(world.save_bytes());
        let shared = ok(world.encoded_current_size());
        let alternate = ok(world.review_charter_source(ConvoyWatch));
        assert!(
            world
                .confirm_charter_inquiry(alternate.clone(), |_| Err::<(), _>("full".into()))
                .is_err()
        );
        assert_eq!(ok(world.save_bytes()), old);
        assert!(!world.has_charter_case(ConvoyWatch));
        ok(world.confirm_charter_inquiry(alternate.clone(), |_| Ok(())));
        assert_eq!(ok(world.encoded_current_size()), shared);
        let resume = ok(world.review_charter_source(GlassMeridian));
        ok(world.confirm_charter_inquiry(resume, |_| Ok(())));
        assert!(
            world
                .confirm_charter_inquiry::<()>(alternate, |_| panic!("stale case selection"))
                .is_err()
        );
        let saved = ok(world.save_bytes());
        let cold = ok(World::from_save_bytes(&saved));
        assert!(cold.has_charter_case(GlassMeridian) && cold.has_charter_case(ConvoyWatch));
        assert_eq!(
            cold.charter_mandate().map(CharterMandate::source),
            Some(GlassMeridian)
        );
        assert!(
            cold.unwritten_route_clue_progress()
                .is_some_and(|progress| progress.earned.is_empty())
        );
    }

    #[test]
    fn c01_charter_first_request_binds_two_duties_and_three_original_archive_roles() {
        let mut world = ok(World::new_commander(821));
        let progress = world.unwritten_route_clue_progress();
        let review = ok(world.review_charter_inquiry());
        let before = ok(world.save_bytes());
        let stale = review.clone();
        assert!(
            world
                .confirm_charter_inquiry(review.clone(), |_| Err::<(), _>("disk full".into()))
                .is_err()
        );
        assert_eq!(before, ok(world.save_bytes()));
        let bytes = ok(world.confirm_charter_inquiry(review, |bytes| Ok(bytes.to_vec())));
        assert!(
            world
                .confirm_charter_inquiry::<()>(stale, |_| panic!("duplicate writer"))
                .is_err()
        );
        let loaded = ok(World::from_save_bytes(&bytes));
        let mandate = loaded
            .charter_mandate()
            .unwrap_or_else(|| panic!("missing mandate"));
        assert_eq!(world.charter_mandate(), Some(mandate));
        assert_eq!(progress, loaded.unwritten_route_clue_progress());
        assert_eq!(mandate.host(), SystemId::AVENOR);

        let archive: Value = ok(serde_json::from_slice(OBSERVATIONS));
        let source = &archive["sourceGroups"]["l337.glass-meridian"];
        for (index, duty) in mandate.assignments().iter().enumerate() {
            assert_eq!(
                duty.subject_key(),
                source["institutionalServiceSource"]["initialDutyMapping"][index]["subjectDefinitionKey"]
            );
            assert_eq!(duty.birth, mandate);
        }
        for challenge in mandate.challenges() {
            let role = &source["challengeArchiveRoles"][usize::from(challenge.ordinal)];
            assert_eq!(challenge.record_id, role["recordID"]);
            assert_eq!(challenge.replica_id, role["replicaID"]);
            assert_eq!(challenge.payload_sha256, role["recordPayloadSHA256"]);
            assert_eq!(challenge.case, mandate);
        }
    }
    #[test]
    fn c01_charter_refuses_old_review_after_continue_or_departure_and_rejects_changed_archive_pin()
    {
        let mut world = ok(World::new_commander(822));
        let review = ok(world.review_charter_inquiry());
        let mut reopened = ok(World::from_save_bytes(&ok(world.save_bytes())));
        assert!(
            reopened
                .confirm_charter_inquiry::<()>(review.clone(), |_| panic!("stale writer"))
                .is_err()
        );
        ok(world.request_launch(world.snapshot().tick));
        assert!(
            world
                .confirm_charter_inquiry::<()>(review, |_| panic!("departed writer"))
                .is_err()
        );
        let review = ok(reopened.review_charter_inquiry());
        let mut bytes = ok(reopened.confirm_charter_inquiry(review, |b| Ok(b.to_vec())));
        let index = bytes
            .windows(8)
            .position(|span| span == checksum(OBSERVATIONS).to_le_bytes())
            .unwrap_or_else(|| panic!("missing archive pin"));
        bytes[index] ^= 1;
        let end = bytes.len() - 8;
        let digest = checksum(&bytes[..end]);
        bytes[end..].copy_from_slice(&digest.to_le_bytes());
        assert!(matches!(
            World::from_save_bytes(&bytes),
            Err(SaveError::ContentMismatch)
        ));
    }
}
