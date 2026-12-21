use crate::{
    docked::{Action, Docked, Intent, key, ui},
    profile::{
        Profile,
        tests::{TestDirectory, open},
    },
};
use meridian_core::{ModuleAction, ModuleSlot, World};
use winit::keyboard::KeyCode;

fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|error| panic!("{error:?}"))
}

fn present(menu: &mut Docked, profile: &Profile) {
    let viewport = ui::Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let frame = ok(menu.build_frame(&profile.world, viewport, 0.0));
    menu.presented(frame);
}

fn press(menu: &mut Docked, profile: &mut Profile, code: KeyCode) {
    let key = key(code, false, menu.screen()).unwrap_or_else(|| panic!("station key"));
    ok(menu.input(profile, ui::Input::Key(key)));
}

fn after_confirming_store() -> (TestDirectory, Profile, Docked, u64) {
    let directory = TestDirectory::new();
    let mut profile = open(&directory.0);
    assert!(ok(profile.new_commander(97031)));
    let modules = profile
        .world
        .modular_equipment_snapshot()
        .unwrap_or_else(|| panic!("commander equipment"));
    let item = modules
        .items
        .iter()
        .find(|item| item.slot == Some(ModuleSlot::FrontLaser))
        .unwrap_or_else(|| panic!("original front laser"));
    let (id, node) = (item.id, item.kind.node());
    let mut menu = ok(Docked::new(&profile.world));
    ok(menu.open(&profile.world, ui::Screen::Equipment));
    ok(menu.request(
        &mut profile,
        ui::Request::ReviewEquipment {
            node: node.into(),
            instance: Some(id),
            slot: "front-laser".into(),
            operation: ui::EquipmentOperation::Store,
            option: None,
        },
    ));
    present(&mut menu, &profile);
    press(&mut menu, &mut profile, KeyCode::Enter);
    let stored = profile
        .world
        .modular_equipment_snapshot()
        .and_then(|snapshot| snapshot.items.into_iter().find(|item| item.id == id))
        .unwrap_or_else(|| panic!("stored original laser"));
    assert_eq!(stored.slot, None);
    (directory, profile, menu, id)
}

#[test]
fn immediate_fit_key_opens_a_visible_review_of_the_same_stored_laser() {
    let (directory, mut profile, mut menu, id) = after_confirming_store();
    let stored = ok(profile.world.save_bytes());
    let credits = profile.world.credits_tenths();

    press(&mut menu, &mut profile, KeyCode::KeyY);
    assert!(menu.pending.is_none());
    assert_eq!(ok(profile.world.save_bytes()), stored);
    present(&mut menu, &profile);
    assert!(menu.pending.as_ref().is_some_and(|review| matches!(
        &review.intent,
        Intent::Change(Action::Module(ModuleAction::Install { item, .. })) if *item == id
    )));
    assert_eq!(ok(profile.world.save_bytes()), stored);

    press(&mut menu, &mut profile, KeyCode::Enter);
    let path = directory.0.join("commander.meridian");
    let saved = ok(std::fs::read(path));
    assert_eq!(saved, ok(profile.world.save_bytes()));
    let cold = ok(World::from_save_bytes(&saved));
    let fitted = cold
        .modular_equipment_snapshot()
        .and_then(|snapshot| snapshot.items.into_iter().find(|item| item.id == id))
        .unwrap_or_else(|| panic!("cold original laser"));
    assert_eq!(fitted.slot, Some(ModuleSlot::FrontLaser));
    assert_eq!(cold.credits_tenths(), credits);
}

#[test]
fn deferred_fit_expires_before_it_can_confirm_or_use_changed_equipment() {
    for invalidation in ["enter", "focus", "close", "changed"] {
        let (_directory, mut profile, mut menu, _) = after_confirming_store();
        press(&mut menu, &mut profile, KeyCode::KeyY);
        match invalidation {
            "enter" => press(&mut menu, &mut profile, KeyCode::Enter),
            "focus" => menu.focus_lost(),
            "close" => menu.close(),
            _ => {
                ok(profile.xyzzy(meridian_core::XyzzyAction::ActivateMedusa));
            }
        }
        let before_frame = ok(profile.world.save_bytes());
        present(&mut menu, &profile);
        assert!(menu.pending.is_none(), "{invalidation}");
        assert_eq!(ok(profile.world.save_bytes()), before_frame);
    }
}
