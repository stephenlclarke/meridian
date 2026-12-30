//! Enlirin’s one original registered SH061, before its independent flight admission.
use super::{InductionReview, clinic::Consignment};
use crate::flight::{World, cold_chain::Contact};
use crate::navigation::SystemId;
use crate::save::{Reader, SaveError, Writer};

const INVALID: SaveError = SaveError::InvalidState("C08 seed ark registration");
const ARK_DRIVE_LY: f64 = 9.0;

#[derive(Debug, Clone)]
pub(in crate::flight) struct Registration {
    pub(super) authorization: Contact,
    account_revision: u64,
    // Derive this immutable quote from the original catalogue and the actual escort's
    // recorded fit on load. The player's later equipment is independent.
    pub(super) route: Vec<SystemId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArkIdentity {
    pub reserve: bool,
    pub commander: u64,
    pub key_issue_revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArkStock {
    Seed(u8),
    Crew(u8),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArkManifest {
    pub ark: ArkIdentity,
    pub route: Vec<SystemId>,
    pub fuel_tenths_ly: u16,
    pub custodian_escrow_tenths: u16,
}
impl ArkManifest {
    /// The different item kinds have separate namespaces on this specific ark.
    pub fn stock(&self) -> impl Iterator<Item = (ArkIdentity, ArkStock)> + '_ {
        (0..40)
            .map(ArkStock::Seed)
            .chain((0..6).map(ArkStock::Crew))
            .map(|stock| (self.ark, stock))
    }
}

pub(super) fn escort_course(
    world: &World,
    dock: Contact,
    revision: u64,
    from: SystemId,
    to: SystemId,
    drive: f64,
) -> Result<Vec<SystemId>, SaveError> {
    let owner = dock.dock.owner().seed();
    let fit = world.modular.ledger_at_revision(owner, revision)?;
    if fit.drive().is_none() {
        return Err(INVALID);
    }
    let tank = world.modular.fuel_capacity_at_revision(owner, revision)?;
    let reach = drive.min(fit.jump_reach_ly()).min(f64::from(tank) / 10.0);
    world
        .navigation_catalogue
        .as_ref()
        .ok_or(INVALID)?
        .fewest_jumps(from, to, reach, reach)
        .map_err(|_| INVALID)
}

impl Registration {
    fn course(world: &World, dock: Contact, revision: u64) -> Result<Vec<SystemId>, SaveError> {
        escort_course(
            world,
            dock,
            revision,
            SystemId::ENLIRIN,
            SystemId::LARERIA,
            ARK_DRIVE_LY,
        )
    }
    pub(super) fn issue(world: &World, review: &InductionReview) -> Result<Self, SaveError> {
        let authorization = Contact {
            dock: review.dock,
            tick: world.state.tick,
            clock: world.combat.physical_tick(),
        };
        crate::saiga::SaigaHullSource::bundled().map_err(|_| INVALID)?;
        let route = Self::course(world, authorization, review.account_revision)?;
        Ok(Self {
            authorization,
            account_revision: review.account_revision,
            route,
        })
    }
    pub(in crate::flight) fn validate(
        &self,
        key: Consignment,
        world: &World,
    ) -> Result<(), SaveError> {
        self.authorization.validate(SystemId::ENLIRIN, world)?;
        let consent = key.pickup;
        if self.authorization.dock.ship() != consent.dock.ship()
            || self.authorization.dock.visit() < consent.dock.visit()
            || self.authorization.tick < consent.tick
            || self.authorization.clock < consent.clock
            || self.account_revision < key.revision
            || self.account_revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
            || self.route != Self::course(world, self.authorization, self.account_revision)?
        {
            return Err(INVALID);
        }
        Ok(())
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        self.authorization.encode(w);
        w.u64(self.account_revision);
        w.u16(self.route.len() as u16);
        for system in &self.route {
            w.u8(system.system as u8);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let authorization = Contact::decode(r)?;
        let account_revision = r.u64()?;
        let count = r.u16()?;
        if !(2..=256).contains(&count) {
            return Err(INVALID);
        }
        let route = (0..count)
            .map(|_| {
                Ok(SystemId {
                    galaxy: 0,
                    system: u16::from(r.u8()?),
                })
            })
            .collect::<Result<Vec<_>, SaveError>>()?;
        Ok(Self {
            authorization,
            account_revision,
            route,
        })
    }
}
impl World {
    pub(in crate::flight) fn ark_ready_at_lareria(&self) -> bool {
        if self.wayfarer_ark_destroyed() {
            return false;
        }
        self.c08
            .ark
            .as_ref()
            .is_some_and(|r| r.route == [SystemId::ENLIRIN, SystemId::RESARIA, SystemId::LARERIA])
            && self.c08.ark_purchase.is_some()
            && self.c08.ark_relaunch.is_some()
            && [&self.c08.first_leg, &self.c08.final_leg]
                .into_iter()
                .all(|leg| {
                    leg.motion.departed().is_some()
                        && leg.arrival.is_some()
                        && leg.course.berth.is_some()
                })
    }
    /// The original loan return binds the retained crew and seed units to the same receiving berth.
    pub fn wayfarer_ark_returned_escrow_tenths(&self) -> Option<u16> {
        self.c08.seed_key?.received()?;
        Some(self.wayfarer_ark_fuel_purchase()?.escrow_after)
    }
    pub fn wayfarer_registered_ark(&self) -> Option<ArkManifest> {
        if self.wayfarer_ark_destroyed() {
            return None;
        }
        let registration = self.c08.ark.as_ref()?;
        Some(ArkManifest {
            ark: ArkIdentity {
                reserve: self.c08.losses.reserve(),
                commander: registration.authorization.dock.owner().seed(),
                key_issue_revision: self.c08.seed_key?.revision,
            },
            route: registration.route.clone(),
            fuel_tenths_ly: (self.wayfarer_ark_fuel_ly()? * 10.0).floor() as u16,
            custodian_escrow_tenths: if self.wayfarer_ark_returned_escrow_tenths().is_some() {
                0
            } else {
                self.wayfarer_ark_fuel_purchase()
                    .map_or(10_000, |p| p.escrow_after)
            },
        })
    }
    pub(super) fn confirm_ark_registration<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let registration = Registration::issue(self, review).map_err(|e| e.to_string())?;
        self.c08.ark = Some(registration.clone());
        let bytes = self.save_bytes();
        self.c08.ark = None;
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08.ark = Some(registration);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn c08_original_haflinger_and_registered_saiga_share_the_entire_native_design()
    -> Result<(), Box<dyn std::error::Error>> {
        let original: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../../../meridian-mission-content/packs/l337-wayfarer-seed-ark/models/haflinger.json"
        ))?;
        let registered: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../../../../assets/fleet/sh061/native-export.json"
        ))?;
        assert_eq!(registered["id"], "SH061");
        assert!(original.is_object());
        assert_eq!(registered.get("nativeDesign"), Some(&original));
        Ok(())
    }
}
