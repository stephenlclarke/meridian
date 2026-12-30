//! Stationary mission bodies share the flight laser ledger. A launched tender
//! inherits the damage to its own hull, never that of the other pilot.
use super::super::scene;
use super::*;
use GlassBody::*;

const BODIES: [GlassBody; 13] = [
    Surveyor, Recorder, Standard, Left, Right, Back, Arm, Inner, Middle, Outer, Cradle, Tender,
    Reserve,
];
fn health(id: GlassBody) -> u32 {
    match id {
        Recorder | Standard => 1600,
        Surveyor | Left | Right | Back | Arm => 6400,
        Inner | Middle | Outer | Cradle => 10000,
        Tender | Reserve => 39000,
        _ => u32::MAX,
    }
}
impl Case {
    pub(super) fn parked_damage(&self, id: GlassBody) -> u32 {
        self.damage_at(id, u64::MAX)
    }
    pub(in crate::flight::glass_meridian::case) fn destroyed_at(
        &self,
        id: GlassBody,
        tick: u64,
    ) -> bool {
        self.damage_at(id, tick) >= health(id)
    }
    fn damage_at(&self, id: GlassBody, tick: u64) -> u32 {
        self.impacts
            .iter()
            .filter(|(body, h)| *body == id && h.site.tick <= tick)
            .map(|(_, h)| u32::from(h.weapon.damage_hundredths()))
            .sum()
    }
    pub(in crate::flight::glass_meridian::case) fn destroyed(&self, id: GlassBody) -> bool {
        self.parked_damage(id) >= health(id)
    }
    pub(in crate::flight::glass_meridian::case) fn next_pair(&self) -> Option<u8> {
        (0..2u8).find(|&i| {
            !self.destroyed(PAIRS[usize::from(i)]) && self.trips.iter().all(|t| t.ordinal != i)
        })
    }
    pub(in crate::flight::glass_meridian::case) fn failure(&self) -> Option<&'static str> {
        if self.impacts.is_empty() {
            return None;
        }
        if self.destroyed(Recorder) {
            Some("Original recorder destroyed. No archive payment.")
        } else if self.destroyed(Standard) {
            Some("Timing standard destroyed. No archive payment.")
        } else if self.installed.is_none() && scene::RELAYS.into_iter().any(|id| self.destroyed(id))
        {
            Some("Relay destroyed before installation. No archive payment.")
        } else if self.destroyed(Cradle) && self.active().is_none() && !self.delivered() {
            Some("Clinic cradle destroyed. No further launch possible.")
        } else {
            None
        }
    }
    pub(in crate::flight::glass_meridian::case) fn encode_impacts(
        &self,
        w: &mut Writer,
    ) -> Result<(), SaveError> {
        w.u8(self.impacts.len().try_into().map_err(|_| INVALID)?);
        for (id, h) in &self.impacts {
            w.u8(*id as u8);
            h.site.encode(w);
            w.u64(h.emission);
            w.u8(laser_slots::tag(h.facing));
            w.u8(h.weapon.tag());
        }
        Ok(())
    }
    pub(in crate::flight::glass_meridian::case) fn decode_impacts(
        r: &mut Reader<'_>,
    ) -> Result<Vec<(GlassBody, Strike)>, SaveError> {
        (0..r.u8()?)
            .map(|_| {
                let id = *BODIES.get(usize::from(r.u8()?)).ok_or(INVALID)?;
                Ok((
                    id,
                    Strike {
                        site: Anchor::decode(r)?,
                        emission: r.u64()?,
                        facing: laser_slots::facing(r.u8()?)?,
                        weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
                    },
                ))
            })
            .collect()
    }
    fn static_pose(&self, w: &World, a: Anchor, id: GlassBody) -> Option<RigidPose> {
        let tick = a.tick;
        match a.system {
            Site::NAVIDOR
                if tick >= w.clocks_measured()?
                    && self.recorder.is_none_or(|r| tick <= r.site.tick) => {}
            Site::ENLIRIN
                if tick >= self.audit?.tick
                    && self.standard.is_none_or(|r| tick <= r.site.tick) => {}
            Site::LARERIA if tick >= self.standard?.site.tick => {
                if self.delivered() && tick >= self.trips.last()?.end()?.tick {
                    return None;
                }
                if let Some(i) = scene::RELAYS.iter().position(|&r| r == id) {
                    return scene::relay(w, i);
                }
                self.installed?;
                if self.repairs.iter().flatten().any(|r| tick < r.end.tick) {
                    return None;
                }
                if id == Cradle {
                    return Some(cradle());
                }
                let i = PAIRS.iter().position(|&p| p == id)?;
                if self
                    .trips
                    .iter()
                    .any(|t| usize::from(t.ordinal) == i && t.start.tick < tick)
                {
                    return None;
                }
                return Course::default().clinic_pose(0, i as u8);
            }
            _ => return None,
        }
        scene::pickup_bodies(w, a)
            .into_iter()
            .find(|(b, _)| *b == id)
            .map(|(_, p)| p)
    }
    pub(in crate::flight::glass_meridian::case) fn validate_impacts(
        &self,
        w: &World,
    ) -> Result<(), SaveError> {
        let mut damage = [0u32; BODIES.len()];
        let mut previous = None;
        for &(id, h) in &self.impacts {
            h.site.validate(w)?;
            let body = self.static_pose(w, h.site, id).ok_or(INVALID)?;
            let total = &mut damage[id as usize];
            if !h.weapon.is_laser()
                || *total >= health(id)
                || previous.is_some_and(|e| e >= h.emission)
            {
                return Err(INVALID);
            }
            let ray = h.facing.laser_ray(h.site.pose().ok_or(INVALID)?);
            id.model()
                .mesh()
                .ok_or(INVALID)?
                .ray_distance(body, ray, PULSE_RANGE)
                .ok_or(INVALID)?;
            *total += u32::from(h.weapon.damage_hundredths());
            previous = Some(h.emission);
            if *total >= health(id)
                && match id {
                    Recorder => self.recorder.is_some(),
                    Standard => self.standard.is_some(),
                    Cradle => self.trips.iter().any(|t| t.start.tick > h.site.tick),
                    Inner | Middle | Outer => self
                        .repairs
                        .iter()
                        .flatten()
                        .any(|r| r.end.tick > h.site.tick),
                    _ => false,
                }
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
