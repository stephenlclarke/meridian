//! Browsing freezes flight. Selection is local to the window. Opening an entry
//! delegates to the existing review or desk, never its confirmation action.
use super::{Action, App, KeyCode, Notice, expedition, player_destroyed, ui};
use crate::help::Panel;
use meridian_core::{MissionEntry, MissionState, World};

const PAGE: usize = 7;

pub(super) struct Tracking {
    id: &'static str,
    label: String,
}

#[derive(Clone, Copy)]
enum Filter {
    All,
    Active,
    Campaigns,
    Contracts,
    Training,
    Services,
    Completed,
}

impl Filter {
    const TABS: [Self; 7] = [
        Self::All,
        Self::Active,
        Self::Campaigns,
        Self::Contracts,
        Self::Training,
        Self::Services,
        Self::Completed,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active",
            Self::Campaigns => "Campaigns",
            Self::Contracts => "Contracts",
            Self::Training => "Training",
            Self::Services => "Services",
            Self::Completed => "Completed",
        }
    }
    fn includes(self, row: &MissionEntry) -> bool {
        match self {
            Self::All => true,
            Self::Active => row.state == MissionState::Active,
            Self::Campaigns => row.id.starts_with('C'),
            Self::Contracts => row.id.starts_with('G'),
            Self::Training => row.id.starts_with('T'),
            Self::Services => row.id.starts_with('W'),
            Self::Completed => row.completed_before,
        }
    }
}

pub(super) struct Manager {
    entries: Vec<MissionEntry>,
    tab: usize,
    selected: usize,
    at_berth: bool,
    message: Option<String>,
}

fn station_desk(id: &str) -> Option<ui::Request> {
    use ui::Request::*;
    Some(match id {
        "G01" => InspectEquipmentSlot("sealed-dispatch".into()),
        "G03" => InspectEquipmentSlot("bonded-freight".into()),
        "G04" => InspectEquipmentSlot("passenger-service".into()),
        "G05" => InspectEquipmentSlot("orbital-outlook".into()),
        "G08" => InspectEquipmentSlot("custody-rescue".into()),
        "G14" => InspectEquipmentSlot("orbital-evacuation".into()),
        "W01" => ReviewClinic,
        "W02" => ReviewRepair,
        "W03" => ReviewSeeds,
        "W04" => ReviewRelief,
        "W05" => ReviewRecorder(false),
        _ => return None,
    })
}
fn is_expedition(id: &str) -> bool {
    matches!(id, "C02" | "C03" | "C04" | "C05" | "C06" | "C07")
}

fn controls(id: &str) -> &'static str {
    match id {
        "C01" => "Commander V | Venn at Avenor or Sorel at Enmadan",
        "C08" => "Commander W | Wayfarer desk at the relevant berth",
        "T01" => "Shift+1 Review or debrief | Shift+2 Cancel | C Details",
        "T02" => "Shift+3 Consent | Shift+4 Reception | Shift+5 Close",
        "T03" => "Shift+6 Review or debrief | Shift+7 Close | Shift+8 Instruments",
        "T04" => "7 on Chart and Market | R Review the trade plan",
        "G02" => "I Details | T Contact | R Review | V Deliver | X Abandon",
        "G09" => "Commander J Review or receive | K Cancel",
        "G10" => "Commander Y Review | X Cancel",
        "G11" => "Commander Shift+V Review | Shift+Y End unpaid",
        "G12" => "Commander M Review | U Return unpaid",
        "G13" => "Commander R | Review or decline the contribution",
        "W01" => "2 System | K Clinic",
        "W02" => "2 System | J Repair",
        "W03" => "2 System | I Seeds",
        "W04" => "2 System | U Field relief",
        "W05" => "2 System | O Recorder | Shift+O Cancel",
        "G01" | "G03" => "5 Equipment | Opening the freight board records its first offers.",
        id if is_expedition(id) => "F6 Expeditions | Review here or plan the next leg.",
        _ => "5 Equipment | Select the mission board and review its terms.",
    }
}

impl Manager {
    fn open(world: &World, tracked: Option<&Tracking>) -> Self {
        let entries = world.mission_manager();
        let selected = tracked
            .and_then(|t| entries.iter().position(|r| r.id == t.id))
            .unwrap_or_default();
        Self {
            entries,
            tab: 0,
            selected,
            at_berth: world.current_dock_context().is_some(),
            message: None,
        }
    }
    fn visible(&self) -> impl Iterator<Item = &MissionEntry> {
        self.entries
            .iter()
            .filter(|r| Filter::TABS[self.tab].includes(r))
    }
    fn selection(&self) -> Option<&MissionEntry> {
        self.visible().nth(self.selected)
    }
    fn navigate(&mut self, key: KeyCode) {
        use KeyCode::*;
        self.message = None;
        let len = self.visible().count().max(1);
        let tabs = Filter::TABS.len();
        self.selected = match key {
            ArrowLeft | ArrowRight => {
                self.tab = (self.tab + if key == ArrowLeft { tabs - 1 } else { 1 }) % tabs;
                0
            }
            ArrowDown => (self.selected + 1) % len,
            ArrowUp => (self.selected + len - 1) % len,
            PageDown => (self.selected + PAGE).min(len - 1),
            PageUp => self.selected.saturating_sub(PAGE),
            Home => 0,
            End => len - 1,
            _ => self.selected,
        };
    }

    pub(super) fn panel(&self, tracked: Option<&Tracking>) -> Panel {
        let count = self.visible().count();
        let first = self.selected / PAGE * PAGE;
        let mut panel = Panel {
            title: format!(
                "Mission manager | {} | {} / {}",
                Filter::TABS[self.tab].name(),
                (self.selected + 1).min(count),
                count
            ),
            lines: vec![format!(
                "{} active   {} completed   |   Tracking: {}",
                self.entries
                    .iter()
                    .filter(|r| r.state == MissionState::Active)
                    .count(),
                self.entries.iter().filter(|r| r.completed_before).count(),
                tracked.map_or("None", |t| t.id)
            )],
            footer: "Left/Right filter | Up/Down select | T Track | Enter Open | Esc Close",
        };
        panel.lines.push(
            Filter::TABS
                .iter()
                .enumerate()
                .map(|(i, tab)| {
                    if i == self.tab {
                        format!("[{}]", tab.name())
                    } else {
                        tab.name().into()
                    }
                })
                .collect::<Vec<_>>()
                .join("  "),
        );
        panel.lines.push(String::new());
        let Some(row) = self.selection() else {
            panel
                .lines
                .push("No missions in this view. Use Left or Right to change filter.".into());
            panel.footer = "Left/Right filter | Esc Close";
            return panel;
        };
        for (index, r) in self.visible().enumerate().skip(first).take(PAGE) {
            let cursor = if index == self.selected { ">" } else { " " };
            let state = match r.state {
                MissionState::Active if r.completed_before => "Active again",
                MissionState::Active => "Active",
                MissionState::Guide => "Guide",
                MissionState::Complete => "Complete",
                MissionState::Closed => "Closed",
            };
            panel.lines.push(format!(
                "{cursor} {}   {:<39} {state:<13}{}",
                r.id,
                r.title,
                if tracked.is_some_and(|t| t.id == r.id) {
                    "Tracking"
                } else {
                    ""
                }
            ));
        }
        panel.lines.push(String::new());
        let heading = match row.state {
            MissionState::Complete if !row.id.starts_with('C') => "Completed | Briefing",
            MissionState::Complete => "Settlement",
            MissionState::Closed => "Closed",
            MissionState::Active => "Next",
            MissionState::Guide => "Start",
        };
        panel.push_wrapped(&format!("{heading} | {}", row.objective));
        panel.lines.push(controls(row.id).into());
        if let Some(message) = &self.message {
            panel.push_wrapped(message);
        }
        let pinned = tracked.is_some_and(|t| t.id == row.id);
        if !self.at_berth && !is_expedition(row.id) {
            panel.footer = if pinned {
                "Left/Right filter | Up/Down select | T Untrack | Esc Close"
            } else {
                "Left/Right filter | Up/Down select | T Track | Esc Close"
            };
            if self.message.is_none() {
                panel.lines.push("Dock to open this desk.".into());
            }
        } else if pinned {
            panel.footer =
                "Left/Right filter | Up/Down select | T Untrack | Enter Open | Esc Close";
        }
        if panel.lines.len() + 2 < crate::help::MAX_LINES {
            panel.lines.push(String::new());
        }
        panel
    }
}

impl App {
    pub(super) fn tracking_label(&self) -> Option<&str> {
        self.tracked.as_ref().map(|t| t.label.as_str())
    }

    fn commander_review_open(&self) -> bool {
        self.glass_review.is_some()
            || self.venn_review.is_some()
            || self.survey_review.is_some()
            || self.pell_review.is_some()
            || self.extraction_review.is_some()
            || self.isolation_review.is_some()
            || self.contribution_review.is_some()
    }

    pub(super) fn mission_manager_key(&mut self, code: KeyCode, repeat: bool) -> bool {
        use KeyCode::*;
        if self.manager.is_none() {
            if code != F5
                || repeat
                || !self.game.playing()
                || self.modal_open()
                || self.quit_failed
                || self.menu_active()
                || self.commander_review_open()
                || self.game.session.help_review().is_some()
                || player_destroyed(&self.game.world)
                || self.docked.as_ref().is_some_and(|d| d.review_pending())
            {
                return false;
            }
            self.clear_held_input();
            self.manager = Some(Manager::open(&self.game.world, self.tracked.as_ref()));
        } else if !repeat && let Some(mut manager) = self.manager.take() {
            match code {
                Escape | F5 | KeyB => {
                    self.request_redraw();
                    return true;
                }
                KeyT => {
                    if let Some(row) = manager.selection() {
                        self.tracked = if self.tracked.as_ref().is_some_and(|t| t.id == row.id) {
                            None
                        } else {
                            Some(Tracking {
                                id: row.id,
                                label: format!("F5 | {} {}", row.id, row.title),
                            })
                        };
                    }
                    if !self.notice.urgent && !self.notice.missile {
                        self.notice = Notice::default();
                    }
                    manager.message = None;
                }
                Enter if self.modifiers.is_empty() => {
                    if let Some(row) = manager.selection() {
                        match self.open_mission(row) {
                            Ok(()) => {
                                self.request_redraw();
                                return true;
                            }
                            Err(reason) => manager.message = Some(reason),
                        }
                    }
                }
                _ => manager.navigate(code),
            }
            self.manager = Some(manager);
        }
        self.request_redraw();
        true
    }

    fn open_mission(&mut self, row: &MissionEntry) -> Result<(), String> {
        let id = row.id;
        if row.state == MissionState::Closed {
            return Err("This assignment is closed.".into());
        }
        if is_expedition(id) {
            if self.paused
                || self
                    .game
                    .world
                    .snapshot()
                    .navigation
                    .is_none_or(|n| n.travel.is_some())
            {
                return Err("Resume flight or finish travel before opening Expeditions.".into());
            }
            self.expedition = expedition::Desk::for_campaign(&self.game.world, row);
            return Ok(());
        }
        if !self.has_berth() {
            return Err("Dock to open this desk.".into());
        }
        if id == "G08"
            && self.game.world.custody_rescue().is_none()
            && self
                .game
                .world
                .current_dock_context()
                .is_some_and(|dock| dock.system() != meridian_core::navigation::SystemId::CEDAMAR)
        {
            return Err("Visit the rescue office at Cedamar to start.".into());
        }
        if let Some(request) = station_desk(id) {
            let mut menu = self.new_docked_menu()?;
            if let Some(previous) = &self.docked {
                menu.copy_navigation_from(previous);
            }
            menu.open_mission_desk(&mut self.game, request)?;
            self.docked = Some(menu);
            self.commander_open = false;
            return Ok(());
        }
        let action = match id {
            "G02" => Action::MissionDetails,
            "T01" => Action::ReviewFlightLesson,
            "T02" if self.game.world.practice_needs_closure() => Action::ReviewPracticeClosure,
            "T02" if row.state == MissionState::Active => {
                if !self
                    .game
                    .world
                    .practice_reception_snapshot()
                    .is_some_and(|r| r.ready)
                {
                    return Err("Launch to fly the course or use Shift+5 to review closure.".into());
                }
                Action::ReviewPracticeReception
            }
            "T02" => Action::ReviewPractice,
            "T03" => Action::DefensiveReview,
            "T04" => Action::TradeLessonDetails,
            _ => return self.open_commander_mission(id),
        };
        let message = self.game.command(action)?;
        if let Some(menu) = self.docked.as_mut() {
            menu.close();
        }
        self.commander_open = false;
        self.notice.set(message);
        Ok(())
    }

    fn open_commander_mission(&mut self, id: &str) -> Result<(), String> {
        use KeyCode::*;
        use meridian_core::IsolationAction;
        if id == "C08" {
            self.show_station_commander();
            self.open_wayfarer_induction_review();
            return Ok(());
        }
        let previous = std::mem::take(&mut self.notice);
        if id == "G11" {
            self.isolation_review = self
                .game
                .world
                .review_isolation(IsolationAction::Return)
                .or_else(|| self.game.world.review_isolation(IsolationAction::Borrow));
        } else {
            let key = match id {
                "C01" => KeyV,
                "G09" => KeyJ,
                "G10" if self.game.world.survey_unread_loss().is_some() => KeyX,
                "G10" => KeyY,
                "G12" if self.game.world.extraction_return_due() => KeyU,
                "G12" => KeyM,
                "G13" => KeyR,
                _ => {
                    self.notice = previous;
                    return Err("No local review.".into());
                }
            };
            self.commander_key(key);
        }
        if !self.commander_review_open() {
            let reason = std::mem::replace(&mut self.notice, previous);
            return Err(reason.text.unwrap_or_else(|| {
                "No review at this berth. Check the objective and equipment.".into()
            }));
        }
        self.show_station_commander();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
