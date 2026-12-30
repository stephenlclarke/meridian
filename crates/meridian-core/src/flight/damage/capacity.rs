//! Check shared and mission records separately before coupled combat publication.
use super::{FlightMode, MAX_SAVE_BYTES, PulseResources, SaveError, State, World, Writer};
use crate::flight::{NavigationState, Snapshot, combat, missiles, navigation_trade, practice};
use crate::save::{Mission, MissionBudget};
use crate::station_services::StationMarkets;
use crate::traffic;
fn size(encode: impl FnOnce(&mut Writer)) -> usize {
    let mut w = Writer::new();
    encode(&mut w);
    w.bytes.len()
}
fn parts(
    traffic: &traffic::State,
    damage: &State,
    combat: &combat::State,
    pulse: &PulseResources,
    missiles: &missiles::State,
) -> usize {
    size(|w| {
        traffic.encode(w);
        damage.encode(w);
        combat.encode(w);
        pulse.encode_save(w);
        missiles.encode(w);
    })
}
pub(in crate::flight) enum StepCapacity {
    Ready,
    SkipWarrant,
    RetryWithoutFire,
}

impl combat::State {
    // Pure target practice has no police response. Once combat starts, keep
    // the return margin even when later player shots miss every actor.
    pub(in crate::flight) fn discharge_reserve(&self, traffic: &traffic::State) -> usize {
        if self.incidents > 0
            || !traffic.beam_receipts().is_empty()
            || !traffic.player_hits().is_empty()
        {
            crate::flight::warrant::RETURN_SAVE_HEADROOM
        } else {
            0
        }
    }
}

impl World {
    pub(in crate::flight) fn check_fire_combat_capacity(
        &self,
        traffic: &traffic::State,
        damage: &State,
        combat: &combat::State,
        pulse: &PulseResources,
        missiles: &missiles::State,
        practice: Option<practice::Practice>,
    ) -> Result<(usize, MissionBudget), SaveError> {
        if self.commander_account.is_none() {
            return Ok((MAX_SAVE_BYTES, MissionBudget::default()));
        }
        let old = parts(
            &self.traffic,
            &self.damage,
            &self.combat,
            &self.pulse,
            &self.missiles,
        );
        let new = parts(traffic, damage, combat, pulse, missiles);
        let (ordinary, missions) =
            self.projected_budgets(practice, &self.navigation_trade, self.navigation)?;
        let total = ordinary
            .checked_sub(old)
            .and_then(|n| n.checked_add(new))
            .and_then(|n| n.checked_sub(self.pending_arrival_reserve(self.navigation, &self.ecm)))
            .and_then(|n| {
                n.checked_add(self.arrival_budget(
                    self.navigation,
                    &self.ecm,
                    &self.mining,
                    missiles,
                    traffic,
                    combat,
                ))
            })
            .ok_or(SaveError::TooLarge)?;
        let remaining = MAX_SAVE_BYTES
            .checked_sub(total)
            .ok_or(SaveError::TooLarge)?;
        // A missed discharge also grows the damage journal. Protect the
        // same return margin even when no traffic receipt was added.
        if total > ordinary && remaining < combat.discharge_reserve(traffic) {
            return Err(SaveError::TooLarge);
        }
        Ok((remaining, missions))
    }
    pub(in crate::flight) fn check_step_combat_capacity(
        &self,
        step: (Snapshot, usize),
        navigation: Option<NavigationState>,
        prepared: &missiles::PreparedStep,
        traffic: Option<&(traffic::State, StationMarkets)>,
        resources: (
            &State,
            &crate::mining::State,
            &crate::flight::emp::State,
            &crate::flight::ecm::State,
        ),
        trade: Option<&navigation_trade::State>,
    ) -> Result<StepCapacity, SaveError> {
        let (next, warrant_growth) = step;
        let (damage, mining, emp, ecm) = resources;
        if self.commander_account.is_none() {
            return Ok(StepCapacity::Ready);
        }
        let (traffic, markets) = traffic
            .map_or((&self.traffic, self.station_markets.as_ref()), |(t, m)| {
                (t, Some(m))
            });
        // Retained missile motion/loss/interception scenes can grow without another hit.
        // Compare their encoded size as well as domain events before skipping the envelope.
        let missile_growth =
            size(|w| prepared.missiles.encode(w)) > size(|w| self.missiles.encode(w));
        let journal_grows = navigation.map(NavigationState::jump_sequence)
            != self.navigation.map(NavigationState::jump_sequence);
        let feeder_growth = self.feeder_visit_growth(navigation);
        let physical_entry =
            next.mode == FlightMode::Docked && self.state.mode != FlightMode::Docked;
        let remote_entry = physical_entry
            && navigation
                .and_then(NavigationState::dock)
                .is_some_and(|d| d.origin() == crate::navigation::DockOrigin::RemoteUtilityEntry);
        if !physical_entry
            && warrant_growth == 0
            && *damage == self.damage
            && feeder_growth == 0
            && mining.unchanged_since(&self.mining)
            && !traffic.proof_grows_from(&self.traffic)
            && !missile_growth
            && !journal_grows
            && !emp.proof_grows_from(&self.emp)
            && ecm.unchanged_since(&self.ecm)
        {
            return Ok(StepCapacity::Ready);
        }
        let old = parts(
            &self.traffic,
            &self.damage,
            &self.combat,
            &self.pulse,
            &self.missiles,
        );
        let new = parts(
            traffic,
            damage,
            &prepared.combat,
            &prepared.pulse,
            &prepared.missiles,
        );
        let old_mining = size(|w| self.mining.encode(w));
        let new_mining = size(|w| mining.encode(w));
        let (ordinary, missions) = self.projected_budgets(
            prepared.practice,
            trade.unwrap_or(&self.navigation_trade),
            navigation,
        )?;
        missions.check(Mission::Isolation, feeder_growth)?;
        let mut total = ordinary
            .checked_sub(old)
            .and_then(|n| n.checked_add(new))
            .and_then(|n| n.checked_sub(old_mining))
            .and_then(|n| n.checked_add(new_mining))
            .and_then(|n| n.checked_sub(size(|w| self.emp.encode(w))))
            .and_then(|n| n.checked_add(size(|w| emp.encode(w))))
            .and_then(|n| n.checked_sub(self.ecm.encoded_len()))
            .and_then(|n| n.checked_add(ecm.encoded_len()))
            .ok_or(SaveError::TooLarge)?;
        let old = size(|w| {
            if let Some(n) = self.navigation {
                n.encode_save(w);
            }
            if let Some(m) = &self.station_markets {
                m.encode_save(w);
            }
        });
        let new = size(|w| {
            if let Some(n) = navigation {
                n.encode_save(w);
            }
            if let Some(m) = markets {
                m.encode_save(w);
            }
        });
        total = total
            .checked_sub(old)
            .and_then(|n| n.checked_add(new))
            .ok_or(SaveError::TooLarge)?;
        total = total
            .checked_sub(self.pending_arrival_reserve(self.navigation, &self.ecm))
            .and_then(|n| {
                n.checked_add(self.arrival_budget(
                    navigation,
                    ecm,
                    mining,
                    &prepared.missiles,
                    traffic,
                    &prepared.combat,
                ))
            })
            .ok_or(SaveError::TooLarge)?;
        // A physical entry adds the actual supported main-station roster. The existing
        // airborne roster is absent. Rebinding changes no freight state or variable ID size.
        if physical_entry && let Some(dock) = navigation.and_then(NavigationState::dock) {
            if self.freight_session.is_some() {
                total = total
                    .checked_add(crate::flight::mission::FreightSession::dock_roster_growth(
                        dock,
                    ))
                    .ok_or(SaveError::TooLarge)?;
            }
            if self.modular.history_active() {
                total = total
                    .checked_add(size(|w| dock.encode_save(w)))
                    .ok_or(SaveError::TooLarge)?;
            }
        }
        if remote_entry {
            total = total
                .checked_add(self.utility_berths.entry_growth())
                .ok_or(SaveError::TooLarge)?;
        }
        if journal_grows {
            if self.utility_birth.is_none()
                && navigation
                    .is_some_and(|n| n.snapshot(0).system == crate::navigation::SystemId::MAMANAR)
            {
                total = total
                    .checked_add(super::super::field_relief::Birth::EXTENSION_BYTES)
                    .ok_or(SaveError::TooLarge)?;
            }
            total = total
                .checked_add(crate::navigation::CompletedJump::ENCODED_SIZE)
                .ok_or(SaveError::TooLarge)?;
        }
        self.admit_combat_step(
            total,
            traffic.added_beams_since(&self.traffic),
            &missions,
            warrant_growth,
        )
    }

    fn admit_combat_step(
        &self,
        total: usize,
        new_beams: bool,
        missions: &MissionBudget,
        warrant_growth: usize,
    ) -> Result<StepCapacity, SaveError> {
        // A firefight must leave room to record a physical return and berth.
        let return_headroom = if new_beams {
            crate::flight::warrant::RETURN_SAVE_HEADROOM
        } else {
            0
        };
        if total > MAX_SAVE_BYTES - return_headroom {
            // Every damage entry needs an emission, a launch or a berth.
            // Reject an impossible journal without replaying every fitted
            // weapon and spend on each saturated flight tick.
            let dock = self
                .navigation
                .ok_or(SaveError::NoCommander)?
                .dock_sequence();
            let events = self.combat.emissions.saturating_add(dock.saturating_mul(2));
            if self.damage.events.len() as u64 > events {
                return Err(super::INVALID);
            }
            if new_beams {
                return Ok(StepCapacity::RetryWithoutFire);
            }
            return Err(SaveError::TooLarge);
        }
        // An optional sighting cannot suppress an otherwise valid hit.
        if missions.check(Mission::Warrant, warrant_growth).is_err() {
            return Ok(StepCapacity::SkipWarrant);
        }
        Ok(StepCapacity::Ready)
    }
}

#[test]
fn full_warrant_only_skips_the_sighting_unless_the_beam_itself_would_overflow()
-> Result<(), SaveError> {
    let world = World::new_commander(1403).map_err(|_| SaveError::NoCommander)?;
    let mut missions = MissionBudget::default();
    missions.reserve(Mission::Warrant, crate::save::MAX_MISSION_BYTES)?;
    let limit = MAX_SAVE_BYTES - crate::flight::warrant::RETURN_SAVE_HEADROOM;
    assert!(matches!(
        world.admit_combat_step(limit, true, &missions, 1)?,
        StepCapacity::SkipWarrant
    ));
    assert!(matches!(
        world.admit_combat_step(limit + 1, true, &missions, 1)?,
        StepCapacity::RetryWithoutFire
    ));
    assert!(matches!(
        world.admit_combat_step(limit + 1, false, &missions, 0)?,
        StepCapacity::Ready
    ));
    assert!(matches!(
        world.admit_combat_step(MAX_SAVE_BYTES + 1, false, &missions, 0),
        Err(SaveError::TooLarge)
    ));
    Ok(())
}
