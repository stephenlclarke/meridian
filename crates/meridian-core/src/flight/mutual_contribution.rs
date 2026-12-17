//! G13. Acknowledgements belong to the actual Cedamar reserve and the commander's wallet.
use super::{AccountEffect, AccountEvent, World};
use crate::{
    navigation::{DockContext, DockOrigin, SystemId},
    save::{Reader, SaveError, Writer},
};

pub const DONATION_TENTHS: u32 = 5000;
const HOUR: u64 = 3600 * 60;
const MAX_DONATIONS: usize = 128;
const INVALID: SaveError = SaveError::InvalidState("mutual relief contribution");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContributionReview {
    dock: DockContext,
    epoch: u64,
    hour: u64,
    revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offer {
    dock: DockContext,
    tick: u64,
}

impl Offer {
    fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
        })
    }
    fn validate(self, world: &World) -> Result<(), SaveError> {
        let dock = self.dock;
        let nav = world.navigation.ok_or(INVALID)?;
        if dock.system() != SystemId::CEDAMAR
            || dock.origin() != DockOrigin::PhysicalEntry
            || Some(dock.owner()) != world.commander_id()
            || Some(dock.ship()) != world.player_ship_id()
            || dock.ship().owner() != dock.owner()
            || dock.sequence() <= 1
            || dock.sequence() > nav.dock_sequence()
            || dock.visit() > nav.snapshot(0).visit
            || dock.tick() == 0
            || dock.tick() > self.tick
            || self.tick > world.state.tick
            || world
                .current_dock_context()
                .is_some_and(|current| current.sequence() == dock.sequence() && current != dock)
        {
            return Err(INVALID);
        }
        world.jump_journal.validate_passenger_berth(dock, self.tick)
    }
}

#[derive(Debug, Clone)]
struct Donation {
    offer: Offer,
    revision: u64,
    cash_before: u32,
}

#[derive(Debug, Default, Clone)]
pub(super) struct State {
    donations: Vec<Donation>,
    declined: Option<Offer>,
}
impl State {
    pub(super) fn is_empty(&self) -> bool {
        self.donations.is_empty() && self.declined.is_none()
    }
    pub(super) fn count(&self) -> u32 {
        self.donations.len() as u32
    }
    fn available(&self, hour: u64) -> bool {
        self.donations.len() < MAX_DONATIONS
            && self.declined.is_none_or(|d| d.tick / HOUR < hour)
            && self
                .donations
                .last()
                .is_none_or(|d| d.offer.tick / HOUR < hour)
    }
    pub(super) fn account_events(&self) -> impl Iterator<Item = AccountEvent> + '_ {
        self.donations.iter().map(|d| AccountEvent {
            revision: d.revision,
            effect: AccountEffect::Contribution {
                before: d.cash_before,
            },
        })
    }
    pub(super) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let mut previous: Option<&Donation> = None;
        for donation in &self.donations {
            donation.offer.validate(world)?;
            if donation.revision == 0
                || donation.cash_before < DONATION_TENTHS
                || previous.is_some_and(|p| {
                    p.offer.tick / HOUR >= donation.offer.tick / HOUR
                        || p.revision >= donation.revision
                        || p.offer.dock.sequence() > donation.offer.dock.sequence()
                })
            {
                return Err(INVALID);
            }
            previous = Some(donation);
        }
        if let Some(d) = self.declined {
            d.validate(world)?;
            if previous.is_some_and(|p| {
                p.offer.tick / HOUR >= d.tick / HOUR || p.offer.dock.sequence() > d.dock.sequence()
            }) {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u8(self.donations.len() as u8);
        for d in &self.donations {
            d.offer.encode(w);
            w.u64(d.revision);
            w.u32(d.cash_before);
        }
        w.option(self.declined.as_ref(), |w, d| d.encode(w));
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if count > MAX_DONATIONS {
            return Err(INVALID);
        }
        let mut donations = Vec::with_capacity(count);
        for _ in 0..count {
            donations.push(Donation {
                offer: Offer::decode(r)?,
                revision: r.u64()?,
                cash_before: r.u32()?,
            });
        }
        let state = Self {
            donations,
            declined: r.option(Offer::decode)?,
        };
        if state.is_empty() {
            return Err(INVALID);
        }
        Ok(state)
    }
}
impl World {
    pub fn mutual_contribution_count(&self) -> u32 {
        self.contribution.count()
    }

    pub fn review_mutual_contribution(&self) -> Option<ContributionReview> {
        let dock = self.current_dock_context()?;
        let tick = self.state.tick;
        let hour = tick / HOUR;
        if dock.system() != SystemId::CEDAMAR
            || dock.origin() != DockOrigin::PhysicalEntry
            || !self.contribution.available(hour)
        {
            return None;
        }
        Some(ContributionReview {
            dock,
            epoch: self.station_command_admission(tick).ok()?.epoch(),
            hour,
            revision: self.commander_account.as_ref()?.revision(),
        })
    }

    /// The store publishes the full prospective save before either balance or acknowledgement changes.
    pub fn publish_mutual_contribution<T, E>(
        &mut self,
        review: ContributionReview,
        donate: bool,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<T, String>
    where
        E: core::fmt::Display,
    {
        if self.review_mutual_contribution() != Some(review) {
            return Err("This relief offer is no longer current".into());
        }
        let offer = Offer {
            dock: review.dock,
            tick: self.state.tick,
        };
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander account unavailable")?;
        let mut state = self.contribution.clone();
        let new_account = if donate {
            if !self.original_service_has_capacity() {
                return Err("Original contract reservation limit reached".into());
            }
            let next = account
                .prepare_contribution()
                .map_err(|e| format!("Contribution refused: {e:?}"))?;
            state.donations.push(Donation {
                offer,
                revision: next.revision(),
                cash_before: account.credits_tenths(),
            });
            state.declined = None;
            Some(next)
        } else {
            state.declined = Some(offer);
            None
        };
        let mut candidate =
            Self::decode_saved_world(&self.save_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        candidate.contribution = state;
        if let Some(account) = new_account {
            candidate.commander_account = Some(account);
        }
        let bytes = candidate.save_bytes().map_err(|e| e.to_string())?;
        let published = writer(&bytes).map_err(|e| e.to_string())?;
        self.commander_account = candidate.commander_account.take();
        self.contribution = candidate.contribution;
        Ok(published)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn avenor_initial_berth_cannot_issue_or_publish_a_cedamar_offer() {
        let mut world = World::new_commander(13005).unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(world.review_mutual_contribution(), None);
        let wrong_dock = world.current_dock_context().unwrap();
        let review = ContributionReview {
            dock: wrong_dock,
            epoch: world.station_command_admission(0).unwrap().epoch(),
            hour: 0,
            revision: 0,
        };
        for donate in [true, false] {
            assert!(
                world
                    .publish_mutual_contribution(review, donate, |_| -> Result<(), String> {
                        panic!("A refused offer must never reach the store")
                    })
                    .is_err()
            );
        }
        assert_eq!(before, world.save_bytes().unwrap());
        let cold = World::from_save_bytes(&before).unwrap();
        assert_eq!(cold.mutual_contribution_count(), 0);
        assert!(
            cold.unwritten_route_clue_progress()
                .unwrap()
                .earned
                .is_empty()
        );
    }

    #[test]
    fn earned_cedamar_donate_decline_and_cold_continue_join_the_wallet_and_clue() {
        let mut world = crate::flight::solar::tests::earned_cedamar(19407);
        let opening = world.save_bytes().unwrap();
        let cash = world.credits_tenths().unwrap();
        let original_records = world.original_service_occupancy();
        let hold = world.service_snapshot().unwrap().used_tonnes;
        let first = world.review_mutual_contribution().unwrap();
        assert!(
            world
                .publish_mutual_contribution(first, true, |_| Err::<(), _>("disk full"))
                .is_err()
        );
        assert_eq!(world.save_bytes().unwrap(), opening);

        let mut declined = World::from_save_bytes(&opening).unwrap();
        assert!(
            declined
                .publish_mutual_contribution(first, true, |_| Ok::<_, String>(()))
                .is_err()
        );
        let review = declined.review_mutual_contribution().unwrap();
        let declined_save = declined
            .publish_mutual_contribution(review, false, |bytes| Ok::<_, String>(bytes.to_vec()))
            .unwrap();
        let declined = World::from_save_bytes(&declined_save).unwrap();
        assert_eq!(declined.credits_tenths(), Some(cash));
        assert_eq!(declined.mutual_contribution_count(), 0);
        assert!(declined.review_mutual_contribution().is_none());
        let saved = world
            .publish_mutual_contribution(first, true, |bytes| Ok::<_, String>(bytes.to_vec()))
            .unwrap();
        assert_eq!(saved, world.save_bytes().unwrap());
        assert!(
            world
                .publish_mutual_contribution(first, true, |_| Ok::<_, String>(()))
                .is_err()
        );
        let cold = World::from_save_bytes(&saved).unwrap();
        assert_eq!(cold.credits_tenths(), Some(cash - DONATION_TENTHS));
        assert_eq!(cold.service_snapshot().unwrap().used_tonnes, hold);
        assert_eq!(cold.mutual_contribution_count(), 1);
        assert_eq!(
            cold.original_service_occupancy(),
            (original_records.0 + 1, original_records.1)
        );
        assert_eq!(
            cold.unwritten_route_clue_progress()
                .unwrap()
                .earned
                .iter()
                .filter(|clue| clue.clue_id == "mutual-contribution-family-trace")
                .count(),
            1
        );
        assert!(cold.review_mutual_contribution().is_none());

        let mut next = cold;
        while next.snapshot().tick / HOUR == first.hour {
            next.step(crate::FlightInput::default()).unwrap();
        }
        let review = next.review_mutual_contribution().unwrap();
        let saved = next
            .publish_mutual_contribution(review, true, |bytes| Ok::<_, String>(bytes.to_vec()))
            .unwrap();
        let next = World::from_save_bytes(&saved).unwrap();
        assert_eq!(next.credits_tenths(), Some(cash - 2 * DONATION_TENTHS));
        assert_eq!(next.mutual_contribution_count(), 2);
        assert_eq!(
            next.unwritten_route_clue_progress()
                .unwrap()
                .earned
                .iter()
                .filter(|c| c.clue_id == "mutual-contribution-family-trace")
                .count(),
            1
        );

        world.contribution.donations[0].cash_before += 1;
        assert!(world.save_bytes().is_err());
        world.contribution.donations[0].cash_before -= 1;
        world.contribution.donations[0].revision -= 1;
        assert!(world.save_bytes().is_err());
    }

    #[test]
    fn full_portfolio_refuses_payment_but_permits_decline_at_the_real_cedamar_board() {
        let mut world = World::new_commander(19408).unwrap();
        let trade = world
            .review_navigation_trade(crate::NavigationTradeAction::Accept, 0)
            .unwrap();
        world.prepare_navigation_trade(trade, 0).unwrap().commit();
        let flight = world
            .review_flight_reception(crate::FlightReceptionAction::Accept, 0)
            .unwrap();
        world.prepare_flight_reception(flight, 0).unwrap().commit();
        crate::flight::practice::tests::consent(&mut world);
        assert_eq!(world.original_service_occupancy(), (3, 3));
        let funded = crate::flight::equipment::tests::earned_from(world);
        let mut world = crate::flight::solar::tests::earned_cedamar_from(funded);
        let review = world.review_mutual_contribution().unwrap();
        let opening = world.save_bytes().unwrap();
        assert_eq!(world.original_service_occupancy(), (3, 3));
        let result = world.publish_mutual_contribution(review, true, |_| -> Result<(), String> {
            panic!("full portfolio wrote a save")
        });
        assert_eq!(
            result.unwrap_err(),
            "Original contract reservation limit reached"
        );
        assert_eq!(world.save_bytes().unwrap(), opening);
        world
            .publish_mutual_contribution(review, false, |_| Ok::<_, String>(()))
            .unwrap();
        assert_eq!(world.original_service_occupancy(), (3, 3));
        assert_eq!(world.mutual_contribution_count(), 0);
    }

    #[test]
    fn retained_contribution_rejects_another_station_even_with_sufficient_cash() {
        let mut world = World::new_commander(13006).unwrap();
        let account = world.commander_account.as_ref().unwrap();
        let next = account.prepare_contribution().unwrap();
        assert_eq!(next.credits_tenths(), 2200);
        assert!(next.prepare_contribution().is_err());
        let receipt = Donation {
            offer: Offer {
                dock: world.current_dock_context().unwrap(),
                tick: 0,
            },
            revision: next.revision(),
            cash_before: account.credits_tenths(),
        };
        world.commander_account = Some(next);
        world.contribution.donations.push(receipt);
        assert_eq!(world.save_bytes(), Err(INVALID));
    }

    #[test]
    fn three_held_clinic_samples_block_donation_and_survive_decline_and_continue() {
        let mut world = crate::flight::solar::tests::earned_cedamar(19407);
        let opening = world.original_service_occupancy();
        for _ in 0..3 {
            let pickup = world.review_clinic(crate::ClinicAction::Collect).unwrap();
            world.prepare_clinic(pickup).unwrap().commit();
        }
        let occupied = (opening.0 + 3, opening.1 + 3);
        assert_eq!(world.original_service_occupancy(), occupied);
        let cash = world.credits_tenths();
        let hold = world.service_snapshot().unwrap().used_tonnes;
        let review = world.review_mutual_contribution().unwrap();
        let before = world.save_bytes().unwrap();
        let refused = world.publish_mutual_contribution(review, true, |_| -> Result<(), String> {
            panic!("declined donation reached the save writer")
        });
        assert_eq!(
            refused.unwrap_err(),
            "Original contract reservation limit reached"
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        let saved = world
            .publish_mutual_contribution(review, false, |bytes| Ok::<_, String>(bytes.to_vec()))
            .unwrap();
        let cold = World::from_save_bytes(&saved).unwrap();
        assert_eq!(cold.original_service_occupancy(), occupied);
        assert_eq!(cold.cold_chain.active(), 3);
        assert_eq!(cold.credits_tenths(), cash);
        assert_eq!(cold.service_snapshot().unwrap().used_tonnes, hold);
        assert_eq!(cold.mutual_contribution_count(), 0);
        assert!(!cold.clinic_family_completed());
        assert!(cold.review_mutual_contribution().is_none());
    }
}
