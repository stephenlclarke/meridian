//! Desktop selections hold only opaque World-issued values; they grant no authority.
use meridian_core::freight::g02::presentation;
use meridian_core::freight::g02::{Choice, Command, ContactDefinition, Event, JobId, Review};
use meridian_core::navigation::SystemId;
use meridian_core::station_services::{self, CommodityId};
use meridian_core::{
    FlightMode, FlightReceptionAction, FlightReceptionError, FlightReceptionReview, FlightView,
    NavigationTradeAction, NavigationTradeReview, PRACTICE_QUIET_TICKS, PracticeClosureReview,
    PracticeOutcome, PracticeReceptionReview, PracticeReview, PracticeStatus, World,
};

#[derive(Clone, Copy)]
pub enum Action {
    JumpTo(SystemId),
    Module(meridian_core::ModuleAction),
    Emp(meridian_core::EmpEquipmentAction),
    CargoEquipment(meridian_core::equipment::Command),
    StationService(meridian_core::station_services::Command),
    CommodityTrade(meridian_core::station_services::CommodityTrade),
    Ammunition(meridian_core::AmmunitionAction),
    ReviewTradeLesson,
    PlanTradeLesson,
    CancelTradeLesson,
    TradeLessonDetails,
    MarketTradeLesson(CommodityId),
    ChartTradeLesson(SystemId),
    DefensiveReview,
    DefensiveClose,
    DefensiveDetails,
    ReviewFlightLesson,
    CancelFlightLesson,
    FlightLessonDetails,
    ToggleAutoDocking,
    SetFlightView(FlightView),
    CycleMissileLock,
    ToggleMissileArm,
    FireMissile,
    ActivateEcm,
    ClearMissile,
    Contact,
    Review,
    ReviewAll,
    ReviewAbandonment,
    MissionDetails,
    ReviewPractice,
    ReviewPracticeReception,
    ReviewPracticeClosure,
    Confirm,
    Back,
    Refuel,
    ToggleMarket,
    ToggleEquipment,
    PurchaseCargoBay,
    FitCargoBay,
    UnfitCargoBay,
    PreviousCommodity,
    NextCommodity,
    BuySelected,
    SellSelected,
    Jump,
    LocalJump,
    Launch,
}

#[derive(Clone, Copy)]
pub(crate) enum PracticeSelection {
    Consent(PracticeReview),
    Reception(PracticeReceptionReview),
    Closure(PracticeClosureReview),
}

#[derive(Clone, Copy)]
enum MissionDetails {
    Freight,
    RenasTrainingPaused,
    RenasTraining(FlightReceptionReview),
}

impl MissionDetails {
    fn at(world: &World) -> Self {
        if world
            .current_dock_context()
            .is_some_and(|dock| dock.system() == SystemId::RENAS)
            && world.active_freight_job().is_none()
            && world
                .mission_snapshot()
                .is_some_and(|mission| mission.freight.clue.is_some())
            && world
                .flight_reception_snapshot()
                .is_some_and(|lesson| lesson.trace.is_none())
        {
            match world
                .review_flight_reception(FlightReceptionAction::Accept, world.snapshot().tick)
            {
                Ok(review) => Self::RenasTraining(review),
                Err(FlightReceptionError::Paused) => Self::RenasTrainingPaused,
                Err(_) => Self::Freight,
            }
        } else {
            Self::Freight
        }
    }
}

pub struct Session {
    job: Option<JobId>,
    pending: Option<(Review, Choice)>,
    pub(crate) c08_review: Option<meridian_core::InductionReview>,
    pub(crate) pending_trade: Option<NavigationTradeReview>,
    show_trade_lesson: bool,
    pub(crate) pending_defensive: Option<meridian_core::DefensiveReview>,
    defensive_details: bool,
    pub(crate) pending_flight: Option<FlightReceptionReview>,
    show_flight_lesson: bool,
    pub(crate) pending_practice: Option<PracticeSelection>,
    mission_details: Option<MissionDetails>,
    market_open: bool,
    equipment_open: bool,
    selected_commodity: CommodityId,
    trade_destination: Option<(SystemId, SystemId)>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            job: None,
            pending: None,
            c08_review: None,
            pending_trade: None,
            show_trade_lesson: false,
            pending_defensive: None,
            defensive_details: false,
            pending_flight: None,
            show_flight_lesson: false,
            pending_practice: None,
            mission_details: None,
            market_open: false,
            equipment_open: false,
            selected_commodity: CommodityId::Food,
            trade_destination: None,
        }
    }
}

impl Session {
    pub fn from_world(world: &World) -> Self {
        Self {
            job: world.active_freight_job(),
            selected_commodity: crate::trade_lesson::confirmed_commodity(world)
                .unwrap_or(CommodityId::Food),
            ..Self::default()
        }
    }

    pub fn invalidate(&mut self) {
        self.c08_review = None;
        self.pending_trade = None;
        self.show_trade_lesson = false;
        self.pending_defensive = None;
        self.defensive_details = false;
        self.pending_flight = None;
        self.show_flight_lesson = false;
        self.pending = None;
        self.pending_practice = None;
        self.mission_details = None;
        self.market_open = false;
        self.equipment_open = false;
    }

    fn freight(&mut self, world: &mut World, command: Command) -> Result<String, String> {
        let event = world
            .request_freight(command, world.snapshot().tick)
            .map_err(|e| e.to_string())?;
        self.freight_event(command, event)
    }

    pub(crate) fn confirm_freight<T, E: core::fmt::Display>(
        &mut self,
        world: &mut World,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<Option<(String, T)>, String> {
        let Some((review, choice)) = self.pending else {
            return Ok(None);
        };
        let (event, published) = world.publish_freight(review, choice, writer)?;
        self.pending = None;
        let message = self.freight_event(Command::Confirm { review, choice }, event)?;
        Ok(Some((message, published)))
    }

    fn freight_event(&mut self, command: Command, event: Event) -> Result<String, String> {
        match event {
            Event::Reviewed(review) => {
                let choice = match command {
                    Command::ReviewOffer { .. } => Choice::Accept,
                    Command::ReviewAbandonment { .. } => Choice::Abandon,
                    Command::ReviewReceiving { .. } => Choice::ReceiveOne(
                        review.next_unit().ok_or("No identified unit to receive")?,
                    ),
                    _ => return Err("Unexpected freight review response".into()),
                };
                self.pending = Some((review, choice));
                Ok("Review ready. Enter confirms; B cancels.".into())
            }
            Event::Accepted { job, .. } => {
                self.job = Some(job);
                Ok("Eight identified tonnes allocated. Destination: Renas utility crew.".into())
            }
            Event::Received {
                remaining,
                completion,
                ..
            } => {
                if completion.is_some() {
                    self.job = None;
                    Ok("Freight complete. 730 CR paid. Family clue retained. I opens mission details.".into())
                } else {
                    Ok(format!(
                        "One tonne received. {remaining} remain; R reviews the next unit."
                    ))
                }
            }
            Event::Back => Ok("Review cancelled.".into()),
            Event::Abandoned { .. } => {
                self.job = None;
                Ok("Freight abandoned. Allocated units are not restocked.".into())
            }
        }
    }

    fn review_command(&mut self, world: &mut World, action: Action) -> Result<String, String> {
        if self.show_trade_lesson && matches!(action, Action::Review) {
            let needs_plan = world.navigation_trade_snapshot().is_some_and(|state| {
                state.attempts.last().is_some_and(|attempt| {
                    Some(attempt.id) == state.active && attempt.plan.is_none()
                })
            });
            let result = self.review_trade_lesson(
                world,
                if needs_plan {
                    Action::PlanTradeLesson
                } else {
                    Action::ReviewTradeLesson
                },
            );
            self.show_trade_lesson = result.is_err();
            return result;
        }
        self.invalidate();
        let npc = world
            .mission_snapshot()
            .and_then(|m| m.contact)
            .ok_or("T selects the current station contact first")?;
        let command = match (action, npc.definition()) {
            (Action::ReviewAbandonment, ContactDefinition::Arlen) => Command::ReviewAbandonment {
                actor: npc.actor(),
                job: self.job.ok_or("No active freight job to abandon")?,
            },
            (Action::Review, ContactDefinition::Arlen) => {
                if self.job.is_some() {
                    return Err("Complete the current freight job before accepting another".into());
                }
                Command::ReviewOffer { actor: npc.actor() }
            }
            (Action::Review | Action::ReviewAll, ContactDefinition::RenasUtilityCrew) => {
                Command::ReviewReceiving {
                    actor: npc.actor(),
                    job: self.job.ok_or("No accepted freight job in this session")?,
                }
            }
            _ => {
                return Err(
                    "V reviews receiving at Renas; X reviews abandonment with Arlen".into(),
                );
            }
        };
        let message = self.freight(world, command)?;
        if matches!(action, Action::ReviewAll)
            && let Some((_, choice)) = self.pending.as_mut()
        {
            *choice = Choice::ReceiveAll;
        }
        Ok(message)
    }

    fn review_flight_lesson(&mut self, world: &World, action: Action) -> Result<String, String> {
        self.invalidate();
        let kind = if matches!(action, Action::CancelFlightLesson) {
            FlightReceptionAction::Cancel
        } else if world
            .flight_reception_snapshot()
            .is_some_and(|s| s.active.is_some())
        {
            FlightReceptionAction::Receive
        } else {
            FlightReceptionAction::Accept
        };
        self.pending_flight = Some(
            world
                .review_flight_reception(kind, world.snapshot().tick)
                .map_err(|e| e.to_string())?,
        );
        Ok("Flight lesson review ready. Enter confirms and saves; B cancels.".into())
    }

    fn append_flight_lesson_panel(&self, world: &World, lines: &mut Vec<String>) -> bool {
        if let Some(review) = self.pending_flight {
            lines.push(self.review_line());
            append_paragraph(lines, crate::flight_lesson::terms(review.action()));
            true
        } else if self.show_flight_lesson {
            crate::flight_lesson::append_details(world, lines);
            true
        } else {
            false
        }
    }

    fn review_trade_lesson(&mut self, world: &World, action: Action) -> Result<String, String> {
        self.invalidate();
        let kind = match action {
            Action::CancelTradeLesson => NavigationTradeAction::Cancel,
            Action::PlanTradeLesson => {
                let current = world
                    .snapshot()
                    .navigation
                    .ok_or("No current navigation")?
                    .system;
                let destination = self.trade_destination_for(current);
                NavigationTradeAction::Plan {
                    destination,
                    commodity: self.selected_commodity,
                }
            }
            _ if world
                .navigation_trade_snapshot()
                .is_some_and(|s| s.active.is_some()) =>
            {
                NavigationTradeAction::Receive
            }
            _ => NavigationTradeAction::Accept,
        };
        self.pending_trade = Some(
            world
                .review_navigation_trade(kind, world.snapshot().tick)
                .map_err(|e| e.to_string())?,
        );
        Ok("Trade lesson review. Enter confirms and saves. B goes back.".into())
    }

    // Profile publishes these ordinary transactions before committing World. Session-only
    // callers retain the existing in-memory compatibility path below.
    pub(crate) fn station_service_command(
        &mut self,
        action: Action,
    ) -> Option<station_services::Command> {
        let command = match action {
            Action::BuySelected => station_services::Command::BuyCommodity(self.selected_commodity),
            Action::SellSelected => {
                station_services::Command::SellCommodity(self.selected_commodity)
            }
            Action::Refuel => station_services::Command::RefillFuel,
            _ => return None,
        };
        self.invalidate();
        self.market_open = !matches!(action, Action::Refuel);
        Some(command)
    }

    pub fn command(&mut self, world: &mut World, action: Action) -> Result<String, String> {
        let chart_selection = if let Action::ChartTradeLesson(target) = action {
            Some((Self::chart_trade_origin(world)?, target))
        } else {
            None
        };
        if let Some(message) = self.pending_lesson_action(action) {
            return Ok(message.into());
        }
        match action {
            Action::Emp(_)
            | Action::Ammunition(_)
            | Action::Module(_)
            | Action::CargoEquipment(_)
            | Action::StationService(_)
            | Action::CommodityTrade(_) => {
                Err("Equipment changes require the durable profile path".into())
            }
            Action::ReviewTradeLesson | Action::PlanTradeLesson | Action::CancelTradeLesson => {
                self.review_trade_lesson(world, action)
            }
            Action::TradeLessonDetails
            | Action::MarketTradeLesson(_)
            | Action::ChartTradeLesson(_) => Ok(self
                .browse_trade_lesson(world, action, chart_selection)
                .into()),
            Action::DefensiveDetails => {
                self.invalidate();
                self.defensive_details = true;
                Ok("Defensive flight course".into())
            }
            Action::DefensiveReview | Action::DefensiveClose => {
                self.invalidate();
                let kind = if matches!(action, Action::DefensiveClose) {
                    meridian_core::DefensiveAction::Close
                } else if world.defensive_snapshot().active {
                    meridian_core::DefensiveAction::Receive
                } else {
                    meridian_core::DefensiveAction::Accept
                };
                self.pending_defensive = Some(
                    world
                        .review_defensive(kind, world.snapshot().tick)
                        .map_err(|e| e.to_string())?,
                );
                Ok(crate::defensive_lesson::title(kind).into())
            }
            Action::ReviewFlightLesson | Action::CancelFlightLesson => {
                self.review_flight_lesson(world, action)
            }
            Action::FlightLessonDetails => {
                self.invalidate();
                self.show_flight_lesson = true;
                Ok("Flight lesson details. Shift+1 reviews; Shift+2 reviews cancellation.".into())
            }
            Action::ToggleAutoDocking => world
                .toggle_auto_docking()
                .map(|message| message.to_string())
                .map_err(|error| error.to_string()),
            Action::ActivateEcm => {
                Err("E.C.M. activation requires the durable profile path".into())
            }
            Action::SetFlightView(view) => {
                self.invalidate();
                world
                    .request_flight_view(view, world.snapshot().tick)
                    .map_err(|e| e.to_string())?;
                Ok(format!("{} view", crate::flight_lesson::view_name(view)))
            }
            Action::CycleMissileLock
            | Action::ToggleMissileArm
            | Action::FireMissile
            | Action::ClearMissile => {
                self.invalidate();
                missile_command(world, action)
            }
            Action::ReviewPractice => {
                self.invalidate();
                let review = world
                    .review_practice(world.snapshot().tick)
                    .map_err(|error| error.to_string())?;
                self.pending_practice = Some(PracticeSelection::Consent(review));
                Ok("Avenor safe gunnery practice".into())
            }
            Action::ReviewPracticeReception => {
                self.invalidate();
                let review = world
                    .review_practice_reception(world.snapshot().tick)
                    .map_err(|error| error.to_string())?;
                self.pending_practice = Some(PracticeSelection::Reception(review));
                Ok("Avenor practice reception".into())
            }
            Action::ReviewPracticeClosure => {
                self.invalidate();
                let review = world
                    .review_practice_closure(world.snapshot().tick)
                    .map_err(|error| error.to_string())?;
                self.pending_practice = Some(PracticeSelection::Closure(review));
                Ok("Avenor practice closure review".into())
            }
            Action::MissionDetails => {
                self.invalidate();
                self.mission_details = Some(MissionDetails::at(world));
                Ok("Mission details.".into())
            }
            Action::Contact => {
                self.invalidate();
                let npc = world
                    .station_contacts()
                    .into_iter()
                    .next()
                    .ok_or("No contact at this berth")?;
                world
                    .request_contact(npc, world.snapshot().tick)
                    .map_err(|e| e.to_string())?;
                Ok(format!(
                    "Speaking with {}. R reviews freight terms.",
                    npc.name()
                ))
            }
            Action::Review
                if matches!(
                    self.mission_details,
                    Some(MissionDetails::RenasTrainingPaused)
                ) =>
            {
                Ok("Press P to resume, then I to reopen mission details.".into())
            }
            Action::Review
                if let Some(MissionDetails::RenasTraining(review)) = self.mission_details =>
            {
                self.invalidate();
                self.pending_flight = Some(review);
                Ok("Renas flight practice. Enter accepts and saves. B goes back.".into())
            }
            Action::Review | Action::ReviewAll | Action::ReviewAbandonment => {
                self.review_command(world, action)
            }
            Action::Confirm => {
                let (review, choice) = self
                    .pending
                    .take()
                    .ok_or("Open a fresh review (trade: 7 then R; freight: R; other lessons: their review key)")?;
                self.freight(world, Command::Confirm { review, choice })
            }
            Action::Back => {
                self.invalidate();
                self.freight(world, Command::Back)
            }
            Action::ToggleEquipment => {
                let open = !self.equipment_open;
                self.invalidate();
                self.equipment_open = open;
                Ok(if open {
                    "Equipment: K purchases and fits; U stores; Y refits the owned cargo bay."
                } else {
                    "Equipment closed."
                }
                .into())
            }
            Action::PurchaseCargoBay | Action::FitCargoBay | Action::UnfitCargoBay => {
                if !self.equipment_open {
                    return Err("O opens equipment before a purchase or fitting action".into());
                }
                self.pending = None;
                crate::equipment::command(world, action)
            }
            Action::ToggleMarket => {
                let open = !self.market_open;
                self.invalidate();
                self.market_open = open;
                Ok(if open {
                    "Market: [ and ] select; G buys one native unit; Shift+G sells one native unit."
                } else {
                    "Market closed."
                }
                .into())
            }
            Action::PreviousCommodity | Action::NextCommodity => {
                self.move_market_selection(world, action)
            }
            Action::BuySelected | Action::SellSelected => {
                self.invalidate();
                self.market_open = true;
                let command = match action {
                    Action::BuySelected => {
                        station_services::Command::BuyCommodity(self.selected_commodity)
                    }
                    _ => station_services::Command::SellCommodity(self.selected_commodity),
                };
                let event = world
                    .request_station_service(command, world.snapshot().tick)
                    .map_err(|e| e.to_string())?;
                crate::market::service_message(event)
            }
            Action::Refuel => {
                self.invalidate();
                world
                    .request_refuel(world.snapshot().tick)
                    .map(|cost| format!("Paid {}.{} CR for fuel.", cost / 10, cost % 10))
                    .map_err(|e| e.to_string())
            }
            Action::JumpTo(target) => {
                self.invalidate();
                world
                    .request_jump(target, world.snapshot().tick)
                    .map(|_| "Jump spooling. Fuel debits on arrival.".into())
                    .map_err(|e| e.to_string())
            }
            Action::Jump => {
                self.invalidate();
                let navigation = world
                    .snapshot()
                    .navigation
                    .ok_or("No commander navigation")?;
                let target = crate::trade_lesson::travel_next_jump(world, navigation.system)
                    .map_err(|e| format!("Trade route: {e}. Check the chart and current fuel."))?
                    .unwrap_or_else(|| default_trade_destination(navigation.system));
                world
                    .request_jump(target, world.snapshot().tick)
                    .map(|_| "Jump spooling. Fuel debits on arrival.".into())
                    .map_err(|e| e.to_string())
            }
            Action::LocalJump => {
                self.invalidate();
                world
                    .request_local_jump(world.snapshot().tick)
                    .map(|_| "Local jump complete | 3 km ahead".into())
                    .map_err(str::to_owned)
            }
            Action::Launch => {
                self.invalidate();
                world
                    .request_launch(world.snapshot().tick)
                    .map(|_| "Launch admitted. Follow the exit corridor.".into())
                    .map_err(|e| e.to_string())
            }
        }
    }

    fn chart_trade_origin(world: &World) -> Result<SystemId, String> {
        let berth = world
            .current_dock_context()
            .ok_or("Choose a destination at a main orbital")?;
        if let Some(state) = world.navigation_trade_snapshot()
            && let Some(attempt) = state.attempts.last().filter(|a| Some(a.id) == state.active)
        {
            if attempt.plan.is_some() {
                return Err("The current trade lesson already has a confirmed destination.".into());
            }
            if attempt.issuing_dock.system() != berth.system() {
                return Err("Choose the trade destination at the issuing berth.".into());
            }
        }
        Ok(berth.system())
    }

    fn pending_lesson_action(&mut self, action: Action) -> Option<&'static str> {
        if matches!(action, Action::Review) && self.pending_trade.is_some() {
            return Some("Trade lesson review. Enter confirms and saves. B goes back.");
        }
        if matches!(action, Action::Review) && self.pending_flight.is_some() {
            return Some("Flight lesson review. Enter confirms and saves. B goes back.");
        }
        // Leaving a review clears its opaque token even when the action is not Back.
        if self.pending_trade.take().is_some() && matches!(action, Action::Back) {
            return Some("Trade lesson review cancelled.");
        }
        if self.pending_defensive.take().is_some() && matches!(action, Action::Back) {
            return Some("Defensive flight review cancelled");
        }
        if self.pending_flight.take().is_some() && matches!(action, Action::Back) {
            return Some("Flight lesson review cancelled.");
        }
        if self.pending_practice.take().is_some() && matches!(action, Action::Back) {
            return Some("Practice review cancelled.");
        }
        None
    }

    fn browse_trade_lesson(
        &mut self,
        world: &World,
        action: Action,
        chart_selection: Option<(SystemId, SystemId)>,
    ) -> &'static str {
        self.invalidate();
        if let Some(commodity) = crate::trade_lesson::confirmed_commodity(world) {
            self.selected_commodity = commodity;
        } else if let Action::MarketTradeLesson(id) = action {
            self.selected_commodity = id;
        }
        if let Some(selection) = chart_selection {
            self.trade_destination = Some(selection);
        }
        self.show_trade_lesson = true;
        "Navigation and trade lesson. R reviews the next station action."
    }

    fn move_market_selection(&mut self, world: &World, action: Action) -> Result<String, String> {
        let lesson = self.show_trade_lesson;
        if lesson && let Some(commodity) = crate::trade_lesson::confirmed_commodity(world) {
            self.selected_commodity = commodity;
            return Ok("The confirmed lesson keeps its planned commodity.".into());
        }
        self.invalidate();
        let order = CommodityId::display_order().map_err(crate::market::content_error)?;
        let index = order
            .iter()
            .position(|id| *id == self.selected_commodity)
            .ok_or("Selected commodity is absent from the original market order")?;
        let offset = if matches!(action, Action::NextCommodity) {
            1
        } else {
            order.len() - 1
        };
        self.selected_commodity = order[(index + offset) % order.len()];
        self.show_trade_lesson = lesson;
        self.market_open = !lesson;
        Ok("Commodity selected; G buys one native unit, Shift+G sells one native unit.".into())
    }

    fn append_mission_panel(&self, world: &World, lines: &mut Vec<String>) -> bool {
        if let Some((review, choice)) = self.pending
            && let Some(dialogue) = presentation::review(review, choice)
        {
            append_paragraph(lines, dialogue.body);
            append_paragraph(lines, dialogue.notice);
            return true;
        }
        if self.mission_details.is_some()
            && let Some(objective) = presentation::objective(world)
        {
            append_missile_panel(world, world.snapshot().mode, lines);
            append_paragraph(lines, objective.description);
            if matches!(
                objective.kind,
                presentation::ObjectiveKind::DeliverOriginals
            ) {
                append_paragraph(lines, presentation::ACCEPTED_JOURNAL);
            }
            append_paragraph(lines, presentation::IDENTITY_NOTICE);
            lines.push(format!(
                "ORIGINAL TONNES HELD {} | UNALLOCATED SOURCE {} | COMPLETED JOBS {}",
                objective.held_original_tonnes,
                objective.available_source_units,
                objective.completed_jobs
            ));
            if let Some(systems) = world.logged_main_station_systems() {
                lines.push(format!(
                    "MAIN ORBITALS VISITED: {} | SHIP TYPES IDENTIFIED: {}",
                    systems.len(),
                    world.identified_ship_count()
                ));
            }
            if world.glass_meridian_accepted() {
                let clocks = [
                    meridian_core::ClockLineage::Clinic,
                    meridian_core::ClockLineage::Freight,
                ];
                let count = clocks
                    .iter()
                    .filter(|&&clock| world.glass_clock_read(clock))
                    .count();
                if let Some(step) = world.glass_next_step() {
                    lines.push(format!("VENN COMMISSION | {step}"));
                } else {
                    lines.push(format!("VENN COMMISSION | {count}/2 Renas clocks read. Hold each selected clock in front for 12 seconds at 250–1,500 m."));
                }
            }
            if let Some(ledger) = world.practice_ledger_snapshot() {
                let count = |outcome| {
                    ledger
                        .attempts
                        .iter()
                        .filter(|a| a.outcome == Some(outcome))
                        .count()
                };
                lines.push(format!(
                    "PRACTICE HISTORY | COMPLETE {} | FAILED {} | ABANDONED {} | OFFERS LEFT {}",
                    count(PracticeOutcome::Complete),
                    count(PracticeOutcome::Failed),
                    count(PracticeOutcome::Abandoned),
                    ledger.offers_remaining
                ));
                lines.push(if ledger.trace.is_some() {
                    "SAFE GUNNERY FAMILY TRACE RECORDED ONCE".into()
                } else {
                    "SAFE GUNNERY FAMILY TRACE NOT YET RECORDED".into()
                });
            }
            return true;
        }
        false
    }
    fn trade_destination_for(&self, origin: SystemId) -> SystemId {
        self.trade_destination
            .filter(|(from, _)| *from == origin)
            .map_or_else(|| default_trade_destination(origin), |(_, target)| target)
    }

    fn review_line(&self) -> String {
        if let Some(review) = self.pending_trade {
            return format!(
                "{} | ENTER CONFIRMS AND SAVES | B CANCELS",
                crate::trade_lesson::review_title(review.action())
            );
        }
        if let Some(review) = self.pending_flight {
            return format!(
                "{} | ENTER CONFIRMS AND SAVES | B CANCELS",
                crate::flight_lesson::review_title(review.action())
            );
        }
        if let Some(selection) = self.pending_practice {
            let title = match selection {
                PracticeSelection::Consent(_) => "PRACTICE REVIEW",
                PracticeSelection::Reception(_) => "PRACTICE RECEPTION",
                PracticeSelection::Closure(_) => "CLOSE PRACTICE ATTEMPT",
            };
            format!("{title} | ENTER CONFIRMS AND SAVES | B CANCELS")
        } else if let Some((review, choice)) = self.pending {
            match choice {
                Choice::ReceiveOne(unit) => format!(
                    "REVIEW: RECEIVE UNIT {} | {} REMAIN | ENTER CONFIRMS, B CANCELS",
                    unit.serial(),
                    review.remaining_units()
                ),
                Choice::ReceiveAll => format!(
                    "REVIEW: RECEIVE ALL {} IDENTIFIED TONNES | ENTER CONFIRMS, B CANCELS",
                    review.remaining_units()
                ),
                Choice::Abandon => {
                    "REVIEW: ABANDON FREIGHT | NO REWARD OR RESTOCK | ENTER ABANDONS | B CANCELS".into()
                }
                Choice::Accept => {
                    "REVIEW: ACCEPT EIGHT TONNES FOR RENAS | 730 CR ON COMPLETION | ENTER ACCEPTS | B CANCELS"
                        .into()
                }
            }
        } else if matches!(
            self.mission_details,
            Some(MissionDetails::RenasTrainingPaused)
        ) {
            "RENAS TRAINING BERTH | P RESUMES | I REOPENS MISSION DETAILS".into()
        } else if matches!(self.mission_details, Some(MissionDetails::RenasTraining(_))) {
            "RENAS TRAINING BERTH | R REVIEWS OPTIONAL FLIGHT PRACTICE | FIRST SUCCESS EARNS A CLUE"
                .into()
        } else {
            "T SELECTS THE CURRENT CONTACT; R OPENS A REVIEW BEFORE ENTER CAN CONFIRM".into()
        }
    }

    fn panel_controls(&self) -> &'static str {
        if self.equipment_open {
            "K BUY AND FIT | U STORE OWNED BAY | Y REFIT OWNED BAY | O CLOSE | 7 TRADE LESSON"
        } else if self.market_open {
            "[ PREVIOUS | ] NEXT | G BUY 1 UNIT | SHIFT+G SELL 1 UNIT | F REFUEL | 7 TRADE LESSON"
        } else {
            "L LAUNCH | J JUMP | T CONTACT | R REVIEW | V RECEIVE ALL | X ABANDON | ENTER CONFIRM | 7 TRADE"
        }
    }

    pub(crate) fn flight_status(world: &World) -> Vec<String> {
        let mut lines = vec![format!(
            "{} VIEW | SPEED {:.1}",
            crate::flight_lesson::view_name(world.flight_view()),
            world.snapshot().speed
        )];
        let flight = world.snapshot();
        if let Some(nav) = flight.navigation {
            let credits = world.credits_tenths().unwrap_or_default();
            lines.push(format!(
                "FUEL {:.1}/{:.1} | CREDITS {}.{} CR | TICK {}",
                f32::from(nav.fuel_units) / 10.,
                f32::from(nav.fuel_capacity_units) / 10.,
                credits / 10,
                credits % 10,
                flight.tick
            ));
        }
        let mount = crate::flight_lesson::view_name(world.selected_laser_view());
        lines.push(world.selected_laser_snapshot().map_or_else(
            || format!("{mount} LASER MOUNT EMPTY"),
            |fit| format!("{mount} {} LASER", fit.weapon.label()),
        ));
        if let Some(work) = world.automatic_work_status() {
            lines.push(format!("AUTOMATIC WORK | {work}"));
        }
        if let Some(phase) = world.auto_docking_status() {
            lines.push(format!("AUTO DOCK | {phase} | N Cancel"));
        }
        if world
            .practice_snapshot()
            .is_some_and(|practice| practice.status == PracticeStatus::Active)
            && let Some(line) = practice_line(world)
        {
            lines.push(line);
        }
        if let Some(travel) = world.snapshot().navigation.and_then(|nav| nav.travel) {
            lines.push(format!(
                "JUMP COUNTDOWN: {:.1} SECONDS",
                travel.remaining_ticks as f32 / 60.0
            ));
        }
        if let Some(state) = world.xyzzy_snapshot().filter(|state| state.active) {
            lines.push(format!(
                "CLARKE | XYZZY | FUEL {}",
                if state.unlimited_fuel {
                    "UNLIMITED"
                } else {
                    "NORMAL"
                }
            ));
        }
        if let Some(emp) = crate::docked_screens::emp::status(world) {
            lines.push(emp);
        }
        if world.manual_scanner_target() {
            lines.push("MANUAL TARGET | F ASSIST".into());
        }
        if let Some(belt) = world.mining_belt_snapshot() {
            match crate::asteroid_render::hud_line(world.snapshot(), &belt, None) {
                Ok(Some(line)) | Err(line) => lines.push(line),
                Ok(None) => {}
            }
        }
        lines
    }

    fn append_flight_status(
        world: &World,
        snapshot: meridian_core::Snapshot,
        lines: &mut Vec<String>,
    ) {
        let credit = world.credits_tenths().unwrap_or(0);
        if let Some(navigation) = snapshot.navigation {
            lines.push(format!(
                "SPEED {:.1} | FUEL {:.1}/13.0 | CREDITS {}.{} CR | TICK {}",
                snapshot.speed,
                f32::from(navigation.fuel_units) / 10.0,
                credit / 10,
                credit % 10,
                snapshot.tick
            ));
            if let Some(travel) = navigation.travel {
                lines.push(format!(
                    "JUMP COUNTDOWN: {:.1} SECONDS",
                    travel.remaining_ticks as f32 / 60.0
                ));
            }
        }
        if let Some(mission) = world.mission_snapshot() {
            lines.push(format!(
                "FREIGHT HELD {} TONNES | COMPLETED {} | TRUSTED CLUE {}",
                mission.freight.held_tonnes,
                mission.freight.completed_jobs,
                if mission.freight.clue.is_some() {
                    "AWARDED"
                } else {
                    "NONE"
                }
            ));
            lines.push(match mission.contact {
                Some(npc) => format!("CONTACT: {}", npc.name()),
                None => "T: CONTACT THE CURRENT STATION CREW WHEN DOCKED".into(),
            });
        }
        if let Some(service) = world.service_snapshot() {
            let market = service
                .current_market
                .map(|quote| {
                    format!(
                        "BUY {}.{} / SELL {}.{} CR | STOCK {}",
                        quote.ask_tenths / 10,
                        quote.ask_tenths % 10,
                        quote.bid_tenths / 10,
                        quote.bid_tenths % 10,
                        quote.stock
                    )
                })
                .unwrap_or_else(|| "MARKET REQUIRES A SUPPORTED CURRENT BERTH".into());
            lines.push(format!(
                "FOOD {}T | HOLD {}/{}T | {market}",
                service.food_tonnes, service.used_tonnes, service.hold_capacity_tonnes
            ));
        }
        if snapshot.mode == FlightMode::Flight
            && snapshot.navigation.is_some_and(|nav| nav.travel.is_none())
            && let Some(laser) = world.selected_laser_snapshot()
            && let Some(resources) = world.flight_resources_snapshot()
        {
            lines.push(format!(
                "SPACE FIRE {} {} | ENERGY {}.{:02} | HEAT {}.{} | COOLDOWN {} TICKS",
                crate::flight_lesson::view_name(world.selected_laser_view()),
                laser.weapon.label(),
                resources.energy_hundredths / 100,
                resources.energy_hundredths % 100,
                resources.heat_fifths / 5,
                (resources.heat_fifths % 5) * 2,
                resources.cooldown_ticks
            ));
        }

        lines.push(CRITICAL_CONTROLS.into());
    }

    pub fn help_review(&self) -> Option<&'static str> {
        if self.pending_trade.is_some() {
            Some("Trade lesson review")
        } else if self.pending_defensive.is_some() {
            Some("Defensive flight review")
        } else if self.pending_flight.is_some() {
            Some("Flight lesson review")
        } else if self.pending_practice.is_some() {
            Some("Practice review")
        } else if self.pending.is_some() {
            Some("Freight review")
        } else {
            None
        }
    }

    pub(crate) fn hud_panel_open(&self) -> bool {
        self.help_review().is_some()
            || self.show_trade_lesson
            || self.defensive_details
            || self.show_flight_lesson
            || self.mission_details.is_some()
            || self.equipment_open
            || self.market_open
    }

    pub fn lines(&self, world: &World, active: bool, notice: Option<&str>) -> Vec<String> {
        let snapshot = world.snapshot();
        if !self.hud_panel_open() {
            return notice.into_iter().map(str::to_owned).collect();
        }
        let name = snapshot
            .navigation
            .map(|n| match n.system {
                SystemId::AVENOR => "AVENOR",
                SystemId::RENAS => "RENAS",
                SystemId::LARERIA => "LARERIA",
                SystemId::AELAVIA => "AELAVIA",
                _ => "UNKNOWN SYSTEM",
            })
            .unwrap_or("NO COMMANDER");
        let mode = match snapshot.mode {
            FlightMode::Docked => "DOCKED",
            FlightMode::Launching => "LAUNCHING",
            FlightMode::Flight => "FLIGHT",
        };
        let mut lines = vec![format!(
            "MERIDIAN | {name} | {mode} | {} | VIEW {}",
            if active {
                "RUNNING"
            } else {
                "PAUSED / UNFOCUSED"
            },
            crate::flight_lesson::view_name(world.flight_view())
        )];
        let review_line = self.review_line();
        lines.push(notice.map_or_else(|| crate::flight_lesson::line(world), str::to_string));
        if let Some(review) = self.pending_trade {
            lines.push(review_line);
            crate::trade_lesson::append_review(review, &mut lines);
            return lines;
        }
        if self.show_trade_lesson {
            let selected = snapshot
                .navigation
                .map(|nav| self.trade_destination_for(nav.system));
            crate::trade_lesson::append_details(
                world,
                self.selected_commodity,
                selected,
                &mut lines,
            );
            return lines;
        }
        if let Some(r) = self.pending_defensive {
            lines.push(crate::defensive_lesson::title(r.action()).into());
            append_paragraph(&mut lines, crate::defensive_lesson::terms(r.action()));
            lines.push("Enter confirms and saves | B goes back".into());
            return lines;
        }
        if self.defensive_details {
            lines.extend(crate::defensive_lesson::details(world));
            return lines;
        }
        if self.append_flight_lesson_panel(world, &mut lines) {
            return lines;
        }
        lines.push(review_line);
        lines.push(self.panel_controls().into());
        if let Some(selection) = self.pending_practice {
            let terms = practice_terms(selection);
            append_paragraph(&mut lines, terms);
            return lines;
        }
        if self.append_mission_panel(world, &mut lines) {
            return lines;
        }
        if self.equipment_open {
            if let Err(error) = crate::equipment::append_panel(world, &mut lines) {
                append_paragraph(&mut lines, &error);
            }
            return lines;
        }
        if self.market_open {
            if let Err(error) =
                crate::market::append_panel(world, self.selected_commodity, &mut lines)
            {
                append_paragraph(&mut lines, &error);
            }
            return lines;
        }
        for (serial, operation) in world.held_repair_units() {
            let state = if operation.is_some() {
                "relay restored | return to Cedamar"
            } else {
                "open relay | Celalen workshop"
            };
            lines.push(format!("Repair loan {serial} | 2 t | {state}"));
        }
        if let Some(units) = world.held_relief_materials() {
            lines.push("Field relief | four original one-tonne materials".to_owned());
            lines.push(format!(
                "{:016x}  {:016x}  {:016x}  {:016x}",
                units[0], units[1], units[2], units[3]
            ));
        }
        if let Some(
            meridian_core::station::remote_utility::ResidentLocation::UnobservedAfterStationLoss(_),
        ) = world
            .remote_utility_resident()
            .map(|person| person.location)
        {
            lines.push("Dhole Haven lost | resident engineer unaccounted for".to_owned());
            if world.held_relief_materials().is_some() {
                lines.push("Return the four original materials at Avenor".to_owned());
            }
        }
        if let Some((serial, ticks)) = world.oldest_seed_lot() {
            lines.push(format!(
                "Seed lot {serial} | Oren Hale, Cedamar | {} seconds remaining",
                ticks.div_ceil(60)
            ));
        }
        if let Some((serial, ticks)) = world.oldest_clinic_sample() {
            lines.push(format!(
                "Clinic sample {serial} | Celalen main orbital | {} seconds remaining",
                ticks.div_ceil(60)
            ));
        }
        append_missile_panel(world, snapshot.mode, &mut lines);
        if let Some(line) = practice_line(world) {
            lines.push(line);
        }
        Self::append_flight_status(world, snapshot, &mut lines);
        lines
    }
}

const CRITICAL_CONTROLS: &str = "H / ? HELP";

fn append_missile_panel(world: &World, mode: FlightMode, lines: &mut Vec<String>) {
    if let Some(missiles) = world.missile_snapshot() {
        let remaining = world
            .missile_rounds()
            .map_or(0, |rounds| rounds.iter().flatten().count());
        let pending = world
            .missile_projectiles()
            .filter(|p| p.ended.is_none())
            .count();
        let lock = missiles.npc_lock.map_or_else(
            || {
                missiles.lock.map_or_else(
                    || "NONE".into(),
                    |id| format!("BEACON {}", id.ordinal() + 1),
                )
            },
            |id| format!("SHIP {}", id.serial()),
        );
        if mode == FlightMode::Flight {
            lines.push(format!(
                "MISSILES {remaining}/9 | {} | LOCK {lock} | IN FLIGHT {pending} | COOLDOWN {}",
                if missiles.armed { "ARMED" } else { "SAFE" },
                missiles.cooldown_ticks
            ));
        }
    }
}

fn practice_terms(selection: PracticeSelection) -> &'static str {
    match selection {
        PracticeSelection::Consent(_) => {
            "Hit the three uncrewed beacons with the fitted front Pulse Laser. Stop firing for three uninterrupted seconds in flight, then dock at Avenor and review reception with Shift+4. No fee or cash reward."
        }
        PracticeSelection::Reception(_) => {
            "Confirm reception at the Avenor main berth. The first Safe Gunnery Family Trace stays recorded once. No cash reward."
        }
        PracticeSelection::Closure(review) => match review.outcome() {
            PracticeOutcome::Failed => {
                "Close this failed attempt. Its ordinary hit and all weapon history stay recorded. No reward, refund or ammunition refill. Shift+3 can review a fresh attempt after closure. B cancels."
            }
            _ => {
                "Abandon this incomplete attempt. Its history stays recorded. No reward, refund or ammunition refill. Shift+3 can review a fresh attempt after closure. B cancels."
            }
        },
    }
}

fn practice_line(world: &World) -> Option<String> {
    let snapshot = world.snapshot();
    let practice = world.practice_snapshot()?;
    let reception = world.practice_reception_snapshot();
    let ledger = world.practice_ledger_snapshot();
    let outcome = ledger
        .as_ref()
        .and_then(|l| l.attempts.last())
        .and_then(|a| a.outcome);
    let line = if let Some(outcome) = outcome {
        let result = match outcome {
            PracticeOutcome::Complete => "COMPLETE",
            PracticeOutcome::Failed => "FAILED",
            PracticeOutcome::Abandoned => "ABANDONED",
        };
        let next = if world.review_practice(snapshot.tick).is_ok() {
            "Shift+3 REVIEW NEW ATTEMPT"
        } else {
            "NEW REVIEW REQUIRES AVAILABLE AVENOR OFFER"
        };
        format!("PRACTICE {result} | {next}")
    } else {
        let close = if world.review_practice_closure(snapshot.tick).is_ok() {
            " | Shift+5 REVIEW CLOSURE"
        } else {
            ""
        };
        let state = match practice.status {
            PracticeStatus::Unaccepted => {
                if world.review_practice(snapshot.tick).is_ok() {
                    "Shift+3 REVIEW AVENOR PRACTICE".into()
                } else {
                    "PRACTICE REVIEW REQUIRES AVENOR BERTH".into()
                }
            }
            PracticeStatus::Consented => "PRACTICE ACCEPTED | L LAUNCH".into(),
            PracticeStatus::Failed => "PRACTICE FAILED | ORDINARY TARGET HIT".into(),
            PracticeStatus::Active if practice.first_hits < 3 => {
                format!(
                    "PRACTICE BEACONS HIT {}/3 | SPACE FIRE",
                    practice.first_hits
                )
            }
            PracticeStatus::Active => match reception {
                Some(state) if state.ready => "CEASEFIRE COMPLETE | DOCK AT AVENOR".into(),
                Some(state) => format!(
                    "CEASEFIRE {:.2} / {:.2} SEC | KEEP SPACE RELEASED",
                    f32::from(state.quiet_ticks) / 60.0,
                    f32::from(PRACTICE_QUIET_TICKS) / 60.0,
                ),
                _ => "PRACTICE IN PROGRESS".into(),
            },
            PracticeStatus::Retired => {
                if world.review_practice_reception(snapshot.tick).is_ok() {
                    "Shift+4 REVIEW PRACTICE RECEPTION".into()
                } else if reception.is_some_and(|state| state.ready) {
                    "DOCK AT AVENOR FOR PRACTICE RECEPTION".into()
                } else {
                    format!("RANGE CLOSED | BEACONS HIT {}/3", practice.first_hits)
                }
            }
        };
        format!("{state}{close}")
    };
    Some(line)
}

fn default_trade_destination(origin: SystemId) -> SystemId {
    if origin == SystemId::RENAS {
        SystemId::AVENOR
    } else {
        SystemId::RENAS
    }
}

/// Original fixed dialogue is word-wrapped before the renderer's column bound.
pub(crate) fn append_paragraph(lines: &mut Vec<String>, paragraph: &str) {
    let mut line = String::new();
    for word in paragraph.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > crate::hud::MAX_COLUMNS {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
}

fn cycle_npc_missile_lock(
    world: &mut World,
    current: Option<meridian_core::traffic::NpcId>,
    tick: u64,
) -> Result<String, String> {
    use meridian_core::traffic::NpcPhase;
    let contacts: Vec<_> = world
        .traffic_snapshot()
        .into_iter()
        .flat_map(|s| s.actors)
        .filter(|a| !matches!(a.phase, NpcPhase::Complete | NpcPhase::Destroyed))
        .map(|a| a.id)
        .collect();
    let next = match current.and_then(|id| contacts.iter().position(|c| *c == id)) {
        Some(index) => contacts.get(index + 1).copied(),
        None => Some(*contacts.first().ok_or("No live ship contacts to lock")?),
    };
    world
        .request_npc_missile_lock(next, tick)
        .map_err(|e| e.to_string())?;
    Ok(next.map_or_else(
        || "Missile lock cleared".into(),
        |id| format!("Missile locked on ship {}", id.serial()),
    ))
}

fn missile_command(world: &mut World, action: Action) -> Result<String, String> {
    let state = world
        .missile_snapshot()
        .ok_or("An owned commander is required")?;
    let tick = world.snapshot().tick;
    match action {
        Action::CycleMissileLock => {
            if world.practice_snapshot().and_then(|p| p.beacons).is_none() {
                return cycle_npc_missile_lock(world, state.npc_lock, tick);
            }
            let beacons = world
                .practice_snapshot()
                .and_then(|p| p.beacons)
                .ok_or("No active practice beacons to lock")?;
            let next = match state
                .lock
                .and_then(|id| beacons.iter().position(|b| b.id == id))
            {
                Some(index) => beacons.get(index + 1).map(|b| b.id),
                None => Some(beacons[0].id),
            };
            world
                .request_missile_lock(next, tick)
                .map_err(|e| e.to_string())?;
            Ok(next.map_or_else(
                || "Missile lock cleared".into(),
                |id| format!("Missile locked on beacon {}", id.ordinal() + 1),
            ))
        }
        Action::ToggleMissileArm => {
            world
                .request_missile_arm(!state.armed, tick)
                .map_err(|e| e.to_string())?;
            Ok(if state.armed {
                "Missile safe"
            } else {
                "Missile armed"
            }
            .into())
        }
        Action::FireMissile => {
            world
                .request_fire_missile(tick)
                .map_err(|e| e.to_string())?;
            Ok("Missile launched; Ctrl+S saves the owned round and projectile state".into())
        }
        Action::ClearMissile => {
            world
                .request_missile_arm(false, tick)
                .map_err(|e| e.to_string())?;
            world
                .request_missile_lock(None, tick)
                .map_err(|e| e.to_string())?;
            Ok("Missile safe and lock cleared".into())
        }
        _ => Err("Unsupported missile control".into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn closure_review_history_and_fresh_consent_are_visible_without_reopening_old_attempt() {
        let mut world = World::new_commander(992).unwrap_or_else(|e| panic!("{e}"));
        let mut session = Session::from_world(&world);
        let review = world.review_practice(0).unwrap_or_else(|e| panic!("{e}"));
        world
            .prepare_practice_confirmation(review, 0)
            .unwrap_or_else(|e| panic!("{e}"))
            .commit();
        assert!(session.lines(&world, true, None).is_empty());
        let original = world
            .practice_ledger_snapshot()
            .and_then(|ledger| ledger.active)
            .unwrap_or_else(|| panic!("missing consented attempt"));
        session
            .command(&mut world, Action::ReviewPracticeClosure)
            .unwrap_or_else(|e| panic!("{e}"));
        let panel = session.lines(&world, true, None).join(" ");
        for term in [
            "CLOSE PRACTICE ATTEMPT",
            "ENTER CONFIRMS AND SAVES",
            "B CANCELS",
            "Abandon",
            "No reward, refund",
            "ammunition refill",
        ] {
            assert!(panel.contains(term), "Missing closure term: {term}");
        }
        session
            .command(&mut world, Action::Back)
            .unwrap_or_else(|e| panic!("{e}"));
        let review = world
            .review_practice_closure(0)
            .unwrap_or_else(|e| panic!("{e}"));
        world
            .prepare_practice_closure(review, 0)
            .unwrap_or_else(|e| panic!("{e}"))
            .commit();
        assert!(session.lines(&world, true, None).is_empty());
        let closed = world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("missing practice history"));
        assert_eq!(closed.active, None);
        assert_eq!(closed.attempts.len(), 1);
        assert_eq!(closed.attempts[0].id, original);
        assert_eq!(closed.attempts[0].outcome, Some(PracticeOutcome::Abandoned));
        assert_eq!(closed.trace, None);
        session
            .command(&mut world, Action::MissionDetails)
            .unwrap_or_else(|e| panic!("{e}"));
        let history = session.lines(&world, true, None).join("\n");
        assert!(history.contains("ABANDONED 1"));
        assert!(history.contains("TRACE NOT YET RECORDED"));
        session
            .command(&mut world, Action::ReviewPractice)
            .unwrap_or_else(|e| panic!("{e}"));
        let fresh_review = session.lines(&world, true, None).join(" ");
        assert!(fresh_review.contains("PRACTICE REVIEW | ENTER CONFIRMS AND SAVES | B CANCELS"));
        assert!(fresh_review.contains("Hit the three uncrewed beacons"));
        let Some(PracticeSelection::Consent(review)) = session.pending_practice.take() else {
            panic!("fresh practice consent review missing");
        };
        world
            .prepare_practice_confirmation(review, 0)
            .unwrap_or_else(|e| panic!("{e}"))
            .commit();
        assert_eq!(
            world.practice_snapshot().map(|practice| practice.status),
            Some(PracticeStatus::Consented)
        );
        let fresh = world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("missing new attempt"));
        assert_eq!(fresh.attempts.len(), 2);
        assert_eq!(fresh.attempts[0], closed.attempts[0]);
        assert_eq!(fresh.active, Some(fresh.attempts[1].id));
        assert_ne!(fresh.active, Some(original));
        assert!(
            session
                .command(&mut world, Action::ReviewPracticeReception)
                .is_err()
        );
        assert!(session.lines(&world, true, None).is_empty());
    }

    #[test]
    fn ordinary_flight_only_draws_current_alerts_even_when_unfocused() {
        let mut world = World::new_commander(84801).unwrap_or_else(|e| panic!("{e}"));
        world.request_launch(0).unwrap_or_else(|e| panic!("{e}"));
        world
            .step(meridian_core::FlightInput::default())
            .unwrap_or_else(|e| panic!("{e}"));
        let ui = Session::default();
        let before = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        let lines = ui.lines(&world, true, Some("ENTRY REFUSED: SLOW DOWN"));
        assert_eq!(lines, ["ENTRY REFUSED: SLOW DOWN"]);
        for active in [true, false] {
            assert!(ui.lines(&world, active, None).is_empty());
        }
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
    }
    #[test]
    fn missile_controls_cycle_actual_locks_consume_a_round_and_continue_state() {
        fn assert_visible(session: &Session, world: &World) {
            assert!(session.lines(world, true, None).is_empty());
            let panel = crate::help::Panel::flight_status(world, None, Default::default());
            assert!(
                panel
                    .lines
                    .iter()
                    .any(|line| line.contains("PRACTICE BEACONS"))
            );
            let cockpit = crate::hud::cockpit::Cockpit::capture(world, world.snapshot())
                .unwrap_or_else(|e| panic!("{e}"));
            let state = world
                .missile_snapshot()
                .unwrap_or_else(|| panic!("missile status"));
            assert_eq!(cockpit.armed, state.armed);
            assert_eq!(
                cockpit.locked,
                state.lock.is_some() || state.npc_lock.is_some()
            );
            assert_eq!(
                cockpit.missiles,
                world
                    .missile_rounds()
                    .unwrap_or_else(|| panic!("missile rack"))
                    .iter()
                    .flatten()
                    .count()
            );
        }
        let mut world = World::new_commander(991).unwrap_or_else(|error| panic!("{error}"));
        let review = world
            .review_practice(0)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .prepare_practice_confirmation(review, 0)
            .unwrap_or_else(|error| panic!("{error}"))
            .commit();
        world
            .request_launch(0)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .step(meridian_core::FlightInput::default())
            .unwrap_or_else(|error| panic!("{error}"));
        let mut session = Session::from_world(&world);
        assert_visible(&session, &world);
        let before = world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("Expected missile_snapshot"));
        let beacons = world
            .practice_snapshot()
            .unwrap_or_else(|| panic!("Expected practice_snapshot"))
            .beacons
            .unwrap_or_else(|| panic!("Expected beacons"));
        for expected in [
            Some(beacons[0].id),
            Some(beacons[1].id),
            Some(beacons[2].id),
            None,
        ] {
            session
                .command(&mut world, Action::CycleMissileLock)
                .unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(
                world
                    .missile_snapshot()
                    .unwrap_or_else(|| panic!("Expected missile_snapshot"))
                    .lock,
                expected
            );
        }
        session
            .command(&mut world, Action::CycleMissileLock)
            .unwrap_or_else(|error| panic!("{error}"));
        session
            .command(&mut world, Action::ToggleMissileArm)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(world.save_bytes().is_ok());
        assert_visible(&session, &world);
        session
            .command(&mut world, Action::ClearMissile)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(world.save_bytes().is_ok());
        session
            .command(&mut world, Action::CycleMissileLock)
            .unwrap_or_else(|error| panic!("{error}"));
        session
            .command(&mut world, Action::ToggleMissileArm)
            .unwrap_or_else(|error| panic!("{error}"));
        session
            .command(&mut world, Action::FireMissile)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_visible(&session, &world);
        let after = world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("Expected missile_snapshot"));
        assert_eq!(after.rounds[2], None);
        assert_eq!(after.rounds[..2], before.rounds[..2]);
        let projectile = after
            .projectiles
            .into_iter()
            .flatten()
            .next()
            .unwrap_or_else(|| panic!("Expected next"));
        assert_eq!(
            projectile.origin.item,
            before.rounds[2]
                .unwrap_or_else(|| panic!("Expected rounds[2]"))
                .item
        );
        assert_eq!(
            projectile.target,
            meridian_core::MissileTarget::Practice(beacons[0].id)
        );
        assert_visible(&session, &world);
        session
            .command(&mut world, Action::ClearMissile)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(world.save_bytes().is_ok());
        let bytes = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
        let continued = World::from_save_bytes(&bytes).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(continued.missile_snapshot(), world.missile_snapshot());
        assert_eq!(continued.practice_snapshot(), world.practice_snapshot());
        assert_eq!(continued.combat_snapshot(), world.combat_snapshot());
        let snapshot = world.missile_snapshot();
        world
            .request_pause(true, world.snapshot().tick)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(session.command(&mut world, Action::FireMissile).is_err());
        assert_eq!(world.missile_snapshot(), snapshot);
    }

    use super::*;
    fn world() -> World {
        World::new_commander(7001).unwrap_or_else(|e| panic!("{e}"))
    }
    #[test]
    fn ui_requires_actual_contact_and_explicit_fresh_confirmation() {
        let mut world = world();
        let mut ui = Session::default();
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        assert!(ui.command(&mut world, Action::Review).is_err());
        assert!(ui.command(&mut world, Action::Contact).is_ok());
        assert!(ui.command(&mut world, Action::Review).is_ok());
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(0)
        );
        assert!(ui.command(&mut world, Action::Back).is_ok());
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        assert!(ui.command(&mut world, Action::Review).is_ok());
        assert!(ui.command(&mut world, Action::Confirm).is_ok());
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(8)
        );
        assert_eq!(world.credits_tenths(), Some(7200));
        assert!(ui.command(&mut world, Action::Confirm).is_err());
    }
    #[test]
    fn focus_pause_invalidates_selection_and_rendering_is_read_only() {
        let mut world = world();
        let mut ui = Session::default();
        ui.command(&mut world, Action::Contact)
            .unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::Review)
            .unwrap_or_else(|e| panic!("{e}"));
        ui.invalidate();
        world
            .request_pause(true, world.snapshot().tick)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        let before = (
            world.snapshot(),
            world.mission_snapshot(),
            world.credits_tenths(),
        );
        assert!(ui.lines(&world, false, None).is_empty());
        assert!(ui.help_review().is_none());
        let help = crate::help::Panel::docked(ui.help_review());
        assert_eq!(help.title, "Station controls");
        assert!(help.lines.iter().any(|line| line.contains("P Pause")));
        assert_eq!(
            before,
            (
                world.snapshot(),
                world.mission_snapshot(),
                world.credits_tenths()
            )
        );
    }
    fn arrive_with_identified_freight() -> (World, Session) {
        use meridian_core::FlightInput;
        use meridian_core::navigation::{BASIC_SPOOL_TICKS, DockOrigin};
        let mut world = world();
        let mut ui = Session::default();
        for action in [
            Action::Contact,
            Action::Review,
            Action::Confirm,
            Action::Launch,
        ] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        world
            .step(FlightInput::default())
            .unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::Jump)
            .unwrap_or_else(|e| panic!("{e}"));
        for _ in 0..BASIC_SPOOL_TICKS {
            world
                .step(FlightInput::default())
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            world.snapshot().navigation.map(|n| n.system),
            Some(SystemId::RENAS)
        );
        assert!(world.station_contacts().is_empty());
        assert!(ui.command(&mut world, Action::Contact).is_err());
        for _ in 0..9000 {
            let before = world.snapshot();
            if before.mode == FlightMode::Docked {
                break;
            }
            let target_speed = if before.position[2] > 2500.0 {
                34.3
            } else {
                4.0
            };
            world
                .step(FlightInput {
                    throttle: ((target_speed - before.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
                    ..FlightInput::default()
                })
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            world.current_dock_context().map(|d| d.origin()),
            Some(DockOrigin::PhysicalEntry)
        );
        ui.command(&mut world, Action::Contact)
            .unwrap_or_else(|e| panic!("{e}"));
        (world, ui)
    }

    #[test]
    fn freight_refused_save_keeps_review_and_custody_until_one_successful_retry() {
        let (mut world, mut ui) = arrive_with_identified_freight();
        ui.command(&mut world, Action::ReviewAll)
            .unwrap_or_else(|e| panic!("{e}"));
        let before = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        let refused = ui.confirm_freight(&mut world, |_| Err::<(), _>("disk full"));
        assert!(matches!(refused, Err(reason) if reason.contains("disk full")));
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
        assert!(ui.job.is_some());
        let Some((_, bytes)) = ui
            .confirm_freight(&mut world, |bytes| Ok::<_, String>(bytes.to_vec()))
            .unwrap_or_else(|e| panic!("{e}"))
        else {
            panic!("lost review")
        };
        assert!(ui.job.is_none());
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), bytes);
        let reopened = World::from_save_bytes(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(reopened.credits_tenths(), Some(14500));
        assert!(
            reopened
                .mission_snapshot()
                .is_some_and(|m| m.freight.clue.is_some() && m.freight.held_tonnes == 0)
        );
        assert!(matches!(
            ui.confirm_freight(&mut world, |_| -> Result<(), String> {
                panic!("second payment")
            }),
            Ok(None)
        ));
    }

    #[test]
    fn stale_freight_review_cannot_publish_after_pause() {
        let mut world = world();
        let mut ui = Session::default();
        for action in [Action::Contact, Action::Review] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        for paused in [true, false] {
            world
                .request_pause(paused, world.snapshot().tick)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(
            ui.confirm_freight(&mut world, |_| -> Result<(), String> {
                panic!("stale review written")
            })
            .is_err()
        );
        assert!(world.active_freight_job().is_none());
    }

    #[test]
    fn actual_desktop_commands_deliver_eight_units_after_public_flight_and_entry() {
        let (mut world, mut ui) = arrive_with_identified_freight();
        for index in 0..8 {
            ui.command(&mut world, Action::Review)
                .unwrap_or_else(|e| panic!("{e}"));
            ui.command(&mut world, Action::Confirm)
                .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(
                world.mission_snapshot().map(|m| m.freight.held_tonnes),
                Some(7 - index)
            );
            assert_eq!(
                world.credits_tenths(),
                Some(if index == 7 { 14500 } else { 7200 })
            );
        }
        assert!(
            world
                .mission_snapshot()
                .and_then(|m| m.freight.clue)
                .is_some()
        );
        assert!(ui.command(&mut world, Action::Review).is_err());
        assert_eq!(world.credits_tenths(), Some(14500));
        assert!(ui.command(&mut world, Action::Refuel).is_ok());
        assert_eq!(world.credits_tenths(), Some(14432));
        assert_eq!(world.snapshot().navigation.map(|n| n.fuel_units), Some(130));
    }
    #[test]
    fn narrow_height_keeps_current_review_refusal_and_action_keys_first() {
        let mut world = world();
        let mut ui = Session::default();
        ui.command(&mut world, Action::Contact)
            .unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::Review)
            .unwrap_or_else(|e| panic!("{e}"));
        let lines = ui.lines(&world, false, Some("ENTRY REFUSED: SLOW DOWN"));
        let count = crate::hud::line_budget(1280, 100);
        let visible = &lines[..count];
        assert_eq!(count, 4);
        assert!(visible[1].contains("ENTRY REFUSED"));
        assert!(visible[2].contains("REVIEW: ACCEPT EIGHT"));
        assert!(visible[3].contains("ENTER CONFIRM"));
        assert!(lines.len() <= crate::hud::line_budget(640, 360));
    }
    #[test]
    fn ordinary_food_ui_changes_the_real_shared_wallet_hold_and_stock() {
        let mut world = world();
        let mut ui = Session::default();
        let initial = (world.service_snapshot(), world.credits_tenths());
        assert!(ui.command(&mut world, Action::SellSelected).is_err());
        assert_eq!(initial, (world.service_snapshot(), world.credits_tenths()));
        ui.command(&mut world, Action::BuySelected)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(world.credits_tenths(), Some(6974));
        assert_eq!(
            world.service_snapshot().map(|s| (
                s.food_tonnes,
                s.used_tonnes,
                s.current_market.map(|m| m.stock)
            )),
            Some((1, 1, Some(127)))
        );
        for action in [Action::Contact, Action::Review, Action::Confirm] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(ui.command(&mut world, Action::Review).is_err());
        ui.command(&mut world, Action::BuySelected)
            .unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::SellSelected)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(world.credits_tenths(), Some(6956));
        assert_eq!(
            world
                .service_snapshot()
                .map(|s| (s.food_tonnes, s.used_tonnes)),
            Some((1, 9))
        );
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(8)
        );
        assert!(ui.lines(&world, true, None).len() <= crate::hud::line_budget(640, 360));
    }
    #[test]
    fn equipment_panel_is_read_only_and_cannot_confirm_a_hidden_freight_offer() {
        let mut world = world();
        let mut ui = Session::default();
        for action in [Action::Contact, Action::Review] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let saved = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::ToggleEquipment)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        let lines = ui.lines(&world, true, None);
        assert!(lines.iter().any(|line| line.contains("LARGE CARGO BAY")));
        assert!(lines.iter().any(|line| line.contains("2800.0 CR")));
        assert!(lines.iter().any(|line| line.contains("HOLD 0/92T")));
        assert!(lines.len() <= crate::hud::line_budget(640, 360));
        assert!(
            lines
                .iter()
                .all(|line| line.len() <= crate::hud::MAX_COLUMNS)
        );
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), saved);
        ui.command(&mut world, Action::ToggleMarket)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!ui.equipment_open);
        assert!(ui.market_open);
        assert!(ui.command(&mut world, Action::PurchaseCargoBay).is_err());
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), saved);
    }

    #[test]
    fn equipment_keys_require_open_panel_and_refusals_preserve_the_commander() {
        let mut world = world();
        let mut ui = Session::default();
        let saved = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        for action in [
            Action::PurchaseCargoBay,
            Action::FitCargoBay,
            Action::UnfitCargoBay,
        ] {
            assert!(ui.command(&mut world, action).is_err());
        }
        ui.command(&mut world, Action::ToggleEquipment)
            .unwrap_or_else(|e| panic!("{e}"));
        let refusal = ui
            .command(&mut world, Action::PurchaseCargoBay)
            .err()
            .unwrap_or_else(|| panic!("720 CR cannot fund a 2800 CR purchase"));
        assert!(refusal.contains("InsufficientFunds"));
        assert!(ui.command(&mut world, Action::FitCargoBay).is_err());
        assert!(ui.command(&mut world, Action::UnfitCargoBay).is_err());
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), saved);
        let cold = World::from_save_bytes(&saved).unwrap_or_else(|e| panic!("{e}"));
        let restored = Session::from_world(&cold);
        assert!(!restored.equipment_open);
    }

    #[test]
    fn market_selection_reaches_every_original_row_without_mutating_world() {
        let mut world = world();
        let mut ui = Session::default();
        let saved = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::ToggleMarket)
            .unwrap_or_else(|e| panic!("{e}"));
        let expected = [0, 11, 6, 3, 16, 9, 8, 10, 2, 7, 12, 13, 15, 14, 1, 4, 5];
        for index in expected {
            assert_eq!(ui.selected_commodity.index(), index);
            let lines = ui.lines(&world, true, None);
            assert!(lines[3].contains("G BUY 1 UNIT"));
            assert!(
                lines[5].contains(
                    ui.selected_commodity
                        .definition()
                        .unwrap_or_else(|e| panic!("{e:?}"))
                        .name
                )
            );
            assert!(lines.len() <= crate::hud::line_budget(640, 360));
            assert!(lines.iter().all(|l| l.len() <= crate::hud::MAX_COLUMNS));
            ui.command(&mut world, Action::NextCommodity)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(ui.selected_commodity, CommodityId::Food);
        ui.command(&mut world, Action::PreviousCommodity)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ui.selected_commodity, CommodityId::Luxuries);
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), saved);
    }

    #[test]
    fn selected_gold_trade_uses_native_kilograms_and_actual_wallet_and_stock() {
        let mut world = world();
        let mut ui = Session::default();
        for _ in 0..11 {
            ui.command(&mut world, Action::NextCommodity)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(ui.selected_commodity, CommodityId::Gold);
        ui.command(&mut world, Action::BuySelected)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(world.credits_tenths(), Some(2855));
        assert_eq!(world.commodity_quantity(CommodityId::Gold), Some(1));
        assert_eq!(
            world.commodity_quote(CommodityId::Gold).map(|q| q.stock),
            Some(46)
        );
        assert_eq!(world.service_snapshot().map(|s| s.used_tonnes), Some(0));
        let lines = ui.lines(&world, true, None).join(" ");
        assert!(lines.contains("HELD 1 kg | RESERVED 0 kg"));
        ui.command(&mut world, Action::SellSelected)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(world.credits_tenths(), Some(6864));
        assert_eq!(world.commodity_quantity(CommodityId::Gold), Some(0));
        assert_eq!(
            world.commodity_quote(CommodityId::Gold).map(|q| q.stock),
            Some(47)
        );
    }

    #[test]
    fn market_cancels_hidden_freight_reviews_and_refuses_trades_without_berth() {
        let mut world = world();
        let mut ui = Session::default();
        for action in [Action::Contact, Action::Review, Action::ToggleMarket] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(0)
        );
        ui.command(&mut world, Action::Launch)
            .unwrap_or_else(|e| panic!("{e}"));
        let saved = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::BuySelected).is_err());
        assert!(
            ui.lines(&world, true, None)
                .iter()
                .any(|l| l.contains("BERTH REQUIRED"))
        );
        assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), saved);
    }

    #[test]
    fn receive_all_requires_review_and_settles_the_real_job_once() {
        let (mut world, mut ui) = arrive_with_identified_freight();
        ui.command(&mut world, Action::ReviewAll)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(8)
        );
        assert_eq!(world.credits_tenths(), Some(7200));
        assert!(ui.lines(&world, true, None)[2].contains("RECEIVE ALL 8"));
        ui.command(&mut world, Action::Back)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        ui.command(&mut world, Action::ReviewAll)
            .unwrap_or_else(|e| panic!("{e}"));
        ui.command(&mut world, Action::Confirm)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(0)
        );
        assert_eq!(world.credits_tenths(), Some(14500));
        assert!(
            world
                .mission_snapshot()
                .and_then(|m| m.freight.clue)
                .is_some()
        );
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        assert!(ui.command(&mut world, Action::ReviewAll).is_err());
        assert_eq!(world.credits_tenths(), Some(14500));
    }

    #[test]
    fn abandonment_is_an_explicit_cancellable_review_and_never_restocks() {
        let mut world = world();
        let mut ui = Session::default();
        for action in [Action::ReviewAll, Action::ReviewAbandonment] {
            assert!(ui.command(&mut world, action).is_err());
        }
        ui.command(&mut world, Action::Contact)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::ReviewAll).is_err());
        assert!(ui.command(&mut world, Action::ReviewAbandonment).is_err());
        for index in 0..2 {
            for action in [Action::Review, Action::Confirm, Action::ReviewAbandonment] {
                ui.command(&mut world, action)
                    .unwrap_or_else(|e| panic!("{e}"));
            }
            assert_eq!(
                world.mission_snapshot().map(|m| m.freight.held_tonnes),
                Some(8)
            );
            assert!(ui.lines(&world, true, None)[2].contains("ABANDON FREIGHT"));
            ui.command(&mut world, Action::Back)
                .unwrap_or_else(|e| panic!("{e}"));
            assert!(ui.command(&mut world, Action::Confirm).is_err());
            ui.command(&mut world, Action::ReviewAbandonment)
                .unwrap_or_else(|e| panic!("{e}"));
            ui.command(&mut world, Action::Confirm)
                .unwrap_or_else(|e| panic!("{e}"));
            assert!(ui.job.is_none());
            assert_eq!(
                world.mission_snapshot().map(|m| m.freight.held_tonnes),
                Some(0)
            );
            assert_eq!(world.credits_tenths(), Some(7200));
            assert!(
                world
                    .mission_snapshot()
                    .and_then(|m| m.freight.clue)
                    .is_none()
            );
            if index == 1 {
                let saved = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
                world = World::from_save_bytes(&saved).unwrap_or_else(|e| panic!("{e}"));
                ui = Session::from_world(&world);
                ui.command(&mut world, Action::Contact)
                    .unwrap_or_else(|e| panic!("{e}"));
                assert!(ui.command(&mut world, Action::Review).is_err());
            }
        }
    }
    #[test]
    fn original_terms_fit_the_review_and_details_cannot_confirm_a_hidden_review() {
        let mut world = world();
        let mut ui = Session::default();
        for action in [Action::Contact, Action::Review] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let before = (
            world.snapshot(),
            world.mission_snapshot(),
            world.credits_tenths(),
        );
        let lines = ui.lines(&world, true, None);
        assert!(lines.len() <= crate::hud::line_budget(640, 360));
        assert!(
            lines
                .iter()
                .all(|line| line.len() <= crate::hud::MAX_COLUMNS)
        );
        let terms = lines[4..].join(" ");
        assert!(terms.contains(presentation::OFFER_BRIEFING));
        assert!(terms.contains(presentation::IDENTITY_NOTICE));
        assert_eq!(
            before,
            (
                world.snapshot(),
                world.mission_snapshot(),
                world.credits_tenths()
            )
        );
        ui.command(&mut world, Action::MissionDetails)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ui.command(&mut world, Action::Confirm).is_err());
        assert_eq!(
            world.mission_snapshot().map(|m| m.freight.held_tonnes),
            Some(0)
        );
        for action in [Action::Review, Action::Confirm, Action::MissionDetails] {
            ui.command(&mut world, action)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let details = ui.lines(&world, true, None);
        assert!(details.len() <= crate::hud::line_budget(640, 360));
        assert!(
            details
                .iter()
                .all(|line| line.len() <= crate::hud::MAX_COLUMNS)
        );
        assert!(
            details[4..]
                .join(" ")
                .contains(presentation::ACCEPTED_JOURNAL)
        );
    }
}

#[cfg(test)]
#[path = "session/npc_tests.rs"]
mod npc_tests;
