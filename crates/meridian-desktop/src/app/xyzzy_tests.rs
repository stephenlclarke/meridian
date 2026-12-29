//! Real host input and file publication, with disposable isolated commander slots.
use super::{
    Action, App, Docked, ElementState, FlightInput, FlightMode, FrameAdvance, KeyCode,
    ModifiersState, PhysicalKey, World, ui,
};
use crate::profile::tests::{TestDirectory, open};
use meridian_core::{ModuleKind, ModuleProvenance, XyzzyAction};
use std::fs;

fn ok<T, E: std::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|error| panic!("{error:?}"))
}
fn app(directory: &TestDirectory) -> App {
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(99034)));
    App::with_profile(profile)
}
fn press(app: &mut App, code: KeyCode) -> Option<KeyCode> {
    app.route_keyboard(PhysicalKey::Code(code), ElementState::Pressed, false, None)
}
fn menu(app: &mut App) {
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(press(app, KeyCode::KeyX), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.xyzzy.is_some());
}
fn activate(app: &mut App) {
    menu(app);
    assert_eq!(press(app, KeyCode::Enter), None);
    assert_eq!(press(app, KeyCode::Enter), None);
    assert!(
        app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing),
        "XYZZY result: {:?}",
        app.notice.text
    );
    press(app, KeyCode::Escape);
    assert_eq!(app.game.world.commander_name(), Some("CLARKE"));
}

#[test]
fn secret_menu_requires_explicit_chord_and_confirmation_and_cancel_never_grants() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let before = ok(app.game.world.save_bytes());
    assert_eq!(press(&mut app, KeyCode::KeyX), Some(KeyCode::KeyX));
    assert!(app.xyzzy.is_none());
    menu(&mut app);
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!directory.0.join("commander.meridian").exists());
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(app.xyzzy.as_ref().is_some_and(|menu| menu.reviewing));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    press(&mut app, KeyCode::Escape);
    assert!(
        app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing),
        "XYZZY result: {:?}",
        app.notice.text
    );
    press(&mut app, KeyCode::KeyB);
    assert!(app.xyzzy.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!directory.0.join("commander.meridian").exists());
}

#[test]
fn maximum_medusa_cabin_capacity_is_shown_before_confirmation() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    let ecm = app.game.world.fitted_ecm().unwrap_or_else(|| panic!("ECM"));
    let actions = std::iter::once(meridian_core::ModuleAction::Store { item: ecm.id }).chain(
        std::iter::repeat_n(
            meridian_core::ModuleAction::Purchase {
                kind: meridian_core::ModuleKind::Cabin(meridian_core::CabinGrade::Economy),
            },
            3,
        ),
    );
    for action in actions {
        let tick = app.game.world.snapshot().tick;
        let review = ok(app.game.world.review_module(action, tick));
        ok(app.game.world.prepare_module(review, tick)).commit();
    }
    ok(app.game.save());
    let file = directory.0.join("commander.meridian");
    let before = ok(fs::read(&file));
    menu(&mut app);
    press(&mut app, KeyCode::Enter);
    assert!(app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing));
    assert!(
        app.notice
            .text
            .as_deref()
            .is_some_and(|message| message.contains("Store 1 passenger cabin"))
    );
    assert_eq!(ok(fs::read(&file)), before);
}

#[test]
fn legacy_xyzzy_catalogue_is_read_only_and_returns_to_the_same_action() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let before = ok(app.game.world.save_bytes());
    menu(&mut app);
    press(&mut app, KeyCode::ArrowDown);
    let current = app
        .xyzzy
        .as_ref()
        .unwrap_or_else(|| panic!("menu"))
        .action();
    press(&mut app, KeyCode::KeyD);
    let selected = app.xyzzy.as_ref().unwrap_or_else(|| panic!("catalogue"));
    assert!(selected.catalogue_open());
    let panel = selected.panel(&app.game.world, None);
    assert_eq!(panel.title, "XYZZY legacy actions");
    assert!(panel.lines.iter().any(|line| line.contains("1 / 36")));
    press(&mut app, KeyCode::ArrowUp);
    let selected = app.xyzzy.as_ref().unwrap_or_else(|| panic!("catalogue"));
    assert!(
        selected
            .panel(&app.game.world, None)
            .lines
            .iter()
            .any(|line| line.contains("36 / 36"))
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        !app.xyzzy
            .as_ref()
            .unwrap_or_else(|| panic!("catalogue"))
            .reviewing
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!directory.0.join("commander.meridian").exists());

    press(&mut app, KeyCode::Escape);
    let menu = app
        .xyzzy
        .as_ref()
        .unwrap_or_else(|| panic!("back to actions"));
    assert!(!menu.catalogue_open());
    assert_eq!(menu.action(), current);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::KeyD);
    let review = app.xyzzy.as_ref().unwrap_or_else(|| panic!("same review"));
    assert!(review.reviewing);
    assert!(!review.catalogue_open());
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn actual_secret_menu_publishes_clarke_real_outfit_and_visible_provenance_then_cold_loads() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    let world = &app.game.world;
    assert_eq!(world.credits_tenths(), Some(10_000_000));
    let modules = world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("modules"));
    for kind in [
        ModuleKind::AlienLaser,
        ModuleKind::EliteEnergyUnit,
        ModuleKind::AdvancedNavigation,
        ModuleKind::AlienTargeting,
        ModuleKind::FuelScoops,
    ] {
        assert!(modules.items.iter().any(|item| item.kind == kind
            && item.slot.is_some()
            && matches!(item.provenance, ModuleProvenance::XYZzy { .. })));
    }
    assert!(
        world
            .equipment_snapshot()
            .and_then(|snapshot| snapshot.owned)
            .is_some_and(|item| item.xyzzy && item.fitted)
    );
    let specialists = world.work_targeting_fit();
    assert!(specialists.mining && specialists.salvage);
    let emp = world.owned_emp().unwrap_or_else(|| panic!("EMP"));
    assert!(emp.fitted);
    assert_eq!(
        (emp.grades.power, emp.grades.capacity, emp.grades.recharge),
        (3, 3, 3)
    );
    let ammo = world
        .ammunition_snapshot()
        .unwrap_or_else(|| panic!("ammo"));
    assert_eq!(
        ammo.items
            .iter()
            .filter(|item| item.pylon.is_some() && !item.consumed)
            .count(),
        5
    );
    assert_eq!(ammo.capacity, 5);
    assert_eq!(
        world.player_hull_kind(),
        meridian_core::PlayerHullKind::Medusa
    );
    assert_eq!(
        world
            .equipment_snapshot()
            .unwrap_or_else(|| panic!("fit"))
            .hold_capacity_tonnes,
        60_000
    );
    assert!(ammo.purchases.is_empty());
    assert!(app.game.lines(true, None).is_empty());
    assert!(
        app.frame_title(true, FlightMode::Docked)
            .starts_with("CLARKE / XYZZY")
    );
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    for screen in ui::Screen::ALL {
        let mut docked = ok(Docked::new(&app.game.world));
        ok(docked.open(&app.game.world, screen));
        let frame = ok(App::build_docked_frame(
            true,
            || Some([viewport.width, viewport.height]),
            Some(&mut docked),
            &app.game.world,
            0.0,
        ))
        .unwrap_or_else(|| panic!("frame"));
        assert!(frame.labels[0].text.contains("CLARKE / XYZZY"));
    }
    let bytes = ok(fs::read(directory.0.join("commander.meridian")));
    let cold_world = ok(World::from_save_bytes(&bytes));
    assert_eq!(
        cold_world.player_hull_kind(),
        meridian_core::PlayerHullKind::Medusa
    );
    assert_eq!(
        cold_world.xyzzy_medusa_issue(),
        app.game.world.xyzzy_medusa_issue()
    );
    assert_eq!(cold_world.commander_name(), Some("CLARKE"));
    assert_eq!(
        cold_world.modular_equipment_snapshot(),
        app.game.world.modular_equipment_snapshot()
    );
    assert_eq!(
        cold_world.ammunition_snapshot(),
        app.game.world.ammunition_snapshot()
    );
    drop(app);
    let mut cold = open(&directory.0);
    ok(cold.continue_saved());
    assert_eq!(cold.world.commander_name(), Some("CLARKE"));
    assert_eq!(cold.world.snapshot().mode, FlightMode::Docked);
    assert!(cold.lines(true, None).is_empty());
    assert!(
        cold.world
            .xyzzy_snapshot()
            .is_some_and(|state| state.active && state.unlimited_fuel)
    );
    let mut cold_app = App::with_profile(cold);
    menu(&mut cold_app);
    let panel = cold_app
        .xyzzy
        .as_ref()
        .unwrap_or_else(|| panic!("missing cold XYZZY panel"))
        .panel(&cold_app.game.world, None);
    assert!(
        panel
            .lines
            .iter()
            .any(|line| line.contains("Fuel UNLIMITED"))
    );
}

#[test]
fn disposable_preview_selects_each_stock_shield_without_replacing_maximum_other_equipment() {
    use meridian_core::ShieldGrade;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    let cash = app.game.world.credits_tenths();
    let fuel = app.game.world.snapshot().navigation;
    let ammo = app.game.world.ammunition_snapshot();
    let other_modules = |world: &World| {
        world
            .modular_equipment_snapshot()
            .unwrap_or_else(|| panic!("modules"))
            .items
            .into_iter()
            .filter(|item| item.kind.slot() != meridian_core::ModuleSlot::Shield)
            .collect::<Vec<_>>()
    };
    let original = other_modules(&app.game.world);
    menu(&mut app);
    for _ in 0..5 {
        press(&mut app, KeyCode::ArrowDown);
    }
    for grade in ShieldGrade::ALL {
        assert_eq!(
            app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
            Some(XyzzyAction::FitShield(grade))
        );
        press(&mut app, KeyCode::Enter);
        // A reviewing row cannot change the grade until cancellation or publication.
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(
            app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
            Some(XyzzyAction::FitShield(grade))
        );
        press(&mut app, KeyCode::Enter);
        let player = app
            .game
            .world
            .combat_snapshot()
            .unwrap_or_else(|| panic!("combat"))
            .player;
        assert_eq!(
            (
                player.shield_grade,
                player.front_shield_hundredths,
                player.rear_shield_hundredths
            ),
            (grade, grade.capacity(), grade.capacity())
        );
        assert_eq!(app.game.world.credits_tenths(), cash);
        assert_eq!(app.game.world.snapshot().navigation, fuel);
        assert_eq!(app.game.world.ammunition_snapshot(), ammo);
        assert_eq!(other_modules(&app.game.world), original);
        let saved = ok(fs::read(directory.0.join("commander.meridian")));
        assert_eq!(
            ok(World::from_save_bytes(&saved)).combat_snapshot(),
            app.game.world.combat_snapshot()
        );
        press(&mut app, KeyCode::ArrowRight);
    }
    press(&mut app, KeyCode::Escape);
    menu(&mut app);
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::MaximumMedusa)
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.game
            .world
            .combat_snapshot()
            .unwrap_or_else(|| panic!("combat"))
            .player
            .shield_grade,
        ShieldGrade::Alien
    );
}

#[test]
fn actual_max_tank_row_is_explicit_and_publishes_four_distinct_items_to_disk() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    menu(&mut app);
    for _ in 0..6 {
        press(&mut app, KeyCode::ArrowDown);
    }
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::MaximumFuelStorage)
    );
    let panel = app
        .xyzzy
        .as_ref()
        .unwrap_or_else(|| panic!("menu"))
        .panel(&app.game.world, None);
    assert!(panel.lines.iter().any(|line| line.contains("TEST MAX")));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.game
            .world
            .snapshot()
            .navigation
            .map(|n| n.fuel_capacity_units),
        Some(130)
    );
    press(&mut app, KeyCode::Enter);
    let fuel = app
        .game
        .world
        .snapshot()
        .navigation
        .unwrap_or_else(|| panic!("fuel"));
    assert_eq!((fuel.fuel_units, fuel.fuel_capacity_units), (410, 410));
    let snapshot = app
        .game
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("equipment"));
    let tanks = snapshot
        .items
        .iter()
        .filter(|item| item.kind == ModuleKind::FuelStorage)
        .collect::<Vec<_>>();
    assert_eq!(tanks.len(), 4);
    assert!(tanks.iter().all(
        |item| item.slot.is_some() && matches!(item.provenance, ModuleProvenance::XYZzy { .. })
    ));
    let bytes = ok(fs::read(directory.0.join("commander.meridian")));
    let cold = ok(World::from_save_bytes(&bytes));
    assert_eq!(cold.snapshot().navigation, Some(fuel));
    assert_eq!(cold.modular_equipment_snapshot(), Some(snapshot));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.game.world.modular_equipment_snapshot(),
        cold.modular_equipment_snapshot()
    );
}

#[test]
fn dedicated_fuel_scoops_row_does_not_change_other_equipment_or_fuel() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    let before = app.game.world.modular_equipment_snapshot();
    let fuel = app.game.world.snapshot().navigation;
    let cash = app.game.world.credits_tenths();
    menu(&mut app);
    for _ in 0..4 {
        press(&mut app, KeyCode::ArrowDown);
    }
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::FitFuelScoops)
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.game.world.modular_equipment_snapshot(), before);
    assert_eq!(app.game.world.snapshot().navigation, fuel);
    assert_eq!(app.game.world.credits_tenths(), cash);
    let saved = ok(fs::read(directory.0.join("commander.meridian")));
    assert_eq!(
        ok(World::from_save_bytes(&saved)).modular_equipment_snapshot(),
        before
    );
}

#[test]
fn ecm_test_rows_persist_intent_and_manual_flight_binding_uses_real_energy() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    let scoop = app
        .game
        .world
        .fitted_fuel_scoops()
        .unwrap_or_else(|| panic!("scoop"));
    ok(app
        .game
        .command(Action::Module(meridian_core::ModuleAction::Store {
            item: scoop.item,
        })));
    menu(&mut app);
    press(&mut app, KeyCode::ArrowUp);
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::ToggleAutoEcm)
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.game
            .world
            .xyzzy_snapshot()
            .is_some_and(|s| !s.automatic_ecm)
    );
    press(&mut app, KeyCode::ArrowUp);
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::FitEcm)
    );
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Escape);
    let fitted = app.game.world.fitted_ecm().unwrap_or_else(|| panic!("ecm"));
    let bytes = ok(fs::read(directory.0.join("commander.meridian")));
    let cold = ok(World::from_save_bytes(&bytes));
    assert_eq!(cold.fitted_ecm(), Some(fitted));
    assert!(cold.xyzzy_snapshot().is_some_and(|s| !s.automatic_ecm));
    ok(app.game.command(Action::ReviewPractice));
    ok(app.game.command(Action::Confirm));
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    ok(app.game.command(Action::CycleMissileLock));
    ok(app.game.command(Action::ToggleMissileArm));
    ok(app.game.command(Action::FireMissile));
    let projectile = app
        .game
        .world
        .missile_projectiles()
        .next()
        .unwrap_or_else(|| panic!("projectile"));
    assert_eq!(projectile.ended, None);
    let before = app
        .game
        .world
        .flight_resources_snapshot()
        .unwrap_or_else(|| panic!("resources"));
    ok(app.game.save());
    let slot = directory.0.join("commander.meridian");
    let retained = directory.0.join("retained-ecm-commander");
    let game_before = ok(app.game.world.save_bytes());
    let disk_before = ok(fs::read(&slot));
    ok(fs::rename(&slot, &retained));
    ok(fs::create_dir(&slot));
    app.keys.insert(KeyCode::KeyU);
    app.game_key(KeyCode::KeyK);
    assert!(
        app.notice
            .text
            .as_deref()
            .is_some_and(|s| s.contains("could not be saved"))
    );
    assert!(app.keys.contains(&KeyCode::KeyU));
    assert_eq!(ok(app.game.world.save_bytes()), game_before);
    assert_eq!(ok(fs::read(&retained)), disk_before);
    ok(fs::remove_dir(&slot));
    ok(fs::rename(&retained, &slot));
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    app.game_key(KeyCode::KeyK);
    assert!(!app.keys.contains(&KeyCode::KeyU));
    assert!(
        app.notice
            .text
            .as_deref()
            .is_some_and(|s| s.contains("1 standard missiles terminated"))
    );
    let ended = app
        .game
        .world
        .missile_projectiles()
        .next()
        .unwrap_or_else(|| panic!("projectile"));
    assert_eq!(ended.origin, projectile.origin);
    assert_eq!(ended.ended, Some(meridian_core::MissileEnd::Ecm));
    let saved = ok(World::from_save_bytes(&ok(fs::read(&slot))));
    assert_eq!(saved.missile_projectiles().next(), Some(ended));
    assert!(
        saved
            .ecm_snapshot()
            .is_some_and(|s| s.active.is_none() && s.remaining_ticks == 32)
    );
    let energy = app
        .game
        .world
        .flight_resources_snapshot()
        .unwrap_or_else(|| panic!("resources"));
    assert_eq!(energy.energy_hundredths, before.energy_hundredths - 2200);
    let capture = ok(crate::hud::cockpit::Cockpit::capture(
        &app.game.world,
        app.game.world.snapshot(),
    ));
    assert!(capture.ecm.is_some_and(|ecm| ecm.active.is_some()));
    assert!(
        app.route_keyboard(
            PhysicalKey::Code(KeyCode::KeyK),
            ElementState::Pressed,
            true,
            None
        )
        .is_none()
    );
    assert_eq!(app.game.world.flight_resources_snapshot(), Some(energy));
}

#[test]
fn failed_actual_profile_publication_retains_world_saved_bytes_and_secret_review() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.save());
    let slot = directory.0.join("commander.meridian");
    let retained = directory.0.join("retained-ordinary-commander");
    let before = ok(fs::read(&slot));
    ok(fs::rename(&slot, &retained));
    ok(fs::create_dir(&slot));
    menu(&mut app);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.notice
            .text
            .as_deref()
            .is_some_and(|message| message.contains("could not be saved"))
    );
    assert!(app.xyzzy.as_ref().is_some_and(|menu| menu.reviewing));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(ok(fs::read(&retained)), before);
    assert!(slot.is_dir());
    assert_eq!(app.game.world.commander_name(), Some("Rowan Calder"));
    assert!(
        app.game
            .world
            .xyzzy_snapshot()
            .is_some_and(|state| !state.active)
    );
}

#[test]
fn help_above_secret_confirmation_blocks_publication_and_resumes_the_same_review() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    menu(&mut app);
    press(&mut app, KeyCode::Enter);
    let before = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyH);
    assert!(
        app.help
            .as_ref()
            .is_some_and(|panel| panel.title == "XYZZY testing help")
    );
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert_eq!(press(&mut app, KeyCode::KeyS), None);
    assert_eq!(app.advance_frame(true, 1200), FrameAdvance::Continue(None));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!directory.0.join("commander.meridian").exists());
    press(&mut app, KeyCode::Escape);
    assert!(app.help.is_none());
    assert!(app.xyzzy.as_ref().is_some_and(|menu| menu.reviewing));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.game.world.commander_name(), Some("CLARKE"));
}

#[test]
fn activate_refit_and_toggle_fuel_without_leaving_the_menu() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let mut station = ok(Docked::new(&app.game.world));
    ok(station.open(&app.game.world, ui::Screen::Equipment));
    app.docked = Some(station);
    menu(&mut app);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(
        app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing),
        "XYZZY result: {:?}",
        app.notice.text
    );
    let items = app.game.world.ammunition_snapshot();
    let modules = app.game.world.modular_equipment_snapshot();
    for steps in [1, 1, 7] {
        for _ in 0..steps {
            press(&mut app, KeyCode::ArrowDown);
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.game.world.credits_tenths(), Some(10_000_000));
        assert_eq!(app.game.world.ammunition_snapshot(), items);
        assert_eq!(app.game.world.modular_equipment_snapshot(), modules);
    }
    assert!(
        app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing),
        "XYZZY result: {:?}",
        app.notice.text
    );
    // Wrap through the testing rows to the fuel action.
    for _ in 0..6 {
        press(&mut app, KeyCode::ArrowUp);
    }
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        app.xyzzy.as_ref().map(crate::xyzzy::Menu::action),
        Some(XyzzyAction::ToggleUnlimitedFuel)
    );
    press(&mut app, KeyCode::Enter);
    assert!(
        app.game
            .world
            .xyzzy_snapshot()
            .is_some_and(|state| !state.unlimited_fuel)
    );
    press(&mut app, KeyCode::Escape);
    assert!(app.xyzzy.is_none());
    assert_eq!(
        app.docked.as_ref().map(Docked::screen),
        Some(ui::Screen::Equipment)
    );
    let cold = ok(World::from_save_bytes(&ok(fs::read(
        directory.0.join("commander.meridian"),
    ))));
    assert!(
        cold.xyzzy_snapshot()
            .is_some_and(|state| !state.unlimited_fuel)
    );
}

#[test]
fn secret_menu_freezes_clock_input_and_focus_without_changing_manual_pause() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    app.keys.extend([KeyCode::KeyW, KeyCode::KeyZ]);
    app.paused = true;
    menu(&mut app);
    let before = ok(app.game.world.save_bytes());
    assert!(app.keys.is_empty());
    app.focus_changed(false);
    app.occlusion_changed(true);
    assert_eq!(app.advance_frame(true, 3000), FrameAdvance::Continue(None));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    app.focus_changed(true);
    app.occlusion_changed(false);
    assert_eq!(press(&mut app, KeyCode::KeyP), None);
    press(&mut app, KeyCode::Escape);
    assert!(app.paused);
    assert!(app.keys.is_empty());
    assert!(!app.simulation_active());
}

#[test]
fn title_and_actual_flight_refuse_secret_menu_without_creating_or_replacing_a_profile() {
    let directory = TestDirectory::new();
    let mut app = App::with_profile(open(&directory.0));
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(press(&mut app, KeyCode::KeyX), None);
    assert!(app.xyzzy.is_none());
    assert!(!app.game.playing());
    assert!(!directory.0.join("commander.meridian").exists());
    assert!(ok(app.game.new_commander(99035)));
    ok(app.game.command(Action::Launch));
    for _ in 0..120 {
        ok(app.game.world.step(FlightInput::default()));
    }
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Flight);
    let before = ok(app.game.world.save_bytes());
    assert_eq!(press(&mut app, KeyCode::KeyX), None);
    assert!(app.xyzzy.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(!directory.0.join("commander.meridian").exists());
}

#[test]
fn paid_mining_fit_help_distinguishes_manual_tool_and_automatic_work() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    ok(app.game.command(Action::Module(
        meridian_core::ModuleAction::PurchaseMiningLaser,
    )));
    let paid = app
        .game
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("modules"));
    assert!(
        paid.items
            .iter()
            .any(|item| item.kind == ModuleKind::MiningLaser
                && matches!(item.provenance, ModuleProvenance::Paid { .. }))
    );
    ok(app.game.command(Action::Launch));
    for _ in 0..120 {
        ok(app.game.world.step(FlightInput::default()));
    }
    let panel = app.help_panel();
    let text = panel.lines.join("\n");
    assert!(text.contains("Space Use work tool or Mining Laser"));
    assert!(text.contains("W Switch tool or weapon"));
    assert!(text.contains("F Full assist, face only, or manual"));
    assert!(text.contains("Specialists auto-work"));
    assert!(!text.contains("no automatic pickup"));
    assert!(!text.contains("Z unavailable"));
    assert!(!text.contains("Fire fitted Pulse"));
}

#[test]
fn testing_menu_h_help_wins_over_hidden_galaxy_and_showroom_search_without_losing_query() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    for screen in [ui::Screen::Galaxy, ui::Screen::Showroom] {
        let mut docked = ok(Docked::new(&app.game.world));
        ok(docked.open(&app.game.world, screen));
        let frame = ok(docked.build_frame(&app.game.world, viewport, 0.0));
        docked.presented(frame);
        app.docked = Some(docked);
        app.menu_input(ui::Input::Key(ui::Key::Search));
        // H is still ordinary query text while search is the top context.
        assert_eq!(
            app.route_keyboard(
                PhysicalKey::Code(KeyCode::KeyH),
                ElementState::Pressed,
                false,
                Some("h")
            ),
            None
        );
        let before = ok(app
            .docked
            .as_mut()
            .unwrap_or_else(|| panic!("menu"))
            .build_frame(&app.game.world, viewport, 0.0));
        let world = ok(app.game.world.save_bytes());
        menu(&mut app);
        press(&mut app, KeyCode::Enter);
        assert!(app.xyzzy.as_ref().is_some_and(|menu| menu.reviewing));
        assert_eq!(
            app.route_keyboard(
                PhysicalKey::Code(KeyCode::KeyH),
                ElementState::Pressed,
                false,
                Some("h")
            ),
            None
        );
        assert!(
            app.help
                .as_ref()
                .is_some_and(|panel| panel.title == "XYZZY testing help")
        );
        press(&mut app, KeyCode::Escape);
        assert!(app.help.is_none());
        assert!(app.xyzzy.as_ref().is_some_and(|menu| menu.reviewing));
        press(&mut app, KeyCode::Escape);
        assert!(
            app.xyzzy.as_ref().is_some_and(|menu| !menu.reviewing),
            "XYZZY result: {:?}",
            app.notice.text
        );
        press(&mut app, KeyCode::Escape);
        assert!(app.xyzzy.is_none());
        assert!(app.docked.as_ref().is_some_and(Docked::search_active));
        let after = ok(app
            .docked
            .as_mut()
            .unwrap_or_else(|| panic!("menu"))
            .build_frame(&app.game.world, viewport, 0.0));
        assert_eq!(after.labels, before.labels, "{screen:?}");
        assert_eq!(ok(app.game.world.save_bytes()), world);
        assert!(!directory.0.join("commander.meridian").exists());
    }
}

#[test]
fn fleet_menu_issues_medusa_to_historical_paid_emp_commander_and_cold_continues() {
    let directory = TestDirectory::new();
    let path = directory.0.join("commander.meridian");
    let legacy = include_bytes!("../../../meridian-core/tests/fixtures/xyzzy-paid-base-v17.bin");
    ok(fs::write(&path, legacy));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let old = profile
        .world
        .owned_emp()
        .unwrap_or_else(|| panic!("historical paid EMP"));
    let cash = profile.world.credits_tenths();
    let commander = profile.world.commander_id();
    assert!(profile.world.xyzzy_medusa_issue().is_none());
    let mut app = App::with_profile(profile);
    activate(&mut app);
    let issued = app
        .game
        .world
        .xyzzy_medusa_issue()
        .unwrap_or_else(|| panic!("Medusa issue"));
    drop(app);
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    let world = &reopened.world;
    assert_eq!(
        world.player_hull_kind(),
        meridian_core::PlayerHullKind::Medusa
    );
    assert_eq!(world.xyzzy_medusa_issue(), Some(issued));
    assert_eq!(world.snapshot().navigation.map(|n| n.fuel_units), Some(410));
    assert!(world.fitted_ecm().is_some());
    let modules = world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("equipment"));
    assert!(
        modules
            .items
            .iter()
            .any(|item| { item.kind == ModuleKind::SalvageCutter && item.slot.is_some() })
    );
    assert_eq!(world.commander_id(), commander);
    assert_eq!(world.credits_tenths(), cash);
    let emp = world
        .owned_emp()
        .unwrap_or_else(|| panic!("retained paid EMP"));
    assert_eq!(
        (emp.item, emp.provenance, emp.paid_tenths),
        (old.item, old.provenance, old.paid_tenths)
    );
    assert_eq!(
        (emp.grades.power, emp.grades.capacity, emp.grades.recharge),
        (3, 3, 3)
    );
}

#[test]
fn sh171_lasers_held_fire_uses_the_ordinary_fleet_view_and_restores_the_mount() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    let mut ids = std::collections::BTreeSet::new();
    for (key, view) in [
        (KeyCode::Digit1, meridian_core::FlightView::Rear),
        (KeyCode::Digit2, meridian_core::FlightView::Left),
        (KeyCode::Digit3, meridian_core::FlightView::Right),
        (KeyCode::Digit0, meridian_core::FlightView::Front),
    ] {
        let routed =
            press(&mut app, key).unwrap_or_else(|| panic!("flight view key was not routed"));
        app.game_key(routed);
        assert_eq!(app.game.world.selected_laser_view(), view);
        let fit = app
            .game
            .world
            .selected_laser_snapshot()
            .unwrap_or_else(|| panic!("missing mount"));
        let mut shot = None;
        let mut fired = 0;
        ok(super::step_frame(
            &mut app.game.world,
            FlightInput::default(),
            1,
            &mut super::FireIntent::Contextual,
            &mut shot,
            &mut None,
            || fired += 1,
        ));
        assert_eq!(fired, 1);
        assert_eq!(shot.map(|s| s.fitted_item_id), Some(fit.fitted_item_id));
        assert!(ids.insert(fit.fitted_item_id));
        ok(app.game.save());
        drop(app);
        let mut reopened = open(&directory.0);
        ok(reopened.continue_saved());
        assert_eq!(reopened.world.flight_view(), view);
        assert_eq!(reopened.world.selected_laser_snapshot(), Some(fit));
        app = App::with_profile(reopened);
        for _ in 0..fit.cooldown_ticks_per_shot {
            ok(app.game.world.step(FlightInput::default()));
        }
    }
    assert_eq!(ids.len(), 4);
}

#[test]
fn weapon_mode_requires_a_new_space_press_after_changing_medusa_mounts() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    app.paused = false;
    app.game_key(KeyCode::KeyW);
    press(&mut app, KeyCode::Space);
    assert!(matches!(
        app.fire_intent(),
        super::FireIntent::Weapon { .. }
    ));

    let view = press(&mut app, KeyCode::Digit1).unwrap_or_else(|| panic!("rear view key"));
    app.game_key(view);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert!(app.pulse.is_none());

    app.route_keyboard(
        PhysicalKey::Code(KeyCode::Space),
        ElementState::Released,
        false,
        None,
    );
    press(&mut app, KeyCode::Space);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let rear = app
        .game
        .world
        .laser_mount_snapshot(meridian_core::FlightView::Rear)
        .unwrap_or_else(|| panic!("rear mount"));
    assert_eq!(
        app.pulse.map(|shot| shot.fitted_item_id),
        Some(rear.fitted_item_id)
    );
}

#[test]
fn an_empty_medusa_mount_refuses_fire_without_spending_from_the_front_mount() {
    use meridian_core::{FlightView, ModuleAction};

    let directory = TestDirectory::new();
    let mut app = app(&directory);
    activate(&mut app);
    for view in [FlightView::Rear, FlightView::Left, FlightView::Right] {
        let world = &mut app.game.world;
        let fit = world
            .laser_mount_snapshot(view)
            .unwrap_or_else(|| panic!("missing issued mount"));
        let tick = world.snapshot().tick;
        let review = ok(world.review_module(
            ModuleAction::Store {
                item: fit.fitted_item_id,
            },
            tick,
        ));
        ok(world.prepare_module(review, tick)).commit();
    }
    let front = app
        .game
        .world
        .front_laser_snapshot()
        .unwrap_or_else(|| panic!("missing front mount"));
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Flight);

    for (key, view, help) in [
        (
            KeyCode::Digit1,
            FlightView::Rear,
            "Space: no laser fitted to REAR",
        ),
        (
            KeyCode::Digit2,
            FlightView::Left,
            "Space: no laser fitted to LEFT",
        ),
        (
            KeyCode::Digit3,
            FlightView::Right,
            "Space: no laser fitted to RIGHT",
        ),
    ] {
        let routed =
            press(&mut app, key).unwrap_or_else(|| panic!("flight view key was not routed"));
        app.game_key(routed);
        assert_eq!(app.game.world.selected_laser_view(), view);
        assert!(app.help_panel().lines.iter().any(|line| line == help));
        let bytes = ok(app.game.world.save_bytes());
        let mut idle = ok(World::from_save_bytes(&bytes));
        ok(idle.step(FlightInput::default()));
        let mut shot = None;
        let mut fired = 0;
        ok(super::step_frame(
            &mut app.game.world,
            FlightInput::default(),
            1,
            &mut super::FireIntent::Contextual,
            &mut shot,
            &mut None,
            || fired += 1,
        ));
        assert_eq!(fired, 0);
        assert!(shot.is_none());
        assert_eq!(
            app.game.world.flight_resources_snapshot(),
            idle.flight_resources_snapshot()
        );
        assert_eq!(app.game.world.front_laser_snapshot(), Some(front));
    }

    ok(app.game.save());
    drop(app);
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert_eq!(reopened.world.selected_laser_view(), FlightView::Right);
    assert!(reopened.world.selected_laser_snapshot().is_none());
    ok(reopened.command(Action::SetFlightView(FlightView::Front)));
    let tick = reopened.world.snapshot().tick;
    assert_eq!(
        ok(reopened.world.request_fire_selected_laser(tick)).fitted_item_id,
        front.fitted_item_id,
    );
}
