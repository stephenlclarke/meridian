//! The Enron crew authorises one set of three original, locally owned service kits.
use super::InductionReview;
use crate::{
    flight::{World, cold_chain::Contact},
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
};

const INVALID: SaveError = SaveError::InvalidState("C08 Enron utility consent");

#[derive(Clone, Copy, Debug)]
pub(in crate::flight) struct Authorization {
    pub(super) berth: Contact,
    pub(super) revision: u64,
}
impl Authorization {
    fn issue(world: &World, berth: Contact, revision: u64) -> Result<Self, SaveError> {
        let receiving = world.c08.crew_received.ok_or(INVALID)?;
        berth.validate(SystemId::ENRON, world)?;
        if receiving.berth.tick >= berth.dock.tick()
            || receiving.berth.dock.visit() >= berth.dock.visit()
            || receiving.revision > revision
            || revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
        {
            return Err(INVALID);
        }
        Ok(Self { berth, revision })
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.berth.encode(w);
        w.u64(self.revision);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, world: &World) -> Result<Self, SaveError> {
        Self::issue(world, Contact::decode(r)?, r.u64()?)
    }
}
impl World {
    pub(super) fn confirm_utility<T>(
        &mut self,
        review: &InductionReview,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let consent = Authorization::issue(
            self,
            Contact {
                dock: review.dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
            review.account_revision,
        )
        .map_err(|e| e.to_string())?;
        self.c08.utility = Some(consent);
        let bytes = self.save_bytes();
        self.c08.utility = None;
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08.utility = Some(consent);
        Ok(result)
    }
}

use crate::{
    docking::{RigidPose, Vec3},
    flight::{
        FlightMode, FlightView,
        solar::{Anchor, State as Solar},
    },
    station::{OriginalStationData, recovery::RecoveryModel},
};

const NAMES: [&str; 3] = ["INLET", "BUFFER", "RETURN"];
const REQUIRED: u16 = 20 * 60;

// The three enclosures use the same six-metre mesh. Their identities, kits and
// work receipts belong to the Enron crew, independently of the Renas feeders.
fn modules(data: &OriginalStationData) -> Option<[RigidPose; 3]> {
    let frame = data.station_pose().model_pose().ok()?;
    Some([60000., 60300., 60600.].map(|x| {
        let offset = frame.orientation.apply(Vec3::new(x, 20000., 0.));
        RigidPose {
            position: Vec3::new(
                frame.position.x + offset.x,
                frame.position.y + offset.y,
                frame.position.z + offset.z,
            ),
            orientation: frame.orientation,
        }
    }))
}

#[derive(Debug, Clone, Copy, Default)]
pub(in crate::flight) enum Session {
    #[default]
    Idle,
    Review(usize, u64),
    Armed(usize, u64),
}

#[derive(Debug, Clone, Copy)]
struct Work {
    first: Anchor,
    last: Anchor,
    elapsed: u16,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Kits([Option<Work>; 3]);

impl Kits {
    pub(super) fn started(&self) -> bool {
        self.0.iter().any(Option::is_some)
    }
    fn elapsed(&self, i: usize) -> u16 {
        self.0[i].map_or(0, |w| w.elapsed)
    }
    pub(super) fn complete(&self) -> bool {
        (0..3).all(|i| self.elapsed(i) == REQUIRED)
    }
    pub(super) fn received_before(&self, contact: Contact) -> bool {
        self.complete()
            && self.0.iter().flatten().all(|w| {
                w.last.tick < contact.dock.tick()
                    && w.last.clock <= contact.clock
                    && w.last.visit <= contact.dock.visit()
            })
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        for work in &self.0 {
            w.option(work.as_ref(), |w, k| {
                k.first.encode(w);
                k.last.encode(w);
                w.u16(k.elapsed);
            });
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>, world: &World) -> Result<Self, SaveError> {
        let auth = world.c08.utility.ok_or(INVALID)?.berth;
        let poses = modules(world.station_data.as_ref().ok_or(INVALID)?).ok_or(INVALID)?;
        let mut kits = Self::default();
        let mut times = Vec::with_capacity(3);
        for (i, pose) in poses.into_iter().enumerate() {
            if !r.bool()? {
                continue;
            }
            let first = Anchor::decode(r)?;
            let last = Anchor::decode(r)?;
            let elapsed = r.u16()?;
            for a in [first, last] {
                a.validate(world)?;
                if a.system != SystemId::ENRON
                    || a.visit <= auth.dock.visit()
                    || a.tick <= auth.tick
                    || a.clock < auth.clock
                    || contact_range(pose, a).is_none()
                {
                    return Err(INVALID);
                }
            }
            if !(1..=REQUIRED).contains(&elapsed)
                || first.visit > last.visit
                || last.clock.checked_sub(first.clock).is_none_or(|d| {
                    d < u64::from(elapsed)
                        || last.tick.checked_sub(first.tick).is_none_or(|t| t < d)
                })
            {
                return Err(INVALID);
            }
            times.push((last.clock, first.clock, elapsed));
            kits.0[i] = Some(Work {
                first,
                last,
                elapsed,
            });
        }
        // One pilot cannot service two modules on the same physical tick.
        // Check all bounded intervals, including interrupted and interleaved work.
        for &(_, start, _) in &times {
            for &(end, _, _) in &times {
                let required: u64 = times
                    .iter()
                    .filter(|(last, first, _)| *first >= start && *last <= end)
                    .map(|(_, _, ticks)| u64::from(*ticks))
                    .sum();
                if required > end.saturating_sub(start) {
                    return Err(INVALID);
                }
            }
        }
        Ok(kits)
    }
}
fn displacement(p: RigidPose, ray: RigidPose) -> Vec3 {
    Vec3::new(
        p.position.x - ray.position.x,
        p.position.y - ray.position.y,
        p.position.z - ray.position.z,
    )
}
fn contact_range(pose: RigidPose, site: Anchor) -> Option<f64> {
    let ray = site.pose()?;
    let delta = displacement(pose, ray);
    if site.physical_speed().abs() > 1.
        || delta.dot(ray.orientation.z) < delta.dot(delta).sqrt() * 2f64.to_radians().cos()
    {
        return None;
    }
    let range = RecoveryModel::EnronModule
        .mesh()?
        .ray_distance(pose, ray, 150.)?;
    (50.0..=150.0).contains(&range).then_some(range)
}
impl World {
    pub(super) fn enron_blocks_motion(
        &self,
        system: SystemId,
        tick: u64,
        data: &OriginalStationData,
        before: RigidPose,
        after: RigidPose,
        angle: f64,
    ) -> bool {
        system == SystemId::ENRON
            && self.c08.utility.is_some_and(|a| tick > a.berth.tick)
            && modules(data).is_none_or(|poses| {
                RecoveryModel::EnronModule.mesh().is_none_or(|mesh| {
                    poses
                        .into_iter()
                        .any(|p| !mesh.flight_sweep_clear(data, p, before, after, angle))
                })
            })
    }
    pub fn enron_modules(&self) -> Option<[RigidPose; 3]> {
        let auth = self.c08.utility?;
        let id = self.combat_identity()?;
        if id.system != SystemId::ENRON
            || self.state.mode != FlightMode::Flight
            || self.navigation?.snapshot(0).travel.is_some()
            || id.visit <= auth.berth.dock.visit()
        {
            return None;
        }
        modules(self.station_data.as_ref()?)
    }
    fn enron_contact(&self) -> Option<(usize, Anchor)> {
        let poses = self.enron_modules()?;
        if self.player_ship_id() != Some(self.c08.utility?.berth.dock.ship())
            || self.flight_view() != FlightView::Front
            || self.is_paused()
            || self.emp.input_blocked()
            || !self.pulse.alive()
            || self.state.motion_refusal.is_some()
            || self.combat_snapshot()?.player.destroyed
        {
            return None;
        }
        let site = Solar::anchor(
            self.snapshot(),
            SystemId::ENRON,
            self.combat_identity()?.visit,
            self.combat.physical_tick(),
        );
        let (i, hit) = poses
            .into_iter()
            .enumerate()
            .find_map(|(i, p)| Some((i, contact_range(p, site)?)))?;
        let (_, _, obstacle) = self
            .pulse_scene_facing(site.pose()?, FlightView::Front)
            .ok()?;
        (hit < obstacle && self.c08.exchange.kits.elapsed(i) < REQUIRED).then_some((i, site))
    }
    pub fn cancel_enron_work(&mut self) {
        self.c08.maintenance = Session::Idle;
    }
    pub fn operate_enron_module(&mut self) -> Result<&'static str, &'static str> {
        let Some((i, site)) = self.enron_contact() else {
            self.cancel_enron_work();
            return Err("Face an unfinished module at 50-150 m, within 2 deg, at 1 m/s or less.");
        };
        match self.c08.maintenance {
            Session::Review(j, v) if j == i && v == site.visit => {
                self.c08.maintenance = Session::Armed(i, v);
                Ok("Crew kit armed. Hold the work face for 20 seconds. Q stops work.")
            }
            Session::Armed(..) => Err("Already armed. Q stops work."),
            _ => {
                self.c08.maintenance = Session::Review(i, site.visit);
                Ok("One crew kit for this handoff. Enter arms it. Q cancels.")
            }
        }
    }
    pub(in crate::flight) fn enron_sample(&self) -> Option<(usize, Anchor)> {
        let Session::Armed(i, v) = self.c08.maintenance else {
            return None;
        };
        self.enron_contact()
            .filter(|(j, a)| *j == i && a.visit == v)
    }
    pub(in crate::flight) fn advance_enron(&mut self, before: Option<(usize, Anchor)>) {
        if matches!(self.c08.maintenance, Session::Idle) {
            return;
        }
        if let Session::Review(j, v) = self.c08.maintenance {
            if !self
                .enron_contact()
                .is_some_and(|(i, a)| i == j && a.visit == v)
            {
                self.cancel_enron_work();
            }
            return;
        }
        let Some(((i, first), (j, last))) = before.zip(self.enron_sample()) else {
            self.cancel_enron_work();
            return;
        };
        if i != j
            || first.visit != last.visit
            || first.clock.checked_add(1) != Some(last.clock)
            || first.tick.checked_add(1) != Some(last.tick)
        {
            self.cancel_enron_work();
            return;
        }
        let work = self.c08.exchange.kits.0[i].get_or_insert(Work {
            first,
            last,
            elapsed: 0,
        });
        work.last = last;
        work.elapsed += 1;
        if work.elapsed == REQUIRED {
            self.cancel_enron_work();
        }
    }
    pub fn enron_guidance(&self) -> Option<String> {
        let poses = self.enron_modules()?;
        let kits = &self.c08.exchange.kits;
        if kits.complete() {
            return self
                .c08
                .exchange
                .pending_receipt()
                .then(|| "ENRON 3/3   DOCK AND PRESS W FOR RECEIVING".into());
        }
        let ray = crate::station::flight_pose(self.state.position, self.state.orientation)?;
        let (i, hint) = match self.c08.maintenance {
            Session::Armed(j, _) => (j, "ARMED  Q STOP"),
            Session::Review(j, _) => (j, "ENTER ARM  Q BACK"),
            Session::Idle => (
                (0..3)
                    .filter(|i| kits.elapsed(*i) < REQUIRED)
                    .min_by(|a, b| {
                        let d = |i: usize| {
                            let v = displacement(poses[i], ray);
                            v.dot(v)
                        };
                        d(*a).total_cmp(&d(*b))
                    })?,
                "ENTER REVIEW",
            ),
        };
        let d = ray
            .orientation
            .inverse_coordinates(displacement(poses[i], ray));
        // Discard sub-metre sign noise and never round unfinished work up to 20 s.
        let tenths = kits.elapsed(i) / 6;
        Some(format!(
            "ENRON {}  R{:+} U{:+} F{:+} M  {}.{}/20 S  {hint}",
            NAMES[i],
            d.x.round() as i64,
            d.y.round() as i64,
            d.z.round() as i64,
            tenths / 10,
            tenths % 10
        ))
    }
}
