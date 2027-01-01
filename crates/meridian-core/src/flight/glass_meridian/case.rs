//! One original case per commander. Every cargo change joins the same account
//! history as freight. Partial tonnes reserve a whole bay tonne.
use super::{INVALID, World, clocks::ClockLineage};
use crate::{
    flight::{AccountEffect, AccountEvent, cold_chain::Contact, solar::Anchor},
    navigation::{DockOrigin, SystemId as Site},
    save::{Reader, SaveError, Writer},
};
mod evidence;
pub mod scene;
mod tender;
use tender::Trip;

const REWARD: u32 = 48_000;
const WORK: u16 = 1200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerRelease {
    Public,
    Arbitration,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassDesk {
    Audit,
    Release(Option<LedgerRelease>),
    Archive(LedgerRelease),
}
impl GlassDesk {
    pub fn title(self) -> &'static str {
        match self {
            Self::Audit => "ORIN SOREL | ENMADAN BOOKING AUDIT",
            Self::Release(_) => "ELARA VENN | RELEASE THE COMPLETE LEDGER",
            Self::Archive(_) => "ELARA VENN | ARCHIVE RECEIVING",
        }
    }
    pub fn terms(self) -> &'static str {
        match self {
            Self::Audit => {
                "One certificate. Clinic and freight paid 500 each. A 60 s clock offset hid a 30 s overlap. Keep the original 8 kg recorder."
            }
            Self::Release(None) => {
                "Left for public safety report. Right for crew arbitration. Both preserve all evidence. No payment yet."
            }
            Self::Release(Some(LedgerRelease::Public)) => {
                "Public safety report selected. Publish the complete evidence. Right switches to crew arbitration."
            }
            Self::Release(Some(LedgerRelease::Arbitration)) => {
                "Crew arbitration selected. Submit the complete evidence. Left switches to public report."
            }
            Self::Archive(LedgerRelease::Public) => {
                "Archive the original recorder and public report. Receive 4,800 CR, a regional record and commendation."
            }
            Self::Archive(LedgerRelease::Arbitration) => {
                "Archive the original recorder and arbitration ledger. Receive 4,800 CR, a regional record and commendation."
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct GlassReview {
    pub(crate) action: GlassDesk,
    at: Contact,
    revision: u64,
    epoch: u64,
}
impl GlassReview {
    pub fn action(self) -> GlassDesk {
        self.action
    }
    pub fn choose(&mut self, release: LedgerRelease) {
        if matches!(self.action, GlassDesk::Release(_)) {
            self.action = GlassDesk::Release(Some(release));
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Recovery {
    site: Anchor,
    revision: u64,
    scoop: u64,
    controls: [f32; 3],
}
#[derive(Clone, Copy, Debug)]
struct Repair {
    start: Anchor,
    end: Anchor,
    ticks: u16,
}
#[derive(Default, Clone, Debug)]
pub(in crate::flight) struct Case {
    impacts: Vec<(scene::GlassBody, tender::Strike)>,
    recorder: Option<Recovery>,
    audit: Option<Contact>,
    standard: Option<Recovery>,
    repairs: [Option<Repair>; 3],
    installed: Option<u64>,
    trips: Vec<Trip>,
    release: Option<(Contact, LedgerRelease)>,
    archive: Option<(Contact, u64)>,
    // Controls never survive a process boundary.
    arm: Option<(usize, u64, bool)>,
    pending: Option<Recovery>,
}
impl Case {
    pub(in crate::flight) fn has_evidence(&self) -> bool {
        self.started() || !self.impacts.is_empty()
    }
    pub(in crate::flight) fn started(&self) -> bool {
        self.recorder.is_some()
    }
    fn carried_kg(&self) -> u16 {
        8 * u16::from(self.started() && self.archive.is_none())
            + 1000 * u16::from(self.standard.is_some() && self.installed.is_none())
    }
    pub(in crate::flight) fn tonnes(&self) -> u16 {
        self.carried_kg().div_ceil(1000)
    }
    pub(in crate::flight) fn reward(&self) -> u32 {
        if self.archive.is_some() { REWARD } else { 0 }
    }
    pub(in crate::flight) fn mass_events(&self) -> impl Iterator<Item = (u64, i16)> {
        self.recorder
            .into_iter()
            .chain(self.standard)
            .map(|r| (r.revision, 1))
            .chain(self.installed.map(|r| (r, -1)))
            .chain(self.archive.map(|(_, r)| (r, -1)))
    }
    pub(in crate::flight) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.mass_events().map(|(revision, _)| AccountEvent {
            revision,
            effect: AccountEffect::Reward(if self.archive.is_some_and(|(_, r)| revision == r) {
                REWARD
            } else {
                0
            }),
        })
    }
    fn delivered_at(&self, tick: u64) -> bool {
        self.trips.iter().any(|t| t.received_at(tick))
    }
    fn delivered(&self) -> bool {
        self.trips.last().is_some_and(Trip::received)
    }
    fn done(&self, i: usize) -> bool {
        self.repairs[i].is_some_and(|r| r.ticks == WORK)
    }
    fn signature(&self) -> Option<LedgerRelease> {
        self.release.map(|(_, policy)| policy)
    }
}
impl World {
    pub fn glass_archive(&self) -> Option<LedgerRelease> {
        self.glass_case.archive.and(self.glass_case.signature())
    }
    pub fn glass_protected_kg(&self) -> u16 {
        self.glass_case.carried_kg()
    }
    fn clocks_measured(&self) -> Option<u64> {
        Some(
            self.glass_readings
                .read_tick(ClockLineage::Clinic)?
                .max(self.glass_readings.read_tick(ClockLineage::Freight)?),
        )
    }
    pub(in crate::flight) fn glass_case_closed(&self) -> bool {
        self.glass_case.failure().is_some() || self.glass_case.exhausted()
    }
    pub fn glass_next_step(&self) -> Option<&'static str> {
        self.glass_meridian?;
        self.clocks_measured()?;
        let c = &self.glass_case;
        if let Some(reason) = c.failure() {
            return Some(reason);
        }
        Some(if !c.started() {
            "Navidor | Scoop the detached recorder 80 m right of the disabled Harrier. Fit Fuel Scoops."
        } else if c.audit.is_none() {
            "Enmadan | V at the main orbital to show Orin Sorel the recorder and both readings."
        } else if c.standard.is_none() {
            "Enlirin | Scoop the timing standard from the open cradle. Leave one more tonne free."
        } else if c.installed.is_none() {
            "Lareria | Service each relay face for 20 s. Approach the +Z side at 50-150 m. Enter reviews and arms."
        } else if !c.delivered() {
            if c.exhausted() {
                "Clinic escort lost. Both registered crews have been used. No archive payment."
            } else {
                "Lareria | Meet the clinic tender at its cradle. Confirm launch and stay within 1,500 m until it docks."
            }
        } else if c.release.is_none() {
            "Return via Renas | Avenor | V at Venn's berth. Choose the public report or crew arbitration."
        } else if c.archive.is_none() {
            "Avenor | V again to archive the original 8 kg recorder and collect 4,800 CR."
        } else if c.signature() == Some(LedgerRelease::Public) {
            "Public report archived | Regional record and commendation issued. Paid 4,800 CR."
        } else {
            "Crew arbitration archived | Regional record and commendation issued. Paid 4,800 CR."
        })
    }
    pub fn review_glass_desk(&self) -> Result<GlassReview, &'static str> {
        let dock = self
            .current_dock_context()
            .ok_or("Dock at the receiving station.")?;
        let c = &self.glass_case;
        if self.is_paused()
            || !self.pulse.alive()
            || self.combat_snapshot().is_none_or(|s| s.player.destroyed)
            || dock.origin() != DockOrigin::PhysicalEntry
            || self.state.station != self.station_data.as_ref().map(|s| s.station_pose())
        {
            return Err("Use a living physical berth.");
        }
        let action = match dock.system() {
            Site::ENMADAN if c.started() && c.audit.is_none() => GlassDesk::Audit,
            Site::AVENOR if c.delivered() && c.archive.is_none() => c
                .signature()
                .map_or(GlassDesk::Release(None), GlassDesk::Archive),
            _ => {
                return Err(self
                    .glass_next_step()
                    .unwrap_or("Read both Renas clocks first."));
            }
        };
        Ok(GlassReview {
            action,
            at: Contact {
                dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
            revision: self
                .commander_account
                .as_ref()
                .ok_or("Commander required")?
                .revision(),
            epoch: self
                .freight_session
                .as_ref()
                .ok_or("Live berth required")?
                .epoch(),
        })
    }
    pub fn confirm_glass_desk<T>(
        &mut self,
        review: GlassReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut now = self.review_glass_desk()?;
        if let GlassDesk::Release(Some(choice)) = review.action {
            now.choose(choice);
        }
        if now.at != review.at
            || now.revision != review.revision
            || now.epoch != review.epoch
            || now.action != review.action
        {
            return Err("Review the current terms again.".into());
        }
        let mut case = self.glass_case.clone();
        match review.action {
            GlassDesk::Audit => case.audit = Some(review.at),
            GlassDesk::Release(None) => {
                return Err("Choose Left or Right before confirming.".into());
            }
            GlassDesk::Release(Some(choice)) => case.release = Some((review.at, choice)),
            GlassDesk::Archive(_) => {
                case.archive = Some((
                    review.at,
                    review.revision.checked_add(1).ok_or("Account exhausted")?,
                ))
            }
        }
        self.publish_case(case, publish)
    }
    fn publish_case<T>(
        &mut self,
        case: Box<Case>,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let old = &self.glass_case;
        let a = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        let revision = a
            .revision()
            .checked_add(u64::from(old.tonnes() != case.tonnes()))
            .ok_or("Account exhausted")?;
        let account = a
            .prepare_service_cargo_delta(old.tonnes(), case.tonnes(), case.reward(), revision)
            .ok_or("Hold or payment unavailable")?;
        let old = std::mem::replace(&mut self.glass_case, case);
        let previous = self.commander_account.replace(account);
        let bytes = self
            .glass_case
            .validate(self)
            .and_then(|_| self.save_bytes());
        let next = std::mem::replace(&mut self.glass_case, old);
        let account = std::mem::replace(&mut self.commander_account, previous);
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.glass_case = next;
        self.commander_account = account;
        Ok(result)
    }
}
