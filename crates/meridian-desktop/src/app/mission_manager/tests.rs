#![allow(clippy::unwrap_used)]
use super::*;
use crate::profile::tests::{TestDirectory, open};
use winit::{
    event::ElementState,
    keyboard::{KeyCode::*, PhysicalKey},
};

fn fresh(dir: &TestDirectory) -> App {
    let mut p = open(&dir.0);
    assert!(p.new_commander(98103).unwrap());
    let mut a = App::with_profile(p);
    a.show_station_commander();
    a
}
fn press(a: &mut App, c: KeyCode) {
    assert_eq!(
        a.route_keyboard(PhysicalKey::Code(c), ElementState::Pressed, false, None),
        None
    );
}
fn select(a: &mut App, id: &str) {
    press(a, F5);
    let m = a.manager.as_mut().unwrap();
    m.selected = m.entries.iter().position(|r| r.id == id).unwrap();
    press(a, Enter);
}

#[test]
fn browse_all_categories_without_changing_the_commander() {
    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    let before = a.game.world.save_bytes().unwrap();
    press(&mut a, F5);
    let m = a.manager.as_ref().unwrap();
    assert_eq!(m.entries.len(), 29);
    assert!(m.entries.windows(2).all(|w| w[0].id < w[1].id));
    for n in [29, 0, 8, 12, 4, 5, 0] {
        assert_eq!(a.manager.as_ref().unwrap().visible().count(), n);
        if n == 0 {
            press(&mut a, Enter);
            press(&mut a, KeyT);
            assert!(a.tracked.is_none());
        }
        for _ in 0..n.max(1) {
            let m = a.manager.as_ref().unwrap();
            let panel = m.panel(None);
            assert!(panel.lines.len() + 2 <= crate::help::MAX_LINES);
            assert!(
                panel
                    .lines
                    .iter()
                    .all(|s| s.len() <= crate::help::MAX_COLUMNS)
            );
            if let Some(row) = m.selection() {
                assert!(!row.objective.is_empty());
                assert!(
                    panel
                        .lines
                        .iter()
                        .any(|l| l.starts_with(&format!("> {}", row.id)))
                );
            }
            press(&mut a, ArrowDown);
        }
        press(&mut a, ArrowRight);
    }
    for key in [PageDown, PageUp, End, Home, ArrowUp, KeyT, Escape] {
        press(&mut a, key);
    }
    assert!(a.tracking_label().unwrap().contains("W05"));
    press(&mut a, F5);
    assert_eq!(a.manager.as_ref().unwrap().selection().unwrap().id, "W05");
    press(&mut a, KeyT);
    press(&mut a, KeyB);
    assert!(a.tracked.is_none() && a.manager.is_none() && a.commander_open);
    assert_eq!(a.game.world.save_bytes().unwrap(), before);
}

#[test]
fn flight_freezes_and_station_reviews_stay_at_the_berth() {
    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    a.game.command(Action::Launch).unwrap();
    a.commander_open = false;
    a.paused = false;
    a.keys.insert(Space);
    assert!(a.simulation_active());
    select(&mut a, "G01");
    assert!(!a.simulation_active() && a.keys.is_empty());
    assert!(
        a.manager
            .as_ref()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .contains("Dock")
    );
    press(&mut a, F5);
    assert!(a.simulation_active());
    assert!(a.game.world.dispatch_records().is_empty());
}

#[test]
fn handoff_to_lesson_requires_separate_confirmation_and_survives_continue() {
    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    let before = a.game.world.save_bytes().unwrap();
    select(&mut a, "T01");
    assert!(a.manager.is_none() && a.game.session.help_review().is_some());
    a.route_keyboard(PhysicalKey::Code(Enter), ElementState::Pressed, true, None);
    assert!(!a.mission_manager_key(F5, false));
    assert_eq!(a.game.world.save_bytes().unwrap(), before);
    a.game.command(Action::Confirm).unwrap();
    drop(a);
    let mut cold = open(&dir.0);
    cold.continue_saved().unwrap();
    let mut m = Manager::open(&cold.world, None);
    assert_eq!(m.selection().unwrap().id, "T01");
    m.navigate(ArrowRight);
    assert_eq!(m.visible().count(), 1);
    let row = m.selection().unwrap();
    assert_eq!(row.state, MissionState::Active);
    assert!(!row.completed_before);
    m.entries[0].completed_before = true;
    assert!(
        m.panel(None)
            .lines
            .iter()
            .any(|s| s.contains("Active again"))
    );
    m.navigate(ArrowLeft);
    m.navigate(ArrowLeft);
    assert_eq!(m.selection().unwrap().id, "T01");
}

#[test]
fn campaigns_boards_and_contacts_use_the_existing_desks() {
    for id in [
        "C01", "C02", "C08", "G01", "G03", "G04", "G05", "G08", "G14", "G02", "T02", "T03", "T04",
        "W01", "W02", "W03", "W04", "W05", "G09", "G10", "G11", "G12", "G13",
    ] {
        let dir = TestDirectory::new();
        let mut a = fresh(&dir);
        let before = a.game.world.save_bytes().unwrap();
        select(&mut a, id);
        match id {
            "C01" | "G08" => assert!(a.manager.as_ref().unwrap().message.is_some()),
            "C02" => assert!(a.expedition.is_some()),
            "C08" => assert!(a.manager.is_none() && a.commander_open),
            "G01" | "G03" | "G04" | "G05" | "G14" => {
                assert!(a.menu_active(), "{id}");
                assert_eq!(a.docked.as_ref().unwrap().screen(), ui::Screen::Equipment);
            }
            "G02" | "T02" | "T03" | "T04" => {
                assert!(!a.commander_open && a.manager.is_none(), "{id}")
            }
            _ => assert!(
                a.manager.as_ref().is_some_and(|m| m.message.is_some())
                    || a.commander_review_open()
                    || a.menu_active(),
                "{id}"
            ),
        }
        if !matches!(id, "G01" | "G03") {
            assert!(a.game.world.save_bytes().unwrap() == before, "{id}");
        }
        assert!(
            !a.game
                .world
                .mission_manager()
                .iter()
                .any(|r| r.state == MissionState::Active),
            "{id}"
        );
    }
}

#[test]
fn rescue_opens_at_the_issuing_and_receiving_stations() {
    for (data, state) in [
        (
            include_bytes!(
                "../../../../../integration/g08-custody-rescue/cedamar-before-accept.meridian"
            )
            .as_slice(),
            MissionState::Guide,
        ),
        (
            include_bytes!(
                "../../../../../integration/g08-custody-rescue/celalen-before-reception.meridian"
            )
            .as_slice(),
            MissionState::Active,
        ),
    ] {
        let dir = TestDirectory::new();
        let mut a = fresh(&dir);
        a.game.world = World::from_save_bytes(data).unwrap();
        let before = a.game.world.save_bytes().unwrap();
        assert_eq!(
            a.game
                .world
                .mission_manager()
                .iter()
                .find(|r| r.id == "G08")
                .unwrap()
                .state,
            state
        );
        select(&mut a, "G08");
        assert!(a.menu_active());
        assert_eq!(a.docked.as_ref().unwrap().screen(), ui::Screen::Equipment);
        assert!(before == a.game.world.save_bytes().unwrap());
    }
}

#[test]
fn recover_the_record_before_leaving_cedamar() {
    let w = World::from_save_bytes(include_bytes!(
        "../../../../../integration/g08-custody-rescue/record-approach.meridian"
    ))
    .unwrap();
    let r = w.custody_rescue().unwrap();
    assert!(r.aboard && !r.captured[2]);
    let row = w
        .mission_manager()
        .into_iter()
        .find(|r| r.id == "G08")
        .unwrap();
    assert!(
        row.objective
            .starts_with("Cedamar | Recover the emergency record")
    );
}

#[test]
fn desk_keeps_the_mining_cue_and_refusals_do_not_echo_a_save_notice() {
    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    let mut menu = a.new_docked_menu().unwrap();
    menu.open(&a.game.world, ui::Screen::System).unwrap();
    for key in [ui::Key::NextBody, ui::Key::BodyRoute] {
        let frame = menu
            .build_frame(&a.game.world, ui::Viewport::new(1280., 720.).unwrap(), 0.)
            .unwrap();
        menu.presented(frame);
        menu.input(&mut a.game, ui::Input::Key(key)).unwrap();
    }
    let cue = menu.mining_cue(&a.game.world).unwrap();
    menu.close();
    a.docked = Some(menu);
    select(&mut a, "G04");
    assert_eq!(
        a.docked.as_ref().unwrap().mining_cue(&a.game.world),
        Some(cue)
    );

    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    a.game.world = World::from_save_bytes(include_bytes!(
        "../../../../../integration/g08-custody-rescue/cedamar-before-accept.meridian"
    ))
    .unwrap();
    select(&mut a, "T03");
    assert!(a.manager.as_ref().unwrap().message.is_some() && a.commander_open);
    press(&mut a, Escape);
    a.notice.set("Saved".into());
    select(&mut a, "G11");
    assert!(
        a.manager
            .as_ref()
            .unwrap()
            .message
            .as_ref()
            .unwrap()
            .contains("No review")
    );
    assert_eq!(a.notice.text.as_deref(), Some("Saved"));
}

#[test]
fn gunnery_offers_end_after_the_last_closed_attempt() {
    let dir = TestDirectory::new();
    let mut a = fresh(&dir);
    for _ in 0..meridian_core::PRACTICE_MAX_OFFERS {
        a.game.command(Action::ReviewPractice).unwrap();
        a.game.command(Action::Confirm).unwrap();
        a.game.command(Action::ReviewPracticeClosure).unwrap();
        a.game.command(Action::Confirm).unwrap();
    }
    select(&mut a, "T02");
    let m = a.manager.as_ref().unwrap();
    assert_eq!(m.selection().unwrap().state, MissionState::Closed);
    assert!(m.message.as_ref().unwrap().contains("closed"));
}
