//! Host adapter for flight targeting. Keyboard ownership remains in App::game_key.
use super::{App, DEFAULT_FLIGHT_WINDOW};
use meridian_core::{TargetingSnapshot, World};

fn with_work_status(
    mut target: TargetingSnapshot,
    status: Option<&'static str>,
) -> TargetingSnapshot {
    if let Some(status) = status {
        target.guidance = status;
    }
    target
}

#[derive(Clone, Copy)]
pub(super) enum ScannerCycle {
    All,
    Mining,
    Salvage,
}

impl App {
    pub(super) fn target_readout(world: &World) -> Option<TargetingSnapshot> {
        world
            .targeting_snapshot()
            .map(|target| with_work_status(target, world.automatic_work_status()))
    }

    pub(super) fn observe_selected_ship(&mut self) {
        let Some(actor) = self.game.world.unidentified_selected_ship() else {
            return;
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        match renderer
            .selected_ship_visible(&self.game.world, actor)
            .and_then(|visible| {
                if visible {
                    self.game
                        .identify_visible_ship(actor, renderer.scanner_viewport())
                } else {
                    Ok(None)
                }
            }) {
            Ok(Some(message)) => self.notice.set(message),
            Err(error) => self
                .notice
                .set(format!("Ship identification could not be saved: {error}")),
            Ok(None) => {}
        }
    }

    pub(super) fn cycle_computer_target(&mut self, cycle: ScannerCycle) {
        // Scanner membership comes from World, not camera clipping or fitted equipment.
        let size = self
            .renderer
            .as_ref()
            .map_or(DEFAULT_FLIGHT_WINDOW, |renderer| {
                renderer.scanner_viewport()
            });
        let tick = self.game.world.snapshot().tick;
        let previously_selected = self.game.world.targeting_snapshot().is_some();
        let result = match cycle {
            ScannerCycle::All => self.game.world.cycle_scanner_target_or_clear(tick, size),
            ScannerCycle::Mining => self.game.world.cycle_mining_contact(tick, size),
            ScannerCycle::Salvage => self.game.world.cycle_salvage_contact(tick, size),
        };
        let message = match result {
            Ok(true) => self.game.world.targeting_snapshot().map_or_else(
                || "NO TARGETS".into(),
                |target| {
                    format!(
                        "{} selected{}",
                        target.identity.label(),
                        if self.game.world.manual_scanner_target() {
                            " (manual)"
                        } else {
                            ""
                        }
                    )
                },
            ),
            Ok(false) => match cycle {
                ScannerCycle::All if previously_selected => "Target released",
                ScannerCycle::All => "NO SCANNER TARGETS",
                ScannerCycle::Mining if !self.game.world.work_targeting_fit().mining => {
                    "Fit a targeting core and Mining Targeting Module"
                }
                ScannerCycle::Mining => "No mining contacts",
                ScannerCycle::Salvage if !self.game.world.work_targeting_fit().salvage => {
                    "Fit a targeting core and Salvage Targeting Module"
                }
                ScannerCycle::Salvage => "No recoverable wrecks",
            }
            .into(),
            Err(error) => error.to_string(),
        };
        self.notice.set(message);
        self.request_redraw();
    }

    pub(super) fn release_computer_target(&mut self) {
        let working = self.game.world.automatic_work_status().is_some();
        self.game.world.cancel_targeting();
        self.notice.set(if working {
            "Automatic work cancelled".into()
        } else {
            "Target released".into()
        });
        self.request_redraw();
    }

    pub(super) fn toggle_orientation_only(&mut self) {
        let message = match self.game.world.toggle_orientation_only() {
            Ok(true) => "When assisted: face contact only",
            Ok(false) => "When assisted: use fitted approach and work functions",
            Err(message) => message,
        };
        self.notice.set(message.into());
        self.request_redraw();
    }

    pub(super) fn toggle_computer_assistance(&mut self) {
        let result = self.game.world.cycle_scanner_assistance();
        self.notice
            .set(result.unwrap_or_else(|message| message).into());
        self.request_redraw();
    }

    pub(super) fn lock_computer_target(&mut self) {
        use super::Action;

        if let Some(state) = self.game.world.missile_snapshot() {
            if state.armed {
                let result = self
                    .game
                    .command(Action::ToggleMissileArm)
                    .and_then(|_| self.game.command(Action::CycleMissileLock));
                self.notice.set(match result {
                    Ok(message) => format!("Missile safe | {message}"),
                    Err(error) => error,
                });
                self.request_redraw();
                return;
            }
            if state.lock.is_some() || state.npc_lock.is_some() {
                let message = self.game.command(Action::ToggleMissileArm);
                self.notice.set(message.unwrap_or_else(|error| error));
                self.request_redraw();
                return;
            }
        }
        let tick = self.game.world.snapshot().tick;
        let result = self.game.world.request_selected_target_missile_lock(tick);
        self.notice.set(match result {
            Ok(id) => format!("Missile locked on ship {}", id.serial()),
            Err(_) => self
                .game
                .command(Action::CycleMissileLock)
                .unwrap_or_else(|error| error),
        });
        self.request_redraw();
    }

    pub(super) fn toggle_target_details(&mut self) {
        let expanded = self.target_details.unwrap_or_else(|| {
            self.renderer
                .as_ref()
                .is_some_and(|renderer| renderer.logical_viewport()[0] >= 1100.0)
        });
        self.target_details = Some(!expanded);
        self.notice.set(
            if expanded {
                "Target details collapsed"
            } else {
                "Target details expanded"
            }
            .into(),
        );
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::{TestDirectory, open};
    use meridian_core::{FlightInput, FlightView, TargetFilter, XyzzyAction};
    use winit::keyboard::KeyCode;

    #[test]
    fn work_status_updates_existing_guidance_without_changing_target_fields() {
        use meridian_core::docking::{Basis3, RigidPose};
        use meridian_core::equipment::{TargetingTier, WorkTargetId, WorkTargetRole};
        use meridian_core::{TargetIdentity, TargetMode};

        let mut world = World::new_commander(98105).unwrap_or_else(|e| panic!("{e}"));
        world.request_launch(0).unwrap_or_else(|e| panic!("{e}"));
        for _ in 0..120 {
            world
                .step(FlightInput::default())
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let belt = world
            .mining_belt_snapshot()
            .unwrap_or_else(|| panic!("belt"));
        let rock = belt.bodies[0];
        let original = TargetingSnapshot {
            tracked_fragment: None,
            identity: TargetIdentity::Work(WorkTargetId::Asteroid(rock.id)),
            tier: Some(TargetingTier::Docking),
            alien_hardware: false,
            filter: TargetFilter::All,
            mode: TargetMode::Work(WorkTargetRole::RockHold),
            guidance: "Rock guidance",
            pose: RigidPose {
                position: rock.position,
                orientation: Basis3::IDENTITY,
            },
            model: Some("Asteroid"),
            status: None,
            fields: vec![("Range", "1 unit".into())],
        };
        assert_eq!(with_work_status(original.clone(), None), original);
        // An independent presentation projection; only the World can publish a work status.
        let mut expected = original.clone();
        expected.guidance = "Approaching work target";
        assert_eq!(
            with_work_status(original, Some("Approaching work target")),
            expected
        );
    }

    #[test]
    fn flight_t_does_not_arm_and_target_details_remain_host_local() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(98104)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        let mut app = App::with_profile(profile);
        app.game
            .world
            .request_launch(0)
            .unwrap_or_else(|e| panic!("{e}"));
        app.game
            .world
            .step(FlightInput::default())
            .unwrap_or_else(|e| panic!("{e}"));
        let tick = app.game.world.snapshot().tick;
        app.game
            .world
            .request_flight_view(FlightView::Rear, tick)
            .unwrap_or_else(|e| panic!("{e}"));
        app.game_key(KeyCode::KeyT);
        let missile = app
            .game
            .world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("missile state"));
        assert!(!missile.armed);
        if missile.npc_lock.is_some() {
            app.game_key(KeyCode::KeyT);
            assert!(
                app.game
                    .world
                    .missile_snapshot()
                    .is_some_and(|state| state.armed)
            );
            app.game_key(KeyCode::KeyT);
            assert!(
                app.game
                    .world
                    .missile_snapshot()
                    .is_some_and(|state| !state.armed)
            );
        }
        let before = app
            .game
            .world
            .save_bytes()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(app.game.world.targeting_tier().is_none());
        let expected = app.game.world.scanner_targets();
        assert!(expected.len() > 1);
        app.game_key(KeyCode::Tab);
        let first = app
            .game
            .world
            .targeting_snapshot()
            .unwrap_or_else(|| panic!("manual target"));
        assert_eq!(first.identity, expected[0].0);
        assert_eq!(first.tier, None);
        app.modifiers = winit::keyboard::ModifiersState::SHIFT;
        app.game_key(KeyCode::KeyF);
        assert_eq!(
            app.notice.text.as_deref(),
            Some("Fit a targeting core for orientation assistance")
        );
        app.modifiers = winit::keyboard::ModifiersState::empty();
        assert!(app.game.world.manual_scanner_target());
        assert_eq!(app.game.world.flight_view(), FlightView::Rear);
        app.game_key(KeyCode::KeyF);
        assert!(app.game.world.manual_scanner_target());
        assert_eq!(
            app.game
                .world
                .targeting_snapshot()
                .map(|snapshot| snapshot.identity),
            Some(first.identity)
        );
        app.game_key(KeyCode::Tab);
        assert_eq!(
            app.game
                .world
                .targeting_snapshot()
                .map(|snapshot| snapshot.identity),
            Some(expected[1].0)
        );
        assert_eq!(app.game.world.flight_view(), FlightView::Rear);
        app.game_key(KeyCode::Delete);
        assert!(app.game.world.targeting_snapshot().is_none());
        app.toggle_target_details();
        assert_eq!(app.target_details, Some(true));
        app.toggle_target_details();
        assert_eq!(app.target_details, Some(false));
        assert_eq!(
            app.game
                .world
                .save_bytes()
                .unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert!(
            crate::help::Panel::flight(None, None)
                .lines
                .iter()
                .any(|line| line.contains("T Lock, arm, then safe"))
        );
    }

    #[test]
    fn scanner_assistance_toggle_preserves_the_actual_contact_and_tab_uses_the_next_contact() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(98107)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        profile
            .xyzzy(XyzzyAction::Enter)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut app = App::with_profile(profile);
        app.game
            .world
            .request_launch(0)
            .unwrap_or_else(|e| panic!("{e}"));
        app.game
            .world
            .step(FlightInput::default())
            .unwrap_or_else(|e| panic!("{e}"));
        let expected = app.game.world.scanner_targets();
        assert!(expected.len() > 1);
        app.game_key(KeyCode::Tab);
        let first = app
            .game
            .world
            .targeting_snapshot()
            .unwrap_or_else(|| panic!("assisted target"));
        assert_eq!(first.identity, expected[0].0);
        assert!(first.tier.is_some());
        app.game_key(KeyCode::KeyF);
        let facing = app
            .game
            .world
            .targeting_snapshot()
            .unwrap_or_else(|| panic!("target"));
        assert_eq!(facing.identity, first.identity);
        assert_eq!(facing.guidance, "Orientation only");
        assert!(!app.game.world.manual_scanner_target());
        app.game_key(KeyCode::KeyF);
        assert!(app.game.world.manual_scanner_target());
        assert_eq!(
            app.game
                .world
                .targeting_snapshot()
                .map(|snapshot| snapshot.identity),
            Some(first.identity)
        );
        app.game_key(KeyCode::KeyF);
        assert!(!app.game.world.manual_scanner_target());
        assert_eq!(
            app.game
                .world
                .targeting_snapshot()
                .map(|snapshot| snapshot.identity),
            Some(first.identity)
        );
        for (contact, _) in expected.iter().skip(1) {
            app.game_key(KeyCode::Tab);
            assert_eq!(
                app.game
                    .world
                    .targeting_snapshot()
                    .map(|target| target.identity),
                Some(*contact)
            );
        }
        app.game_key(KeyCode::Tab);
        assert!(app.game.world.targeting_snapshot().is_none());
        assert_eq!(app.notice.text.as_deref(), Some("Target released"));
        app.game_key(KeyCode::Tab);
        assert_eq!(
            app.game
                .world
                .targeting_snapshot()
                .map(|target| target.identity),
            Some(first.identity)
        );
    }
}
