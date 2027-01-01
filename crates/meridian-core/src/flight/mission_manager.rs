//! A read-only index of playable missions. Only the owning ledger can report a
//! completion. A repeat assignment can be active after the first success.
mod trade;
use super::{ModuleAction, PassageStatus, PassengerAction, PracticeStatus, RescueAction, World};
use crate::freight::g02::presentation::{self, ObjectiveKind};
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

    // A failed job can leave original property aboard. Keep it in Active
    // until its unpaid handover, even if the service slot is already free.
    fn field_work(
        id: &'static str,
        title: &'static str,
        issued: bool,
        outstanding: bool,
        paid: bool,
        objective: String,
    ) -> Self {
        let settled = issued && !outstanding;
        let objective = if paid {
            "Received and paid.".into()
        } else if settled {
            "Closed without payment. No further permit is available.".into()
        } else {
            objective
        };
        Self::new(id, title, outstanding, paid, objective).closed(settled)
    }

    fn finite_stock(mut self, exhausted: bool) -> Self {
        if exhausted && self.state != MissionState::Active {
            self.objective = "No more original units remain in stock.".into();
            self.closed(true)
        } else {
            self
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
            return if c.rescue_relaunch.is_some() {
                "Escort the rescue launch to Enmadan. Receive the crew and recorder."
            } else if self.wayfarer_rescue_berth().is_some() {
                "Verasel | Stay for the rescue launch to refuel and depart for Enmadan."
            } else {
                "Escort the rescue launch to Verasel for refuelling before Enmadan."
            };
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
            return if c.ark_relaunch.is_some() {
                "Escort the ark to Lareria and return the original vault key."
            } else if self.wayfarer_ark_berth().is_some() {
                "Resaria | Stay for the ark to refuel and depart for Lareria."
            } else {
                "Escort the ark to Resaria for refuelling before Lareria."
            };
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

    /// A retired course cannot acquire more hits or quiet time.
    pub fn practice_needs_closure(&self) -> bool {
        self.practice_snapshot().is_some_and(|p| match p.status {
            PracticeStatus::Failed => true,
            PracticeStatus::Retired => !self.practice_reception_snapshot().is_some_and(|r| r.ready),
            _ => false,
        }) && self
            .practice_ledger_snapshot()
            .is_some_and(|s| s.active.is_some())
    }

    fn append_training(&self, rows: &mut Vec<MissionEntry>) {
        if let Some(s) = self.flight_reception_snapshot() {
            let objective = if let Some(a) = s.attempts.last().filter(|a| Some(a.id) == s.active) {
                let system = self.destination(&[a.issuing_dock.system()]);
                if s.ready {
                    format!("{system} | Review your debrief at the issuing berth.")
                } else if a.measured_ticks.is_some() {
                    format!(
                        "Measurement recorded. Return to the issuing berth at {system} for debrief."
                    )
                } else {
                    format!(
                        "{system} | Face the station in front view at 1000-1500 m. Move closer, then dock."
                    )
                }
            } else {
                "Review the approach lesson at a main berth.".into()
            };
            rows.push(MissionEntry::new(
                "T01",
                "Flight and reception",
                s.active.is_some(),
                s.trace.is_some(),
                objective,
            ));
        }
        if let Some(s) = self.practice_ledger_snapshot() {
            let objective = match s.attempts.last().filter(|a| Some(a.id) == s.active) {
                Some(a) if a.ordinary_hit.is_some() => {
                    "Ordinary contact hit. Return to Avenor and close the attempt.".into()
                }
                Some(_) if self.practice_needs_closure() => {
                    "Course retired before all hits and ceasefire. Close the attempt at Avenor."
                        .into()
                }
                Some(a) if a.first_hits < 3 => format!(
                    "Avenor | {}/3 beacons hit. Hit all three, then cease fire.",
                    a.first_hits
                ),
                Some(_) if self.practice_reception_snapshot().is_some_and(|r| r.ready) => {
                    "Ceasefire complete. Return to Avenor for reception.".into()
                }
                Some(_) => "Keep fire released until ceasefire is complete before docking.".into(),
                None => {
                    "Avenor | Review the course, hit three beacons and cease fire before docking."
                        .into()
                }
            };
            let exhausted = s.active.is_none() && s.offers_remaining == 0;
            rows.push(
                MissionEntry::new(
                    "T02",
                    "Safe gunnery",
                    s.active.is_some(),
                    s.trace.is_some(),
                    if exhausted {
                        "No gunnery attempts remain.".into()
                    } else {
                        objective
                    },
                )
                .closed(exhausted),
            );
        }
        let s = self.defensive_snapshot();
        let exhausted = !s.active && s.attempts >= super::defensive::ATTEMPT_LIMIT;
        rows.push(
            MissionEntry::new(
                "T03",
                "Defensive flight",
                s.active,
                s.first_success.is_some(),
                if exhausted {
                    "No defensive flight attempts remain.".into()
                } else if s.failure.is_some() {
                    "The last attempt failed. Request fresh consent at Avenor.".into()
                } else if s.ready {
                    "Avenor | Review your debrief.".into()
                } else if s.active && s.completed_phases == 4 {
                    "Return through Avenor's doorway for reception.".into()
                } else if !s.active {
                    "Avenor | Review the four-phase flight exercise.".into()
                } else {
                    format!(
                        "{}/4 phases. Acquire the course, pass both gates and withdraw.",
                        s.completed_phases
                    )
                },
            )
            .closed(exhausted),
        );
        if let Some(s) = self.navigation_trade_snapshot() {
            rows.push(MissionEntry::new(
                "T04",
                "Navigation and trade",
                s.active.is_some(),
                s.trace.is_some(),
                s.trade_objective(
                    self.current_dock_context().map(|d| d.system()),
                    self.snapshot().navigation.map(|n| n.system),
                    None,
                    None,
                ),
            ));
        }
    }

    fn destination(&self, path: &[SystemId]) -> &'static str {
        path.last()
            .and_then(|&id| self.navigation_catalogue.as_ref()?.system(id).ok())
            .map_or("the quoted receiver", |s| s.name)
    }

    fn quoted_route(&self, path: &[SystemId]) -> String {
        path.iter()
            .map(|&id| self.destination(&[id]))
            .collect::<Vec<_>>()
            .join(" > ")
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
                        "Follow {} in order. Deliver the sealed record for {} CR.",
                        self.quoted_route(&r.offer.path),
                        r.offer.fee_tenths / 10
                    )
                },
            ),
        ));
        if let Some(goal) = presentation::objective(self) {
            let active = goal.kind == ObjectiveKind::DeliverOriginals;
            let next = if active {
                format!(
                    "Renas | {} of 8 tonnes still held. Review each handover.",
                    goal.held_original_tonnes
                )
            } else {
                goal.description.into()
            };
            rows.push(
                MissionEntry::new(
                    "G02",
                    "Consented freight supply",
                    active,
                    goal.completed_jobs > 0,
                    next,
                )
                .closed(goal.kind == ObjectiveKind::SupplierExhausted),
            );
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
                        self.quoted_route(&r.offer.path),
                        r.remaining()
                    )
                },
            ),
        ));
    }

    // Exact itineraries allow no unquoted jumps. Before the last item is
    // recovered, even an otherwise correct final leg rules out payment.
    fn itinerary_possible(&self, action: ModuleAction, route: &[SystemId], ready: bool) -> bool {
        let Some(start) = self.modular.boarding_jump_count(action) else {
            return false;
        };
        (1..route.len() + usize::from(ready))
            .any(|n| self.jump_journal.matches_route_prefix(start, &route[..n]))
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
                Some(PassageStatus::Aboard)
                    if id == "G05"
                        && !self.itinerary_possible(
                            ModuleAction::OrbitalOutlook(PassengerAction::Board),
                            &[SystemId::AVENOR, SystemId::RENAS, SystemId::AVENOR],
                            self.outlook_reading_count() == 3,
                        ) =>
                {
                    "Itinerary broken. Return to Avenor for unpaid care.".into()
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
                Some(PassageStatus::Cancelled) => "Journey cancelled without payment.".into(),
                Some(PassageStatus::Delivered) => "Passengers delivered into care.".into(),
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
                .closed(matches!(
                    status,
                    Some(PassageStatus::Lost | PassageStatus::Cancelled)
                )),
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
                    Some(r) if r.paid => "Celalen | Both survivors and the emergency record received.".into(),
                    Some(r) if r.closed => "Rescue closed without reception.".into(),
                    Some(r) if r.destroyed.iter().any(|&lost| lost) =>
                        "Original rescue material lost. Return to Cedamar for safe closure without payment.".into(),
                    Some(r) if r.aboard && !self.itinerary_possible(
                        ModuleAction::Rescue(RescueAction::BoardBoth),&[SystemId::CEDAMAR,SystemId::CELALEN],r.captured[2]) =>
                        "Itinerary broken. Return safely to Cedamar for unpaid closure.".into(),
                    Some(r) if r.aboard && r.captured[2] =>
                        "Fly directly from Cedamar to Celalen. Receive both survivors and the record.".into(),
                    Some(r) if r.aboard =>
                        "Cedamar | Recover the emergency record before jumping directly to Celalen.".into(),
                    Some(r) => format!(
                        "Cedamar | {}/2 capsules recovered. Arrange care and board both survivors.",
                        r.captured[..2].iter().filter(|&&v| v).count()
                    ),
                    _ => "Cedamar | Review the rescue and prepare two private cabins.".into(),
                },
            )
            .closed(s.is_some_and(|r| r.closed)),
        );
    }

    pub fn extraction_return_due(&self) -> bool {
        self.extraction
            .as_ref()
            .is_some_and(|s| !s.active() && s.tonnes() > 0)
    }

    fn append_field_work(&self, rows: &mut Vec<MissionEntry>) {
        let salvaged = self
            .pell_custody()
            .unwrap_or_default()
            .into_iter()
            .filter(|v| *v)
            .count();
        let (issued, active) = self.pell_occupancy();
        rows.push(MissionEntry::field_work(
            "G09",
            "Identified salvage",
            issued > 0,
            active > 0 || salvaged > 0,
            self.pell_clue(),
            if active == 0 && salvaged > 0 {
                "Avenor | Press J to hand over the surviving PELL salvage without payment.".into()
            } else {
                format!(
                    "Avenor permit | {salvaged}/2 PELL items recovered at Renas. Return to Avenor."
                )
            },
        ));
        let survey = if let Some(marker) = self.survey_unread_loss() {
            format!("{marker} lost. Return to Avenor and cancel the survey with X.")
        } else if let Some(hint) = self.survey_permission_hint() {
            hint.into()
        } else {
            format!(
                "Avenor permit | {}/3 Renas calibrations. Read A, B, C then return.",
                self.survey_readings()
            )
        };
        rows.push(MissionEntry::field_work(
            "G10",
            "Orbital survey",
            self.survey.is_some(),
            self.survey.as_ref().is_some_and(|s| s.active()),
            self.survey_receipt_earned(),
            survey,
        ));
        let (issued, active) = self.isolation_occupancy();
        rows.push(MissionEntry::field_work(
            "G11",
            "External isolation",
            issued > 0,
            self.isolation_programmer().is_some(),
            self.isolation_clue(),
            if active > 0 {
                let verified = [super::Feeder::Primary, super::Feeder::Reserve]
                    .into_iter()
                    .filter(|&f| self.feeder_meter(f).is_some_and(|m| m.verified))
                    .count();
                format!("Renas | {verified}/2 feeders verified. Return the programmer to Avenor.")
            } else if issued > 0 {
                "Avenor | Return the programmer without payment.".into()
            } else {
                "Avenor | Borrow the programmer for the two Renas feeders.".into()
            },
        ));
        let (count, graded) = self.measured_extraction_counts().unwrap_or_default();
        let (issued, active) = self.extraction_occupancy();
        let worked = issued == 0 && self.extraction_source_worked();
        let extraction = if worked {
            MissionEntry::new("G12","Measured extraction",false,false,"Avenor field 5, rock 0 has already been worked. The permit requires an untouched source.").closed(true)
        } else {
            MissionEntry::field_work(
                "G12",
                "Measured extraction",
                issued > 0,
                active > 0 || self.extraction_return_due(),
                self.extraction_clue(),
                if active == 0 && issued > 0 {
                    format!("Avenor | Return {count} fragments without payment using U.")
                } else if graded > 0 {
                    "Renas | Receive the twelve graded fragments.".into()
                } else if count == 12 {
                    "Renas | Grade the twelve fragments, then review delivery.".into()
                } else {
                    format!(
                        "Avenor | {count}/12 fragments from field 5, rock 0. Grade and deliver at Renas."
                    )
                },
            )
        };
        rows.push(extraction);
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
        ).finite_stock(self.cold_chain.issued() >= super::cold_chain::STOCK));
        rows.push(
            MissionEntry::new(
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
            )
            .finite_stock(self.repair_loop.issued() >= super::repair_loop::STOCK),
        );
        rows.push(MissionEntry::new(
            "W03",
            "Seed-bank transfer",
            self.seeds.active() > 0,
            self.seed_transfer_completed(),
            self.oldest_seed_lot().map_or_else(
                ||"Celalen to Cedamar | Reserve three tonnes. Verify arrival before handover.".into(),
                |(id,ticks)|format!("Cedamar | Seed lot {id} has {} s of cooling left. Verify arrival and hand over.", ticks.div_ceil(60))),
        ).finite_stock(self.seeds.issued() >= super::cold_chain::STOCK));
        let held = self.held_relief_materials().is_some();
        let lost = self.utility_energy_at(self.combat.physical_tick()) == 0;
        let active = self.active_relief_missions() > 0;
        let objective = match (lost, held, active) {
            (true, true, _) => {
                "Dhole Haven lost. Return all four components to Avenor without payment."
            }
            (true, false, _) => "Dhole Haven lost. No further field relief is possible.",
            (false, false, true) => {
                "Dhole Haven | Ask the engineer to inspect the four installed components."
            }
            _ => "Avenor to Dhole Haven at Mamanar | Install the four original components.",
        };
        rows.push(
            MissionEntry::new(
                "W04",
                "Remote utility relief",
                held || active,
                self.field_relief_completed(),
                objective,
            )
            .closed(lost && !held)
            .finite_stock(!lost && self.field_relief.issued() >= super::field_relief::CAPACITY),
        );
        let issued = self.record_recovery.issued() > 0;
        let active = self.recorder_permitted();
        rows.push(
            MissionEntry::new(
                "W05",
                "Crew record recovery",
                active,
                self.recorder_complete(),
                if self.recorder_complete() {
                    "Cedamar | CDR-001 received."
                } else if self.recorder_source_loss().is_some() {
                    "The original CDR-001 was lost. No replacement is available."
                } else if issued && !active {
                    "Recorder permit cancelled without payment."
                } else if self.recorder_aboard() {
                    "Cedamar | Return CDR-001."
                } else if active {
                    "Celalen | Identify and scoop CDR-001."
                } else {
                    "Cedamar permit | Identify and scoop CDR-001 at Celalen."
                },
            )
            .closed(issued && !active),
        );
    }
}

#[cfg(test)]
impl World {
    pub(crate) fn manager_entry(&self, id: &str) -> MissionEntry {
        self.mission_manager()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("missing mission {id}"))
    }
}

#[test]
fn last_unit_keeps_an_outstanding_handover_and_a_previous_success_visible() {
    for (active, paid, expected) in [
        (true, false, MissionState::Active),
        (false, true, MissionState::Complete),
        (false, false, MissionState::Closed),
    ] {
        let row =
            MissionEntry::new("W01", "Clinic", active, paid, "Receive sample").finite_stock(true);
        assert_eq!(row.state, expected);
        assert_eq!(row.completed_before, paid);
        assert_eq!(row.objective == "Receive sample", active);
    }
}
