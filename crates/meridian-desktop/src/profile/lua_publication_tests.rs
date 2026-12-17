//! Profile publication tests for the retained original Lua reception callback.
use super::{Profile, tests::TestDirectory, tests::open};
use crate::session::Action;
use meridian_core::{FlightReceptionAction, World};
use meridian_missions::{Instance, Pack, decode_flight_publication, is_flight_publication};
use std::{fs, path::Path, process::Command};

const SLOT: &str = "commander.meridian";
const CHILD_SLOT: &str = "MERIDIAN_LUA_HOST_TEST_SLOT";

fn ok<T, E: core::fmt::Debug>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| panic!("{error:?}"))
}

fn script(profile: &Profile) -> Option<&Instance> {
    profile
        .store
        .as_ref()
        .and_then(|store| store.script.as_ref())
}

fn retained_script(profile: &Profile) -> Vec<u8> {
    ok(script(profile)
        .unwrap_or_else(|| panic!("missing accepted Lua callback"))
        .to_bytes())
}

fn accept(profile: &mut Profile) {
    ok(profile.command(Action::ReviewFlightLesson));
    ok(profile.command(Action::Confirm));
}

fn cancel(profile: &mut Profile) {
    ok(profile.command(Action::CancelFlightLesson));
    ok(profile.command(Action::Confirm));
}

#[test]
fn first_callback_and_later_market_writer_failures_keep_file_world_and_script() {
    let directory = TestDirectory::new();
    let path = directory.0.join(SLOT);
    let retained = directory.0.join("retained-exact-publication");
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(12001)));
    ok(profile.save());
    assert!(!is_flight_publication(&ok(fs::read(&path))));

    for after_accept in [false, true] {
        if after_accept {
            accept(&mut profile);
        } else {
            ok(profile.command(Action::ReviewFlightLesson));
        }
        let native = ok(profile.world.save_bytes());
        let before_script = script(&profile).map(|instance| ok(instance.to_bytes()));
        let before_file = ok(fs::read(&path));

        ok(fs::rename(&path, &retained));
        ok(fs::create_dir(&path));
        let action = if after_accept {
            Action::BuySelected
        } else {
            Action::Confirm
        };
        let result = profile.command(action);
        assert!(result.is_err());
        assert_eq!(ok(profile.world.save_bytes()), native);
        assert_eq!(
            script(&profile).map(|instance| ok(instance.to_bytes())),
            before_script
        );
        assert_eq!(ok(fs::read(&retained)), before_file);
        ok(fs::remove_dir(&path));
        ok(fs::rename(&retained, &path));
    }
}

#[test]
fn corrupt_or_unwrapped_bound_publication_leaves_the_open_commander_unchanged() {
    let directory = TestDirectory::new();
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(12002)));
    accept(&mut profile);
    let path = directory.0.join(SLOT);
    let original = ok(fs::read(&path));
    let native = ok(profile.world.save_bytes());
    let retained = retained_script(&profile);

    let mut corrupted = original.clone();
    let last = corrupted
        .last_mut()
        .unwrap_or_else(|| panic!("missing checksum"));
    *last ^= 1;
    for replacement in [&corrupted, &native] {
        ok(fs::write(&path, replacement));
        assert!(profile.continue_saved().is_err());
        assert_eq!(ok(profile.world.save_bytes()), native);
        assert_eq!(retained_script(&profile), retained);
        assert_eq!(&ok(fs::read(&path)), replacement);
    }
}

#[test]
fn native_only_earlier_attempt_does_not_receive_a_historical_lua_callback() {
    let directory = TestDirectory::new();
    let mut world = ok(World::new_commander(12003));
    let review = ok(world.review_flight_reception(FlightReceptionAction::Accept, 0));
    ok(world.prepare_flight_reception(review, 0)).commit();
    ok(fs::write(directory.0.join(SLOT), ok(world.save_bytes())));

    let mut profile = open(&directory.0);
    ok(profile.continue_saved());
    assert!(script(&profile).is_none());
    cancel(&mut profile);
    assert!(script(&profile).is_none());
    assert_eq!(
        ok(fs::read(directory.0.join(SLOT))),
        ok(profile.world.save_bytes())
    );
    accept(&mut profile);
    assert_eq!(
        script(&profile)
            .unwrap_or_else(|| panic!("missing new callback"))
            .acknowledged_through(),
        1
    );
}

#[test]
fn market_publication_and_cold_reacceptance_retain_the_one_lua_callback() {
    let directory = TestDirectory::new();
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(12004)));
    let before_accept = profile.world.credits_tenths();
    accept(&mut profile);
    assert_eq!(profile.world.credits_tenths(), before_accept);
    let retained = retained_script(&profile);
    ok(profile.command(Action::BuySelected));
    let bytes = ok(fs::read(directory.0.join(SLOT)));
    let pack = ok(Pack::bundled_flight_reception());
    let (native, _, persisted) = ok(decode_flight_publication(&bytes, Some(&pack)));
    assert_eq!(native, ok(profile.world.save_bytes()));
    assert_eq!(ok(persisted.to_bytes()), retained);
    cancel(&mut profile);
    ok(profile.prepare_quit());
    drop(profile);

    let status = ok(Command::new(ok(std::env::current_exe()))
        .args([
            "--exact",
            "profile::lua_publication_tests::lua_publication_cold_child",
            "--nocapture",
        ])
        .env(CHILD_SLOT, &directory.0)
        .status());
    assert!(status.success());
    let mut restored = open(&directory.0);
    ok(restored.continue_saved());
    assert_eq!(retained_script(&restored), retained);
    assert_eq!(
        restored
            .world
            .flight_reception_snapshot()
            .unwrap_or_else(|| panic!("missing acceptance history"))
            .attempts
            .len(),
        2
    );
}

#[test]
fn lua_publication_cold_child() {
    let Some(path) = std::env::var_os(CHILD_SLOT) else {
        return;
    };
    let mut profile = open(Path::new(&path));
    ok(profile.continue_saved());
    let retained = retained_script(&profile);
    assert_eq!(
        script(&profile)
            .unwrap_or_else(|| panic!("missing Lua journal"))
            .journal()
            .len(),
        1
    );
    accept(&mut profile);
    assert_eq!(retained_script(&profile), retained);
    ok(profile.prepare_quit());
}
