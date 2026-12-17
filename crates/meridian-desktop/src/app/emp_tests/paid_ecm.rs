//! Paid ECM through the current desktop key and durable profile boundary.
use super::{
    Action, App, Docked, ElementState, EmpChargePhase, FlightInput, KeyCode, PhysicalKey,
    TestDirectory, World, XyzzyAction, advance, app, earned, fs, key,
    launch_and_find_recent_attacker, menu_key, ok, open, paint, ui, yaw_to,
};
use meridian_core::{MissileEnd, ModuleAction, ModuleKind, ModuleProvenance};

fn some<T>(value: Option<T>) -> T {
    value.unwrap_or_else(|| panic!("expected a real equipment or flight state"))
}

fn press(app: &mut App, code: KeyCode) -> Option<KeyCode> {
    let routed = key(app, code, ElementState::Pressed);
    if let Some(code) = routed {
        app.game_key(code);
    }
    key(app, code, ElementState::Released);
    routed
}

fn buy(app: &mut App) {
    ok(app.game.command(Action::Module(ModuleAction::Purchase {
        kind: ModuleKind::Ecm,
    })));
    assert!(matches!(
        some(app.game.world.fitted_ecm()).provenance,
        ModuleProvenance::Paid { .. }
    ));
}

fn practice_flight(directory: &TestDirectory) -> App {
    let mut app = app(directory, 19101);
    earned(&mut app);
    buy(&mut app);
    ok(app.game.command(Action::ReviewPractice));
    ok(app.game.command(Action::Confirm));
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    app
}

fn cold_continue(directory: &TestDirectory, live: App) -> App {
    drop(live);
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    App::with_profile(profile)
}

fn missile(app: &mut App) -> meridian_core::ProjectileSnapshot {
    let target = some(some(app.game.world.practice_snapshot()).beacons)[1].id;
    let tick = app.game.world.snapshot().tick;
    ok(app.game.world.request_missile_lock(Some(target), tick));
    ok(app.game.command(Action::ToggleMissileArm));
    assert_eq!(press(app, KeyCode::Equal), Some(KeyCode::Equal));
    app.game
        .world
        .missile_projectiles()
        .find(|p| p.ended.is_none())
        .unwrap_or_else(|| panic!("actual missile must launch: {:?}", app.notice.text))
}

#[test]
fn presented_ecm_purchase_refuses_a_failed_write_then_refits_the_same_paid_system() {
    let directory = TestDirectory::new();
    let mut app = app(&directory, 19101);
    earned(&mut app);
    ok(app.game.save());
    let slot = directory.0.join("commander.meridian");
    let retained = directory.0.join("before-ecm-purchase");
    let opening = ok(fs::read(&slot));
    let cash = some(app.game.world.credits_tenths());
    let mut menu = ok(Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::Equipment));
    app.docked = Some(menu);
    let selected = |app: &mut App| {
        paint(app)
            .labels
            .iter()
            .any(|label| label.text.starts_with("> E.C.M. utility:"))
    };
    for _ in 0..32 {
        if selected(&mut app) {
            break;
        }
        menu_key(&mut app, ui::Key::NextSlot);
    }
    assert!(
        selected(&mut app),
        "the actual equipment slot must be presented"
    );

    menu_key(&mut app, ui::Key::Buy);
    assert_eq!(ok(app.game.world.save_bytes()), opening);
    ok(fs::rename(&slot, &retained));
    ok(fs::create_dir(&slot));
    menu_key(&mut app, ui::Key::Confirm);
    assert_eq!(ok(app.game.world.save_bytes()), opening);
    assert_eq!(ok(fs::read(&retained)), opening);
    assert!(app.game.world.fitted_ecm().is_none());
    ok(fs::remove_dir(&slot));
    ok(fs::rename(&retained, &slot));
    menu_key(&mut app, ui::Key::Buy);
    menu_key(&mut app, ui::Key::Confirm);
    let bought = some(app.game.world.fitted_ecm());
    assert!(matches!(bought.provenance, ModuleProvenance::Paid { .. }));
    assert_eq!(app.game.world.credits_tenths(), Some(cash - 21000));

    menu_key(&mut app, ui::Key::Store);
    menu_key(&mut app, ui::Key::Confirm);
    assert!(app.game.world.fitted_ecm().is_none());
    menu_key(&mut app, ui::Key::Fit);
    menu_key(&mut app, ui::Key::Confirm);
    drop(app);
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert_eq!(reopened.world.fitted_ecm(), Some(bought));
    assert_eq!(reopened.world.credits_tenths(), Some(cash - 21000));
}

#[test]
fn paid_manual_ecm_blocks_modal_and_repeat_input_and_retains_only_cooldown_after_continue() {
    let directory = TestDirectory::new();
    let mut app = practice_flight(&directory);
    let original = missile(&mut app);
    for (opener, text) in [(KeyCode::KeyH, "h"), (KeyCode::Slash, "?")] {
        assert_eq!(
            app.route_keyboard(
                PhysicalKey::Code(opener),
                ElementState::Pressed,
                false,
                Some(text)
            ),
            None
        );
        assert!(app.help.is_some());
        let blocked = ok(app.game.world.save_bytes());
        assert_eq!(press(&mut app, KeyCode::KeyK), None);
        assert_eq!(ok(app.game.world.save_bytes()), blocked);
        assert_eq!(press(&mut app, KeyCode::Escape), None);
        assert!(app.help.is_none());
    }
    app.focus_changed(false);
    assert_eq!(press(&mut app, KeyCode::KeyK), None);
    app.focus_changed(true);
    app.occlusion_changed(true);
    assert_eq!(press(&mut app, KeyCode::KeyK), None);
    app.occlusion_changed(false);
    app.paused = true;
    app.reset_input();
    let paused = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyK);
    assert_eq!(ok(app.game.world.save_bytes()), paused);
    app.paused = false;
    app.reset_input();

    let resources = some(app.game.world.flight_resources_snapshot());
    let rounds = app.game.world.missile_rounds();
    let cash = app.game.world.credits_tenths();
    let cargo = app.game.world.service_snapshot();
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    let ended = some(app.game.world.missile_projectiles().next());
    assert_eq!(ended.origin, original.origin);
    assert_eq!(ended.ended, Some(MissileEnd::Ecm));
    assert!(ended.contact.is_none() && ended.intercepting_emission.is_none());
    assert_eq!(app.game.world.missile_rounds(), rounds);
    assert_eq!(app.game.world.credits_tenths(), cash);
    assert_eq!(app.game.world.service_snapshot(), cargo);
    assert_eq!(
        some(app.game.world.flight_resources_snapshot()).energy_hundredths,
        resources.energy_hundredths - 2200
    );
    let live = ok(app.game.world.save_bytes());
    assert_eq!(
        app.route_keyboard(
            PhysicalKey::Code(KeyCode::KeyK),
            ElementState::Pressed,
            true,
            None
        ),
        None
    );
    assert_eq!(ok(app.game.world.save_bytes()), live);

    let mut app = cold_continue(&directory, app);
    let cold = some(app.game.world.ecm_snapshot());
    assert!(cold.active.is_none());
    assert_eq!(cold.remaining_ticks, 32);
    assert_eq!(app.game.world.missile_projectiles().next(), Some(ended));
    assert!(app.keys.is_empty());
    let blocked = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyK);
    assert_eq!(ok(app.game.world.save_bytes()), blocked);

    // The launcher cools independently and takes longer than the ECM field.
    // Save a second field after the launcher is ready, then verify Continue closes it.
    let launcher = u64::from(some(app.game.world.missile_snapshot()).cooldown_ticks);
    advance(&mut app, launcher.max(cold.remaining_ticks) as usize);
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    let second = some(some(app.game.world.ecm_snapshot()).active);
    assert_eq!(second.sequence, some(cold.last_activation).sequence + 1);
    let mut app = cold_continue(&directory, app);
    assert!(some(app.game.world.ecm_snapshot()).active.is_none());
    assert_eq!(some(app.game.world.ecm_snapshot()).remaining_ticks, 32);
    let next = missile(&mut app);
    let blocked = ok(app.game.world.save_bytes());
    press(&mut app, KeyCode::KeyK);
    assert_eq!(ok(app.game.world.save_bytes()), blocked);
    advance(&mut app, 32);
    let energy = some(app.game.world.flight_resources_snapshot()).energy_hundredths;
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    let field = some(some(app.game.world.ecm_snapshot()).active);
    assert_eq!(field.sequence, second.sequence + 1);
    assert_eq!(
        some(app.game.world.flight_resources_snapshot()).energy_hundredths,
        energy - 2200
    );
    let next_ended = some(
        app.game
            .world
            .missile_projectiles()
            .find(|p| p.origin == next.origin),
    );
    assert_eq!(next_ended.ended, Some(MissileEnd::Ecm));
    assert_eq!(
        ok(fs::read(directory.0.join("commander.meridian"))),
        ok(app.game.world.save_bytes())
    );
}

#[test]
fn manual_ecm_cancels_a_real_emp_charge_only_after_durable_publication() {
    let directory = TestDirectory::new();
    let mut app = app(&directory, 12001);
    // The existing explicit test loadout supplies EMP, followed by a real paid ECM purchase.
    ok(app.game.xyzzy(XyzzyAction::Enter));
    let scoop = some(app.game.world.fitted_fuel_scoops());
    ok(app
        .game
        .command(Action::Module(ModuleAction::Store { item: scoop.item })));
    buy(&mut app);
    let target = launch_and_find_recent_attacker(&mut app);
    assert_eq!(
        key(&mut app, KeyCode::KeyU, ElementState::Pressed),
        Some(KeyCode::KeyU)
    );
    for _ in 0..1200 {
        let actor = some(
            some(app.game.world.traffic_snapshot())
                .actors
                .into_iter()
                .find(|n| n.id == target),
        );
        let input = yaw_to(
            &app.game.world,
            actor.pose.position.x,
            actor.pose.position.z,
        );
        ok(app.game.world.step(input));
        advance(&mut app, 1);
        if some(app.game.world.emp_snapshot()).charge_phase == Some(EmpChargePhase::Charging) {
            break;
        }
    }
    let charge = some(app.game.world.emp_snapshot());
    assert_eq!(charge.charge_phase, Some(EmpChargePhase::Charging));
    let energy = some(app.game.world.flight_resources_snapshot()).energy_hundredths;
    ok(app.game.save());
    let slot = directory.0.join("commander.meridian");
    let retained = directory.0.join("before-ecm-activation");
    let before = ok(fs::read(&slot));
    let live = ok(app.game.world.save_bytes());
    ok(fs::rename(&slot, &retained));
    ok(fs::create_dir(&slot));
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    assert_eq!(ok(app.game.world.save_bytes()), live);
    assert_eq!(app.game.world.emp_snapshot(), Some(charge.clone()));
    assert!(app.keys.contains(&KeyCode::KeyU));
    assert_eq!(ok(fs::read(&retained)), before);

    ok(fs::remove_dir(&slot));
    ok(fs::rename(&retained, &slot));
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    let cancelled = some(app.game.world.emp_snapshot());
    assert_eq!(cancelled.charge_phase, Some(EmpChargePhase::Cancelled));
    assert_eq!(
        (cancelled.bank_energy, cancelled.releases),
        (charge.bank_energy, charge.releases)
    );
    assert_eq!(
        some(app.game.world.flight_resources_snapshot()).energy_hundredths,
        energy - 2200
    );
    assert!(!app.keys.contains(&KeyCode::KeyU));
    let cold = ok(World::from_save_bytes(&ok(fs::read(&slot))));
    assert_eq!(cold.emp_snapshot(), Some(cancelled));
    advance(&mut app, 1);
    assert_eq!(
        some(app.game.world.emp_snapshot()).releases,
        charge.releases
    );
}

#[test]
fn unfitted_ecm_and_non_durable_session_activation_keep_live_world_and_file() {
    let directory = TestDirectory::new();
    let mut app = app(&directory, 19101);
    ok(app.game.command(Action::Launch));
    ok(app.game.world.step(FlightInput::default()));
    ok(app.game.save());
    let live = ok(app.game.world.save_bytes());
    let slot = directory.0.join("commander.meridian");
    let durable = ok(fs::read(&slot));
    assert_eq!(press(&mut app, KeyCode::KeyK), Some(KeyCode::KeyK));
    assert!(some(app.notice.text.as_deref()).contains("Fit an owned E.C.M. System"));
    assert!(
        app.game
            .session
            .command(&mut app.game.world, Action::ActivateEcm)
            .is_err()
    );
    assert_eq!(ok(app.game.world.save_bytes()), live);
    assert_eq!(ok(fs::read(slot)), durable);
}
