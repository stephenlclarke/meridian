//! The desk freezes simulation while the operator reads an offer.
//! A quote never authorises a later visit or a different commander.
use super::{Action, App, KeyCode};
use crate::help::Panel;
use meridian_core::{CampaignReview, ExpeditionPort, World, navigation::SystemId};

pub(super) struct Desk {
    status: Vec<String>,
    history: Option<usize>,
    here: SystemId,
    fuel: u16,
    ports: Vec<ExpeditionPort>,
    selected: usize,
    review: Option<CampaignReview>,
    choice: Option<bool>,
    note: String,
}
impl Desk {
    fn open(w: &World) -> Option<Self> {
        let nav = w.snapshot().navigation?;
        let ports = w.expedition_ports();
        let selected = ports
            .iter()
            .position(|p| p.target == nav.system)
            .unwrap_or(0);
        nav.travel.is_none().then_some(Self {
            status: w.expedition_status(),
            history: None,
            here: nav.system,
            fuel: nav.fuel_units,
            ports,
            selected,
            review: None,
            choice: None,
            note: String::new(),
        })
    }
    pub(super) fn for_campaign(w: &World, row: &meridian_core::MissionEntry) -> Option<Self> {
        let mut desk = Self::open(w)?;
        if row.completed_before {
            desk.history = Some(0);
            return Some(desk);
        }
        if let Some(i) = desk
            .ports
            .iter()
            .position(|p| p.campaign == Some(row.id))
            .or_else(|| desk.ports.iter().position(|p| p.drive))
        {
            desk.selected = i;
        }
        Some(desk)
    }
    fn history_panel(&self) -> Panel {
        let mut panel = Panel {
            title: "Expedition history".into(),
            lines: vec![],
            footer: "Up / Down page | S return | Escape close",
        };
        for line in &self.status {
            panel.push_wrapped(line);
        }
        panel
    }
    pub(super) fn panel(&self) -> Panel {
        let mut lines = Vec::new();
        if let Some(page) = self.history {
            let mut panel = self.history_panel();
            let n = crate::help::MAX_LINES - 3;
            let pages = panel.lines.len().div_ceil(n).max(1);
            let i = page.min(pages - 1);
            panel.title = format!("Expedition history | {} / {pages}", i + 1);
            panel.lines = panel.lines.into_iter().skip(i * n).take(n).collect();
            if panel.lines.is_empty() {
                panel.lines.push("No expedition records yet.".into());
            }
            return panel;
        }
        let footer = if let Some(r) = &self.review {
            lines.push(r.title.into());
            lines.push(r.prompt.into());
            if let Some((left, right)) = r.choices {
                for (value, option) in [(false, left), (true, right)] {
                    lines.push(format!(
                        "{} {option}",
                        if self.choice == Some(value) { ">" } else { " " }
                    ));
                }
                "Left / Right choose | Enter commit | Escape cancel"
            } else {
                "Enter confirm and save | Escape cancel"
            }
        } else {
            for (i, p) in self.ports.iter().enumerate() {
                lines.push(format!(
                    "{} {} | {}",
                    if i == self.selected { ">" } else { " " },
                    p.destination,
                    if !p.reachable {
                        "Check fuel and range".into()
                    } else if p.target == self.here {
                        "Here".into()
                    } else if p.target.galaxy != self.here.galaxy {
                        format!("Galaxy {}", p.target.galaxy + 1)
                    } else {
                        format!("Next {} {:.2} LY", p.via, p.light_years)
                    }
                ));
            }
            lines.push(
                self.ports
                    .get(self.selected)
                    .map_or("No reachable route. Check fuel and fitted range.", |p| {
                        p.objective
                    })
                    .into(),
            );
            // Always keep the active countdown visible on the route page.
            lines.extend(
                self.status
                    .iter()
                    .filter(|line| line.starts_with("Spindle ") || line.starts_with("Approach "))
                    .cloned(),
            );
            lines.push("G2 Manifest / Current | G3 Voice | G4 Choir | G6 Wake | G7 Tithe".into());
            lines.push(
                "One way through G1 to G8. Reserve 228,000 CR plus fuel for a circuit.".into(),
            );
            "Up/Down select | Enter review/jump | F refuel | S history | Esc close"
        };
        if !self.note.is_empty() {
            lines.push(self.note.clone());
        }
        let mut panel = Panel {
            title: format!(
                "Expeditions | G{} S{:03} | Fuel {:.1} LY",
                self.here.galaxy + 1,
                self.here.system,
                f64::from(self.fuel) / 10.
            ),
            lines: Vec::new(),
            footer,
        };
        for line in lines {
            if line.len() > 74 {
                panel.push_wrapped(&line)
            } else {
                panel.lines.push(line)
            }
        }
        panel
    }
}
impl App {
    pub(super) fn expedition_key(&mut self, code: KeyCode, repeat: bool) -> bool {
        if self.expedition.is_none() {
            if code != KeyCode::F6
                || repeat
                || !self.game.playing()
                || self.modal_open()
                || self.paused
                || (!self.commander_open && self.menu_active())
                || self.game.session.help_review().is_some()
                || super::player_destroyed(&self.game.world)
            {
                return false;
            }
            self.clear_held_input();
            self.expedition = Desk::open(&self.game.world);
            if self.expedition.is_none() {
                self.notice
                    .set("Expeditions unavailable during travel.".into());
            }
        } else if !repeat && let Some(mut desk) = self.expedition.take() {
            use KeyCode::*;
            desk.note.clear();
            let response = match code {
                Escape | KeyB => {
                    self.request_redraw();
                    return true;
                }
                KeyS if desk.review.is_none() => {
                    desk.history = if desk.history.is_some() {
                        None
                    } else {
                        Some(0)
                    };
                    None
                }
                _ if desk.history.is_some() => {
                    let i = desk.history.unwrap_or_default();
                    let n = crate::help::MAX_LINES - 3;
                    let history = desk.history_panel();
                    desk.history = Some(match code {
                        ArrowDown => (i + 1).min(history.lines.len().saturating_sub(1) / n),
                        ArrowUp => i.saturating_sub(1),
                        _ => i,
                    });
                    None
                }
                ArrowLeft | ArrowRight
                    if desk.review.as_ref().is_some_and(|r| r.choices.is_some()) =>
                {
                    desk.choice = Some(code == ArrowRight);
                    None
                }
                Enter if desk.review.is_some() => desk
                    .review
                    .as_ref()
                    .map(|r| self.game.accept_expedition(r, desk.choice)),
                _ if desk.review.is_some() => None,
                ArrowUp | ArrowDown if !desk.ports.is_empty() => {
                    let n = desk.ports.len();
                    desk.selected = (desk.selected + if code == ArrowUp { n - 1 } else { 1 }) % n;
                    None
                }
                KeyF if self.has_berth() => Some(self.game.command(Action::Refuel)),
                Enter if desk.ports.is_empty() || !desk.ports[desk.selected].reachable => {
                    desk.note = "No route within current reach.".into();
                    None
                }
                Enter if desk.ports[desk.selected].target == desk.here => {
                    match self
                        .game
                        .world
                        .review_expedition(desk.ports[desk.selected].drive)
                    {
                        Ok(r) => desk.review = Some(r),
                        Err(e) => desk.note = e.into(),
                    }
                    None
                }
                Enter if self.has_berth() || self.commander_open => {
                    desk.note = "Launch or resume first, then use F6 in flight.".into();
                    None
                }
                Enter => Some(
                    self.game
                        .command(Action::JumpTo(desk.ports[desk.selected].target)),
                ),
                _ => None,
            };
            match response {
                Some(Ok(message)) => {
                    self.notice.set(message);
                    self.docked = None;
                }
                other => {
                    if let Some(Err(e)) = other {
                        desk.note = e;
                    }
                    self.expedition = Some(desk);
                }
            }
        }
        self.request_redraw();
        true
    }
}

#[test]
fn expedition_history_keeps_the_route_error_and_controls_visible() {
    let world = World::new_commander(8274).unwrap_or_else(|e| panic!("{e:?}"));
    let mut desk = Desk::open(&world).unwrap_or_else(|| panic!("no desk"));
    desk.status = (0..32).map(|n| format!("Decision {n}")).collect();
    desk.note = "Insufficient fuel".into();
    let p = desk.panel();
    assert!(p.lines.len() + 3 <= crate::help::MAX_LINES);
    assert!(p.lines.contains(&desk.note));
    assert!(p.footer.contains("S history"));
    desk.ports[0].reachable = false;
    assert!(
        desk.panel()
            .lines
            .iter()
            .any(|s| s.contains("Check fuel and range"))
    );
    desk.ports.clear();
    assert!(
        desk.panel()
            .lines
            .iter()
            .any(|s| s.contains("No reachable route"))
    );
    desk.history = Some(2);
    let p = desk.panel();
    assert!(p.lines.len() + 3 <= crate::help::MAX_LINES);
    assert!(p.lines.iter().any(|s| s == "Decision 31"));
}
