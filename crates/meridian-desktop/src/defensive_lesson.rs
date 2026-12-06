//! Show the actual T03 course readings used by the flight simulation.
use meridian_core::{DefensiveAction, DefensiveOutcome, DefensiveSnapshot, World};

pub fn title(action: DefensiveAction) -> &'static str {
    match action {
        DefensiveAction::Accept => "DEFENSIVE FLIGHT | REVIEW AND CONSENT",
        DefensiveAction::Receive => "DEFENSIVE FLIGHT | REVIEW RECEPTION",
        DefensiveAction::Close => "DEFENSIVE FLIGHT | CLOSE ATTEMPT",
    }
}
pub fn terms(action: DefensiveAction) -> &'static str {
    match action {
        DefensiveAction::Accept => {
            "Fly the local non-firing course in this ship. Sight the centre beacon, fly both signed gates, withdraw and return through Avenor's doorway. No fee or cash reward. Shift+8 shows the course."
        }
        DefensiveAction::Receive => {
            "Receive the verified exercise. The first success records the Defensive Flight Family Trace. Cash and cargo are unchanged."
        }
        DefensiveAction::Close => {
            "Close this attempt at Avenor. Its history remains. A new attempt requires fresh consent."
        }
    }
}

pub fn details(world: &World) -> Vec<String> {
    let state = world.defensive_snapshot();
    let mut lines = vec!["DEFENSIVE FLIGHT PRACTICE".into()];
    if let Some(f) = state.failure {
        lines.push(format!("ATTEMPT FAILED | {f:?}"));
        lines.push("Return to Avenor | Shift+6 reviews fresh consent".into());
    } else if state.active {
        let objective = match state.completed_phases {
            0 => "Face centre in front view | X/Y within 50 m, Z -500 to -350 m | <=5 m/s",
            1 => "Enter A (+180, 0, -450) rightward | 40 m gate, 5-30 m/s, hold 0.5 s",
            2 => "Cross X=0 then enter gate B (-180, 0, -450) heading left",
            3 => "Withdraw beyond Z=-1100 facing out for 3 s | Speed 5-30 m/s",
            _ => "Return through Avenor's doorway | Shift+6 reviews reception",
        };
        lines.push(objective.into());
        if state.obstructed {
            lines.push("Course obstructed | Move clear and let traffic pass".into());
        }
        if state.assisted {
            lines.push("Manual flight required | Release guidance".into());
        }
        if let Some((offset, speed)) = world.defensive_instruments() {
            lines.push(format!(
                "X {:.0}  Y {:.0}  Z {:.0} m | {:.1} m/s",
                offset.x, offset.y, offset.z, speed
            ));
            lines.push(format!(
                "{} / 4 phases | {:.1} s held",
                state.completed_phases,
                state.held_ticks as f64 / 60.0
            ));
        } else if state.completed_phases == 0 {
            lines.push("Launch and fly clear for the three inert beacons".into());
        }
    } else {
        closed_attempt_details(&state, &mut lines);
    }
    lines
}

fn closed_attempt_details(state: &DefensiveSnapshot, lines: &mut Vec<String>) {
    lines.push("Avenor main orbital | Shift+6 reviews a new attempt".into());
    if state.last_outcome == Some(DefensiveOutcome::UnverifiedReception) {
        lines.push("Earlier save: original carrier at reception could not be verified.".into());
        let trace = if state.first_success.is_some() {
            "Flight retained. You kept the trace from your earlier verified exercise."
        } else {
            "Flight retained. Complete a new exercise to earn its trace."
        };
        lines.push(trace.into());
    } else if let Some(outcome) = state.last_outcome {
        lines.push(format!("Last attempt: {outcome:?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_reception_text_reflects_the_earlier_trace() {
        let mut state = World::new().defensive_snapshot();
        state.last_outcome = Some(DefensiveOutcome::UnverifiedReception);
        for (first_success, expected) in [
            (
                None,
                "Flight retained. Complete a new exercise to earn its trace.",
            ),
            (
                Some(0),
                "Flight retained. You kept the trace from your earlier verified exercise.",
            ),
        ] {
            state.first_success = first_success;
            let mut lines = Vec::new();
            closed_attempt_details(&state, &mut lines);
            assert_eq!(lines.len(), 3);
            assert_eq!(lines[2], expected);
        }
    }
}
