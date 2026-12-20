//! Preserve the fitted laser that actually hit an admitted enclosure. A hit never earns work.
use super::super::{
    OrdinaryWeapon,
    solar::{Anchor, State as Solar},
};
use super::{
    End, Feeder, FeederId, FlightView, INVALID, RecoveryModel, RigidPose, SaveError, State,
    SystemId, World,
};
use crate::save::{Reader, Writer};

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    role: Feeder,
    site: Anchor,
    emission: u64,
    item: u64,
    weapon: OrdinaryWeapon,
    facing: FlightView,
}
impl Hit {
    pub fn write(self, w: &mut Writer) {
        w.u8(self.role as u8);
        self.site.encode(w);
        w.u64(self.emission);
        w.u64(self.item);
        w.u8(self.weapon.tag());
        w.u8(self.facing as u8);
    }
    pub fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            role: *Feeder::ALL.get(usize::from(r.u8()?)).ok_or(INVALID)?,
            site: Anchor::decode(r)?,
            emission: r.u64()?,
            item: r.u64()?,
            weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
            facing: *[
                FlightView::Front,
                FlightView::Rear,
                FlightView::Left,
                FlightView::Right,
            ]
            .get(usize::from(r.u8()?))
            .ok_or(INVALID)?,
        })
    }
}
impl State {
    pub(in crate::flight) fn laser_contacts(
        &self,
    ) -> impl Iterator<Item = (u64, u64, FlightView, OrdinaryWeapon, u64)> + '_ {
        self.hits
            .iter()
            .map(|h| (h.emission, h.site.clock, h.facing, h.weapon, h.item))
    }
    pub(super) fn fatal_tick(&self, r: Feeder) -> Option<u64> {
        let mut energy = 10000u16;
        for h in self.hits.iter().filter(|h| h.role == r) {
            energy = energy.saturating_sub(h.weapon.damage_hundredths());
            if energy == 0 {
                return Some(h.site.tick);
            }
        }
        None
    }
    pub(super) fn validate_hits(&self, w: &World) -> Result<(), SaveError> {
        let mut total = [0u16; 2];
        let mut previous = 0;
        let station = w.station_data.as_ref().ok_or(INVALID)?.station_pose().pose;
        for h in &self.hits {
            h.site.validate(w)?;
            let ray = h.facing.laser_ray(h.site.pose().ok_or(INVALID)?);
            if h.emission <= previous
                || h.site.system != SystemId::RENAS
                || !self.visits.iter().any(|v| {
                    v.visit == h.site.visit && (v.first_tick..=v.last_tick).contains(&h.site.tick)
                })
                || self.returned.is_some_and(|(d, _)| d.tick < h.site.tick)
                || self.unpaid.is_some_and(|e| e.tick < h.site.tick)
                || w.historical_fitted_laser_item(h.item, h.site.tick, h.emission)
                    .and_then(|i| OrdinaryWeapon::from_module(i.kind))
                    != Some(h.weapon)
                || RecoveryModel::RenasFeeder
                    .mesh()
                    .and_then(|m| {
                        m.ray_distance(
                            h.role.pose(station),
                            ray,
                            super::super::weapons::PULSE_RANGE,
                        )
                    })
                    .is_none()
                || total[h.role as usize] >= 10000
            {
                return Err(INVALID);
            }
            total[h.role as usize] = total[h.role as usize]
                .saturating_add(h.weapon.damage_hundredths())
                .min(10000);
            previous = h.emission;
        }
        if let Some(tick) = Feeder::ALL
            .into_iter()
            .filter_map(|r| self.fatal_tick(r))
            .min()
            && self.unpaid.is_none_or(|e| e.tick != tick)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn record_feeder_hit(
        &mut self,
        id: FeederId,
        emission: u64,
        item: u64,
        weapon: OrdinaryWeapon,
        facing: FlightView,
    ) {
        let site = Solar::anchor(
            self.state,
            id.owner.system,
            id.owner.visit,
            self.combat.physical_tick(),
        );
        if let (Some(s), Some(a)) = (self.isolation.as_mut(), self.commander_account.as_mut()) {
            s.hits.push(Hit {
                role: id.role,
                site,
                emission,
                item,
                weapon,
                facing,
            });
            if s.fatal_tick(id.role).is_some() && s.active() {
                let revision = a.release_service_cargo(0);
                s.unpaid = Some(End {
                    tick: site.tick,
                    revision,
                });
            }
        }
        self.clear_isolation_arm();
    }
    pub(in crate::flight) fn observe_programmer_loss(&mut self) {
        if self.pulse.alive() {
            return;
        }
        if let (Some(s), Some(a)) = (self.isolation.as_mut(), self.commander_account.as_mut())
            && s.tonnes() != 0
        {
            s.lost_loan = Some(End {
                tick: self.state.tick,
                revision: a.release_service_cargo(1),
            });
            self.clear_isolation_arm();
        }
    }
    pub(in crate::flight) fn feeder_sweep_clear(
        &self,
        data: &crate::station::OriginalStationData,
        system: SystemId,
        tick: u64,
        from: RigidPose,
        to: RigidPose,
        rotation: f64,
    ) -> bool {
        let Some(s) = self.isolation.as_ref().filter(|s| {
            system == SystemId::RENAS
                && s.visits
                    .iter()
                    .any(|v| v.first_tick <= tick && tick <= v.last_tick)
                && s.unpaid.is_none_or(|e| e.tick > tick)
                && s.lost_loan.is_none_or(|e| e.tick > tick)
                && s.returned.is_none_or(|(d, _)| d.tick > tick)
        }) else {
            return true;
        };
        Feeder::ALL
            .into_iter()
            .filter(|r| s.fatal_tick(*r).is_none_or(|t| t > tick))
            .all(|role| {
                RecoveryModel::RenasFeeder.mesh().is_some_and(|m| {
                    m.flight_sweep_clear(
                        data,
                        role.pose(data.station_pose().pose),
                        from,
                        to,
                        rotation,
                    )
                })
            })
    }
}

impl World {
    pub(in crate::flight) fn contract_sweep_clear(
        &self,
        data: &crate::station::OriginalStationData,
        system: SystemId,
        tick: u64,
        from: RigidPose,
        to: RigidPose,
        rotation: f64,
    ) -> bool {
        self.pell_motion_clear(data, system, tick, from, to, rotation)
            && self.feeder_sweep_clear(data, system, tick, from, to, rotation)
    }
}
