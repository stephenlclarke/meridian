//! Voss's finite Renas warrant. Each issue retains its own actor identity.
use super::{AccountEffect, AccountEvent, FlightView, ModuleSlot, World};
use crate::navigation::{DockContext, SystemId};
use crate::save::{Reader, SaveError, Writer};

mod encounter;
pub use encounter::WarrantActor;

pub const PAYMENT_TENTHS: u32 = 11_200;
const INVALID: SaveError = SaveError::InvalidState("verified hostile warrant");
const RECORD_LIMIT: usize = 128;
// A complete save retains at most one active flight hour of warrant actor motion.
const REPLAY_STEP_LIMIT: u64 = 60 * 60 * 60;
// A clean Renas relaunch can retain a command scene with all four traffic actors.
const ECM_LAUNCH_SAMPLE: usize = 18 + 29 + crate::traffic::MAX_TRAFFIC_ACTORS * 109;
// Navigation, freight and modular history each retain the dock, and freight retains the roster.
const BERTH_SAVE_BYTES: usize = 3 * DockContext::SAVE_BYTES + 25;
// A local practice sortie needs one berth and its nine-byte resource reset.
pub(super) const LOCAL_DOCK_HEADROOM: usize = BERTH_SAVE_BYTES + 9;
// Two visits with their fixed fields and option tags, three closures and the ECM departure.
const ECM_RETURN_BYTES: usize = 2 * 54 + 2 + 18 + 17 + 18 + 26 + ECM_LAUNCH_SAMPLE;
// Keep both berths, two dock events and the launch event, pending travel and the arrival journals.
pub(super) const RETURN_SAVE_HEADROOM: usize = 2 * BERTH_SAVE_BYTES
    + 3 * 9
    + 52
    + crate::navigation::CompletedJump::ENCODED_SIZE
    + 38
    + ECM_RETURN_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarrantAction {
    Accept,
    Withdraw,
    Report,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WarrantReview {
    pub action: WarrantAction,
    dock: DockContext,
    epoch: u64,
    revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Posting {
    dock: DockContext,
    tick: u64,
    revision: u64,
}
impl Posting {
    fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
        w.u64(self.revision);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            revision: r.u64()?,
        })
    }
    fn validate(self, world: &World) -> Result<(), SaveError> {
        let d = self.dock;
        if Some(d.owner()) != world.commander_id()
            || Some(d.ship()) != world.player_ship_id()
            || d.system() != SystemId::AVENOR
            || self.revision == 0
            || self.tick < d.tick()
            || self.tick > world.state.tick
        {
            return Err(INVALID);
        }
        world.jump_journal.validate_passenger_berth(d, self.tick)
    }
}
#[derive(Clone, Debug)]
struct Issue {
    encounter: encounter::Encounter,
    open: Posting,
    laser: u64,
    fuel: u16,
    close: Option<(Posting, bool)>,
}
#[derive(Clone, Default, Debug)]
pub(super) struct State {
    issues: Vec<Issue>,
    motion_steps: u64,
}

impl State {
    pub(super) fn step_growth(
        &self,
        previous: Option<crate::navigation::NavigationSnapshot>,
        current: Option<crate::navigation::NavigationSnapshot>,
        next: super::Snapshot,
        motion: Option<super::solar::Motion>,
    ) -> usize {
        if self.motion_steps >= REPLAY_STEP_LIMIT {
            return 0;
        }
        let Some(issue) = self.issues.last().filter(|i| i.close.is_none()) else {
            return 0;
        };
        let Some(nav) = current.filter(|n| n.system == SystemId::RENAS) else {
            return 0;
        };
        if previous.is_none() && !issue.encounter.has_arrival() {
            return 0;
        }
        issue.encounter.step_growth(
            previous.is_some_and(|n| n.visit == nav.visit),
            nav.visit,
            next,
            motion,
        )
    }
    pub(super) fn step(
        &mut self,
        previous: Option<crate::navigation::NavigationSnapshot>,
        current: Option<crate::navigation::NavigationSnapshot>,
        next: super::Snapshot,
        motion: Option<super::solar::Motion>,
    ) -> Result<(), SaveError> {
        if self.motion_steps >= REPLAY_STEP_LIMIT {
            return Ok(());
        }
        let Some(issue) = self.issues.last_mut().filter(|i| i.close.is_none()) else {
            return Ok(());
        };
        let Some(nav) = current.filter(|n| n.system == SystemId::RENAS) else {
            return Ok(());
        };
        if previous.is_none() && !issue.encounter.has_arrival() {
            return Ok(());
        }
        if issue.encounter.step(
            previous.is_some_and(|n| n.visit == nav.visit),
            nav.visit,
            next,
            motion,
        )? {
            self.motion_steps += 1;
        }
        Ok(())
    }
    pub(super) fn empty(&self) -> bool {
        self.issues.is_empty()
    }
    pub(super) fn occupancy(&self) -> (usize, usize) {
        (
            self.issues.len(),
            usize::from(self.issues.last().is_some_and(|i| i.close.is_none())),
        )
    }
    pub(super) fn outcome_reserve_bytes(&self) -> usize {
        // The existing outcome tag needs room for the terminal posting and paid flag.
        (DockContext::SAVE_BYTES + 2 * size_of::<u64>() + 1) * self.occupancy().1
    }
    pub(super) fn rewards(&self) -> u32 {
        self.issues
            .iter()
            .filter(|i| matches!(i.close, Some((_, true))))
            .count() as u32
            * PAYMENT_TENTHS
    }
    pub(super) fn revisions(&self) -> u64 {
        self.issues.len() as u64 + self.issues.iter().filter(|i| i.close.is_some()).count() as u64
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.issues.iter().flat_map(|i| {
            let opening = AccountEvent {
                revision: i.open.revision,
                effect: AccountEffect::ObserveFuel(i.fuel),
            };
            let closing = i.close.map(|(p, paid)| AccountEvent {
                revision: p.revision,
                effect: AccountEffect::Reward(if paid { PAYMENT_TENTHS } else { 0 }),
            });
            std::iter::once(opening).chain(closing)
        })
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u8(self.issues.len() as u8);
        for i in &self.issues {
            i.encounter.encode(w);
            i.open.encode(w);
            w.u64(i.laser);
            w.u16(i.fuel);
            w.option(i.close.as_ref(), |w, (p, paid)| {
                p.encode(w);
                w.bool(*paid);
            });
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if !(1..=RECORD_LIMIT).contains(&count) {
            return Err(INVALID);
        }
        let mut remaining_steps = REPLAY_STEP_LIMIT;
        let issues = (0..count)
            .map(|_| {
                Ok(Issue {
                    encounter: encounter::Encounter::decode(r, &mut remaining_steps)?,
                    open: Posting::decode(r)?,
                    laser: r.u64()?,
                    fuel: r.u16()?,
                    close: r.option(|r| Ok((Posting::decode(r)?, r.bool()?)))?,
                })
            })
            .collect::<Result<_, SaveError>>()?;
        Ok(Self {
            issues,
            motion_steps: REPLAY_STEP_LIMIT - remaining_steps,
        })
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let mut previous = None;
        for (ordinal, i) in self.issues.iter().enumerate() {
            i.open.validate(world)?;
            if previous
                .is_some_and(|p: Posting| p.revision >= i.open.revision || p.tick > i.open.tick)
                || i.fuel < 34
                || world
                    .modular
                    .ledger_at_revision(i.open.dock.owner().seed(), i.open.revision - 1)?
                    .fitted(ModuleSlot::laser(FlightView::Front))
                    .is_none_or(|item| item.id != i.laser || item.kind.laser_profile().is_none())
            {
                return Err(INVALID);
            }
            if let Some((p, paid)) = i.close {
                p.validate(world)?;
                if p.tick < i.open.tick || p.revision <= i.open.revision || paid {
                    return Err(INVALID);
                }
                previous = Some(p);
            } else if ordinal + 1 != self.issues.len() {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}

impl World {
    pub fn review_warrant(&self, action: WarrantAction) -> Option<WarrantReview> {
        let dock = self.current_dock_context()?;
        if dock.system() != SystemId::AVENOR {
            return None;
        }
        let account = self.commander_account.as_ref()?;
        let active = self.warrant.occupancy().1 != 0;
        match action {
            WarrantAction::Accept => {
                if active
                    || self.warrant.motion_steps >= REPLAY_STEP_LIMIT
                    || self.warrant.issues.len() >= RECORD_LIMIT
                    || !self.original_service_has_capacity()
                    || self.modular_front()?.kind.laser_profile().is_none()
                    || self.jump_reach_ly()? < 3.364975176728651
                    || account.fuel_tenths() < 34
                    || account.fuel_capacity() < 34
                {
                    return None;
                }
            }
            WarrantAction::Withdraw if active => {}
            _ => return None,
        }
        Some(WarrantReview {
            action,
            dock,
            epoch: self
                .station_command_admission(self.state.tick)
                .ok()?
                .epoch(),
            revision: account.revision(),
        })
    }
    pub fn publish_warrant<T, E: core::fmt::Display>(
        &mut self,
        review: WarrantReview,
        write: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String> {
        if self.review_warrant(review.action) != Some(review) {
            return Err("Voss's reviewed warrant is no longer available".into());
        }
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander unavailable")?;
        let paid = review.action == WarrantAction::Report;
        let next = account
            .prepare_warrant_action(paid)
            .map_err(|e| format!("Warrant account: {e:?}"))?;
        let post = Posting {
            dock: review.dock,
            tick: self.state.tick,
            revision: next.revision(),
        };
        match review.action {
            WarrantAction::Accept => candidate.warrant.issues.push(Issue {
                encounter: Default::default(),
                open: post,
                laser: self.modular_front().ok_or("Forward laser unavailable")?.id,
                fuel: account.fuel_tenths(),
                close: None,
            }),
            WarrantAction::Withdraw | WarrantAction::Report => {
                candidate
                    .warrant
                    .issues
                    .last_mut()
                    .ok_or("No current warrant")?
                    .close = Some((post, paid))
            }
        }
        candidate.commander_account = Some(next);
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let published = write(&bytes).map_err(|e| e.to_string())?;
        self.commander_account = candidate.commander_account;
        self.warrant = candidate.warrant;
        Ok(published)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn travel(w: &mut World, to: SystemId) {
        super::super::practice::tests::launch(w);
        w.request_jump(to, w.snapshot().tick).unwrap();
        let remaining = w
            .snapshot()
            .navigation
            .unwrap()
            .travel
            .unwrap()
            .remaining_ticks;
        for _ in 0..remaining {
            w.step(crate::FlightInput::default()).unwrap();
        }
    }
    #[test]
    fn warrant_existing_career_meets_two_distinct_renas_actors_and_replays_the_older_pose() {
        let bytes =
            include_bytes!("../../../../integration/g06-verified-warrant/veteran-avenor.meridian");
        let mut w = World::from_save_bytes(bytes).unwrap();
        assert_eq!(w.identified_ship_count(), 1);
        let accept = w.review_warrant(WarrantAction::Accept).unwrap();
        w.publish_warrant(accept, |_| Ok::<_, String>(())).unwrap();
        travel(&mut w, SystemId::RENAS);
        let initial = w.warrant_actor().unwrap();
        for _ in 0..30 {
            w.step(crate::FlightInput::default()).unwrap();
        }
        let seen = w.warrant_actor().unwrap();
        assert_ne!(seen.pose, initial.pose);
        let visit = w.snapshot().navigation.unwrap().visit;
        let tick = w.snapshot().tick;
        let emission = w.combat.emissions;
        assert_eq!(
            w.historic_warrant_actor(seen.id, seen.issue_revision, visit, tick, emission),
            Some(seen)
        );
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        assert_eq!(w.warrant_actor(), Some(seen));

        super::super::missiles::tests::dock(&mut w);
        assert!(w.warrant_actor().is_none());
        super::super::practice::tests::launch(&mut w);
        let relaunched = w.warrant_actor().unwrap();
        assert_eq!(relaunched.id, seen.id);
        assert!(w.snapshot().navigation.unwrap().visit > visit);
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        assert_eq!(w.warrant_actor(), Some(relaunched));

        w.request_jump(SystemId::AVENOR, w.snapshot().tick).unwrap();
        let duration = w
            .snapshot()
            .navigation
            .unwrap()
            .travel
            .unwrap()
            .remaining_ticks;
        for _ in 0..duration {
            w.step(crate::FlightInput::default()).unwrap();
        }
        super::super::missiles::tests::dock(&mut w);
        let withdraw = w.review_warrant(WarrantAction::Withdraw).unwrap();
        w.publish_warrant(withdraw, |_| Ok::<_, String>(()))
            .unwrap();
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        let next = w.review_warrant(WarrantAction::Accept).unwrap();
        w.publish_warrant(next, |_| Ok::<_, String>(())).unwrap();
        travel(&mut w, SystemId::RENAS);
        let second = w.warrant_actor().unwrap();
        assert_ne!(seen.id, second.id);
        assert_ne!(seen.issue_revision, second.issue_revision);
        assert!(
            w.historic_warrant_actor(seen.id, second.issue_revision, visit, tick, emission)
                .is_none()
        );
        assert_eq!(
            w.historic_warrant_actor(seen.id, seen.issue_revision, visit, tick, emission),
            Some(seen)
        );
        assert_eq!(w.identified_ship_count(), 1);
    }
    #[test]
    fn warrant_withdrawal_preserves_funds_and_a_new_issue_has_a_distinct_identity() {
        let mut w = World::new_commander(18132).unwrap();
        let cash = w.credits_tenths();
        let quote = w.review_warrant(WarrantAction::Accept).unwrap();
        let before = w.save_bytes().unwrap();
        assert!(
            w.publish_warrant(quote, |_| Err::<(), _>("closed store"))
                .is_err()
        );
        assert_eq!(before, w.save_bytes().unwrap());
        w.publish_warrant(quote, |_| Ok::<_, String>(())).unwrap();
        assert!(w.review_warrant(WarrantAction::Report).is_none());
        let first = w.warrant.issues[0].open.revision;
        let withdraw = w.review_warrant(WarrantAction::Withdraw).unwrap();
        w.publish_warrant(withdraw, |_| Ok::<_, String>(()))
            .unwrap();
        w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        assert!(
            w.publish_warrant(withdraw, |_| Ok::<_, String>(()))
                .is_err()
        );
        // The recorded motion from older issues still counts after withdrawal.
        w.warrant.motion_steps = REPLAY_STEP_LIMIT;
        assert!(w.review_warrant(WarrantAction::Accept).is_none());
        w.warrant.motion_steps = 0;
        let second = w.review_warrant(WarrantAction::Accept).unwrap();
        w.publish_warrant(second, |_| Ok::<_, String>(())).unwrap();
        assert!(w.warrant.issues[1].open.revision > first);
        assert_eq!(w.warrant.occupancy(), (2, 1));
        assert_eq!(w.credits_tenths(), cash);
        let mut wire = Writer::new();
        w.warrant.issues[1].open.encode(&mut wire);
        assert_eq!(w.warrant.outcome_reserve_bytes(), wire.bytes.len() + 1);
    }

    #[test]
    fn near_capacity_warrant_relaunch_leaves_room_to_return_and_withdraw() {
        use crate::{CabinGrade, ModuleAction, ModuleKind};
        let mut w = super::super::modular::funded_passenger_world();
        for kind in [ModuleKind::Ecm, ModuleKind::Cabin(CabinGrade::Economy)] {
            let tick = w.snapshot().tick;
            let purchase = w
                .review_module(ModuleAction::Purchase { kind }, tick)
                .unwrap();
            w.prepare_module(purchase, tick).unwrap().commit();
        }
        assert!(w.fitted_ecm().is_some());
        assert!(w.modular.history_active());
        let issue = w.review_warrant(WarrantAction::Accept).unwrap();
        w.publish_warrant(issue, |_| Ok::<_, String>(())).unwrap();
        travel(&mut w, SystemId::RENAS);
        assert!(w.warrant_actor().is_some());
        for tick in 0..(crate::save::MAX_MISSION_BYTES / 22 + 1) {
            w.step(crate::FlightInput {
                roll: if tick % 2 == 0 { 0.002 } else { -0.002 },
                ..Default::default()
            })
            .unwrap();
            if w.warrant_actor().is_none() {
                break;
            }
        }
        assert!(w.warrant_actor().is_none());
        let remaining = crate::save::MAX_SAVE_BYTES - w.encoded_current_size().unwrap();
        assert!(remaining > RETURN_SAVE_HEADROOM + 22);
        assert!(!w.mission_has_room(crate::save::Mission::Warrant, 22));
        assert!(w.mission_has_room(crate::save::Mission::Glass, 22));
        let bytes = w.save_bytes().unwrap();
        assert!(bytes.len() > crate::save::MAX_SAVE_BYTES);
        w = World::from_save_bytes(&bytes).unwrap();
        // Exactly two berths and the intervening fitted ECM launch remain.
        w.damage.combat_padding =
            crate::save::MAX_COMBAT_HISTORY_BYTES - w.damage.combat_budget(&w.traffic) - 27;
        super::super::missiles::tests::dock(&mut w);
        super::super::practice::tests::launch(&mut w);
        let owner = w.combat_identity().unwrap();
        let scene = w.traffic.missile_scene(
            owner.system,
            w.snapshot().tick,
            crate::traffic::SceneStage::Command(w.combat.emissions),
        );
        assert!(!scene.bodies.is_empty());
        assert!(w.warrant_actor().is_none());
        w.request_jump(SystemId::AVENOR, w.snapshot().tick).unwrap();
        // The pending return cut must still fit the same ordinary save.
        w.save_bytes().unwrap();
        let duration = w
            .snapshot()
            .navigation
            .unwrap()
            .travel
            .unwrap()
            .remaining_ticks;
        for _ in 0..duration {
            w.step(crate::FlightInput::default()).unwrap();
        }
        super::super::missiles::tests::dock(&mut w);
        w.damage.combat_padding = 0;
        let withdraw = w.review_warrant(WarrantAction::Withdraw).unwrap();
        w.publish_warrant(withdraw, |_| Ok::<_, String>(()))
            .unwrap();
        let cold = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        assert!(cold.review_warrant(WarrantAction::Withdraw).is_none());
    }

    #[test]
    fn relaunch_cannot_replace_an_unrecorded_first_arrival() {
        let mut w = World::new_commander(18134).unwrap();
        let issue = w.review_warrant(WarrantAction::Accept).unwrap();
        w.publish_warrant(issue, |_| Ok::<_, String>(())).unwrap();
        travel(&mut w, SystemId::RENAS);
        // Isolate the valid save shape left when the byte gate declines the first sighting.
        w.warrant.issues[0].encounter = Default::default();
        assert!(w.warrant_actor().is_none());
        let mut w = World::from_save_bytes(&w.save_bytes().unwrap()).unwrap();
        super::super::missiles::tests::dock(&mut w);
        super::super::practice::tests::launch(&mut w);
        assert!(w.warrant_actor().is_none());
        assert!(
            World::from_save_bytes(&w.save_bytes().unwrap())
                .unwrap()
                .warrant_actor()
                .is_none()
        );
    }
}
