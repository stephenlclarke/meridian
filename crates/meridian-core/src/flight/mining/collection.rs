//! Physical finite fragment intake. Selection and flight remain owned by World.
use super::{FlightMode, MiningError, World, flight_pose};
use crate::equipment::WorkTargetId;
use crate::freight::g02::CommanderAccount;
use crate::mining::{AsteroidId, Collection, OreId, OreSnapshot};
use crate::save::{MAX_SAVE_BYTES, Writer};
use crate::station_services::{self as services, CargoIntake, CommodityId};

struct OreCollection {
    mining: crate::mining::State,
    account: Option<CommanderAccount>,
    extraction: Option<super::super::measured_extraction::State>,
}

impl OreCollection {
    fn swap(&mut self, world: &mut World) {
        std::mem::swap(&mut self.mining, &mut world.mining);
        std::mem::swap(&mut self.account, &mut world.commander_account);
        std::mem::swap(&mut self.extraction, &mut world.extraction);
    }
}

impl World {
    pub(in crate::flight) fn cargo_intakes(
        &self,
        modular: &super::super::modular::State,
    ) -> Vec<CargoIntake> {
        self.mining
            .cargo_intakes()
            .filter(|i| {
                !self
                    .extraction
                    .as_ref()
                    .is_some_and(|s| s.owns_intake(i.revision))
            })
            .chain(modular.salvage_intakes())
            .collect()
    }

    pub(super) fn mining_selected(&self, id: AsteroidId) -> bool {
        self.selected_work_target()
            .is_some_and(|target| match target.id {
                WorkTargetId::Asteroid(selected) => selected == id,
                WorkTargetId::Ore(selected) => selected.asteroid() == id,
                _ => false,
            })
    }

    pub fn mining_collection_target(&self, id: AsteroidId) -> Option<OreSnapshot> {
        if self.combat_identity()?.system != id.system() {
            return None;
        }
        let pose = flight_pose(self.state.position, self.state.orientation)?;
        let distance = |ore: &OreSnapshot| {
            let p = ore.position;
            let d = crate::docking::Vec3::new(
                p.x - pose.position.x,
                p.y - pose.position.y,
                p.z - pose.position.z,
            );
            d.dot(d)
        };
        self.active_mining_ore()
            .into_iter()
            .filter(|ore| ore.id.asteroid() == id)
            .min_by(|a, b| {
                distance(a)
                    .total_cmp(&distance(b))
                    .then_with(|| a.id.fragment().cmp(&b.id.fragment()))
            })
    }

    pub fn mining_ore_target(&self, id: OreId) -> Option<OreSnapshot> {
        if self.combat_identity()?.system != id.asteroid().system() {
            return None;
        }
        self.active_mining_ore()
            .into_iter()
            .find(|ore| ore.id == id)
    }

    pub(in crate::flight) fn auto_scoop_mined_ore_tick(&mut self, id: AsteroidId) -> &'static str {
        if !self.mining_selected(id) {
            return "Target released";
        }
        let target = self
            .selected_work_target()
            .and_then(|target| match target.id {
                WorkTargetId::Ore(ore) => self.mining_ore_target(ore),
                WorkTargetId::Asteroid(_) => self.mining_collection_target(id),
                _ => None,
            });
        let Some(ore) = target else {
            return "Mining complete";
        };
        match self.collect_mined_ore(self.state.tick, Some(ore.id)) {
            Ok(()) if self.mining_collection_target(id).is_none() => "Mining complete",
            Ok(()) => "Ore collected",
            Err(MiningError::NoScoops) => "Fit fuel scoops",
            Err(MiningError::HoldFull) => "Cargo hold full",
            Err(MiningError::NoEligibleOreBody) => "Approach scoop aperture",
            Err(MiningError::ProtectedActivity) => "Protected activity",
            Err(_) => "Collection unavailable",
        }
    }

    fn selected_manual_ore(&self) -> Result<OreId, MiningError> {
        match self.selected_work_target().map(|work| work.id) {
            Some(WorkTargetId::Ore(id)) if self.pilot_operates_selected_tool() => Ok(id),
            _ => Err(MiningError::NoEligibleOreBody),
        }
    }

    /// Designated collection uses the opening aperture and relative-velocity checks.
    pub fn request_manual_ore_collection(&mut self) -> Result<(), MiningError> {
        let id = self.selected_manual_ore()?;
        self.collect_mined_ore(self.state.tick, Some(id))
    }

    /// Publish ordinary or measured ore intake before applying the staged custody change.
    pub fn publish_manual_ore_collection<T, E>(
        &mut self,
        writer: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Result<Result<T, E>, MiningError> {
        let id = self.selected_manual_ore()?;
        let mut change = self.prepare_mined_ore(self.state.tick, Some(id))?;
        change.swap(self);
        let candidate = self.save_bytes();
        change.swap(self);
        let written = writer(&candidate.map_err(|_| MiningError::InvalidState)?);
        if written.is_ok() {
            change.swap(self);
        }
        Ok(written)
    }

    pub fn request_collect_mined_ore(&mut self, tick: u64) -> Result<(), MiningError> {
        self.collect_mined_ore(tick, None)
    }

    pub(super) fn prepare_mining_intake_account(
        &self,
        commodity: CommodityId,
    ) -> Result<CommanderAccount, MiningError> {
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MiningError::NoCommander)?;
        let freight = &self
            .freight_session
            .as_ref()
            .ok_or(MiningError::NoCommander)?
            .state;
        let mut reservations = self.navigation_trade.reservations();
        reservations.capacity = reservations
            .capacity
            .checked_add(
                self.contract_hold_tonnes()
                    .map_err(|_| MiningError::InvalidState)?,
            )
            .ok_or(MiningError::HoldFull)?;
        account
            .prepare_cargo_intake(freight, commodity, reservations)
            .map_err(|error| match error {
                services::Error::HoldFull | services::Error::QuantityLimit => MiningError::HoldFull,
                _ => MiningError::InvalidState,
            })
    }

    fn collect_mined_ore(&mut self, tick: u64, selected: Option<OreId>) -> Result<(), MiningError> {
        self.prepare_mined_ore(tick, selected)?.swap(self);
        Ok(())
    }

    fn prepare_mined_ore(
        &self,
        tick: u64,
        selected: Option<OreId>,
    ) -> Result<OreCollection, MiningError> {
        if tick != self.state.tick {
            return Err(MiningError::StaleCommand);
        }
        if self.is_paused() {
            return Err(MiningError::Paused);
        }
        if self.state.mode != FlightMode::Flight || !self.pulse.alive() {
            return Err(MiningError::NotInFlight);
        }
        if self.emp.input_blocked() {
            return Err(MiningError::Resources);
        }
        let scoop = self.fitted_fuel_scoops().ok_or(MiningError::NoScoops)?;
        let owner = self.combat_identity().ok_or(MiningError::NoCommander)?;
        if owner.system != crate::navigation::SystemId::AVENOR {
            return Err(MiningError::NoEligibleOreBody);
        }
        if self.flight_reception.occupancy().1 > 0
            || self.navigation_trade.occupancy().1 > 0
            || self.practice.is_some_and(|p| !p.reception_is_terminal())
            || self
                .mission_snapshot()
                .is_some_and(|s| s.freight.held_tonnes > 0)
        {
            return Err(MiningError::ProtectedActivity);
        }
        if self
            .snapshot()
            .navigation
            .is_none_or(|n| n.travel.is_some())
        {
            return Err(MiningError::NotInFlight);
        }
        let pose = flight_pose(self.state.position, self.state.orientation)
            .ok_or(MiningError::InvalidState)?;
        if !self.mining_motion_clear(pose, pose, 0.0) {
            return Err(MiningError::Blocked);
        }
        let ore = self
            .active_mining_ore()
            .into_iter()
            .filter(|ore| selected.is_none_or(|id| ore.id == id))
            .find(|ore| ore.scoop_admissible(pose, self.state.speed, selected.is_some()))
            .ok_or(MiningError::NoEligibleOreBody)?;
        let protected = self
            .extraction
            .as_ref()
            .and_then(|s| s.reserved_fragment(ore.id));
        let account = if protected.is_some() {
            if !self.extraction_scoop_current(scoop.item)
                || !ore.measured_intake(
                    pose,
                    self.state.speed,
                    self.extraction.as_ref().map_or(0., |s| s.turn_rate()),
                )
            {
                return Err(MiningError::NoEligibleOreBody);
            }
            let account = self
                .commander_account
                .as_ref()
                .ok_or(MiningError::NoCommander)?;
            let revision = account
                .revision()
                .checked_add(1)
                .ok_or(MiningError::InvalidState)?;
            // The permit already reserved the hold space for this fragment.
            account
                .prepare_service_cargo_delta(0, 0, 0, revision)
                .ok_or(MiningError::InvalidState)?
        } else {
            self.prepare_mining_intake_account(ore.commodity)?
        };
        let receipt = Collection {
            id: ore.id,
            owner,
            item: scoop.item,
            revision: account.revision(),
            world_tick: tick,
            physical_tick: self.combat.physical_tick(),
            pose,
            speed: self.state.speed,
            full_aperture: protected.is_some() || selected.is_some(),
        };
        let mining = self.mining.prepare_collection(receipt)?;
        let mut before = Writer::new();
        let mut after = Writer::new();
        if !self.mining.collections().is_empty() {
            self.mining.encode_collections(&mut before);
        } else {
            after.bytes.extend([0_u8; 8]);
        }
        mining.encode_collections(&mut after);
        let size = self
            .encoded_current_size()
            .ok()
            .and_then(|n| n.checked_sub(before.bytes.len()))
            .and_then(|n| n.checked_add(after.bytes.len()))
            .ok_or(MiningError::ProofCapacity)?;
        if size > MAX_SAVE_BYTES {
            return Err(MiningError::ProofCapacity);
        }
        let mut extraction = self.extraction.clone();
        if let Some(index) = protected
            && let Some(state) = extraction.as_mut()
        {
            state.capture(index, account.revision());
        }
        Ok(OreCollection {
            mining,
            account: Some(account),
            extraction,
        })
    }
}
