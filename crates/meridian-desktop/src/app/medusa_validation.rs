use super::{App, FrameAdvance, mule_validation::Control};
use crate::renderer::Presentation;
use meridian_core::{
    FlightInput, MotionRefusal, StepError,
    mule::medusa_validation::{Frame, Status},
};
use std::{
    ffi::OsString,
    io,
    time::{Duration, Instant},
};
use winit::{event::ElementState, event_loop::ControlFlow, keyboard::KeyCode};

pub(super) use meridian_core::mule::medusa_validation::Scenario;

pub(super) fn retry_after_presentation(
    presented: &Result<Presentation, String>,
    now: Instant,
) -> Option<Instant> {
    // A temporarily unavailable drawable must not spin the event loop.
    matches!(presented, Ok(Presentation::Skipped)).then(|| now + Duration::from_millis(16))
}

pub(super) fn retry_schedule(
    deadline: Instant,
    now: Instant,
    drawable: bool,
) -> (ControlFlow, bool) {
    if !drawable {
        // Resize and unocclude events already request a fresh redraw.
        (ControlFlow::Wait, false)
    } else if now < deadline {
        (ControlFlow::WaitUntil(deadline), false)
    } else {
        (ControlFlow::Wait, true)
    }
}

pub(super) fn parse(args: &[OsString]) -> io::Result<Scenario> {
    let scenario = match args {
        [_, value] => match value.to_str() {
            Some("corner") => Some(Scenario::Corner),
            Some("carapace") => Some(Scenario::Carapace),
            Some("dot") => Some(Scenario::Dot),
            Some("gap") => Some(Scenario::Gap),
            Some("crown-sw") => Some(Scenario::Crown(1)),
            Some("crown-nw") => Some(Scenario::Crown(2)),
            Some("crown-se") => Some(Scenario::Crown(3)),
            Some("crown-ne") => Some(Scenario::Crown(4)),
            Some("dock") => Some(Scenario::Dock),
            Some("dock-offset") => Some(Scenario::DockOffset),
            Some("dock-lip") => Some(Scenario::DockLip),
            Some("dock-outside") => Some(Scenario::DockOutside),
            _ => None,
        },
        _ => None,
    };
    scenario.ok_or_else(|| io::Error::new(
        io::ErrorKind::InvalidInput,
        "Select corner|carapace|dot|gap|crown-sw|crown-nw|crown-se|crown-ne|dock|dock-offset|dock-lip|dock-outside. Profile arguments are refused.",
    ))
}

pub(super) fn hud(frame: &Frame, paused: bool) -> [String; 4] {
    let distance = match frame.probe_distance_metres {
        Some(distance) => format!(" / PROBE {:.3} M", distance),
        None => String::new(),
    };
    [
        format!("SH171 CONTACT VALIDATION / {}", frame.scenario.label()),
        format!(
            "{} / TICK {}{distance} / SPEED {:.2}",
            frame.status.label(),
            frame.tick,
            frame.speed_units
        ),
        format!(
            "FRONT SHIELD {} / REAR SHIELD {} / NO SAVE",
            frame.shield_banks[0], frame.shield_banks[1]
        ),
        if paused {
            "PAUSED / P RUN / . STEP / B SHIELDS / Q QUIT".into()
        } else {
            "W/S SPEED / SPACE BRAKE / P PAUSE / B SHIELDS / Q QUIT".into()
        },
    ]
}

impl App {
    pub(super) fn medusa_validation_keyboard(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> Option<KeyCode> {
        if state == ElementState::Released {
            self.keys.remove(&code);
            return None;
        }
        if !self.focused || self.occluded {
            return None;
        }
        if matches!(code, KeyCode::KeyW | KeyCode::KeyS | KeyCode::Space) {
            self.keys.insert(code);
            return None;
        }
        (!repeat
            && matches!(
                code,
                KeyCode::Escape | KeyCode::KeyQ | KeyCode::KeyP | KeyCode::Period | KeyCode::KeyB
            ))
        .then_some(code)
    }

    pub(super) fn medusa_validation_control(
        &mut self,
        code: KeyCode,
    ) -> Result<Control, StepError> {
        match code {
            KeyCode::Escape | KeyCode::KeyQ => Ok(Control::Quit),
            KeyCode::Period | KeyCode::KeyB if self.medusa_redraw_retry.is_some() => {
                // Keep the skipped tick and its shield banks until the retry presents.
                Ok(Control::Ignored)
            }
            KeyCode::KeyB => {
                self.game.world.toggle_medusa_validation_shields()?;
                Ok(Control::Updated)
            }
            KeyCode::KeyP if self.medusa_approaching() => {
                self.paused = !self.paused;
                self.reset_input();
                Ok(Control::Updated)
            }
            KeyCode::Period if self.paused && self.medusa_approaching() => {
                match self.advance_frame(true, 1) {
                    FrameAdvance::Fatal(error) => Err(error),
                    FrameAdvance::Continue(_) => Ok(Control::Updated),
                }
            }
            _ => Ok(Control::Ignored),
        }
    }

    pub(super) fn advance_medusa_validation(
        &mut self,
        ticks: usize,
    ) -> Result<Option<MotionRefusal>, StepError> {
        let input = FlightInput {
            throttle: self.axis(KeyCode::KeyW, KeyCode::KeyS),
            brake: self.keys.contains(&KeyCode::Space),
            ..FlightInput::default()
        };
        for _ in 0..ticks {
            if !self.medusa_approaching() {
                break;
            }
            self.game.world.step(input)?;
        }
        if !self.medusa_approaching() {
            self.paused = true;
            self.reset_input();
        }
        Ok(None)
    }

    fn medusa_approaching(&self) -> bool {
        self.game
            .world
            .medusa_validation_frame()
            .is_some_and(|frame| frame.status == Status::Approaching)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::mule_validation::Launch, session::Action};
    use winit::keyboard::PhysicalKey;

    #[test]
    fn medusa_opt_in_refuses_profile_options_and_keeps_all_profile_commands_unavailable() {
        let args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
        let valid = args(&["--internal-medusa-contact-validation", "corner"]);
        assert!(
            Launch::parse(
                args(&[
                    "--internal-medusa-contact-validation",
                    "corner",
                    "--save-dir",
                    "live"
                ])
                .into_iter()
            )
            .is_err()
        );
        assert!(
            Launch::parse(
                args(&[
                    "--save-dir",
                    "live",
                    "--internal-medusa-contact-validation",
                    "corner"
                ])
                .into_iter()
            )
            .is_err()
        );
        let launch = Launch::parse(valid.into_iter()).unwrap_or_else(|error| panic!("{error:?}"));
        let mut app = App::from_launch(launch).unwrap_or_else(|error| panic!("{error:?}"));
        assert!(app.paused);
        assert!(app.game.is_internal_validation());
        assert!(app.game.command(Action::Launch).is_err());
        assert!(app.game.save().is_err());
        assert!(app.game.new_commander(1).is_err());
        assert!(app.game.continue_saved().is_err());
        assert!(app.game.prepare_quit().is_ok());
        assert!(app.game.world.commander_id().is_none());

        app.focused = true;
        app.occluded = false;
        let frame = app
            .game
            .world
            .medusa_validation_frame()
            .unwrap_or_else(|| panic!("missing validation frame"));
        assert_eq!(
            app.route_keyboard(
                PhysicalKey::Code(KeyCode::KeyW),
                ElementState::Pressed,
                false,
                None
            ),
            None
        );
        assert_eq!(
            app.validation_control(KeyCode::Period)
                .unwrap_or_else(|error| panic!("{error:?}")),
            Control::Updated
        );
        let stepped = app
            .game
            .world
            .medusa_validation_frame()
            .unwrap_or_else(|| panic!("missing validation frame"));
        assert_eq!(stepped.tick, frame.tick + 1);
        assert!(stepped.speed_units > frame.speed_units);
        assert_eq!(
            app.validation_control(KeyCode::KeyB)
                .unwrap_or_else(|error| panic!("{error:?}")),
            Control::Updated
        );
        let depleted = app
            .game
            .world
            .medusa_validation_frame()
            .unwrap_or_else(|| panic!("missing validation frame"));
        assert_eq!(depleted.shield_banks, [0; 2]);
        assert!(hud(&depleted, app.paused)[2].contains("FRONT SHIELD 0 / REAR SHIELD 0 / NO SAVE"));
        assert_eq!(
            app.validation_control(KeyCode::KeyQ)
                .unwrap_or_else(|error| panic!("{error:?}")),
            Control::Quit
        );
    }

    #[test]
    fn medusa_skipped_diagnostic_redraw_retries_the_same_world_frame() {
        let mut app = App::from_launch(Launch::Medusa(Scenario::Gap))
            .unwrap_or_else(|error| panic!("{error:?}"));
        let frame = |app: &App| {
            app.game
                .world
                .medusa_validation_frame()
                .unwrap_or_else(|| panic!("missing validation frame"))
        };
        let attempt = |app: &mut App, presented| {
            app.medusa_redraw_retry = retry_after_presentation(&presented, Instant::now());
        };
        let press = |app: &mut App, key| {
            let routed =
                app.route_keyboard(PhysicalKey::Code(key), ElementState::Pressed, false, None);
            assert_eq!(routed, Some(key));
            app.validation_control(key)
                .unwrap_or_else(|error| panic!("{error:?}"))
        };
        let block_changes = |app: &mut App, pending: &Frame| {
            for key in [KeyCode::Period, KeyCode::KeyB] {
                assert_eq!(press(app, key), Control::Ignored, "{key:?}");
            }
            assert!(app.game.world.medusa_validation_frame_is_current(pending));
        };

        assert!(app.paused);
        assert!(app.needs_opening_redraw());
        let opening = frame(&app);
        attempt(&mut app, Ok(Presentation::Skipped));
        block_changes(&mut app, &opening);
        assert!(matches!(
            app.advance_for_redraw(1.0),
            FrameAdvance::Continue(_)
        ));
        assert!(app.game.world.medusa_validation_frame_is_current(&opening));
        attempt(&mut app, Ok(Presentation::Presented));

        assert_eq!(press(&mut app, KeyCode::Period), Control::Updated);
        let stepped = frame(&app);
        assert_eq!(stepped.tick, opening.tick + 1);
        attempt(&mut app, Ok(Presentation::Skipped));
        block_changes(&mut app, &stepped);
        assert!(matches!(
            app.advance_for_redraw(1.0),
            FrameAdvance::Continue(_)
        ));
        assert!(app.game.world.medusa_validation_frame_is_current(&stepped));
        attempt(&mut app, Ok(Presentation::Presented));

        assert_eq!(press(&mut app, KeyCode::KeyB), Control::Updated);
        let depleted = frame(&app);
        assert_eq!(depleted.shield_banks, [0; 2]);
        assert_eq!(depleted.tick, stepped.tick);
        // A redraw after resuming still cannot advance the skipped diagnostic frame.
        attempt(&mut app, Ok(Presentation::Skipped));
        block_changes(&mut app, &depleted);
        assert_eq!(press(&mut app, KeyCode::KeyP), Control::Updated);
        assert!(app.simulation_active());
        for _ in 0..2 {
            assert!(matches!(
                app.advance_for_redraw(1.0),
                FrameAdvance::Continue(_)
            ));
            assert!(app.game.world.medusa_validation_frame_is_current(&depleted));
            attempt(&mut app, Ok(Presentation::Skipped));
        }
        attempt(&mut app, Ok(Presentation::Presented));

        for _ in 0..20 {
            assert!(matches!(
                app.advance_for_redraw(0.1),
                FrameAdvance::Continue(_)
            ));
            if frame(&app).status != Status::Approaching {
                break;
            }
        }
        let terminal = frame(&app);
        assert!(matches!(terminal.status, Status::ProbeContact { .. }));
        assert!(app.paused);
        attempt(&mut app, Ok(Presentation::Skipped));
        block_changes(&mut app, &terminal);
        assert_eq!(press(&mut app, KeyCode::KeyQ), Control::Quit);
        assert!(matches!(
            app.advance_for_redraw(1.0),
            FrameAdvance::Continue(_)
        ));
        assert!(app.game.world.medusa_validation_frame_is_current(&terminal));
        attempt(&mut app, Ok(Presentation::Presented));
        assert_eq!(app.medusa_redraw_retry, None);
        assert!(app.game.world.medusa_validation_frame_is_current(&terminal));
        assert_eq!(press(&mut app, KeyCode::KeyB), Control::Updated);
        assert_eq!(frame(&app).tick, terminal.tick);
        assert_eq!(frame(&app).shield_banks, [300; 2]);
    }

    #[test]
    fn medusa_retry_waits_for_drawable_and_backs_off_after_a_skip() {
        let now = Instant::now();
        let deadline = retry_after_presentation(&Ok(Presentation::Skipped), now)
            .unwrap_or_else(|| panic!("skipped diagnostic must retry"));
        assert_eq!(
            retry_schedule(deadline, now, true),
            (ControlFlow::WaitUntil(deadline), false)
        );
        assert_eq!(
            retry_schedule(deadline, deadline, true),
            (ControlFlow::Wait, true)
        );
        assert_eq!(
            retry_schedule(deadline, deadline, false),
            (ControlFlow::Wait, false)
        );
        assert_eq!(
            retry_after_presentation(&Ok(Presentation::Presented), now),
            None
        );
        assert_eq!(
            retry_after_presentation(&Err("device lost".into()), now),
            None
        );
    }
}
