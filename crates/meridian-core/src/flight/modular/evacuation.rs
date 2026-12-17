//! Original G14 passenger consent and care. Every offer is replayed against the fit at its
//! account revision. The player chooses an action, never the people or their compartments.
use super::cabins::{self, CabinGrade, PassengerIdentity, fitted_cabin};
use super::{Event, Ledger, ModuleAction, ModuleError, PassageStatus, PassengerAction, World};
use crate::navigation::{DockContext, DockOrigin, SystemId};

pub(super) const REWARD_TENTHS: u32 = 10_650;
const MAX_OFFERS: u8 = 64;
const MAX_REPLIES: u16 = 256;
// The final office visit can withdraw four superseded replies and publish four final replies.
const WITHDRAWAL_REPLIES: u16 = 8;
const BATCH: &str = "avenor-orbital-evacuation-01";
const ROSTER: [(&str, &str); 4] = [
    ("sera-venn", "Sera Venn"),
    ("tavi-noll", "Tavi Noll"),
    ("eren-pell", "Eren Pell"),
    ("mara-quill", "Mara Quill"),
];

fn people(owner: u64) -> [PassengerIdentity; 4] {
    ROSTER.map(|(person, name)| PassengerIdentity {
        owner,
        batch: BATCH,
        person,
        name,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvacuationReply {
    pub person: PassengerIdentity,
    pub cabin: Option<u64>,
    pub status: PassageStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offer {
    dock: DockContext,
    epoch: u64,
    fit_revision: u64,
    revision: u64,
    replies: [EvacuationReply; 4],
}

impl Offer {
    fn matches(self, current: Self) -> bool {
        self.dock == current.dock
            && self.epoch == current.epoch
            && self.fit_revision == current.fit_revision
            && self.replies == current.replies
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Boarding {
    revision: u64,
    dock: DockContext,
    people: [PassengerIdentity; 4],
    cabins: [u64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvacuationTerminal {
    pub revision: u64,
    pub dock: DockContext,
    pub boarding: Option<(u64, DockContext, [u64; 4])>,
    pub people: [PassengerIdentity; 4],
    pub status: PassageStatus,
}

impl EvacuationTerminal {
    pub fn clue_id(self) -> Option<&'static str> {
        (self.status == PassageStatus::Delivered)
            .then_some("l337.unwritten-route/clue/orbital-evacuation-family-trace")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvacuationSnapshot {
    pub people: [PassengerIdentity; 4],
    pub replies: Option<[EvacuationReply; 4]>,
    pub reply_is_current: bool,
    pub status: PassageStatus,
    pub cabins: Option<[u64; 4]>,
    pub terminal: Option<EvacuationTerminal>,
    pub loss: Option<super::PassengerLossReceipt<4>>,
}

#[derive(Default)]
pub(super) struct Evacuation {
    status: PassageStatus,
    offers: u8,
    reply_count: u16,
    offer: Option<Offer>,
    offer_expired: bool,
    aboard: Option<Boarding>,
    terminal: Option<EvacuationTerminal>,
    pub(super) events: u64,
}

impl Evacuation {
    pub(super) fn loss(&self, world: &World) -> Option<super::PassengerLossReceipt<4>> {
        let board = self.aboard?;
        let mut loss = world.original_passenger_hull_loss(
            board.revision,
            board.dock,
            board.people,
            board.cabins,
        )?;
        let mut order = [0, 1, 2, 3];
        order.sort_by_key(|&i| board.people[i].person);
        loss.people = order.map(|i| board.people[i]);
        loss.cabins = order.map(|i| board.cabins[i]);
        Some(loss)
    }

    pub(super) fn validate_loss(&self, world: &World) -> Result<(), crate::save::SaveError> {
        if self.aboard.is_some() && self.loss(world).is_none() {
            return Err(crate::save::SaveError::InvalidState(
                "original evacuation carrier loss",
            ));
        }
        Ok(())
    }

    pub(super) fn expire_conflicting_offer(&mut self, occupied: &[u64]) {
        if self.status == PassageStatus::Accepted
            && self.offer.is_some_and(|offer| {
                offer
                    .replies
                    .iter()
                    .any(|reply| reply.cabin.is_some_and(|id| occupied.contains(&id)))
            })
        {
            self.offer_expired = true;
        }
    }

    pub(super) fn occupant(&self, item: u64) -> Option<PassengerIdentity> {
        let boarding = self.aboard?;
        let index = boarding.cabins.iter().position(|&id| id == item)?;
        Some(boarding.people[index])
    }

    pub(super) fn occupied(&self, item: u64) -> bool {
        self.occupant(item).is_some()
    }

    pub(super) fn reward(&self) -> u32 {
        if self.status == PassageStatus::Delivered {
            REWARD_TENTHS
        } else {
            0
        }
    }

    pub(super) fn has_withdrawal_room(&self) -> bool {
        self.offers < MAX_OFFERS && self.reply_count <= MAX_REPLIES - WITHDRAWAL_REPLIES
    }

    fn record_offer(&mut self, offer: Offer) -> Result<(), ModuleError> {
        let status = offer.replies[0].status;
        if !self.has_withdrawal_room() {
            return Err(ModuleError::Capacity);
        }
        if let Some(previous) = self.offer {
            let withdrawn = previous.dock != offer.dock
                || previous.epoch != offer.epoch
                || previous.fit_revision != offer.fit_revision;
            for (prior, current) in previous.replies.iter().zip(offer.replies) {
                if withdrawn
                    || (prior.status == PassageStatus::Accepted && prior.cabin != current.cabin)
                {
                    self.reply_count += 1;
                }
            }
        }
        self.reply_count += 4;
        self.offers += 1;
        self.offer = Some(offer);
        self.offer_expired = false;
        self.status = status;
        Ok(())
    }

    pub(super) fn validate_context(&self, world: &World, event: Event) -> Result<(), ModuleError> {
        let ModuleAction::OrbitalEvacuation(action) = event.action else {
            return Err(ModuleError::PassageConsent);
        };
        if action != PassengerAction::Receive
            && (cabins::receipt_fuel(event.item).is_none()
                || cabins::receipt_epoch(event.item)
                    > world
                        .freight_session
                        .as_ref()
                        .ok_or(ModuleError::NoCommander)?
                        .epoch())
        {
            return Err(ModuleError::PassageConsent);
        }
        // Stock and exchanged hulls can share the public ship ordinal. Resolve their actual
        // identity at the offer, boarding and care account revisions.
        let origin = match action {
            PassengerAction::Board => self.offer.map(|offer| offer.revision),
            PassengerAction::Cancel | PassengerAction::Receive => {
                self.aboard.map(|board| board.revision)
            }
            PassengerAction::RequestReplies => None,
        };
        if origin
            .is_some_and(|rev| world.xyzzy.medusa_at(rev) != world.xyzzy.medusa_at(event.revision))
        {
            return Err(ModuleError::PassageConsent);
        }
        if action == PassengerAction::Receive {
            let board = self.aboard.ok_or(ModuleError::PassageConsent)?;
            if event.dock.origin() != DockOrigin::PhysicalEntry
                || event.dock.sequence() <= board.dock.sequence()
                || event.dock.visit() <= board.dock.visit()
                || !world
                    .jump_journal
                    .direct_leg_revisions(board.dock, event.dock)
                    .any(|r| {
                        r > board.revision
                            && r <= event.revision
                            && !world.xyzzy.unlimited_fuel_at(r)
                    })
            {
                return Err(ModuleError::BerthRequired);
            }
        }
        Ok(())
    }
}

pub(super) fn receipt_data(world: &World, action: PassengerAction) -> Result<u64, ModuleError> {
    // A preboarding withdrawal issues a final offer at the actual current Avenor office.
    let evidence = if action == PassengerAction::Cancel {
        PassengerAction::RequestReplies
    } else {
        action
    };
    cabins::receipt_data(world, evidence)
}

impl Ledger {
    fn evacuation_offer(
        &self,
        event: Event,
        withdraw: bool,
        promised: Option<Offer>,
    ) -> Result<Offer, ModuleError> {
        if event.dock.system() != SystemId::AVENOR {
            return Err(ModuleError::BerthRequired);
        }
        let fuel = cabins::receipt_fuel(event.item).ok_or(ModuleError::PassageConsent)?;
        let mut free = self
            .items
            .iter()
            .filter(|item| fitted_cabin(item).is_some_and(CabinGrade::supports_awake))
            .filter(|item| {
                !self.passage.occupied(item.id)
                    && !self.outlook.occupied(item.id)
                    && !self.rescue.reserved(item.id)
            })
            .map(|item| item.id);
        let cabins: [Option<u64>; 4] = match promised {
            Some(offer) => offer.replies.map(|reply| {
                reply
                    .cabin
                    .filter(|id| free.clone().any(|available| available == *id))
            }),
            None => std::array::from_fn(|_| free.next()),
        };
        let accepted = cabins.iter().all(Option::is_some)
            && fuel >= crate::freight::g02::DEPARTURE_FUEL_TENTHS
            && self.jump_reach_ly() >= crate::freight::g02::ROUTE_DISTANCE_LY;
        let status = if withdraw {
            PassageStatus::Cancelled
        } else if accepted {
            PassageStatus::Accepted
        } else {
            PassageStatus::Refused
        };
        let people = people(event.dock.owner().seed());
        Ok(Offer {
            revision: event.revision,
            dock: event.dock,
            epoch: cabins::receipt_epoch(event.item),
            fit_revision: self.revision,
            replies: std::array::from_fn(|i| EvacuationReply {
                person: people[i],
                cabin: cabins[i],
                status,
            }),
        })
    }

    pub(super) fn apply_evacuation(
        &mut self,
        event: Event,
        action: PassengerAction,
    ) -> Result<(), ModuleError> {
        if self.evacuation.terminal.is_some() {
            return Err(ModuleError::PassageClosed);
        }
        match action {
            PassengerAction::RequestReplies if self.evacuation.aboard.is_none() => {
                let offer = self.evacuation_offer(event, false, None)?;
                self.evacuation.record_offer(offer)?;
            }
            PassengerAction::Board if self.evacuation.aboard.is_none() => {
                let original = self.evacuation.offer.ok_or(ModuleError::PassageConsent)?;
                let current = self.evacuation_offer(event, false, Some(original))?;
                if self.evacuation.offer_expired
                    || !original.matches(current)
                    || !current
                        .replies
                        .iter()
                        .all(|reply| reply.status == PassageStatus::Accepted)
                {
                    return Err(ModuleError::PassageConsent);
                }
                let [Some(a), Some(b), Some(c), Some(d)] = current.replies.map(|reply| reply.cabin)
                else {
                    return Err(ModuleError::PassageConsent);
                };
                let reserved = [a, b, c, d];
                self.passage.expire_conflicting_offer(&reserved);
                self.outlook.expire_conflicting_offer(&reserved);
                self.evacuation.aboard = Some(Boarding {
                    revision: event.revision,
                    dock: event.dock,
                    people: current.replies.map(|reply| reply.person),
                    cabins: reserved,
                });
                self.evacuation.status = PassageStatus::Aboard;
            }
            PassengerAction::Receive | PassengerAction::Cancel => {
                let receiving = action == PassengerAction::Receive;
                let destination = if receiving {
                    SystemId::RENAS
                } else {
                    SystemId::AVENOR
                };
                if event.dock.system() != destination {
                    return Err(ModuleError::BerthRequired);
                }
                let people = people(event.dock.owner().seed());
                let boarding = self.evacuation.aboard;
                if let Some(board) = boarding {
                    if people != board.people
                        || board.dock.ship() != event.dock.ship()
                        || (receiving && event.item != 0)
                    {
                        return Err(ModuleError::PassageConsent);
                    }
                } else if !receiving && self.evacuation.offer.is_some() {
                    let final_offer = self.evacuation_offer(event, true, None)?;
                    // The terminal event owns the final offer and all four withdrawals. This
                    // also closes an older waiting save that already spent its request budget.
                    self.evacuation.offer = Some(final_offer);
                } else {
                    return Err(ModuleError::PassageConsent);
                }
                let status = if receiving {
                    PassageStatus::Delivered
                } else {
                    PassageStatus::Cancelled
                };
                self.evacuation.terminal = Some(EvacuationTerminal {
                    revision: event.revision,
                    dock: event.dock,
                    boarding: boarding.map(|b| (b.revision, b.dock, b.cabins)),
                    people,
                    status,
                });
                self.evacuation.aboard = None;
                self.evacuation.status = status;
            }
            _ => return Err(ModuleError::PassageConsent),
        }
        self.evacuation.events += 1;
        Ok(())
    }
}

impl World {
    pub fn evacuation_passengers(&self) -> Option<EvacuationSnapshot> {
        let account = self.commander_account.as_ref()?;
        let ledger = self.modular.ledger(self, account).ok()?;
        let state = &ledger.evacuation;
        let reply_is_current = !state.offer_expired
            && matches!(
                state.status,
                PassageStatus::Accepted | PassageStatus::Refused
            )
            && self.current_dock_context().is_some_and(|dock| {
                let Ok(item) = receipt_data(self, PassengerAction::RequestReplies) else {
                    return false;
                };
                let event = Event {
                    xyzzy: false,
                    action: ModuleAction::OrbitalEvacuation(PassengerAction::RequestReplies),
                    item,
                    dock,
                    tick: self.state.tick,
                    revision: account.revision(),
                };
                state
                    .offer
                    .and_then(|original| {
                        let promised =
                            (state.status == PassageStatus::Accepted).then_some(original);
                        let fresh = ledger.evacuation_offer(event, false, promised);
                        fresh.ok().map(|current| (original, current))
                    })
                    .is_some_and(|(a, b)| {
                        a.matches(b)
                            && self.xyzzy.medusa_at(a.revision) == self.xyzzy_medusa_active()
                    })
            });
        let loss = state.loss(self);
        Some(EvacuationSnapshot {
            loss,
            people: people(self.commander_id()?.seed()),
            replies: state.offer.map(|o| o.replies),
            reply_is_current,
            status: if loss.is_some() {
                PassageStatus::Lost
            } else {
                state.status
            },
            cabins: state.aboard.map(|b| b.cabins),
            terminal: state.terminal,
        })
    }
}

#[cfg(test)]
pub(super) mod tests;
