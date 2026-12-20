//! Drive the charter desk keys with a fresh commander and ordinary public flight
//! controls. An explicitly selected empty directory can retain the earned saves
//! for a foreground desktop run. The test always performs the same journey.
use super::{App, FlightInput, KeyCode, TestDirectory, World, launched, ok, open};
use meridian_core::docking::Vec3;

fn press(app: &mut App, key: KeyCode) {
    assert!(app.route_help(key, false, None), "{key:?}");
}
fn desk(app: &mut App, key: KeyCode) {
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    press(app, KeyCode::KeyJ);
    press(app, key);
}
fn fly(world: &mut World, input: FlightInput) {
    ok(world.step(input));
}
fn hold(world: &mut World, ticks: usize) {
    for _ in 0..ticks {
        fly(world, FlightInput::default());
    }
}
fn stop(world: &mut World) {
    for _ in 0..500 {
        if world.snapshot().speed == 0.0 {
            return;
        }
        fly(
            world,
            FlightInput {
                brake: true,
                ..Default::default()
            },
        );
    }
    panic!("unable to stop");
}
fn aim(world: &mut World, ordinal: usize) -> f64 {
    let fixture = world
        .charter_apparatus()
        .unwrap_or_else(|| panic!("orbital site"));
    let frame = fixture.frame();
    let (x, y) = [(-300.0, 0.0), (0.0, 100.0), (300.0, 0.0)][ordinal];
    let d = frame.orientation.apply(Vec3::new(x, y, -1.0));
    let target = Vec3::new(
        frame.position.x + d.x,
        frame.position.y + d.y,
        frame.position.z + d.z,
    );
    for _ in 0..1200 {
        let pose = crate::mesh::player_pose(&world.snapshot());
        let local = pose.orientation.inverse_coordinates(Vec3::new(
            target.x - pose.position.x,
            target.y - pose.position.y,
            target.z - pose.position.z,
        ));
        let yaw = local.x.atan2(local.z) as f32;
        let pitch = local.y.atan2(local.x.hypot(local.z)) as f32;
        if yaw.abs().max(pitch.abs()) < 1e-5 {
            return local.dot(local).sqrt();
        }
        // A proportional input approaches the target using the ordinary hull rates.
        fly(
            world,
            FlightInput {
                yaw: (yaw * 50.0).clamp(-1.0, 1.0),
                pitch: (pitch * 50.0).clamp(-1.0, 1.0),
                ..Default::default()
            },
        );
    }
    panic!("could not aim at receiver {}", ordinal + 1);
}
fn checkpoint(app: &mut App, dir: &TestDirectory, export: Option<&std::path::Path>, name: &str) {
    ok(app.game.save());
    let bytes = ok(std::fs::read(dir.0.join("commander.meridian")));
    assert_eq!(
        ok(World::from_save_bytes(&bytes)).snapshot().position,
        app.game.world.snapshot().position
    );
    if let Some(export) = export {
        let mut file = ok(std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(export.join(name)));
        ok(std::io::Write::write_all(&mut file, &bytes));
        ok(file.sync_all());
    }
}
#[test]
fn c01_charter_player_desk_calibrates_audits_and_closes_once_after_real_return() {
    charter_journey(
        KeyCode::KeyI,
        "MERIDIAN_C01_ACCEPTANCE_DIR",
        "a curved trace repeats eight times",
        "meridian offset",
    );
}

#[test]
fn w06_convoy_watch_free_charter_closes_once_after_measured_physical_return() {
    charter_journey(
        KeyCode::KeyV,
        "MERIDIAN_W06_CHARTER_ACCEPTANCE_DIR",
        "inward-curved phase mark",
        "exchange service convoy watch",
    );
}

fn charter_journey(key: KeyCode, export_name: &str, clue_text: &str, journal_clue: &str) {
    let dir = TestDirectory::new();
    let export = std::env::var_os(export_name).map(std::path::PathBuf::from);
    if let Some(export) = &export {
        assert_eq!(
            ok(std::fs::read_dir(export)).count(),
            0,
            "use an empty acceptance directory"
        );
    }
    let mut game = open(&dir.0);
    ok(game.new_commander(936));
    let mut app = App::with_profile(game);
    if key == KeyCode::KeyV {
        desk(&mut app, KeyCode::KeyI);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Escape);
    }
    desk(&mut app, key);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Escape);
    checkpoint(&mut app, &dir, export.as_deref(), "01-issued.meridian");
    launched(&mut app);
    stop(&mut app.game.world);
    aim(&mut app.game.world, 0);
    for _ in 0..20000 {
        let r = aim(&mut app.game.world, 0);
        if r < 1000.0 {
            break;
        }
        let throttle = if app.game.world.snapshot().speed < 12.0 {
            1.0
        } else {
            0.0
        };
        fly(
            &mut app.game.world,
            FlightInput {
                throttle,
                ..Default::default()
            },
        );
    }
    stop(&mut app.game.world);
    for i in 0..3 {
        aim(&mut app.game.world, i);
        if i == 0 {
            checkpoint(&mut app, &dir, export.as_deref(), "02-aligned.meridian");
        }
        hold(&mut app.game.world, 720);
        assert_eq!(app.game.world.charter_measured_receivers(), i + 1);
    }
    checkpoint(&mut app, &dir, export.as_deref(), "03-measured.meridian");
    for i in [1, 2] {
        aim(&mut app.game.world, i);
        desk(&mut app, key);
        for _ in 0..i {
            press(&mut app, KeyCode::ArrowRight);
        }
        press(&mut app, KeyCode::Escape);
    }
    aim(&mut app.game.world, 0);
    hold(&mut app.game.world, 240);
    checkpoint(&mut app, &dir, export.as_deref(), "04-calibrated.meridian");
    desk(&mut app, key);
    press(&mut app, KeyCode::KeyT);
    press(&mut app, KeyCode::Escape);
    assert_eq!(app.game.world.charter_trial_progress(), Some(0));
    for i in 0..3 {
        aim(&mut app.game.world, i);
        hold(&mut app.game.world, 970);
    }
    assert!(
        app.game.world.charter_trial_certified(),
        "{:?}",
        app.game.world.charter_trial_message()
    );
    checkpoint(&mut app, &dir, export.as_deref(), "05-certified.meridian");
    ok(app.game.world.toggle_auto_docking());
    for _ in 0..60000 {
        if app.game.world.current_dock_context().is_some() {
            break;
        }
        fly(&mut app.game.world, FlightInput::default());
    }
    assert!(app.game.world.current_dock_context().is_some());
    checkpoint(&mut app, &dir, export.as_deref(), "06-returned.meridian");
    desk(&mut app, key);
    assert!(app.charter_reception.is_some());
    press(&mut app, KeyCode::Enter);
    assert!(app.game.world.charter_clue_receipt().is_none());
    assert!(app.charter_reception.as_ref().is_some_and(|r| r.closing()));
    checkpoint(&mut app, &dir, export.as_deref(), "07-audited.meridian");
    drop(app);
    let mut game = open(&dir.0);
    ok(game.continue_saved());
    let mut app = App::with_profile(game);
    desk(&mut app, key);
    press(&mut app, KeyCode::Enter);
    let panel = app.help.as_ref().unwrap_or_else(|| panic!("desk panel"));
    assert!(panel.lines.join(" ").contains(clue_text));
    assert!(
        panel
            .lines
            .iter()
            .all(|l| l.len() <= crate::help::MAX_COLUMNS)
    );
    assert!(app.charter_reception.is_none());
    checkpoint(&mut app, &dir, export.as_deref(), "08-closed.meridian");
    press(&mut app, KeyCode::Escape);
    press(&mut app, KeyCode::KeyJ);
    let journal = app.help.as_ref().unwrap_or_else(|| panic!("clue journal"));
    assert_eq!(journal.lines[0], "1 of 64 distinct source clues collected");
    assert!(journal.lines.iter().any(|line| line == journal_clue));
    if key == KeyCode::KeyV {
        use meridian_core::CharterSource::{ConvoyWatch, GlassMeridian};
        press(&mut app, KeyCode::Escape);
        desk(&mut app, KeyCode::KeyI);
        press(&mut app, KeyCode::Enter);
        drop(app);
        let mut restored = open(&dir.0);
        ok(restored.continue_saved());
        assert_eq!(
            restored.world.charter_mandate().map(|m| m.source()),
            Some(GlassMeridian)
        );
        assert_eq!(restored.world.charter_measured_receivers(), 0);
        assert_eq!(restored.world.earned_charter_clue(GlassMeridian), None);
        assert_eq!(
            restored.world.earned_charter_clue(ConvoyWatch),
            Some(ConvoyWatch.clue_receipt())
        );
        let mut app = App::with_profile(restored);
        desk(&mut app, key);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.game.world.charter_mandate().map(|m| m.source()),
            Some(ConvoyWatch)
        );
        assert!(app.game.world.review_charter_reception().is_err());
    }
}
