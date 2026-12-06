//! The independent charter reviewer receives the original case after a
//! physical arrival. Audit and closure are separate, durable desk actions.
use super::{CALIBRATION, CharterMandate, OBSERVATIONS, World};
use crate::{
    navigation::{DockContext, DockOrigin},
    save::{Reader, SaveError, Writer, checksum},
};
use std::sync::Arc;
const INVALID: SaveError = SaveError::InvalidState("C01 independent charter audit");
pub const CLUE_RECEIPT: &str = "l337.unwritten-route/clue/meridian-offset";
pub const CLUE_TEXT: &str = "The recovered timing standard contains an interval that none of the lane clocks measured. Inside that interval, a curved trace repeats eight times.";

#[derive(Clone, Debug)]
pub struct CharterDeskReview {
    scope: Arc<()>,
    epoch: u64,
    dock: DockContext,
    closing: bool,
}
impl CharterDeskReview {
    pub fn closing(&self) -> bool {
        self.closing
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::flight) struct Reception {
    dock: DockContext,
    tick: u64,
    evidence: u64,
}
impl Reception {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
        w.u64(self.evidence);
        // The original paid C01 has no created case in this rules version.
        // The charter receives its absence, without inferring an original loss.
        w.u8(0);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let s = Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            evidence: r.u64()?,
        };
        if r.u8()? != 0 {
            return Err(INVALID);
        }
        Ok(s)
    }
    pub(in crate::flight) fn validate(self, world: &World, closing: bool) -> Result<(), SaveError> {
        let mandate = world.charter_mandate().ok_or(INVALID)?;
        let proof = world.charter_inquiry.proof.as_ref().ok_or(INVALID)?;
        let end = proof.closing();
        let berth = self.dock;
        if berth.origin() != DockOrigin::PhysicalEntry
            || berth.system() != mandate.host()
            || berth.owner() != mandate.dock.owner()
            || berth.ship() != mandate.dock.ship()
            || berth.sequence() <= mandate.dock.sequence()
            || berth.tick() <= end.tick
            // Docking closes the existing flight visit. Departure or a jump opens another.
            || berth.visit() < end.visit
            || self.tick < berth.tick()
            || self.tick > world.state.tick
            || world
                .damage
                .berth_clock(berth.sequence())
                .is_none_or(|c| c <= end.clock)
            || world
                .current_dock_context()
                .is_some_and(|d| d.sequence() == berth.sequence() && d != berth)
            || self.evidence != archive_evidence(world, mandate, closing)?
        {
            return Err(INVALID);
        }
        world
            .jump_journal
            .validate_passenger_berth(berth, self.tick)?;
        if closing {
            let audit = world.charter_inquiry.audit.ok_or(INVALID)?;
            if self.tick < audit.tick || berth.sequence() < audit.dock.sequence() {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}

fn archive_evidence(
    world: &World,
    mandate: CharterMandate,
    closing: bool,
) -> Result<u64, SaveError> {
    let source: serde_json::Value = serde_json::from_slice(OBSERVATIONS).map_err(|_| INVALID)?;
    let policy: serde_json::Value = serde_json::from_slice(CALIBRATION).map_err(|_| INVALID)?;
    let group = &source["sourceGroups"]["l337.glass-meridian"];
    let review_duty = mandate.assignments()[1];
    let intake_duty = mandate.assignments()[0];
    let roles = &group["institutionalServiceSource"]["initialDutyMapping"];
    if roles[1]["roleKey"] != "independent-review"
        || roles[1]["subjectDefinitionKey"] != review_duty.subject_key()
        || roles[0]["roleKey"] != "intake"
        || roles[0]["subjectDefinitionKey"] != intake_duty.subject_key()
        || intake_duty.subject_key() == review_duty.subject_key()
    {
        return Err(INVALID);
    }
    let mut inputs = Writer::new();
    mandate.encode(&mut inputs);
    inputs.bytes.extend(review_duty.subject_key().as_bytes());
    let proof = world.charter_inquiry.proof.as_ref().ok_or(INVALID)?;
    let mut domains = std::collections::BTreeSet::new();
    let mut issuers = std::collections::BTreeSet::new();
    for challenge in mandate.challenges() {
        let idx = usize::from(challenge.ordinal);
        let record = &group["challengeArchiveRoles"][idx];
        let declaration = &group["declarations"][idx];
        let origin = &declaration["origin"];
        let angle=policy["profiles"]["l337.glass-meridian"]["continuityCalibration"]["parameters"]["phaseOffsetsDegrees"][idx].as_u64().ok_or(INVALID)?;
        if record["recordID"] != challenge.record_id
            || record["replicaID"] != challenge.replica_id
            || record["recordPayloadSHA256"] != challenge.payload_sha256
            || record["origin"] != *origin
            || declaration["recordID"] != record["recordID"]
            || declaration["replicaID"] != record["replicaID"]
            || record["modelInput"]["offsetDegrees"] != angle
            || !domains.insert(origin["domain"].as_str().ok_or(INVALID)?)
            || !issuers.insert(origin["identity"].as_str().ok_or(INVALID)?)
            || !proof.matches_archive(idx, angle)
        {
            return Err(INVALID);
        }
        inputs.bytes.extend(challenge.payload_sha256.as_bytes());
        inputs.u64(angle);
    }
    world.charter_inquiry.measurements.encode(&mut inputs);
    world.charter_inquiry.bench.encode(&mut inputs);
    proof.encode(&mut inputs);
    if closing {
        world
            .charter_inquiry
            .audit
            .ok_or(INVALID)?
            .encode(&mut inputs);
        inputs.bytes.extend(CLUE_RECEIPT.as_bytes());
    }
    Ok(checksum(&inputs.bytes))
}

impl World {
    pub fn charter_clue_receipt(&self) -> Option<&'static str> {
        self.charter_inquiry.closed.map(|_| CLUE_RECEIPT)
    }
    pub fn charter_journal_trace(&self) -> Option<&'static str> {
        self.charter_clue_receipt().map(|_| CLUE_TEXT)
    }
    pub fn review_charter_reception(&self) -> Result<CharterDeskReview, &'static str> {
        let m = self
            .charter_mandate()
            .ok_or("Request the survey mandate first.")?;
        let proof = self
            .charter_inquiry
            .proof
            .as_ref()
            .ok_or("Bring the certified repeater trial to the charter desk.")?;
        if self.charter_inquiry.closed.is_some() {
            return Err("The charter inquiry is already closed.");
        }
        let dock = self
            .current_dock_context()
            .ok_or("Return to the issuing main station.")?;
        if dock.system() != m.host()
            || dock.origin() != DockOrigin::PhysicalEntry
            || dock.tick() <= proof.closing().tick
            || self.is_paused()
            || self.medusa_preview_fit.is_some()
            || self.combat_snapshot().is_some_and(|s| s.player.destroyed)
        {
            return Err("A current physical arrival at the issuing station is required.");
        }
        let epoch = self
            .freight_session
            .as_ref()
            .ok_or("Select an ordinary commander profile.")?
            .epoch();
        Ok(CharterDeskReview {
            scope: self.charter_inquiry.scope.clone(),
            epoch,
            dock,
            closing: self.charter_inquiry.audit.is_some(),
        })
    }
    pub fn confirm_charter_reception<T>(
        &mut self,
        review: CharterDeskReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let now = self.review_charter_reception()?;
        if !Arc::ptr_eq(&now.scope, &review.scope)
            || now.epoch != review.epoch
            || now.dock != review.dock
            || now.closing != review.closing
        {
            return Err("The charter review expired. Open the current desk again.".into());
        }
        let m = self.charter_mandate().ok_or("Survey mandate missing.")?;
        let s = Reception {
            dock: now.dock,
            tick: self.state.tick,
            evidence: archive_evidence(self, m, now.closing).map_err(|e| e.to_string())?,
        };
        s.validate(self, now.closing).map_err(|e| e.to_string())?;
        if now.closing {
            self.charter_inquiry.closed = Some(s);
        } else {
            self.charter_inquiry.audit = Some(s);
        }
        let result = self
            .save_bytes()
            .map_err(|e| e.to_string())
            .and_then(|b| publish(&b));
        if result.is_err() {
            if now.closing {
                self.charter_inquiry.closed = None;
            } else {
                self.charter_inquiry.audit = None;
            }
        }
        result
    }
}
