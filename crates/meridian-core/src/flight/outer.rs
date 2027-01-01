//! Cross-galaxy expedition desks and measured encounters.
//! A save retains the input to each transition, never a writable stage number.
use super::{
    AccountEffect, AccountEvent, World,
    solar::{Anchor, State as Solar},
};
use crate::{
    FlightMode, FlightView, GlassBody, TargetIdentity,
    docking::{Basis3, RigidPose, Vec3},
    navigation::{DockContext, DockOrigin, SystemId},
    save::{Reader, SaveError, Writer},
};
use routes::{Kind, STORIES, Step};
mod field;
mod history;
mod relief;
mod routes;
mod settlement;
const PRICE: u32 = 285_000;
const MAX: usize = 384;
const INVALID: SaveError = SaveError::InvalidState("outer campaign evidence");
const GATE: u8 = 255;
const VENDORS: [u16; 8] = [164, 182, 169, 34, 221, 100, 254, 167];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Witness {
    Station(DockContext),
    Field(Anchor),
}
impl Witness {
    fn system(self) -> SystemId {
        match self {
            Self::Station(d) => d.system(),
            Self::Field(a) => a.system,
        }
    }
    fn visit(self) -> u64 {
        match self {
            Self::Station(d) => d.visit(),
            Self::Field(a) => a.visit,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    story: u8,
    index: u8,
    decision: u8,
    proof: Witness,
    tick: u64,
    revision: u64,
}
#[derive(Debug, Default, Clone)]
pub(super) struct Log {
    entries: Vec<Entry>,
    tracks: [Vec<Anchor>; 6],
}
#[derive(Clone, Debug)]
pub struct CampaignReview {
    entry: Entry,
    scope: std::sync::Arc<()>,
    pub title: &'static str,
    pub prompt: &'static str,
    pub choices: Option<(&'static str, &'static str)>,
}
#[derive(Clone, Debug)]
pub struct ExpeditionPort {
    pub campaign: Option<&'static str>,
    pub drive: bool,
    pub reachable: bool,
    pub target: SystemId,
    pub destination: &'static str,
    pub via: &'static str,
    pub objective: &'static str,
    pub light_years: f64,
}

impl Entry {
    fn step(self) -> Option<Step> {
        STORIES
            .get(self.story as usize)?
            .steps
            .get(self.index as usize)
            .copied()
    }
    fn load(&self) -> i16 {
        self.step().map_or(0, |s| s.load)
    }
    fn final_claim(self) -> bool {
        self.step().is_some_and(|s| s.action == Kind::Final)
    }
}
impl Log {
    fn records(&self, id: u8) -> impl DoubleEndedIterator<Item = Entry> + '_ {
        self.entries.iter().copied().filter(move |e| e.story == id)
    }
    fn next(&self, id: u8) -> Option<(u8, Step)> {
        self.next_at(id, u64::MAX)
    }
    fn next_at(&self, id: u8, tick: u64) -> Option<(u8, Step)> {
        let entries = &self.entries[..self.entries.partition_point(|e| e.tick <= tick)];
        let records = || entries.iter().filter(|e| e.story == id);
        let last = records().next_back();
        let branch = records()
            .rev()
            .find(|e| e.decision != 0)
            .map_or(0, |e| e.decision);
        let start = last.map_or(0, |r| usize::from(r.index) + 1);
        STORIES
            .get(id as usize)?
            .steps
            .iter()
            .copied()
            .enumerate()
            .skip(start)
            .find(|(_, s)| s.branch == 0 || s.branch == branch)
            .map(|(i, s)| (i as u8, s))
    }
    fn fee(&self, e: Entry) -> u32 {
        if !e.final_claim() {
            return 0;
        }
        if e.story == 3 {
            return self.spindle().2;
        }
        STORIES[e.story as usize].reward
    }
    pub(super) fn tonnes(&self) -> u16 {
        self.entries.iter().map(Entry::load).sum::<i16>() as u16
    }
    pub(super) fn reward(&self) -> u32 {
        self.entries.iter().map(|e| self.fee(*e)).sum()
    }
    pub(super) fn spent(&self) -> u32 {
        self.records(GATE).count() as u32 * PRICE
    }
    pub(super) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> + '_ {
        self.entries
            .iter()
            .filter(|e| e.load() != 0)
            .map(|e| (e.revision, e.load()))
    }
    pub(super) fn events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.entries.iter().map(|e| AccountEvent {
            revision: e.revision,
            effect: if e.story == GATE {
                AccountEffect::Debit(PRICE)
            } else {
                AccountEffect::Reward(self.fee(*e))
            },
        })
    }
    fn admission(&self, w: &World, id: u8, tick: u64, rev: u64) -> Result<(), &'static str> {
        let story = &STORIES[id as usize];
        if w.jump_journal.visited_systems(tick).len() < story.visits {
            return Err("Visit more distinct systems before commissioning.");
        }
        if w.station_markets
            .as_ref()
            .map_or(0, |m| m.sales_through(rev))
            < story.sales
        {
            return Err("Complete the required ordinary commodity sales in Galaxy 1.");
        }
        Ok(())
    }
}

fn fuel_stop(id: SystemId) -> bool {
    crate::station_services::fuels_without_market(id)
        || [SystemId::AVENOR, SystemId::RENAS, SystemId::LARERIA].contains(&id)
}

impl World {
    pub fn campaign_obtained(&self, id: &str) -> bool {
        STORIES
            .iter()
            .enumerate()
            .any(|(i, s)| s.id == id && self.outer.records(i as u8).any(|e| e.index > 0 || i != 0))
    }
    pub(crate) fn campaign_clue(&self, id: &str) -> bool {
        self.outer
            .entries
            .iter()
            .any(|e| e.final_claim() && STORIES[e.story as usize].clue == id)
    }
    pub fn galactic_drive_ready(&self) -> bool {
        self.outer.records(GATE).count() > self.jump_journal.crossings().count()
    }
    pub fn expedition_ports(&self) -> Vec<ExpeditionPort> {
        let Some(nav) = self.snapshot().navigation else {
            return vec![];
        };
        let from = nav.system;
        let Some(cat) = self.navigation_catalogue.as_ref() else {
            return vec![];
        };
        let Ok(chart) = crate::navigation::OriginalNavigation::for_galaxy(from.galaxy) else {
            return vec![];
        };
        let mut result = vec![];
        let reach = self
            .jump_reach_ly()
            .unwrap_or(0.)
            .min(f64::from(nav.fuel_capacity_units) / 10.);
        let mut plan = |to: SystemId, objective, drive, campaign| {
            let (target, reachable) = if from.galaxy != to.galaxy {
                (to, true)
            } else {
                match chart.route_via(
                    from,
                    to,
                    reach,
                    (nav.fuel_units, nav.fuel_capacity_units),
                    fuel_stop,
                    self.commander_account
                        .as_ref()
                        .is_some_and(|a| a.xyzzy_flags().1),
                ) {
                    Ok(path) => (path.get(1).copied().unwrap_or(from), true),
                    Err(_) => (to, false),
                }
            };
            if let (Ok(port), Ok(hop), Ok(light_years)) = (
                cat.system(to),
                cat.system(target),
                cat.travel_distance(from, target),
            ) {
                result.push(ExpeditionPort {
                    campaign,
                    drive,
                    reachable,
                    target,
                    destination: port.name,
                    via: hop.name,
                    objective,
                    light_years,
                });
            }
        };
        for (id, story) in STORIES
            .iter()
            .enumerate()
            .filter(|(_, s)| s.galaxy == from.galaxy)
        {
            if let Some((_, step)) = self.outer.next(id as u8) {
                plan(story.site(step), step.text, false, Some(story.id))
            }
        }
        if from.galaxy == 0 {
            plan(
                SystemId::AVENOR,
                "Return to Avenor for trade and outfitting",
                false,
                None,
            );
        }
        if self.galactic_drive_ready() {
            plan(
                from.next_galaxy(),
                "Consume drive on arrival. Advances one galaxy and fills the tank.",
                true,
                None,
            )
        } else {
            plan(
                SystemId {
                    galaxy: from.galaxy,
                    system: VENDORS[from.galaxy as usize],
                },
                "Buy a single-use galactic drive at the main berth for 28,500 CR.",
                true,
                None,
            )
        }
        result
    }
    pub fn review_expedition(&self, drive: bool) -> Result<CampaignReview, &'static str> {
        if self.is_paused() || !self.pulse.alive() || self.outer.entries.len() >= MAX {
            return Err("No expedition action available.");
        }
        let nav = self.snapshot().navigation.ok_or("Commander required.")?;
        let proof = if let Some(d) = self
            .current_dock_context()
            .filter(|d| d.origin() == DockOrigin::PhysicalEntry)
        {
            Witness::Station(d)
        } else {
            Witness::Field(
                self.expedition_anchor()
                    .ok_or("Use a physical orbital berth or leave the port.")?,
            )
        };
        let tick = self.state.tick;
        let revision = self
            .commander_account
            .as_ref()
            .ok_or("No account")?
            .revision()
            .checked_add(1)
            .ok_or("Account exhausted")?;
        let mut entry = Entry {
            story: GATE,
            index: 0,
            decision: 0,
            proof,
            tick,
            revision,
        };
        let mut review = CampaignReview {
            entry,
            scope: self.mining_scope.clone(),
            title: "Galactic drive",
            prompt: "Pay 28,500 CR for one crossing. Each further crossing needs a new drive.",
            choices: None,
        };
        if drive {
            if !matches!(proof, Witness::Station(_))
                || nav.system.system != VENDORS[nav.system.galaxy as usize]
                || self.galactic_drive_ready()
            {
                return Err("Dock at the listed drive vendor without another drive fitted.");
            }
            if self.credits_tenths().is_none_or(|cash| cash < PRICE) {
                return Err("Insufficient funds. Each galactic crossing costs 28,500 CR.");
            }
            return Ok(review);
        }
        for (id, story) in STORIES.iter().enumerate() {
            let id = id as u8;
            let Some((index, s)) = self.outer.next(id) else {
                continue;
            };
            if story.site(s) != nav.system {
                continue;
            }
            if s.space() != matches!(proof, Witness::Field(_)) {
                return Err(if s.space() {
                    "Launch and select the mission contact with Tab."
                } else {
                    "Dock at the main orbital for receiving."
                });
            }
            self.outer.admission(self, id, tick, revision - 1)?;
            self.outer.authorise(id, index, tick)?;
            entry.story = id;
            entry.index = index;
            if let Witness::Field(a) = proof {
                if self.flight_view() != FlightView::Front
                    || self.emp.input_blocked()
                    || self.auto_docking.is_some()
                    || self.state.motion_refusal.is_some()
                {
                    return Err("Use the forward view in manual flight.");
                }
                if self.selected_orbital_target() != Some(TargetIdentity::Glass(s.body)) {
                    return Err("Select the expedition contact with Tab.");
                }
                self.outer.contact(self, entry, s, a, true)?;
            }
            if let Kind::Decide(a, b) = s.action {
                review.choices = Some((a, b));
            }
            if s.load > 0
                && self
                    .service_snapshot()
                    .is_none_or(|m| m.used_tonnes >= m.hold_capacity_tonnes)
            {
                return Err("Free a tonne before the handover.");
            }
            review.entry = entry;
            review.title = story.title;
            review.prompt = s.text;
            return Ok(review);
        }
        Err("No operation here. Check the expedition route.")
    }
    pub fn confirm_expedition<T>(
        &mut self,
        review: &CampaignReview,
        choice: Option<bool>,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut e = review.entry;
        let current = self.review_expedition(e.story == GATE)?;
        if !std::sync::Arc::ptr_eq(&review.scope, &current.scope)
            || e.story != current.entry.story
            || e.index != current.entry.index
            || e.revision != current.entry.revision
            || e.proof.visit() != current.entry.proof.visit()
            || e.proof.system() != current.entry.proof.system()
        {
            return Err("Review expired. Reopen the current operation.".into());
        }
        e = current.entry;
        if current.choices.is_some() {
            e.decision = if choice.ok_or("Choose left or right first.")? {
                2
            } else {
                1
            }
        } else if choice.is_some() {
            return Err("Unexpected choice".into());
        }
        let mut log = self.outer.clone();
        log.entries.push(e);
        let a = self.commander_account.as_ref().ok_or("No account")?;
        let mut next = a
            .prepare_service_cargo_delta(self.outer.tonnes(), log.tonnes(), log.fee(e), e.revision)
            .ok_or("Cargo or balance limit")?;
        if e.story == GATE {
            next.pay_drive(PRICE).ok_or("Drive payment refused")?;
        }
        let previous = self.commander_account.replace(next);
        std::mem::swap(&mut self.outer, &mut log);
        let bytes = self.outer.validate(self).and_then(|_| self.save_bytes());
        let candidate = std::mem::replace(&mut self.commander_account, previous);
        std::mem::swap(&mut self.outer, &mut log);
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.outer = log;
        self.commander_account = candidate;
        self.cancel_targeting();
        self.cancel_auto_docking();
        Ok(result)
    }
}

impl World {
    pub(super) fn append_expeditions(&self, rows: &mut Vec<super::MissionEntry>) {
        for (id, story) in STORIES.iter().enumerate() {
            let id = id as u8;
            let last = self.outer.records(id).next_back();
            let done = last.is_some_and(Entry::final_claim);
            let next = if let Some((index, step)) = self.outer.next(id) {
                let port = self
                    .navigation_catalogue
                    .as_ref()
                    .and_then(|c| c.system(story.site(step)).ok())
                    .map_or("Unknown", |s| s.name);
                let mut line = if let Some(seconds) =
                    self.outer.tender_wait(id, index, self.state.tick)
                {
                    format!(
                        "Galaxy {} {port} | Resume flight. Wait {seconds} s for the final impact before the next step. {}",
                        story.galaxy + 1,
                        step.text
                    )
                } else {
                    format!("Galaxy {} {} | {}", story.galaxy + 1, port, step.text)
                };
                if step.action == Kind::Escort {
                    line.push_str(&format!(
                        " | Approach {}/120",
                        self.outer.tracks[id as usize].len()
                    ));
                } else if last.is_none() {
                    if story.visits > 1 {
                        line.push_str(&format!(" Visit {} systems.", story.visits));
                    }
                    match story.sales {
                        0 => (),
                        1 => line.push_str(" Make one sale in Galaxy 1."),
                        n => line.push_str(&format!(" Make {n} sales in Galaxy 1.")),
                    }
                }
                line
            } else {
                format!(
                    "Settlement received | {} CR",
                    last.map_or(0, |e| self.outer.fee(e) / 10)
                )
            };
            rows.push(super::MissionEntry::new(
                story.id,
                story.title,
                last.is_some() && !done,
                done,
                next,
            ));
        }
    }
}

#[cfg(test)]
mod tests;
