//! Callback decisions exercised without an event loop, window, GPU or private player save.
use super::{App, ConfirmedQuit, FrameAdvance, QuitRecovery, step_frame};
use crate::{
    docked_screens as ui,
    profile::tests::{TestDirectory, open},
};
use meridian_core::{
    FIXED_DELTA_SECONDS, FlightInput, FlightMode, FlightStart, MotionRefusal, StepError, World,
};
use winit::{
    event::ElementState,
    keyboard::{KeyCode, NativeKeyCode, PhysicalKey},
};

fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|error| panic!("{error:?}"))
}
fn app(directory: &TestDirectory) -> App {
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(98011)));
    App::with_profile(profile)
}
fn launched(app: &mut App) {
    ok(app
        .game
        .world
        .request_launch(app.game.world.snapshot().tick));
    for _ in 0..600 {
        if app.game.world.snapshot().mode == FlightMode::Flight {
            break;
        }
        assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    }
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Flight);
}

#[test]
fn flight_layout_uses_punctuation_and_switches_the_space_trigger_with_w() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    app.paused = false;
    let baseline = app.game.world.snapshot();
    key(&mut app, KeyCode::Comma, ElementState::Pressed, false, None);
    key(
        &mut app,
        KeyCode::ArrowRight,
        ElementState::Pressed,
        false,
        None,
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let moving = app.game.world.snapshot();
    assert!(moving.speed > baseline.speed);
    assert_ne!(moving.orientation, baseline.orientation);
    key(
        &mut app,
        KeyCode::Comma,
        ElementState::Released,
        false,
        None,
    );
    key(
        &mut app,
        KeyCode::ArrowRight,
        ElementState::Released,
        false,
        None,
    );
    key(&mut app, KeyCode::Slash, ElementState::Pressed, false, None);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert!(app.game.world.snapshot().speed < moving.speed);
    key(
        &mut app,
        KeyCode::Slash,
        ElementState::Released,
        false,
        None,
    );

    app.game_key(KeyCode::KeyW);
    key(&mut app, KeyCode::Space, ElementState::Pressed, false, None);
    let laser = app
        .game
        .world
        .selected_laser_snapshot()
        .unwrap_or_else(|| panic!("stock laser"));
    assert_eq!(
        app.fire_intent(),
        super::FireIntent::Weapon {
            item: laser.fitted_item_id,
            view: meridian_core::FlightView::Front,
        }
    );
    app.game_key(KeyCode::KeyW);
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    key(
        &mut app,
        KeyCode::Space,
        ElementState::Released,
        false,
        None,
    );
    key(&mut app, KeyCode::Space, ElementState::Pressed, false, None);
    assert_eq!(app.fire_intent(), super::FireIntent::Contextual);
}

#[test]
fn tab_restarts_immediately_after_releasing_the_last_scanner_contact() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    app.paused = false;
    let contacts = app.game.world.scanner_targets();
    let first = contacts
        .first()
        .unwrap_or_else(|| panic!("scanner contacts"))
        .0;
    for _ in &contacts {
        app.game_key(KeyCode::Tab);
        assert!(app.game.world.targeting_snapshot().is_some());
    }
    app.game_key(KeyCode::Delete);
    assert!(app.game.world.targeting_snapshot().is_none());
    app.game_key(KeyCode::Tab);
    assert_eq!(
        app.game
            .world
            .targeting_snapshot()
            .map(|target| target.identity),
        Some(first)
    );
}

#[test]
fn j_jumps_locally_without_a_destination_and_uses_the_saved_route_when_set() {
    use meridian_core::navigation::SystemId;

    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let mut menu = ok(super::Docked::new(&app.game.world));
    menu.route = Some(SystemId::AVENOR);
    app.docked = Some(menu);
    launched(&mut app);
    app.paused = false;
    for _ in 0..135 {
        ok(app.game.world.step(FlightInput {
            pitch: 1.0,
            ..FlightInput::default()
        }));
    }
    let (before, after) = (0..1200)
        .find_map(|_| {
            ok(app.game.world.step(FlightInput {
                throttle: 0.12,
                ..FlightInput::default()
            }));
            let before = app.game.world.snapshot();
            app.game_key(KeyCode::KeyJ);
            let after = app.game.world.snapshot();
            (after.position != before.position).then_some((before, after))
        })
        .unwrap_or_else(|| {
            panic!(
                "J did not publish a clear local jump: {:?}",
                app.notice.text
            )
        });
    assert_eq!(after.navigation, before.navigation);
    assert_eq!(app.docked.as_ref().and_then(|menu| menu.route), None);
    assert_eq!(
        app.notice.text.as_deref(),
        Some("Local jump complete | 3 km ahead")
    );

    app.game_key(KeyCode::KeyR);
    assert!(app.flight_routes.is_some());
    assert!(app.flight_route_key(KeyCode::Escape, false));
    let route = ok(app.game.world.route_alternatives(SystemId::RENAS))
        .into_iter()
        .find(|route| route.plan.systems().get(1) == Some(&SystemId::RENAS))
        .unwrap_or_else(|| panic!("direct Renas route"));
    ok(app.game.navigation_route(Some(&route.plan)));
    app.game_key(KeyCode::KeyJ);
    let spooling = app.game.world.snapshot();
    assert_eq!(spooling.position, after.position);
    assert!(spooling.navigation.is_some_and(|nav| nav.travel.is_some()));
}

#[test]
fn quit_confirmation_cancels_without_saving_and_return_commits_for_cold_continue() {
    use winit::keyboard::ModifiersState;

    for in_flight in [false, true] {
        let directory = TestDirectory::new();
        let mut app = app(&directory);
        ok(app.game.save());
        let slot = directory.0.join("commander.meridian");
        let previous_save = ok(std::fs::read(&slot));
        if in_flight {
            launched(&mut app);
        }
        let mode = if in_flight {
            FlightMode::Flight
        } else {
            FlightMode::Docked
        };
        app.paused = !in_flight;
        let snapshot = app.game.world.snapshot();

        app.open_quit_confirmation();
        assert!(app.modal_open() && !app.simulation_active());
        assert!(app.frame_title(false, mode).ends_with(" | Save and quit?"));
        assert_eq!(
            key(&mut app, KeyCode::Escape, ElementState::Pressed, true, None),
            None
        );
        assert_eq!(
            key(&mut app, KeyCode::Enter, ElementState::Pressed, true, None),
            None
        );
        assert!(app.quit_confirmation);
        assert!(app.consume_synthetic_fire_input(
            PhysicalKey::Code(KeyCode::KeyZ),
            ElementState::Pressed,
            true
        ));
        assert!(app.replayed_fire_down);
        assert_eq!(
            key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
            None
        );
        assert!(!app.replayed_fire_down);
        assert_eq!(app.quit_confirmation_key(KeyCode::Escape), None);
        assert!(!app.modal_open() && app.paused != in_flight);
        assert_eq!(app.game.world.snapshot(), snapshot);
        assert_eq!(ok(std::fs::read(&slot)), previous_save);

        app.open_quit_confirmation();
        app.modifiers = ModifiersState::CONTROL;
        assert_eq!(app.quit_confirmation_key(KeyCode::Enter), None);
        assert!(app.quit_confirmation);
        app.modifiers = ModifiersState::empty();
        assert_eq!(
            app.quit_confirmation_key(KeyCode::Enter),
            Some(ConfirmedQuit::Save)
        );
        assert!(!app.modal_open());
        assert!(app.save_for_quit());
        drop(app);

        let mut continued = open(&directory.0);
        ok(continued.continue_saved());
        assert_eq!(continued.world.snapshot(), snapshot);
        assert_eq!(continued.world.snapshot().mode, mode);
    }
}

#[test]
fn solar_outer_limit_quit_requires_explicit_discard_and_p_resumes_actual_controls() {
    use meridian_core::save::{MAX_SAVE_FILE_BYTES, MAX_SOLAR_HISTORY_BYTES};
    let directory = TestDirectory::new();
    let mut profile = crate::profile::tests::solar_history_profile(&directory);
    assert!(
        !profile
            .world
            .solar_save_limit_reached(MAX_SOLAR_HISTORY_BYTES)
    );
    assert!(profile.world.solar_save_limit_reached(1));
    ok(profile.save());
    let slot = directory.0.join("commander.meridian");
    let durable = ok(std::fs::read(&slot));
    let durable_world = ok(World::from_save_bytes(&durable));
    let mut app = App::with_profile(profile);
    let error = app
        .game
        .prepare_quit_with_limits(MAX_SAVE_FILE_BYTES, 1)
        .err()
        .unwrap_or_else(|| panic!("outer limit admitted normal Quit"));
    app.record_quit_failure(&error);
    assert!(app.quit_failed && app.paused);
    let notice = app.notice.text.as_deref().unwrap_or_default();
    assert!(notice.contains("Solar save history is full"));
    assert!(notice.contains("P resumes; Q discards unsaved progress"));
    assert_eq!(app.quit_recovery_key(KeyCode::KeyS), None);
    assert_eq!(
        app.quit_recovery_key(KeyCode::KeyP),
        Some(QuitRecovery::Resume)
    );
    assert!(!app.quit_failed && !app.paused);
    let tick = app.game.world.snapshot().tick;
    let orientation = app.game.world.snapshot().orientation;
    app.keys.insert(KeyCode::KeyD);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(app.game.world.snapshot().tick, tick + 1);
    assert_ne!(app.game.world.snapshot().orientation, orientation);
    let again = app
        .game
        .prepare_quit_with_limits(MAX_SAVE_FILE_BYTES, 1)
        .err()
        .unwrap_or_else(|| panic!("outer limit admitted subsequent Quit"));
    app.record_quit_failure(&again);
    assert_eq!(
        app.quit_recovery_key(KeyCode::KeyQ),
        Some(QuitRecovery::Discard)
    );
    assert_eq!(ok(std::fs::read(&slot)), durable);
    drop(app); // the callback's explicit Discard action exits without another save.
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert_eq!(reopened.world.snapshot(), durable_world.snapshot());
    assert_eq!(
        reopened.world.solar_snapshot(),
        durable_world.solar_snapshot()
    );
}

#[test]
fn actual_solar_destruction_freezes_catchup_keeps_hud_and_requires_explicit_recovery() {
    let directory = TestDirectory::new();
    let mut profile = crate::profile::tests::solar_history_profile(&directory);
    ok(profile.save());
    let slot = directory.0.join("commander.meridian");
    let durable = ok(std::fs::read(&slot));
    let alive = ok(World::from_save_bytes(&durable));
    assert!(
        !alive
            .combat_snapshot()
            .unwrap_or_else(|| panic!("combat"))
            .player
            .destroyed
    );
    let mut app = App::with_profile(profile);
    app.keys.insert(KeyCode::Comma);
    for _ in 0..500 {
        assert!(matches!(
            app.advance_frame(true, 8),
            FrameAdvance::Continue(_)
        ));
        if super::player_destroyed(&app.game.world) {
            break;
        }
    }
    assert!(super::player_destroyed(&app.game.world));
    assert_eq!(
        app.game
            .world
            .solar_snapshot()
            .unwrap_or_else(|| panic!("solar"))
            .cabin_temperature,
        1.0
    );
    assert!(!app.simulation_active());
    assert!(app.keys.is_empty());
    assert!(app.pulse.is_none() && app.mining.is_none());
    assert!(app.error.is_none());
    assert_eq!(app.notice.text.as_deref(), Some(super::DESTROYED_NOTICE));
    let terminal_snapshot = app.game.world.snapshot();
    let terminal_bytes = ok(app.game.world.save_bytes());
    let cockpit = ok(crate::hud::cockpit::Cockpit::capture(
        &app.game.world,
        terminal_snapshot,
    ));
    assert_eq!(cockpit.status(), "DESTROYED");
    assert_eq!(
        cockpit.solar_label().map(|(text, _)| text),
        Some("CABIN OVERHEAT - HULL DESTROYED")
    );
    assert!(
        app.frame_title(false, terminal_snapshot.mode)
            .contains("DESTROYED | STOPPED")
    );
    app.open_quit_confirmation();
    assert!(
        app.frame_title(false, terminal_snapshot.mode)
            .ends_with(" | Quit and keep previous save?")
    );
    assert_eq!(app.quit_confirmation_key(KeyCode::Enter), None);
    assert!(app.quit_confirmation);
    assert_eq!(
        key(&mut app, KeyCode::KeyQ, ElementState::Pressed, true, None),
        None
    );
    assert_eq!(
        app.quit_confirmation_key(KeyCode::KeyQ),
        Some(ConfirmedQuit::KeepPreviousSave)
    );
    assert!(!app.modal_open());
    assert_eq!(ok(std::fs::read(&slot)), durable);

    // The core rejects a post-death tick by design; the host never treats that
    // terminal state as a process-fatal error, even with stale held controls.
    assert_eq!(
        app.game.world.step(FlightInput::default()),
        Err(StepError::InvalidMode)
    );
    assert_eq!(
        app.frame_feedback(Err(StepError::InvalidMode)),
        FrameAdvance::Continue(None)
    );
    app.keys.insert(KeyCode::KeyZ);
    app.keys.insert(KeyCode::KeyU);
    assert!(matches!(
        app.advance_frame(true, 8),
        FrameAdvance::Continue(_)
    ));
    assert_eq!(app.game.world.snapshot(), terminal_snapshot);
    assert_eq!(ok(app.game.world.save_bytes()), terminal_bytes);
    assert_eq!(ok(std::fs::read(&slot)), durable);
    assert!(app.error.is_none());

    app.focus_changed(false);
    app.occlusion_changed(true);
    let _ = app.route_keyboard(
        PhysicalKey::Code(KeyCode::KeyU),
        ElementState::Released,
        false,
        None,
    );
    app.focus_changed(true);
    app.occlusion_changed(false);
    assert_eq!(ok(app.game.world.save_bytes()), terminal_bytes);

    // The actual presentation outcome router retries a skipped terminal cockpit even
    // though the simulation is stopped; zero size/occlusion suppresses the retry.
    let mut redraws = 0;
    let eligible = app.terminal_cockpit_visible();
    let skipped = ok(App::complete_presentation(
        Ok(crate::renderer::Presentation::Skipped),
        &mut app.docked,
        None,
        false,
        eligible,
        || redraws += 1,
    ));
    app.record_terminal_presentation(skipped);
    assert_eq!(redraws, 1);
    assert!(app.terminal_retry_needed(false));
    assert!(!app.terminal_retry_needed(true));
    app.occlusion_changed(true);
    assert!(!app.terminal_retry_needed(false));
    app.occlusion_changed(false);
    assert!(app.terminal_retry_needed(false));
    assert_eq!(app.advance_frame(false, 8), FrameAdvance::Continue(None));
    assert_eq!(ok(app.game.world.save_bytes()), terminal_bytes);
    let skipped = ok(App::complete_presentation(
        Ok(crate::renderer::Presentation::Skipped),
        &mut app.docked,
        None,
        true,
        eligible,
        || redraws += 1,
    ));
    app.record_terminal_presentation(skipped);
    assert_eq!(redraws, 1);
    let presented = ok(App::complete_presentation(
        Ok(crate::renderer::Presentation::Presented),
        &mut app.docked,
        None,
        false,
        eligible,
        || redraws += 1,
    ));
    app.record_terminal_presentation(presented);
    assert!(!app.terminal_retry_needed(false));
    assert_eq!(redraws, 1);

    let refusal = app
        .game
        .prepare_quit()
        .err()
        .unwrap_or_else(|| panic!("normal Quit overwrote recoverable save"));
    app.record_quit_failure(&refusal);
    assert_eq!(
        app.notice.text.as_deref(),
        Some(super::DESTROYED_QUIT_NOTICE)
    );
    assert_eq!(
        app.quit_recovery_key(KeyCode::KeyP),
        Some(QuitRecovery::Resume)
    );
    assert!(!app.simulation_active()); // P closes the prompt; it cannot resurrect the hull.
    assert_eq!(ok(app.game.world.save_bytes()), terminal_bytes);
    assert_eq!(ok(std::fs::read(&slot)), durable);
    app.load_profile();
    assert_eq!(app.game.world.snapshot(), alive.snapshot());
    assert!(!super::player_destroyed(&app.game.world));
    assert!(app.simulation_active());

    // An explicitly saved terminal state remains a valid cold recovery record;
    // N uses the existing two-press safeguard rather than replacing it silently.
    app.game.world = ok(World::from_save_bytes(&terminal_bytes));
    app.save_profile();
    let terminal_disk = ok(std::fs::read(&slot));
    let cold_terminal = ok(World::from_save_bytes(&terminal_disk));
    assert!(super::player_destroyed(&cold_terminal));
    app.load_profile();
    assert!(!app.simulation_active());
    assert_eq!(app.notice.text.as_deref(), Some(super::DESTROYED_NOTICE));
    let post_restore = ok(app.game.world.save_bytes());
    assert_eq!(post_restore, ok(cold_terminal.save_bytes()));
    app.focus_changed(false);
    app.occlusion_changed(true);
    app.focus_changed(true);
    app.occlusion_changed(false);
    app.reset_input();
    assert_eq!(ok(app.game.world.save_bytes()), post_restore);
    assert_eq!(ok(std::fs::read(&slot)), terminal_disk);
    drop(app);

    // Actual cold startup opens the Commander screen, which must release N to the
    // common two-press route even though a destroyed profile is still playing.
    let mut startup = ok(App::from_launch(super::mule_validation::Launch::Profile(
        directory.0.clone(),
    )));
    assert!(startup.commander_open && super::player_destroyed(&startup.game.world));
    let startup_bytes = ok(startup.game.world.save_bytes());
    assert_eq!(startup_bytes, ok(cold_terminal.save_bytes()));
    assert_eq!(
        startup.route_keyboard(
            PhysicalKey::Code(KeyCode::KeyN),
            ElementState::Pressed,
            false,
            None
        ),
        Some(KeyCode::KeyN)
    );
    assert!(!startup.commander_key(KeyCode::KeyN));
    startup.new_commander_from_key(19804);
    assert!(super::player_destroyed(&startup.game.world));
    assert_eq!(ok(startup.game.world.save_bytes()), startup_bytes);
    assert_eq!(ok(std::fs::read(&slot)), terminal_disk);
    assert!(!startup.commander_key(KeyCode::KeyN));
    startup.new_commander_from_key(19804);
    assert!(!super::player_destroyed(&startup.game.world));
    assert_eq!(ok(std::fs::read(&slot)), terminal_disk);
}

#[derive(Default)]
struct AudioRecording {
    sounds: Vec<crate::audio::SoundEffect>,
    unavailable: bool,
    shutdowns: usize,
}

struct RecordedAudio(std::rc::Rc<std::cell::RefCell<AudioRecording>>);

impl crate::audio::AudioOutput for RecordedAudio {
    fn available(&self) -> bool {
        !self.0.borrow().unavailable
    }
    fn maintain(&mut self) {}
    fn play(&mut self, effect: crate::audio::SoundEffect) {
        self.0.borrow_mut().sounds.push(effect);
    }
    fn continuous_tool_active(&self) -> bool {
        false
    }
    fn play_continuous_tool(&mut self) {
        panic!("unsupported cutter routed")
    }
    fn stop_all(&mut self) {}
    fn shutdown(&mut self) {
        self.0.borrow_mut().shutdowns += 1;
    }
}

fn attach_audio(app: &mut App) -> std::rc::Rc<std::cell::RefCell<AudioRecording>> {
    let recording = std::rc::Rc::new(std::cell::RefCell::new(AudioRecording::default()));
    app.audio = Some(crate::audio::host::DesktopAudio::new(Box::new(
        RecordedAudio(recording.clone()),
    )));
    app.begin_audio_session();
    recording
}

#[test]
fn audio_resume_reopens_once_and_primes_live_missile_without_replay() {
    use crate::audio::SoundEffect::{Laser, Launch, Ping};
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let original = attach_audio(&mut app);
    let review = ok(app.game.world.review_practice(0));
    ok(app.game.world.prepare_practice_confirmation(review, 0)).commit();
    app.game_key(KeyCode::KeyL);
    app.advance_frame(true, 1);
    app.game_key(KeyCode::Digit8);
    app.game_key(KeyCode::Digit9);
    app.game_key(KeyCode::Equal);
    assert_eq!(original.borrow().sounds, [Launch, Ping]);
    app.suspend_audio();
    app.suspend_audio();
    assert_eq!(original.borrow().shutdowns, 1);
    app.keys.insert(KeyCode::KeyZ);
    let firing_tick = app.game.world.snapshot().tick + 1;
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(app.pulse.map(|shot| shot.tick), Some(firing_tick));
    assert_eq!(original.borrow().sounds, [Launch, Ping]);
    let resumed = std::rc::Rc::new(std::cell::RefCell::new(AudioRecording::default()));
    assert!(app.notice.missile);
    assert!(
        app.notice
            .expires
            .is_some_and(|deadline| std::time::Instant::now() < deadline)
    );
    app.resume_audio_with(|| Box::new(RecordedAudio(resumed.clone())));
    app.resume_audio_with(|| panic!("duplicate resume must not open another device"));
    app.publish_audio(false);
    assert!(resumed.borrow().sounds.is_empty());
    app.advance_frame(true, usize::from(meridian_core::PULSE_COOLDOWN_TICKS));
    assert_eq!(resumed.borrow().sounds, [Laser]);
    app.shutdown_audio();
    app.resume_audio_with(|| panic!("terminal shutdown must not reopen audio"));
    assert_eq!(resumed.borrow().shutdowns, 1);
}

#[test]
fn audio_resume_preserves_mute_and_terminal_shutdown_while_suspended() {
    use crate::audio::SoundEffect::Laser;
    use winit::keyboard::ModifiersState;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let original = attach_audio(&mut app);
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(
        key(&mut app, KeyCode::KeyM, ElementState::Pressed, false, None),
        None
    );
    launched(&mut app);
    app.suspend_audio();
    let resumed = std::rc::Rc::new(std::cell::RefCell::new(AudioRecording::default()));
    app.resume_audio_with(|| Box::new(RecordedAudio(resumed.clone())));
    assert!(app.audio_help_line().ends_with("Muted"));
    app.keys.insert(KeyCode::KeyZ);
    app.advance_frame(true, 1);
    assert!(original.borrow().sounds.is_empty());
    assert!(resumed.borrow().sounds.is_empty());
    assert_eq!(
        key(&mut app, KeyCode::KeyM, ElementState::Pressed, false, None),
        None
    );
    assert!(resumed.borrow().sounds.is_empty());
    app.advance_frame(true, usize::from(meridian_core::PULSE_COOLDOWN_TICKS));
    assert_eq!(resumed.borrow().sounds, [Laser]);
    app.suspend_audio();
    app.shutdown_audio();
    app.resume_audio_with(|| panic!("terminal shutdown during suspension must not reopen"));
    assert_eq!(resumed.borrow().shutdowns, 1);
}

#[test]
fn actual_launch_and_front_laser_route_once_per_accepted_event() {
    use crate::audio::SoundEffect::{Laser, Launch};
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let recording = attach_audio(&mut app);
    assert!(recording.borrow().sounds.is_empty());
    app.launch_from_commander();
    assert_eq!(recording.borrow().sounds, [Launch]);
    app.launch_from_commander(); // refused duplicate
    assert_eq!(recording.borrow().sounds, [Launch]);
    for _ in 0..600 {
        if app.game.world.snapshot().mode == FlightMode::Flight {
            break;
        }
        assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    }
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Flight);
    app.keys.insert(KeyCode::KeyZ);
    app.advance_frame(true, 0);
    assert_eq!(recording.borrow().sounds, [Launch]);
    app.advance_frame(true, 1);
    assert_eq!(recording.borrow().sounds, [Launch, Laser]);
    app.publish_audio(false);
    app.advance_frame(true, usize::from(meridian_core::PULSE_COOLDOWN_TICKS) - 1);
    assert_eq!(recording.borrow().sounds, [Launch, Laser]);
    app.advance_frame(true, 1);
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser]);
    app.keys.clear();
    app.advance_frame(true, 1);
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser]);
    app.shutdown_audio();
    app.shutdown_audio();
    assert_eq!(recording.borrow().shutdowns, 1);
}

#[test]
fn paid_mining_laser_routes_one_sound_per_actual_accepted_shot() {
    use crate::audio::SoundEffect::{Laser, Launch};
    use meridian_core::{
        ModuleAction, ModuleKind, ModuleProvenance, TargetFilter, XyzzyAction,
        equipment::WorkTargetId,
    };

    fn brake(app: &mut App) {
        for _ in 0..300 {
            if app.game.world.snapshot().speed == 0.0 {
                return;
            }
            assert_eq!(
                ok(app.step_emp_frame(
                    FlightInput {
                        brake: true,
                        ..FlightInput::default()
                    },
                    1
                )),
                None
            );
        }
        panic!("actual brake failed to stop at the mining approach");
    }

    let directory = TestDirectory::new();
    let mut app = app(&directory);
    // The testing account supplies funds and support equipment. Buy and fit
    // the Mining Laser through the ordinary equipment command.
    ok(app.game.xyzzy(XyzzyAction::Enter));
    let cash = app
        .game
        .world
        .credits_tenths()
        .unwrap_or_else(|| panic!("commander cash"));
    ok(app
        .game
        .command(super::Action::Module(ModuleAction::PurchaseMiningLaser)));
    assert_eq!(app.game.world.credits_tenths(), Some(cash - 33_000));
    let tool = app
        .game
        .world
        .fitted_mining_tool()
        .unwrap_or_else(|| panic!("fitted paid tool"));
    let modules = app
        .game
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("equipment"));
    assert!(modules.items.iter().any(|item| item.id == tool.item
        && item.kind == ModuleKind::MiningLaser
        && item.slot.is_some()
        && matches!(
            item.provenance,
            ModuleProvenance::Paid {
                paid_tenths: 33_000,
                ..
            }
        )));

    assert!(app.game.world.targeting_tier().is_some());
    assert!(app.game.world.work_targeting_fit().mining);
    assert!(
        modules
            .items
            .iter()
            .any(|item| item.kind == ModuleKind::FuelScoops && item.slot.is_some())
    );

    let recording = attach_audio(&mut app);
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    app.game_key(KeyCode::KeyL);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Flight);
    assert_eq!(recording.borrow().sounds, [Launch]);
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert!(app.pulse.is_none());
    assert_eq!(recording.borrow().sounds, [Launch]);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());
    assert!(
        app.game
            .world
            .mining_belt_snapshot()
            .is_some_and(|belt| belt.front_contact.is_none())
    );
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert!(app.mining.is_none());
    assert_eq!(recording.borrow().sounds, [Launch]);

    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );

    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let combat_shot = app
        .pulse
        .unwrap_or_else(|| panic!("accepted front Mining combat shot"));
    assert_eq!(combat_shot.fitted_item_id, tool.item);
    assert_eq!(combat_shot.tick, app.game.world.snapshot().tick);
    assert_eq!(
        app.game
            .world
            .flight_resources_snapshot()
            .map(|pool| pool.cooldown_ticks),
        Some(tool.cooldown_ticks)
    );
    assert!(app.mining.is_none());
    assert_eq!(recording.borrow().sounds, [Launch, Laser]);
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);

    // Pressing Shift again cannot restart a cancelled shot while Z stays down.
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(recording.borrow().sounds, [Launch, Laser]);
    app.game.world.cancel_targeting();
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(
        app.fire_intent(),
        super::FireIntent::FrontMiningCombat(tool.item)
    );
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());

    // Fly to the native first asteroid with actual accepted inputs, not an injected pose.
    brake(&mut app);
    let body = app
        .game
        .world
        .mining_belt_snapshot()
        .unwrap_or_else(|| panic!("native belt"))
        .bodies[0];
    let opening = app.game.world.snapshot();
    let aim = (body.position.x - f64::from(opening.position[0]))
        .atan2(body.position.z - f64::from(opening.position[2]));
    let current_yaw =
        2.0 * f64::from(opening.orientation[1]).atan2(f64::from(opening.orientation[3]));
    let yaw = (aim - current_yaw) as f32;
    let ticks = (yaw.abs() / (0.65 / 60.0)).ceil() as u16;
    for _ in 0..ticks {
        assert_eq!(
            ok(app.step_emp_frame(
                FlightInput {
                    yaw: yaw / (0.65 / 60.0) / f32::from(ticks),
                    ..FlightInput::default()
                },
                1
            )),
            None
        );
    }
    for _ in 0..1800 {
        let [x, y, z] = app.game.world.snapshot().position.map(f64::from);
        let distance = ((body.position.x - x).powi(2)
            + (body.position.y - y).powi(2)
            + (body.position.z - z).powi(2))
        .sqrt();
        if distance < 4200.0 {
            break;
        }
        assert_eq!(
            ok(app.step_emp_frame(
                FlightInput {
                    throttle: 1.0,
                    ..FlightInput::default()
                },
                1
            )),
            None
        );
    }
    brake(&mut app);
    assert_eq!(
        app.game
            .world
            .mining_belt_snapshot()
            .and_then(|belt| belt.front_contact)
            .map(|contact| contact.asteroid),
        Some(body.id)
    );

    app.occlusion_changed(true);
    assert!(app.consume_synthetic_fire_input(
        PhysicalKey::Code(KeyCode::KeyZ),
        ElementState::Pressed,
        true
    ));
    app.occlusion_changed(false);
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, true, None),
        None
    );
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert!(!app.shows_front_mining_combat_sight());
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert!(app.mining.is_none());
    assert_eq!(recording.borrow().sounds, [Launch, Laser]);

    let new_press = key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None);
    if cfg!(windows) {
        assert_eq!(new_press, Some(KeyCode::KeyZ));
        assert_eq!(
            app.fire_intent(),
            super::FireIntent::FrontMiningCombat(tool.item)
        );
    } else {
        // On X11 the first autorepeat can arrive without the repeat flag.
        assert_eq!(new_press, None);
        assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    }
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());

    // Release Z in a different window. Meridian receives no physical release.
    assert!(app.consume_synthetic_fire_input(
        PhysicalKey::Code(KeyCode::KeyZ),
        ElementState::Pressed,
        true
    ));
    app.focus_changed(false);
    app.focus_changed(true);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let first = app
        .mining
        .unwrap_or_else(|| panic!("accepted mining shot"))
        .shot;
    assert_eq!(
        (
            first.item_id,
            first.contact.asteroid,
            first.remaining_energy,
            first.extracted_units
        ),
        (tool.item, body.id, 50.0, 0)
    );
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser]);
    let cooldown = usize::from(tool.cooldown_ticks);
    app.publish_audio(false);
    assert_eq!(
        app.advance_frame(true, cooldown - 1),
        FrameAdvance::Continue(None)
    );
    assert_eq!(app.mining.map(|visual| visual.shot), Some(first));
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser]);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let second = app
        .mining
        .unwrap_or_else(|| panic!("second accepted mining shot"))
        .shot;
    assert_eq!(
        (
            second.tick,
            second.item_id,
            second.contact.asteroid,
            second.remaining_energy,
            second.extracted_units
        ),
        (first.tick + cooldown as u64, tool.item, body.id, 0.0, 1)
    );
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser, Laser]);
    assert!(app.pulse.is_none_or(|shot| shot == combat_shot));

    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    let released_ore = app
        .game
        .world
        .mining_belt_snapshot()
        .and_then(|belt| {
            belt.pending_ore
                .into_iter()
                .find(|ore| ore.id.asteroid() == body.id && ore.released_tick == second.tick)
        })
        .unwrap_or_else(|| panic!("ore released by the second accepted mining shot"));
    assert!(app.game.world.mining_collection_target(body.id).is_none());
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser, Laser]);
    let ore = app
        .game
        .world
        .mining_collection_target(body.id)
        .unwrap_or_else(|| panic!("released ore admitted on the next flight tick"));
    assert_eq!(ore.id, released_ore.id);
    for _ in 0..4 {
        if app.game.world.target_filter() == TargetFilter::Mining {
            break;
        }
        ok(app.game.world.cycle_target_filter());
    }
    assert_eq!(app.game.world.target_filter(), TargetFilter::Mining);
    for _ in app.game.world.scanner_targets() {
        let tick = app.game.world.snapshot().tick;
        assert!(ok(app.game.world.cycle_scanner_target(tick, [1280, 720])));
        if app
            .game
            .world
            .selected_work_target()
            .is_some_and(|work| work.id == WorkTargetId::Ore(ore.id))
        {
            break;
        }
    }
    assert_eq!(
        app.game.world.selected_work_target().map(|work| work.id),
        Some(WorkTargetId::Ore(ore.id))
    );
    assert!(!app.game.world.pilot_operates_selected_tool());
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert!(!app.shows_front_mining_combat_sight());
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert_eq!(
        app.advance_frame(true, cooldown),
        FrameAdvance::Continue(None)
    );
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser, Laser]);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());
    app.game_key(KeyCode::KeyW);
    key(&mut app, KeyCode::Space, ElementState::Pressed, false, None);
    assert_eq!(app.fire_intent(), super::FireIntent::Idle);
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(recording.borrow().sounds, [Launch, Laser, Laser, Laser]);
    key(
        &mut app,
        KeyCode::Space,
        ElementState::Released,
        false,
        None,
    );
    app.game_key(KeyCode::KeyW);
    ok(app.game.world.toggle_scanner_assistance());
    assert!(app.game.world.pilot_operates_selected_tool());
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        None
    );
    let scoop = super::FlightTrigger::Manual(WorkTargetId::Ore(ore.id));
    assert_eq!(app.cockpit_trigger(), scoop);
    app.game_key(KeyCode::Delete);
    assert!(app.game.world.selected_work_target().is_none());
    assert_eq!(app.cockpit_trigger(), scoop);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(
        app.fire_intent(),
        super::FireIntent::FrontMiningCombat(tool.item)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert_eq!(
        app.pulse.map(|shot| shot.tick),
        Some(app.game.world.snapshot().tick)
    );
    assert_eq!(
        recording.borrow().sounds,
        [Launch, Laser, Laser, Laser, Laser]
    );

    // Exercise the scanner shortcut after the measured mining approach.
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Released, false, None),
        None
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::empty());
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    app.modifiers_changed(winit::keyboard::ModifiersState::SHIFT);
    if let Some(routed) = key(&mut app, KeyCode::KeyM, ElementState::Pressed, false, None) {
        app.game_key(routed);
    }
    assert_eq!(app.fire_intent(), super::FireIntent::Contextual);
}

#[test]
fn actual_missile_notice_and_restored_airborne_session_do_not_replay() {
    use crate::audio::SoundEffect::{Launch, Ping};
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let recording = attach_audio(&mut app);
    let review = ok(app.game.world.review_practice(0));
    ok(app.game.world.prepare_practice_confirmation(review, 0)).commit();
    app.game_key(KeyCode::KeyL);
    app.advance_frame(true, 1);
    app.game_key(KeyCode::Equal); // not armed
    assert_eq!(recording.borrow().sounds, [Launch]);
    app.game_key(KeyCode::Digit8);
    app.game_key(KeyCode::Digit9);
    let armed = app.game.world.missile_snapshot();
    for modifier in [
        winit::keyboard::ModifiersState::SHIFT,
        winit::keyboard::ModifiersState::CONTROL,
        winit::keyboard::ModifiersState::ALT,
        winit::keyboard::ModifiersState::SUPER,
    ] {
        app.modifiers = modifier;
        if let Some(code) = key(
            &mut app,
            KeyCode::Equal,
            ElementState::Pressed,
            false,
            Some("+"),
        ) {
            app.game_key(code);
        }
        app.modifiers = winit::keyboard::ModifiersState::empty();
        assert_eq!(
            key(&mut app, KeyCode::Equal, ElementState::Pressed, true, None),
            None
        );
        assert_eq!(
            key(
                &mut app,
                KeyCode::Equal,
                ElementState::Released,
                false,
                None
            ),
            None
        );
        assert_eq!(app.game.world.missile_snapshot(), armed);
    }
    for retired in [
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::F5,
        KeyCode::F6,
        KeyCode::F7,
        KeyCode::F8,
        KeyCode::F9,
        KeyCode::F10,
        KeyCode::F11,
        KeyCode::F12,
    ] {
        if let Some(code) = key(&mut app, retired, ElementState::Pressed, false, None) {
            app.game_key(code);
        }
        assert_eq!(app.game.world.missile_snapshot(), armed);
    }
    assert_eq!(recording.borrow().sounds, [Launch]);
    app.game_key(KeyCode::Equal);
    assert!(app.notice.missile);
    assert_eq!(recording.borrow().sounds, [Launch, Ping]);
    app.publish_audio(false);
    ok(app.game.save());
    app.load_profile();
    assert!(!app.notice.missile);
    assert_ne!(app.game.world.snapshot().mode, FlightMode::Docked);
    app.publish_audio(false);
    assert_eq!(recording.borrow().sounds, [Launch, Ping]);
}

fn open_flight_route_binding(app: &mut App) {
    use winit::keyboard::ModifiersState;
    app.modifiers = ModifiersState::SHIFT;
    let routed = key(app, KeyCode::KeyR, ElementState::Pressed, false, Some("R"));
    app.game_key(routed.unwrap_or_else(|| panic!("flight route key")));
    app.modifiers = ModifiersState::empty();
}

#[test]
fn flight_route_preview_cancel_and_saved_selection_use_the_fitted_computer() {
    use meridian_core::navigation::SystemId;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    ok(app.game.save());
    let before = ok(app.game.world.save_bytes());
    let slot = directory.0.join("commander.meridian");
    let before_disk = ok(std::fs::read(&slot));
    open_flight_route_binding(&mut app);
    let menu = app
        .flight_routes
        .as_ref()
        .unwrap_or_else(|| panic!("route planner"));
    let panel = menu.panel();
    assert!(
        panel
            .lines
            .iter()
            .any(|line| line.contains("Avenor > Renas > Lareria"))
    );
    assert!(!app.simulation_active());
    assert_eq!(
        key(&mut app, KeyCode::Enter, ElementState::Pressed, true, None),
        None
    );
    assert_eq!(
        key(
            &mut app,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            None
        ),
        None
    );
    assert!(app.flight_routes.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(ok(std::fs::read(&slot)), before_disk);

    open_flight_route_binding(&mut app);
    app.focus_changed(false);
    assert!(app.flight_routes.is_none());
    assert_eq!(ok(std::fs::read(&slot)), before_disk);
    app.focus_changed(true);

    open_flight_route_binding(&mut app);
    assert_eq!(
        key(
            &mut app,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            None
        ),
        None
    );
    assert_eq!(
        key(&mut app, KeyCode::Enter, ElementState::Pressed, false, None),
        None
    );
    assert!(app.flight_routes.is_none());
    let route = app
        .game
        .world
        .active_route_progress()
        .unwrap_or_else(|| panic!("saved route"));
    assert_eq!(route.next_system, Some(SystemId::RENAS));
    drop(app);
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    assert_eq!(profile.world.active_route_progress(), Some(route));
}

#[test]
fn flight_route_preview_cancel_preserves_the_saved_route_to_renas() {
    use meridian_core::navigation::SystemId;
    let directory = TestDirectory::new();
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(98019)));
    let original = ok(profile.world.route_alternatives(SystemId::RENAS))
        .into_iter()
        .find(|route| route.plan.systems() == [SystemId::AVENOR, SystemId::RENAS])
        .unwrap_or_else(|| panic!("direct route to Renas"))
        .plan;
    ok(profile.navigation_route(Some(&original)));
    let mut app = App::with_profile(profile);
    launched(&mut app);
    ok(app.game.save());
    let path = directory.0.join("commander.meridian");
    let before = ok(std::fs::read(&path));
    let expected = app
        .game
        .world
        .active_route_progress()
        .unwrap_or_else(|| panic!("original route"));
    assert_eq!(expected.plan, original);

    open_flight_route_binding(&mut app);
    let preview = app
        .flight_routes
        .as_ref()
        .unwrap_or_else(|| panic!("route planner"))
        .panel();
    assert!(
        preview
            .lines
            .iter()
            .any(|line| line == "> Avenor > Renas > Lareria")
    );
    assert_eq!(
        key(
            &mut app,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            None
        ),
        None
    );
    assert!(app.flight_routes.is_none());
    assert_eq!(
        app.game.world.active_route_progress(),
        Some(expected.clone())
    );
    assert_eq!(ok(std::fs::read(&path)), before);
    drop(app);
    let mut cold = open(&directory.0);
    ok(cold.continue_saved());
    let restored = cold
        .world
        .active_route_progress()
        .unwrap_or_else(|| panic!("cold route"));
    assert_eq!(restored, expected);
    assert_eq!(restored.plan.destination(), SystemId::RENAS);
    assert_eq!(
        restored.plan.systems(),
        &[SystemId::AVENOR, SystemId::RENAS]
    );
}

#[test]
fn paid_energy_readout_follows_fitting_charge_and_cold_continue() {
    use crate::session::Action;
    use meridian_core::{ModuleAction, ModuleKind, ModuleProvenance, ModuleSlot};
    let directory = TestDirectory::new();
    let slot = directory.0.join("commander.meridian");
    // This older outfit supplies cash. The Extra unit below is an ordinary paid purchase.
    ok(std::fs::write(
        &slot,
        include_bytes!("../../../meridian-core/tests/fixtures/xyzzy-paid-base-v17.bin"),
    ));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let cash = profile.world.credits_tenths();
    ok(profile.command(Action::Module(ModuleAction::Purchase {
        kind: ModuleKind::ExtraEnergyUnit,
    })));
    assert_eq!(
        profile.world.credits_tenths(),
        cash.map(|value| value - 72000)
    );
    let items = profile
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("owned modules"))
        .items;
    let paid = items
        .iter()
        .find(|item| {
            item.kind == ModuleKind::ExtraEnergyUnit
                && matches!(item.provenance, ModuleProvenance::Paid { .. })
        })
        .unwrap_or_else(|| panic!("paid Extra unit"))
        .id;
    let basic = items
        .iter()
        .find(|item| item.kind == ModuleKind::BasicEnergySystem)
        .unwrap_or_else(|| panic!("born energy system"))
        .id;
    ok(profile.command(Action::Module(ModuleAction::Install {
        item: basic,
        replacing: Some(paid),
    })));
    let mut app = App::with_profile(profile);
    launched(&mut app);
    app.game_key(KeyCode::KeyY);
    assert!(
        app.notice.text.as_deref().is_some_and(
            |s| s.starts_with("Basic Energy System |") && s.ends_with("Recharge 4.2/s")
        )
    );
    drop(app);

    // Launch and inspection did not write a save. Reopen the last paid fitting at berth.
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    ok(profile.command(Action::Module(ModuleAction::Install {
        item: paid,
        replacing: Some(basic),
    })));
    let mut app = App::with_profile(profile);
    launched(&mut app);
    let tick = app.game.world.snapshot().tick;
    ok(app.game.world.request_fire_front_laser(tick));
    ok(app.game.world.step(FlightInput::default()));
    app.game_key(KeyCode::KeyY);
    let reading = app.notice.text.clone();
    assert_eq!(
        reading.as_deref(),
        Some("Extra Energy Unit | Energy 379.14/380 | Recharge 8.4/s")
    );
    ok(app.game.save());
    drop(app);

    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let modules = profile
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("cold modules"));
    assert!(
        modules
            .items
            .iter()
            .any(|item| item.id == paid && item.slot == Some(ModuleSlot::Energy))
    );
    let mut app = App::with_profile(profile);
    let bytes = ok(app.game.world.save_bytes());
    app.game_key(KeyCode::KeyY);
    assert_eq!(app.notice.text, reading);
    assert_eq!(ok(app.game.world.save_bytes()), bytes);
}

#[test]
fn flight_mining_shortcut_and_audio_chord_have_distinct_effects() {
    use meridian_core::{TargetIdentity, XyzzyAction, equipment::WorkTargetId};
    use winit::keyboard::ModifiersState;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.xyzzy(XyzzyAction::Enter));
    attach_audio(&mut app);
    launched(&mut app);
    let sound = app.audio_help_line();
    app.modifiers = ModifiersState::SHIFT;
    let code = key(
        &mut app,
        KeyCode::KeyM,
        ElementState::Pressed,
        false,
        Some("M"),
    );
    assert_eq!(code, Some(KeyCode::KeyM));
    app.game_key(code.unwrap_or_else(|| panic!("missing mining key")));
    let selected = app
        .game
        .world
        .targeting_snapshot()
        .unwrap_or_else(|| panic!("missing rock"));
    assert!(matches!(
        selected.identity,
        TargetIdentity::Work(WorkTargetId::Asteroid(_))
    ));
    assert_eq!(app.audio_help_line(), sound);

    let salvage = key(
        &mut app,
        KeyCode::KeyV,
        ElementState::Pressed,
        false,
        Some("V"),
    );
    app.game_key(salvage.unwrap_or_else(|| panic!("flight salvage shortcut")));
    assert_eq!(app.notice.text.as_deref(), Some("No recoverable wrecks"));
    assert_eq!(app.game.world.targeting_snapshot(), Some(selected.clone()));

    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            Some("M")
        ),
        None
    );
    assert!(app.audio_help_line().ends_with("Muted"));
    assert_eq!(app.game.world.targeting_snapshot(), Some(selected.clone()));

    app.modifiers = ModifiersState::empty();
    let contacts = app.game.world.scanner_targets();
    let next = contacts
        .iter()
        .find(|(id, _)| *id != selected.identity)
        .unwrap_or_else(|| panic!("missing scanner contact"))
        .0;
    app.game_key(KeyCode::Tab);
    assert_eq!(
        app.game.world.targeting_snapshot().map(|s| s.identity),
        Some(next)
    );
}

#[test]
fn actual_mute_chord_is_modal_and_consumes_events_while_unavailable() {
    use crate::audio::SoundEffect::Laser;
    use winit::keyboard::ModifiersState;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let recording = attach_audio(&mut app);
    app.help = Some(app.help_panel());
    let before = ok(app.game.world.save_bytes());
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyM,
            ElementState::Pressed,
            false,
            Some("M")
        ),
        None
    );
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyM,
            ElementState::Pressed,
            true,
            Some("M")
        ),
        None
    );
    assert!(
        app.help
            .as_ref()
            .and_then(|panel| panel.lines.last())
            .is_some_and(|line| line.ends_with("Muted"))
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
    app.help = None;
    launched(&mut app);
    app.keys.insert(KeyCode::KeyZ);
    app.advance_frame(true, 1);
    assert!(recording.borrow().sounds.is_empty());
    assert_eq!(
        key(&mut app, KeyCode::KeyM, ElementState::Pressed, false, None),
        None
    );
    assert!(recording.borrow().sounds.is_empty());
    recording.borrow_mut().unavailable = true;
    app.advance_frame(true, usize::from(meridian_core::PULSE_COOLDOWN_TICKS));
    assert!(recording.borrow().sounds.is_empty());
    recording.borrow_mut().unavailable = false;
    app.publish_audio(false);
    assert!(recording.borrow().sounds.is_empty());
    app.advance_frame(true, usize::from(meridian_core::PULSE_COOLDOWN_TICKS));
    assert_eq!(recording.borrow().sounds, [Laser]);
}

#[test]
fn actual_physical_dock_cues_only_when_the_core_admits_entry() {
    use crate::audio::SoundEffect::Dock;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    app.game.world = ok(World::in_flight_at_original_station(FlightStart {
        position: [0.0, 0.0, 260.0],
        orientation: [0.0, 1.0, 0.0, 0.0],
        speed: 4.0,
    }));
    let recording = attach_audio(&mut app);
    assert!(recording.borrow().sounds.is_empty());
    for _ in 0..4000 {
        if app.game.world.snapshot().mode == FlightMode::Docked {
            break;
        }
        assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    }
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Docked);
    assert_eq!(recording.borrow().sounds, [Dock]);
    app.publish_audio(false);
    app.advance_frame(true, 1);
    assert_eq!(recording.borrow().sounds, [Dock]);
}
fn key(
    app: &mut App,
    code: KeyCode,
    state: ElementState,
    repeat: bool,
    text: Option<&str>,
) -> Option<KeyCode> {
    app.route_keyboard(PhysicalKey::Code(code), state, repeat, text)
}
fn paint(app: &mut App) -> Vec<String> {
    let menu = app.docked.as_mut().unwrap_or_else(|| panic!("menu"));
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let frame = ok(menu.build_frame(&app.game.world, viewport, 0.0));
    let labels = frame
        .labels
        .iter()
        .map(|label| label.text.clone())
        .collect();
    menu.presented(frame);
    labels
}

#[test]
fn redraw_preparation_routes_actual_hud_menu_and_inactive_frames_without_committing() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.save());
    let before = ok(app.game.world.save_bytes());
    let disk = ok(std::fs::read(directory.0.join("commander.meridian")));
    app.notice.set("Fallback notice".into());
    let mut menu = ok(crate::docked::Docked::new(&app.game.world));
    let mut reference = ok(crate::docked::Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::System));
    ok(reference.open(&app.game.world, ui::Screen::System));
    app.docked = Some(menu);
    let expected_hud = app.game.lines(true, Some("Pulse fired"));
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let expected_menu = ok(reference.build_frame(&app.game.world, viewport, 1.25));
    let result = app.prepare_presentation(true, Some("Pulse fired"), 1.25, |renderer| {
        assert!(renderer.is_none());
        Some([1280.0, 720.0])
    });
    let prepared = App::route_presentation(result, |error| panic!("unexpected failure: {error}"))
        .unwrap_or_else(|| panic!("ready frame discarded"));
    assert_eq!(prepared.hud_lines, expected_hud);
    assert_eq!(prepared.docked_frame, Some(expected_menu));
    assert_eq!(app.notice.text.as_deref(), Some("Fallback notice"));
    app.docked
        .as_mut()
        .unwrap_or_else(|| panic!("menu"))
        .close();
    let expected_hud = app.game.lines(false, Some("Fallback notice"));
    let result =
        app.prepare_presentation(false, None, 0.5, |_| panic!("inactive viewport queried"));
    let prepared =
        App::route_presentation(result, |error| panic!("inactive frame failed: {error}"))
            .unwrap_or_else(|| panic!("inactive frame treated as fatal"));
    assert_eq!(prepared.hud_lines, expected_hud);
    assert!(prepared.docked_frame.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(
        ok(std::fs::read(directory.0.join("commander.meridian"))),
        disk
    );
}

#[test]
fn redraw_error_router_reports_actual_menu_failure_once_without_forwarding_a_frame() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.save());
    let before = ok(app.game.world.save_bytes());
    let disk = ok(std::fs::read(directory.0.join("commander.meridian")));
    let mut menu = ok(crate::docked::Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::Trading));
    let failure = App::build_docked_frame(
        true,
        || Some([640.0, 360.0]),
        Some(&mut menu),
        &World::new(),
        0.0,
    );
    let prepared = failure.map(|docked_frame| super::PreparedPresentation {
        hud_lines: Vec::new(),
        docked_frame,
    });
    let mut reported = Vec::new();
    let ready = App::route_presentation(prepared, |error| reported.push(error));
    assert!(ready.is_none());
    assert_eq!(reported, vec![String::from("No equipment account")]);
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(
        ok(std::fs::read(directory.0.join("commander.meridian"))),
        disk
    );
}

#[test]
fn inactive_and_unusable_menu_viewports_do_not_advance_a_frame_or_the_world() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let before = ok(app.game.world.save_bytes());
    assert!(ok(app.docked_frame(0.5, |_| panic!("inactive viewport queried"))).is_none());
    let mut menu = ok(crate::docked::Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::Trading));
    app.docked = Some(menu);
    for viewport in [
        None,
        Some([319.0, 240.0]),
        Some([640.0, 239.0]),
        Some([f64::NAN, 720.0]),
        Some([640.0, f64::INFINITY]),
    ] {
        assert!(
            ok(app.docked_frame(0.5, |renderer| {
                assert!(renderer.is_none());
                viewport
            }))
            .is_none()
        );
    }
    let frame = ok(app.docked_frame(0.0, |_| Some([640.0, 360.0])))
        .unwrap_or_else(|| panic!("valid frame absent"));
    assert_eq!(frame.stamp.revision, 1);
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(
        ok(App::build_docked_frame(
            true,
            || Some([640.0, 360.0]),
            None,
            &app.game.world,
            0.0
        ))
        .is_none()
    );
}

#[test]
fn app_menu_preparation_builds_the_same_actual_frame_without_committing_a_command() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.save());
    let before = ok(app.game.world.save_bytes());
    let disk = ok(std::fs::read(directory.0.join("commander.meridian")));
    let mut menu = ok(crate::docked::Docked::new(&app.game.world));
    let mut reference = ok(crate::docked::Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::System));
    ok(reference.open(&app.game.world, ui::Screen::System));
    app.docked = Some(menu);
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let expected = ok(reference.build_frame(&app.game.world, viewport, 1.25));
    let actual = ok(app.docked_frame(1.25, |_| Some([1280.0, 720.0])))
        .unwrap_or_else(|| panic!("active frame absent"));
    assert_eq!(actual, expected);
    assert!(!actual.labels.is_empty());
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(
        ok(std::fs::read(directory.0.join("commander.meridian"))),
        disk
    );
}

#[test]
fn actual_menu_build_failure_is_returned_without_a_frame_or_world_mutation() {
    let directory = TestDirectory::new();
    let app = app(&directory);
    let mut menu = ok(crate::docked::Docked::new(&app.game.world));
    ok(menu.open(&app.game.world, ui::Screen::Equipment));
    let unowned = World::new();
    let before = unowned.snapshot();
    let failure = App::build_docked_frame(
        true,
        || Some([1280.0, 720.0]),
        Some(&mut menu),
        &unowned,
        0.25,
    );
    assert_eq!(failure, Err("No equipment account".into()));
    assert_eq!(unowned.snapshot(), before);
    assert!(unowned.equipment_snapshot().is_none());
    let recovered = ok(App::build_docked_frame(
        true,
        || Some([1280.0, 720.0]),
        Some(&mut menu),
        &app.game.world,
        0.0,
    ))
    .unwrap_or_else(|| panic!("valid frame absent"));
    assert_eq!(recovered.stamp.revision, 2);
}

#[test]
fn active_callback_uses_held_axes_and_fire_on_actual_advanced_ticks() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    let mut reference = ok(World::from_save_bytes(&ok(app.game.world.save_bytes())));
    for code in [
        KeyCode::ArrowUp,
        KeyCode::KeyD,
        KeyCode::ArrowRight,
        KeyCode::Comma,
        KeyCode::Space,
    ] {
        assert_eq!(
            key(&mut app, code, ElementState::Pressed, false, None),
            Some(code)
        );
    }
    let before = app.game.world.snapshot();
    let mut expected_pulse = None;
    let input = FlightInput {
        pitch: 1.0,
        yaw: 1.0,
        roll: 1.0,
        throttle: 1.0,
        brake: false,
    };
    let expected_refusal = ok(step_frame(
        &mut reference,
        input,
        2,
        &mut super::FireIntent::Contextual,
        &mut expected_pulse,
        &mut None,
        || {},
    ));
    assert_eq!(
        app.advance_frame(true, 2),
        FrameAdvance::Continue(expected_refusal)
    );
    assert_eq!(app.game.world.snapshot(), reference.snapshot());
    assert_eq!(app.pulse, expected_pulse);
    assert_eq!(app.pulse.map(|shot| shot.tick), Some(before.tick + 1));
    assert!(app.game.world.snapshot().speed > before.speed);
    assert_ne!(app.game.world.snapshot().orientation, before.orientation);
    assert_eq!(
        app.game.world.flight_resources_snapshot(),
        reference.flight_resources_snapshot()
    );
}

#[test]
fn opposite_controls_cancel_and_brake_overrides_the_held_throttle() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    let before = app.game.world.snapshot();
    for code in [
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
        KeyCode::KeyA,
        KeyCode::KeyD,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::Comma,
        KeyCode::Slash,
    ] {
        assert_eq!(
            key(&mut app, code, ElementState::Pressed, false, None),
            Some(code)
        );
    }
    assert_eq!(app.advance_frame(true, 2), FrameAdvance::Continue(None));
    let after = app.game.world.snapshot();
    assert_eq!(after.orientation, before.orientation);
    assert!(after.speed < before.speed);
    assert!(app.pulse.is_none());
}

#[test]
fn inactive_and_zero_tick_callbacks_do_not_step_or_repeat_a_discharge() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    let pulse = app.pulse;
    let before = ok(app.game.world.save_bytes());
    app.notice.set("keep existing notice".into());
    assert_eq!(app.advance_frame(false, 600), FrameAdvance::Continue(None));
    assert_eq!(app.advance_frame(true, 0), FrameAdvance::Continue(None));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(app.pulse, pulse);
    assert_eq!(app.notice.text.as_deref(), Some("keep existing notice"));
}

#[test]
fn actual_paused_world_error_is_fatal_without_stepping_or_exiting_a_fake_loop() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    ok(app
        .game
        .world
        .request_pause(true, app.game.world.snapshot().tick));
    let before = ok(app.game.world.save_bytes());
    assert_eq!(
        app.advance_frame(true, 1),
        FrameAdvance::Fatal(StepError::Paused)
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
    // The real redraw edge logs/records this actual error and exits before snapshot/render work.
    assert!(app.error.is_none());
}

#[test]
fn frame_feedback_preserves_contact_precedence_and_error_classification() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    for (contact, message) in [
        (
            MotionRefusal::CelestialContact,
            "Celestial contact: stopped before the physical surface",
        ),
        (
            MotionRefusal::StationContact,
            "Station contact: stopped at last clear position",
        ),
        (
            MotionRefusal::EntryConditions,
            "Entry refused: align with entrance and slow down",
        ),
    ] {
        assert_eq!(
            app.frame_feedback(Ok(Some(contact))),
            FrameAdvance::Continue(Some(contact))
        );
        assert_eq!(app.notice.text.as_deref(), Some(message));
    }
    // Typed step-result fixtures exercise the shared callback classification, not a fabricated World.
    for error in [StepError::Collision, StepError::UnsafeEntry] {
        assert_eq!(app.frame_feedback(Err(error)), FrameAdvance::Continue(None));
        assert_eq!(app.notice.text, Some(error.to_string()));
    }
    let previous = app.notice.clone();
    for error in [
        StepError::NonFiniteInput,
        StepError::InputOutOfRange,
        StepError::TickOverflow,
        StepError::NonFiniteState,
        StepError::StaleCommand,
        StepError::InvalidMode,
        StepError::UnsafeLaunch,
        StepError::Paused,
    ] {
        assert_eq!(app.frame_feedback(Err(error)), FrameAdvance::Fatal(error));
        assert_eq!(app.notice, previous);
    }
}

#[test]
fn app_callback_retains_real_entry_contact_when_the_last_catchup_tick_is_clear() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    // Public native-station flight constructor; no mutation of private simulation fields.
    app.game.world = ok(World::in_flight_at_original_station(FlightStart {
        position: [0.0, 0.0, 260.0],
        orientation: [0.0, 1.0, 0.0, 0.0],
        speed: 9.0,
    }));
    for _ in 0..100 {
        let state = app.game.world.snapshot();
        if state.position[2] - state.speed * 18.0 * FIXED_DELTA_SECONDS <= 136.32 {
            break;
        }
        assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    }
    let before = app.game.world.snapshot();
    assert_eq!(
        app.advance_frame(true, 2),
        FrameAdvance::Continue(Some(MotionRefusal::EntryConditions))
    );
    let after = app.game.world.snapshot();
    assert_eq!(after.motion_refusal, None);
    assert_eq!(after.position, before.position);
    assert_eq!(after.speed, 0.0);
    assert_eq!(after.tick, before.tick + 2);
    assert_eq!(
        app.notice.text.as_deref(),
        Some("Entry refused: align with entrance and slow down")
    );
}

#[test]
fn paused_contact_warning_expires_while_world_retains_the_refusal() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    app.game.world = ok(World::in_flight_at_original_station(FlightStart {
        position: [0.0, 0.0, 260.0],
        orientation: [0.0, 1.0, 0.0, 0.0],
        speed: 9.0,
    }));
    for _ in 0..100 {
        if app.advance_frame(true, 1)
            == FrameAdvance::Continue(Some(MotionRefusal::EntryConditions))
        {
            break;
        }
    }
    let stopped = app.game.world.snapshot();
    assert_eq!(stopped.motion_refusal, Some(MotionRefusal::EntryConditions));
    app.paused = true;
    let warning = "Entry refused: align with entrance and slow down";
    let frame = ok(app.prepare_presentation(false, None, 0.0, |_| None));
    assert_eq!(frame.hud_lines, [warning]);
    let deadline = app
        .notice
        .expires
        .unwrap_or_else(|| panic!("missing notice deadline"));
    assert!(app.expire_hud_notice(deadline));
    assert_eq!(app.advance_frame(false, 0), FrameAdvance::Continue(None));
    let frame = ok(app.prepare_presentation(false, None, 0.0, |_| None));
    assert!(frame.hud_lines.is_empty());
    assert_eq!(app.game.world.snapshot(), stopped);
}

#[test]
fn press_repeat_release_and_unidentified_keys_preserve_held_input_rules() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    assert_eq!(
        key(&mut app, KeyCode::KeyW, ElementState::Pressed, false, None),
        Some(KeyCode::KeyW)
    );
    assert!(app.keys.contains(&KeyCode::KeyW));
    assert_eq!(
        key(&mut app, KeyCode::KeyW, ElementState::Pressed, true, None),
        None
    );
    assert!(app.keys.contains(&KeyCode::KeyW));
    assert_eq!(
        app.route_keyboard(
            PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
            ElementState::Pressed,
            false,
            Some("w")
        ),
        None
    );
    assert!(app.keys.contains(&KeyCode::KeyW));
    app.focused = false;
    app.occluded = true;
    assert_eq!(
        key(&mut app, KeyCode::KeyW, ElementState::Released, false, None),
        None
    );
    assert!(app.keys.is_empty());
    assert_eq!(
        key(&mut app, KeyCode::KeyW, ElementState::Pressed, false, None),
        None
    );
    app.focused = true;
    assert_eq!(
        key(&mut app, KeyCode::KeyW, ElementState::Pressed, false, None),
        None
    );
    assert!(app.keys.is_empty());
}

#[test]
fn docked_repeats_allow_navigation_only_and_never_latch_flight_keys() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    assert!(app.open_menu_key(KeyCode::Digit3));
    paint(&mut app);
    let before = ok(app.game.world.save_bytes());
    for code in [
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Backspace,
    ] {
        assert_eq!(
            key(&mut app, code, ElementState::Pressed, true, None),
            Some(code)
        );
    }
    for code in [KeyCode::KeyG, KeyCode::Enter, KeyCode::KeyS, KeyCode::KeyZ] {
        assert_eq!(key(&mut app, code, ElementState::Pressed, true, None), None);
    }
    assert_eq!(
        key(&mut app, KeyCode::KeyG, ElementState::Pressed, false, None),
        Some(KeyCode::KeyG)
    );
    assert!(app.keys.is_empty());
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn presented_search_consumes_printable_repeated_text_before_key_dispatch() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    assert!(app.open_menu_key(KeyCode::Digit3));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Search));
    paint(&mut app);
    assert!(app.docked.as_ref().is_some_and(|menu| menu.search_active()));
    let before = ok(app.game.world.save_bytes());
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyP,
            ElementState::Pressed,
            false,
            Some("P")
        ),
        None
    );
    let labels = paint(&mut app);
    assert!(labels.iter().any(|s| s == "> P"));
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyE,
            ElementState::Pressed,
            true,
            Some("e")
        ),
        None
    );
    let labels = paint(&mut app);
    assert!(labels.iter().any(|s| s == "> Pe"));
    assert_eq!(
        key(
            &mut app,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            Some("\r")
        ),
        Some(KeyCode::Enter)
    );
    assert!(app.keys.is_empty());
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn focus_and_occlusion_resets_clear_held_actions_and_preserve_pause_and_clock_rules() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    assert_eq!(
        key(&mut app, KeyCode::KeyZ, ElementState::Pressed, false, None),
        Some(KeyCode::KeyZ)
    );
    assert_eq!(app.advance_frame(true, 1), FrameAdvance::Continue(None));
    assert!(app.pulse.is_some());
    app.dragging = true;
    assert_eq!(app.clock.ticks(1.0 / 120.0, true), 0);
    let tick = app.game.world.snapshot().tick;
    app.focus_changed(false);
    assert!(app.keys.is_empty());
    assert!(!app.dragging);
    assert!(app.pulse.is_none());
    assert!(
        app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    assert_eq!(app.game.world.snapshot().tick, tick);
    assert_eq!(app.clock.ticks(600.0, true), 0);
    assert_eq!(app.clock.ticks(1.0 / 60.0, true), 1);
    app.focus_changed(true);
    assert!(
        !app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    app.occlusion_changed(true);
    assert!(
        app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    app.paused = true;
    app.occlusion_changed(false);
    assert!(
        app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    app.paused = false;
    app.focus_changed(true);
    assert!(
        !app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
}

#[test]
fn focus_loss_discards_presented_search_authority_without_changing_wallet_or_fit() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    assert!(app.open_menu_key(KeyCode::Digit3));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Search));
    paint(&mut app);
    assert!(app.docked.as_ref().is_some_and(|menu| menu.search_active()));
    let credits = app.game.world.credits_tenths();
    let modules = app.game.world.modular_equipment_snapshot();
    app.focus_changed(false);
    assert!(!app.docked.as_ref().is_some_and(|menu| menu.search_active()));
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyG,
            ElementState::Pressed,
            false,
            Some("g")
        ),
        None
    );
    assert_eq!(app.game.world.credits_tenths(), credits);
    assert_eq!(app.game.world.modular_equipment_snapshot(), modules);
}

#[test]
fn flight_feedback_expires_once_at_its_deadline_and_repeated_input_renews_it() {
    let mut notice = super::Notice::default();
    notice.set("Entry refused".into());
    let first = notice.expires.unwrap_or_else(|| panic!("notice deadline"));
    assert!(!notice.expire(first - std::time::Duration::from_millis(1)));
    notice.set("Entry refused".into());
    let renewed = notice.expires.unwrap_or_else(|| panic!("renewed deadline"));
    assert!(renewed >= first);
    assert_eq!(notice.text.as_deref(), Some("Entry refused"));
    assert!(notice.expire(renewed));
    assert!(notice.text.is_none());
    assert!(!notice.expire(renewed));
}

fn startup(directory: &TestDirectory) -> App {
    ok(App::from_launch(super::mule_validation::Launch::Profile(
        directory.0.clone(),
    )))
}

fn commander_labels(app: &mut App) -> Vec<String> {
    ok(
        app.prepare_presentation(app.simulation_active(), None, 0.0, |_| {
            Some([1280.0, 720.0])
        }),
    )
    .docked_frame
    .unwrap_or_else(|| panic!("missing Commander frame"))
    .labels
    .into_iter()
    .map(|label| label.text)
    .collect()
}

// Keep the real paused berth and all other save fields. Set the review epoch one
// below its limit after startup so a resume alone fits but resume plus launch refuses.
fn near_exhausted_paused_dock_save() -> Vec<u8> {
    let mut world = ok(World::new_commander(98013));
    ok(world.request_pause(true, world.snapshot().tick));
    let before = ok(world.save_bytes());
    ok(world.request_pause(true, world.snapshot().tick));
    let mut bytes = ok(world.save_bytes());
    let body_len = bytes.len() - size_of::<u64>();
    let mut changed = before[..body_len]
        .iter()
        .zip(&bytes[..body_len])
        .enumerate()
        .filter_map(|(index, (old, new))| (old != new).then_some(index));
    let epoch = changed
        .next()
        .unwrap_or_else(|| panic!("missing pause epoch"));
    assert_eq!(changed.next(), None);
    assert_eq!(&bytes[epoch..epoch + 8], &3_u64.to_le_bytes());
    bytes[epoch..epoch + 8].copy_from_slice(&(u64::MAX - 2).to_le_bytes());
    let checksum = bytes[..body_len]
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
    bytes[body_len..].copy_from_slice(&checksum.to_le_bytes());
    bytes
}

#[test]
fn refused_commander_launch_keeps_real_docked_pause_through_immediate_save() {
    let directory = TestDirectory::new();
    let path = directory.0.join("commander.meridian");
    let opening_save = near_exhausted_paused_dock_save();
    ok(std::fs::write(&path, &opening_save));
    let mut app = startup(&directory);
    assert!(app.commander_open && app.paused && app.has_berth());
    let berth = app.game.world.current_dock_context();
    let snapshot = app.game.world.snapshot();
    let paused_before_launch = ok(app.game.world.save_bytes());

    // The genuine World check reaches launch preparation and refuses the exhausted sequence.
    assert!(app.commander_key(KeyCode::KeyL));
    let refusal = StepError::TickOverflow.to_string();
    assert_eq!(app.notice.text.as_deref(), Some(refusal.as_str()));
    assert!(app.commander_open && app.paused && !app.simulation_active());
    assert_eq!(app.game.world.current_dock_context(), berth);
    assert_eq!(app.game.world.snapshot(), snapshot);
    assert_eq!(ok(app.game.world.save_bytes()), paused_before_launch);
    assert_eq!(ok(std::fs::read(&path)), opening_save);

    app.modifiers = winit::keyboard::ModifiersState::CONTROL;
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyS,
            ElementState::Pressed,
            false,
            Some("s")
        ),
        None
    );
    let saved = ok(std::fs::read(&path));
    assert_eq!(saved, paused_before_launch);
    let continued = ok(World::from_save_bytes(&saved));
    assert!(
        continued
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    assert_eq!(continued.snapshot(), snapshot);
    assert_eq!(continued.current_dock_context(), berth);
}

#[test]
fn accepted_commander_launch_resumes_paused_world_and_saves_the_departure() {
    let directory = TestDirectory::new();
    let path = directory.0.join("commander.meridian");
    let mut world = ok(World::new_commander(98014));
    ok(world.request_pause(true, world.snapshot().tick));
    ok(std::fs::write(&path, ok(world.save_bytes())));
    let mut app = startup(&directory);
    assert!(app.commander_open && app.paused && app.has_berth());
    let tick = app.game.world.snapshot().tick;
    assert_eq!(app.game.world.request_launch(tick), Err(StepError::Paused));

    assert!(app.commander_key(KeyCode::KeyL));
    assert!(!app.commander_open && !app.paused && app.simulation_active());
    let snapshot = app.game.world.snapshot();
    assert_eq!(snapshot.mode, FlightMode::Launching);
    assert_eq!(snapshot.tick, tick);
    assert_eq!(app.game.world.current_dock_context(), None);
    assert!(
        app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| !mission.paused)
    );

    app.save_profile();
    let continued = ok(World::from_save_bytes(&ok(std::fs::read(&path))));
    assert_eq!(continued.snapshot(), snapshot);
    assert!(
        continued
            .mission_snapshot()
            .is_some_and(|mission| !mission.paused)
    );
}

fn docked_exterior(directory: &TestDirectory) -> App {
    let mut app = startup(directory);
    assert!(app.commander_key(KeyCode::Digit2));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Back));
    assert!(app.has_berth() && !app.commander_open && !app.menu_active());
    app
}

#[test]
fn mining_cue_keeps_flight_lesson_guidance_and_remains_in_status() {
    use crate::hud::cockpit::notice::Placement;

    let directory = TestDirectory::new();
    let mut app = docked_exterior(&directory);
    let menu = app
        .docked
        .as_mut()
        .unwrap_or_else(|| panic!("station menu"));
    ok(menu.open(&app.game.world, ui::Screen::System));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::NextBody));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::BodyRoute));
    paint(&mut app);
    app.menu_input(ui::Input::Key(ui::Key::Back));
    assert!(!app.menu_active());
    launched(&mut app);
    app.notice = Default::default();
    let cue = app
        .active_mining_cue()
        .unwrap_or_else(|| panic!("local cue"));
    let cockpit = ok(app.prepare_presentation(true, None, 0.0, |_| None));
    assert_eq!(cockpit.hud_lines.as_slice(), std::slice::from_ref(&cue));

    app.notice_placement = Placement::StatusOnly;
    ok(app
        .game
        .command(crate::session::Action::FlightLessonDetails));
    let lesson = crate::flight_lesson::line(&app.game.world);
    let panel = ok(app.prepare_presentation(true, None, 0.0, |_| None));
    assert!(panel.hud_lines.contains(&lesson));
    assert!(
        !panel
            .hud_lines
            .iter()
            .any(|line| line.contains(cue.as_str()))
    );
    assert!(
        app.flight_status_panel()
            .lines
            .iter()
            .any(|line| line.contains("Mining cue:"))
    );
}

#[test]
fn ordinary_docked_exterior_clears_timed_feedback_above_the_instruments() {
    let directory = TestDirectory::new();
    let mut app = docked_exterior(&directory);
    let idle = ok(app.prepare_presentation(true, None, 0.0, |_| None));
    assert!(idle.hud_lines.is_empty());
    assert!(idle.docked_frame.is_none());
    assert!(app.timed_hud_notices());

    app.game_key(KeyCode::KeyT);
    let deadline = app
        .notice
        .expires
        .unwrap_or_else(|| panic!("notice deadline"));
    let feedback = ok(app.prepare_presentation(true, None, 0.0, |_| None));
    assert_eq!(feedback.hud_lines.len(), 1);
    assert!(feedback.hud_lines[0].starts_with("Speaking with"));
    assert!(feedback.hud_lines[0].contains("R reviews freight terms"));
    assert!(!app.expire_hud_notice(deadline - std::time::Duration::from_millis(1)));

    app.paused = true;
    app.reset_input();
    assert!(!app.simulation_active());
    let before_expiry = ok(app.game.world.save_bytes());
    assert!(app.expire_hud_notice(deadline));
    let expired = ok(app.prepare_presentation(false, None, 0.0, |_| None));
    assert!(expired.hud_lines.is_empty());
    assert!(expired.docked_frame.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before_expiry);

    let cockpit = ok(crate::hud::cockpit::Cockpit::capture(
        &app.game.world,
        app.game.world.snapshot(),
    ));
    let draw = |lines: &[String]| {
        let mut vertices = Vec::new();
        crate::hud::vertices_with_cockpit(lines, 1280, 720, Some(&cockpit), &mut vertices);
        vertices.len()
    };
    assert!(draw(&expired.hud_lines) > 0);
    assert!(draw(&feedback.hud_lines) > draw(&expired.hud_lines));

    assert_eq!(
        key(&mut app, KeyCode::KeyH, ElementState::Pressed, false, None),
        None
    );
    let help = app
        .help
        .as_ref()
        .unwrap_or_else(|| panic!("missing docked Help"));
    let controls = help.lines.join(" ");
    for control in [
        "Shift+5 Close practice",
        "Shift+4 Reception",
        "Shift+3 Practice review",
        "L Launch",
    ] {
        assert!(controls.contains(control), "{control}: {controls}");
    }
    assert_eq!(ok(app.game.world.save_bytes()), before_expiry);
}

#[test]
fn docked_freight_review_stays_accessible_after_feedback_expires_and_help_closes() {
    let directory = TestDirectory::new();
    let mut app = docked_exterior(&directory);
    app.game_key(KeyCode::KeyT);
    app.game_key(KeyCode::KeyR);
    let deadline = app
        .notice
        .expires
        .unwrap_or_else(|| panic!("notice deadline"));
    assert!(app.expire_hud_notice(deadline));
    let review = ok(app.prepare_presentation(true, None, 0.0, |_| None));
    let content = review.hud_lines.join(" ");
    assert!(content.contains("730 CR ON COMPLETION | ENTER ACCEPTS | B CANCELS"));
    assert!(content.contains(meridian_core::freight::g02::presentation::OFFER_BRIEFING));
    assert_eq!(
        app.game
            .world
            .mission_snapshot()
            .map(|m| m.freight.held_tonnes),
        Some(0)
    );

    assert_eq!(
        key(&mut app, KeyCode::KeyH, ElementState::Pressed, false, None),
        None
    );
    let help = app
        .help
        .as_ref()
        .unwrap_or_else(|| panic!("missing review help"));
    let controls = help.lines.join(" ");
    assert!(help.title.contains("Freight review"));
    for control in [
        "0 Commander",
        "1 Galaxy",
        "4 Market",
        "5 Equipment",
        "B cancels",
    ] {
        assert!(controls.contains(control), "{control}: {controls}");
    }
    assert_eq!(
        key(&mut app, KeyCode::Enter, ElementState::Pressed, false, None),
        None
    );
    assert_eq!(
        app.game
            .world
            .mission_snapshot()
            .map(|m| m.freight.held_tonnes),
        Some(0)
    );
    assert_eq!(
        key(
            &mut app,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            None
        ),
        None
    );
    assert!(app.help.is_none());
    assert_eq!(
        ok(app.prepare_presentation(true, None, 0.0, |_| None)).hud_lines,
        review.hud_lines
    );
    assert_eq!(
        key(&mut app, KeyCode::Enter, ElementState::Pressed, false, None),
        Some(KeyCode::Enter)
    );
    app.game_key(KeyCode::Enter);
    assert_eq!(
        app.game
            .world
            .mission_snapshot()
            .map(|m| m.freight.held_tonnes),
        Some(8)
    );
    assert!(app.game.session.help_review().is_none());
}

#[test]
fn cold_renas_commander_opens_mission_details_and_preserves_the_lesson_review() {
    use crate::session::Action;
    let directory = TestDirectory::new();
    {
        let mut app = app(&directory);
        for action in [Action::Contact, Action::Review, Action::Confirm] {
            ok(app.game.command(action));
        }
        crate::profile::tests::travel(&mut app.game);
        for action in [Action::Contact, Action::ReviewAll, Action::Confirm] {
            ok(app.game.command(action));
        }
        let tick = app.game.world.snapshot().tick;
        ok(app.game.world.request_pause(true, tick));
        ok(app.game.prepare_quit());
    }
    let mut app = startup(&directory);
    let before = ok(app.game.world.save_bytes());
    let path = directory.0.join("commander.meridian");
    let disk = ok(std::fs::read(&path));
    assert!(app.commander_open && app.has_berth());
    assert!(
        commander_labels(&mut app)
            .iter()
            .any(|line| line.contains("I Mission details"))
    );
    assert!(app.commander_key(KeyCode::KeyI));
    assert!(!app.commander_open && !app.menu_active());
    assert!(
        app.game
            .lines(true, None)
            .iter()
            .any(|line| line.contains("P RESUMES"))
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(ok(std::fs::read(&path)), disk);
    app.paused = false;
    app.reset_input();
    assert!(
        !ok(app
            .game
            .world
            .mission_snapshot()
            .ok_or("Missing mission state"))
        .paused
    );
    let before = ok(app.game.world.save_bytes());
    app.game_key(KeyCode::KeyI);
    assert!(
        app.game
            .lines(true, None)
            .iter()
            .any(|line| line.contains("R REVIEWS OPTIONAL FLIGHT PRACTICE"))
    );
    app.game_key(KeyCode::KeyR);
    assert_eq!(app.game.session.help_review(), Some("Flight lesson review"));
    assert!(app.open_menu_key(KeyCode::Digit4));
    assert!(!app.menu_active());
    app.game_key(KeyCode::KeyR);
    app.show_station_commander();
    assert!(!app.commander_open);
    assert_eq!(app.game.session.help_review(), Some("Flight lesson review"));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(ok(std::fs::read(path)), disk);
    app.game_key(KeyCode::KeyB);
    assert!(app.game.session.help_review().is_none());
}

#[test]
fn ordinary_start_opens_fresh_commander_with_live_station_bindings_and_without_a_save() {
    let directory = TestDirectory::new();
    let path = directory.0.join("commander.meridian");
    let mut app = startup(&directory);
    assert!(app.commander_open && app.has_berth() && !app.simulation_active());
    let labels = commander_labels(&mut app);
    assert_eq!(labels[0], "COMMANDER DETAILS");
    for value in [
        "Commander ID",
        "SH025",
        "Avenor",
        "720.0 CR",
        "5 Equipment",
        "L Launch",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(value)),
            "{value}: {labels:?}"
        );
    }
    assert!(!path.exists());

    assert_eq!(
        key(&mut app, KeyCode::KeyH, ElementState::Pressed, false, None),
        None
    );
    assert_eq!(
        app.help.as_ref().map(|panel| panel.title.as_str()),
        Some("Commander details")
    );
    assert_eq!(
        key(&mut app, KeyCode::KeyL, ElementState::Pressed, false, None),
        None
    );
    assert_eq!(
        key(
            &mut app,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            None
        ),
        None
    );
    assert!(app.commander_open && app.has_berth());

    for (code, screen) in [
        (KeyCode::Digit1, ui::Screen::Galaxy),
        (KeyCode::Digit2, ui::Screen::System),
        (KeyCode::Digit3, ui::Screen::Showroom),
        (KeyCode::Digit4, ui::Screen::Trading),
        (KeyCode::Digit5, ui::Screen::Equipment),
    ] {
        assert!(app.commander_key(code));
        assert!(app.menu_active());
        assert_eq!(app.docked.as_ref().map(|menu| menu.screen()), Some(screen));
        app.show_station_commander();
        assert!(app.commander_open && !app.menu_active() && !app.simulation_active());
    }
    assert!(!path.exists());
    assert!(app.commander_key(KeyCode::KeyL));
    assert!(!app.commander_open);
    assert_eq!(app.game.world.snapshot().mode, FlightMode::Launching);
    assert!(app.simulation_active());
    assert!(!path.exists());
}

#[test]
fn ordinary_cold_airborne_save_is_held_at_exact_snapshot_until_explicit_resume() {
    let directory = TestDirectory::new();
    let path = directory.0.join("commander.meridian");
    let expected = {
        let mut app = app(&directory);
        launched(&mut app);
        let snapshot = app.game.world.snapshot();
        ok(app.game.world.request_pause(true, snapshot.tick));
        ok(app.game.save());
        snapshot
    };
    let bytes = ok(std::fs::read(&path));
    let mut app = startup(&directory);
    assert!(app.commander_open && app.game.playing() && !app.has_berth());
    assert_eq!(app.game.world.snapshot(), expected);
    let labels = commander_labels(&mut app);
    assert!(
        labels
            .iter()
            .any(|label| label.contains("Enter Resume flight"))
    );
    assert!(!labels.iter().any(|label| label.contains("Market")));
    app.focus_changed(false);
    app.focus_changed(true);
    app.occlusion_changed(true);
    app.occlusion_changed(false);
    for blocked in [
        KeyCode::Digit2,
        KeyCode::Digit4,
        KeyCode::KeyL,
        KeyCode::KeyW,
    ] {
        assert!(app.commander_key(blocked));
    }
    assert_eq!(
        key(&mut app, KeyCode::Enter, ElementState::Pressed, true, None),
        None
    );
    assert!(!app.simulation_active());
    assert!(
        app.game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused)
    );
    assert_eq!(app.game.world.snapshot(), expected);
    assert_eq!(ok(std::fs::read(&path)), bytes);

    assert!(app.commander_key(KeyCode::Enter));
    assert!(!app.commander_open && app.simulation_active());
    assert_eq!(app.game.world.snapshot(), expected);
    assert_eq!(
        app.advance_frame(app.simulation_active(), 1),
        FrameAdvance::Continue(None)
    );
    assert_eq!(app.game.world.snapshot().tick, expected.tick + 1);
    assert_eq!(ok(std::fs::read(&path)), bytes);
}

#[test]
fn corrupt_and_unsupported_startup_keep_the_slot_until_confirmed_replacement_is_saved() {
    let samples: [&[u8]; 2] = [
        b"damaged commander",
        include_bytes!("../../../meridian-core/tests/fixtures/pr44-v16-m02-purchases.bin"),
    ];
    for bytes in samples {
        let directory = TestDirectory::new();
        let path = directory.0.join("commander.meridian");
        ok(std::fs::write(&path, bytes));
        let mut app = startup(&directory);
        assert!(app.commander_open && !app.game.playing() && !app.has_berth());
        assert!(
            commander_labels(&mut app)
                .iter()
                .any(|line| line.contains("startup refused"))
        );
        assert!(app.commander_key(KeyCode::Digit2));
        assert!(!app.commander_key(KeyCode::KeyC));
        app.load_profile();
        assert!(
            app.notice
                .text
                .as_deref()
                .is_some_and(|notice| notice.contains("Continue refused"))
        );
        ok(app.game.prepare_quit());
        assert_eq!(ok(std::fs::read(&path)), bytes);

        assert!(!ok(app.game.new_commander(98012)));
        assert_eq!(
            key(&mut app, KeyCode::KeyN, ElementState::Pressed, true, None),
            None
        );
        assert!(!app.game.playing());
        assert!(ok(app.game.new_commander(98012)));
        app.sync_profile_controls();
        assert!(app.commander_open && app.has_berth());
        assert_eq!(ok(std::fs::read(&path)), bytes);
        ok(app.game.save());
        assert_ne!(ok(std::fs::read(&path)), bytes);
    }
}

#[test]
fn normal_flight_opens_unwritten_route_clue_journal_without_advancing_or_jumping() {
    use winit::keyboard::ModifiersState;

    let directory = TestDirectory::new();
    let mut app = app(&directory);
    launched(&mut app);
    let before = ok(app.game.world.save_bytes());
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyJ,
            ElementState::Pressed,
            false,
            Some("j")
        ),
        Some(KeyCode::KeyJ)
    );
    assert!(app.help.is_none());
    app.modifiers = ModifiersState::SHIFT;
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyJ,
            ElementState::Pressed,
            false,
            Some("J")
        ),
        None,
    );
    let panel = app
        .help
        .as_ref()
        .unwrap_or_else(|| panic!("missing clue journal"));
    assert_eq!(panel.title, "The Unwritten Route - Clue Journal");
    assert_eq!(panel.lines[0], "0 of 64 distinct source clues collected");
    assert!(
        panel
            .lines
            .iter()
            .all(|line| !line.contains("PLUGH") && !line.contains("Corur"))
    );
    assert!(app.modal_open());
    assert!(matches!(
        app.advance_frame(true, 6),
        FrameAdvance::Continue(None)
    ));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyJ,
            ElementState::Pressed,
            true,
            Some("J")
        ),
        None,
    );
    assert!(app.help.is_some());
    assert_eq!(
        key(
            &mut app,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            None
        ),
        None,
    );
    assert!(app.help.is_none());
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn shift_j_shows_the_actual_earned_cabin_journey_after_cold_profile_continue() {
    use crate::session::Action;
    use meridian_core::{
        CabinGrade, ModuleAction, ModuleKind, PassengerAction, XyzzyAction, navigation::SystemId,
    };
    use winit::keyboard::ModifiersState;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    // Explicit preview test cash only; the following two cabins are actual paid items.
    // The core G04 regression independently uses ordinarily earned funds.
    ok(app.game.xyzzy(XyzzyAction::Enter));
    for _ in 0..2 {
        ok(app.game.command(Action::Module(ModuleAction::Purchase {
            kind: ModuleKind::Cabin(CabinGrade::Economy),
        })));
    }
    for action in [PassengerAction::RequestReplies, PassengerAction::Board] {
        ok(app
            .game
            .command(Action::Module(ModuleAction::Passenger(action))));
    }
    assert!(
        app.game
            .world
            .unwritten_route_clue_progress()
            .is_some_and(|progress| progress.earned.is_empty())
    );
    let world = &mut app.game.world;
    ok(world.request_launch(world.snapshot().tick));
    ok(world.step(FlightInput::default()));
    ok(world.request_jump(SystemId::RENAS, world.snapshot().tick));
    let remaining = world
        .snapshot()
        .navigation
        .and_then(|navigation| navigation.travel)
        .unwrap_or_else(|| panic!("actual jump"))
        .remaining_ticks;
    for _ in 0..remaining {
        ok(world.step(FlightInput::default()));
    }
    for _ in 0..9000 {
        let snapshot = world.snapshot();
        if snapshot.mode == FlightMode::Docked {
            break;
        }
        let speed = if snapshot.position[2] > 2500.0 {
            34.3
        } else {
            4.0
        };
        ok(world.step(FlightInput {
            throttle: ((speed - snapshot.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
            ..FlightInput::default()
        }));
        assert_eq!(world.snapshot().motion_refusal, None);
    }
    assert_eq!(
        world.current_dock_context().map(|dock| dock.system()),
        Some(SystemId::RENAS)
    );
    ok(app.game.command(Action::Module(ModuleAction::Passenger(
        PassengerAction::Receive,
    ))));
    ok(app.game.save());
    drop(app);
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let mut app = App::with_profile(profile);
    let before = ok(app.game.world.save_bytes());
    app.modifiers = ModifiersState::SHIFT;
    assert_eq!(
        key(
            &mut app,
            KeyCode::KeyJ,
            ElementState::Pressed,
            false,
            Some("J")
        ),
        None
    );
    let panel = app
        .help
        .as_ref()
        .unwrap_or_else(|| panic!("actual clue journal"));
    assert_eq!(panel.title, "The Unwritten Route - Clue Journal");
    assert_eq!(panel.lines[0], "1 of 64 distinct source clues collected");
    assert!(
        panel
            .lines
            .iter()
            .any(|line| line == "cabin journey family trace")
    );
    assert_eq!(ok(app.game.world.save_bytes()), before);
}

#[test]
fn c01_charter_journal_and_station_desk_share_review_and_cold_mandate() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let before = ok(app.game.world.save_bytes());
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert!(app.route_help(KeyCode::KeyJ, false, None));
    assert!(app.route_help(KeyCode::KeyI, false, None));
    assert!(app.charter_review.is_some());
    assert!(app.route_help(KeyCode::Escape, false, None));
    assert_eq!(ok(app.game.world.save_bytes()), before);
    assert!(app.route_help(KeyCode::KeyI, false, None));
    assert!(app.charter_review.is_some());
    assert!(app.route_help(KeyCode::Escape, false, None));
    assert!(app.open_menu_key(KeyCode::Digit4));
    assert!(app.route_help(KeyCode::KeyI, false, None));
    assert!(app.charter_review.is_some());
    assert!(app.route_help(KeyCode::Enter, false, None));
    let mandate = app.game.world.charter_mandate();
    assert!(mandate.is_some());
    drop(app);
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert_eq!(mandate, reopened.world.charter_mandate());
    let (review, panel) = reopened.charter_review_panel();
    assert!(review.is_none());
    assert!(panel.lines.iter().any(|line| line.contains("G01-S007")));
    assert_eq!(
        reopened
            .world
            .unwritten_route_clue_progress()
            .map(|p| p.earned.len()),
        Some(0)
    );
}

mod charter_journey;

#[test]
fn cold_cedamar_commander_reviews_backs_out_and_settles_the_earned_offer() {
    let arrival =
        include_bytes!("../../../../integration/g13-mutual-contribution/cedamar-arrival.meridian");
    for (action, count, cost) in [(KeyCode::Enter, 1, 5000), (KeyCode::KeyX, 0, 0)] {
        let directory = TestDirectory::new();
        let slot = directory.0.join("commander.meridian");
        ok(std::fs::write(&slot, arrival));
        let mut profile = open(&directory.0);
        ok(profile.continue_saved());
        let cash = profile
            .world
            .credits_tenths()
            .unwrap_or_else(|| panic!("commander account required"));
        let mut app = App::with_profile(profile);
        app.show_station_commander();
        assert!(app.commander_key(KeyCode::KeyR));
        let frame = ok(app.docked_frame(10.0, |_| Some([640., 480.])))
            .unwrap_or_else(|| panic!("Commander review required"));
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "Donate 500 CR from your wallet.")
        );
        assert!(app.commander_key(KeyCode::KeyB));
        assert!(app.contribution_review.is_none());
        assert_eq!(ok(std::fs::read(&slot)), arrival.as_slice());
        assert!(app.commander_key(KeyCode::KeyR));
        assert!(app.commander_key(action));
        drop(app);
        let mut reopened = open(&directory.0);
        ok(reopened.continue_saved());
        assert_eq!(reopened.world.mutual_contribution_count(), count);
        assert_eq!(reopened.world.credits_tenths(), Some(cash - cost));
        assert!(reopened.world.review_mutual_contribution().is_none());
    }
}

#[test]
fn glass_meridian_venn_commander_keys_review_back_confirm_and_continue() {
    let directory = TestDirectory::new();
    let slot = directory.0.join("commander.meridian");
    let eligible =
        include_bytes!("../../../meridian-core/tests/fixtures/glass-meridian-eligible-v17.bin");
    ok(std::fs::write(&slot, eligible));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let mut app = App::with_profile(profile);
    app.commander_open = true;
    assert!(app.commander_key(KeyCode::KeyV));
    let viewport = ui::Viewport::new(800.0, 600.0).unwrap_or_else(|| panic!("viewport"));
    assert!(app.venn_review.is_some());
    let terms = ui::commander_frame(
        &app.game,
        viewport,
        None,
        ui::CommanderDesk::Venn,
        None,
        None,
        None,
    );
    assert!(
        terms
            .labels
            .iter()
            .any(|line| line.text.contains("Captain Elara Venn"))
    );
    assert!(
        terms
            .labels
            .iter()
            .any(|line| line.text.contains("4,800 CR"))
    );
    assert!(app.commander_key(KeyCode::KeyB));
    assert!(app.venn_review.is_none());
    assert_eq!(ok(std::fs::read(&slot)), eligible);
    assert!(app.commander_key(KeyCode::KeyV));
    app.focused = false;
    app.reset_input();
    assert!(app.venn_review.is_none());
    assert_eq!(ok(std::fs::read(&slot)), eligible);
    app.focused = true;
    assert!(app.commander_key(KeyCode::KeyV));
    assert!(app.commander_key(KeyCode::Enter));
    assert!(app.game.world.glass_meridian_accepted());
    drop(app);
    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert!(reopened.world.glass_meridian_accepted());
    assert!(reopened.review_venn().is_err());
    assert_eq!(reopened.world.credits_tenths(), Some(13_639));
    let charter = ok(reopened.world.review_charter_inquiry());
    ok(reopened.confirm_charter(charter));
    let mandate = reopened.world.charter_mandate();
    assert!(mandate.is_some());
    drop(reopened);

    let mut reopened = open(&directory.0);
    ok(reopened.continue_saved());
    assert!(reopened.world.glass_meridian_accepted());
    assert_eq!(reopened.world.charter_mandate(), mandate);
    assert_eq!(reopened.world.credits_tenths(), Some(13_639));
}

#[test]
fn avenor_defensive_consent_cancel_and_close_use_normal_station_keys_and_storage() {
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    let path = directory.0.join("commander.meridian");
    ok(app.game.save());
    let opening = ok(std::fs::read(&path));
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert!(app.route_training_shortcut(KeyCode::Digit6, false));
    assert_eq!(
        app.game
            .session
            .pending_defensive
            .map(|review| review.action()),
        Some(meridian_core::DefensiveAction::Accept)
    );
    app.game_key(KeyCode::KeyB);
    assert_eq!(ok(std::fs::read(&path)), opening);
    assert_eq!(app.game.world.defensive_snapshot().attempts, 0);
    assert!(app.route_training_shortcut(KeyCode::Digit6, false));
    let previous = directory.0.join("previous-slot");
    ok(std::fs::rename(&path, &previous));
    ok(std::fs::create_dir(&path));
    app.game_key(KeyCode::Enter);
    assert_eq!(app.game.world.defensive_snapshot().attempts, 0);
    assert_eq!(ok(std::fs::read(&previous)), opening);
    ok(std::fs::remove_dir(&path));
    ok(std::fs::rename(&previous, &path));
    assert!(app.route_training_shortcut(KeyCode::Digit6, false));
    app.game_key(KeyCode::Enter);
    assert!(app.game.world.defensive_snapshot().active);
    let accepted = app.game.world.defensive_snapshot();
    drop(app);
    let mut restored = open(&directory.0);
    ok(restored.continue_saved());
    assert_eq!(restored.world.defensive_snapshot(), accepted);
    let mut app = App::with_profile(restored);
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert!(app.route_training_shortcut(KeyCode::Digit7, false));
    app.game_key(KeyCode::Enter);
    assert_eq!(
        app.game.world.defensive_snapshot().last_outcome,
        Some(meridian_core::DefensiveOutcome::Abandoned)
    );
    assert!(app.route_training_shortcut(KeyCode::Digit8, false));
    assert!(
        app.game
            .lines(true, None)
            .iter()
            .any(|s| s.contains("DEFENSIVE FLIGHT"))
    );
}

#[test]
fn measured_extraction_desk_reviews_and_settles_actual_earned_property() {
    let permit = include_bytes!(
        "../../../../integration/g12-measured-extraction/avenor-before-permit.meridian"
    );
    let raw = include_bytes!(
        "../../../../integration/g12-measured-extraction/renas-before-grading.meridian"
    );
    for (bytes, titles) in [
        (permit.as_slice(), &["Measured extraction permit"][..]),
        (
            raw.as_slice(),
            &["Grade twelve measured fragments", "Deliver graded products"][..],
        ),
    ] {
        let directory = TestDirectory::new();
        let slot = directory.0.join("commander.meridian");
        ok(std::fs::write(&slot, bytes));
        let mut profile = open(&directory.0);
        ok(profile.continue_saved());
        let cash = profile.world.credits_tenths();
        for title in titles {
            let mut app = App::with_profile(profile);
            app.show_station_commander();
            let before = ok(std::fs::read(&slot));
            assert!(app.commander_key(KeyCode::KeyM));
            let frame = ok(app.docked_frame(10., |_| Some([640., 480.])))
                .unwrap_or_else(|| panic!("missing Commander desk"));
            assert!(frame.labels.iter().any(|label| label.text == *title));
            assert!(app.commander_key(KeyCode::KeyB));
            assert_eq!(ok(std::fs::read(&slot)), before);
            assert!(app.commander_key(KeyCode::KeyM));
            assert!(app.commander_key(KeyCode::Enter));
            drop(app);
            profile = open(&directory.0);
            ok(profile.continue_saved());
        }
        let reward = if titles.len() == 2 { 8900 } else { 0 };
        assert_eq!(profile.world.credits_tenths(), cash.map(|c| c + reward));
    }
}

#[test]
fn identified_salvage_commander_and_cockpit_use_the_earned_durable_profiles() {
    use meridian_core::{PellAction, PellBody, TargetIdentity, equipment::WorkTargetId};
    let desk = include_bytes!(
        "../../../../integration/g09-identified-salvage/avenor-before-permission.meridian"
    );
    let directory = TestDirectory::new();
    let slot = directory.0.join("commander.meridian");
    ok(std::fs::write(&slot, desk));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let mut app = App::with_profile(profile);
    app.show_station_commander();
    assert!(app.commander_key(KeyCode::KeyJ));
    let frame = ok(app.docked_frame(10., |_| Some([640., 480.])))
        .unwrap_or_else(|| panic!("Missing PELL review"));
    assert!(
        frame
            .labels
            .iter()
            .any(|s| s.text == "Identified salvage permission")
    );
    assert!(app.commander_key(KeyCode::KeyB));
    assert_eq!(ok(std::fs::read(&slot)), desk);
    assert!(app.commander_key(KeyCode::KeyJ));
    ok(app.game.world.step(meridian_core::FlightInput::default()));
    assert!(app.commander_key(KeyCode::Enter));
    assert_eq!(app.game.world.pell_custody(), Some([false, false]));
    let cash = app.game.world.credits_tenths();
    assert!(app.commander_key(KeyCode::KeyK));
    assert!(app.commander_key(KeyCode::Enter));
    assert!(app.game.world.review_pell(PellAction::Accept).is_none());
    assert_eq!(app.game.world.credits_tenths(), cash);
    assert!(!app.game.world.pell_clue());
    drop(app);
    let approach = include_bytes!(
        "../../../../integration/g09-identified-salvage/renas-regulator-approach.meridian"
    );
    ok(std::fs::write(&slot, approach));
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    let mut app = App::with_profile(profile);
    let world = &mut app.game.world;
    for _ in world.scanner_targets() {
        ok(world.cycle_scanner_target(world.snapshot().tick, [1280, 720]));
        if world.targeting_snapshot().is_some_and(|t|matches!(t.identity,TargetIdentity::Work(WorkTargetId::Pell(id)) if id.body==PellBody::Regulator)){break;}
    }
    if !world.pilot_operates_selected_tool() {
        ok(world.toggle_scanner_assistance());
    }
    assert!(app.use_manual_tool().is_some());
    drop(app);
    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    assert_eq!(profile.world.pell_custody(), Some([true, true]));
}

#[test]
fn external_isolation_commander_reviews_and_cockpit_meter_survive_cold_continue() {
    use meridian_core::{Feeder, IsolationAction, equipment::WorkTargetId};
    let directory = TestDirectory::new();
    let slot = directory.0.join("commander.meridian");
    let desk = include_bytes!(
        "../../../../integration/g11-external-isolation/avenor-before-loan.meridian"
    );
    ok(std::fs::write(&slot, desk));
    let mut p = open(&directory.0);
    ok(p.continue_saved());
    let mut app = App::with_profile(p);
    app.show_station_commander();
    assert!(app.commander_key(KeyCode::KeyV));
    assert!(app.isolation_review.is_none());
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    assert!(app.commander_key(KeyCode::KeyV));
    let frame = ok(app.docked_frame(10., |_| Some([640., 480.])))
        .unwrap_or_else(|| panic!("missing loan review"));
    assert!(
        frame
            .labels
            .iter()
            .any(|l| l.text.contains("isolation programmer"))
    );
    assert!(app.commander_key(KeyCode::KeyB));
    assert_eq!(ok(std::fs::read(&slot)), desk);
    assert!(app.commander_key(KeyCode::KeyV));
    assert!(app.commander_key(KeyCode::Enter));
    assert_eq!(app.game.world.isolation_cargo(), 1);
    assert!(app.commander_key(KeyCode::KeyY));
    assert!(app.commander_key(KeyCode::Enter));
    assert_eq!(app.game.world.isolation_cargo(), 0);
    assert!(!app.game.world.isolation_clue());
    drop(app);
    let approach = include_bytes!(
        "../../../../integration/g11-external-isolation/renas-primary-approach.meridian"
    );
    ok(std::fs::write(&slot, approach));
    let mut p = open(&directory.0);
    ok(p.continue_saved());
    let mut app = App::with_profile(p);
    for _ in app.game.world.scanner_targets() {
        app.game_key(KeyCode::Tab);
        if app
            .game
            .world
            .selected_work_target()
            .is_some_and(|t| matches!(t.id,WorkTargetId::Feeder(id) if id.role==Feeder::Primary))
        {
            break;
        }
    }
    assert!(
        app.game
            .world
            .selected_work_target()
            .is_some_and(|t| matches!(t.id,WorkTargetId::Feeder(id) if id.role==Feeder::Primary))
    );
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::Enter);
    for _ in 0..20 {
        ok(app.game.world.step(Default::default()));
    }
    app.game_key(KeyCode::KeyQ);
    for _ in 0..10 {
        ok(app.game.world.step(Default::default()));
    }
    assert_eq!(
        app.game
            .world
            .feeder_meter(Feeder::Primary)
            .map(|s| s.work_ticks),
        Some(20)
    );
    app.game_key(KeyCode::Enter);
    app.game_key(KeyCode::Enter);
    for _ in 20..1199 {
        ok(app.game.world.step(Default::default()));
    }
    let before_open = app.game.world.snapshot().tick;
    ok(app.step_emp_frame(Default::default(), 2));
    assert_eq!(app.game.world.snapshot().tick, before_open + 2);
    drop(app);
    let mut p = open(&directory.0);
    ok(p.continue_saved());
    assert_eq!(p.world.snapshot().tick, before_open + 1);
    let m = p
        .world
        .feeder_meter(Feeder::Primary)
        .unwrap_or_else(|| panic!("missing canonical feeder"));
    assert!(m.open && !m.verified);
    assert_eq!(m.verification_ticks, 0);
    assert!(p.world.review_isolation(IsolationAction::Return).is_none());
}

#[test]
fn survey_commander_reviews_and_publishes_the_earned_avenor_save() {
    let permission = include_bytes!(
        "../../../../integration/g10-consented-survey/avenor-before-permission.meridian"
    );
    let reception = include_bytes!(
        "../../../../integration/g10-consented-survey/avenor-three-readings.meridian"
    );
    for (bytes, title, increase) in [
        (permission.as_slice(), "Consent to orbital survey", 0),
        (reception.as_slice(), "Submit the orbital survey", 7300),
    ] {
        let directory = TestDirectory::new();
        let slot = directory.0.join("commander.meridian");
        ok(std::fs::write(&slot, bytes));
        let mut profile = open(&directory.0);
        ok(profile.continue_saved());
        let cash = profile
            .world
            .credits_tenths()
            .unwrap_or_else(|| panic!("earned account"));
        let mut app = App::with_profile(profile);
        app.show_station_commander();
        assert!(app.commander_key(KeyCode::KeyY));
        let frame = ok(app.docked_frame(10.0, |_| Some([640., 480.])))
            .unwrap_or_else(|| panic!("Commander screen"));
        assert!(frame.labels.iter().any(|label| label.text == title));
        assert!(app.survey_review.is_some());
        app.reset_input();
        assert!(app.survey_review.is_none());
        assert_eq!(ok(std::fs::read(&slot)), bytes);
        assert!(app.commander_key(KeyCode::KeyY));
        assert!(app.commander_key(KeyCode::KeyB));
        assert_eq!(ok(std::fs::read(&slot)), bytes);
        assert!(app.commander_key(KeyCode::KeyY));
        assert!(app.commander_key(KeyCode::Enter));
        drop(app);
        let mut reopened = open(&directory.0);
        ok(reopened.continue_saved());
        assert_eq!(reopened.world.credits_tenths(), Some(cash + increase));
        assert_eq!(
            reopened
                .world
                .review_consented_survey(meridian_core::SurveyAction::Cancel)
                .is_some(),
            increase == 0
        );
        assert_eq!(
            reopened
                .world
                .unwritten_route_clue_progress()
                .unwrap_or_else(|| panic!("clues"))
                .earned
                .iter()
                .filter(|clue| clue.clue_id == "consented-survey-family-trace")
                .count(),
            usize::from(increase != 0)
        );
    }
}

#[test]
fn expedition_desk_navigates_reviews_and_reopens_the_paid_drive() {
    use KeyCode::*;
    let directory = TestDirectory::new();
    let mut app = app(&directory);
    ok(app.game.xyzzy(meridian_core::XyzzyAction::Enter));
    launched(&mut app);
    app.paused = false;
    app.commander_open = false;
    let press = |a: &mut App, k| {
        assert_eq!(key(a, k, ElementState::Pressed, false, None), None);
    };
    press(&mut app, F6);
    assert!(
        app.expedition.as_ref().is_some_and(|d| d
            .panel()
            .lines
            .iter()
            .any(|l| l.contains("Navidor")))
    );
    press(&mut app, ArrowDown);
    press(&mut app, Enter);
    let w = &mut app.game.world;
    assert!(w.snapshot().navigation.is_some_and(|n| n.travel.is_some()));
    for _ in 0..12000 {
        let s = w.snapshot();
        if s.mode == FlightMode::Docked {
            break;
        }
        let goal = if s.position[2] > 2500. { 34.3 } else { 4. };
        ok(w.step(FlightInput {
            throttle: ((goal - s.speed) / (9.1 / 60.)).clamp(-1., 1.),
            ..FlightInput::default()
        }));
    }
    assert!(app.has_berth());
    app.show_station_commander();
    let before = ok(app.game.world.save_bytes());
    press(&mut app, F6);
    press(&mut app, Enter);
    press(&mut app, Escape);
    assert_eq!(before, ok(app.game.world.save_bytes()));
    press(&mut app, F6);
    press(&mut app, Enter);
    press(&mut app, Enter);
    assert!(app.game.world.galactic_drive_ready());
    let cash = app.game.world.credits_tenths();
    drop(app);
    let mut restored = open(&directory.0);
    ok(restored.continue_saved());
    assert!(restored.world.galactic_drive_ready());
    assert_eq!(restored.world.credits_tenths(), cash);
}
