use super::route::{BenchmarkCard, RouteChooser};
use super::{
    ChartLayout, Context, Control, EquipmentOperation, Frame, Input, Key, Marker, NavigationBodyId,
    Orientation, Outcome, Rect, Request, Screen, Stamp, Viewport, moved, presentation,
};
use meridian_core::{
    navigation::{NavigationGrade, SystemId},
    station_services::CommodityId,
};
#[derive(Debug)]
pub struct DockedScreens {
    pub(super) screen: Screen,
    pub(super) selected_world: SystemId,
    pub(super) galaxy: u8,
    pub(super) remembered: [u16; 8],
    pub(super) local: bool,
    pub(super) map_colour: u8,
    pub(super) profit_scan: bool,
    pub(super) ship: String,
    pub(super) baseline: Option<String>,
    pub(super) compare: bool,
    pub(super) commodity: CommodityId,
    pub(super) sell: bool,
    pub(super) quantity: u64,
    pub(super) body_index: usize,
    pub(super) equipment_index: usize,
    pub(super) option_index: usize,
    pub(super) options: bool,
    pub(super) detail: bool,
    pub(super) scroll: usize,
    pub(super) searching: bool,
    pub(super) query: String,
    pub(super) search_index: usize,
    pub(super) orientation: Orientation,
    pub(super) rotation_paused: bool,
    pub(super) axis: u8,
    pub(super) hovered: Option<Rect>,
    pub(super) ui_revision: u64,
    pub(super) benchmark: Option<BenchmarkCard>,
    pub(super) route_chooser: Option<RouteChooser>,
}
impl DockedScreens {
    pub fn new(current: SystemId, hull: &str) -> Self {
        let mut remembered = [0; 8];
        if usize::from(current.galaxy) < 8 {
            remembered[usize::from(current.galaxy)] = current.system;
        }
        Self {
            screen: Screen::Galaxy,
            selected_world: current,
            galaxy: current.galaxy.min(7),
            remembered,
            local: false,
            map_colour: 0,
            profit_scan: false,
            ship: hull.into(),
            baseline: None,
            compare: true,
            commodity: CommodityId::Food,
            sell: false,
            quantity: 1,
            body_index: 0,
            equipment_index: 0,
            option_index: 0,
            options: false,
            detail: false,
            scroll: 0,
            searching: false,
            query: String::new(),
            search_index: 0,
            orientation: Orientation::default(),
            rotation_paused: false,
            axis: 2,
            hovered: None,
            ui_revision: 0,
            benchmark: None,
            route_chooser: None,
        }
    }
    pub fn search_active(&self) -> bool {
        self.searching
    }
    pub(crate) fn benchmark_open(&self) -> bool {
        self.benchmark.is_some()
    }
    pub(crate) fn route_chooser_open(&self) -> bool {
        self.route_chooser.is_some()
    }

    pub fn details_open(&self) -> bool {
        self.detail || self.options
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }
    pub fn selected_system(&self) -> SystemId {
        self.selected_world
    }
    pub fn selected_commodity(&self) -> CommodityId {
        self.commodity
    }
    pub fn reset_equipment_selection(&mut self) {
        self.select_equipment_row(0);
    }
    pub fn select_equipment_row(&mut self, index: usize) {
        self.equipment_index = index;
        self.option_index = 0;
        self.scroll = 0;
        self.detail = false;
        self.options = false;
        self.bump();
    }
    pub fn selected_ship(&self) -> &str {
        &self.ship
    }
    pub fn open(&mut self, screen: Screen) {
        self.screen = screen;
        self.quantity = 1;
        self.benchmark = None;
        self.route_chooser = None;
        self.searching = false;
        self.query.clear();
        self.detail = false;
        self.options = false;
        self.scroll = 0;
        self.bump();
    }
    pub(crate) fn select_initial_showroom_ship(&mut self, id: &str) {
        self.ship = id.into();
        self.bump();
    }
    fn bump(&mut self) {
        self.ui_revision = self.ui_revision.wrapping_add(1);
        self.hovered = None;
    }
    pub fn frame(&self, context: &Context<'_>, viewport: Viewport) -> Frame {
        presentation::project(self, context, viewport)
    }
    pub fn advance(&mut self, seconds: f64) {
        if self.screen != Screen::Showroom
            || self.rotation_paused
            || !seconds.is_finite()
            || seconds < 0.0
        {
            return;
        }
        self.turn(seconds * 0.12, seconds * 0.06, seconds * 0.4);
        // Animation changes no selection/authority and does not invalidate a painted click.
    }
    fn turn(&mut self, pitch: f64, roll: f64, yaw: f64) {
        let t = std::f64::consts::TAU;
        self.orientation.pitch = (self.orientation.pitch + pitch).rem_euclid(t);
        self.orientation.roll = (self.orientation.roll + roll).rem_euclid(t);
        self.orientation.yaw = (self.orientation.yaw + yaw).rem_euclid(t);
    }
    fn select_world(&mut self, id: SystemId, context: &Context<'_>) {
        if context.catalogue.world(id).is_some() {
            self.selected_world = id;
            self.body_index = 0;
            self.galaxy = id.galaxy;
            self.remembered[usize::from(id.galaxy)] = id.system;
            self.scroll = 0;
        }
    }
    pub(crate) fn matches_presented_frame(&self, painted: &Frame, stamp: Stamp) -> bool {
        painted.stamp == stamp
            && painted.ui_revision == self.ui_revision
            && painted.screen == Some(self.screen)
    }
    pub fn handle(&mut self, input: Input, painted: &Frame, context: &Context<'_>) -> Outcome {
        if matches!(input, Input::FocusLost) {
            self.searching = false;
            self.rotation_paused = true;
            self.bump();
            return Outcome::Updated;
        }
        if !self.matches_presented_frame(painted, context.stamp) {
            return Outcome::Refused("Screen changed; review the current values again".into());
        }
        if context.world.current_dock_context().is_none() {
            return Outcome::Refused("Dock at a station to use these screens".into());
        }
        if matches!(self.screen, Screen::Galaxy | Screen::System)
            && context.review.is_none()
            && !context
                .navigation_bodies
                .iter()
                .filter(|body| body.id.system == self.selected_world)
                .eq(painted.navigation_inputs.iter())
        {
            return Outcome::Refused(
                "Navigation positions changed; review the current screen again".into(),
            );
        }
        if self.screen == Screen::System && context.review.is_none() {
            self.body_index = self
                .body_index
                .min(painted.navigation_inputs.len().saturating_sub(1));
        }
        if let Input::PointerMoved(p) = input {
            self.hovered = painted
                .hits
                .iter()
                .rev()
                .find(|h| h.bounds.contains(p))
                .map(|h| h.bounds);
            return Outcome::Updated;
        }
        if let Some(card) = &mut self.benchmark {
            let action = match input {
                Input::Key(key) => Some(key),
                Input::Click(point) => painted.hits.iter().find_map(|hit| match &hit.control {
                    Control::Key(key) if hit.enabled && hit.bounds.contains(point) => Some(*key),
                    _ => None,
                }),
                _ => None,
            };
            match action {
                Some(Key::Confirm) => {
                    let unchanged = BenchmarkCard::open(context, self.selected_world)
                        .is_ok_and(|fresh| card.same_estimates(&fresh));
                    self.benchmark = None;
                    self.bump();
                    return if unchanged {
                        Outcome::Updated
                    } else {
                        Outcome::Refused("Estimates changed. Open G to refresh.".into())
                    };
                }
                Some(Key::Back | Key::TradeBenchmark) => self.benchmark = None,
                Some(Key::Previous | Key::PagePrevious) => card.scroll(-1, painted.fact_last_page),
                Some(Key::Next | Key::PageNext) => card.scroll(1, painted.fact_last_page),
                _ => return Outcome::Ignored,
            }
            self.bump();
            return Outcome::Updated;
        }
        let outcome = match input {
            Input::Click(p) => self.click_input(p, painted, context),
            Input::Key(key) => {
                if let Some(review) = context.review {
                    match key {
                        Key::Confirm => self.review_confirm(context),
                        Key::Back => Outcome::Request(Request::CancelReview(review.token)),
                        _ => Outcome::Ignored,
                    }
                } else {
                    self.key(key, painted, context)
                }
            }
            Input::Text(text) => self.text_input(text, context),
            Input::Scroll { point, rows } => self.scroll_input(point, rows, painted, context),
            Input::Drag { from, to, roll } => self.drag_input(from, to, roll, painted, context),
            Input::PointerMoved(_) | Input::FocusLost => Outcome::Ignored,
        };
        if !matches!(outcome, Outcome::Ignored | Outcome::Refused(_)) {
            self.bump();
        }
        outcome
    }
    fn click_input(&mut self, p: [f64; 2], painted: &Frame, context: &Context<'_>) -> Outcome {
        if let Some(hit) = painted.hits.iter().rev().find(|h| h.bounds.contains(p)) {
            if !hit.enabled {
                Outcome::Refused(
                    hit.refusal
                        .clone()
                        .unwrap_or_else(|| "Action unavailable".into()),
                )
            } else {
                self.control(&hit.control, painted, context)
            }
        } else {
            if self.searching {
                self.searching = false;
            } else if self.route_chooser.is_none() && self.screen == Screen::Galaxy {
                let nav = context.world.snapshot().navigation;
                let local = nav
                    .and_then(|n| context.catalogue.world(n.system).map(|w| (w, n.fuel_units)))
                    .filter(|_| self.local);
                let layout =
                    ChartLayout::new(painted.viewport, context.catalogue, self.galaxy, local);
                if layout.plot.contains(p)
                    && let Some(marker) = painted.markers.iter().min_by(|a, b| {
                        let d = |m: &Marker| (m.point[0] - p[0]).hypot(m.point[1] - p[1]);
                        d(a).total_cmp(&d(b))
                            .then(a.system.system.cmp(&b.system.system))
                    })
                {
                    self.select_world(marker.system, context);
                }
            }
            Outcome::Updated
        }
    }
    fn text_input(&mut self, text: String, context: &Context<'_>) -> Outcome {
        if context.review.is_some() {
            Outcome::Ignored
        } else if self.searching {
            let limit = if self.screen == Screen::Showroom {
                262
            } else {
                64
            };
            for c in text.chars().filter(|c| !c.is_control()) {
                if self.query.chars().count() < limit {
                    self.query.push(c);
                }
            }
            self.search_index = 0;
            self.scroll = 0;
            if self.screen == Screen::Showroom
                && let Some(first) = context.catalogue.search_showroom(&self.query).first()
            {
                self.ship = first.id.into();
            }
            Outcome::Updated
        } else {
            Outcome::Ignored
        }
    }
    fn scroll_facts(&mut self, rows: i32, painted: &Frame) {
        self.scroll = self
            .scroll
            .min(painted.fact_last_page)
            .saturating_add_signed(rows as isize)
            .min(painted.fact_last_page);
    }

    fn scroll_input(
        &mut self,
        point: [f64; 2],
        rows: i32,
        painted: &Frame,
        context: &Context<'_>,
    ) -> Outcome {
        if context.review.is_some() || !painted.viewport.body().contains(point) {
            Outcome::Ignored
        } else if let Some(chooser) = &mut self.route_chooser {
            if chooser.trade_detail {
                chooser.scroll_details(rows, context)
            } else {
                chooser.choose(moved(chooser.selected, rows, chooser.candidates.len()))
            }
        } else if self.screen == Screen::Equipment {
            let (systems, items, details) = painted.viewport.equipment_panes();
            if rows != 0 && systems.is_some_and(|pane| pane.contains(point)) {
                return self.adjacent_slot(context, rows > 0);
            }
            if details.contains(point) {
                if self.options {
                    self.move_selection(rows, context);
                } else {
                    self.scroll = moved(self.scroll, rows, 128);
                }
            } else if items.contains(point)
                && let Some(panel) = context.equipment
            {
                self.equipment_index = moved(self.equipment_index, rows, panel.rows.len());
                self.option_index = 0;
                self.options = false;
                self.scroll = 0;
            }
            Outcome::Updated
        } else if self.screen == Screen::System
            || (self.detail && self.screen == Screen::Showroom)
            || (self.screen == Screen::Galaxy && {
                let nav = context.world.snapshot().navigation;
                let local = nav
                    .and_then(|n| context.catalogue.world(n.system).map(|w| (w, n.fuel_units)))
                    .filter(|_| self.local);
                ChartLayout::new(painted.viewport, context.catalogue, self.galaxy, local)
                    .details
                    .contains(point)
            })
        {
            if matches!(self.screen, Screen::Galaxy | Screen::System) {
                self.scroll_facts(rows, painted);
            } else {
                self.scroll = moved(self.scroll, rows, context.catalogue.specifications.len());
            }
            Outcome::Updated
        } else {
            self.move_selection(rows, context);
            Outcome::Updated
        }
    }
    fn drag_input(
        &mut self,
        from: [f64; 2],
        to: [f64; 2],
        roll: bool,
        painted: &Frame,
        context: &Context<'_>,
    ) -> Outcome {
        if context.review.is_some()
            || self.searching
            || self.screen != Screen::Showroom
            || !painted
                .model_bounds
                .is_some_and(|r| r.contains(from) && r.contains(to))
        {
            Outcome::Ignored
        } else {
            let dx = (to[0] - from[0]).clamp(-256.0, 256.0) * 0.01;
            let dy = (to[1] - from[1]).clamp(-256.0, 256.0) * 0.01;
            self.rotation_paused = true;
            if roll {
                self.turn(0.0, dx, 0.0);
            } else {
                self.turn(dy, 0.0, dx);
            }
            Outcome::Updated
        }
    }
    fn control(&mut self, control: &Control, painted: &Frame, c: &Context<'_>) -> Outcome {
        if c.review.is_some() && !matches!(control, Control::ReviewConfirm | Control::ReviewCancel)
        {
            return Outcome::Ignored;
        }
        match control {
            Control::RouteCandidate(index) => self
                .route_chooser
                .as_mut()
                .map_or(Outcome::Ignored, |chooser| chooser.choose(*index)),
            Control::OpenRouteProgress => self.open_route_progress(c),
            Control::ClearNavigationRoute => Outcome::Request(Request::ClearNavigationRoute),
            Control::RefuelNavigationRoute => Outcome::Request(Request::RefuelNavigationRoute),
            Control::ReviewConfirm => self.review_confirm(c),
            Control::ReviewCancel => c.review.map_or(Outcome::Ignored, |r| {
                Outcome::Request(Request::CancelReview(r.token))
            }),
            Control::Open(s) => {
                self.open(*s);
                Outcome::Updated
            }
            Control::SelectSystem(id) => {
                self.select_world(*id, c);
                self.searching = false;
                Outcome::Updated
            }
            Control::SelectShip(id) => {
                self.ship = id.clone();
                self.searching = false;
                self.detail = false;
                self.scroll = 0;
                Outcome::Updated
            }
            Control::SelectCommodity(id) => {
                if self.commodity != *id {
                    self.quantity = 1;
                }
                self.commodity = *id;
                Outcome::Updated
            }
            Control::SelectEquipment(index) => {
                self.equipment_index = *index;
                self.scroll = 0;
                self.option_index = 0;
                self.options = false;
                Outcome::Updated
            }
            Control::SelectSlot(index) => {
                if let Some(slot) = c.equipment.and_then(|e| e.slots.get(*index)) {
                    Outcome::Request(Request::InspectEquipmentSlot(slot.id.clone()))
                } else {
                    Outcome::Refused("Slot is unavailable".into())
                }
            }
            Control::SelectOption(index) => {
                self.option_index = *index;
                Outcome::Updated
            }
            Control::Key(key) => {
                if self.searching && *key != Key::ClearSearch {
                    self.searching = false;
                }
                self.key(*key, painted, c)
            }
            Control::Galaxy(g) => {
                self.change_galaxy(*g, c);
                Outcome::Updated
            }
            Control::Search => {
                self.searching = true;
                self.search_index = 0;
                Outcome::Updated
            }
            Control::TradeMode(sell) => {
                self.key(if *sell { Key::SellMode } else { Key::BuyMode }, painted, c)
            }
            Control::SelectBody(id) => {
                if let Some(index) = c
                    .navigation_bodies
                    .iter()
                    .filter(|body| body.id.system == self.selected_world)
                    .position(|body| body.id == *id)
                {
                    self.body_index = index;
                }
                self.body_route(*id, c)
            }
        }
    }
    fn review_confirm(&self, c: &Context<'_>) -> Outcome {
        c.review.map_or(Outcome::Ignored, |r| {
            if r.can_confirm && !c.paused {
                Outcome::Request(Request::ConfirmReview(r.token))
            } else {
                Outcome::Refused(
                    r.refusal
                        .clone()
                        .unwrap_or_else(|| "Confirmation unavailable while paused".into()),
                )
            }
        })
    }
    fn change_galaxy(&mut self, galaxy: u8, c: &Context<'_>) {
        self.local = false;
        self.query.clear();
        self.search_index = 0;
        self.select_world(
            SystemId {
                galaxy: galaxy.min(7),
                system: self.remembered[usize::from(galaxy.min(7))],
            },
            c,
        );
    }
    fn move_selection(&mut self, amount: i32, c: &Context<'_>) {
        if self.searching && self.screen == Screen::Galaxy {
            let rows = c.catalogue.search_worlds(self.galaxy, &self.query);
            self.search_index = moved(self.search_index, amount, rows.len());
            return;
        }
        match self.screen {
            Screen::Galaxy | Screen::System => {
                let id = SystemId {
                    galaxy: self.galaxy,
                    system: moved(usize::from(self.selected_world.system), amount, 256) as u16,
                };
                self.select_world(id, c);
            }
            Screen::Showroom if self.detail => {
                self.scroll = moved(self.scroll, amount, c.catalogue.specifications.len());
            }
            Screen::Showroom => {
                let rows = c.catalogue.search_showroom(&self.query);
                if let Some(row) = rows.get(moved(
                    rows.iter().position(|o| o.id == self.ship).unwrap_or(0),
                    amount,
                    rows.len(),
                )) {
                    self.ship = row.id.into();
                    self.scroll = 0;
                }
            }
            Screen::Trading => {
                if let Ok(order) = CommodityId::display_order() {
                    let index = order
                        .iter()
                        .position(|id| *id == self.commodity)
                        .unwrap_or(0);
                    let next = order[moved(index, amount, order.len())];
                    if next != self.commodity {
                        self.quantity = 1;
                    }
                    self.commodity = next;
                }
            }
            Screen::Equipment => {
                if self.detail && !self.options {
                    self.scroll = moved(self.scroll, amount, 128);
                    return;
                }
                if let Some(panel) = c.equipment {
                    if self.options {
                        let count = panel
                            .rows
                            .get(self.equipment_index)
                            .map_or(0, |r| r.options.len());
                        self.option_index = moved(self.option_index, amount, count);
                    } else {
                        self.equipment_index =
                            moved(self.equipment_index, amount, panel.rows.len());
                        self.scroll = 0;
                    }
                }
            }
        }
    }
    fn key(&mut self, key: Key, painted: &Frame, c: &Context<'_>) -> Outcome {
        if self.searching {
            return self.search_key(key, c);
        }
        if let Some(chooser) = &mut self.route_chooser {
            if chooser.trade_detail {
                return match key {
                    Key::Back | Key::Details | Key::Confirm => chooser.toggle_trade_detail(),
                    Key::Previous | Key::PagePrevious => chooser.scroll_details(-1, c),
                    Key::Next | Key::PageNext => chooser.scroll_details(1, c),
                    _ => Outcome::Ignored,
                };
            }
            return match key {
                Key::Back => {
                    self.route_chooser = None;
                    Outcome::Updated
                }
                Key::Confirm if !c.paused => chooser.confirm(),
                Key::Details => chooser.toggle_trade_detail(),
                Key::Previous | Key::Next if !chooser.candidates.is_empty() => {
                    chooser.choose(moved(
                        chooser.selected,
                        selection_step(key),
                        chooser.candidates.len(),
                    ))
                }
                _ => Outcome::Ignored,
            };
        }
        match key {
            Key::TradeBenchmark if matches!(self.screen, Screen::Galaxy | Screen::System) => {
                match BenchmarkCard::open(c, self.selected_world) {
                    Ok(card) => self.benchmark = Some(card),
                    Err(error) => return Outcome::Refused(error.to_string()),
                }
                Outcome::Updated
            }
            Key::Back => {
                if self.options {
                    self.options = false;
                } else if self.detail {
                    self.detail = false;
                } else {
                    return Outcome::Request(Request::Close);
                }
                Outcome::Updated
            }
            Key::NextTab | Key::PreviousTab => {
                let index = Screen::ALL
                    .iter()
                    .position(|s| *s == self.screen)
                    .unwrap_or(0);
                self.open(
                    Screen::ALL[(index
                        + if key == Key::NextTab {
                            1
                        } else {
                            Screen::ALL.len() - 1
                        })
                        % Screen::ALL.len()],
                );
                Outcome::Updated
            }
            Key::ClearSearch => {
                self.query.clear();
                self.search_index = 0;
                Outcome::Updated
            }
            _ => match self.screen {
                Screen::Galaxy | Screen::System => self.map_key(key, painted, c),
                Screen::Showroom => self.ship_key(key, c),
                Screen::Trading => self.market_key(key, c),
                Screen::Equipment => self.equipment_key(key, c),
            },
        }
    }
    fn search_key(&mut self, key: Key, c: &Context<'_>) -> Outcome {
        match key {
            Key::Back => self.searching = false,
            Key::Confirm => {
                if self.screen == Screen::Galaxy
                    && let Some(w) = c
                        .catalogue
                        .search_worlds(self.galaxy, &self.query)
                        .get(self.search_index)
                {
                    self.select_world(w.id, c);
                }
                self.searching = false;
            }
            Key::Erase => {
                self.query.pop();
                self.search_index = 0;
            }
            Key::ClearSearch => {
                self.query.clear();
                self.search_index = 0;
            }
            Key::Previous | Key::Next | Key::PagePrevious | Key::PageNext => {
                self.move_selection(selection_step(key), c)
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Updated
    }
    fn map_key(&mut self, key: Key, painted: &Frame, c: &Context<'_>) -> Outcome {
        match key {
            Key::Previous | Key::Next => self.move_selection(selection_step(key), c),
            Key::PagePrevious | Key::PageNext => {
                self.scroll_facts(
                    selection_step(key).signum() * painted.fact_page_rows,
                    painted,
                );
            }
            Key::Confirm => {
                if self.screen == Screen::Galaxy {
                    self.open(Screen::System);
                } else {
                    return self.route(c);
                }
            }
            Key::Search if self.screen == Screen::Galaxy => {
                self.searching = true;
                self.search_index = 0;
            }
            Key::MapColour if self.screen == Screen::Galaxy => {
                self.map_colour = (self.map_colour + 1) % 3
            }
            Key::LocalChart if self.screen == Screen::Galaxy => {
                let Some(nav) = c.world.snapshot().navigation else {
                    return Outcome::Refused("Commander navigation unavailable".into());
                };
                let local = !self.local;
                if local {
                    self.change_galaxy(nav.system.galaxy, c);
                }
                self.local = local;
            }
            Key::CurrentLocation => {
                if let Some(nav) = c.world.snapshot().navigation {
                    self.select_world(nav.system, c);
                    self.query.clear();
                }
            }
            Key::ProfitScan if self.screen == Screen::Galaxy => {
                self.profit_scan = !self.profit_scan;
                self.scroll = 0;
            }
            Key::NextGalaxy => self.change_galaxy(self.galaxy.saturating_add(1).min(7), c),
            Key::PreviousGalaxy => self.change_galaxy(self.galaxy.saturating_sub(1), c),
            Key::Seeds if self.screen == Screen::System => {
                return Outcome::Request(Request::ReviewSeeds);
            }
            Key::RecorderDesk | Key::CancelRecorder if self.screen == Screen::System => {
                return Outcome::Request(Request::ReviewRecorder(key == Key::CancelRecorder));
            }
            Key::ReliefDesk if self.screen == Screen::System => {
                return Outcome::Request(Request::ReviewRelief);
            }
            Key::RepairDesk if self.screen == Screen::System => {
                return Outcome::Request(Request::ReviewRepair);
            }
            Key::Clinic if self.screen == Screen::System => {
                return Outcome::Request(Request::ReviewClinic);
            }
            Key::Route => return self.route(c),
            Key::NextBody | Key::PreviousBody if self.screen == Screen::System => {
                let count = c
                    .navigation_bodies
                    .iter()
                    .filter(|b| b.id.system == self.selected_world)
                    .count();
                self.body_index = moved(
                    self.body_index,
                    if key == Key::NextBody { 1 } else { -1 },
                    count,
                );
            }
            Key::BodyRoute if self.screen == Screen::System => {
                return c
                    .navigation_bodies
                    .iter()
                    .filter(|b| b.id.system == self.selected_world)
                    .nth(self.body_index)
                    .map_or_else(
                        || Outcome::Refused("Select a local navigation body".into()),
                        |body| self.body_route(body.id, c),
                    );
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Updated
    }
    fn ship_key(&mut self, key: Key, c: &Context<'_>) -> Outcome {
        match key {
            Key::Previous | Key::Next | Key::PagePrevious | Key::PageNext => {
                self.move_selection(selection_step(key), c)
            }
            Key::Confirm | Key::Details => {
                self.detail = !self.detail;
                self.scroll = 0;
            }
            Key::Exchange => return self.exchange(c),
            Key::Search => {
                self.searching = true;
                self.search_index = 0;
            }
            Key::Compare => self.compare = !self.compare,
            Key::PinBaseline => self.baseline = Some(self.ship.clone()),
            Key::CurrentShip => self.baseline = None,
            _ => return self.model_key(key),
        }
        Outcome::Updated
    }
    fn model_key(&mut self, key: Key) -> Outcome {
        match key {
            Key::Rotate => self.rotation_paused = !self.rotation_paused,
            Key::NextAxis => self.axis = (self.axis + 1) % 3,
            Key::TurnLeft | Key::TurnRight => {
                let step = if key == Key::TurnLeft {
                    -std::f64::consts::PI / 12.0
                } else {
                    std::f64::consts::PI / 12.0
                };
                self.rotation_paused = true;
                match self.axis {
                    0 => self.turn(step, 0.0, 0.0),
                    1 => self.turn(0.0, step, 0.0),
                    _ => self.turn(0.0, 0.0, step),
                }
            }
            Key::ResetView => {
                self.orientation = Orientation::default();
                self.rotation_paused = true;
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Updated
    }
    fn market_key(&mut self, key: Key, c: &Context<'_>) -> Outcome {
        match key {
            Key::QuantityLess | Key::QuantityMore | Key::QuantityLessTen | Key::QuantityMoreTen => {
                let step = if matches!(key, Key::QuantityLessTen | Key::QuantityMoreTen) {
                    10
                } else {
                    1
                };
                self.quantity = if matches!(key, Key::QuantityLess | Key::QuantityLessTen) {
                    self.quantity.saturating_sub(step).max(1)
                } else {
                    let capacity = c
                        .world
                        .service_snapshot()
                        .map_or(0, |s| s.hold_capacity_tonnes);
                    self.quantity.saturating_add(step).min(
                        meridian_core::station_services::trade_quantity_limit(capacity),
                    )
                };
                Outcome::Updated
            }
            Key::Previous | Key::Next | Key::PagePrevious | Key::PageNext => {
                self.move_selection(selection_step(key), c);
                Outcome::Updated
            }
            Key::BuyMode | Key::SellMode => {
                self.sell = key == Key::SellMode;
                Outcome::Updated
            }
            Key::Confirm => self.commerce(!self.sell, c),
            Key::Buy => self.commerce(true, c),
            Key::Sell => self.commerce(false, c),
            Key::Refuel => match super::market_refuel_admission(c.world) {
                Ok(()) => Outcome::Request(Request::RefuelMarket),
                Err(reason) => Outcome::Refused(reason.into()),
            },
            _ => Outcome::Ignored,
        }
    }
    fn equipment_key(&mut self, key: Key, c: &Context<'_>) -> Outcome {
        match key {
            Key::Previous | Key::Next | Key::PagePrevious | Key::PageNext => {
                self.move_selection(selection_step(key), c)
            }
            Key::Confirm => {
                let operation = c
                    .equipment
                    .and_then(|panel| panel.rows.get(self.equipment_index))
                    .map_or(EquipmentOperation::Buy, |row| row.primary_operation());
                return self.equipment(operation, c);
            }
            Key::Buy => return self.equipment(EquipmentOperation::Buy, c),
            Key::Fit => return self.equipment(EquipmentOperation::Fit, c),
            Key::Store => return self.equipment(EquipmentOperation::Store, c),
            Key::Details => {
                self.detail = !self.detail;
                self.scroll = 0;
            }
            Key::Options => {
                self.options = !self.options;
                self.option_index = 0;
            }
            Key::NextSlot | Key::PreviousSlot => {
                return self.adjacent_slot(c, key == Key::NextSlot);
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Updated
    }
    fn adjacent_slot(&self, c: &Context<'_>, forward: bool) -> Outcome {
        let Some(panel) = c.equipment else {
            return Outcome::Refused("Equipment service unavailable".into());
        };
        let current = panel
            .slots
            .iter()
            .position(|slot| slot.id == panel.selected_slot)
            .unwrap_or(0);
        let count = panel.slots.len();
        for step in 1..=count {
            let offset = if forward { step } else { count - step };
            if let Some(slot) = panel.slots.get((current + offset) % count)
                && slot.available
            {
                return Outcome::Request(Request::InspectEquipmentSlot(slot.id.clone()));
            }
        }
        Outcome::Refused("No equipment slots available".into())
    }
    fn body_route(&self, id: NavigationBodyId, c: &Context<'_>) -> Outcome {
        if c.paused {
            return Outcome::Refused("Resume before setting a navigation target".into());
        }
        match c
            .navigation_bodies
            .iter()
            .find(|b| b.id == id && b.id.system == self.selected_world)
        {
            Some(body)
                if body.can_target && body.position_world.into_iter().all(f64::is_finite) =>
            {
                Outcome::Request(Request::ReviewBodyRoute(id))
            }
            Some(body) => Outcome::Refused(
                body.refusal
                    .clone()
                    .unwrap_or_else(|| "This body is not available for navigation".into()),
            ),
            None => Outcome::Refused("Navigation body is no longer available".into()),
        }
    }
    fn commerce(&self, buy: bool, c: &Context<'_>) -> Outcome {
        if c.paused {
            return Outcome::Refused("Resume before trading".into());
        }
        if c.world.commodity_quote(self.commodity).is_none() {
            return Outcome::Refused("Market service unavailable at this berth".into());
        }
        // Reserved cargo may be the actual selected T04 sale: only World decides admission.
        Outcome::Request(Request::ReviewCommodity {
            commodity: self.commodity,
            buy,
            quantity: self.quantity,
        })
    }
    fn route(&mut self, c: &Context<'_>) -> Outcome {
        if c.paused {
            return Outcome::Refused("Resume before reviewing travel".into());
        }
        if !(c.route_targets.contains(&self.selected_world)
            || c.world.field_relief_route().contains(&self.selected_world))
        {
            return Outcome::Refused(
                "Station scene and route admission are not available for this selection".into(),
            );
        }
        let has_market_route = c.world.snapshot().navigation.is_some_and(|nav| {
            meridian_core::navigation::ROUTE_SYSTEMS.contains(&nav.system)
                && meridian_core::navigation::ROUTE_SYSTEMS.contains(&self.selected_world)
        });
        if c.world.navigation_computer_grade() == NavigationGrade::Empty || !has_market_route {
            return Outcome::Request(Request::ReviewRoute(self.selected_world));
        }
        if c.world.active_route_progress().is_some_and(|progress| {
            progress.plan.destination() == self.selected_world
                || c.world
                    .snapshot()
                    .navigation
                    .is_some_and(|nav| nav.system == self.selected_world)
        }) {
            return self.open_route_progress(c);
        }
        match c.world.route_alternatives(self.selected_world) {
            Ok(candidates) => {
                self.route_chooser = Some(RouteChooser {
                    candidates,
                    selected: 0,
                    trade_detail: false,
                    detail_scroll: 0,
                });
                self.searching = false;
                Outcome::Updated
            }
            Err(error) => Outcome::Refused(error.to_string()),
        }
    }

    fn open_route_progress(&mut self, c: &Context<'_>) -> Outcome {
        if c.world.active_route_progress().is_none() {
            return Outcome::Refused("No active route".into());
        }
        self.route_chooser = Some(RouteChooser {
            candidates: Vec::new(),
            selected: 0,
            trade_detail: false,
            detail_scroll: 0,
        });
        self.searching = false;
        Outcome::Updated
    }

    pub(crate) fn close_route_chooser(&mut self) {
        self.route_chooser = None;
        self.bump();
    }
    fn exchange(&self, c: &Context<'_>) -> Outcome {
        if c.paused {
            return Outcome::Refused("Resume before exchanging ships".into());
        }
        if !c
            .catalogue
            .search_showroom(&self.query)
            .iter()
            .any(|o| o.id == self.ship)
        {
            return Outcome::Refused("Select a visible catalogue entry".into());
        }
        let Some(offer) = c.exchange_offer(&self.ship) else {
            return Outcome::Refused("No admitted ship exchange offer for this hull".into());
        };
        if let Some(reason) = offer.refusal {
            return Outcome::Refused(reason.into());
        }
        Outcome::Request(Request::ReviewShipExchange(self.ship.clone()))
    }
    fn equipment(&self, operation: EquipmentOperation, c: &Context<'_>) -> Outcome {
        if c.paused {
            return Outcome::Refused("Resume before changing equipment".into());
        }
        let Some(panel) = c.equipment else {
            return Outcome::Refused("Modular equipment state is unavailable".into());
        };
        let Some(row) = panel.rows.get(self.equipment_index) else {
            return Outcome::Refused("Select an equipment item".into());
        };
        if let Some(reason) = &row.refusal {
            return Outcome::Refused(reason.clone());
        }
        let option = if self.options {
            let Some(option) = row.options.get(self.option_index) else {
                return Outcome::Refused("Select a module option".into());
            };
            if let Some(reason) = &option.refusal {
                return Outcome::Refused(reason.clone());
            }
            Some(option.id.clone())
        } else {
            None
        };
        let operation = if option.is_some() {
            EquipmentOperation::Configure
        } else {
            operation
        };
        let allowed = match operation {
            EquipmentOperation::Buy => row.can_buy,
            EquipmentOperation::Fit => row.can_fit && row.instance.is_some(),
            EquipmentOperation::Store => row.can_store && row.instance.is_some(),
            EquipmentOperation::Configure => row.instance.is_some(),
        };
        if !allowed {
            return Outcome::Refused(
                "The current item, slot or offer does not permit this action".into(),
            );
        }
        Outcome::Request(Request::ReviewEquipment {
            node: row.node.clone(),
            instance: if operation == EquipmentOperation::Buy {
                None
            } else {
                row.instance
            },
            slot: panel.selected_slot.clone(),
            operation,
            option,
        })
    }
}

fn selection_step(key: Key) -> i32 {
    match key {
        Key::Previous => -1,
        Key::Next => 1,
        Key::PagePrevious => -8,
        _ => 8,
    }
}
