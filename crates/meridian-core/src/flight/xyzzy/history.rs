//! Replay independently validated transaction receipts from the ordinary birth account.
use super::{INVALID, STARTING_CREDITS_TENTHS, State, World};
use crate::flight::persistence::Commerce;
use crate::save::SaveError;
#[derive(Debug, Clone, Copy)]
pub(crate) struct AccountEvent {
    pub(crate) revision: u64,
    pub(crate) effect: AccountEffect,
}
#[derive(Debug, Clone, Copy)]
pub(crate) enum AccountEffect {
    Debit(u32),
    Contribution { before: u32 },
    Reward(u32),
    ObserveFuel(u16),
    Bond { fuel: u16, paid: u32 },
    Sale { bid: u32, credited: u32 },
    Refill { units: u16, paid: u32 },
    TankFit { count: u8, paid: u32 },
    Solar { before: u16, units: u16 },
    Jump(u16),
    Galactic,
    Secret(usize),
    SecretRefill(usize),
}
struct AccountPrefix {
    cash: u32,
    fuel: u16,
    capacity: u16,
    spent: u64,
    unlimited: bool,
}

impl State {
    fn apply_secret_prefix(
        &self,
        index: usize,
        world: &World,
        cash: &mut u32,
        fuel: &mut u16,
        capacity: u16,
        spent: u64,
    ) -> Result<bool, SaveError> {
        let r = self.records.get(index).ok_or(INVALID)?;
        let expected_spent = world.jump_journal.spent_at(r.dock, r.tick)?;
        let deferred = r.action.fits_maximum_tanks();
        let refill = r.action.refills(r.unlimited_fuel) && !deferred;
        let expected_added = if refill {
            capacity.checked_sub(*fuel).ok_or(INVALID)?
        } else {
            0
        };
        if r.fuel_spent != spent
            || r.fuel_spent != expected_spent
            || (!deferred && r.fuel_added != expected_added)
            || (index == 0 && r.cash_before_reset != Some(*cash))
        {
            return Err(INVALID);
        }
        if index == 0 {
            *cash = STARTING_CREDITS_TENTHS;
        }
        if refill {
            *fuel = capacity;
        }
        Ok(r.unlimited_fuel)
    }
    pub(super) fn validate_account_prefix(
        &self,
        world: &World,
        account: &crate::freight::g02::CommanderAccount,
        commerce: &Commerce<'_>,
    ) -> Result<u128, SaveError> {
        let mut supplied = 0;
        let mut events = commerce.markets.ok_or(INVALID)?.account_events();
        events.extend(
            world
                .cargo_intakes(commerce.modular)
                .into_iter()
                .map(|entry| AccountEvent {
                    revision: entry.revision,
                    effect: AccountEffect::Debit(0),
                }),
        );
        events.extend(
            commerce
                .modular
                .account_events(world.combat_identity().ok_or(INVALID)?.owner)?,
        );
        events.extend(
            commerce.modular.extra_capacity_account_events(
                &world.freight_session.as_ref().ok_or(INVALID)?.state,
            ),
        );
        events.extend(commerce.emp.account_events()?);
        events.extend(commerce.ammunition.account_events());
        events.extend(account.equipment_state().account_event());
        events.extend(
            world
                .freight_session
                .as_ref()
                .ok_or(INVALID)?
                .state
                .account_events(),
        );
        events.extend(
            self.records
                .iter()
                .enumerate()
                .filter(|(_, record)| record.action.fits_maximum_tanks())
                .map(|(index, record)| AccountEvent {
                    revision: record.end_revision,
                    effect: AccountEffect::SecretRefill(index),
                }),
        );
        events.extend(world.contribution.account_events());
        events.extend(world.isolation.iter().flat_map(|s| s.events()));
        events.extend(world.pell.iter().flat_map(|s| s.events()));
        events.extend(world.extraction.iter().flat_map(|s| s.events()));
        events.extend(world.survey.iter().flat_map(|s| s.account_events()));
        events.extend(world.warrant.account_events());
        events.extend(world.jump_journal.account_events());
        events.extend(world.cold_chain.account_events());
        events.extend(world.seeds.account_events());
        events.extend(world.repair_loop.account_events());
        events.extend(world.field_relief.account_events());
        events.extend(world.record_recovery.account_events());
        events.extend(world.c08.account_events());
        events.extend(world.glass_case.account_events());
        events.extend(world.outer.events());
        events.extend(world.solar.receipts().map(|receipt| AccountEvent {
            revision: receipt.revision,
            effect: AccountEffect::Solar {
                before: receipt.before,
                units: receipt.added,
            },
        }));
        events.extend(
            self.records
                .iter()
                .enumerate()
                .map(|(index, r)| AccountEvent {
                    revision: r.revision,
                    effect: AccountEffect::Secret(index),
                }),
        );
        events.sort_unstable_by_key(|event| event.revision);
        let mut prefix = AccountPrefix {
            cash: 7200,
            fuel: crate::navigation::FUEL_CAPACITY,
            capacity: crate::navigation::FUEL_CAPACITY,
            spent: 0,
            unlimited: false,
        };
        let mut previous = 0;
        let mut solar_anchors = world.solar.opening_fuel_anchors().peekable();
        for event in events {
            if event.revision <= previous || event.revision > account.revision() {
                return Err(INVALID);
            }
            while let Some((revision, opening)) = solar_anchors.peek().copied() {
                if revision >= event.revision {
                    break;
                }
                if revision < previous || opening != prefix.fuel {
                    return Err(INVALID);
                }
                let _ = solar_anchors.next();
            }
            if !world
                .field_relief
                .accepts_opening_fuel(event.revision, prefix.fuel)
                || !world
                    .record_recovery
                    .accepts_fuel(event.revision, prefix.fuel)
            {
                return Err(INVALID);
            }
            if matches!(event.effect, AccountEffect::Galactic) {
                supplied += u128::from(prefix.capacity - prefix.fuel);
            }
            prefix = self.replay_account_effect(event.effect, world, prefix)?;
            if !world
                .c08
                .exchange
                .accepts_balance(event.revision, prefix.cash)
            {
                return Err(INVALID);
            }
            previous = event.revision;
        }
        for (revision, opening) in solar_anchors {
            if revision < previous || revision > account.revision() || opening != prefix.fuel {
                return Err(INVALID);
            }
        }
        if prefix.cash != account.credits_tenths()
            || prefix.fuel != account.fuel_tenths()
            || prefix.capacity != account.fuel_capacity()
            || prefix.spent != world.navigation.ok_or(INVALID)?.fuel_spent()
        {
            return Err(INVALID);
        }
        Ok(supplied)
    }

    fn replay_account_effect(
        &self,
        effect: AccountEffect,
        world: &World,
        prefix: AccountPrefix,
    ) -> Result<AccountPrefix, SaveError> {
        let AccountPrefix {
            mut cash,
            mut fuel,
            mut capacity,
            mut spent,
            mut unlimited,
        } = prefix;
        match effect {
            AccountEffect::Debit(paid) => cash = cash.checked_sub(paid).ok_or(INVALID)?,
            AccountEffect::Contribution { before } => {
                if cash != before {
                    return Err(INVALID);
                }
                cash = cash
                    .checked_sub(crate::flight::mutual_contribution::DONATION_TENTHS)
                    .ok_or(INVALID)?;
            }
            AccountEffect::Reward(credit) => cash = cash.checked_add(credit).ok_or(INVALID)?,
            AccountEffect::Bond {
                fuel: observed,
                paid,
            } => {
                if observed != fuel {
                    return Err(INVALID);
                }
                cash = cash.checked_sub(paid).ok_or(INVALID)?;
            }
            AccountEffect::ObserveFuel(observed) => {
                if observed != fuel {
                    return Err(INVALID);
                }
            }
            AccountEffect::Sale { bid, credited } => {
                let after = cash.saturating_add(bid);
                if after - cash != credited {
                    return Err(INVALID);
                }
                cash = after;
            }
            AccountEffect::Refill { units, paid } => {
                if units != capacity.checked_sub(fuel).ok_or(INVALID)?
                    || paid != u32::from(units) * crate::station_services::FUEL_PRICE_TENTHS
                {
                    return Err(INVALID);
                }
                cash = cash.checked_sub(paid).ok_or(INVALID)?;
                fuel = capacity;
            }
            AccountEffect::TankFit { count, paid } => {
                capacity = crate::navigation::fuel_capacity(count);
                if fuel > capacity {
                    return Err(INVALID);
                }
                cash = cash.checked_sub(paid).ok_or(INVALID)?;
            }
            AccountEffect::Solar { before, units } => {
                if fuel != before || units == 0 {
                    return Err(INVALID);
                }
                fuel = fuel
                    .checked_add(units)
                    .filter(|&value| value <= capacity)
                    .ok_or(INVALID)?;
            }
            AccountEffect::Galactic => fuel = capacity,
            AccountEffect::Jump(debit) => {
                if fuel < debit {
                    return Err(INVALID);
                }
                spent = spent.checked_add(u64::from(debit)).ok_or(INVALID)?;
                if !unlimited {
                    fuel -= debit;
                }
            }
            AccountEffect::Secret(index) => {
                unlimited =
                    self.apply_secret_prefix(index, world, &mut cash, &mut fuel, capacity, spent)?;
            }
            AccountEffect::SecretRefill(index) => {
                let record = self.records.get(index).ok_or(INVALID)?;
                if capacity != crate::navigation::MAX_FUEL_CAPACITY
                    || record.fuel_added != capacity.checked_sub(fuel).ok_or(INVALID)?
                {
                    return Err(INVALID);
                }
                fuel = capacity;
            }
        }
        Ok(AccountPrefix {
            cash,
            fuel,
            capacity,
            spent,
            unlimited,
        })
    }
}
