//! Preflight the existing whole-save byte limit before coupled combat publication.
use super::{FlightMode, MAX_SAVE_BYTES, PulseResources, SaveError, State, World, Writer};
use crate::flight::{NavigationState, Snapshot, combat, missiles, navigation_trade, practice};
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
    practice: Option<practice::Practice>,
) -> usize {
    size(|w| {
        traffic.encode(w);
        damage.encode(w);
        combat.encode(w);
        pulse.encode_save(w);
        missiles.encode(w);
        w.option(practice.as_ref(), |w, p| p.encode_reception(w));
        w.option(practice.as_ref(), |w, p| p.encode(w));
        w.option(practice.and_then(|p| p.ordinary_hit).as_ref(), |w, h| {
            h.encode(w)
        });
    })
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
    ) -> Result<usize, SaveError> {
        if self.commander_account.is_none() {
            return Ok(MAX_SAVE_BYTES);
        }
        let old = parts(
            &self.traffic,
            &self.damage,
            &self.combat,
            &self.pulse,
            &self.missiles,
            self.practice,
        );
        let new = parts(traffic, damage, combat, pulse, missiles, practice);
        let total = self
            .encoded_current_size()?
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
        if traffic.added_beams_since(&self.traffic)
            && remaining < crate::flight::warrant::RETURN_SAVE_HEADROOM
        {
            return Err(SaveError::TooLarge);
        }
        Ok(remaining)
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
    ) -> Result<(), SaveError> {
        let (next, warrant_growth) = step;
        let (damage, mining, emp, ecm) = resources;
        if self.commander_account.is_none() {
            return Ok(());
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
            return Ok(());
        }
        let old = parts(
            &self.traffic,
            &self.damage,
            &self.combat,
            &self.pulse,
            &self.missiles,
            self.practice,
        );
        let new = parts(
            traffic,
            damage,
            &prepared.combat,
            &prepared.pulse,
            &prepared.missiles,
            prepared.practice,
        );
        let old_mining = size(|w| self.mining.encode(w));
        let new_mining = size(|w| mining.encode(w));
        let mut total = self
            .encoded_current_size()?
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
            self.navigation_trade.encode(w);
        });
        let new = size(|w| {
            if let Some(n) = navigation {
                n.encode_save(w);
            }
            if let Some(m) = markets {
                m.encode_save(w);
            }
            trade.unwrap_or(&self.navigation_trade).encode(w);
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
            .and_then(|n| n.checked_add(feeder_growth))
            .and_then(|n| n.checked_add(warrant_growth))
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
        // A firefight must leave room to record a physical return and berth.
        let return_headroom = if warrant_growth > 0 || traffic.added_beams_since(&self.traffic) {
            crate::flight::warrant::RETURN_SAVE_HEADROOM
        } else {
            0
        };
        if total > MAX_SAVE_BYTES - return_headroom {
            return Err(SaveError::TooLarge);
        }
        Ok(())
    }
}
