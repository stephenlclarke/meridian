//! Check shared and mission records separately before coupled combat publication.
use super::{FlightMode, PulseResources, SaveError, State, World, Writer};
use crate::flight::{NavigationState, Snapshot, combat, missiles, navigation_trade, practice};
use crate::save::{MAX_SAVE_BYTES, Mission, MissionBudget};
use crate::station_services::StationMarkets;
use crate::traffic;
fn size(encode: impl FnOnce(&mut Writer)) -> usize {
    let mut w = Writer::new();
    encode(&mut w);
    w.bytes.len()
}
fn ordinary_parts(pulse: &PulseResources, missiles: &missiles::State) -> usize {
    size(|w| {
        pulse.encode_save(w);
        missiles.encode(w);
    })
}
pub(in crate::flight) enum StepCapacity {
    Ready,
    RetryWithoutFire,
    SkipWarrant,
}

impl World {
    pub(in crate::flight) fn check_combat_history(
        &self,
        navigation: Option<NavigationState>,
        traffic: &traffic::State,
        damage: &State,
        combat: &combat::State,
    ) -> Result<(), SaveError> {
        let bytes = size(|w| {
            traffic.encode(w);
            damage.encode(w);
            combat.encode(w);
        });
        self.check_combat_bytes(bytes, navigation, traffic, damage, combat)
    }

    pub(in crate::flight) fn check_combat_bytes(
        &self,
        bytes: usize,
        navigation: Option<NavigationState>,
        traffic: &traffic::State,
        damage: &State,
        combat: &combat::State,
    ) -> Result<(), SaveError> {
        let mut reserved = 0;
        if let Some(nav) = navigation {
            let current = nav.snapshot(0);
            let lareria = crate::navigation::SystemId::LARERIA;
            if current.system == lareria || current.travel.is_some_and(|t| t.destination == lareria)
            {
                reserved += traffic.lareria_growth(self.traffic_offence(combat, lareria));
            }
            if damage.enabled && nav.dock().is_none() {
                // A launch with ECM records its own marker before the return berth.
                let launch = matches!(self.state.mode, FlightMode::Docked | FlightMode::Launching)
                    && self.fitted_ecm().is_some()
                    && damage.events.len() == self.damage.events.len();
                let entries = 1 + usize::from(launch);
                if damage.events.len() > super::MAX_EVENTS - entries {
                    return Err(SaveError::TooLarge);
                }
                reserved += 9 * entries;
                let compact = usize::from(super::EXTENDED_COUNT);
                if damage.events.len() < compact && damage.events.len() + entries >= compact {
                    reserved += 4;
                }
            }
        }
        #[cfg(test)]
        let bytes = bytes + damage.combat_padding;
        if bytes + reserved > crate::save::MAX_COMBAT_HISTORY_BYTES {
            return Err(SaveError::TooLarge);
        }
        Ok(())
    }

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
        let old = size(|w| {
            self.pulse.encode_save(w);
            self.missiles.encode(w);
        });
        self.check_combat_history(self.navigation, traffic, damage, combat)?;
        let new = ordinary_parts(pulse, missiles);
        let (ordinary, missions) =
            self.projected_budgets(practice, &self.navigation_trade, self.navigation)?;
        let total = ordinary
            .checked_sub(old)
            .and_then(|n| n.checked_add(new))
            .and_then(|n| n.checked_sub(self.pending_arrival_reserve(self.navigation, &self.ecm)))
            .and_then(|n| {
                n.checked_add(self.pending_arrival_reserve_for(
                    self.navigation,
                    &self.ecm,
                    &self.mining,
                    missiles,
                ))
            })
            .ok_or(SaveError::TooLarge)?;
        let remaining = MAX_SAVE_BYTES
            .checked_sub(total)
            .ok_or(SaveError::TooLarge)?;
        // Only changes to ordinary sections need a berth reserve. A peaceful range
        // needs one berth. Ordinary flight and any patrol need the full return.
        let peaceful_range = practice.is_some_and(practice::Practice::has_live_beacons)
            && combat.incidents == 0
            && traffic.receipt_count() == 0
            && self
                .navigation
                .is_some_and(|n| !self.traffic_offence(combat, n.snapshot(0).system));
        let reserve = if peaceful_range {
            crate::flight::warrant::LOCAL_DOCK_HEADROOM
        } else {
            crate::flight::warrant::RETURN_SAVE_HEADROOM
        };
        if total > ordinary && remaining < reserve {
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
        let old = size(|w| {
            self.pulse.encode_save(w);
            self.missiles.encode(w);
        });
        if let Err(error) = self.check_combat_history(navigation, traffic, damage, &prepared.combat)
        {
            if traffic.added_beams_since(&self.traffic) {
                return Ok(StepCapacity::RetryWithoutFire);
            }
            return Err(error);
        }
        let new = ordinary_parts(&prepared.pulse, &prepared.missiles);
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
                n.checked_add(self.pending_arrival_reserve_for(
                    navigation,
                    ecm,
                    mining,
                    &prepared.missiles,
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
        self.admit_combat_step(total, &missions, warrant_growth)
    }

    fn admit_combat_step(
        &self,
        total: usize,
        missions: &MissionBudget,
        warrant_growth: usize,
    ) -> Result<StepCapacity, SaveError> {
        if total > MAX_SAVE_BYTES {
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
fn full_warrant_skips_the_sighting_without_suppressing_fire() -> Result<(), SaveError> {
    let world = World::new_commander(1403).map_err(|_| SaveError::NoCommander)?;
    let mut missions = MissionBudget::default();
    missions.reserve(Mission::Warrant, crate::save::MAX_MISSION_BYTES)?;
    assert!(matches!(
        world.admit_combat_step(MAX_SAVE_BYTES, &missions, 1)?,
        StepCapacity::SkipWarrant
    ));
    assert!(matches!(
        world.admit_combat_step(MAX_SAVE_BYTES, &missions, 0)?,
        StepCapacity::Ready
    ));
    assert!(matches!(
        world.admit_combat_step(MAX_SAVE_BYTES + 1, &missions, 0),
        Err(SaveError::TooLarge)
    ));
    Ok(())
}
