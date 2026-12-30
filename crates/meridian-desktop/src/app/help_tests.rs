//! Actual host routing and core snapshots, without a synthetic gameplay input loop.
use super::{
    Action, App, Docked, ElementState, FlightInput, FrameAdvance, KeyCode, PhysicalKey, ui,
};
use crate::profile::tests::{TestDirectory, open};

fn ok<T, E: std::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|error| panic!("{error:?}"))
}
fn app(directory: &TestDirectory) -> App {
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(98103)));
    App::with_profile(profile)
}
fn press(app: &mut App, code: KeyCode, text: Option<&str>) -> Option<KeyCode> {
    app.route_keyboard(PhysicalKey::Code(code), ElementState::Pressed, false, text)
}
fn paint(app: &mut App) -> ui::Frame {
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let menu = app.docked.as_mut().unwrap_or_else(|| panic!("menu"));
    let frame = ok(menu.build_frame(&app.game.world, viewport, 0.0));
    menu.presented(frame.clone());
    frame
}
fn station(app: &mut App, screen: ui::Screen) {
    let mut menu = ok(Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, screen));
    app.docked = Some(menu);
    paint(app);
}

#[test]
fn p_toggles_chart_profit_scan_without_pausing_or_mutating_world() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    station(&mut app, ui::Screen::Galaxy);
    let before = ok(app.game.world.save_bytes());
    let paused = app.paused;
    assert_eq!(press(&mut app, KeyCode::KeyP, Some("p")), None);
    let shown = paint(&mut app);
    assert!(
        shown
            .labels
            .iter()
            .any(|label| label.text == "P: Profit scan ON")
    );
    assert!(
        shown
            .labels
            .iter()
            .any(|label| label.text.contains("Renas:"))
    );
    assert_eq!(app.paused, paused);
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(press(&mut app, KeyCode::KeyP, Some("p")), None);
    assert!(
        paint(&mut app)
            .labels
            .iter()
            .any(|label| label.text == "P: Profit scan OFF")
    );
    assert_eq!(press(&mut app, KeyCode::KeyH, Some("h")), None);
    assert!(app.help.as_ref().is_some_and(|help| {
        help.lines
            .iter()
            .any(|line| line.contains("P Toggle best-profit"))
    }));
    assert_eq!(press(&mut app, KeyCode::Escape, None), None);
    station(&mut app, ui::Screen::System);
    assert_eq!(
        press(&mut app, KeyCode::KeyP, Some("p")),
        Some(KeyCode::KeyP)
    );
    app.docked = None;
    assert_eq!(
        press(&mut app, KeyCode::KeyP, Some("p")),
        Some(KeyCode::KeyP)
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn every_station_help_retains_its_screen_selection_and_all_navigation_bindings() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    for screen in ui::Screen::ALL {
        station(&mut app, screen);
        app.menu_input(ui::Input::Key(ui::Key::Next));
        let before = paint(&mut app);
        let save = ok(app.game.world.save_bytes());
        assert_eq!(press(&mut app, KeyCode::KeyH, Some("h")), None);
        let panel = app.help.as_ref().unwrap_or_else(|| panic!("help"));
        let text = panel.lines.join("\n");
        for required in [
            "1 Galaxy",
            "2 System",
            "3 Showroom",
            "4 Market",
            "5 Equipment",
            "Tab / Shift+Tab",
            "Escape Back",
        ] {
            assert!(text.contains(required), "{screen:?} omitted {required}");
        }
        for code in [
            KeyCode::Enter,
            KeyCode::KeyG,
            KeyCode::KeyX,
            KeyCode::Digit1,
            KeyCode::Tab,
            KeyCode::KeyS,
            KeyCode::KeyR,
            KeyCode::KeyP,
            KeyCode::KeyL,
        ] {
            assert_eq!(press(&mut app, code, None), None);
        }
        app.menu_input(ui::Input::Key(ui::Key::Next));
        app.scroll(2.0);
        app.pointer([200.0, 180.0]);
        assert_eq!(press(&mut app, KeyCode::Escape, None), None);
        assert!(app.help.is_none());
        let after = paint(&mut app);
        assert_eq!(after.screen, before.screen);
        assert_eq!(after.labels, before.labels);
        assert_eq!(ok(app.game.world.save_bytes()), save);
    }
}

#[test]
fn chart_trade_lesson_flies_to_selected_lareria_and_returns_to_renas_after_continue() {
    use crate::profile::trade_lesson_tests::{finish_journey, journey};
    use meridian_core::navigation::{RouteStatus, SystemId};

    fn select_lareria(app: &mut App) {
        station(app, ui::Screen::Galaxy);
        app.menu_input(ui::Input::Key(ui::Key::Search));
        paint(app);
        app.menu_input(ui::Input::Text("Lareria".into()));
        paint(app);
        app.menu_input(ui::Input::Key(ui::Key::Confirm));
        paint(app);
        assert_eq!(press(app, KeyCode::Digit7, Some("7")), None);
    }
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let before = ok(app.game.world.save_bytes());
    select_lareria(&mut app);
    assert!(app.menu_active());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    let route = ok(app.game.world.route_alternatives(SystemId::RENAS))[0]
        .plan
        .clone();
    let tick = app.game.world.snapshot().tick;
    ok(app.game.world.set_navigation_route(&route, tick));
    journey(&mut app.game);
    assert_eq!(
        app.game
            .world
            .active_route_progress()
            .map(|route| route.status),
        Some(RouteStatus::Complete)
    );
    select_lareria(&mut app);
    assert!(!app.menu_active());
    assert!(
        app.game
            .lines(true, None)
            .join(" ")
            .contains("DESTINATION LARERIA")
    );
    app.game_key(KeyCode::KeyR);
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::Digit7);
    app.game_key(KeyCode::KeyR);
    let plan = app
        .game
        .session
        .pending_trade
        .and_then(|r| r.plan())
        .unwrap_or_else(|| panic!("missing chart plan"));
    assert_eq!((plan.destination, plan.fuel_debit), (SystemId::LARERIA, 73));
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::KeyG);
    app.show_station_commander();
    app.load_profile();
    assert!(app.commander_open);
    let before_details = ok(app.game.world.save_bytes());
    let code = press(&mut app, KeyCode::Digit7, Some("7"));
    assert_eq!(code, Some(KeyCode::Digit7));
    assert!(app.commander_key(KeyCode::Digit7));
    assert!(!app.commander_open);
    assert_eq!(ok(app.game.world.save_bytes()), before_details);
    let goal = app.game.lines(true, None).join(" ");
    assert!(goal.contains("Deliver the original tonne of Food to LARERIA"));
    assert_eq!(
        app.game
            .world
            .active_route_progress()
            .map(|route| route.status),
        Some(RouteStatus::Complete)
    );
    app.game_key(KeyCode::KeyL);
    ok(app.game.world.step(meridian_core::FlightInput::default()));
    app.game_key(KeyCode::KeyJ);
    assert_eq!(
        app.game
            .world
            .snapshot()
            .navigation
            .and_then(|navigation| navigation.travel)
            .map(|travel| travel.destination),
        Some(SystemId::LARERIA)
    );
    finish_journey(&mut app.game);
    assert_eq!(
        app.game.world.current_dock_context().map(|d| d.system()),
        Some(SystemId::LARERIA)
    );
    let cash = app
        .game
        .world
        .credits_tenths()
        .unwrap_or_else(|| panic!("missing account"));
    app.game_key(KeyCode::KeyF);
    assert_eq!(app.game.world.credits_tenths(), Some(cash - 214));
    ok(app.game.command(Action::SellSelected));
    ok(app.game.continue_saved());
    journey(&mut app.game);
    assert_eq!(
        app.game.world.current_dock_context().map(|d| d.system()),
        Some(SystemId::RENAS)
    );
    app.game_key(KeyCode::Digit7);
    app.game_key(KeyCode::KeyR);
    let before = app.game.world.credits_tenths();
    app.game_key(KeyCode::Enter);
    ok(app.game.continue_saved());
    let state = app
        .game
        .world
        .navigation_trade_snapshot()
        .unwrap_or_else(|| panic!("missing trade"));
    assert_eq!(state.attempts[0].fuel_units_used, 146);
    assert_eq!(
        state.attempts[0].buy.map(|buy| buy.tonne),
        state.attempts[0].sale.map(|sale| sale.tonne)
    );
    assert!(state.trace.is_some());
    assert_eq!(app.game.world.credits_tenths(), before);
}

#[test]
fn completed_direct_chart_course_yields_to_the_confirmed_trade_lesson() {
    use crate::profile::trade_lesson_tests::finish_journey;
    use meridian_core::{ModuleAction, ModuleKind, navigation::SystemId};

    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let modules = app
        .game
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("commander modules"));
    let computer = modules
        .items
        .iter()
        .find(|item| item.kind == ModuleKind::BasicNavigation && item.slot.is_some())
        .unwrap_or_else(|| panic!("fitted basic computer"));
    ok(app
        .game
        .command(Action::Module(ModuleAction::Store { item: computer.id })));
    station(&mut app, ui::Screen::Galaxy);
    let menu = app.docked.as_mut().unwrap_or_else(|| panic!("chart"));
    menu.route = Some(SystemId::AVENOR);
    menu.close();
    app.game_key(KeyCode::KeyL);
    ok(app.game.world.step(meridian_core::FlightInput::default()));
    app.game_key(KeyCode::KeyJ);
    assert!(
        app.game
            .world
            .snapshot()
            .navigation
            .is_some_and(|navigation| navigation.travel.is_none())
    );
    app.docked.as_mut().unwrap_or_else(|| panic!("chart")).route = Some(SystemId::RENAS);
    app.game_key(KeyCode::KeyJ);
    finish_journey(&mut app.game);
    assert_eq!(
        app.game
            .world
            .current_dock_context()
            .map(|dock| dock.system()),
        Some(SystemId::RENAS)
    );
    assert!(app.game.world.active_route_progress().is_none());

    let menu = app.docked.as_mut().unwrap_or_else(|| panic!("chart"));
    ok(menu.open(&app.game.world, ui::Screen::Galaxy));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Search));
    paint(&mut app);
    app.menu_input(ui::Input::Text("Lareria".into()));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Confirm));
    paint(&mut app);
    assert_eq!(press(&mut app, KeyCode::Digit7, Some("7")), None);
    assert_eq!(
        app.docked.as_ref().and_then(|menu| menu.route),
        Some(SystemId::RENAS)
    );
    app.game_key(KeyCode::KeyR);
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::Digit7);
    app.game_key(KeyCode::KeyR);
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::KeyG);
    app.game_key(KeyCode::KeyL);
    ok(app.game.world.step(meridian_core::FlightInput::default()));
    app.game_key(KeyCode::KeyJ);
    assert_eq!(
        app.game
            .world
            .snapshot()
            .navigation
            .and_then(|nav| nav.travel)
            .map(|spool| spool.destination),
        Some(SystemId::LARERIA)
    );
    assert!(app.docked.as_ref().is_none_or(|menu| menu.route.is_none()));
}

#[test]
fn market_trade_lesson_keeps_the_selected_goods_through_review_and_continue() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    station(&mut app, ui::Screen::Trading);
    app.menu_input(ui::Input::Key(ui::Key::Next));
    assert_eq!(press(&mut app, KeyCode::Digit7, Some("7")), None);
    assert!(
        app.menu_active(),
        "an unpresented commodity cannot start a lesson"
    );
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Buy));
    let before = ok(app.game.world.save_bytes());
    assert_eq!(press(&mut app, KeyCode::Digit7, Some("7")), None);
    assert!(app.docked.as_ref().is_some_and(Docked::review_pending));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    // The old market frame cannot cancel a review it has never displayed.
    app.menu_input(ui::Input::Key(ui::Key::Back));
    assert!(app.docked.as_ref().is_some_and(Docked::review_pending));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Back));
    assert!(!app.docked.as_ref().is_some_and(Docked::review_pending));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    paint(&mut app);
    assert_eq!(press(&mut app, KeyCode::Digit7, Some("7")), None);
    assert!(!app.menu_active());
    app.game_key(KeyCode::KeyT);
    app.game_key(KeyCode::Digit7);
    app.game_key(KeyCode::KeyR);
    let first_review = app.game.session.pending_trade;
    assert!(first_review.is_some());
    app.game_key(KeyCode::KeyR);
    assert_eq!(app.game.session.pending_trade, first_review);
    app.game_key(KeyCode::Enter);
    assert_eq!(
        app.game
            .world
            .mission_snapshot()
            .map(|mission| mission.freight.held_tonnes),
        Some(0)
    );
    app.game_key(KeyCode::Digit7);
    app.game_key(KeyCode::KeyR);
    let plan = app
        .game
        .session
        .pending_trade
        .and_then(|review| review.plan())
        .unwrap_or_else(|| panic!("missing selected trade plan"));
    assert_eq!(
        plan.commodity,
        meridian_core::station_services::CommodityId::Furs
    );
    app.game_key(KeyCode::Enter);
    ok(app.game.continue_saved());
    station(&mut app, ui::Screen::Trading);
    assert_eq!(press(&mut app, KeyCode::Digit7, Some("7")), None);
    app.game_key(KeyCode::BracketLeft);
    app.game_key(KeyCode::KeyG);
    let state = app
        .game
        .world
        .navigation_trade_snapshot()
        .unwrap_or_else(|| panic!("missing trade lesson"));
    assert!(state.attempts[0].held_tonne.is_some());
    assert_eq!(app.game.world.commodity_quantity(plan.commodity), Some(1));
}

#[test]
fn help_above_a_real_purchase_review_cannot_confirm_cancel_save_or_spend() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    station(&mut app, ui::Screen::Trading);
    app.menu_input(ui::Input::Key(ui::Key::Buy));
    let review = paint(&mut app);
    let panel = app
        .docked
        .as_ref()
        .unwrap_or_else(|| panic!("menu"))
        .help_panel();
    assert!(panel.title.to_ascii_lowercase().contains("buy"));
    assert!(
        panel
            .lines
            .iter()
            .any(|line| line == "After help: Escape / B cancels the review")
    );
    assert_eq!(
        crate::docked::key(KeyCode::Escape, false, ui::Screen::Trading),
        Some(ui::Key::Back)
    );
    let world = ok(app.game.world.save_bytes());
    let disk = std::fs::read(directory.0.join("commander.meridian")).ok();
    press(&mut app, KeyCode::KeyH, Some("h"));
    assert_eq!(
        app.help.as_ref().map(|help| help.title.as_str()),
        Some(panel.title.as_str())
    );
    assert_eq!(press(&mut app, KeyCode::Enter, None), None);
    app.menu_input(ui::Input::Key(ui::Key::Confirm));
    assert_eq!(app.advance_frame(true, 60), FrameAdvance::Continue(None));
    assert_eq!(ok(app.game.world.save_bytes()), world);
    assert_eq!(
        std::fs::read(directory.0.join("commander.meridian")).ok(),
        disk
    );
    press(&mut app, KeyCode::Escape, None);
    assert_eq!(paint(&mut app).labels, review.labels);
    // The original review remains actionable after help is gone.
    app.menu_input(ui::Input::Key(ui::Key::Confirm));
    assert_ne!(ok(app.game.world.save_bytes()), world);
}

fn station_equipment_key(app: &mut App, code: KeyCode) {
    if let Some(code) = press(app, code, None) {
        let key = crate::docked::key(code, false, ui::Screen::Equipment)
            .unwrap_or_else(|| panic!("Equipment key"));
        app.menu_input(ui::Input::Key(key));
    }
}

fn queue_fit_after_store(directory: &TestDirectory) -> (App, Vec<u8>) {
    use meridian_core::ModuleSlot;

    let mut app = app(directory);
    station(&mut app, ui::Screen::Equipment);
    for _ in 0..12 {
        station_equipment_key(&mut app, KeyCode::KeyU);
        paint(&mut app);
        if app.docked.as_ref().is_some_and(Docked::review_pending) {
            break;
        }
        station_equipment_key(&mut app, KeyCode::ArrowDown);
        paint(&mut app);
    }
    assert!(app.docked.as_ref().is_some_and(Docked::review_pending));
    station_equipment_key(&mut app, KeyCode::Enter);
    let stored = ok(app.game.world.save_bytes());
    assert_eq!(
        ok(std::fs::read(directory.0.join("commander.meridian"))),
        stored
    );
    let original = app
        .game
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("owned equipment"));
    assert!(
        original
            .items
            .iter()
            .all(|item| item.slot != Some(ModuleSlot::FrontLaser))
    );
    station_equipment_key(&mut app, KeyCode::KeyY);
    (app, stored)
}

fn skip_queued_fit_frame(app: &mut App) {
    let frame = ok(app.docked_frame(0.0, |_| Some([1280.0, 720.0])));
    assert!(frame.is_some());
    assert!(app.docked.as_ref().is_some_and(Docked::review_pending));
    assert!(ok(App::complete_presentation(
        Ok(super::Presentation::Skipped),
        &mut app.docked,
        frame,
        false,
        false,
        || {},
    )));
}

#[test]
fn help_discards_immediate_fit_before_it_can_be_presented_or_confirmed() {
    for skipped_draw in [false, true] {
        let directory = TestDirectory::new();
        let (mut app, stored) = queue_fit_after_store(&directory);
        if skipped_draw {
            skip_queued_fit_frame(&mut app);
        }
        assert_eq!(press(&mut app, KeyCode::KeyH, Some("h")), None);
        assert!(app.help.is_some());
        assert!(!app.docked.as_ref().is_some_and(Docked::review_pending));
        let behind_help = ok(app.docked_frame(0.0, |_| Some([1280.0, 720.0])));
        assert!(behind_help.is_some());
        assert!(!ok(App::complete_presentation(
            Ok(super::Presentation::Presented),
            &mut app.docked,
            behind_help,
            false,
            false,
            || {},
        )));
        assert!(!app.docked.as_ref().is_some_and(Docked::review_pending));
        assert_eq!(press(&mut app, KeyCode::Escape, None), None);
        assert!(app.help.is_none());
        station_equipment_key(&mut app, KeyCode::Enter);
        assert_eq!(ok(app.game.world.save_bytes()), stored);
        assert_eq!(
            ok(std::fs::read(directory.0.join("commander.meridian"))),
            stored
        );
    }
}

#[test]
fn focus_loss_discards_an_unseen_fit_without_opening_help() {
    let directory = TestDirectory::new();
    let (mut app, stored) = queue_fit_after_store(&directory);
    skip_queued_fit_frame(&mut app);
    let equipment = app.game.world.modular_equipment_snapshot();
    app.focus_changed(false);
    assert!(!app.docked.as_ref().is_some_and(Docked::review_pending));
    app.focus_changed(true);
    assert!(app.help.is_none());
    paint(&mut app);
    assert!(!app.docked.as_ref().is_some_and(Docked::review_pending));
    assert_eq!(app.game.world.modular_equipment_snapshot(), equipment);
    assert_eq!(
        ok(std::fs::read(directory.0.join("commander.meridian"))),
        stored
    );
}

#[test]
fn question_help_preserves_literal_h_search_through_focus_and_occlusion() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    station(&mut app, ui::Screen::Galaxy);
    app.menu_input(ui::Input::Key(ui::Key::Search));
    // Text routing follows current controller state even before its next paint.
    assert_eq!(press(&mut app, KeyCode::KeyH, Some("h")), None);
    // A composing keyboard can report a physical key before it supplies printable text.
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert_eq!(press(&mut app, KeyCode::Digit3, None), None);
    assert_eq!(press(&mut app, KeyCode::Digit3, Some("#")), None);
    assert!(app.game.session.help_review().is_none());
    app.modifiers = winit::keyboard::ModifiersState::empty();
    let search = paint(&mut app);
    assert!(search.search_active);
    assert!(app.help.is_none());
    let save = ok(app.game.world.save_bytes());
    assert_eq!(press(&mut app, KeyCode::Slash, Some("?")), None);
    assert!(app.help.is_some());
    app.focus_changed(false);
    app.occlusion_changed(true);
    app.focus_changed(true);
    app.occlusion_changed(false);
    press(&mut app, KeyCode::KeyH, Some("h"));
    assert!(app.help.is_none());
    let restored = paint(&mut app);
    assert!(restored.search_active);
    assert_eq!(restored.labels, search.labels);
    assert_eq!(ok(app.game.world.save_bytes()), save);
}

#[test]
fn help_freezes_actual_flight_without_changing_manual_pause_or_replaying_held_fire() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.world.request_launch(0));
    ok(app.game.world.step(FlightInput::default()));
    for manually_paused in [false, true] {
        app.paused = manually_paused;
        ok(app
            .game
            .world
            .request_pause(manually_paused, app.game.world.snapshot().tick));
        app.keys.extend([KeyCode::KeyW, KeyCode::KeyZ]);
        let saved = ok(app.game.world.save_bytes());
        press(&mut app, KeyCode::KeyH, Some("h"));
        assert!(app.keys.is_empty());
        assert!(!app.simulation_active());
        app.focus_changed(false);
        app.focus_changed(true);
        assert_eq!(app.advance_frame(true, 600), FrameAdvance::Continue(None));
        assert_eq!(ok(app.game.world.save_bytes()), saved);
        assert_eq!(press(&mut app, KeyCode::KeyP, None), None);
        assert_eq!(app.paused, manually_paused);
        press(&mut app, KeyCode::Slash, Some("?"));
        assert_eq!(app.simulation_active(), !manually_paused);
        assert!(app.keys.is_empty());
        assert_eq!(ok(app.game.world.save_bytes()), saved);
        if !manually_paused {
            assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
            assert!(app.pulse.is_none());
            assert!(app.mining.is_none());
        }
    }
}

#[test]
fn flight_help_lists_the_computer_keys_and_consumes_them_while_open() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.command(Action::Launch));
    for _ in 0..120 {
        ok(app.game.world.step(FlightInput::default()));
    }
    let before = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyH, Some("h"));
    let help = app.help.as_ref().unwrap_or_else(|| panic!("flight help"));
    let text = help.lines.join("\n");
    for binding in [
        "N Start or cancel auto-docking",
        "Tab Next target, then clear",
        "Shift+M Rock/ore | Shift+V Wreck cargo | Fit core + matching targeting module",
        "F Full assist, face only, or manual",
        "Basic aligns | Advanced approaches | Docking+nav docks | Specialists auto-work",
        "Space Use work tool",
        "T Lock, arm, then safe and advance",
        "Shift+I Target details",
        "Y Energy",
        "R Routes",
    ] {
        assert!(text.contains(binding), "Missing {binding}");
    }
    for key in [
        KeyCode::KeyN,
        KeyCode::KeyT,
        KeyCode::KeyF,
        KeyCode::Tab,
        KeyCode::Backspace,
    ] {
        assert_eq!(press(&mut app, key, None), None);
    }
    assert!(app.help.is_some());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!app.game.world.auto_docking_active());
    press(&mut app, KeyCode::Escape, None);
    app.game_key(KeyCode::KeyN);
    assert!(app.game.world.auto_docking_active());
    assert!(app.game.lines(true, None).is_empty());
    let saved = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyH, Some("h"));
    press(&mut app, KeyCode::KeyI, Some("i"));
    let panel = app
        .help
        .as_ref()
        .unwrap_or_else(|| panic!("missing flight status"));
    assert_eq!(panel.title, "Flight status");
    assert!(panel.lines.iter().any(|line| line.contains("AUTO DOCK")));
    press(&mut app, KeyCode::Escape, None);
    assert_eq!(ok(app.game.world.save_bytes()), saved);
    app.game_key(KeyCode::KeyN);
    assert!(!app.game.world.auto_docking_active());
    app.game_key(KeyCode::KeyN);
    press(&mut app, KeyCode::KeyH, Some("h"));
    assert!(app.game.world.auto_docking_active());
    app.focus_changed(false);
    assert!(!app.game.world.auto_docking_active());
    assert!(app.help.is_some());
}

#[test]
fn title_help_intercepts_new_continue_quit_and_repeated_toggle_without_a_profile_change() {
    let directory = TestDirectory::new();
    let profile = open(&directory.0);
    let mut app = App::with_profile(profile);
    assert!(!app.game.playing());
    press(&mut app, KeyCode::KeyH, Some("h"));
    let title = app.help.clone();
    for code in [KeyCode::KeyN, KeyCode::KeyC, KeyCode::Enter, KeyCode::KeyS] {
        assert_eq!(press(&mut app, code, None), None);
    }
    assert_eq!(
        app.route_keyboard(
            PhysicalKey::Code(KeyCode::KeyH),
            ElementState::Pressed,
            true,
            Some("h")
        ),
        None
    );
    assert_eq!(app.help, title);
    assert!(!app.game.playing());
    press(&mut app, KeyCode::Escape, None);
    assert!(app.help.is_none());
    assert!(!app.game.playing());
    assert_eq!(
        press(&mut app, KeyCode::KeyN, Some("n")),
        Some(KeyCode::KeyN)
    );
}

#[test]
fn session_review_help_uses_b_cancel_and_escape_first_only_dismisses_help() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    assert!(!app.menu_active());
    ok(app.game.command(Action::ReviewTradeLesson));
    let pending = app
        .game
        .session
        .pending_trade
        .unwrap_or_else(|| panic!("real trade review"));
    let before = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyH, Some("h"));
    let panel = app.help.as_ref().unwrap_or_else(|| panic!("help"));
    assert!(panel.title.contains("Trade lesson review"));
    assert!(
        panel
            .lines
            .iter()
            .any(|line| line == "After help: B cancels the review; Escape opens the Quit menu")
    );
    assert!(
        !panel
            .lines
            .iter()
            .any(|line| line.contains("Escape / B cancels"))
    );
    assert_eq!(press(&mut app, KeyCode::Enter, None), None);
    assert_eq!(press(&mut app, KeyCode::Escape, None), None);
    assert!(app.help.is_none());
    assert_eq!(app.game.session.pending_trade, Some(pending));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    // The real non-menu App handler maps B to Session cancellation after help closes.
    assert_eq!(
        press(&mut app, KeyCode::KeyB, Some("b")),
        Some(KeyCode::KeyB)
    );
    app.game_key(KeyCode::KeyB);
    assert!(app.game.session.pending_trade.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn training_shortcuts_open_the_same_review_from_commander_and_station() {
    use winit::keyboard::ModifiersState;
    for (digit, action) in [
        (KeyCode::Digit1, Action::ReviewFlightLesson),
        (KeyCode::Digit2, Action::CancelFlightLesson),
        (KeyCode::Digit3, Action::ReviewPractice),
        (KeyCode::Digit4, Action::ReviewPracticeReception),
        (KeyCode::Digit5, Action::ReviewPracticeClosure),
    ] {
        let expected_dir = TestDirectory::new();
        let mut expected = app(&expected_dir);
        let message = expected.game.command(action).unwrap_or_else(|error| error);
        for from_commander in [true, false] {
            let dir = TestDirectory::new();
            let mut app = app(&dir);
            station(&mut app, ui::Screen::System);
            if from_commander {
                app.show_station_commander();
                assert!(app.commander_open);
            }
            app.modifiers = ModifiersState::SHIFT;
            assert_eq!(press(&mut app, digit, None), None);
            assert!(!app.commander_open && !app.menu_active());
            assert_eq!(app.notice.text.as_deref(), Some(message.as_str()));
            assert_eq!(
                app.game.session.help_review(),
                expected.game.session.help_review()
            );
            assert!(!dir.0.join("commander.meridian").exists());
        }
    }
}

#[test]
fn control_shortcuts_preserve_modal_enter_and_use_the_correct_save_slot() {
    use winit::keyboard::ModifiersState;
    let dir = TestDirectory::new();
    let mut ordinary = app(&dir);
    let fleet = dir.0.join("commander.meridian");
    press(&mut ordinary, KeyCode::KeyH, None);
    ordinary.modifiers = ModifiersState::CONTROL;
    for code in [KeyCode::KeyS, KeyCode::KeyR, KeyCode::Enter] {
        assert_eq!(press(&mut ordinary, code, None), None);
        assert!(ordinary.help.is_some());
    }
    assert!(!fleet.exists());
    ordinary.modifiers = ModifiersState::empty();
    press(&mut ordinary, KeyCode::Escape, None);
    assert!(ordinary.help.is_none());
    ordinary.modifiers = ModifiersState::CONTROL;
    assert_eq!(press(&mut ordinary, KeyCode::KeyS, Some("s")), None);
    assert!(!ordinary.keys.contains(&KeyCode::KeyS));
    let saved = ok(std::fs::read(&fleet));
    let opening = ordinary.game.world.snapshot();
    ordinary.game_key(KeyCode::KeyL);
    ordinary
        .game
        .world
        .step(FlightInput::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_ne!(ordinary.game.world.snapshot(), opening);
    assert_eq!(press(&mut ordinary, KeyCode::KeyR, Some("r")), None);
    assert_eq!(ordinary.game.world.snapshot(), opening);
    let mut preview = App::with_profile(ok(crate::profile::Profile::open_medusa_preview(
        dir.0.clone(),
    )));
    preview.modifiers = ModifiersState::CONTROL;
    assert_eq!(press(&mut preview, KeyCode::KeyS, None), None);
    assert!(!preview.keys.contains(&KeyCode::KeyS));
    let prior = preview.game.world.snapshot();
    assert!(dir.0.join("medusa-preview.meridian").is_file());
    ok(preview.game.world.request_launch(prior.tick));
    ok(preview.game.world.step(FlightInput::default()));
    assert_eq!(press(&mut preview, KeyCode::KeyR, None), None);
    assert_eq!(preview.game.world.snapshot(), prior);
    assert_eq!(ok(std::fs::read(fleet)), saved);
}

#[test]
fn flight_status_cycles_notice_positions_and_keeps_the_last_launch_notice() {
    use crate::hud::cockpit::notice::Placement;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let launch = ok(app.game.command(Action::Launch));
    app.notice.set(launch.clone());
    ok(app.game.world.step(FlightInput::default()));
    let before = ok(app.game.world.save_bytes());
    let prepared = ok(app.prepare_presentation(true, None, 0., |_| None));
    assert_eq!(prepared.hud_lines.as_slice(), std::slice::from_ref(&launch));
    let deadline = app
        .notice
        .expires
        .unwrap_or_else(|| panic!("timed launch feedback"));
    assert!(app.expire_hud_notice(deadline));
    press(&mut app, KeyCode::KeyH, Some("h"));
    press(&mut app, KeyCode::KeyI, Some("i"));
    for expected in [
        Placement::Instruments,
        Placement::UpperLeft,
        Placement::UpperRight,
        Placement::StatusOnly,
        Placement::Instruments,
    ] {
        assert_eq!(app.notice_placement, expected);
        let panel = app.help.as_ref().unwrap_or_else(|| panic!("status card"));
        assert!(
            panel
                .lines
                .iter()
                .any(|line| line == &format!("Notice position: {}", expected.name()))
        );
        assert!(panel.lines.iter().any(|line| line.contains(&launch)));
        assert!(panel.footer.contains("N Change notice position"));
        press(&mut app, KeyCode::KeyN, Some("n"));
    }
    press(&mut app, KeyCode::Escape, None);
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

fn earned_receiving_app(directory: &TestDirectory, checkpoint: &str) -> App {
    let path = std::env::var_os(checkpoint)
        .unwrap_or_else(|| panic!("provide the earned checkpoint in {checkpoint}"));
    ok(std::fs::copy(path, directory.0.join("commander.meridian")));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let mut app = App::with_profile(profile);
    app.show_station_commander();
    app
}

#[test]
#[ignore = "uses the C08 core journey's earned Lareria checkpoint"]
fn c08_earned_lareria_commander_cancels_then_saves_same_ark_and_vault_key_return() {
    exercise_receiving(
        "MERIDIAN_C08_LARERIA_CHECKPOINT",
        "forty seed tonnes and its six crew",
        "Original vault key returned",
        |w| w.wayfarer_ark_returned_escrow_tenths(),
        9934,
    );
}

#[test]
#[ignore = "uses the C08 journey's earned Enmadan recorder-carrier berth"]
fn c08_earned_enmadan_commander_cancels_then_returns_the_original_recorder() {
    exercise_receiving(
        "MERIDIAN_C08_ENMADAN_CHECKPOINT",
        "marked launch and both original crew",
        "Enmadan received both crew and the recorder",
        |w| w.wayfarer_rescue_returned_escrow_tenths(),
        9978,
    );
}

#[test]
#[ignore = "requires the earned physical return to Enlirin after ark loss"]
fn c08_earned_reserve_review_cancel_register_and_reopen() {
    let dir = TestDirectory::new();
    let mut app = earned_receiving_app(&dir, "MERIDIAN_C08_RESERVE_CHECKPOINT");
    let slot = dir.0.join("commander.meridian");
    let before = ok(std::fs::read(&slot));
    let credits = app.game.world.credits_tenths();
    assert!(app.game.world.wayfarer_ark_destroyed());
    for key in [KeyCode::Escape, KeyCode::Enter] {
        assert_eq!(press(&mut app, KeyCode::KeyW, Some("w")), None);
        assert!(
            app.help
                .as_ref()
                .is_some_and(|p| p.lines.iter().any(|l| l.contains("last reserve")))
        );
        assert_eq!(press(&mut app, key, None), None);
        if key == KeyCode::Escape {
            assert_eq!(ok(std::fs::read(&slot)), before);
        }
    }
    drop(app);
    let mut cold = open(&dir.0);
    ok(cold.continue_saved());
    assert!(
        cold.world
            .wayfarer_registered_ark()
            .is_some_and(|a| a.ark.reserve && a.stock().count() == 46)
    );
    assert_eq!(cold.world.credits_tenths(), credits);
    assert!(cold.world.review_wayfarer_induction().is_err());
}
#[test]
#[ignore = "requires the earned recovery checkpoint in an ordinary build"]
fn c08_standard_build_can_register_reserve() {
    standard_receiving_review("MERIDIAN_C08_RESERVE_CHECKPOINT");
}
fn exercise_receiving(
    checkpoint: &str,
    review: &str,
    confirmation: &str,
    returned: impl FnOnce(&meridian_core::World) -> Option<u16>,
    balance: u16,
) {
    let dir = TestDirectory::new();
    let mut app = earned_receiving_app(&dir, checkpoint);
    let slot = dir.0.join("commander.meridian");
    let before = ok(std::fs::read(&slot));
    let credits = app.game.world.credits_tenths();
    let cargo = app
        .game
        .world
        .service_snapshot()
        .unwrap_or_else(|| panic!("hold"))
        .used_tonnes;
    for confirm in [false, true] {
        assert_eq!(press(&mut app, KeyCode::KeyW, Some("w")), None);
        assert!(
            app.help
                .as_ref()
                .is_some_and(|p| { p.lines.iter().any(|l| l.contains(review)) })
        );
        assert_eq!(
            press(
                &mut app,
                if confirm {
                    KeyCode::Enter
                } else {
                    KeyCode::Escape
                },
                None
            ),
            None
        );
        if !confirm {
            assert_eq!(ok(std::fs::read(&slot)), before);
        }
    }
    assert!(
        app.help
            .as_ref()
            .is_some_and(|p| { p.lines.iter().any(|l| l.contains(confirmation)) })
    );
    drop(app);
    let mut cold = open(&dir.0);
    ok(cold.continue_saved());
    assert_eq!(returned(&cold.world), Some(balance));
    assert_eq!(cold.world.credits_tenths(), credits);
    assert_eq!(
        cold.world
            .service_snapshot()
            .unwrap_or_else(|| panic!("hold"))
            .used_tonnes
            + 1,
        cargo
    );
    assert!(cold.world.review_wayfarer_induction().is_err());
}

#[test]
#[ignore = "uses the earned C08 checkpoint in an ordinary build"]
fn c08_standard_build_can_accept_lareria_reception() {
    standard_receiving_review("MERIDIAN_C08_LARERIA_CHECKPOINT");
}
#[test]
#[ignore = "uses the earned Enmadan recorder-carrier checkpoint in an ordinary build"]
fn c08_standard_build_can_accept_enmadan_reception() {
    standard_receiving_review("MERIDIAN_C08_ENMADAN_CHECKPOINT");
}

#[test]
#[ignore = "uses the certified Wayfarer checkpoint in an ordinary build"]
fn c08_standard_build_can_award_accreditation() {
    standard_receiving_review("MERIDIAN_C08_CERTIFIED_CHECKPOINT");
}

fn standard_receiving_review(checkpoint: &str) {
    let dir = TestDirectory::new();
    let mut app = earned_receiving_app(&dir, checkpoint);
    let before = ok(app.game.world.save_bytes());
    assert!(app.game.world.wayfarer_induction_offer().is_some());
    assert!(app.game.world.review_wayfarer_induction().is_ok());
    press(&mut app, KeyCode::KeyW, Some("w"));
    assert!(app.game.session.c08_review.is_some());
    press(&mut app, KeyCode::Escape, None);
    assert!(app.game.session.c08_review.is_none());

    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
#[ignore = "uses the earned C08 inlet, Avenor charter and certified checkpoints"]
fn c08_exchange_keys_preserve_consent_and_pay_once() {
    use meridian_core::{CharterPolicy, ExchangeAction, InductionAction};
    let flight = TestDirectory::new();
    let mut pilot = earned_receiving_app(&flight, "MERIDIAN_C08_INLET_CHECKPOINT");
    pilot.leave_commander();
    pilot.game_key(KeyCode::Enter);
    assert!(
        pilot
            .game
            .world
            .enron_guidance()
            .is_some_and(|s| s.contains("ENTER ARM"))
    );
    pilot.game_key(KeyCode::Enter);
    assert!(
        pilot
            .game
            .world
            .enron_guidance()
            .is_some_and(|s| s.contains("ARMED"))
    );
    pilot.game_key(KeyCode::KeyQ);
    assert!(
        pilot
            .game
            .world
            .enron_guidance()
            .is_some_and(|s| s.contains("ENTER REVIEW"))
    );
    for (key, policy) in [
        (KeyCode::ArrowLeft, CharterPolicy::Pool),
        (KeyCode::ArrowRight, CharterPolicy::Protect),
    ] {
        let dir = TestDirectory::new();
        let mut app = earned_receiving_app(&dir, "MERIDIAN_C08_CHOICE_CHECKPOINT");
        let slot = dir.0.join("commander.meridian");
        let before = ok(std::fs::read(&slot));
        for confirm in [false, true] {
            assert_eq!(press(&mut app, KeyCode::KeyW, Some("w")), None);
            assert_eq!(press(&mut app, key, None), None);
            assert_eq!(
                app.game.session.c08_review.as_ref().map(|r| r.action()),
                Some(InductionAction::Exchange(ExchangeAction::Choose(Some(
                    policy
                ))))
            );
            assert_eq!(
                press(
                    &mut app,
                    if confirm {
                        KeyCode::Enter
                    } else {
                        KeyCode::Escape
                    },
                    None
                ),
                None
            );
            if !confirm {
                assert_eq!(ok(std::fs::read(&slot)), before);
            }
        }
        drop(app);
        let mut cold = open(&dir.0);
        ok(cold.continue_saved());
        assert!(cold.world.review_wayfarer_induction().is_err());
        assert_eq!(cold.world.wayfarer_accreditation(), None);
    }
    let dir = TestDirectory::new();
    let mut app = earned_receiving_app(&dir, "MERIDIAN_C08_CERTIFIED_CHECKPOINT");
    let balance = app.game.world.credits_tenths().unwrap_or_default();
    for confirm in [false, true] {
        assert_eq!(press(&mut app, KeyCode::KeyW, Some("w")), None);
        assert!(
            app.help
                .as_ref()
                .is_some_and(|p| p.lines.iter().any(|s| s.contains("7,600 CR")))
        );
        assert_eq!(
            press(
                &mut app,
                if confirm {
                    KeyCode::Enter
                } else {
                    KeyCode::Escape
                },
                None
            ),
            None
        );
        assert_eq!(
            app.game.world.credits_tenths(),
            Some(balance + if confirm { 76_000 } else { 0 })
        );
    }
    drop(app);
    let mut cold = open(&dir.0);
    ok(cold.continue_saved());
    assert_eq!(
        cold.world.wayfarer_accreditation(),
        Some(CharterPolicy::Pool)
    );
    assert_eq!(cold.world.credits_tenths(), Some(balance + 76_000));
    assert!(cold.world.review_wayfarer_induction().is_err());
}

#[test]
#[ignore = "runs with Sorel and Venn saves earned by tools/c01_journey.sh"]
fn glass_meridian_earned_audit_and_both_archive_choices() {
    use meridian_core::{GlassDesk, LedgerRelease};
    let directory = TestDirectory::new();
    let mut app = earned_receiving_app(&directory, "MERIDIAN_SOREL_SAVE");
    assert!(app.commander_key(KeyCode::KeyV));
    assert_eq!(app.glass_review.map(|r| r.action()), Some(GlassDesk::Audit));
    assert!(app.commander_key(KeyCode::Enter));
    drop(app);
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    assert!(
        profile
            .world
            .glass_next_step()
            .is_some_and(|s| s.contains("Enlirin"))
    );
    for (key, policy) in [
        (KeyCode::ArrowLeft, LedgerRelease::Public),
        (KeyCode::ArrowRight, LedgerRelease::Arbitration),
    ] {
        let directory = TestDirectory::new();
        let mut app = earned_receiving_app(&directory, "MERIDIAN_VENN_SAVE");
        let slot = directory.0.join("commander.meridian");
        let before = ok(std::fs::read(&slot));
        let balance = app.game.world.credits_tenths().unwrap_or_default();
        for code in [KeyCode::KeyV, KeyCode::Enter, key, KeyCode::KeyB] {
            assert!(app.commander_key(code));
        }
        assert_eq!(ok(std::fs::read(&slot)), before);
        for code in [KeyCode::KeyV, key, KeyCode::Enter] {
            assert!(app.commander_key(code));
        }
        drop(app);
        let mut profile = open(&directory.0);
        ok(profile.continue_saved());
        assert_eq!(profile.world.credits_tenths(), Some(balance));
        assert_eq!(profile.world.glass_protected_kg(), 8);
        let mut app = App::with_profile(profile);
        app.show_station_commander();
        assert!(app.commander_key(KeyCode::KeyV));
        assert_eq!(
            app.glass_review.map(|r| r.action()),
            Some(GlassDesk::Archive(policy))
        );
        assert!(app.commander_key(KeyCode::Enter));
        drop(app);
        let mut paid = open(&directory.0);
        ok(paid.continue_saved());
        assert_eq!(paid.world.glass_archive(), Some(policy));
        assert_eq!(paid.world.credits_tenths(), Some(balance + 48000));
        assert!(paid.world.review_glass_desk().is_err());
    }
}
