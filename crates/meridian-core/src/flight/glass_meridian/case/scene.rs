use super::{Anchor, Recovery, Repair, Site, WORK, World};
use crate::{
    FlightInput, FlightMode, FlightView, TargetIdentity,
    docking::{Basis3, RigidPose, Vec3},
    flight::solar::State as Solar,
    station::{OriginalStationData, recovery::RecoveryModel as Model},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassBody {
    Surveyor,
    Recorder,
    Standard,
    Left,
    Right,
    Back,
    Arm,
    Inner,
    Middle,
    Outer,
    Cradle,
    Tender,
    Reserve,
    GlassDrone,
    GlassProbe,
    GlassFreighter,
    GlassLaunch,
    GlassShip,
    GlassCargo,
    GlassSignal,
    GlassRig,
    UnionBison,
    UnionMule,
}
impl GlassBody {
    pub fn label(self) -> &'static str {
        use GlassBody::*;
        match self {
            GlassDrone => "Larvaal drone SH125",
            GlassProbe => "Stranded probe SH162",
            GlassFreighter => "Onager SH018",
            UnionBison => "Union | Bison SH005 | Machinery",
            UnionMule => "Union | Mule SH001 | Food",
            GlassLaunch => "Saiga SH061",
            GlassShip => "Sol | Harrier SH026",
            GlassCargo => "Sealed cargo",
            GlassSignal => "Signal source",
            GlassRig => "Field equipment",
            Surveyor => "Disabled Harrier",
            Recorder => "Original recorder (8 kg)",
            Standard => "Timing standard (1,000 kg)",
            Left | Right | Back | Arm => "Damaged maintenance support",
            Inner => "Inner relay",
            Middle => "Middle relay",
            Outer => "Outer relay",
            Cradle => "Clinic launch cradle",
            Tender => "Iria Neth | SH026",
            Reserve => "Daven Roh | SH026",
        }
    }
    pub fn model(self) -> Model {
        use GlassBody::*;
        match self {
            GlassDrone => Model::Drone,
            GlassProbe => Model::Probe,
            GlassFreighter => Model::Onager,
            UnionBison => Model::Bison,
            UnionMule => Model::Mule,
            GlassLaunch => Model::Saiga,
            GlassShip => Model::GlassHarrier,
            GlassCargo => Model::GlassStandard,
            GlassSignal => Model::GlassRelay,
            GlassRig => Model::EnronModule,
            Surveyor | Tender | Reserve => Model::GlassHarrier,
            Recorder => Model::GlassRecorder,
            Standard => Model::GlassStandard,
            Left | Right => Model::GlassSide,
            Back => Model::GlassBack,
            Arm => Model::GlassArm,
            Inner | Middle | Outer => Model::GlassRelay,
            Cradle => Model::GlassCradle,
        }
    }
}
pub(super) const RELAYS: [GlassBody; 3] = [GlassBody::Inner, GlassBody::Middle, GlassBody::Outer];
pub(super) fn pose(position: Vec3) -> RigidPose {
    RigidPose {
        position,
        orientation: Basis3::IDENTITY,
    }
}
pub(super) fn base(w: &World) -> Option<Vec3> {
    Some(w.station_data.as_ref()?.station_pose().pose.position)
}
pub(super) fn pickup_position(w: &World, site: Anchor) -> Option<Vec3> {
    let system = w.navigation_catalogue.as_ref()?.system(site.system).ok()?;
    let scene = crate::celestial::scene(system, site.visit, site.tick, base(w)?);
    let delta = scene.sun.position.subtract(scene.planet.position);
    let offset = if site.system == Site::NAVIDOR {
        80.
    } else {
        0.
    };
    Some(
        scene
            .planet
            .position
            .add(delta.scale((scene.planet.radius + 25_000.) / delta.length()))
            .add(Vec3::new(offset, 0., 0.)),
    )
}

pub(super) fn pickup_bodies(w: &World, a: Anchor) -> Vec<(GlassBody, RigidPose)> {
    use GlassBody::*;
    let Some(p) = pickup_position(w, a) else {
        return vec![];
    };
    match a.system {
        Site::NAVIDOR => vec![
            (Surveyor, pose(p.add(Vec3::new(-80., 0., 0.)))),
            (Recorder, pose(p)),
        ],
        Site::ENLIRIN => vec![
            (Standard, pose(p)),
            (Left, pose(p.add(Vec3::new(-6., 0., -6.)))),
            (Right, pose(p.add(Vec3::new(6., 0., -6.)))),
            (Back, pose(p.add(Vec3::new(0., 0., -13.)))),
            (Arm, pose(p.add(Vec3::new(0., 0., 100.)))),
        ],
        _ => vec![],
    }
}

impl Recovery {
    pub(super) fn valid(self, w: &World) -> bool {
        let Some(ray) = self.site.pose() else {
            return false;
        };
        let Some(p) = pickup_position(w, self.site) else {
            return false;
        };
        let local = ray
            .orientation
            .inverse_coordinates(p.subtract(ray.position));
        let mouth = Vec3::new(0., -45., 55.);
        let miss = local.subtract(mouth);
        let model = if self.site.system == Site::NAVIDOR {
            Model::GlassRecorder
        } else {
            Model::GlassStandard
        };
        let Some(mesh) = model.mesh() else {
            return false;
        };
        let (_, _, pitch, yaw, roll) = w.flight_dynamics_at_visit(self.site.visit).flight_rates();
        let [a, b, c] = self.controls;
        let omega = f64::from(a.abs() * pitch + b.abs() * yaw + c.abs() * roll);
        let Some(id) = w.commander_id() else {
            return false;
        };
        local.z > 0.
            && local.y < 0.
            && local.length() < 85.
            && self.controls.iter().all(|n| (-1.0..=1.0).contains(n))
            && miss.x.abs().max(miss.y.abs()).max(miss.z.abs()) + mesh.radius <= 16.
            && self.site.physical_speed().abs() + omega * mouth.length() <= 15.
            && w.modular
                .scoop_item_at(id.seed(), self.site.tick, self.site.visit)
                .is_some_and(|s| s.id == self.scoop)
    }
}

pub(super) fn relay(w: &World, i: usize) -> Option<RigidPose> {
    let offsets = [
        Vec3::new(-5000., 0., 20000.),
        Vec3::new(0., 4000., 24000.),
        Vec3::new(5000., 0., 28000.),
    ];
    Some(pose(base(w)?.add(*offsets.get(i)?)))
}
pub(super) fn face(w: &World, i: usize, a: Anchor) -> Option<f64> {
    let ray = a.pose()?;
    let node = relay(w, i)?;
    let target = node.system_point(Vec3::new(0., 0., 32.));
    let v = target.subtract(ray.position);
    if a.system != Site::LARERIA
        || a.physical_speed().abs() > 1.
        || v.z > -50.
        || v.dot(ray.orientation.z) < v.length() * 2f64.to_radians().cos()
    {
        return None;
    }
    let range = Model::GlassRelay.mesh()?.ray_distance(node, ray, 150.)?;
    let point = ray.system_point(Vec3::new(0., 0., range)).subtract(target);
    ((50.0..=150.).contains(&range) && point.z.abs() < 0.1 && point.x.hypot(point.y) <= 1.92 * 8.)
        .then_some(range)
}
impl World {
    pub(super) fn glass_site(&self) -> Option<Anchor> {
        if self.navigation?.snapshot(0).travel.is_some() {
            return None;
        }
        self.glass_damage_site()
    }
    pub(super) fn glass_damage_site(&self) -> Option<Anchor> {
        if self.glass_meridian.is_none()
            || self.navigation?.snapshot(0).system.galaxy != 0
            || self.state.mode != FlightMode::Flight
            || !self.pulse.alive()
        {
            return None;
        }
        let id = self.combat_identity()?;
        Some(Solar::anchor(
            self.snapshot(),
            id.system,
            id.visit,
            self.combat.physical_tick(),
        ))
    }
    pub fn glass_bodies(&self) -> Vec<(GlassBody, RigidPose)> {
        // Charging a drive suspends work, not physical contact. Use the
        // same scene for the renderer, live movement and historical replay,
        // including countdowns that a dock subsequently cancels.
        if self.state.mode != FlightMode::Flight || !self.pulse.alive() {
            return vec![];
        }
        let Some(id) = self.combat_identity() else {
            return vec![];
        };
        if id.system.galaxy == 0 && self.glass_meridian.is_none() {
            return vec![];
        }
        self.glass_bodies_at(Solar::anchor(
            self.snapshot(),
            id.system,
            id.visit,
            self.combat.physical_tick(),
        ))
    }
    fn glass_bodies_at(&self, a: Anchor) -> Vec<(GlassBody, RigidPose)> {
        if let Some(actor) = self.expedition_body_at(a) {
            if actor.0 == GlassBody::UnionBison {
                let mut wing = actor.1;
                wing.position = wing.position.add(Vec3::new(-450., 350., 400.));
                return vec![actor, (GlassBody::UnionMule, wing)];
            }
            return vec![actor];
        }
        if a.system.galaxy != 0 || self.glass_meridian.is_none() {
            return vec![];
        }
        let c = &self.glass_case;
        let mut live = match a.system {
            Site::NAVIDOR
                if c.recorder.is_none_or(|r| r.site.tick > a.tick)
                    && self.clocks_measured().is_some_and(|t| t <= a.tick) =>
            {
                pickup_bodies(self, a)
            }
            Site::ENLIRIN
                if c.audit.is_some_and(|r| r.tick <= a.tick)
                    && c.standard.is_none_or(|r| r.site.tick > a.tick) =>
            {
                pickup_bodies(self, a)
            }
            Site::LARERIA
                if c.standard.is_some_and(|r| r.site.tick <= a.tick) && !c.delivered_at(a.tick) =>
            {
                let mut bodies: Vec<_> = RELAYS
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, id)| Some((id, relay(self, i)?)))
                    .collect();
                if c.installed.is_some() && c.repairs.iter().flatten().all(|r| r.end.tick <= a.tick)
                {
                    self.clinic_bodies(a.tick, &mut bodies);
                }
                bodies
            }
            _ => vec![],
        };
        live.retain(|(id, _)| !c.destroyed_at(*id, a.tick));
        live
    }
    pub(in crate::flight) fn glass_blocks_motion(
        &self,
        historical: Option<Anchor>,
        data: &OriginalStationData,
        before: RigidPose,
        after: RigidPose,
        angle: f64,
    ) -> bool {
        historical
            .map_or_else(|| self.glass_bodies(), |a| self.glass_bodies_at(a))
            .iter()
            .any(|(body, p)| {
                let near = p.position.subtract(before.position).length()
                    < 500. + after.position.subtract(before.position).length();
                near && body
                    .model()
                    .mesh()
                    .is_none_or(|m| !m.flight_sweep_clear(data, *p, before, after, angle))
            })
    }
    fn active_face(&self) -> Option<(usize, Anchor)> {
        if self.glass_case.failure().is_some()
            || self.glass_case.standard.is_none()
            || self.glass_case.installed.is_some()
            || !self.glass_ready()
        {
            return None;
        }
        let a = self.glass_site()?;
        let TargetIdentity::Glass(id) = self.selected_orbital_target()? else {
            return None;
        };
        let i = RELAYS.iter().position(|&b| b == id)?;
        let hit = face(self, i, a)?;
        let (_, _, d) = self.pulse_scene_facing(a.pose()?, FlightView::Front).ok()?;
        (!self.glass_case.done(i) && hit <= d + 1e-5).then_some((i, a))
    }
    pub(super) fn glass_ready(&self) -> bool {
        self.flight_view() == FlightView::Front
            && !self.is_paused()
            && !self.emp.input_blocked()
            && self.auto_docking.is_none()
            && self.state.motion_refusal.is_none()
            && self.pulse.alive()
    }
    pub fn cancel_glass_work(&mut self) {
        self.glass_case.arm = None;
    }
    pub fn operate_glass<T>(
        &mut self,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<&'static str, String> {
        let (i, a) = if let Some(pair) = self.active_face() {
            pair
        } else if let Some(site) = self.cradle_contact() {
            (3, site)
        } else {
            return Err("Select the work face or clinic cradle and move into range.".into());
        };
        if self.glass_case.arm != Some((i, a.visit, false)) {
            self.glass_case.arm = Some((i, a.visit, false));
            return Ok(if i < 3 {
                "Relay face clear. Enter arms work. Esc cancels."
            } else if self.glass_case.next_pair() == Some(0) {
                "Iria Neth consents. Enter launches SH026. Esc cancels."
            } else {
                "Daven Roh consents. Enter launches the last SH026. Esc cancels."
            });
        }
        if i == 3 {
            return self.launch_clinic(a, publish);
        }
        self.glass_case.arm = Some((i, a.visit, true));
        Ok("Relay armed. Hold aim for 20 s.")
    }
    pub(in crate::flight) fn glass_open(&self) -> Option<(usize, Anchor)> {
        let (i, visit, armed) = self.glass_case.arm?;
        if !armed {
            return None;
        }
        self.active_face()
            .filter(|(j, a)| *j == i && a.visit == visit)
    }
    pub(in crate::flight) fn advance_glass(
        &mut self,
        first: Option<(usize, Anchor)>,
        input: FlightInput,
    ) {
        if self.glass_meridian.is_none() {
            return;
        }
        self.glass_case.pending = None;
        let Some(site) = self.glass_site() else {
            self.cancel_glass_work();
            return;
        };
        let pickup = match site.system {
            Site::NAVIDOR => !self.glass_case.started() && self.clocks_measured().is_some(),
            Site::ENLIRIN => self.glass_case.audit.is_some() && self.glass_case.standard.is_none(),
            _ => false,
        };
        if pickup
            && self.glass_case.failure().is_none()
            && self.glass_ready()
            && site.physical_speed().abs() <= 15.
        {
            self.glass_case.pending = self.glass_recovery(site, input);
        }
        if site.system != Site::LARERIA {
            return;
        }
        self.advance_clinic(site);
        if let Some((index, v, armed)) = self.glass_case.arm {
            if !armed {
                if site.visit != v
                    || if index == 3 {
                        self.cradle_contact().is_none()
                    } else {
                        self.active_face().is_none_or(|(j, _)| j != index)
                    }
                {
                    self.cancel_glass_work()
                }
                return;
            }
            let Some(((i, start), (j, end))) = first.zip(self.glass_open()) else {
                self.cancel_glass_work();
                return;
            };
            if i != j
                || start.clock.checked_add(1) != Some(end.clock)
                || start.tick.checked_add(1) != Some(end.tick)
            {
                self.cancel_glass_work();
                return;
            }
            let k = self.glass_case.repairs[i].get_or_insert(Repair {
                start,
                end,
                ticks: 0,
            });
            k.end = end;
            k.ticks += 1;
            if k.ticks == WORK {
                self.cancel_glass_work()
            }
        }
    }
    fn glass_recovery(&self, site: Anchor, input: FlightInput) -> Option<Recovery> {
        if pickup_position(self, site)?
            .subtract(site.pose()?.position)
            .length()
            >= 85.
        {
            return None;
        }
        let space = self.service_snapshot()?;
        if space.used_tonnes >= space.hold_capacity_tonnes {
            return None;
        }
        let scoop = self
            .modular
            .scoop_item_at(self.commander_id()?.seed(), site.tick, site.visit)?
            .id;
        let recovery = Recovery {
            site,
            revision: self.commander_account.as_ref()?.revision().checked_add(1)?,
            scoop,
            controls: [input.pitch, input.yaw, input.roll],
        };
        recovery.valid(self).then_some(recovery)
    }
    pub fn publish_glass_progress<T>(
        &mut self,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<Option<(&'static str, T)>, String> {
        if self.glass_meridian.is_none() {
            return Ok(None);
        }
        let c = &self.glass_case;
        if c.failure().is_some() {
            return Ok(None);
        }
        let install = c.installed.is_none() && (0..3).all(|i| c.done(i));
        if !install && c.pending.is_none() {
            return Ok(None);
        }
        let mut case = c.clone();
        let revision = self
            .commander_account
            .as_ref()
            .and_then(|a| a.revision().checked_add(1))
            .ok_or("Account exhausted")?;
        let msg = if install {
            case.installed = Some(revision);
            "Standard installed. Select the Lareria clinic cradle."
        } else if let Some(r) = case.pending.take() {
            if r.site.tick != self.state.tick || r.revision != revision {
                return Ok(None);
            }
            if r.site.system == Site::NAVIDOR {
                case.recorder = Some(r);
                "Original 8 kg recorder aboard. Meet Sorel at Enmadan."
            } else {
                case.standard = Some(r);
                "1,008 kg protected. Recalibrate three Lareria relay faces."
            }
        } else {
            return Ok(None);
        };
        self.publish_case(case, publish).map(|t| Some((msg, t)))
    }
    pub fn glass_guidance(&self) -> Option<String> {
        let site = self.glass_site()?;
        let ray = site.pose()?;
        if let Some(reason) = self.glass_case.failure() {
            return Some(reason.into());
        }
        if let Some(text) = self.clinic_guidance() {
            return Some(text);
        }
        let bodies = self.glass_bodies();
        let (id, p) = bodies
            .iter()
            .filter(|(id, _)| {
                matches!(
                    id,
                    GlassBody::Recorder
                        | GlassBody::Standard
                        | GlassBody::Inner
                        | GlassBody::Middle
                        | GlassBody::Outer
                )
            })
            .filter(|(id, _)| {
                !RELAYS
                    .iter()
                    .position(|b| b == id)
                    .is_some_and(|i| self.glass_case.done(i))
            })
            .min_by_key(|(id, _)| {
                self.selected_orbital_target() != Some(TargetIdentity::Glass(*id))
            })?;
        let d = ray
            .orientation
            .inverse_coordinates(p.position.subtract(ray.position));
        let hint = if let Some(i) = RELAYS.iter().position(|b| b == id) {
            let ticks = self.glass_case.repairs[i].map_or(0, |r| r.ticks);
            let state = match self.glass_case.arm {
                Some((_, _, true)) => "ARMED",
                Some(_) => "ENTER ARM",
                None => "TAB / ENTER",
            };
            format!("{:.1}/20 S {state}", ticks as f64 / 60.)
        } else {
            "SCOOP R0 U-45 F55 <=15 M/S".into()
        };
        Some(format!(
            "{} R{:+.0} U{:+.0} F{:+.0} {hint}",
            id.label(),
            d.x,
            d.y,
            d.z
        ))
    }
}
