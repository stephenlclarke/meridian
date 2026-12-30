//! Original finite clinic pairs. The ordinal binds an actual pilot to one Harrier.
//! The common berth controller replays accepted motion runs, including escort holds.
use super::{
    Anchor, Case, INVALID, Reader, SaveError, Site, World, Writer,
    scene::{GlassBody, pose},
};
use crate::{
    FlightView, OrdinaryWeapon, PULSE_RANGE, TargetIdentity,
    docking::{RigidPose, Vec3},
    flight::{
        c08_induction::ark_berth::{BerthingHull, Course},
        modular::laser_slots,
    },
};
const PAIRS: [GlassBody; 2] = [GlassBody::Tender, GlassBody::Reserve];
fn cradle() -> RigidPose {
    pose(Vec3::new(0., -5000., 20000.))
}
fn near(a: Anchor, p: RigidPose) -> bool {
    a.system == Site::LARERIA
        && a.pose()
            .is_some_and(|r| r.position.subtract(p.position).length() <= 1500.)
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Strike {
    site: Anchor,
    emission: u64,
    facing: FlightView,
    weapon: OrdinaryWeapon,
}
#[derive(Debug, Clone)]
pub(super) struct Trip {
    start: Anchor,
    ordinal: u8,
    course: Course,
    last: Option<Anchor>,
    prior_damage: u32,
    hits: Vec<Strike>,
}
impl Trip {
    pub(super) fn received_at(&self, tick: u64) -> bool {
        self.course.berth.is_some_and(|t| t <= tick)
    }
    pub(super) fn received(&self) -> bool {
        self.course.berth.is_some()
    }
    fn lost(&self) -> bool {
        self.prior_damage
            + self
                .hits
                .iter()
                .map(|h| u32::from(h.weapon.damage_hundredths()))
                .sum::<u32>()
            >= 39_000
    }
    pub(super) fn end(&self) -> Option<Anchor> {
        if self.lost() {
            self.hits.last().map(|h| h.site)
        } else {
            self.last
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        self.start.encode(w);
        w.u8(self.ordinal);
        w.u32(self.prior_damage);
        w.bool(self.last.is_some());
        if let Some(a) = self.last {
            a.encode(w);
            self.course.encode(w)?
        }
        w.u8(self.hits.len().try_into().map_err(|_| INVALID)?);
        for h in &self.hits {
            h.site.encode(w);
            w.u64(h.emission);
            w.u8(laser_slots::tag(h.facing));
            w.u8(h.weapon.tag());
        }
        Ok(())
    }
    pub(super) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let start = Anchor::decode(r)?;
        let ordinal = r.u8()?;
        if ordinal > 1 {
            return Err(INVALID);
        }
        let prior_damage = r.u32()?;
        let last = r.option(Anchor::decode)?;
        let course = if last.is_some() {
            Course::decode_for(r, w, start.tick, 0., BerthingHull::Clinic(ordinal))?
        } else {
            Course::default()
        };
        let n = r.u8()?;
        if n > 26 {
            return Err(INVALID);
        }
        let mut hits = Vec::new();
        for _ in 0..n {
            hits.push(Strike {
                site: Anchor::decode(r)?,
                emission: r.u64()?,
                facing: laser_slots::facing(r.u8()?)?,
                weapon: OrdinaryWeapon::from_tag(r.u8()?)?,
            })
        }
        Ok(Self {
            start,
            ordinal,
            last,
            course,
            prior_damage,
            hits,
        })
    }
    pub(super) fn validate(&self, w: &World, prior: u64) -> Result<(), SaveError> {
        self.start.validate(w)?;
        if self.start.tick < prior || !near(self.start, cradle()) {
            return Err(INVALID);
        }
        if let Some(a) = self.last {
            a.validate(w)?;
            if self.course.last_step() != Some(a.tick)
                || a.clock <= self.start.clock
                || a.tick <= self.start.tick
                || !near(
                    a,
                    self.course
                        .clinic_pose(a.tick - 1, self.ordinal)
                        .ok_or(INVALID)?,
                )
            {
                return Err(INVALID);
            }
        }
        let mut damage = self.prior_damage;
        let mut previous = self.start.tick;
        for h in &self.hits {
            h.site.validate(w)?;
            let body = self
                .course
                .clinic_pose(h.site.tick, self.ordinal)
                .ok_or(INVALID)?;
            let ray = h.facing.laser_ray(h.site.pose().ok_or(INVALID)?);
            if h.site.system != Site::LARERIA
                || h.site.tick < previous
                || damage >= 39000
                || !h.weapon.is_laser()
                || GlassBody::Tender
                    .model()
                    .mesh()
                    .ok_or(INVALID)?
                    .ray_distance(body, ray, PULSE_RANGE)
                    .is_none()
            {
                return Err(INVALID);
            }
            damage += u32::from(h.weapon.damage_hundredths());
            previous = h.site.tick;
        }
        if damage >= 39000 && (self.received() || self.course.moved_after(previous)) {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl Case {
    pub(super) fn exhausted(&self) -> bool {
        self.next_pair().is_none() && self.active().is_none() && !self.delivered()
    }
    fn active(&self) -> Option<&Trip> {
        self.trips.last().filter(|t| !t.lost() && !t.received())
    }
    pub(super) fn validate_trips(&self, w: &World, mut prior: u64) -> Result<(), SaveError> {
        for (i, t) in self.trips.iter().enumerate() {
            if i > 0 && !self.trips[i - 1].lost() {
                return Err(INVALID);
            }
            let ordinal = usize::from(t.ordinal);
            if self.trips[..i].iter().any(|old| old.ordinal == t.ordinal)
                || (ordinal == 1 && i == 0 && !self.destroyed(GlassBody::Tender))
                || t.prior_damage != self.parked_damage(PAIRS[ordinal])
                || t.prior_damage >= 39000
            {
                return Err(INVALID);
            }
            t.validate(w, prior)?;
            prior = t.end().unwrap_or(t.start).tick;
        }
        Ok(())
    }
    pub(in crate::flight) fn laser_receipts(
        &self,
    ) -> impl Iterator<Item = (u64, FlightView, u64, OrdinaryWeapon)> + '_ {
        self.trips
            .iter()
            .flat_map(|t| t.hits.iter())
            .chain(self.impacts.iter().map(|(_, hit)| hit))
            .map(|h| (h.site.tick, h.facing, h.emission, h.weapon))
    }
}
impl World {
    pub(super) fn clinic_bodies(&self, tick: u64, b: &mut Vec<(GlassBody, RigidPose)>) {
        b.push((GlassBody::Cradle, cradle()));
        for (i, id) in PAIRS.into_iter().enumerate() {
            if let Some(t) = self
                .glass_case
                .trips
                .iter()
                .find(|t| usize::from(t.ordinal) == i && t.start.tick <= tick)
            {
                if !(t.lost() && t.end().is_some_and(|a| a.tick <= tick))
                    && let Some(p) = t.course.clinic_pose(tick, t.ordinal)
                {
                    b.push((id, p))
                }
            } else if let Some(p) = Course::default().clinic_pose(0, i as u8) {
                b.push((id, p))
            }
        }
    }
    pub(super) fn cradle_contact(&self) -> Option<Anchor> {
        if !self.glass_ready()
            || self.glass_case.installed.is_none()
            || self.glass_case.failure().is_some()
            || self.glass_case.exhausted()
            || self.glass_case.active().is_some()
            || self.glass_case.delivered()
        {
            return None;
        }
        let a = self.glass_site()?;
        (near(a, cradle())
            && self.selected_orbital_target() == Some(TargetIdentity::Glass(GlassBody::Cradle)))
        .then_some(a)
    }
    pub(super) fn launch_clinic<T>(
        &mut self,
        start: Anchor,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<&'static str, String> {
        let mut c = self.glass_case.clone();
        let ordinal = c.next_pair().ok_or("No clinic hull available.")?;
        let prior_damage = c.parked_damage(PAIRS[ordinal as usize]);
        c.arm = None;
        c.trips.push(Trip {
            ordinal,
            start,
            course: Course::default(),
            last: None,
            prior_damage,
            hits: vec![],
        });
        self.publish_case(c, publish)?;
        Ok("Pilot launched. Stay within 1,500 m until physical docking.")
    }
    pub(super) fn advance_clinic(&mut self, a: Anchor) {
        let Some(t) = self.glass_case.active() else {
            return;
        };
        if !t
            .course
            .clinic_pose(a.tick, t.ordinal)
            .is_some_and(|p| near(a, p))
        {
            return;
        }
        let Some((ship, crossing)) = self.custodian_berth_step(
            &t.course,
            t.start.tick,
            0.,
            Site::LARERIA,
            BerthingHull::Clinic(t.ordinal),
        ) else {
            return;
        };
        if let Some(t) = self.glass_case.trips.last_mut() {
            t.course.accept(a.tick, ship, crossing);
            t.last = Some(a)
        }
    }
    pub(super) fn clinic_guidance(&self) -> Option<String> {
        let a = self.glass_site()?;
        if self.glass_case.installed.is_none() || a.system != Site::LARERIA {
            return None;
        }
        if self.glass_case.delivered() {
            return Some("TENDER DOCKED | AVENOR VIA RENAS".into());
        }
        if self.glass_case.exhausted() {
            return Some("BOTH CLINIC TENDERS LOST".into());
        }
        let (p, hint) = if let Some(t) = self.glass_case.active() {
            let p = t.course.clinic_pose(a.tick, t.ordinal)?;
            (
                p,
                if near(a, p) {
                    "ESCORT <1500 M"
                } else {
                    "HOLDING | CLOSE TO 1500 M"
                },
            )
        } else {
            (cradle(), "CRADLE | TAB THEN ENTER")
        };
        let ray = a.pose()?;
        let d = ray
            .orientation
            .inverse_coordinates(p.position.subtract(ray.position));
        Some(format!("{hint} R{:+.0} U{:+.0} F{:+.0}", d.x, d.y, d.z))
    }
    pub(in crate::flight) fn strike_glass_body(
        &mut self,
        id: GlassBody,
        emission: u64,
        facing: FlightView,
        weapon: OrdinaryWeapon,
    ) {
        let Some(site) = self.glass_damage_site() else {
            return;
        };
        if let Some(t) = self.glass_case.trips.last_mut()
            && PAIRS[t.ordinal as usize] == id
            && !t.lost()
            && !t.received()
        {
            t.hits.push(Strike {
                site,
                emission,
                facing,
                weapon,
            })
        } else {
            self.glass_case.impacts.push((
                id,
                Strike {
                    site,
                    emission,
                    facing,
                    weapon,
                },
            ));
            if self.glass_case.failure().is_some() {
                self.glass_case.pending = None;
                self.cancel_glass_work();
            }
        }
    }
}

mod impacts;
