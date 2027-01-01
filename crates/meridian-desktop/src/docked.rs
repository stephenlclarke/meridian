//! Host menu state is ephemeral. Only Profile's prepared commands can change the game.
mod bonded;
mod dispatch;
use crate::{
    authored_hull::AuthoredHulls, docked_screens as ui, profile::Profile, session::Action,
};
use meridian_core::{
    AmmunitionAction, FlightView, ModuleAction, ModuleKind, ModuleSlot, PassageStatus,
    PassengerAction, World, equipment,
    navigation::{DockContext, SystemId},
    station_services::{self, CommodityId},
};
use std::sync::Arc;

use meridian_core::navigation::CHART_DESTINATIONS;
pub const BINDINGS: &[ui::BindingHint<'static>] = &[
    ui::BindingHint {
        key: ui::Key::QuantityLess,
        label: "Left -1",
    },
    ui::BindingHint {
        key: ui::Key::QuantityMore,
        label: "Right +1",
    },
    ui::BindingHint {
        key: ui::Key::QuantityLessTen,
        label: "Shift+Left -10",
    },
    ui::BindingHint {
        key: ui::Key::QuantityMoreTen,
        label: "Shift+Right +10",
    },
    ui::BindingHint {
        key: ui::Key::Previous,
        label: "Up",
    },
    ui::BindingHint {
        key: ui::Key::Next,
        label: "Down",
    },
    ui::BindingHint {
        key: ui::Key::NextTab,
        label: "Tab",
    },
    ui::BindingHint {
        key: ui::Key::PreviousTab,
        label: "Shift+Tab",
    },
    ui::BindingHint {
        key: ui::Key::PreviousBody,
        label: "M",
    },
    ui::BindingHint {
        key: ui::Key::NextBody,
        label: "N",
    },
    ui::BindingHint {
        key: ui::Key::BodyRoute,
        label: "T",
    },
    ui::BindingHint {
        key: ui::Key::Confirm,
        label: "Enter",
    },
    ui::BindingHint {
        key: ui::Key::Back,
        label: "Esc",
    },
    ui::BindingHint {
        key: ui::Key::Buy,
        label: "G",
    },
    ui::BindingHint {
        key: ui::Key::Sell,
        label: "Shift+G",
    },
    ui::BindingHint {
        key: ui::Key::Refuel,
        label: "F",
    },
    ui::BindingHint {
        key: ui::Key::Fit,
        label: "Y",
    },
    ui::BindingHint {
        key: ui::Key::Store,
        label: "U",
    },
    ui::BindingHint {
        key: ui::Key::Search,
        label: "/",
    },
    ui::BindingHint {
        key: ui::Key::Route,
        label: "R",
    },
    ui::BindingHint {
        key: ui::Key::NextSlot,
        label: "]",
    },
    ui::BindingHint {
        key: ui::Key::PreviousSlot,
        label: "[",
    },
];

fn paused(world: &World) -> bool {
    world.mission_snapshot().is_some_and(|m| m.paused)
}
fn hull(world: &World) -> Result<&'static str, String> {
    world
        .equipment_snapshot()
        .map(|s| s.definition.hull)
        .ok_or_else(|| "No owned hull".into())
}
pub(crate) fn direct_leg(world: &World, target: SystemId) -> Result<(f64, u16), String> {
    let current = world.snapshot().navigation.ok_or("No navigation")?;
    if !(CHART_DESTINATIONS.contains(&target) || world.field_relief_route().contains(&target))
        || target == current.system
    {
        return Err("This destination is not available for travel".into());
    }
    let catalogue =
        meridian_core::navigation::OriginalNavigation::bundled().map_err(|e| e.to_string())?;
    let distance = catalogue
        .distance_ly(current.system, target)
        .map_err(|e| e.to_string())?;
    let fuel =
        meridian_core::navigation::stock_jump_fuel_cost(distance).map_err(|e| e.to_string())?;
    let reach = world.jump_reach_ly().ok_or("No fitted drive")?;
    if distance > reach.min(f64::from(current.fuel_units) / 10.0) || paused(world) {
        return Err("Destination exceeds available range or game is paused".into());
    }
    Ok((distance, fuel))
}
fn context<'a>(
    world: &'a World,
    catalogue: &'a ui::Catalogue,
    panel: &'a ui::EquipmentPanel,
    review: Option<&'a ui::Review>,
    stamp: ui::Stamp,
    local_chart: (SystemId, &'a [ui::NavigationBody]),
    models: &'a [ui::AvailableModel<'a>],
) -> ui::Context<'a> {
    let (selected, navigation_bodies) = local_chart;
    let navigation = world.snapshot().navigation;
    let reach = world.jump_reach_ly();
    ui::Context {
        world,
        catalogue,
        stamp,
        current_hull: panel_hull(world),
        paused: paused(world),
        current_reach_ly: navigation
            .zip(reach)
            .map(|(n, reach)| (f64::from(n.fuel_units) / 10.0).min(reach)),
        full_reach_ly: navigation
            .zip(reach)
            .map(|(n, reach)| reach.min(f64::from(n.fuel_capacity_units) / 10.0)),
        route_targets: &CHART_DESTINATIONS,
        models,
        planet_previews: navigation.is_some_and(|n| n.system == selected)
            && world.celestial_snapshot().is_some(),
        navigation_bodies,
        exchanges: &[],
        equipment: Some(panel),
        review,
        bindings: BINDINGS,
    }
}
fn panel_hull(world: &World) -> &'static str {
    world.equipment_snapshot().map_or("", |s| s.definition.hull)
}

/// Actual material facts; elapsed docked time alone does not invalidate a human review.
#[derive(PartialEq)]
struct Anchor {
    dock: Option<DockContext>,
    credits: Option<u32>,
    equipment: Option<equipment::Snapshot>,
    ammunition: Option<meridian_core::AmmunitionSnapshot>,
    modules: Option<meridian_core::ModularEquipmentSnapshot>,
    bonded: Option<meridian_core::freight::BondedRecord>,
    dispatch: Option<meridian_core::freight::DispatchRecord>,
    passage: Option<meridian_core::PassengerJourneySnapshot>,
    evacuation: Option<meridian_core::EvacuationSnapshot>,
    rescue: Option<meridian_core::RescueSnapshot>,
    emp: Option<meridian_core::EmpSnapshot>,
    services: Option<meridian_core::ServiceSnapshot>,
    quotes: Vec<Option<station_services::CommodityQuote>>,
    paused: bool,
}
impl Anchor {
    fn capture(world: &World) -> Result<Self, String> {
        let ids = CommodityId::display_order().map_err(crate::market::content_error)?;
        Ok(Self {
            dock: world.current_dock_context(),
            credits: world.credits_tenths(),
            equipment: world.equipment_snapshot(),
            ammunition: world.ammunition_snapshot(),
            modules: world.modular_equipment_snapshot(),
            bonded: world.bonded_records().pop(),
            dispatch: world.dispatch_records().pop(),
            passage: world.passenger_journey_snapshot(),
            evacuation: world.evacuation_passengers(),
            rescue: world.custody_rescue(),
            emp: world.emp_snapshot(),
            services: world.service_snapshot(),
            quotes: ids
                .into_iter()
                .map(|id| world.commodity_quote(id))
                .collect(),
            paused: paused(world),
        })
    }
}
#[derive(Clone)]
enum Intent {
    Clinic(meridian_core::ClinicReview),
    Relief(meridian_core::ReliefReview),
    Recorder(meridian_core::RecorderReview),
    Repair(meridian_core::RepairReview),
    Change(Action),
    Route(SystemId),
}
struct Pending {
    fit_awaiting_presentation: bool,
    view: ui::Review,
    intent: Intent,
    anchor: Anchor,
}

mod stored_fit;

pub struct Docked {
    stored_fit: Option<stored_fit::Handoff>,
    catalogue: ui::Catalogue,
    authored: Arc<AuthoredHulls>,
    screens: ui::DockedScreens,
    pub open: bool,
    slot: String,
    freight_berth: Option<DockContext>,
    feedback: String,
    pending: Option<Pending>,
    painted: Option<ui::Frame>,
    serial: u64,
    token: u64,
    pub route: Option<SystemId>,
    local_cue: Option<ui::NavigationBodyId>,
}
impl Docked {
    /// Geometry qualification must cover designs that no current mission can issue.
    #[cfg(test)]
    pub(crate) fn model_qualification(world: &World) -> Result<Self, String> {
        let mut menu = Self::new(world)?;
        menu.catalogue.qualify_all_models();
        Ok(menu)
    }
    pub fn new(world: &World) -> Result<Self, String> {
        Self::with_authored(world, Arc::default())
    }
    pub(crate) fn with_authored(
        world: &World,
        authored: Arc<AuthoredHulls>,
    ) -> Result<Self, String> {
        let current = world
            .snapshot()
            .navigation
            .ok_or("No commander navigation")?
            .system;
        let mut catalogue = ui::Catalogue::bundled().map_err(str::to_owned)?;
        for record in authored.records() {
            catalogue.add_authored(record.clone())?;
        }
        catalogue.set_fleet(world.fleet_access());
        Ok(Self {
            stored_fit: None,
            catalogue,
            authored,
            screens: ui::DockedScreens::new(current, hull(world)?),
            open: false,
            slot: "front-laser".into(),
            freight_berth: None,
            feedback: String::new(),
            pending: None,
            painted: None,
            serial: 0,
            token: 0,
            route: None,
            local_cue: None,
        })
    }
    pub fn open(&mut self, world: &World, screen: ui::Screen) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Confirm or cancel the current review first".into());
        }
        if world.current_dock_context().is_none() {
            return Err("Dock at a station to open this screen".into());
        }
        self.stored_fit = None;
        self.pending = None;
        self.painted = None;
        self.screens.open(screen);
        self.open = true;
        Ok(())
    }
    pub(crate) fn copy_navigation_from(&mut self, previous: &Self) {
        self.route = previous.route;
        self.local_cue = previous.local_cue;
    }

    pub(crate) fn open_mission_desk(
        &mut self,
        profile: &mut Profile,
        request: ui::Request,
    ) -> Result<(), String> {
        let screen = if matches!(request, ui::Request::InspectEquipmentSlot(_)) {
            ui::Screen::Equipment
        } else {
            ui::Screen::System
        };
        self.open(&profile.world, screen)?;
        self.request(profile, request)
    }
    pub(crate) fn open_for_profile(
        &mut self,
        profile: &mut Profile,
        screen: ui::Screen,
    ) -> Result<(), String> {
        self.open(&profile.world, screen)?;
        if screen == ui::Screen::Equipment {
            self.open_freight_board(profile, false)?;
        }
        Ok(())
    }
    pub(crate) fn refresh_freight_berth(&mut self, profile: &mut Profile) -> Result<(), String> {
        if self.active(&profile.world)
            && self.screen() == ui::Screen::Equipment
            && profile.world.current_dock_context() != self.freight_berth
            && !paused(&profile.world)
        {
            self.pending = None;
            self.painted = None;
            self.open_freight_board(profile, false)?;
        }
        Ok(())
    }
    fn open_freight_board(
        &mut self,
        profile: &mut Profile,
        preserve_feedback: bool,
    ) -> Result<(), String> {
        if paused(&profile.world) {
            // Resume at this berth still needs to initialise the selected board.
            self.freight_berth = None;
            return Ok(());
        }
        let berth = profile.world.current_dock_context();
        if matches!(self.slot.as_str(), dispatch::BOARD | bonded::BOARD) {
            self.screens.reset_equipment_selection();
        } else if let Some(rows) = passenger_board_rows(&profile.world, &self.slot)? {
            self.screens
                .select_equipment_row(initial_equipment_row(&rows));
        }
        self.freight_berth = berth;
        let action = if self.slot == dispatch::BOARD && profile.world.dispatch_board_needs_opening()
        {
            ModuleAction::Dispatch(meridian_core::freight::DispatchAction::OpenBoard)
        } else if self.slot == bonded::BOARD && profile.world.bonded_board_needs_opening() {
            ModuleAction::Bonded(meridian_core::freight::BondedAction::OpenBoard)
        } else {
            return Ok(());
        };
        let message = profile.command(Action::Module(action))?;
        if preserve_feedback && !self.feedback.is_empty() {
            if message.starts_with(crate::profile::FREIGHT_SAVE_WARNING) {
                self.feedback = format!("{message} | {}", self.feedback);
            } else {
                self.feedback.push_str(" | ");
                self.feedback.push_str(&message);
            }
        } else {
            self.feedback = message;
        }
        Ok(())
    }
    pub(crate) fn open_authored_showroom(&mut self, world: &World) -> Result<(), String> {
        let id = self
            .authored
            .inspection_record()
            .ok_or("Expected exactly one isolated authored hull")?
            .id
            .clone();
        if self.catalogue.object(&id).is_none() {
            return Err("Isolated authored hull missing from the Showroom catalogue".into());
        }
        self.open(world, ui::Screen::Showroom)?;
        self.screens.select_initial_showroom_ship(&id);
        Ok(())
    }
    pub(crate) fn review_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(crate) fn open_trade_lesson(&mut self, profile: &mut Profile) -> Result<String, String> {
        if self.review_pending() {
            return Err("Confirm or cancel the current station review first.".into());
        }
        let painted = self
            .painted
            .as_ref()
            .ok_or("Wait for the current screen to draw")?;
        let stamp = ui::Stamp {
            session: 1,
            revision: self.serial,
        };
        if !self.screens.matches_presented_frame(painted, stamp) {
            return Err("Screen changed; review the current values again".into());
        }
        let action = match self.screen() {
            ui::Screen::Galaxy => {
                if self.screens.route_chooser_open() {
                    return Err("Close the route chooser to select the trade destination.".into());
                }
                let target = self.screens.selected_system();
                direct_leg(&profile.world, target)?;
                Action::ChartTradeLesson(target)
            }
            ui::Screen::Trading => Action::MarketTradeLesson(self.screens.selected_commodity()),
            _ => return Err("Open the galaxy chart or market to select a trade lesson.".into()),
        };
        let message = profile.command(action)?;
        self.close();
        Ok(message)
    }
    pub fn close(&mut self) {
        self.stored_fit = None;
        self.open = false;
        self.pending = None;
        self.painted = None;
    }
    pub fn active(&self, world: &World) -> bool {
        self.open && world.current_dock_context().is_some()
    }
    pub(crate) fn cancel_queued_fit(&mut self) {
        self.stored_fit = None;
        if self
            .pending
            .as_ref()
            .is_some_and(|review| review.fit_awaiting_presentation)
        {
            self.pending = None;
        }
    }
    pub fn focus_lost(&mut self) {
        self.cancel_queued_fit();
        self.screens.open(self.screens.screen());
        self.painted = None;
    }
    pub fn screen(&self) -> ui::Screen {
        self.screens.screen()
    }
    pub fn help_panel(&self) -> crate::help::Panel {
        if self.screens.benchmark_open() {
            return crate::help::Panel::trade_benchmark();
        }
        crate::help::Panel::station(
            self.screen(),
            self.pending
                .as_ref()
                .map(|pending| pending.view.title.as_str()),
            self.search_active(),
            self.screens.details_open(),
        )
    }
    pub fn feedback(&mut self, message: String) {
        self.feedback = message;
    }
    pub fn discard_frame(&mut self) {
        self.cancel_queued_fit();
        self.painted = None;
    }
    pub(crate) fn mining_cue(&self, world: &World) -> Option<String> {
        let id = self.local_cue?;
        let body = ui::mining_navigation_bodies(world, id.system)
            .into_iter()
            .find(|body| body.id == id && body.can_target)?;
        let [x, y, z] = body.position_world;
        let distance = body.distance_world?;
        Some(format!(
            "{} [{x:.0}, {y:.0}, {z:.0}]  {distance:.0} m",
            body.name
        ))
    }
    pub(crate) fn benchmark_open(&self) -> bool {
        self.screens.benchmark_open()
    }

    pub fn search_active(&self) -> bool {
        self.screens.search_active()
    }
    pub fn build_frame(
        &mut self,
        world: &World,
        viewport: ui::Viewport,
        seconds: f64,
    ) -> Result<ui::Frame, String> {
        self.catalogue.set_fleet(world.fleet_access());
        self.prepare_stored_fit(world);
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Screen revision exhausted")?;
        self.screens.advance(seconds);
        let selected = self.screens.selected_system();
        let bodies = ui::mining_navigation_bodies(world, selected);
        let feedback = if self.feedback.is_empty() && self.screens.screen() == ui::Screen::System {
            bodies
                .iter()
                .find(|body| Some(body.id) == self.local_cue && body.can_target)
                .map(|body| format!("Local cue: {}", body.name))
        } else {
            None
        };
        let panel = equipment_panel(
            world,
            &self.slot,
            feedback.as_deref().unwrap_or(&self.feedback),
        )?;
        let stamp = ui::Stamp {
            session: 1,
            revision: self.serial,
        };
        let models = self.authored.available_models();
        let c = context(
            world,
            &self.catalogue,
            &panel,
            self.pending.as_ref().map(|p| &p.view),
            stamp,
            (selected, &bodies),
            &models,
        );
        Ok(self.screens.frame(&c, viewport))
    }
    /// Call only after the corresponding GPU frame was actually presented.
    pub fn presented(&mut self, frame: ui::Frame) {
        if frame.stamp.revision == self.serial {
            if let Some(review) = &mut self.pending {
                review.fit_awaiting_presentation = false;
            }
            self.painted = Some(frame);
        }
    }
    pub fn input(&mut self, profile: &mut Profile, input: ui::Input) -> Result<(), String> {
        let result = self.input_inner(profile, input);
        if let Err(error) = &result {
            self.feedback = error.clone();
        }
        result
    }
    fn input_inner(&mut self, profile: &mut Profile, input: ui::Input) -> Result<(), String> {
        self.catalogue.set_fleet(profile.world.fleet_access());
        if self.queue_stored_fit(&profile.world, &input) {
            return Ok(());
        }
        let painted = self
            .painted
            .as_ref()
            .ok_or("Wait for the current screen to draw")?;
        let panel = equipment_panel(&profile.world, &self.slot, &self.feedback)?;
        let models = self.authored.available_models();
        let selected = self.screens.selected_system();
        let bodies = ui::mining_navigation_bodies(&profile.world, selected);
        let c = context(
            &profile.world,
            &self.catalogue,
            &panel,
            self.pending.as_ref().map(|p| &p.view),
            ui::Stamp {
                session: 1,
                revision: self.serial,
            },
            (selected, &bodies),
            &models,
        );
        let previous = self.screens.screen();
        let outcome = self.screens.handle(input, painted, &c);
        if previous != ui::Screen::Equipment && self.screens.screen() == ui::Screen::Equipment {
            self.open_freight_board(profile, false)?;
        }
        match outcome {
            ui::Outcome::Updated | ui::Outcome::Ignored => {}
            ui::Outcome::Refused(reason) => {
                self.feedback = reason;
            }
            ui::Outcome::Request(request) => self.request(profile, request)?,
        }
        Ok(())
    }
    fn request(&mut self, profile: &mut Profile, request: ui::Request) -> Result<(), String> {
        let world = &profile.world;
        match request {
            ui::Request::Close => self.close(),
            ui::Request::CancelReview(token) => {
                if self.pending.as_ref().is_none_or(|p| p.view.token != token) {
                    return Err("Review changed".into());
                }
                self.pending = None;
                self.feedback = "Cancelled; no purchase or fitting change".into();
            }
            ui::Request::ConfirmReview(token) => self.confirm_station_review(profile, token)?,
            ui::Request::SetNavigationRoute(plan) => {
                self.feedback = profile.navigation_route(Some(&plan))?;
                self.route = None;
                self.screens.close_route_chooser();
            }
            ui::Request::ClearNavigationRoute => {
                self.feedback = profile.navigation_route(None)?;
                self.route = None;
                self.screens.close_route_chooser();
            }
            ui::Request::RefuelNavigationRoute => {
                if !world.active_route_progress().is_some_and(|route| {
                    route.status == meridian_core::navigation::RouteStatus::RefuelRequired
                }) {
                    return Err("The active route does not need fuel".into());
                }
                self.feedback = profile.command(Action::StationService(
                    station_services::Command::RefillFuel,
                ))?;
            }
            ui::Request::RefuelMarket => {
                if self.screen() != ui::Screen::Trading {
                    return Err("Open Market to refuel".into());
                }
                ui::market_refuel_admission(world)?;
                self.feedback = profile.command(Action::StationService(
                    station_services::Command::RefillFuel,
                ))?;
            }
            ui::Request::ReviewRecorder(cancel) => self.review_recorder_desk(world, cancel)?,
            ui::Request::ReviewRelief => self.review_relief_desk(world)?,
            ui::Request::ReviewClinic | ui::Request::ReviewSeeds | ui::Request::ReviewRepair => {
                self.review_wayfarer_desk(world, request)?
            }
            ui::Request::ReviewRoute(target) => {
                let (distance, fuel) = direct_leg(world, target)?;
                self.review(
                    world,
                    Intent::Route(target),
                    "Select destination",
                    vec![
                        format!(
                            "Distance {distance:.2} LY | Fuel {:.1}",
                            f64::from(fuel) / 10.0
                        ),
                        "No fuel is spent until the actual jump".into(),
                    ],
                )?;
            }
            ui::Request::ReviewCommodity {
                commodity,
                buy,
                quantity,
            } => self.review_commodity(world, commodity, buy, quantity)?,
            ui::Request::InspectEquipmentSlot(slot) => {
                let panel = equipment_panel(world, &self.slot, &self.feedback)?;
                if !panel.slots.iter().any(|s| s.id == slot && s.available) {
                    return Err("Slot not available".into());
                }
                self.slot = slot;
                self.screens.reset_equipment_selection();
                self.pending = None;
                self.open_freight_board(profile, false)?;
            }
            ui::Request::ReviewEquipment {
                node,
                instance,
                slot,
                operation,
                option,
            } => {
                self.review_equipment(world, node, instance, slot, operation, option)?;
            }
            ui::Request::ReviewShipExchange(_) => {
                return Err("Ship exchange is not yet available for this hull".into());
            }
            ui::Request::ReviewBodyRoute(id) => {
                if !ui::mining_navigation_bodies(world, id.system)
                    .iter()
                    .any(|body| body.id == id && body.can_target)
                {
                    return Err("Local navigation position is unavailable".into());
                }
                self.local_cue = Some(id);
                self.feedback.clear();
            }
        }
        Ok(())
    }
    fn current_system_service_visible(&self, world: &World) -> bool {
        self.screen() == ui::Screen::System
            && world
                .current_dock_context()
                .is_some_and(|dock| dock.system() == self.screens.selected_system())
    }

    fn confirm_station_review(&mut self, profile: &mut Profile, token: u64) -> Result<(), String> {
        let world = &profile.world;
        if self
            .pending
            .as_ref()
            .is_some_and(|review| review.fit_awaiting_presentation)
        {
            return Err("Wait for the Fit review to draw".into());
        }
        let pending = self.pending.take().ok_or("No current review")?;
        if pending.view.token != token || pending.anchor != Anchor::capture(world)? {
            self.feedback = "Values changed; open a fresh review".into();
            return Ok(());
        }
        match pending.intent {
            Intent::Route(target) => {
                if world.active_route_progress().is_some() {
                    profile.navigation_route(None)?;
                }
                self.route = Some(target);
                self.feedback = "Destination selected; launch and press J to jump".into();
            }
            Intent::Recorder(review) => self.feedback = profile.recorder(review)?,
            Intent::Relief(review) => self.feedback = profile.field_relief(review)?,
            Intent::Repair(review) => self.feedback = profile.repair_loan(review)?,
            Intent::Clinic(review) => self.feedback = profile.clinic(review)?,
            Intent::Change(action) => {
                self.feedback = profile.command(action)?;
                self.remember_stored_fit(&profile.world, action);
                if matches!(
                    action,
                    Action::Module(ModuleAction::Dispatch(_) | ModuleAction::Bonded(_))
                ) {
                    // Publishing a dispatch replaces the offers with contacts, or vice versa.
                    self.screens.reset_equipment_selection();
                    if let Err(error) = self.open_freight_board(profile, true) {
                        self.feedback.push_str(&format!(" | {error}"));
                    }
                }
            }
        }
        Ok(())
    }

    fn review_recorder_desk(&mut self, world: &World, cancel: bool) -> Result<(), String> {
        use meridian_core::RecorderAction;
        if self.screen() != ui::Screen::System
            || self.screens.selected_system() != meridian_core::navigation::SystemId::CEDAMAR
        {
            return Err("Select the current Cedamar orbital".into());
        }
        let action = if cancel {
            RecorderAction::Cancel
        } else if world.recorder_permitted() {
            RecorderAction::Receive
        } else {
            RecorderAction::Permit
        };
        let review = world.review_recorder(action)?;
        let title = match action {
            RecorderAction::Permit => "SENN / accept depot retrieval permission",
            RecorderAction::Receive => "SENN / return original depot property",
            RecorderAction::Cancel => "SENN / cancel and return held property",
        };
        self.review(world,Intent::Recorder(review),title,vec!["CDR-001 • one protected tonne • Cedamar–Celalen–Cedamar • 650 CR".into(),"Select CDR-001 in front view and hold its surface at 250–1,500 m. Then fly a slow pass with the recorder below the nose.".into()])
    }

    fn review_relief_desk(&mut self, world: &World) -> Result<(), String> {
        if !self.current_system_service_visible(world) {
            return Err("Open System at the current relief station".into());
        }
        let review = world.review_field_relief_desk()?;
        let title = match review.action {
            meridian_core::ReliefAction::Collect => "Collect four original tonnes",
            meridian_core::ReliefAction::Return => "Return the four original materials",
            meridian_core::ReliefAction::Install => "Install original regulator materials",
            meridian_core::ReliefAction::Receive => "Receive the current engineer's inspection",
        };
        let route = review
            .route
            .iter()
            .map(|s| format!("G01-S{:03}", s.system))
            .collect::<Vec<_>>()
            .join(" → ");
        let details = vec![
            format!(
                "Consignment {} of 2 | four serialised one-tonne originals",
                review.batch
            ),
            route,
            "Each installed regulator restores 10 energy per second at Dhole Haven.".into(),
            format!(
                "{} CR on engineer reception | H0 | no deadline",
                review.payment_tenths / 10
            ),
        ];
        self.review(world, Intent::Relief(review), title, details)
    }

    fn review_wayfarer_desk(&mut self, world: &World, request: ui::Request) -> Result<(), String> {
        if !self.current_system_service_visible(world) {
            return Err("Open the service at the current main orbital".into());
        }
        if matches!(request, ui::Request::ReviewRepair) {
            let review = world.review_repair_desk()?;
            let title = match review.action {
                meridian_core::RepairAction::Collect => "Collect failed controller",
                meridian_core::RepairAction::Restore(_) => "Repair original relay",
                meridian_core::RepairAction::Return(_) => "Return serviced controller",
            };
            return self.review(
                world,
                Intent::Repair(review),
                title,
                vec![
                    format!(
                        "Cedamar repair unit {} of 6 | 2 tonnes | transport only",
                        review.serial
                    ),
                    "Original owner: Cedamar. Workshop: Celalen main orbital.".into(),
                    "No deposit, workshop fee or deadline. Owner pays 610 CR on return.".into(),
                ],
            );
        }
        if matches!(request, ui::Request::ReviewSeeds) {
            let review = world.review_seed_desk()?;
            let title = match review.action {
                meridian_core::ClinicAction::Collect => "Accept release from Custodian Lysa Verin",
                meridian_core::ClinicAction::VerifyArrival(_) => {
                    "Confirm arrival at Cedamar seed bank"
                }
                meridian_core::ClinicAction::Receive(_) => {
                    "Hand the seed lot to Custodian Oren Hale"
                }
            };
            return self.review(
                world,
                Intent::Clinic(review),
                title,
                vec![
                    format!("Celalen seed bank | lot {} of 6 | 3 tonnes", review.serial),
                    "Lysa Verin releases each lot. Oren Hale receives it at Cedamar main orbital."
                        .into(),
                    format!(
                        "Integrity: {} armed-flight seconds remaining",
                        review.remaining_ticks.div_ceil(60)
                    ),
                    "605 CR on receipt (510 + 95 for one leg).".into(),
                ],
            );
        }
        let review = world.review_clinic_desk()?;
        let stage = match review.action {
            meridian_core::ClinicAction::Collect => "Collect original sealed sample",
            meridian_core::ClinicAction::VerifyArrival(_) => "Verify this sample's arrival",
            meridian_core::ClinicAction::Receive(_) => "Hand this sample to the clinic",
        };
        self.review(
            world,
            Intent::Clinic(review),
            stage,
            vec![
                format!(
                    "Cedamar sample {} of 6 | one protected tonne",
                    review.serial
                ),
                "Celalen main orbital | hazard tier 0 | no passenger berth".into(),
                format!(
                    "Integrity: {} armed-flight seconds left",
                    review.remaining_ticks.div_ceil(60)
                ),
                "405 CR at qualifying reception (320 + 85 for one leg).".into(),
                "A spoiled or lost sample earns no fee. Stock is finite.".into(),
            ],
        )
    }

    fn review_commodity(
        &mut self,
        world: &World,
        commodity: station_services::CommodityId,
        buy: bool,
        quantity: u64,
    ) -> Result<(), String> {
        let quote = world
            .commodity_quote(commodity)
            .ok_or("No current commodity offer")?;
        let definition = commodity
            .definition()
            .map_err(crate::market::content_error)?;
        let price = if buy {
            quote.ask_tenths
        } else {
            quote.bid_tenths
        };
        let command = station_services::CommodityTrade {
            commodity,
            quantity,
            side: if buy {
                station_services::TradeSide::Buy
            } else {
                station_services::TradeSide::Sell
            },
        };
        let total = u64::from(price)
            .checked_mul(quantity)
            .ok_or("Trade total is too large")?;
        let cash = world.credits_tenths().ok_or("No commander wallet")?;
        let credited = total.min(u64::from(u32::MAX - cash));
        let settlement = if buy {
            format!("Pay {}.{} CR in total", total / 10, total % 10)
        } else {
            format!(
                "Gross {}.{} CR; actual credit {}.{} CR",
                total / 10,
                total % 10,
                credited / 10,
                credited % 10
            )
        };
        self.review(
            world,
            Intent::Change(Action::CommodityTrade(command)),
            if buy {
                "Buy commodity"
            } else {
                "Sell commodity"
            },
            vec![
                format!(
                    "{}: {quantity} {} | {}.{} CR each",
                    definition.name,
                    definition.unit.symbol(),
                    price / 10,
                    price % 10
                ),
                settlement,
                "Confirm trades all requested units or none".into(),
            ],
        )
    }

    fn review_equipment(
        &mut self,
        world: &World,
        node: String,
        instance: Option<u64>,
        slot: String,
        operation: ui::EquipmentOperation,
        option: Option<String>,
    ) -> Result<(), String> {
        if option.is_some() {
            return Err("This equipment has no configurable option".into());
        }
        let panel = equipment_panel(world, &self.slot, &self.feedback)?;
        if slot != self.slot {
            return Err("Equipment slot changed".into());
        }
        let row = panel
            .rows
            .iter()
            .find(|r| {
                r.node == node
                    && if operation == ui::EquipmentOperation::Buy {
                        r.instance.is_none()
                    } else {
                        r.instance == instance
                    }
            })
            .ok_or("Equipment selection changed")?;
        let allowed = match operation {
            ui::EquipmentOperation::Buy => row.can_buy,
            ui::EquipmentOperation::Fit => row.can_fit,
            ui::EquipmentOperation::Store => row.can_store,
            _ => false,
        };
        if !allowed {
            return Err(row
                .refusal
                .clone()
                .unwrap_or_else(|| "This fitting action is unavailable".into()));
        }
        let action = equipment_action(world, &node, instance, &slot, operation)?;
        let details = if slot == dispatch::BOARD || slot == bonded::BOARD {
            let mut details = vec![row.name.clone()];
            details.extend(row.readout.clone());
            details
        } else if matches!(
            slot.as_str(),
            "passenger-service" | "orbital-outlook" | "orbital-evacuation" | "custody-rescue"
        ) {
            let mut details = vec![row.name.clone()];
            details.extend(row.readout.clone());
            details.push("Confirm publishes the complete passage action".into());
            details
        } else {
            let fitted = panel
                .slots
                .iter()
                .find(|candidate| candidate.id == slot)
                .ok_or("Equipment slot changed")?;
            let price = row.price_tenths.map_or_else(
                || "Station purchase".into(),
                |p| format!("Offer {}.{} CR", p / 10, p % 10),
            );
            let change = match operation {
                ui::EquipmentOperation::Buy => price,
                ui::EquipmentOperation::Fit => "Fit from storage (no charge)".into(),
                ui::EquipmentOperation::Store => "Remove and keep in storage (no charge)".into(),
                ui::EquipmentOperation::Configure => {
                    return Err("This item has no configuration".into());
                }
            };
            let item = match (operation, &action) {
                (
                    ui::EquipmentOperation::Buy,
                    Action::Emp(meridian_core::EmpEquipmentAction::Upgrade { .. }),
                ) => {
                    format!("Buy upgrade | {}", row.name)
                }
                (ui::EquipmentOperation::Buy, _) => format!("Buy and fit {}", row.name),
                _ => row.name.clone(),
            };
            vec![
                format!("{} | {item}", fitted.label),
                format!("Currently fitted: {}", fitted.fitted),
                change,
            ]
        };
        self.review(
            world,
            Intent::Change(action),
            if slot == bonded::BOARD {
                bonded::TITLE
            } else if slot == dispatch::BOARD {
                dispatch::TITLE
            } else if matches!(
                slot.as_str(),
                "passenger-service" | "orbital-outlook" | "orbital-evacuation" | "custody-rescue"
            ) {
                "Passenger service review"
            } else {
                "Equipment review"
            },
            details,
        )?;
        Ok(())
    }

    fn review(
        &mut self,
        world: &World,
        intent: Intent,
        title: &str,
        details: Vec<String>,
    ) -> Result<(), String> {
        self.token = self
            .token
            .checked_add(1)
            .ok_or("Review sequence exhausted")?;
        self.pending = Some(Pending {
            fit_awaiting_presentation: false,
            view: ui::Review {
                token: self.token,
                title: title.into(),
                details,
                can_confirm: true,
                refusal: None,
            },
            intent,
            anchor: Anchor::capture(world)?,
        });
        Ok(())
    }
}

const LASER_MOUNTS: [(&str, &str, FlightView); 4] = [
    ("front-laser", "Front laser", FlightView::Front),
    ("port-laser", "Port laser", FlightView::Left),
    ("starboard-laser", "Starboard laser", FlightView::Right),
    ("aft-laser", "Aft laser", FlightView::Rear),
];

fn laser_facing(slot_id: &str) -> Option<FlightView> {
    LASER_MOUNTS
        .iter()
        .find(|(id, _, _)| *id == slot_id)
        .map(|(_, _, facing)| *facing)
}

fn module_purchase(kind: ModuleKind, facing: Option<FlightView>) -> ModuleAction {
    match facing {
        Some(FlightView::Front) | None if kind == ModuleKind::MiningLaser => {
            ModuleAction::PurchaseMiningLaser
        }
        Some(FlightView::Front) | None => ModuleAction::Purchase { kind },
        Some(facing) => ModuleAction::PurchaseLaser { kind, facing },
    }
}

fn module_install(item: u64, replacing: Option<u64>, facing: Option<FlightView>) -> ModuleAction {
    match facing {
        Some(FlightView::Front) | None => ModuleAction::Install { item, replacing },
        Some(facing) => ModuleAction::InstallLaser {
            item,
            replacing,
            facing,
        },
    }
}

fn require_board_row(
    operation: ui::EquipmentOperation,
    instance: Option<u64>,
    selection: &str,
) -> Result<(), String> {
    if operation != ui::EquipmentOperation::Buy || instance.is_some() {
        Err(selection.into())
    } else {
        Ok(())
    }
}

fn passenger_board_action(
    node: &str,
    prefix: &str,
    operation: ui::EquipmentOperation,
    instance: Option<u64>,
    selection: &str,
    unknown: &str,
) -> Result<PassengerAction, String> {
    require_board_row(operation, instance, selection)?;
    match node.strip_prefix(prefix) {
        Some("request") => Ok(PassengerAction::RequestReplies),
        Some("board") => Ok(PassengerAction::Board),
        Some("receive") => Ok(PassengerAction::Receive),
        Some("cancel") => Ok(PassengerAction::Cancel),
        _ => Err(unknown.into()),
    }
}

fn equipment_board_action(
    node: &str,
    instance: Option<u64>,
    slot: &str,
    operation: ui::EquipmentOperation,
) -> Result<Option<ModuleAction>, String> {
    let action = match slot {
        bonded::BOARD => {
            require_board_row(operation, instance, "Select a TOREN board action")?;
            ModuleAction::Bonded(bonded::action(node).ok_or("Unknown TOREN action")?)
        }
        dispatch::BOARD => {
            require_board_row(operation, instance, "Select a dispatch board action")?;
            ModuleAction::Dispatch(dispatch::action(node).ok_or("Unknown dispatch action")?)
        }
        "custody-rescue" => {
            require_board_row(operation, instance, "Select a custody rescue action")?;
            let (_, _, action) = RESCUE_ACTIONS
                .iter()
                .find(|(id, _, _)| node == *id)
                .ok_or("Unknown rescue action")?;
            ModuleAction::Rescue(*action)
        }
        "orbital-evacuation" => ModuleAction::OrbitalEvacuation(passenger_board_action(
            node,
            "g14-",
            operation,
            instance,
            "Select a registered evacuation action",
            "Unknown registered evacuation action",
        )?),
        "orbital-outlook" => ModuleAction::OrbitalOutlook(passenger_board_action(
            node,
            "g05-",
            operation,
            instance,
            "Select an Orbital Outlook action",
            "Unknown Orbital Outlook action",
        )?),
        "passenger-service" => ModuleAction::Passenger(passenger_board_action(
            node,
            "g04-",
            operation,
            instance,
            "Select a passenger service action",
            "Unknown passenger service action",
        )?),
        _ => return Ok(None),
    };
    Ok(Some(action))
}

fn ammunition_equipment_action(
    instance: Option<u64>,
    slot: &str,
    operation: ui::EquipmentOperation,
) -> Result<Action, String> {
    use ui::EquipmentOperation::{Buy, Fit, Store};
    let action = match operation {
        Buy => AmmunitionAction::Purchase,
        Store => AmmunitionAction::Store {
            item: instance.ok_or("Select an owned missile")?,
        },
        Fit => AmmunitionAction::Refit {
            item: instance.ok_or("Select an owned missile")?,
            pylon: slot
                .strip_prefix("pylon-")
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|n| *n < 9)
                .ok_or("Select a pylon")?,
        },
        _ => return Err("Unsupported missile operation".into()),
    };
    Ok(Action::Ammunition(action))
}

fn cargo_equipment_action(
    item: Option<equipment::ItemId>,
    operation: ui::EquipmentOperation,
) -> Result<Action, String> {
    use ui::EquipmentOperation::{Buy, Fit, Store};
    let command = match operation {
        Buy => equipment::Command::PurchaseCargoBay,
        Fit => equipment::Command::FitCargoBay(item.ok_or("No owned cargo bay")?),
        Store => equipment::Command::UnfitCargoBay(item.ok_or("No owned cargo bay")?),
        _ => return Err("Unsupported cargo operation".into()),
    };
    Ok(Action::CargoEquipment(command))
}

fn validate_modular_selection(
    modules: &meridian_core::ModularEquipmentSnapshot,
    node: &str,
    instance: Option<u64>,
    slot: &str,
    operation: ui::EquipmentOperation,
) -> Result<(), String> {
    let validate_slot = |matches: bool, expected: &str, invalid: &'static str| {
        if matches == (slot == expected) {
            Ok(())
        } else {
            Err(invalid)
        }
    };
    let owned_selection = |matches: bool, owned: bool, stale: &'static str| {
        if !matches || operation == ui::EquipmentOperation::Buy || owned {
            Ok(())
        } else {
            Err(stale)
        }
    };
    let owns_node = modules
        .items
        .iter()
        .any(|owned| Some(owned.id) == instance && owned.kind.node() == node);
    let owns_kind = |kind| {
        modules
            .items
            .iter()
            .any(|owned| Some(owned.id) == instance && owned.kind == kind)
    };
    let selected = if operation == ui::EquipmentOperation::Buy {
        modules
            .offers
            .iter()
            .map(|offer| offer.kind)
            .find(|kind| kind.node() == node)
    } else {
        modules
            .items
            .iter()
            .find(|item| Some(item.id) == instance && item.kind.node() == node)
            .map(|item| item.kind)
    };
    let module_slot = selected.map(ModuleKind::slot);
    let is_drive = module_slot == Some(ModuleSlot::Drive);
    let is_shield = module_slot == Some(ModuleSlot::Shield);
    let is_cabin = meridian_core::CabinGrade::ALL
        .iter()
        .any(|grade| grade.name() == node);
    let is_tank = node == ModuleKind::FuelStorage.node();
    let is_ecm = node == ModuleKind::Ecm.node();
    let is_cutter = node == ModuleKind::SalvageCutter.node();

    for (targeting, id, message) in [
        (
            ModuleSlot::Targeting,
            "targeting",
            "Select the targeting computer slot",
        ),
        (
            ModuleSlot::MiningTargeting,
            "targeting-mining",
            "Select the mining targeting slot",
        ),
        (
            ModuleSlot::SalvageTargeting,
            "targeting-salvage",
            "Select the salvage targeting slot",
        ),
    ] {
        let selected_targeting = module_slot == Some(targeting);
        validate_slot(selected_targeting, id, message)?;
        owned_selection(
            selected_targeting,
            owns_node,
            "Owned module selection changed",
        )?;
    }
    validate_slot(is_drive, "drive", "Select the hyperspace drive slot")?;
    owned_selection(is_drive, owns_node, "Owned drive selection changed")?;
    validate_slot(is_shield, "shield", "Select the shield system slot")?;
    validate_slot(is_cabin, "passenger-cabins", "Select passenger cabins")?;
    owned_selection(is_cabin, owns_node, "Owned cabin selection changed")?;
    owned_selection(is_shield, owns_node, "Owned shield selection changed")?;
    validate_slot(is_tank, "fuel-storage", "Select the fuel storage slot")?;
    owned_selection(
        is_tank,
        owns_kind(ModuleKind::FuelStorage),
        "Owned fuel storage selection changed",
    )?;
    validate_slot(is_ecm, "utility-ecm", "Select the E.C.M. utility slot")?;
    owned_selection(
        is_ecm,
        owns_kind(ModuleKind::Ecm),
        "Owned E.C.M. selection changed",
    )?;
    validate_slot(
        is_cutter,
        "utility-salvage-cutter",
        "Select the Salvage Cutter utility slot",
    )?;
    owned_selection(
        is_cutter,
        owns_kind(ModuleKind::SalvageCutter),
        "Owned Salvage Cutter selection changed",
    )?;
    Ok(())
}

fn equipment_action(
    world: &World,
    node: &str,
    instance: Option<u64>,
    slot: &str,
    operation: ui::EquipmentOperation,
) -> Result<Action, String> {
    use ui::EquipmentOperation::{Buy, Fit, Store};
    if let Some(action) = equipment_board_action(node, instance, slot, operation)? {
        return Ok(Action::Module(action));
    }
    if slot == ui::emp::SLOT {
        return ui::emp::action(world, node, instance, operation).map(Action::Emp);
    }
    if slot == ui::fuel_scoops::SLOT {
        return ui::fuel_scoops::action(world, node, instance, operation).map(Action::Module);
    }
    if node == ModuleKind::FuelScoops.node() {
        return Err("Select the Fuel Scoops utility slot".into());
    }
    if node == "missile-standard" {
        return ammunition_equipment_action(instance, slot, operation);
    }
    let equipment = world.equipment_snapshot().ok_or("No equipment")?;
    if node == equipment.definition.id {
        return cargo_equipment_action(equipment.owned.map(|owned| owned.id), operation);
    }
    let modules = world
        .modular_equipment_snapshot()
        .ok_or("No modular equipment")?;
    let facing = laser_facing(slot);
    if facing.is_some_and(|f| f != FlightView::Front) && !world.xyzzy_medusa_active() {
        return Err("This hull has no laser mount on that facing".into());
    }
    validate_modular_selection(&modules, node, instance, slot, operation)?;
    let action = match operation {
        Buy => {
            let offer = modules
                .offers
                .iter()
                .find(|offer| offer.kind.node() == node)
                .ok_or("No ordinary offer for this module")?;
            if offer.kind.laser_profile().is_some() != facing.is_some() {
                return Err("Select a compatible fitting slot".into());
            }
            module_purchase(offer.kind, facing)
        }
        Fit | Store => {
            let item = modules
                .items
                .iter()
                .find(|owned| Some(owned.id) == instance && owned.kind.node() == node)
                .ok_or("Owned module selection changed")?;
            if item.kind.laser_profile().is_some() != facing.is_some() {
                return Err("Select a compatible fitting slot".into());
            }
            let mount = facing.map_or_else(|| item.kind.slot(), ModuleSlot::laser);
            if operation == Store {
                if facing.is_some() && item.slot != Some(mount) {
                    return Err("Select the laser fitted to this mount".into());
                }
                ModuleAction::Store { item: item.id }
            } else {
                let replacing =
                    if matches!(item.kind, ModuleKind::FuelStorage | ModuleKind::Cabin(_)) {
                        None
                    } else {
                        modules
                            .items
                            .iter()
                            .find(|owned| owned.slot == Some(mount))
                            .map(|owned| owned.id)
                    };
                module_install(item.id, replacing, facing)
            }
        }
        _ => return Err("Unsupported module operation".into()),
    };
    Ok(Action::Module(action))
}

fn base_row(node: &str, name: &str, group: &str) -> ui::EquipmentRow {
    ui::EquipmentRow {
        node: node.into(),
        name: name.into(),
        group: group.into(),
        price_tenths: None,
        quantity: ui::OfferQuantity::NotTracked,
        instance: None,
        owned: 0,
        fitted: 0,
        compatibility: String::new(),
        refusal: None,
        readout: Vec::new(),
        options: Vec::new(),
        can_buy: false,
        can_fit: false,
        can_store: false,
    }
}
fn append_cabin_readout(
    world: &World,
    item: u64,
    grade: meridian_core::CabinGrade,
    row: &mut ui::EquipmentRow,
) {
    row.compatibility = "Separate 5t accommodation module | 1 equipment unit".into();
    row.readout.push(format!(
        "{} places | {}",
        grade.places(),
        if grade.supports_awake() {
            "Awake or stasis"
        } else {
            "Stasis only"
        }
    ));
    if let Some(cabin) = world
        .passenger_cabins()
        .and_then(|cabins| cabins.into_iter().find(|cabin| cabin.item == item))
    {
        if cabin.fitted {
            row.readout.push(format!(
                "Life support: {} | Stasis: {}",
                if cabin.life_support_working {
                    "working"
                } else {
                    "unavailable"
                },
                if cabin.stasis_working {
                    "working"
                } else {
                    "unavailable"
                }
            ));
        }
        row.readout.push(format!(
            "Free awake / stasis places {}/{}",
            cabin.free_awake_places, cabin.free_stasis_places
        ));
        if let Some(person) = cabin.passenger {
            row.readout
                .push(format!("Private reservation: {}", person.name));
        }
    }
}

fn append_owned_module_readout(
    world: &World,
    item: &meridian_core::OwnedModule,
    hull: &str,
    row: &mut ui::EquipmentRow,
) {
    if item.kind == ModuleKind::FuelStorage {
        row.compatibility = "Repeatable physical tank; 1 utility mount and 1 equipment unit".into();
        row.readout
            .push("Adds 7.0 LY of tank fuel; refuel separately".into());
        if let Some(ModuleSlot::FuelStorage(index)) = item.slot {
            row.readout
                .push(format!("Fitted tank position {}", index + 1));
        }
    } else if let ModuleKind::Cabin(grade) = item.kind {
        append_cabin_readout(world, item.id, grade, row);
    } else if item.kind == ModuleKind::SalvageCutter {
        row.compatibility =
            format!("Unique {hull} work utility; 1 shared mount and 1 equipment unit");
        row.readout
            .push("Requires lawful salvage custody; not a combat laser".into());
    } else if item.kind == ModuleKind::Ecm {
        row.compatibility = format!("Unique {hull} utility; 1 shared mount and 1 equipment unit");
        row.readout
            .push("K: activate E.C.M. in flight | Requires more than 22 energy".into());
    } else if let ModuleKind::Shield(grade) = item.kind {
        row.compatibility = format!("Owned {hull} shield module; one fitted shield required");
        row.readout.push(format!(
            "Capacity {} per bank | Recharge {}x stock rate",
            grade.capacity() / 100,
            grade.recharge_multiplier(),
        ));
    } else if let ModuleKind::Drive(grade) = item.kind {
        row.compatibility = format!("Owned {hull} hyperspace drive; one fitted drive required");
        if grade == meridian_core::navigation::DriveGrade::Alien {
            row.readout
                .push("Immediate warp | No station mass lock".into());
        } else {
            row.readout.push(format!(
                "Spool {}s | Station mass lock {}",
                grade.spool_ticks() / 60,
                grade.mass_lock_distance()
            ));
        }
    } else if let Some(reach) = item.kind.navigation_reach_ly() {
        row.compatibility = format!("Owned {hull} navigation module");
        row.readout.push(format!("Module jump limit {reach} LY"));
    } else if matches!(item.kind, ModuleKind::Targeting(_)) {
        row.compatibility = format!("Owned {hull} computer module");
        row.readout.push("Equipment units 1".into());
    } else if matches!(
        item.kind,
        ModuleKind::MiningTargeting | ModuleKind::SalvageTargeting
    ) {
        row.compatibility = format!("Independent {hull} fitting; requires a fitted targeting core");
        row.readout.push(
            if item.kind == ModuleKind::MiningTargeting {
                "Live rock hold and pending ore tracking"
            } else {
                "Tracking verified local wrecks"
            }
            .into(),
        );
    } else {
        row.compatibility =
            format!("Owned {hull} module; fitting preserves shared energy and heat");
    }
    if let Some(profile) = item.kind.laser_profile() {
        row.readout.push(format!(
            "Damage {} | Range 6000 | Fire interval {:.1}s",
            profile.damage_hundredths() / 100,
            f64::from(profile.cooldown_ticks()) / 60.0
        ));
    }
    if let Some(multiplier) = item.kind.energy_recharge_multiplier() {
        row.readout.push(format!(
            "Recharge {multiplier}x basic | Energy capacity 380"
        ));
    }
}

fn append_module_offer_readout(
    offer: &meridian_core::ModuleOffer,
    hull: &str,
    utility_mounts: u16,
    row: &mut ui::EquipmentRow,
) {
    if let Some(required) = offer.prerequisite {
        row.readout.push(format!(
            "Requires {}{}",
            if offer.slot == ModuleSlot::Drive {
                "fitted "
            } else {
                "owned "
            },
            required.name()
        ));
    }
    if let ModuleKind::Drive(grade) = offer.kind {
        row.readout.push(format!(
            "Spool {}s | Station mass lock {}",
            grade.spool_ticks() / 60,
            grade.mass_lock_distance()
        ));
    }
    if let ModuleKind::Shield(grade) = offer.kind {
        row.readout.push(format!(
            "Capacity {} per bank | Recharge unchanged",
            grade.capacity() / 100
        ));
    }
    if offer.kind == ModuleKind::FuelStorage {
        row.readout
            .push("Adds 7.0 LY of tank fuel; fuel not included".into());
        row.readout.push(format!(
            "Normal {hull}: {} shared utility mounts; global ownership cap 4",
            utility_mounts
        ));
    } else if let ModuleKind::Cabin(grade) = offer.kind {
        row.readout.push(format!(
            "5t | {} places | {}",
            grade.places(),
            if grade.supports_awake() {
                "Awake or stasis"
            } else {
                "Stasis only"
            }
        ));
    }
    if offer.kind == ModuleKind::Ecm {
        row.readout
            .push("Unique utility; 1 shared mount | E.C.M. is distinct from EMP".into());
        row.readout
            .push("Manual field ends owned standard missiles; incoming NPC defence open".into());
    }
}

fn module_rows(
    world: &World,
    modules: &meridian_core::ModularEquipmentSnapshot,
    slot: ModuleSlot,
    tick: u64,
) -> Vec<ui::EquipmentRow> {
    let hull = world.player_hull_kind().source_id();
    let label = match slot {
        ModuleSlot::FrontLaser => "Front laser",
        ModuleSlot::LeftLaser => "Port laser",
        ModuleSlot::RightLaser => "Starboard laser",
        ModuleSlot::RearLaser => "Aft laser",
        ModuleSlot::Energy => "Energy system",
        ModuleSlot::Navigation => "Navigation computer",
        ModuleSlot::Drive => "Hyperspace drive",
        ModuleSlot::Shield => "Shield system",
        ModuleSlot::Targeting => "Targeting computer",
        ModuleSlot::MiningTargeting => "Mining targeting",
        ModuleSlot::SalvageTargeting => "Salvage targeting",
        ModuleSlot::UtilityFuelScoops => "Fuel Scoops",
        ModuleSlot::UtilitySalvageCutter => "Salvage Cutter",
        ModuleSlot::UtilityEcm => "E.C.M. utility",
        ModuleSlot::FuelStorage(_) => "Fuel storage",
        ModuleSlot::PassengerCabin => "Passenger cabins",
    };
    let fitted = if slot == ModuleSlot::PassengerCabin {
        None
    } else {
        modules.items.iter().find(|item| item.slot == Some(slot))
    };
    let mut rows = Vec::new();
    let laser_facing = LASER_MOUNTS
        .iter()
        .find(|(_, _, facing)| ModuleSlot::laser(*facing) == slot)
        .map(|(_, _, facing)| *facing);
    for item in modules.items.iter().filter(|item| {
        if laser_facing.is_some() {
            item.kind.laser_profile().is_some() && item.slot.is_none_or(|fitted| fitted == slot)
        } else {
            item.kind.slot() == slot
        }
    }) {
        let mut row = base_row(item.kind.node(), item.kind.name(), label);
        row.instance = Some(item.id);
        row.owned = 1;
        row.fitted = u32::from(item.slot.is_some());
        row.readout
            .push(crate::xyzzy::provenance(item.provenance).into());
        append_owned_module_readout(world, item, hull, &mut row);
        row.can_store = world
            .review_module(ModuleAction::Store { item: item.id }, tick)
            .is_ok();
        let replacing = if item.kind == ModuleKind::FuelStorage {
            None
        } else {
            fitted.map(|item| item.id)
        };
        row.can_fit = world
            .review_module(module_install(item.id, replacing, laser_facing), tick)
            .is_ok();
        rows.push(row);
    }
    for offer in modules.offers.iter().filter(|offer| {
        if laser_facing.is_some() {
            offer.kind.laser_profile().is_some()
        } else {
            offer.slot == slot
        }
    }) {
        let mut row = base_row(
            offer.kind.node(),
            &format!("{} (purchase)", offer.kind.name()),
            label,
        );
        row.price_tenths = Some(u64::from(offer.price_tenths));
        row.compatibility = format!(
            "Requires technology {} | Current {} | Equipment units {}",
            offer.required_technology, offer.technology, offer.equipment_units
        );
        append_module_offer_readout(offer, hull, modules.utility_mounts_capacity, &mut row);
        let action = module_purchase(offer.kind, laser_facing);
        let admission = world.review_module(action, tick);
        row.can_buy = admission.is_ok();
        row.refusal = admission.err().map(|error| error.to_string());
        rows.push(row);
    }
    rows
}
fn shield_acquisition_rows() -> Vec<ui::EquipmentRow> {
    use meridian_core::ShieldGrade;
    [
        (
            ShieldGrade::AdvancedII,
            "ELITE-rank earned reward or PLUGH-only paid stock",
            "PLUGH source quote 10125.0 CR; unlock and rank paths are not available here",
        ),
        (
            ShieldGrade::Elite,
            "Acquisition-only; explicit XYZZY maximum or test grant",
            "No ordinary shop offer; test access does not create an earned receipt",
        ),
    ]
    .into_iter()
    .map(|(grade, rule, limit)| {
        let mut row = base_row(grade.node(), grade.name(), "Shield source acquisition");
        row.compatibility = rule.into();
        row.readout.push(format!(
            "Capacity {} per bank | Recharge unchanged",
            grade.capacity() / 100
        ));
        row.refusal = Some(limit.into());
        row
    })
    .collect()
}
fn passenger_service_rows(world: &World) -> Result<Vec<ui::EquipmentRow>, String> {
    let journey = world
        .passenger_journey_snapshot()
        .ok_or("No passenger service")?;
    let mut rows = Vec::new();
    for (node, label, action, detail) in [
        (
            "g04-request",
            "Request replies",
            PassengerAction::RequestReplies,
            "Both people evaluate current separate awake cabins and the Renas route.",
        ),
        (
            "g04-board",
            "Board both people",
            PassengerAction::Board,
            "Board the same two consenting people, one per private cabin.",
        ),
        (
            "g04-receive",
            "Renas reception / receive both",
            PassengerAction::Receive,
            "Actual Renas reception awards 610 CR and the first trusted clue once.",
        ),
        (
            "g04-cancel",
            "Avenor custodian / release both",
            PassengerAction::Cancel,
            "Return both original people to Avenor; no payment or clue.",
        ),
    ] {
        let mut row = base_row(node, label, "G04 passenger service");
        row.compatibility = "Avenor to Renas | 3.365 LY | Untimed | No deposit".into();
        let status = match journey.status {
            PassageStatus::Waiting => "Awaiting replies",
            PassageStatus::Refused if journey.reply_is_current => "Refused current offer",
            PassageStatus::Accepted if journey.reply_is_current => "Accepted current offer",
            PassageStatus::Refused | PassageStatus::Accepted => "Reply stale; request again",
            PassageStatus::Aboard => "Aboard in separate private cabins",
            PassageStatus::Delivered => "Received at Renas",
            PassageStatus::Cancelled => "Released to Avenor",
            PassageStatus::Lost => "Lost with the carrier",
        };
        for person in journey.people {
            row.readout.push(format!("{}: {status}", person.name));
        }
        row.readout.push(detail.into());
        if let Some(clue) = journey.clue.and_then(|receipt| receipt.clue_id()) {
            row.readout.push(format!("Trusted clue: {clue}"));
        }
        let review = world.review_module(ModuleAction::Passenger(action), world.snapshot().tick);
        row.can_buy = review.is_ok();
        row.refusal = review.err().map(|error| error.to_string());
        rows.push(row);
    }
    Ok(rows)
}

const RESCUE_ACTIONS: [(&str, &str, meridian_core::RescueAction); 6] = {
    use meridian_core::RescueAction::*;
    [
        ("g08-accept", "DAIN / accept rescue", Accept),
        (
            "g08-care",
            "Transfer recovered capsule to Cedamar care",
            ReceiveCapsule,
        ),
        (
            "g08-replies",
            "Request both survivors’ transport replies",
            RequestReplies,
        ),
        ("g08-board", "Board both consenting survivors", BoardBoth),
        (
            "g08-receive",
            "Celalen / receive both people and their record",
            ReceiveAll,
        ),
        (
            "g08-return",
            "Cedamar / return safely and close",
            ReturnSafely,
        ),
    ]
};
fn rescue_rows(world: &World) -> Vec<ui::EquipmentRow> {
    let state = world.custody_rescue();
    let mut rows = Vec::new();
    for (id, label, action) in RESCUE_ACTIONS {
        let mut row = base_row(id, label, "G08 Consented custody rescue");
        row.compatibility = "Cedamar to Celalen | 1,020 CR on reception".into();
        row.readout.push("Fit targeting, salvage targeting, fuel scoops and two private awake cabins. Keep one tonne free for serial recovery.".into());
        row.readout.push("Select the capsule with the salvage target filter. Centre the lower intake 45 m below and 55 m ahead. Keep relative speed at or below 15 m/s.".into());
        if let Some(journey) = &state {
            append_rescue_readout(journey, &mut row.readout);
        }
        let review = world.review_module(ModuleAction::Rescue(action), world.snapshot().tick);
        row.can_buy = review.is_ok();
        row.refusal = review.err().map(|error| error.to_string());
        rows.push(row);
    }
    rows
}

fn append_rescue_readout(journey: &meridian_core::RescueSnapshot, readout: &mut Vec<String>) {
    for (i, person) in journey.people.iter().enumerate() {
        let location = if journey.paid {
            "Received at Celalen"
        } else if journey.lost {
            "Carrier lost"
        } else if journey.closed {
            "Rescue closed at Cedamar"
        } else if journey.aboard {
            "Aboard"
        } else if journey.destroyed[i] {
            "Original capsule lost"
        } else if journey.in_care[i] {
            "In Cedamar care"
        } else if journey.captured[i] {
            "Capsule in hold"
        } else {
            "In original capsule"
        };
        readout.push(format!(
            "{} | {} | cabin {}",
            person.name, location, journey.cabins[i]
        ));
        if let Some(replies) = journey.replies {
            let status = if journey.reply_is_current {
                format!("{:?}", replies[i].status)
            } else {
                "Request a fresh reply".into()
            };
            readout.push(format!("Transport reply | {status}"));
        }
    }
    if journey.destroyed[2] {
        readout.push("Original emergency record lost".into());
    } else if journey.captured[2] && !journey.closed {
        readout.push("Original emergency record aboard".into());
    }
    if let Some(clue) = journey.clue {
        readout.push(format!("Trusted clue | {clue}"));
    }
}

fn evacuation_rows(world: &World) -> Result<Vec<ui::EquipmentRow>, String> {
    let journey = world
        .evacuation_passengers()
        .ok_or("No registered evacuation service")?;
    let cancel = if journey.status == PassageStatus::Aboard {
        "Avenor care / return all four"
    } else {
        "Avenor office / withdraw the requests"
    };
    let mut rows = Vec::new();
    for (node, label, action) in [
        (
            "g14-request",
            "Request replies",
            PassengerAction::RequestReplies,
        ),
        ("g14-board", "Board all four", PassengerAction::Board),
        (
            "g14-receive",
            "Renas care / receive all four",
            PassengerAction::Receive,
        ),
        ("g14-cancel", cancel, PassengerAction::Cancel),
    ] {
        let mut row = base_row(node, label, "G14 Registered orbital evacuation");
        row.compatibility = "Avenor to Renas | 3.365 LY | 1,065 CR on reception".into();
        row.readout.push("Avenor's residential wing needs a life-support overhaul. Four residents seek passage to Renas care.".into());
        row.readout
            .push("Fit four separate working awake cabins (20 t and four equipment units).".into());
        for (i, person) in journey.people.iter().enumerate() {
            let status = match journey.status {
                PassageStatus::Waiting => "Waiting at Avenor".into(),
                PassageStatus::Refused | PassageStatus::Accepted if !journey.reply_is_current => {
                    "Reply expired. Request fresh replies.".into()
                }
                PassageStatus::Accepted => format!(
                    "Accepted cabin {}",
                    journey
                        .replies
                        .and_then(|r| r[i].cabin)
                        .ok_or("Missing private cabin")?
                ),
                PassageStatus::Refused => "Refused the current offer".into(),
                PassageStatus::Aboard => format!(
                    "Aboard in cabin {}",
                    journey.cabins.ok_or("Missing occupied cabin")?[i]
                ),
                PassageStatus::Delivered => "Received at Renas".into(),
                PassageStatus::Cancelled => "In Avenor care".into(),
                PassageStatus::Lost => "Lost with the carrier".into(),
            };
            row.readout.push(format!("{} | {status}", person.name));
        }
        if let Some(clue) = journey.terminal.and_then(|receipt| receipt.clue_id()) {
            row.readout.push(format!("Trusted clue | {clue}"));
        }
        let review = world.review_module(
            ModuleAction::OrbitalEvacuation(action),
            world.snapshot().tick,
        );
        row.can_buy = review.is_ok();
        row.refusal = review.err().map(|error| error.to_string());
        rows.push(row);
    }
    Ok(rows)
}

fn orbital_outlook_rows(world: &World) -> Result<Vec<ui::EquipmentRow>, String> {
    let journey = world
        .outlook_passengers()
        .ok_or("No Orbital Outlook service")?;
    Ok([
        ("g05-request", "SOREL / request replies", PassengerAction::RequestReplies),
        ("g05-board", "Board both people", PassengerAction::Board),
        ("g05-receive", "Avenor return care / receive both", PassengerAction::Receive),
        ("g05-cancel", "Avenor return care / release both", PassengerAction::Cancel),
    ].into_iter().map(|(node, label, action)| {
        let mut row = base_row(node, label, "G05 Three-view Orbital Outlook");
        row.compatibility = "Avenor–Renas–Avenor | 870 CR | No deposit or deadline".into();
        let status = if journey.status == PassageStatus::Accepted && !journey.reply_is_current {
            "Replies expired".into()
        } else {
            format!("{:?}", journey.status)
        };
        for person in journey.people {
            row.readout.push(format!("{}: {status}", person.name));
        }
        row.readout.push(format!("{} of 3 readings", world.outlook_reading_count()));
        if world.outlook_unread_marker_lost() {
            row.readout.push("An unread marker was destroyed. Return both people to Avenor care.".into());
        }
        row.readout.push("Use fitted targeting and the front view. Observe the three Renas markers in order for 12 seconds each, then return both passengers to Avenor.".into());
        if let Some(clue) = journey.clue.and_then(|receipt| receipt.clue_id()) {
            row.readout.push(format!("Trusted clue: {clue}"));
        }
        let review = world.review_module(ModuleAction::OrbitalOutlook(action), world.snapshot().tick);
        row.can_buy = review.is_ok();
        row.refusal = review.err().map(|error| error.to_string());
        row
    }).collect())
}
fn append_pylon_slots(
    slots: &mut Vec<ui::EquipmentSlot>,
    ammo: &meridian_core::AmmunitionSnapshot,
) {
    for pylon in 0..ammo.capacity {
        let occupied = ammo
            .items
            .iter()
            .any(|i| !i.consumed && i.pylon == Some(pylon));
        slots.push(ui::EquipmentSlot {
            id: format!("pylon-{pylon}"),
            label: format!("Pylon {}", pylon + 1),
            fitted: if occupied { "Missile" } else { "Empty" }.into(),
            available: true,
        });
    }
}
fn passenger_board_rows(
    world: &World,
    slot: &str,
) -> Result<Option<Vec<ui::EquipmentRow>>, String> {
    Ok(Some(match slot {
        "passenger-service" => passenger_service_rows(world)?,
        "custody-rescue" => rescue_rows(world),
        "orbital-evacuation" => evacuation_rows(world)?,
        "orbital-outlook" => orbital_outlook_rows(world)?,
        _ => return Ok(None),
    }))
}

fn initial_equipment_row(rows: &[ui::EquipmentRow]) -> usize {
    rows.iter()
        .position(|row| {
            row.can_buy
                && matches!(
                    row.node.as_str(),
                    "g04-receive" | "g05-receive" | "g08-receive" | "g14-receive"
                )
        })
        .unwrap_or(0)
}

fn equipment_panel(
    world: &World,
    selected: &str,
    feedback: &str,
) -> Result<ui::EquipmentPanel, String> {
    let equipment = world.equipment_snapshot().ok_or("No equipment account")?;
    let modules = world
        .modular_equipment_snapshot()
        .ok_or("No module inventory")?;
    let ammo = world.ammunition_snapshot().ok_or("No missile inventory")?;
    let tick = world.snapshot().tick;
    let slots = equipment_slots(world, &equipment, &modules, &ammo)?;
    let rows = selected_equipment_rows(world, selected, &equipment, &modules, &ammo, tick)?;
    Ok(ui::EquipmentPanel {
        selected_slot: selected.into(),
        slots,
        rows,
        equipment_units: [
            u32::from(modules.equipment_units_used),
            u32::from(modules.equipment_units_capacity),
        ],
        utility_mounts: [
            u32::from(modules.utility_mounts_used),
            u32::from(modules.utility_mounts_capacity),
        ],
        assigned_crew: None,
        required_crew: None,
        feedback: feedback.into(),
    })
}

fn fitted_module_slot(
    modules: &meridian_core::ModularEquipmentSnapshot,
    id: &str,
    label: &str,
    slot: ModuleSlot,
) -> ui::EquipmentSlot {
    ui::EquipmentSlot {
        id: id.into(),
        label: label.into(),
        fitted: modules
            .items
            .iter()
            .find(|item| item.slot == Some(slot))
            .map_or("Empty", |item| item.kind.name())
            .into(),
        available: true,
    }
}

fn equipment_slots(
    world: &World,
    equipment: &equipment::Snapshot,
    modules: &meridian_core::ModularEquipmentSnapshot,
    ammo: &meridian_core::AmmunitionSnapshot,
) -> Result<Vec<ui::EquipmentSlot>, String> {
    let mut slots: Vec<_> = LASER_MOUNTS
        .iter()
        .filter(|(_, _, facing)| *facing == FlightView::Front || world.xyzzy_medusa_active())
        .map(|&(id, label, facing)| ui::EquipmentSlot {
            id: id.into(),
            label: label.into(),
            fitted: modules
                .items
                .iter()
                .find(|item| item.slot == Some(ModuleSlot::laser(facing)))
                .map_or("Empty", |item| item.kind.name())
                .into(),
            available: true,
        })
        .collect();
    slots.push(ui::EquipmentSlot {
        id: "cargo-expansion".into(),
        label: "Cargo expansion".into(),
        fitted: if equipment.owned.is_some_and(|i| i.fitted) {
            equipment.definition.name
        } else {
            "Empty"
        }
        .into(),
        available: true,
    });
    slots.extend(
        [
            ("energy", "Energy system", ModuleSlot::Energy),
            ("navigation", "Navigation computer", ModuleSlot::Navigation),
            ("drive", "Hyperspace drive", ModuleSlot::Drive),
            ("shield", "Shield system", ModuleSlot::Shield),
        ]
        .into_iter()
        .map(|(id, label, slot)| fitted_module_slot(modules, id, label, slot)),
    );
    slots.push(ui::fuel_scoops::slot(world)?);
    slots.push(ui::emp::slot(world));
    slots.push(ui::EquipmentSlot {
        id: "passenger-cabins".into(),
        label: "Passenger cabins".into(),
        fitted: format!(
            "{} fitted",
            modules
                .items
                .iter()
                .filter(|item| item.slot == Some(ModuleSlot::PassengerCabin))
                .count()
        ),
        available: true,
    });
    slots.push(ui::EquipmentSlot {
        id: "passenger-service".into(),
        label: "G04 passenger service".into(),
        fitted: world
            .passenger_journey_snapshot()
            .map_or("Unavailable".into(), |snapshot| {
                format!("{:?}", snapshot.status)
            }),
        available: true,
    });
    slots.push(ui::EquipmentSlot {
        id: dispatch::BOARD.into(),
        label: dispatch::TITLE.into(),
        fitted: if world
            .dispatch_records()
            .last()
            .is_some_and(|record| record.terminal.is_none())
        {
            "Record aboard"
        } else {
            "Contract board"
        }
        .into(),
        available: true,
    });
    slots.push(ui::EquipmentSlot {
        id: bonded::BOARD.into(),
        label: bonded::TITLE.into(),
        available: true,
        fitted: world
            .bonded_records()
            .last()
            .filter(|r| r.remaining() > 0)
            .map_or_else(
                || "Contract board".into(),
                |r| format!("{} t aboard", r.remaining()),
            ),
    });
    slots.push(ui::EquipmentSlot {
        id: "orbital-outlook".into(),
        label: "G05 Three-view Orbital Outlook".into(),
        fitted: format!("{}/3 readings", world.outlook_reading_count()),
        available: true,
    });
    slots.push(ui::EquipmentSlot {
        id: "orbital-evacuation".into(),
        label: "G14 Registered orbital evacuation".into(),
        fitted: world
            .evacuation_passengers()
            .map_or_else(|| "Unavailable".into(), |s| format!("{:?}", s.status)),
        available: true,
    });
    if world.custody_rescue().is_some()
        || world
            .current_dock_context()
            .is_some_and(|dock| dock.system() == SystemId::CEDAMAR)
    {
        slots.push(ui::EquipmentSlot {
            id: "custody-rescue".into(),
            label: "G08 Consented custody rescue".into(),
            fitted: "Cedamar rescue office".into(),
            available: true,
        });
    }
    append_pylon_slots(&mut slots, ammo);
    for (id, label, slot) in [
        ("targeting", "Targeting computer", ModuleSlot::Targeting),
        (
            "targeting-mining",
            "Mining targeting",
            ModuleSlot::MiningTargeting,
        ),
        (
            "targeting-salvage",
            "Salvage targeting",
            ModuleSlot::SalvageTargeting,
        ),
    ] {
        slots.push(fitted_module_slot(modules, id, label, slot));
    }
    let fitted_tanks = modules
        .items
        .iter()
        .filter(|item| item.kind == ModuleKind::FuelStorage && item.slot.is_some())
        .count();
    let fuel = world.snapshot().navigation.ok_or("No fuel account")?;
    slots.push(ui::EquipmentSlot {
        id: "fuel-storage".into(),
        label: "Fuel storage".into(),
        fitted: format!(
            "{fitted_tanks} fitted | {:.1}/{:.1} LY fuel",
            f32::from(fuel.fuel_units) / 10.0,
            f32::from(fuel.fuel_capacity_units) / 10.0
        ),
        available: true,
    });
    slots.push(fitted_module_slot(
        modules,
        "utility-ecm",
        "E.C.M. utility",
        ModuleSlot::UtilityEcm,
    ));
    slots.push(fitted_module_slot(
        modules,
        "utility-salvage-cutter",
        "Salvage Cutter",
        ModuleSlot::UtilitySalvageCutter,
    ));
    Ok(slots)
}

fn selected_equipment_rows(
    world: &World,
    selected: &str,
    equipment: &equipment::Snapshot,
    modules: &meridian_core::ModularEquipmentSnapshot,
    ammo: &meridian_core::AmmunitionSnapshot,
    tick: u64,
) -> Result<Vec<ui::EquipmentRow>, String> {
    let module_slot = match selected {
        "energy" => Some(ModuleSlot::Energy),
        "navigation" => Some(ModuleSlot::Navigation),
        "drive" => Some(ModuleSlot::Drive),
        "shield" => Some(ModuleSlot::Shield),
        "fuel-storage" => Some(ModuleSlot::FuelStorage(0)),
        "passenger-cabins" => Some(ModuleSlot::PassengerCabin),
        "utility-ecm" => Some(ModuleSlot::UtilityEcm),
        "utility-salvage-cutter" => Some(ModuleSlot::UtilitySalvageCutter),
        "targeting" => Some(ModuleSlot::Targeting),
        "targeting-mining" => Some(ModuleSlot::MiningTargeting),
        "targeting-salvage" => Some(ModuleSlot::SalvageTargeting),
        _ => laser_facing(selected)
            .filter(|facing| *facing == FlightView::Front || world.xyzzy_medusa_active())
            .map(ModuleSlot::laser),
    };
    if let Some(slot) = module_slot {
        let mut rows = module_rows(world, modules, slot, tick);
        if slot == ModuleSlot::Shield {
            rows.extend(shield_acquisition_rows());
        }
        return Ok(rows);
    }
    if let Some(rows) = passenger_board_rows(world, selected)? {
        return Ok(rows);
    }
    let rows = match selected {
        bonded::BOARD => bonded::rows(world),
        dispatch::BOARD => dispatch::rows(world),
        ui::emp::SLOT => ui::emp::rows(world),
        ui::fuel_scoops::SLOT => scoop_service_rows(world)?,
        "cargo-expansion" => vec![cargo_expansion_row(world, equipment)],
        _ => {
            let pylon = selected
                .strip_prefix("pylon-")
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|n| *n < ammo.capacity)
                .ok_or("Unknown hull fitting slot")?;
            pylon_rows(world, ammo, pylon, tick)?
        }
    };
    Ok(rows)
}

fn scoop_service_rows(world: &World) -> Result<Vec<ui::EquipmentRow>, String> {
    let mut rows = ui::fuel_scoops::rows(world)?;
    for (serial, operation) in world.held_repair_units() {
        let mut row = base_row(
            "cedamar-repair-loan",
            &format!("Cedamar scoop controller {serial}"),
            "Repair loan",
        );
        row.owned = 1;
        row.compatibility = "Transport only | 2 tonnes".into();
        row.refusal = Some("This controller belongs to its Cedamar owner".into());
        row.readout.push(operation.map_or_else(||"Failed: open relay. Service at Celalen workshop.".into(),
            |revision|format!("Operational: relay continuity restored (operation {revision}). Return to Cedamar.")));
        rows.push(row);
    }
    Ok(rows)
}

fn cargo_expansion_row(world: &World, equipment: &equipment::Snapshot) -> ui::EquipmentRow {
    let mut row = base_row(
        equipment.definition.id,
        equipment.definition.name,
        "Cargo utility",
    );
    row.instance = equipment.owned.map(|i| u64::from(i.id.serial()));
    row.owned = u32::from(equipment.owned.is_some());
    row.fitted = u32::from(equipment.owned.is_some_and(|i| i.fitted));
    if let Some(item) = equipment.owned {
        row.readout.push(
            if item.xyzzy {
                "XYZZY grant; no paid purchase"
            } else {
                "Paid cargo bay; original receipt retained"
            }
            .into(),
        );
    }
    row.price_tenths = equipment
        .owned
        .is_none()
        .then_some(u64::from(equipment.definition.price_tenths));
    row.compatibility = format!(
        "Hold {}/{} tonnes; fitted expansion adds {} tonnes",
        equipment.used_tonnes,
        equipment.hold_capacity_tonnes,
        equipment.definition.extra_hold_tonnes
    );
    row.can_buy = equipment.owned.is_none()
        && equipment.service_available
        && equipment
            .current_offer
            .is_some_and(|o| o.purchase_available)
        && world
            .credits_tenths()
            .is_some_and(|c| c >= equipment.definition.price_tenths)
        && world.cargo_bay_mount_available(equipment::Command::PurchaseCargoBay);
    row.can_store = equipment.service_available
        && equipment.owned.is_some_and(|i| i.fitted)
        && equipment.used_tonnes <= equipment.definition.base_hold_tonnes;
    row.can_fit = equipment.service_available
        && equipment.owned.is_some_and(|i| {
            !i.fitted && world.cargo_bay_mount_available(equipment::Command::FitCargoBay(i.id))
        });
    row
}

fn pylon_rows(
    world: &World,
    ammo: &meridian_core::AmmunitionSnapshot,
    pylon: u8,
    tick: u64,
) -> Result<Vec<ui::EquipmentRow>, String> {
    let mut rows = Vec::new();
    for item in ammo
        .items
        .iter()
        .filter(|i| !i.consumed && (i.pylon == Some(pylon) || i.pylon.is_none()))
    {
        let mut row = base_row(ammo.node, ammo.name, "Missile pylon");
        row.instance = Some(item.item);
        row.owned = 1;
        row.fitted = u32::from(item.pylon.is_some());
        row.compatibility = format!("Owned missile | Pylon {}", pylon + 1);
        row.readout.push(
            if item.xyzzy {
                "XYZZY finite missile; no paid purchase"
            } else if item.purchase.is_some() {
                "Paid finite missile; original receipt retained"
            } else {
                "Born finite missile"
            }
            .into(),
        );
        row.can_store = world
            .review_ammunition(AmmunitionAction::Store { item: item.item }, tick)
            .is_ok();
        row.can_fit = world
            .review_ammunition(
                AmmunitionAction::Refit {
                    item: item.item,
                    pylon,
                },
                tick,
            )
            .is_ok();
        rows.push(row);
    }
    let mut row = base_row(ammo.node, "Missile (purchase)", "Missile pylon");
    row.price_tenths = Some(u64::from(ammo.price_tenths));
    let rounds = world.missile_rounds().ok_or("No pylon fit")?;
    let next = rounds.iter().position(Option::is_none);
    row.compatibility = next.map_or_else(
        || "All pylons occupied".into(),
        |n| format!("A purchase fits the first free pylon ({})", n + 1),
    );
    let admission = world.review_ammunition(AmmunitionAction::Purchase, tick);
    row.can_buy = next == Some(usize::from(pylon)) && admission.is_ok();
    row.refusal = admission.err().map(|e| e.to_string());
    rows.push(row);
    Ok(rows)
}

#[cfg(test)]
mod secret_ui_tests {
    use super::*;
    use crate::profile::tests::{TestDirectory, open};
    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|error| panic!("{error:?}"))
    }
    #[test]
    fn fuel_storage_rows_show_actual_count_capacity_and_repeatable_identity() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(ok(profile.new_commander(99037)));
        let panel = ok(equipment_panel(&profile.world, "fuel-storage", ""));
        assert!(
            panel
                .rows
                .iter()
                .any(|row| row.price_tenths == Some(20_000) && !row.can_buy)
        );
        ok(profile.xyzzy(meridian_core::XyzzyAction::MaximumFuelStorage));
        let panel = ok(equipment_panel(&profile.world, "fuel-storage", ""));
        assert_eq!(panel.utility_mounts, [7, 3]);
        let slot = panel
            .slots
            .iter()
            .find(|slot| slot.id == "fuel-storage")
            .unwrap_or_else(|| panic!("tank slot"));
        assert!(slot.fitted.contains("4 fitted"));
        assert!(slot.fitted.contains("41.0/41.0"));
        let owned = panel
            .rows
            .iter()
            .filter(|row| row.instance.is_some())
            .collect::<Vec<_>>();
        assert_eq!(owned.len(), 4);
        assert!(owned.iter().all(|row| row.fitted == 1
            && !row.can_store
            && row.readout.iter().any(|line| line.contains("XYZZY grant"))));
        assert!(
            equipment_action(
                &profile.world,
                ModuleKind::FuelStorage.node(),
                None,
                "shield",
                ui::EquipmentOperation::Buy
            )
            .is_err()
        );
    }
    #[test]
    fn actual_equipment_panels_keep_born_paid_and_xyzzy_provenance_distinct() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(ok(profile.new_commander(99036)));
        ok(profile.xyzzy(meridian_core::XyzzyAction::Enter));
        for slot in [
            "front-laser",
            "energy",
            "navigation",
            "shield",
            "targeting",
            "utility-fuelScoops",
            "cargo-expansion",
            "pylon-8",
        ] {
            let panel = ok(equipment_panel(&profile.world, slot, ""));
            assert!(
                panel
                    .rows
                    .iter()
                    .any(|row| row.owned == 1
                        && row.readout.iter().any(|line| line.contains("XYZZY"))),
                "{slot}"
            );
        }
        ok(profile.command(crate::session::Action::Module(
            ModuleAction::PurchaseMiningLaser,
        )));
        let front = ok(equipment_panel(&profile.world, "front-laser", ""));
        assert!(
            front
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::MiningLaser.node()
                    && row.readout.iter().any(|line| line.contains("Paid module")))
        );
        assert!(
            front
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::PulseLaser.node()
                    && row.readout.iter().any(|line| line.contains("Born module")))
        );
        assert!(
            front
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::NavalLaser.node()
                    && row.readout.iter().any(|line| line.contains("XYZZY grant")))
        );
    }
}

/// Menu shortcuts are scoped to the current screen and never become flight commands.
pub fn key(code: winit::keyboard::KeyCode, shift: bool, screen: ui::Screen) -> Option<ui::Key> {
    use ui::Key as K;
    use winit::keyboard::KeyCode as C;
    Some(match code {
        C::KeyO if screen == ui::Screen::System && shift => K::CancelRecorder,
        C::KeyO if screen == ui::Screen::System => K::RecorderDesk,
        C::KeyU if screen == ui::Screen::System && !shift => K::ReliefDesk,
        C::KeyI if screen == ui::Screen::System && !shift => K::Seeds,
        C::KeyK if screen == ui::Screen::System => K::Clinic,
        C::KeyJ if screen == ui::Screen::System && !shift => K::RepairDesk,
        C::Tab if shift => K::PreviousTab,
        C::Tab => K::NextTab,
        C::Escape | C::KeyB if !shift => K::Back,
        C::Enter => K::Confirm,
        C::ArrowLeft if screen == ui::Screen::Trading && shift => K::QuantityLessTen,
        C::ArrowRight if screen == ui::Screen::Trading && shift => K::QuantityMoreTen,
        C::ArrowLeft if screen == ui::Screen::Trading => K::QuantityLess,
        C::ArrowRight if screen == ui::Screen::Trading => K::QuantityMore,
        C::ArrowUp => K::Previous,
        C::ArrowDown => K::Next,
        C::PageUp => K::PagePrevious,
        C::PageDown => K::PageNext,
        C::Slash => K::Search,
        C::Backspace => K::Erase,
        C::Delete => K::ClearSearch,
        C::KeyG if !shift && matches!(screen, ui::Screen::Galaxy | ui::Screen::System) => {
            K::TradeBenchmark
        }
        C::KeyG if shift => K::Sell,
        C::KeyG => K::Buy,
        C::KeyF if screen == ui::Screen::Trading && !shift => K::Refuel,
        C::KeyY => K::Fit,
        C::KeyU => K::Store,
        C::KeyO => K::Options,
        C::KeyD => K::Details,
        C::ArrowRight | C::BracketRight if screen == ui::Screen::Equipment => K::NextSlot,
        C::ArrowLeft | C::BracketLeft if screen == ui::Screen::Equipment => K::PreviousSlot,
        C::BracketRight => K::NextGalaxy,
        C::BracketLeft => K::PreviousGalaxy,
        C::KeyL => K::LocalChart,
        C::KeyP if screen == ui::Screen::Galaxy => K::ProfitScan,
        C::KeyR if screen == ui::Screen::Showroom => K::Rotate,
        C::KeyR => K::Route,
        C::Space if screen == ui::Screen::Showroom => K::Rotate,
        C::KeyA if screen == ui::Screen::Showroom => K::NextAxis,
        C::ArrowLeft if screen == ui::Screen::Showroom => K::TurnLeft,
        C::ArrowRight if screen == ui::Screen::Showroom => K::TurnRight,
        C::Home if screen == ui::Screen::Showroom => K::ResetView,
        C::Home => K::CurrentLocation,
        C::KeyC => K::Compare,
        C::KeyB if shift => K::PinBaseline,
        C::KeyV => K::CurrentShip,
        C::KeyX => K::Exchange,
        C::KeyN => K::NextBody,
        C::KeyM => K::PreviousBody,
        C::KeyT => K::BodyRoute,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::{TestDirectory, open};
    fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
        value.unwrap_or_else(|e| panic!("{e:?}"))
    }
    fn start() -> (TestDirectory, Profile, Docked) {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(ok(profile.new_commander(89811)));
        let mut menu = ok(Docked::new(&profile.world));
        ok(menu.open(&profile.world, ui::Screen::Trading));
        (directory, profile, menu)
    }

    #[test]
    fn passenger_boards_only_focus_authorised_receptions() {
        for node in ["g04-receive", "g05-receive", "g08-receive", "g14-receive"] {
            let mut rows = [
                base_row("request", "", ""),
                base_row("cancel", "", ""),
                base_row(node, "", ""),
            ];
            rows[1].can_buy = true;
            assert_eq!(initial_equipment_row(&rows), 0);
            rows[2].can_buy = true;
            assert_eq!(initial_equipment_row(&rows), 2);
        }
        assert_eq!(initial_equipment_row(&[]), 0);
    }

    #[test]
    fn local_mining_chart_selects_a_cue_without_publishing_world_state() {
        let (_directory, mut profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::System));
        let before = ok(profile.world.save_bytes());

        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::NextBody)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::BodyRoute)));

        let cue = menu
            .mining_cue(&profile.world)
            .unwrap_or_else(|| panic!("selected real asteroid cue"));
        assert!(cue.starts_with("Field 4, rock 0"));
        assert!(cue.contains("[4000, 0, 7000]"));
        let viewport = ok(ui::Viewport::new(640.0, 360.0).ok_or("minimum viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        let footer = "0 COMMANDER | H / ? HELP | Local cue: Field 4, rock 0";
        assert!(frame.labels.iter().any(|label| label.text == footer));
        menu.close();
        assert_eq!(menu.mining_cue(&profile.world), Some(cue));
        let local_id = menu.local_cue.unwrap_or_else(|| panic!("selected body"));
        menu.local_cue = Some(ui::NavigationBodyId {
            system: SystemId::RENAS,
            ..local_id
        });
        ok(menu.open(&profile.world, ui::Screen::System));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        assert!(
            !frame
                .labels
                .iter()
                .any(|label| label.text.contains("Local cue:"))
        );
        assert_eq!(ok(profile.world.save_bytes()), before);

        let cold = ok(World::from_save_bytes(&before));
        assert_eq!(ok(Docked::new(&cold)).mining_cue(&cold), None);
    }

    #[test]
    fn bulk_market_review_and_atomic_publication_continue_exactly() {
        let (directory, mut profile, mut menu) = start();
        let before = ok(profile.world.save_bytes());
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::QuantityMoreTen)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert!(
            menu.pending.as_ref().is_some_and(|p| p
                .view
                .details
                .iter()
                .any(|s| s.contains("11 t")))
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(
            profile.world.commodity_quantity(CommodityId::Food),
            Some(11)
        );
        assert_visible_feedback(&mut menu, &profile, "Bought 11 t Food");
        let saved = ok(profile.world.save_bytes());
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            saved
        );
        drop(profile);
        let mut cold = open(&directory.0);
        ok(cold.continue_saved());
        // Continue uses the same cold session review rebind as direct decoding.
        let decoded = ok(World::from_save_bytes(&saved));
        assert_eq!(ok(cold.world.save_bytes()), ok(decoded.save_bytes()));
        assert_eq!(cold.world.commodity_quantity(CommodityId::Food), Some(11));
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            saved
        );
    }

    #[test]
    fn bulk_market_failed_writer_preserves_previous_save_and_all_live_units() {
        let (directory, mut profile, mut menu) = start();
        ok(profile.save());
        let file = directory.0.join("commander.meridian");
        let backup = directory.0.join("bulk-before-save");
        let before = ok(profile.world.save_bytes());
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::QuantityMoreTen)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        present(&mut menu, &profile);
        ok(std::fs::rename(&file, &backup));
        ok(std::fs::create_dir(&file));
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert_eq!(ok(std::fs::read(&backup)), before);
        ok(std::fs::remove_dir(&file));
        ok(std::fs::rename(&backup, &file));
    }
    #[test]
    fn bulk_market_confirm_rejects_stale_account_and_market_after_a_real_purchase() {
        let (directory, mut profile, mut menu) = start();
        let path = directory.0.join("commander.meridian");
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::QuantityMoreTen)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        assert!(menu.pending.is_some());

        // An ordinary purchase commits while the bulk review is still open.
        ok(profile.command(Action::StationService(station_services::Command::BuyFood)));
        let current = ok(profile.world.save_bytes());
        assert_eq!(ok(std::fs::read(&path)), current);
        assert_eq!(profile.world.commodity_quantity(CommodityId::Food), Some(1));

        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(menu.pending.is_none());
        assert_eq!(menu.feedback, "Values changed; open a fresh review");
        assert_eq!(ok(profile.world.save_bytes()), current);
        assert_eq!(ok(std::fs::read(&path)), current);

        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(
            profile.world.commodity_quantity(CommodityId::Food),
            Some(12)
        );
        assert_eq!(ok(std::fs::read(&path)), ok(profile.world.save_bytes()));
    }

    fn present(menu: &mut Docked, profile: &Profile) {
        let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        menu.presented(frame);
    }
    fn assert_visible_feedback(menu: &mut Docked, profile: &Profile, expected: &str) {
        let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        let label = frame
            .labels
            .iter()
            .find(|l| l.text.contains(expected))
            .unwrap_or_else(|| panic!("Missing visible feedback: {expected}"));
        assert!(label.at[0] >= label.clip.x && label.at[1] >= label.clip.y);
        assert!(label.at[1] + 9.0 <= label.clip.y + label.clip.height);
        assert!(label.text.chars().count() <= (label.clip.width / 7.5).floor() as usize);
        menu.presented(frame);
    }
    fn fit_paid_tank(profile: &mut Profile) {
        ok(profile.xyzzy(meridian_core::XyzzyAction::Enter));
        let scoop = profile
            .world
            .modular_equipment_snapshot()
            .and_then(|snapshot| {
                snapshot
                    .items
                    .into_iter()
                    .find(|item| item.kind == ModuleKind::FuelScoops && item.slot.is_some())
            })
            .unwrap_or_else(|| panic!("fitted scoop"));
        ok(profile.command(Action::Module(ModuleAction::Store { item: scoop.id })));
        ok(profile.command(Action::Module(ModuleAction::Purchase {
            kind: ModuleKind::FuelStorage,
        })));
    }
    #[test]
    fn system_repair_shortcut_leaves_pause_and_shift_journal_available() {
        use winit::keyboard::KeyCode;
        assert_eq!(
            key(KeyCode::KeyJ, false, ui::Screen::System),
            Some(ui::Key::RepairDesk)
        );
        assert_eq!(key(KeyCode::KeyJ, true, ui::Screen::System), None);
        assert_eq!(key(KeyCode::KeyP, false, ui::Screen::System), None);
    }

    #[test]
    fn market_refuel_key_pays_for_actual_tank_and_preserves_identity() {
        use winit::keyboard::KeyCode;
        let (directory, mut profile, mut menu) = start();
        fit_paid_tank(&mut profile);
        let before_modules = profile.world.modular_equipment_snapshot();
        let before_cash = profile.world.credits_tenths().unwrap_or_default();
        let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        assert!(frame.labels.iter().any(|label| label.text == "Refuel (F)"));
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "Fuel 13.0/20.0 LY | Refuel 14.0 CR")
        );
        assert!(
            frame
                .hits
                .iter()
                .any(|hit| hit.control == ui::Control::Key(ui::Key::Refuel) && hit.enabled)
        );
        menu.presented(frame);
        assert_eq!(key(KeyCode::KeyF, false, ui::Screen::Equipment), None);
        assert_eq!(key(KeyCode::KeyF, true, ui::Screen::Trading), None);
        let refuel = key(KeyCode::KeyF, false, ui::Screen::Trading)
            .unwrap_or_else(|| panic!("Market F binding"));

        let tick = profile.world.snapshot().tick;
        ok(profile.world.request_pause(true, tick));
        present(&mut menu, &profile);
        let paused = ok(profile.world.save_bytes());
        ok(menu.input(&mut profile, ui::Input::Key(refuel)));
        assert_visible_feedback(&mut menu, &profile, "Resume before refuelling");
        assert_eq!(ok(profile.world.save_bytes()), paused);
        ok(profile.world.request_pause(false, tick));
        present(&mut menu, &profile);
        let before = ok(profile.world.save_bytes());

        // A different pending review cannot be bypassed by the fuel shortcut.
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(refuel)));
        assert_eq!(ok(profile.world.save_bytes()), before);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Back)));
        present(&mut menu, &profile);

        // Refuelling uses Profile's durable transaction, not a direct world mutation.
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("previous-save");
        let disk_before = ok(std::fs::read(&path));
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        assert!(menu.input(&mut profile, ui::Input::Key(refuel)).is_err());
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert_eq!(ok(std::fs::read(&backup)), disk_before);
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(refuel)));
        assert_eq!(profile.world.credits_tenths(), Some(before_cash - 140));
        let nav = profile
            .world
            .snapshot()
            .navigation
            .unwrap_or_else(|| panic!("navigation"));
        assert_eq!((nav.fuel_units, nav.fuel_capacity_units), (200, 200));
        assert_eq!(profile.world.modular_equipment_snapshot(), before_modules);
        let disk = ok(std::fs::read(&path));
        assert_eq!(disk, ok(profile.world.save_bytes()));
        let recovered = ok(World::from_save_bytes(&disk));
        // Continue advances the mission epoch and review sequence deliberately. Compare the
        // authoritative recovered game facts, not a new serialization of the invalidated session.
        assert_eq!(recovered.snapshot().navigation, Some(nav));
        assert_eq!(recovered.credits_tenths(), Some(before_cash - 140));
        assert_eq!(recovered.modular_equipment_snapshot(), before_modules);
        assert_eq!(recovered.commander_id(), profile.world.commander_id());
        assert_eq!(recovered.player_ship_id(), profile.world.player_ship_id());
        assert_eq!(
            recovered.current_dock_context(),
            profile.world.current_dock_context()
        );
        assert_eq!(
            recovered.service_snapshot(),
            profile.world.service_snapshot()
        );

        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        let hit = frame
            .hits
            .iter()
            .find(|hit| hit.control == ui::Control::Key(refuel))
            .unwrap_or_else(|| panic!("refuel control"));
        assert!(!hit.enabled);
        let point = [hit.bounds.x + 5.0, hit.bounds.y + 5.0];
        menu.presented(frame);
        let full = ok(profile.world.save_bytes());
        ok(menu.input(&mut profile, ui::Input::Click(point)));
        assert_visible_feedback(&mut menu, &profile, "Fuel tank is already full");
        ok(menu.input(&mut profile, ui::Input::Key(refuel)));
        assert_eq!(ok(profile.world.save_bytes()), full);
        assert_eq!(ok(std::fs::read(&path)), full);
    }
    #[test]
    fn market_pointer_refuel_uses_the_same_paid_command() {
        let (_directory, mut profile, mut menu) = start();
        fit_paid_tank(&mut profile);
        let before_modules = profile.world.modular_equipment_snapshot();
        let cash = profile.world.credits_tenths().unwrap_or_default();
        let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        let hit = frame
            .hits
            .iter()
            .find(|hit| hit.control == ui::Control::Key(ui::Key::Refuel) && hit.enabled)
            .unwrap_or_else(|| panic!("enabled refuel control"));
        let point = [hit.bounds.x + 5.0, hit.bounds.y + 5.0];
        menu.presented(frame);
        ok(menu.input(&mut profile, ui::Input::Click(point)));
        assert_eq!(profile.world.credits_tenths(), Some(cash - 140));
        assert_eq!(
            profile
                .world
                .snapshot()
                .navigation
                .map(|nav| nav.fuel_units),
            Some(200)
        );
        assert_eq!(profile.world.modular_equipment_snapshot(), before_modules);
    }
    #[test]
    fn trading_writer_failure_is_visible_and_preserves_live_and_disk_state() {
        let (directory, mut profile, mut menu) = start();
        ok(profile.save());
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("previous-save");
        let before = ok(profile.world.save_bytes());
        let previous = ok(std::fs::read(&path));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        present(&mut menu, &profile);
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert!(menu.pending.is_none());
        let expected: String = menu.feedback.chars().take(24).collect();
        assert!(!expected.is_empty());
        assert_visible_feedback(&mut menu, &profile, &expected);
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert_eq!(ok(std::fs::read(&backup)), previous);
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
        assert_eq!(ok(std::fs::read(&path)), previous);
    }
    #[test]
    fn absent_cargo_sale_refusal_is_visible_on_trading() {
        let (_directory, mut profile, mut menu) = start();
        let before = ok(profile.world.save_bytes());
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Sell)));
        assert!(menu.pending.is_some());
        present(&mut menu, &profile);
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        let expected: String = menu.feedback.chars().take(24).collect();
        assert!(!expected.is_empty());
        assert_visible_feedback(&mut menu, &profile, &expected);
        assert_eq!(ok(profile.world.save_bytes()), before);
    }
    #[test]
    fn independent_work_target_slots_project_shop_and_secret_fits() {
        let (_directory, mut profile, _) = start();
        for (slot, node, price) in [
            ("targeting-mining", "Targeting: Mining Module", 20_000),
            ("targeting-salvage", "Targeting: Salvage Module", 40_000),
        ] {
            let panel = ok(equipment_panel(&profile.world, slot, ""));
            let offer = panel
                .rows
                .iter()
                .find(|row| row.node == node)
                .unwrap_or_else(|| panic!("missing {node}"));
            assert_eq!(offer.price_tenths, Some(price));
            assert!(!offer.can_buy);
        }
        ok(profile.xyzzy(meridian_core::XyzzyAction::Enter));
        for (slot, node) in [
            ("targeting-mining", "Targeting: Mining Module"),
            ("targeting-salvage", "Targeting: Salvage Module"),
        ] {
            let panel = ok(equipment_panel(&profile.world, slot, ""));
            assert!(
                panel
                    .rows
                    .iter()
                    .any(|row| row.node == node && row.fitted == 1)
            );
        }
    }

    #[test]
    fn reopened_freight_details_show_the_current_restriction() {
        let (_dir, mut profile, mut menu) = start();
        ok(menu.open_for_profile(&mut profile, ui::Screen::Equipment));
        ok(menu.request(
            &mut profile,
            ui::Request::InspectEquipmentSlot(bonded::BOARD.into()),
        ));
        assert!(
            ok(equipment_panel(&profile.world, bonded::BOARD, ""))
                .rows
                .len()
                > 1
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Next)));
        menu.close();

        for action in [Action::Contact, Action::Review, Action::Confirm] {
            ok(profile.command(action));
        }
        let panel = ok(equipment_panel(&profile.world, bonded::BOARD, ""));
        assert_eq!(panel.rows.len(), 1);
        assert_eq!(panel.rows[0].node, "g03-unavailable");
        ok(menu.open_for_profile(&mut profile, ui::Screen::Equipment));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Details)));
        assert_visible_feedback(&mut menu, &profile, "Check the active freight consignment");
    }

    #[test]
    fn browsing_both_freight_boards_preserves_the_previous_commander() {
        let (dir, mut original, _) = start();
        ok(original.save());
        let path = dir.0.join("commander.meridian");
        let previous = ok(std::fs::read(&path));
        let original_id = original.world.commander_id();
        drop(original);

        let mut replacement = open(&dir.0);
        assert!(!ok(replacement.new_commander(92524)));
        assert!(ok(replacement.new_commander(92524)));
        assert_ne!(replacement.world.commander_id(), original_id);
        let mut menu = ok(Docked::new(&replacement.world));
        ok(menu.open_for_profile(&mut replacement, ui::Screen::Equipment));
        for board in [dispatch::BOARD, bonded::BOARD] {
            ok(menu.request(
                &mut replacement,
                ui::Request::InspectEquipmentSlot(board.into()),
            ));
            assert_eq!(ok(std::fs::read(&path)), previous);
        }
        assert!(!replacement.world.dispatch_board_needs_opening());
        assert!(!replacement.world.bonded_board_needs_opening());
        let replacement_id = replacement.world.commander_id();
        ok(replacement.save());
        drop(replacement);

        let mut cold = open(&dir.0);
        ok(cold.continue_saved());
        assert_eq!(cold.world.commander_id(), replacement_id);
        assert!(!cold.world.dispatch_board_needs_opening());
        assert!(!cold.world.bonded_board_needs_opening());
    }

    #[test]
    fn bonded_freight_cold_child() {
        let Some(path) = std::env::var_os("MERIDIAN_G03_TEST_SLOT") else {
            return;
        };
        let remaining: u16 = ok(ok(std::env::var("MERIDIAN_G03_EXPECTED")).parse());
        let mut profile = open(std::path::Path::new(&path));
        ok(profile.continue_saved());
        let record = profile.world.bonded_records().remove(0);
        assert_eq!(record.remaining(), remaining);
        assert_eq!(record.offer.fee_tenths, 5750);
        assert_eq!(
            profile.world.credits_tenths(),
            Some(if remaining == 0 { 12950 } else { 6450 })
        );
        assert_eq!(
            profile.world.service_snapshot().map(|s| s.used_tonnes),
            Some(remaining)
        );
        assert_eq!(
            profile
                .world
                .unwritten_route_clue_progress()
                .map(|p| p.earned.len()),
            Some(usize::from(remaining == 0))
        );
    }

    #[test]
    fn bonded_freight_board_cold_partial_writer_refusal_and_final_settlement() {
        fn key(menu: &mut Docked, profile: &mut Profile, key: ui::Key) {
            present(menu, profile);
            ok(menu.input(profile, ui::Input::Key(key)));
        }
        fn board(menu: &mut Docked, profile: &mut Profile) {
            ok(menu.open(&profile.world, ui::Screen::Equipment));
            ok(menu.request(
                profile,
                ui::Request::InspectEquipmentSlot(bonded::BOARD.into()),
            ));
        }
        fn reopen(profile: Profile, dir: &TestDirectory, n: u16) -> Profile {
            let expected = profile.world.bonded_records();
            drop(profile);
            let child = ok(std::process::Command::new(ok(std::env::current_exe()))
                .args(["--exact", "docked::tests::bonded_freight_cold_child"])
                .env("MERIDIAN_G03_TEST_SLOT", &dir.0)
                .env("MERIDIAN_G03_EXPECTED", n.to_string())
                .status());
            assert!(child.success());
            let mut profile = open(&dir.0);
            ok(profile.continue_saved());
            assert_eq!(profile.world.bonded_records(), expected);
            profile
        }
        let (dir, mut profile, mut menu) = start();
        // Two paid jumps leave enough fuel to issue and deliver H0, but not to book a new route at Renas.
        crate::profile::tests::travel(&mut profile);
        crate::profile::tests::travel_default(&mut profile, SystemId::AVENOR);
        board(&mut menu, &mut profile);
        let before = ok(profile.world.save_bytes());
        key(&mut menu, &mut profile, ui::Key::Confirm);
        assert!(
            menu.pending.as_ref().is_some_and(|p| p
                .view
                .details
                .iter()
                .any(|s| s.contains("575 CR + 75 CR")))
        );
        key(&mut menu, &mut profile, ui::Key::Back);
        assert_eq!(ok(profile.world.save_bytes()), before);
        for _ in 0..2 {
            key(&mut menu, &mut profile, ui::Key::Confirm);
        }
        let mut profile = reopen(profile, &dir, 3);
        crate::profile::tests::travel(&mut profile);
        let mut menu = ok(Docked::new(&profile.world));
        board(&mut menu, &mut profile);
        for _ in 0..2 {
            key(&mut menu, &mut profile, ui::Key::Confirm);
        }
        let mut profile = reopen(profile, &dir, 2);
        let mut menu = ok(Docked::new(&profile.world));
        board(&mut menu, &mut profile);
        key(&mut menu, &mut profile, ui::Key::Next);
        key(&mut menu, &mut profile, ui::Key::Confirm);
        let before = ok(profile.world.save_bytes());
        let slot = dir.0.join("commander.meridian");
        let before_disk = ok(std::fs::read(&slot));
        let backup = dir.0.join("bonded-writer-backup");
        ok(std::fs::rename(&slot, &backup));
        ok(std::fs::create_dir(&slot));
        present(&mut menu, &profile);
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert_eq!(ok(std::fs::read(&backup)), before_disk);
        assert_eq!(ok(profile.world.save_bytes()), before);
        ok(std::fs::remove_dir(&slot));
        ok(std::fs::rename(&backup, &slot));
        for _ in 0..2 {
            key(&mut menu, &mut profile, ui::Key::Confirm);
        }
        let mut profile = reopen(profile, &dir, 0);
        assert!(profile.world.bonded_offers().is_empty());
        assert!(profile.world.bonded_records()[0].complete());
        let mut menu = ok(Docked::new(&profile.world));
        board(&mut menu, &mut profile);
        assert_visible_feedback(&mut menu, &profile, "No TOREN offer available");
        assert_visible_feedback(&mut menu, &profile, "575 CR fee and 75 CR bond returned");
        key(&mut menu, &mut profile, ui::Key::PreviousTab);
        assert_ne!(menu.screen(), ui::Screen::Equipment);
        ok(profile.command(Action::StationService(
            station_services::Command::RefillFuel,
        )));
        key(&mut menu, &mut profile, ui::Key::NextTab);
        assert_eq!(menu.screen(), ui::Screen::Equipment);
        let offers = profile.world.bonded_offers();
        assert_eq!(
            offers.iter().map(|offer| offer.tier).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(offers.iter().all(|offer| offer.board_revision == 0));
        assert!(profile.world.bonded_records()[0].complete());
        assert_visible_feedback(&mut menu, &profile, "Bonded machinery / premium H0");
        assert_visible_feedback(&mut menu, &profile, "575 CR fee and 75 CR bond returned");
    }

    #[test]
    fn sealed_dispatch_open_screen_refreshes_at_the_next_earned_berth() {
        let (_directory, mut profile, mut menu) = start();
        ok(menu.open_for_profile(&mut profile, ui::Screen::Equipment));
        ok(menu.request(
            &mut profile,
            ui::Request::InspectEquipmentSlot(dispatch::BOARD.into()),
        ));
        ok(menu.refresh_freight_berth(&mut profile));
        let origin = menu.freight_berth;
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Next)));
        crate::profile::tests::travel(&mut profile);
        assert!(menu.active(&profile.world));
        assert!(profile.world.dispatch_board_needs_opening());
        let tick = profile.world.snapshot().tick;
        ok(profile.world.request_pause(true, tick));
        ok(menu.refresh_freight_berth(&mut profile));
        assert_eq!(menu.freight_berth, origin);
        assert!(profile.world.dispatch_board_needs_opening());
        ok(profile.world.request_pause(false, tick));
        ok(menu.refresh_freight_berth(&mut profile));
        assert_ne!(menu.freight_berth, origin);
        assert!(!profile.world.dispatch_board_needs_opening());
        assert!(!profile.world.dispatch_offers().is_empty());
        let saved = ok(profile.world.save_bytes());
        ok(menu.refresh_freight_berth(&mut profile));
        assert_eq!(ok(profile.world.save_bytes()), saved);
    }

    #[test]
    fn freight_save_warning_fits_the_minimum_station_footer() {
        let (_directory, profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        let message = crate::profile::freight_publication_message(
            crate::storage::SaveCommit::Published {
                directory_sync_error: Some(std::io::Error::other("test directory sync")),
            },
            "Three original Machinery tonnes aboard. TOREN holds the 75 CR bond.",
        );
        menu.feedback(message);
        let viewport = ui::Viewport::new(640.0, 360.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text.contains(crate::profile::FREIGHT_SAVE_WARNING))
        );
    }

    #[test]
    fn sealed_dispatch_third_offer_selects_the_receiving_officer_after_collection() {
        let (_directory, mut profile, mut menu) = start();
        assert_eq!(menu.catalogue.ship_count(), 9);
        assert_eq!(menu.catalogue.search_showroom("").len(), 9);
        for id in [
            "SH025", "SH029", "SH031", "SH051", "SH054", "SH066", "SH091", "SH096", "SH105",
        ] {
            assert!(menu.catalogue.object(id).is_some());
        }
        for query in ["SH001", "Mule", "SH171", "Medusa", "SH028"] {
            assert!(menu.catalogue.search_showroom(query).is_empty());
        }
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        ok(menu.request(
            &mut profile,
            ui::Request::InspectEquipmentSlot(dispatch::BOARD.into()),
        ));
        for key in [ui::Key::Next, ui::Key::Next, ui::Key::Confirm] {
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(key)));
        }
        assert_eq!(menu.catalogue.ship_count(), 9);
        let pending = menu
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("missing package review"));
        assert!(
            pending
                .view
                .details
                .iter()
                .any(|line| line == "Collect sealed package 3")
        );
        assert!(
            pending
                .view
                .details
                .iter()
                .any(|line| line.contains("Renas > Lareria") && line.contains("500 CR"))
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        present(&mut menu, &profile);
        assert_eq!(menu.catalogue.ship_count(), 11);
        let restored = ok(World::from_save_bytes(&ok(profile.world.save_bytes())));
        let yard = ok(Docked::new(&restored));
        for id in ["SH001", "SH052"] {
            assert_eq!(yard.catalogue.search_showroom(id).len(), 1);
        }
        let labels = &menu
            .painted
            .as_ref()
            .unwrap_or_else(|| panic!("missing contract board frame"))
            .labels;
        assert!(
            labels
                .iter()
                .any(|l| l.text.starts_with("> Receiving officer"))
        );
        assert!(labels.iter().any(|l| l.text.contains("Original record")));
        assert!(
            !labels
                .iter()
                .any(|l| l.text.contains("No equipment offered"))
        );
        assert_eq!(profile.world.dispatch_records().len(), 1);
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Next)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(menu.pending.as_ref().is_some_and(|p| {
            p.view
                .details
                .iter()
                .any(|s| s.contains("abandon for zero fee"))
        }));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Back)));
        assert!(profile.world.dispatch_records()[0].terminal.is_none());
    }

    #[test]
    fn sealed_dispatch_cold_child() {
        let Some(path) = std::env::var_os("MERIDIAN_G01_TEST_SLOT") else {
            return;
        };
        let mut profile = open(std::path::Path::new(&path));
        ok(profile.continue_saved());
        let records = profile.world.dispatch_records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].offer.fee_tenths, 4100);
        let received = records[0].terminal.is_some();
        assert_eq!(
            profile.world.credits_tenths(),
            Some(if received { 11300 } else { 7200 })
        );
        assert_eq!(
            profile
                .world
                .service_snapshot()
                .unwrap_or_else(|| panic!("missing dispatch state"))
                .used_tonnes,
            u16::from(!received)
        );
        assert_eq!(
            profile
                .world
                .unwritten_route_clue_progress()
                .unwrap_or_else(|| panic!("missing dispatch state"))
                .earned
                .len(),
            usize::from(received)
        );
    }

    #[test]
    fn sealed_dispatch_board_write_refusal_leaves_later_slots_reachable() {
        let (directory, mut profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        ok(profile.save());
        let before = ok(profile.world.save_bytes());
        let slot = directory.0.join("commander.meridian");
        let backup = directory.0.join("dispatch-board-writer-backup");
        ok(std::fs::rename(&slot, &backup));
        ok(std::fs::create_dir(&slot));

        let count = ok(equipment_panel(&profile.world, &menu.slot, ""))
            .slots
            .len();
        for _ in 0..count {
            present(&mut menu, &profile);
            let advance = menu.input(&mut profile, ui::Input::Key(ui::Key::NextSlot));
            if menu.slot == dispatch::BOARD {
                assert!(advance.is_err());
                break;
            }
        }
        assert_eq!(menu.slot, dispatch::BOARD);
        present(&mut menu, &profile);
        let _ = menu.input(&mut profile, ui::Input::Key(ui::Key::NextSlot));
        assert_ne!(menu.slot, dispatch::BOARD);
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert_eq!(ok(std::fs::read(&backup)), before);
    }

    #[test]
    fn sealed_dispatch_board_flies_ordinary_route_and_cold_continues_original_record() {
        fn board(menu: &mut Docked, profile: &mut Profile) {
            ok(menu.open(&profile.world, ui::Screen::Equipment));
            let count = ok(equipment_panel(&profile.world, &menu.slot, ""))
                .slots
                .len();
            for _ in 0..count {
                if menu.slot == dispatch::BOARD {
                    return;
                }
                present(menu, profile);
                ok(menu.input(profile, ui::Input::Key(ui::Key::NextSlot)));
            }
            panic!("dispatch board not reachable");
        }
        fn enter(menu: &mut Docked, profile: &mut Profile) {
            present(menu, profile);
            ok(menu.input(profile, ui::Input::Key(ui::Key::Confirm)));
        }
        fn reopen(profile: Profile, directory: &TestDirectory) -> Profile {
            let expected = profile.world.dispatch_records();
            drop(profile);
            let status = ok(std::process::Command::new(ok(std::env::current_exe()))
                .args(["--exact", "docked::tests::sealed_dispatch_cold_child"])
                .env("MERIDIAN_G01_TEST_SLOT", &directory.0)
                .status());
            assert!(status.success());
            let mut continued = open(&directory.0);
            ok(continued.continue_saved());
            assert_eq!(continued.world.dispatch_records(), expected);
            continued
        }
        let (directory, mut profile, mut menu) = start();
        board(&mut menu, &mut profile);
        let before = ok(profile.world.save_bytes());
        enter(&mut menu, &mut profile);
        assert!(
            menu.pending
                .as_ref()
                .unwrap_or_else(|| panic!("missing dispatch state"))
                .view
                .details
                .iter()
                .any(|d| d.contains("Avenor > Renas") && d.contains("410 CR"))
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Back)));
        assert_eq!(ok(profile.world.save_bytes()), before);
        enter(&mut menu, &mut profile);
        enter(&mut menu, &mut profile);
        let mut profile = reopen(profile, &directory);
        crate::profile::tests::travel(&mut profile);
        let mut menu = ok(Docked::new(&profile.world));
        board(&mut menu, &mut profile);
        enter(&mut menu, &mut profile);
        assert!(
            menu.pending
                .as_ref()
                .unwrap_or_else(|| panic!("missing dispatch state"))
                .view
                .details
                .iter()
                .any(|line| line.contains("hand over original"))
        );
        ok(profile.save());
        let before = ok(profile.world.save_bytes());
        let slot = directory.0.join("commander.meridian");
        let backup = directory.0.join("dispatch-writer-backup");
        ok(std::fs::rename(&slot, &backup));
        ok(std::fs::create_dir(&slot));
        present(&mut menu, &profile);
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert_eq!(ok(std::fs::read(&backup)), before);
        assert_eq!(ok(profile.world.save_bytes()), before);
        ok(std::fs::remove_dir(&slot));
        ok(std::fs::rename(&backup, &slot));
        enter(&mut menu, &mut profile);
        enter(&mut menu, &mut profile);
        let profile = reopen(profile, &directory);
        assert_eq!(profile.world.credits_tenths(), Some(11300));
    }

    #[test]
    fn custody_rescue_cedamar_office_preserves_review_and_cold_reservations() {
        let (directory, mut profile, mut menu) = start();
        profile.world = ok(World::from_save_bytes(include_bytes!(
            "../../../integration/g08-custody-rescue/cedamar-before-accept.meridian"
        )));
        ok(profile.save());
        let path = directory.0.join("commander.meridian");
        let disk = ok(std::fs::read(&path));
        let initial = ok(profile.world.save_bytes());
        let cash = profile.world.credits_tenths();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        menu.slot = "custody-rescue".into();
        let panel = ok(equipment_panel(&profile.world, &menu.slot, ""));
        assert!(
            panel
                .rows
                .iter()
                .any(|r| r.node == "g08-accept" && r.can_buy)
        );
        for _ in 0..2 {
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            if menu.pending.is_some() {
                assert_eq!(ok(profile.world.save_bytes()), initial);
                assert_eq!(ok(std::fs::read(&path)), disk);
            }
        }
        let accepted = profile
            .world
            .custody_rescue()
            .unwrap_or_else(|| panic!("accepted rescue"));
        assert_ne!(accepted.cabins[0], accepted.cabins[1]);
        assert_eq!(profile.world.credits_tenths(), cash);
        let cold = ok(World::from_save_bytes(&ok(std::fs::read(&path))));
        assert_eq!(cold.custody_rescue(), Some(accepted));
    }

    #[test]
    fn retained_rescue_desk_selects_reception_on_reopen_and_resume() {
        for paused in [false, true] {
            let (_directory, mut profile, mut menu) = start();
            profile.world = ok(World::from_save_bytes(include_bytes!(
                "../../../integration/g08-custody-rescue/cedamar-before-accept.meridian"
            )));
            ok(menu.open_mission_desk(
                &mut profile,
                ui::Request::InspectEquipmentSlot("custody-rescue".into()),
            ));
            menu.close();
            profile.world = ok(World::from_save_bytes(include_bytes!(
                "../../../integration/g08-custody-rescue/celalen-before-reception.meridian"
            )));
            let tick = profile.world.snapshot().tick;
            if paused {
                ok(profile.world.request_pause(true, tick));
            }
            ok(menu.open_for_profile(&mut profile, ui::Screen::Equipment));
            if paused {
                ok(profile.world.request_pause(false, tick));
                ok(menu.refresh_freight_berth(&mut profile));
            }
            let before = ok(profile.world.save_bytes());
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            assert!(menu.review_pending());
            assert_visible_feedback(&mut menu, &profile, "Celalen / receive both");
            assert_eq!(ok(profile.world.save_bytes()), before);
        }
    }

    #[test]
    fn custody_rescue_reception_rejects_failed_write_and_pays_once_on_continue() {
        let (directory, mut profile, mut menu) = start();
        profile.world = ok(World::from_save_bytes(include_bytes!(
            "../../../integration/g08-custody-rescue/celalen-before-reception.meridian"
        )));
        ok(profile.save());
        let original = ok(profile.world.save_bytes());
        let prior_cash = profile.world.credits_tenths().unwrap_or_default();
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("pre-reception");
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        menu.slot = "custody-rescue".into();
        let review = |menu: &mut Docked, profile: &Profile| {
            ok(menu.review_equipment(
                &profile.world,
                "g08-receive".into(),
                None,
                "custody-rescue".into(),
                ui::EquipmentOperation::Buy,
                None,
            ))
        };
        review(&mut menu, &profile);
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        present(&mut menu, &profile);
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert_eq!(ok(profile.world.save_bytes()), original);
        assert_eq!(ok(std::fs::read(&backup)), original);
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
        review(&mut menu, &profile);
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        let cold = ok(World::from_save_bytes(&ok(std::fs::read(&path))));
        assert_eq!(cold.credits_tenths(), Some(prior_cash + 10_200));
        assert!(
            cold.custody_rescue()
                .is_some_and(|s| s.paid && s.closed && s.clue.is_some())
        );
        assert!(
            cold.review_module(
                ModuleAction::Rescue(meridian_core::RescueAction::ReceiveAll),
                cold.snapshot().tick
            )
            .is_err()
        );
    }

    #[test]
    fn evacuation_office_reviews_each_reply_and_rolls_back_a_failed_writer() {
        let (directory, mut profile, mut menu) = start();
        ok(profile.save());
        let rows = ok(evacuation_rows(&profile.world));
        assert_eq!(rows.iter().filter(|row| row.can_buy).count(), 1);
        assert!(
            rows[0]
                .readout
                .iter()
                .any(|line| line.contains("Sera Venn"))
        );
        assert!(
            rows[0]
                .readout
                .iter()
                .any(|line| line.contains("Mara Quill"))
        );
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        menu.slot = "orbital-evacuation".into();
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(
            menu.pending
                .as_ref()
                .is_some_and(|pending| pending.view.title == "Passenger service review")
        );
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("previous-save");
        let saved = ok(std::fs::read(&path));
        let before = ok(profile.world.save_bytes());
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        present(&mut menu, &profile);
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert!(ok(profile.world.save_bytes()) == before);
        assert!(ok(std::fs::read(&backup)) == saved);
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
        for _ in 0..2 {
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        }
        let snapshot = profile
            .world
            .evacuation_passengers()
            .unwrap_or_else(|| panic!("evacuation"));
        assert_eq!(snapshot.status, PassageStatus::Refused);
        drop(profile);
        let mut cold = open(&directory.0);
        ok(cold.continue_saved());
        let restored = cold
            .world
            .evacuation_passengers()
            .unwrap_or_else(|| panic!("cold evacuation"));
        assert_eq!(restored.replies, snapshot.replies);
        assert!(!restored.reply_is_current);
        assert_eq!(cold.world.credits_tenths(), Some(7200));
    }

    #[test]
    fn cabin_offers_and_separate_g04_review_use_real_demands_and_persist_refusal() {
        let (directory, mut profile, mut menu) = start();
        let panel = ok(equipment_panel(&profile.world, "passenger-cabins", ""));
        assert_eq!(panel.rows.len(), 6);
        for grade in meridian_core::CabinGrade::ALL {
            let row = panel
                .rows
                .iter()
                .find(|row| row.node == grade.name())
                .unwrap_or_else(|| panic!("missing cabin"));
            assert_eq!(row.price_tenths, Some(u64::from(grade.price_tenths())));
            assert!(!row.can_buy);
            assert_eq!(row.fitted, 0);
        }
        let panel = ok(equipment_panel(&profile.world, "passenger-service", ""));
        assert!(
            panel
                .rows
                .iter()
                .any(|row| row.node == "g04-request" && row.can_buy)
        );
        assert!(
            panel
                .rows
                .iter()
                .any(|row| row.node == "g04-board" && !row.can_buy)
        );
        assert!(
            equipment_action(
                &profile.world,
                "g04-request",
                None,
                "passenger-cabins",
                ui::EquipmentOperation::Buy
            )
            .is_err()
        );
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        menu.slot = "passenger-service".into();
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(
            menu.pending
                .as_ref()
                .is_some_and(|pending| pending.view.title == "Passenger service review")
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        let snapshot = profile
            .world
            .passenger_journey_snapshot()
            .unwrap_or_else(|| panic!("passage"));
        assert_eq!(snapshot.status, PassageStatus::Refused);
        assert_eq!(profile.world.credits_tenths(), Some(7200));
        drop(profile);
        let mut continued = open(&directory.0);
        ok(continued.continue_saved());
        let restored = continued
            .world
            .passenger_journey_snapshot()
            .unwrap_or_else(|| panic!("passage"));
        assert_eq!(
            (restored.status, restored.people, restored.cabins),
            (snapshot.status, snapshot.people, None)
        );
        assert!(!restored.reply_is_current);
    }

    #[test]
    fn saved_route_requests_publish_before_commit_and_cold_continue_keeps_the_selected_course() {
        let (directory, mut profile, mut menu) = start();
        let plan = ok(profile.world.route_alternatives(SystemId::LARERIA))[0]
            .plan
            .clone();
        ok(profile.save());
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("previous-save");
        let original = ok(std::fs::read(&path));
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        assert!(
            menu.request(&mut profile, ui::Request::SetNavigationRoute(plan.clone()))
                .is_err()
        );
        assert!(profile.world.active_route_progress().is_none());
        assert_eq!(ok(std::fs::read(&backup)), original);
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
        ok(menu.request(&mut profile, ui::Request::SetNavigationRoute(plan.clone())));
        let restored = ok(World::from_save_bytes(&ok(std::fs::read(&path))));
        assert_eq!(
            ok(restored.active_route_progress().ok_or("route")).plan,
            plan
        );
        ok(menu.request(&mut profile, ui::Request::ClearNavigationRoute));
        let restored = ok(World::from_save_bytes(&ok(std::fs::read(&path))));
        assert!(restored.active_route_progress().is_none());
    }

    #[test]
    fn route_selection_instruction_is_visible_on_system_and_galaxy() {
        let (_directory, mut profile, mut menu) = start();
        let before = ok(profile.world.save_bytes());
        for screen in [ui::Screen::System, ui::Screen::Galaxy] {
            ok(menu.open(&profile.world, screen));
            ok(menu.request(&mut profile, ui::Request::ReviewRoute(SystemId::RENAS)));
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            assert_eq!(menu.route, Some(SystemId::RENAS));
            assert_visible_feedback(&mut menu, &profile, "launch and press J");
            assert_eq!(ok(profile.world.save_bytes()), before);
        }
    }
    #[test]
    fn chart_accepts_the_first_original_field_relief_leg_without_spending_fuel() {
        let (_directory, mut profile, mut menu) = start();
        let before = ok(profile.world.save_bytes());
        ok(menu.open(&profile.world, ui::Screen::Galaxy));
        ok(menu.request(&mut profile, ui::Request::ReviewRoute(SystemId::NAVIDOR)));
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(menu.route, Some(SystemId::NAVIDOR));
        assert_visible_feedback(&mut menu, &profile, "launch and press J");
        assert!(ok(profile.world.save_bytes()) == before);
    }
    #[test]
    fn lareria_is_an_admitted_route_but_the_stock_fit_refuses_its_distance() {
        let (_directory, mut profile, mut menu) = start();
        assert!(CHART_DESTINATIONS.contains(&SystemId::LARERIA));
        let before = ok(profile.world.save_bytes());
        let refusal = menu
            .request(&mut profile, ui::Request::ReviewRoute(SystemId::LARERIA))
            .err()
            .unwrap_or_else(|| panic!("stock navigation admitted Lareria"));
        assert!(refusal.contains("exceeds available range"));
        assert!(menu.pending.is_none());
        assert_eq!(ok(profile.world.save_bytes()), before);
    }

    #[test]
    fn real_market_review_confirm_publishes_one_native_tonne_once() {
        let (directory, mut profile, mut menu) = start();
        present(&mut menu, &profile);
        let before = ok(profile.world.save_bytes());
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        assert!(menu.pending.is_some());
        assert_eq!(ok(profile.world.save_bytes()), before);
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(menu.pending.is_none());
        assert_eq!(profile.world.credits_tenths(), Some(6974));
        assert_eq!(profile.world.commodity_quantity(CommodityId::Food), Some(1));
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            ok(profile.world.save_bytes())
        );
        let after = ok(profile.world.save_bytes());
        // A repeated confirmation of the old painted modal has no purchase authority.
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(ok(profile.world.save_bytes()), after);
    }
    #[test]
    fn skipped_frames_do_not_publish_actionable_menu_geometry() {
        let (_directory, mut profile, mut menu) = start();
        let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
        let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Buy))
                .is_err()
        );
        menu.presented(frame);
        let next = ok(menu.build_frame(&profile.world, viewport, 0.0));
        let before = ok(profile.world.save_bytes());
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        assert!(menu.pending.is_none());
        assert_eq!(ok(profile.world.save_bytes()), before);
        menu.presented(next);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        assert!(menu.pending.is_some());
        assert_eq!(ok(profile.world.save_bytes()), before);
    }
    #[test]
    fn changed_quote_or_wallet_requires_new_review_instead_of_double_purchase() {
        let (_directory, mut profile, mut menu) = start();
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Buy)));
        present(&mut menu, &profile);
        ok(profile.command(Action::StationService(
            station_services::Command::BuyCommodity(CommodityId::Food),
        )));
        let after_external_purchase = ok(profile.world.save_bytes());
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert!(menu.pending.is_none());
        assert!(menu.feedback.contains("Values changed"));
        assert_visible_feedback(&mut menu, &profile, "Values changed");
        assert_eq!(ok(profile.world.save_bytes()), after_external_purchase);
    }
    #[test]
    fn shield_panel_exposes_source_grades_and_distinguishes_unavailable_acquisition() {
        use meridian_core::ShieldGrade;
        let (_directory, profile, _menu) = start();
        let panel = ok(equipment_panel(&profile.world, "shield", ""));
        let slot = panel
            .slots
            .iter()
            .find(|slot| slot.id == "shield")
            .unwrap_or_else(|| panic!("shield slot"));
        assert_eq!(slot.fitted, "Basic Shield");
        for grade in ShieldGrade::ALL {
            let row = panel
                .rows
                .iter()
                .find(|row| row.node == grade.node())
                .unwrap_or_else(|| panic!("missing shield grade"));
            assert!(row.readout.iter().any(|line| {
                line.contains(&format!("Capacity {} per bank", grade.capacity() / 100))
            }));
            assert!(!row.can_buy);
            if let Some((price, _)) = grade.ordinary_offer() {
                assert_eq!(row.price_tenths, Some(u64::from(price)));
                assert_eq!(row.instance, None);
            } else if grade == ShieldGrade::Basic {
                assert_eq!(row.fitted, 1);
                assert!(!row.can_store);
                assert!(row.instance.is_some());
            } else {
                assert!(row.refusal.is_some());
                assert_eq!(row.price_tenths, None);
                assert_eq!(row.instance, None);
            }
        }
        let capital = panel
            .rows
            .iter()
            .find(|row| row.node == ShieldGrade::AdvancedII.node())
            .unwrap_or_else(|| panic!("capital row"));
        assert!(
            capital.compatibility.contains("ELITE-rank") && capital.compatibility.contains("PLUGH")
        );
        assert!(
            equipment_action(
                &profile.world,
                ShieldGrade::BasicII.node(),
                None,
                "energy",
                ui::EquipmentOperation::Buy
            )
            .is_err()
        );
    }

    #[test]
    fn hyperspace_drive_panel_uses_actual_fitted_item_and_paid_offer_rules() {
        use meridian_core::navigation::DriveGrade;
        let (_directory, profile, _menu) = start();
        let panel = ok(equipment_panel(&profile.world, "drive", ""));
        let slot = panel
            .slots
            .iter()
            .find(|slot| slot.id == "drive")
            .unwrap_or_else(|| panic!("missing drive slot"));
        assert_eq!(slot.fitted, "Basic Hyperspace Drive");
        let basic = panel
            .rows
            .iter()
            .find(|row| row.node == ModuleKind::Drive(DriveGrade::Basic).node())
            .unwrap_or_else(|| panic!("missing born drive"));
        assert_eq!(basic.fitted, 1);
        assert!(!basic.can_store);
        assert!(basic.readout.iter().any(|line| line.contains("Spool 10s")));
        for (grade, price, text) in [
            (DriveGrade::Intermediate, 50_000, "Spool 5s"),
            (DriveGrade::Advanced, 150_000, "Spool 1s"),
        ] {
            let kind = ModuleKind::Drive(grade);
            let row = panel
                .rows
                .iter()
                .find(|row| row.node == kind.node())
                .unwrap_or_else(|| panic!("missing drive offer"));
            assert_eq!(row.price_tenths, Some(price));
            assert!(!row.can_buy);
            assert!(row.readout.iter().any(|line| line.contains(text)));
            assert!(
                equipment_action(
                    &profile.world,
                    kind.node(),
                    None,
                    "energy",
                    ui::EquipmentOperation::Buy
                )
                .is_err()
            );
        }
    }

    #[test]
    fn navigation_computer_panel_uses_owned_slot_and_source_prices() {
        let (_directory, profile, _menu) = start();
        let panel = ok(equipment_panel(&profile.world, "navigation", ""));
        let slot = panel
            .slots
            .iter()
            .find(|slot| slot.id == "navigation")
            .unwrap_or_else(|| panic!("Navigation computer slot"));
        assert_eq!(slot.fitted, "Basic Navigation Computer");
        assert_eq!(profile.world.jump_reach_ly(), Some(9.0));
        assert!(
            panel
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::BasicNavigation.node()
                    && row.instance.is_some()
                    && row.fitted == 1
                    && row.price_tenths.is_none())
        );
        for (kind, price_tenths) in [
            (ModuleKind::IntermediateNavigation, 30_000),
            (ModuleKind::AdvancedNavigation, 90_000),
        ] {
            assert!(panel.rows.iter().any(|row| row.node == kind.node()
                && row.price_tenths == Some(price_tenths)
                && !row.can_buy));
        }
    }

    #[test]
    fn front_module_rows_and_pylon_slots_use_real_owned_instances_and_admission() {
        let (_directory, profile, _menu) = start();
        let panel = ok(equipment_panel(&profile.world, "front-laser", ""));
        let actual: Vec<_> = panel.slots.iter().map(|slot| slot.id.as_str()).collect();
        assert_eq!(
            actual,
            [
                "front-laser",
                "cargo-expansion",
                "energy",
                "navigation",
                "drive",
                "shield",
                ui::fuel_scoops::SLOT,
                ui::emp::SLOT,
                "passenger-cabins",
                "passenger-service",
                "sealed-dispatch",
                "bonded-freight",
                "orbital-outlook",
                "orbital-evacuation",
                "pylon-0",
                "pylon-1",
                "pylon-2",
                "pylon-3",
                "pylon-4",
                "pylon-5",
                "pylon-6",
                "pylon-7",
                "pylon-8",
                "targeting",
                "targeting-mining",
                "targeting-salvage",
                "fuel-storage",
                "utility-ecm",
                "utility-salvage-cutter"
            ]
        );
        let emp = panel
            .slots
            .iter()
            .find(|slot| slot.id == ui::emp::SLOT)
            .unwrap_or_else(|| panic!("EMP utility slot"));
        assert_eq!(emp.fitted, "Empty");
        let utility = panel
            .slots
            .iter()
            .find(|slot| slot.id == ui::fuel_scoops::SLOT)
            .unwrap_or_else(|| panic!("Fuel Scoops utility slot"));
        assert_eq!(utility.fitted, "Empty");
        assert!(
            panel
                .rows
                .iter()
                .all(|row| row.node != ModuleKind::FuelScoops.node())
        );
        assert_eq!(panel.assigned_crew, None);
        let pulse = panel
            .rows
            .iter()
            .find(|r| r.node == ModuleKind::PulseLaser.node())
            .unwrap_or_else(|| panic!("Pulse row"));
        assert_eq!((pulse.owned, pulse.fitted), (1, 1));
        assert!(pulse.instance.is_some());
        assert!(!pulse.can_buy);
        let mining = panel
            .rows
            .iter()
            .find(|r| r.node == ModuleKind::MiningLaser.node())
            .unwrap_or_else(|| panic!("Mining row"));
        assert!(!mining.can_buy);
        assert_eq!(mining.price_tenths, Some(33000));
        let pylon = ok(equipment_panel(&profile.world, "pylon-3", ""));
        let offer = pylon
            .rows
            .iter()
            .find(|r| r.instance.is_none())
            .unwrap_or_else(|| panic!("offer"));
        assert!(offer.can_buy);
        assert_eq!(offer.quantity, ui::OfferQuantity::NotTracked);
        assert_eq!(
            profile
                .world
                .missile_rounds()
                .unwrap_or_else(|| panic!("rounds"))
                .iter()
                .flatten()
                .count(),
            3
        );
    }

    #[test]
    fn station_reviews_can_refit_the_original_alien_items_from_storage() {
        use ui::EquipmentOperation::{Fit, Store};

        let (directory, mut profile, mut menu) = start();
        ok(profile.xyzzy(meridian_core::XyzzyAction::MaximumMedusa));
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        let balance = profile.world.credits_tenths();
        for (slot, kind, replacement) in [
            (
                "drive",
                ModuleKind::Drive(meridian_core::navigation::DriveGrade::Alien),
                Some(ModuleKind::Drive(
                    meridian_core::navigation::DriveGrade::Basic,
                )),
            ),
            (
                "shield",
                ModuleKind::Shield(meridian_core::ShieldGrade::Alien),
                Some(ModuleKind::Shield(meridian_core::ShieldGrade::Basic)),
            ),
            ("targeting", ModuleKind::AlienTargeting, None),
            ("targeting-mining", ModuleKind::MiningTargeting, None),
            ("targeting-salvage", ModuleKind::SalvageTargeting, None),
        ] {
            let gear = profile
                .world
                .modular_equipment_snapshot()
                .unwrap_or_else(|| panic!("equipment"));
            let item = gear
                .items
                .iter()
                .find(|item| item.kind == kind)
                .unwrap_or_else(|| panic!("alien module"));
            let first = replacement.map_or((item, Store), |replacement| {
                let item = gear
                    .items
                    .iter()
                    .find(|item| item.kind == replacement)
                    .unwrap_or_else(|| panic!("replacement module"));
                (item, Fit)
            });
            for (selected, operation) in [first, (item, Fit)] {
                ok(menu.request(&mut profile, ui::Request::InspectEquipmentSlot(slot.into())));
                let before = ok(profile.world.save_bytes());
                ok(menu.request(
                    &mut profile,
                    ui::Request::ReviewEquipment {
                        node: selected.kind.node().into(),
                        instance: Some(selected.id),
                        slot: slot.into(),
                        operation,
                        option: None,
                    },
                ));
                assert_eq!(ok(profile.world.save_bytes()), before);
                present(&mut menu, &profile);
                ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            }
            let bytes = ok(std::fs::read(directory.0.join("commander.meridian")));
            let cold = ok(World::from_save_bytes(&bytes));
            assert_eq!(cold.credits_tenths(), balance);
            assert!(cold.modular_equipment_snapshot().is_some_and(|gear| {
                gear.items
                    .iter()
                    .any(|fitted| fitted.id == item.id && fitted.slot == Some(kind.slot()))
            }));
        }
    }

    #[test]
    fn stock_ecm_real_slot_exposes_paid_offer_then_retains_owned_fit_across_publications() {
        use ui::EquipmentOperation::{Buy, Fit, Store};
        let (directory, mut profile, _menu) = start();
        let slot = "utility-ecm";
        let node = ModuleKind::Ecm.node();
        let panel = ok(equipment_panel(&profile.world, slot, ""));
        let offer = panel
            .rows
            .iter()
            .find(|r| r.node == node)
            .unwrap_or_else(|| panic!("ECM offer"));
        assert_eq!(offer.price_tenths, Some(21_000));
        assert!(!offer.can_buy);
        assert!(equipment_action(&profile.world, node, None, "energy", Buy).is_err());
        ok(profile.xyzzy(meridian_core::XyzzyAction::Enter));
        let scoop = profile
            .world
            .fitted_fuel_scoops()
            .unwrap_or_else(|| panic!("scoop"));
        ok(profile.command(Action::Module(ModuleAction::Store { item: scoop.item })));
        let cash = profile
            .world
            .credits_tenths()
            .unwrap_or_else(|| panic!("cash"));
        let action = ok(equipment_action(&profile.world, node, None, slot, Buy));
        ok(profile.command(action));
        let item = profile
            .world
            .fitted_ecm()
            .unwrap_or_else(|| panic!("fitted ECM"));
        assert_eq!(profile.world.credits_tenths(), Some(cash - 21_000));
        let action = ok(equipment_action(
            &profile.world,
            node,
            Some(item.id),
            slot,
            Store,
        ));
        ok(profile.command(action));
        assert!(profile.world.fitted_ecm().is_none());
        let action = ok(equipment_action(
            &profile.world,
            node,
            Some(item.id),
            slot,
            Fit,
        ));
        ok(profile.command(action));
        let cold = ok(World::from_save_bytes(&ok(std::fs::read(
            directory.0.join("commander.meridian"),
        ))));
        assert_eq!(cold.fitted_ecm(), Some(item));
        assert_eq!(cold.credits_tenths(), Some(cash - 21_000));
    }

    #[test]
    fn station_laser_reviews_change_only_the_selected_mount_and_show_the_cold_loadout() {
        use ui::EquipmentOperation::{Buy, Fit, Store};

        let (directory, mut profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        assert!(
            menu.request(
                &mut profile,
                ui::Request::InspectEquipmentSlot("port-laser".into()),
            )
            .is_err()
        );
        ok(profile.xyzzy(meridian_core::XyzzyAction::ActivateMedusa));
        let initial = ok(equipment_panel(&profile.world, "port-laser", ""));
        let pulse = initial
            .rows
            .iter()
            .find(|row| row.node == ModuleKind::PulseLaser.node() && row.can_fit)
            .and_then(|row| row.instance)
            .unwrap_or_else(|| panic!("stored birth laser"));
        let naval = initial
            .rows
            .iter()
            .find(|row| row.node == ModuleKind::NavalLaser.node() && row.can_store)
            .and_then(|row| row.instance)
            .unwrap_or_else(|| panic!("issued port laser"));
        assert!(initial.rows.iter().any(|row| {
            row.instance == Some(naval)
                && row
                    .readout
                    .iter()
                    .any(|text| text.contains("Issued with Fleet Medusa"))
        }));
        assert!(
            !initial
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::NavalLaser.node() && row.instance.is_none())
        );
        let cash = profile
            .world
            .credits_tenths()
            .unwrap_or_else(|| panic!("wallet"));
        for (slot, kind, item, operation) in [
            ("port-laser", ModuleKind::PulseLaser, Some(pulse), Fit),
            ("port-laser", ModuleKind::PulseLaser, Some(pulse), Store),
            ("port-laser", ModuleKind::NavalLaser, Some(naval), Fit),
            ("aft-laser", ModuleKind::PulseLaser, None, Buy),
        ] {
            ok(menu.request(&mut profile, ui::Request::InspectEquipmentSlot(slot.into())));
            let before = ok(profile.world.save_bytes());
            ok(menu.request(
                &mut profile,
                ui::Request::ReviewEquipment {
                    node: kind.node().into(),
                    instance: item,
                    slot: slot.into(),
                    operation,
                    option: None,
                },
            ));
            assert_eq!(ok(profile.world.save_bytes()), before);
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            let mounted = profile
                .world
                .laser_mount_snapshot(laser_facing(slot).unwrap_or_else(|| panic!("facing")));
            if operation == Store {
                assert!(mounted.is_none());
            } else {
                let mounted = mounted.unwrap_or_else(|| panic!("fitted laser"));
                assert_eq!(Some(mounted.weapon), kind.laser_profile());
                if let Some(item) = item {
                    assert_eq!(mounted.fitted_item_id, item);
                }
            }
        }
        let cold = ok(World::from_save_bytes(&ok(std::fs::read(
            directory.0.join("commander.meridian"),
        ))));
        let panel = ok(equipment_panel(&cold, "aft-laser", ""));
        assert_eq!(
            panel
                .slots
                .iter()
                .take(4)
                .map(|slot| (slot.id.as_str(), slot.fitted.as_str()))
                .collect::<Vec<_>>(),
            [
                ("front-laser", "Naval Laser"),
                ("port-laser", "Naval Laser"),
                ("starboard-laser", "Naval Laser"),
                ("aft-laser", "Pulse Laser"),
            ],
        );
        assert!(
            panel
                .rows
                .iter()
                .any(|row| row.node == ModuleKind::PulseLaser.node()
                    && row.can_store
                    && row.readout.iter().any(|text| text.contains("Paid module")))
        );
        assert_eq!(cold.credits_tenths(), Some(cash - 14_500));
    }

    #[test]
    fn presented_module_store_and_refit_keep_the_same_item_and_publish_before_continue() {
        let (directory, mut profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        let original = profile
            .world
            .modular_equipment_snapshot()
            .unwrap_or_else(|| panic!("Missing admitted equipment state"));
        let item = original.items[0];
        let credits = profile.world.credits_tenths();
        let resources = profile.world.flight_resources_snapshot();
        for operation in [ui::EquipmentOperation::Store, ui::EquipmentOperation::Fit] {
            let before = ok(profile.world.save_bytes());
            ok(menu.request(
                &mut profile,
                ui::Request::ReviewEquipment {
                    node: item.kind.node().into(),
                    instance: Some(item.id),
                    slot: "front-laser".into(),
                    operation,
                    option: None,
                },
            ));
            assert_eq!(ok(profile.world.save_bytes()), before);
            let review = &menu
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("Missing admitted equipment state"))
                .view;
            assert_eq!(review.title, "Equipment review");
            assert!(review.details.iter().any(|s| s.contains("no charge")));
            present(&mut menu, &profile);
            ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
            let expected_slot =
                (operation == ui::EquipmentOperation::Fit).then_some(ModuleSlot::FrontLaser);
            let current = profile
                .world
                .modular_equipment_snapshot()
                .unwrap_or_else(|| panic!("Missing admitted equipment state"));
            assert_eq!(current.items.len(), original.items.len());
            assert_eq!(current.items[0].id, item.id);
            assert_eq!(current.items[0].kind, item.kind);
            assert_eq!(current.items[0].slot, expected_slot);
            assert_eq!(profile.world.credits_tenths(), credits);
            assert_eq!(profile.world.flight_resources_snapshot(), resources);
            let disk = ok(std::fs::read(directory.0.join("commander.meridian")));
            assert_eq!(disk, ok(profile.world.save_bytes()));
            let cold = ok(World::from_save_bytes(&disk));
            assert_eq!(cold.modular_equipment_snapshot(), Some(current));
            assert_eq!(cold.flight_resources_snapshot(), resources);
            assert!(menu.pending.is_none());
        }
    }

    #[test]
    fn missile_offer_review_charges_once_and_failed_writer_cannot_publish_a_fitting() {
        let (directory, mut profile, mut menu) = start();
        ok(profile.save());
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        ok(menu.request(
            &mut profile,
            ui::Request::InspectEquipmentSlot("pylon-3".into()),
        ));
        let before = ok(profile.world.save_bytes());
        ok(menu.request(
            &mut profile,
            ui::Request::ReviewEquipment {
                node: "missile-standard".into(),
                instance: None,
                slot: "pylon-3".into(),
                operation: ui::EquipmentOperation::Buy,
                option: None,
            },
        ));
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert!(
            menu.pending
                .as_ref()
                .unwrap_or_else(|| panic!("Missing admitted equipment state"))
                .view
                .details
                .iter()
                .any(|s| s == "Offer 180.0 CR")
        );
        present(&mut menu, &profile);
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(profile.world.credits_tenths(), Some(5400));
        let ammo = profile
            .world
            .ammunition_snapshot()
            .unwrap_or_else(|| panic!("Missing admitted equipment state"));
        assert_eq!(ammo.items.iter().filter(|i| !i.consumed).count(), 4);
        let saved = ok(profile.world.save_bytes());
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            saved
        );
        ok(menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm)));
        assert_eq!(ok(profile.world.save_bytes()), saved);

        let item = ammo
            .items
            .iter()
            .find(|i| i.pylon == Some(3) && !i.consumed)
            .unwrap_or_else(|| panic!("Missing admitted equipment state"));
        ok(menu.request(
            &mut profile,
            ui::Request::ReviewEquipment {
                node: "missile-standard".into(),
                instance: Some(item.item),
                slot: "pylon-3".into(),
                operation: ui::EquipmentOperation::Store,
                option: None,
            },
        ));
        present(&mut menu, &profile);
        let path = directory.0.join("commander.meridian");
        let backup = directory.0.join("previous-save");
        ok(std::fs::rename(&path, &backup));
        ok(std::fs::create_dir(&path));
        assert!(
            menu.input(&mut profile, ui::Input::Key(ui::Key::Confirm))
                .is_err()
        );
        assert_eq!(ok(profile.world.save_bytes()), saved);
        assert_eq!(ok(std::fs::read(&backup)), saved);
        assert!(menu.pending.is_none());
        ok(std::fs::remove_dir(&path));
        ok(std::fs::rename(&backup, &path));
    }

    #[test]
    fn invalid_equipment_reviews_preserve_game_and_never_create_confirmation_authority() {
        let (_directory, mut profile, mut menu) = start();
        ok(menu.open(&profile.world, ui::Screen::Equipment));
        let item = profile
            .world
            .modular_equipment_snapshot()
            .unwrap_or_else(|| panic!("Missing admitted equipment state"))
            .items[0];
        let before = ok(profile.world.save_bytes());
        for (node, instance, slot, operation, option, reason) in [
            (
                item.kind.node(),
                Some(item.id),
                "front-laser",
                ui::EquipmentOperation::Store,
                Some("invented".into()),
                "no configurable option",
            ),
            (
                item.kind.node(),
                Some(item.id),
                "cargo-expansion",
                ui::EquipmentOperation::Store,
                None,
                "slot changed",
            ),
            (
                "unknown-module",
                Some(item.id),
                "front-laser",
                ui::EquipmentOperation::Fit,
                None,
                "selection changed",
            ),
            (
                item.kind.node(),
                Some(u64::MAX),
                "front-laser",
                ui::EquipmentOperation::Fit,
                None,
                "selection changed",
            ),
            (
                item.kind.node(),
                Some(item.id),
                "front-laser",
                ui::EquipmentOperation::Configure,
                None,
                "unavailable",
            ),
            (
                ModuleKind::MiningLaser.node(),
                None,
                "front-laser",
                ui::EquipmentOperation::Buy,
                None,
                "InsufficientCredits",
            ),
        ] {
            let refusal = menu
                .request(
                    &mut profile,
                    ui::Request::ReviewEquipment {
                        node: node.into(),
                        instance,
                        slot: slot.into(),
                        operation,
                        option,
                    },
                )
                .err()
                .unwrap_or_else(|| panic!("Invalid equipment request was accepted"));
            assert!(refusal.contains(reason), "{refusal}");
            assert!(menu.pending.is_none());
            assert_eq!(ok(profile.world.save_bytes()), before);
        }
    }
    #[test]
    fn energy_rows_keep_the_real_born_item_out_of_front_laser_rows() {
        let (_directory, profile, _menu) = start();
        let front = ok(equipment_panel(&profile.world, "front-laser", ""));
        assert!(
            front
                .rows
                .iter()
                .all(|row| row.node != ModuleKind::BasicEnergySystem.node())
        );
        let energy = ok(equipment_panel(&profile.world, "energy", ""));
        let basic = energy
            .rows
            .iter()
            .find(|row| row.node == ModuleKind::BasicEnergySystem.node())
            .unwrap_or_else(|| panic!("born energy row"));
        assert_eq!((basic.owned, basic.fitted), (1, 1));
        assert_eq!(basic.instance, Some(89816));
        assert!(!basic.can_buy);
        assert!(basic.can_store);
        let extra = energy
            .rows
            .iter()
            .find(|row| row.node == ModuleKind::ExtraEnergyUnit.node())
            .unwrap_or_else(|| panic!("paid energy offer"));
        assert_eq!(extra.price_tenths, Some(72000));
        assert!(!extra.can_buy);
        assert_eq!(energy.equipment_units, [0, 24]);
    }
    #[test]
    fn energy_store_and_refit_publish_the_same_item_without_displacing_the_front_laser() {
        let (directory, mut profile, _menu) = start();
        let before_pulse = profile.world.pulse_laser_snapshot();
        let action = ok(equipment_action(
            &profile.world,
            ModuleKind::BasicEnergySystem.node(),
            Some(89816),
            "energy",
            ui::EquipmentOperation::Store,
        ));
        ok(profile.command(action));
        let action = ok(equipment_action(
            &profile.world,
            ModuleKind::BasicEnergySystem.node(),
            Some(89816),
            "energy",
            ui::EquipmentOperation::Fit,
        ));
        assert!(matches!(
            action,
            Action::Module(ModuleAction::Install {
                item: 89816,
                replacing: None
            })
        ));
        ok(profile.command(action));
        assert_eq!(profile.world.pulse_laser_snapshot(), before_pulse);
        assert_eq!(profile.world.credits_tenths(), Some(7200));
        let bytes = ok(profile.world.save_bytes());
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            bytes
        );
        let loaded = ok(World::from_save_bytes(&bytes));
        assert_eq!(
            loaded.modular_equipment_snapshot(),
            profile.world.modular_equipment_snapshot()
        );
    }
    #[test]
    fn ordinary_beam_intent_still_requires_its_paid_admission_and_naval_has_no_shop_alias() {
        let (_directory, mut profile, _menu) = start();
        let before = ok(profile.world.save_bytes());
        let action = ok(equipment_action(
            &profile.world,
            ModuleKind::BeamLaser.node(),
            None,
            "front-laser",
            ui::EquipmentOperation::Buy,
        ));
        assert!(matches!(
            action,
            Action::Module(ModuleAction::Purchase {
                kind: ModuleKind::BeamLaser
            })
        ));
        assert!(profile.command(action).is_err());
        assert_eq!(ok(profile.world.save_bytes()), before);
        assert!(
            equipment_action(
                &profile.world,
                ModuleKind::NavalLaser.node(),
                None,
                "front-laser",
                ui::EquipmentOperation::Buy
            )
            .is_err()
        );
        assert_eq!(ok(profile.world.save_bytes()), before);
    }
}
