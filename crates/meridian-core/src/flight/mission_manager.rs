//! A read-only index of playable missions. Only the owning ledger can report a
//! completion. A repeat assignment can be active after the first success.
use super::{PassageStatus, World};
use crate::{ClockLineage, navigation::SystemId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionState {
    Guide,
    Active,
    Complete,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub state: MissionState,
    pub objective: String,
    pub completed_before: bool,
}

impl MissionEntry {
    pub(super) fn new(
        id: &'static str,
        title: &'static str,
        active: bool,
        completed: bool,
        objective: impl Into<String>,
    ) -> Self {
        Self {
            id,
            title,
            state: if active {
                MissionState::Active
            } else if completed {
                MissionState::Complete
            } else {
                MissionState::Guide
            },
            objective: objective.into(),
            completed_before: completed,
        }
    }

    fn closed(mut self, closed: bool) -> Self {
        if closed && !self.completed_before {
            self.state = MissionState::Closed;
        }
        self
    }
}

impl World {
    /// Snapshot for browsing. No offer is generated and no review is consumed.
    pub fn mission_manager(&self) -> Vec<MissionEntry> {
        let Some(clues) = self.unwritten_route_clue_progress() else {
            return Vec::new();
        };
        let earned = |source: &str| clues.earned.iter().any(|c| c.source_id == source);
        let mut rows = vec![self.glass_entry()];
        self.append_expeditions(&mut rows);
        rows.push(self.wayfarer_entry());
        self.append_training(&mut rows);
        self.append_freight(&mut rows, &earned);
        self.append_passages(&mut rows, &earned);
        self.append_field_work(&mut rows);
        self.append_services(&mut rows);
        rows.sort_by_key(|r| (!matches!(r.state, MissionState::Active), r.id));
        rows
    }

    fn glass_entry(&self) -> MissionEntry {
        let accepted = self.glass_meridian_accepted();
        let done = self.glass_archive().is_some();
        let next = if let Some(step) = self.glass_next_step() {
            step.into()
        } else if accepted {
            let count = [ClockLineage::Clinic, ClockLineage::Freight]
                .into_iter()
                .filter(|&c| self.glass_clock_read(c))
                .count();
            format!(
                "Renas | {count}/2 clocks read. Target each beacon in front view for 12 seconds."
            )
        } else {
            format!(
                "Avenor | Meet Captain Venn after logging 3 systems and 2 ship types. Progress: {}/3 systems and {}/2 types.",
                self.logged_main_station_systems()
                    .map_or(0, |ids| ids.len().min(3)),
                self.identified_ship_count().min(2)
            )
        };
        MissionEntry::new("C01", "The Glass Meridian", accepted && !done, done, next)
            .closed(accepted && self.glass_case_closed())
    }

    fn wayfarer_entry(&self) -> MissionEntry {
        let done = self.wayfarer_accreditation().is_some();
        let cooling = self.wayfarer_clinic_ticks_remaining();
        let lost = self.wayfarer_launch_lost()
            || self.c08.recorder.is_some_and(|r| r.lost.is_some())
            || (self.wayfarer_ark_destroyed() && self.c08.losses.reserve())
            || cooling == Some(0);
        let mut objective = self.wayfarer_objective().to_owned();
        if let Some(ticks) = cooling.filter(|&t| t > 0) {
            objective.push_str(&format!(" Cooling: {} s left.", ticks.div_ceil(60)));
        }
        MissionEntry::new(
            "C08",
            "Wayfarer Exchange",
            self.c08.commission.is_some() && !done,
            done,
            objective,
        )
        .closed(lost)
    }

    fn wayfarer_objective(&self) -> &'static str {
        let c = &self.c08;
        if self.wayfarer_launch_lost() {
            return "Cevilis crew lost. No replacement crew is available.";
        }
        if c.recorder.is_some_and(|r| r.lost.is_some()) {
            return "The original Cevilis recorder was lost.";
        }
        if c.utility.is_some() {
            return self.exchange_hint(
                self.snapshot()
                    .navigation
                    .map_or(SystemId::AVENOR, |n| n.system),
            );
        }
        if c.crew_received.is_some() {
            return "Enron | Review the three external controls with the utility crew.";
        }
        if c.rescue.is_some() {
            return "Escort the rescue launch to Enmadan. Receive the crew and recorder.";
        }
        if c.recorder.is_some() {
            return "Cevilis | Review the rescue launch escort.";
        }
        if c.crew_log.is_some() {
            return "Cevilis | Recover the marked crew recorder with the fitted scoop.";
        }
        if self.wayfarer_ark_destroyed() && c.losses.reserve() {
            return "Both seed arks were lost. No reserve remains.";
        }
        if self.wayfarer_ark_destroyed() {
            return "Enlirin | Check with the custodian about a reserve ark.";
        }
        if c.seed_key.and_then(|k| k.received()).is_some() {
            return "Cevilis | Review the crew log at the main orbital.";
        }
        if c.ark.is_some() {
            return "Escort the ark to Lareria and return the original vault key.";
        }
        if c.seed_key.is_some() {
            return "Enlirin | Review the ark escort with the custodian.";
        }
        if c.cassette.and_then(|k| k.received()).is_some() {
            return "Enlirin | Borrow the vault key from the seed custodian.";
        }
        if c.cassette.is_some() {
            return "Renas | Restore the relay and confirm the return to its owner here.";
        }
        if let Some(step) = self.wayfarer_clinic_state() {
            return step;
        }
        if c.commission.is_some() {
            return "Renas | Collect the clinic sample for Navidor.";
        }
        "Avenor | Sell a commodity or complete a freight job. Leave one tonne free for Senn."
    }

    fn append_training(&self, rows: &mut Vec<MissionEntry>) {
        if let Some(s) = self.flight_reception_snapshot() {
            rows.push(MissionEntry::new(
                "T01",
                "Flight and reception",
                s.active.is_some(),
                s.trace.is_some(),
                if s.ready {
                    "Review your debrief at the issuing berth."
                } else {
                    "Face the station in front view at 1000-1500 m. Move closer, then dock."
                },
            ));
        }
        if let Some(s) = self.practice_ledger_snapshot() {
            let objective = match s.attempts.last().filter(|a| Some(a.id) == s.active) {
                Some(a) if a.ordinary_hit.is_some() =>
                    "Ordinary contact hit. Review the attempt and close it.".into(),
                Some(a) => format!("{}/3 beacons hit. Complete the course and return to the issuing berth.",a.first_hits),
                None => "Practise on the course beacons, then return to the issuing berth for reception.".into(),
            };
            rows.push(MissionEntry::new(
                "T02",
                "Safe gunnery",
                s.active.is_some(),
                s.trace.is_some(),
                objective,
            ));
        }
        let s = self.defensive_snapshot();
        rows.push(MissionEntry::new(
            "T03",
            "Defensive flight",
            s.active,
            s.first_success.is_some(),
            if s.failure.is_some() {
                "The last attempt failed. Request fresh consent to retry.".into()
            } else if s.ready {
                "Review your debrief at the issuing berth.".into()
            } else {
                format!(
                    "{}/4 phases. Acquire the course, pass both gates and withdraw.",
                    s.completed_phases
                )
            },
        ));
        if let Some(s) = self.navigation_trade_snapshot() {
            rows.push(MissionEntry::new(
                "T04",
                "Navigation and trade",
                s.active.is_some(),
                s.trace.is_some(),
                if s.ready {
                    "Review your debrief at the issuing berth.".into()
                } else if let Some(a) = s.attempts.last().filter(|a| Some(a.id) == s.active) {
                    match a.plan {
                        _ if a.sale.is_some() => format!(
                            "Return to {} for debrief.",
                            self.destination(&[a.issuing_dock.system()])
                        ),
                        Some(p) if a.buy.is_some() => format!(
                            "Sell the original tonne at {}.",
                            self.destination(&[p.destination])
                        ),
                        Some(_) => "Buy the planned tonne at the issuing market.".into(),
                        None => "Choose the destination and commodity, then review the trade plan."
                            .into(),
                    }
                } else {
                    "Choose a destination on the chart and a commodity at the market.".into()
                },
            ));
        }
    }

    fn destination(&self, path: &[SystemId]) -> &'static str {
        path.last()
            .and_then(|&id| self.navigation_catalogue.as_ref()?.system(id).ok())
            .map_or("the quoted receiver", |s| s.name)
    }

    fn append_freight(&self, rows: &mut Vec<MissionEntry>, earned: &impl Fn(&str) -> bool) {
        let dispatch = self.dispatch_records();
        let held = dispatch.last().filter(|r| r.terminal.is_none());
        rows.push(MissionEntry::new(
            "G01",
            "Sealed dispatch",
            held.is_some(),
            earned("l337.contract/sealed-dispatch"),
            held.map_or_else(
                || "Choose a one-tonne delivery at a dispatch board.".into(),
                |r| {
                    format!(
                        "Deliver the sealed record to {} for {} CR.",
                        self.destination(&r.offer.path),
                        r.offer.fee_tenths / 10
                    )
                },
            ),
        ));
        if let Some(s) = self.mission_snapshot() {
            rows.push(MissionEntry::new(
                "G02",
                "Consented freight supply",
                self.active_freight_job().is_some(),
                s.freight.completed_jobs > 0,
                if self.active_freight_job().is_some() {
                    format!(
                        "Renas | {} of 8 tonnes still held. Review each handover.",
                        s.freight.held_tonnes
                    )
                } else {
                    "Avenor | Ask for freight for Renas. Leave eight tonnes free.".into()
                },
            ));
        }
        let bonded = self.bonded_records();
        let held = bonded.last().filter(|r| r.remaining() > 0);
        rows.push(MissionEntry::new(
            "G03",
            "Bonded freight",
            held.is_some(),
            earned("l337.contract/bonded-freight"),
            held.map_or_else(
                || "Reserve three tonnes and a 75 CR bond for the workshop.".into(),
                |r| {
                    format!(
                        "{} | {} of 3 tonnes left. The final handover returns the bond.",
                        self.destination(&r.offer.path),
                        r.remaining()
                    )
                },
            ),
        ));
    }

    fn append_passages(&self, rows: &mut Vec<MissionEntry>, earned: &impl Fn(&str) -> bool) {
        // A reply binds one berth and equipment revision. Expired offers need fresh replies.
        let current = |status, valid: bool| match status {
            PassageStatus::Accepted if !valid => PassageStatus::Waiting,
            _ => status,
        };
        let cabin = self.passenger_journey_snapshot();
        let outlook = self.outlook_passengers();
        let evacuation = self.evacuation_passengers();
        for (id, title, source, status, places, destination) in [
            (
                "G04",
                "Cabin journey",
                "l337.contract/cabin-journey",
                cabin.map(|p| current(p.status, p.reply_is_current)),
                2,
                "Renas",
            ),
            (
                "G05",
                "Orbital outlook",
                "l337.contract/orbital-outlook",
                outlook.map(|p| current(p.status, p.reply_is_current)),
                2,
                "Avenor",
            ),
            (
                "G14",
                "Orbital evacuation",
                "l337.contract/orbital-evacuation",
                evacuation.map(|p| current(p.status, p.reply_is_current)),
                4,
                "Renas",
            ),
        ] {
            let next = match status {
                Some(PassageStatus::Accepted) => {
                    "Avenor | Check the replies and board the original passengers.".into()
                }
                Some(PassageStatus::Aboard) if id == "G05" && self.outlook_unread_marker_lost() => {
                    "Marker lost. Return to Avenor for unpaid care.".into()
                }
                Some(PassageStatus::Aboard) if id == "G05" && self.outlook_reading_count() < 3 => {
                    format!(
                        "Renas | {}/3 outlook readings. Return to Avenor after all three.",
                        self.outlook_reading_count()
                    )
                }
                Some(PassageStatus::Aboard) => {
                    format!("Deliver the passengers to {destination} for care.")
                }
                Some(PassageStatus::Lost) => "Carrier lost with passengers aboard.".into(),
                _ => format!("Avenor | Fit {places} separate awake cabins and request replies."),
            };
            rows.push(
                MissionEntry::new(
                    id,
                    title,
                    matches!(
                        status,
                        Some(PassageStatus::Aboard | PassageStatus::Accepted)
                    ),
                    earned(source),
                    next,
                )
                .closed(status == Some(PassageStatus::Lost)),
            );
        }
        let rescue = self.custody_rescue();
        let s = rescue.as_ref();
        rows.push(
            MissionEntry::new(
                "G08",
                "Custody rescue",
                s.is_some_and(|r| !r.closed),
                earned("l337.contract/custody-rescue"),
                match s {
                    Some(r) if r.closed && !earned("l337.contract/custody-rescue") => {
                        "Rescue closed without reception.".into()
                    }
                    Some(r) if r.aboard && !r.closed => {
                        "Celalen | Receive both survivors and the record.".into()
                    }
                    Some(r) if !r.closed => format!(
                        "Cedamar | {}/3 recovered. Arrange care and board both survivors.",
                        r.captured.iter().filter(|&&v| v).count()
                    ),
                    _ => "Cedamar | Review the rescue and prepare two private cabins.".into(),
                },
            )
            .closed(s.is_some_and(|r| r.closed)),
        );
    }

    fn append_field_work(&self, rows: &mut Vec<MissionEntry>) {
        let salvaged = self
            .pell_custody()
            .unwrap_or_default()
            .into_iter()
            .filter(|v| *v)
            .count();
        rows.push(MissionEntry::new(
            "G09",
            "Identified salvage",
            self.pell_occupancy().1 > 0,
            self.pell_clue(),
            format!(
                "Avenor permit | {salvaged}/2 PELL items recovered at Renas. Return to Avenor."
            ),
        ));
        rows.push(MissionEntry::new(
            "G10",
            "Orbital survey",
            self.survey.as_ref().is_some_and(|s| s.active()),
            self.survey_receipt_earned(),
            self.survey_unread_loss()
                .or_else(|| self.survey_permission_hint())
                .map_or_else(
                    || {
                        format!(
                            "Avenor permit | {}/3 Renas calibrations. Read A, B, C then return.",
                            self.survey_readings()
                        )
                    },
                    String::from,
                ),
        ));
        rows.push(MissionEntry::new(
            "G11",
            "External isolation",
            self.isolation_occupancy().1 > 0,
            self.isolation_clue(),
            if self.isolation_programmer().is_some() {
                let verified = [super::Feeder::Primary, super::Feeder::Reserve]
                    .into_iter()
                    .filter(|&f| self.feeder_meter(f).is_some_and(|m| m.verified))
                    .count();
                format!("Renas | {verified}/2 feeders verified. Return the programmer to Avenor.")
            } else {
                "Avenor | Borrow the programmer for the two Renas feeders.".into()
            },
        ));
        let (count, graded) = self.measured_extraction_counts().unwrap_or_default();
        rows.push(MissionEntry::new(
            "G12",
            "Measured extraction",
            self.extraction_occupancy().1 > 0,
            self.extraction_clue(),
            if graded > 0 {
                "Renas | Receive the twelve graded fragments.".into()
            } else {
                format!("Avenor | {count}/12 fragments from rock 5. Grade and deliver at Renas.")
            },
        ));
        rows.push(MissionEntry::new(
            "G13",
            "Mutual relief",
            false,
            self.mutual_contribution_count() > 0,
            "Cedamar | Review a 500 CR contribution when offered.",
        ));
    }

    fn append_services(&self, rows: &mut Vec<MissionEntry>) {
        rows.push(MissionEntry::new(
            "W01",
            "Cold-chain clinic",
            self.cold_chain.active() > 0,
            self.clinic_family_completed(),
            self.oldest_clinic_sample().map_or_else(
                ||"Cedamar to Celalen | Keep the sample cold. Verify arrival before handover.".into(),
                |(id,ticks)|format!("Celalen | Sample {id} has {} s of cooling left. Verify arrival and hand over.", ticks.div_ceil(60))),
        ));
        rows.push(MissionEntry::new(
            "W02",
            "Closed repair exchange",
            self.repair_loop.active() > 0,
            self.repair_loop_completed(),
            if self.held_repair_units().any(|(_, r)| r.is_some()) {
                "Cedamar | Return the repaired controller."
            } else if self.repair_loop.active() > 0 {
                "Celalen | Take the failed controller to the workshop."
            } else {
                "Cedamar | Collect the controller and repair it at Celalen."
            },
        ));
        rows.push(MissionEntry::new(
            "W03",
            "Seed-bank transfer",
            self.seeds.active() > 0,
            self.seed_transfer_completed(),
            self.oldest_seed_lot().map_or_else(
                ||"Celalen to Cedamar | Reserve three tonnes. Verify arrival before handover.".into(),
                |(id,ticks)|format!("Cedamar | Seed lot {id} has {} s of cooling left. Verify arrival and hand over.", ticks.div_ceil(60))),
        ));
        let objective =
            if self.active_relief_missions() > 0 && self.held_relief_materials().is_none() {
                "Dhole Haven | Ask the engineer to inspect the four installed components."
            } else {
                "Avenor to Dhole Haven at Mamanar | Install the four original components."
            };
        rows.push(MissionEntry::new(
            "W04",
            "Remote utility relief",
            self.active_relief_missions() > 0,
            self.field_relief_completed(),
            objective,
        ));
        rows.push(MissionEntry::new(
            "W05",
            "Crew record recovery",
            self.recorder_permitted(),
            self.recorder_complete(),
            if self.recorder_aboard() {
                "Cedamar | Return CDR-001."
            } else {
                "Cedamar permit | Identify and scoop CDR-001 at Celalen."
            },
        ));
    }
}
