//! Explicit testing menu; no readout or navigation grants gameplay state.
use crate::help::Panel;
use meridian_core::{ShieldGrade, World, XyzzyAction};

// Frozen presentation data from the historical XYZZY UI branch. No row grants an action.
const LEGACY_ACTIONS: &str = include_str!("xyzzy-legacy-actions.tsv");

pub fn provenance(value: meridian_core::ModuleProvenance) -> &'static str {
    match value {
        meridian_core::ModuleProvenance::StandardBirth => "Born module",
        meridian_core::ModuleProvenance::MedusaIssue { .. } => "Issued with Fleet Medusa",
        meridian_core::ModuleProvenance::Paid { .. } => "Paid module; original receipt retained",
        meridian_core::ModuleProvenance::XYZzy { .. } => "XYZZY grant; no paid purchase",
    }
}

#[derive(Default)]
pub struct Menu {
    selected: usize,
    shield_index: usize,
    catalogue_index: Option<usize>,
    pub reviewing: bool,
}

const ACTIONS: [(XyzzyAction, &str); 5] = [
    (
        XyzzyAction::MaximumMedusa,
        "Activate / refit Medusa at maximum",
    ),
    (
        XyzzyAction::MaximumSupportedHardware,
        "Refill and fit maximum equipment",
    ),
    (
        XyzzyAction::RestoreStarter,
        "Refill / refit current equipment",
    ),
    (
        XyzzyAction::ToggleUnlimitedFuel,
        "Toggle accounted unlimited fuel",
    ),
    (XyzzyAction::FitFuelScoops, "Fit Fuel Scoops only"),
];
const SHIELD_ACTION: usize = ACTIONS.len();
const MAX_TANK_ACTION: usize = SHIELD_ACTION + 1;
const ECM_FIT_ACTION: usize = MAX_TANK_ACTION + 1;
const ECM_AUTO_ACTION: usize = ECM_FIT_ACTION + 1;
const ACTION_COUNT: usize = ACTIONS.len() + 4;

impl Menu {
    pub fn action(&self) -> XyzzyAction {
        if self.selected == SHIELD_ACTION {
            XyzzyAction::FitShield(ShieldGrade::ALL[self.shield_index])
        } else if self.selected == MAX_TANK_ACTION {
            XyzzyAction::MaximumFuelStorage
        } else if self.selected == ECM_FIT_ACTION {
            XyzzyAction::FitEcm
        } else if self.selected == ECM_AUTO_ACTION {
            XyzzyAction::ToggleAutoEcm
        } else {
            ACTIONS[self.selected].0
        }
    }
    pub fn toggle_catalogue(&mut self) {
        if !self.reviewing {
            self.catalogue_index = self.catalogue_index.is_none().then_some(0);
        }
    }
    pub fn catalogue_open(&self) -> bool {
        self.catalogue_index.is_some()
    }
    pub fn select(&mut self, forward: bool) {
        if let Some(index) = &mut self.catalogue_index {
            let count = LEGACY_ACTIONS.lines().count();
            *index = (*index + if forward { 1 } else { count - 1 }) % count;
        } else if !self.reviewing {
            self.selected =
                (self.selected + if forward { 1 } else { ACTION_COUNT - 1 }) % ACTION_COUNT;
        }
    }
    pub fn select_shield(&mut self, forward: bool) {
        if !self.reviewing && !self.catalogue_open() && self.selected == SHIELD_ACTION {
            let count = ShieldGrade::ALL.len();
            self.shield_index = (self.shield_index + if forward { 1 } else { count - 1 }) % count;
        }
    }
    pub fn back(&mut self) -> bool {
        if self.catalogue_index.take().is_some() {
            false
        } else if self.reviewing {
            self.reviewing = false;
            false
        } else {
            true
        }
    }
    fn catalogue_panel(index: usize) -> Panel {
        let mut panel = Panel {
            title: "XYZZY legacy actions".into(),
            lines: vec!["Read-only reference to original actions".into()],
            footer: "Up / Down Browse | D / Escape / B Back",
        };
        if let Some(row) = LEGACY_ACTIONS.lines().nth(index) {
            let mut fields = row.split('\t');
            if let (Some(key), Some(behaviour), Some(_), Some(note)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            {
                panel.lines.push(format!(
                    "{} / {} | Original key: {key}",
                    index + 1,
                    LEGACY_ACTIONS.lines().count()
                ));
                panel.push_wrapped(behaviour);
                let note = note
                    .replace("jump_limit_ly", "jump limit in light-years")
                    .replace(
                        "xyzzy_snapshot.cash_tenths",
                        "XYZZY cash in tenths of a credit",
                    );
                panel.push_wrapped(&format!("Historical note: {note}"));
            }
        }
        panel
    }
    pub fn panel(&self, world: &World, notice: Option<&str>) -> Panel {
        if let Some(index) = self.catalogue_index {
            return Self::catalogue_panel(index);
        }
        let snapshot = world.xyzzy_snapshot();
        let mut lines = vec![snapshot.map_or("NO COMMANDER", |s| s.label).into()];
        if let Some(state) = snapshot {
            lines.push(format!(
                "Cash {}.{} CR | Fuel {} | Current reach {:.1} LY",
                state.cash_tenths / 10,
                state.cash_tenths % 10,
                if state.unlimited_fuel {
                    "UNLIMITED"
                } else {
                    "NORMAL"
                },
                state.jump_limit_ly
            ));
        }
        lines.extend(ACTIONS.iter().enumerate().map(|(i, (_, label))| {
            format!("{} {}", if i == self.selected { ">" } else { " " }, label)
        }));
        lines.push(format!(
            "{} Test shield: {} (Left/Right)",
            if self.selected == SHIELD_ACTION {
                ">"
            } else {
                " "
            },
            ShieldGrade::ALL[self.shield_index].name()
        ));
        lines.push(format!(
            "{} TEST MAX: fit all four fuel tanks",
            if self.selected == MAX_TANK_ACTION {
                ">"
            } else {
                " "
            }
        ));
        lines.push(format!(
            "{} Fit E.C.M. only",
            if self.selected == ECM_FIT_ACTION {
                ">"
            } else {
                " "
            }
        ));
        lines.push(format!(
            "{} Toggle automatic E.C.M. ({})",
            if self.selected == ECM_AUTO_ACTION {
                ">"
            } else {
                " "
            },
            if snapshot.is_some_and(|s| s.automatic_ecm) {
                "ON"
            } else {
                "OFF"
            }
        ));
        if let Some(combat) = world.combat_snapshot() {
            lines.push(format!(
                "Fitted shield: {}",
                combat.player.shield_grade.name()
            ));
        }
        if let Some(emp) = world.owned_emp().filter(|item| item.fitted) {
            lines.push(format!(
                "EMP power {} / capacity {} / recharge {}",
                emp.grades.power, emp.grades.capacity, emp.grades.recharge
            ));
        }
        if let Some(targeting) = world.fitted_targeting() {
            lines.push(format!("Fitted targeting: {}", targeting.name()));
        }
        lines.push(
            match self.action() {
                XyzzyAction::MaximumMedusa if snapshot.is_some_and(|s| !s.active) => {
                    "Issue a fully fitted Medusa. First activation sets cash to 1,000,000 CR."
                }
                XyzzyAction::MaximumMedusa => {
                    "Restore the maximum Medusa fit, fill all tanks and reload the missile rack."
                }
                XyzzyAction::ToggleUnlimitedFuel => "Switch between normal and unlimited fuel.",
                XyzzyAction::FitShield(_) => {
                    "Fits only the selected shield grade; no cash or fuel grant."
                }
                XyzzyAction::FitFuelScoops => {
                    "Fits only an eligible scoop in a free ordinary mount; no refuel."
                }
                XyzzyAction::FitEcm => {
                    "Fits only stock E.C.M. in a free ordinary mount; no refuel."
                }
                XyzzyAction::ToggleAutoEcm => {
                    "Save automatic intent; incoming NPC missiles are not yet supported."
                }
                XyzzyAction::MaximumFuelStorage => {
                    "Test-only 4 tanks; exceeds normal mounts. No active custody."
                }
                _ => "Fits maximum compatible equipment regardless of local technology.",
            }
            .into(),
        );
        if let Some(notice) = notice {
            // Bound the text like every other overlay row; the renderer clips to its card.
            lines.push(notice.chars().take(crate::help::MAX_COLUMNS).collect());
        }
        Panel {
            title: if self.reviewing {
                "XYZZY testing - confirm change"
            } else {
                "XYZZY testing"
            }
            .into(),
            lines,
            footer: if self.reviewing {
                "Enter Confirm and save | Escape / B Cancel"
            } else {
                "Up / Down Choose | Enter Review | D Legacy actions | H Help | Esc Close"
            },
        }
    }
    pub fn help(&self) -> Panel {
        if self.catalogue_open() {
            return Panel {
                title: "XYZZY legacy actions help".into(),
                lines: vec![
                    "Up / Down browses the original action inventory".into(),
                    "The historical status does not change current equipment or permissions".into(),
                    "D, Escape or B returns to the current actions".into(),
                ],
                footer: "Escape / H / ? Close help",
            };
        }
        Panel {
            title: "XYZZY testing help".into(),
            lines: [
                "Up / Down chooses; Enter reviews, then confirms; choose again after save",
                "Escape / B cancels a review, then closes this testing menu",
                "Actions publish the exact save before replacing the live commander",
                "First activation names CLARKE and SETS cash to 1,000,000 CR once",
                "Maximum SH171 Medusa: alien systems, singularity hold, 5 missiles",
                "Test shield: Left / Right chooses one grade; no paid or earned receipt",
                "TEST MAX: separate four-tank test; active contracts and fitted ECM block it",
                "Store test tanks to meet ordinary fitting limits before contracts",
                "Limited outfits keep tanks; E.C.M. needs a free mount or an existing fit",
                "Auto E.C.M. setting only; incoming NPC missiles remain unavailable",
                "Fuel mode is accounted separately; paid transactions still charge",
                "Missiles and cargo remain finite; full original parity is incomplete",
                "Close this menu first: 1 Galaxy | 2 System | 3 Showroom",
                "4 Market | 5 Equipment | Tab / Shift+Tab Next / previous screen",
                "Escape Back in station menus | H / ? Close help",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            footer: "Escape / H / ? Close help",
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_legacy_catalogue_pages_fit_and_use_drawable_glyphs() {
        let count = super::LEGACY_ACTIONS.lines().count();
        assert_eq!(count, 36);
        for index in 0..count {
            let panel = super::Menu::catalogue_panel(index);
            assert!(panel.lines.len() + 2 <= crate::help::MAX_LINES);
            assert!(
                panel
                    .lines
                    .iter()
                    .any(|line| line.contains("Original key:"))
            );
            for line in panel
                .lines
                .iter()
                .map(String::as_str)
                .chain([panel.title.as_str(), panel.footer])
            {
                assert!(line.len() <= crate::help::MAX_COLUMNS);
                for character in line.chars() {
                    assert_ne!(
                        crate::hud::glyph(character),
                        crate::hud::glyph('?'),
                        "missing glyph {character:?} at entry {} in {line}",
                        index + 1
                    );
                }
            }
        }
    }

    #[test]
    fn ecm_help_keeps_all_controls_and_footer_with_audio_line() {
        let panel = super::Menu::default().help();
        assert!(panel.lines.len() + 3 <= crate::help::MAX_LINES);
        assert!(
            panel
                .lines
                .iter()
                .all(|line| line.len() <= crate::help::MAX_COLUMNS)
        );
        assert!(
            panel
                .lines
                .iter()
                .any(|line| line.contains("incoming NPC missiles"))
        );
    }
}
