//! The desk freezes simulation while the operator reads an offer.
//! A quote never authorises a later visit or a different commander.
use super::{Action, App, KeyCode};
use crate::help::Panel;
use meridian_core::{CampaignReview, ExpeditionPort, World, navigation::SystemId};

pub(super) struct Desk {
    status: Vec<String>,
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
        (!ports.is_empty() && nav.travel.is_none()).then_some(Self {
            status: w.expedition_status(),
            here: nav.system,
            fuel: nav.fuel_units,
            ports,
            selected,
            review: None,
            choice: None,
            note: String::new(),
        })
    }
    pub(super) fn panel(&self) -> Panel {
        let mut lines = Vec::new();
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
                    if p.target == self.here {
                        "Here".into()
                    } else if p.target.galaxy != self.here.galaxy {
                        format!("Galaxy {}", p.target.galaxy + 1)
                    } else {
                        format!("Next {} {:.2} LY", p.via, p.light_years)
                    }
                ));
            }
            lines.push(self.ports[self.selected].objective.into());
            lines.extend(self.status.clone());
            lines.push("G2 Manifest / Current | G3 Voice | G4 Choir | G6 Wake | G7 Tithe".into());
            lines.push(
                "One way through G1 to G8. Reserve 228,000 CR plus fuel for a circuit.".into(),
            );
            "Up / Down select | Enter review or jump | F refuel docked | Esc close"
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
            let p = &desk.ports[desk.selected];
            desk.note.clear();
            let response = match code {
                Escape | KeyB => {
                    self.request_redraw();
                    return true;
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
                ArrowUp | ArrowDown => {
                    let n = desk.ports.len();
                    desk.selected = (desk.selected + if code == ArrowUp { n - 1 } else { 1 }) % n;
                    None
                }
                KeyF if self.has_berth() => Some(self.game.command(Action::Refuel)),
                Enter if p.target == desk.here => {
                    match self.game.world.review_expedition(p.drive) {
                        Ok(r) => desk.review = Some(r),
                        Err(e) => desk.note = e.into(),
                    }
                    None
                }
                Enter if self.has_berth() || self.commander_open => {
                    desk.note = "Launch or resume first, then use F6 in flight.".into();
                    None
                }
                Enter => Some(self.game.command(Action::JumpTo(p.target))),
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
