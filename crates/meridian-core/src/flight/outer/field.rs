use super::*;
impl Log {
    fn location(
        &self,
        w: &World,
        story: u8,
        index: u8,
        step: Step,
        now: Anchor,
    ) -> Option<RigidPose> {
        let origin = w.station_data.as_ref()?.station_pose().pose.position;
        let i = match step.action {
            Kind::Escort => index.checked_sub(1)?,
            Kind::Scan if story == 1 && matches!(index, 2 | 4) => index - 1,
            Kind::Work
                if (story == 1 && index == 10) || (story == 0 && matches!(index, 13 | 14)) =>
            {
                if story == 1 {
                    9
                } else {
                    11
                }
            }
            _ => index,
        };
        let n = f64::from(i);
        let mut position = origin.add(Vec3::new(
            (n % 3. - 1.) * 380.,
            (n % 2.) * 320.,
            14800. - (n % 4.) * 350.,
        ));
        if matches!(step.action, Kind::Dispatch | Kind::Escort) {
            let elapsed = if step.action == Kind::Escort {
                self.elapsed(story, now.clock)
            } else {
                0
            };
            position = origin.add(Vec3::new(
                300.,
                300.,
                14000. - (elapsed.min(7200) as f64) * 1.75,
            ));
        }
        Some(RigidPose {
            position,
            orientation: Basis3::IDENTITY,
        })
    }
    pub(super) fn contact(
        &self,
        w: &World,
        e: Entry,
        s: Step,
        a: Anchor,
        live: bool,
    ) -> Result<(), &'static str> {
        let owner = w.commander_id().ok_or("No commander")?.seed();
        if s.body == GlassBody::GlassDrone
            && e.index == 0
            && w.modular
                .identification_item_at(owner, a.tick, a.visit)
                .is_none()
        {
            return Err("Fit Identification targeting to identify the drone.");
        }
        if matches!(e.story, 0 | 1) && w.modular.outer_scanner(owner, a.tick, a.visit).is_none() {
            return Err("Fit a targeting computer.");
        }
        let ray = a.pose().ok_or("Invalid observer")?;
        let node = self
            .location(w, e.story, e.index, s, a)
            .ok_or("Target unavailable")?;
        if s.action == Kind::Escort {
            if self.tracks[usize::from(e.story)].len() < 120
                || ray.position.subtract(node.position).length() > 1500.
            {
                return Err(
                    "Stay with the tender. Confirm within 1,500 m at the end of its approach.",
                );
            }
            return Ok(());
        }
        let vector = node.position.subtract(ray.position);
        if vector.dot(ray.orientation.z) < vector.length() * 2f64.to_radians().cos() {
            return Err("Aim within two degrees of the contact.");
        }
        let range = s
            .body
            .model()
            .mesh()
            .and_then(|m| m.ray_distance(node, ray, 1500.))
            .ok_or("Centre the actual surface within 1,500 m.")?;
        if live && !w.orbital_surface_unobstructed(ray, range) {
            return Err("Clear the sight line.");
        }
        if matches!(s.action, Kind::Work | Kind::Recover) {
            if !(50.0..=150.0).contains(&range) || a.physical_speed().abs() > 1. {
                return Err("Stop 50 to 150 m from the surface, speed at most 1 m/s.");
            }
        } else if range < 250. {
            return Err("Hold 250 to 1,500 m from the surface.");
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn expedition_anchor(&self) -> Option<Anchor> {
        let nav = self.navigation?.snapshot(0);
        (nav.system.galaxy != 0
            && self.state.mode == FlightMode::Flight
            && nav.travel.is_none()
            && self.pulse.alive())
        .then(|| {
            Solar::anchor(
                self.snapshot(),
                nav.system,
                nav.visit,
                self.combat.physical_tick(),
            )
        })
    }
    pub(super) fn field_step(&self, a: Anchor) -> Option<(u8, u8, Step)> {
        self.outer.field_step(a)
    }
}
impl Log {
    fn field_step(&self, a: Anchor) -> Option<(u8, u8, Step)> {
        STORIES.iter().enumerate().find_map(|(i, mission)| {
            let (index, s) = self.next(i as u8)?;
            (s.space() && mission.site(s) == a.system).then_some((i as u8, index, s))
        })
    }
}
impl World {
    pub(in crate::flight) fn expedition_body(&self) -> Option<(GlassBody, RigidPose)> {
        self.expedition_body_at(self.expedition_anchor()?)
    }
    pub(in crate::flight) fn expedition_body_at(
        &self,
        a: Anchor,
    ) -> Option<(GlassBody, RigidPose)> {
        if a.system.galaxy == 0 {
            return None;
        }
        // On replay later confirmations and escort samples must not move or
        // retire a contact that blocked this particular physical step.
        let mut history;
        let log = if self.outer.entries.last().is_some_and(|e| e.tick > a.tick)
            || self
                .outer
                .tracks
                .iter()
                .any(|track| track.last().is_some_and(|p| p.tick > a.tick))
        {
            history = (*self.outer).clone();
            history.entries.retain(|e| e.tick <= a.tick);
            for track in &mut history.tracks {
                track.retain(|p| p.tick <= a.tick)
            }
            &history
        } else {
            &self.outer
        };
        let (id, index, s) = log.field_step(a)?;
        Some((s.body, log.location(self, id, index, s, a)?))
    }
    pub fn expedition_guidance(&self) -> Option<String> {
        let a = self.expedition_anchor()?;
        let (id, index, s) = self.field_step(a)?;
        let object = self.outer.location(self, id, index, s, a)?;
        let ray = a.pose()?;
        let v = ray
            .orientation
            .inverse_coordinates(object.position.subtract(ray.position));
        let action = match s.action {
            Kind::Work | Kind::Recover => "50-150 M STOP",
            Kind::Escort => "FOLLOW TO PORT",
            _ => "250-1500 M",
        };
        Some(format!(
            "{} TAB F6 {} R{:+.0} U{:+.0} F{:+.0}",
            STORIES[id as usize].id, action, v.x, v.y, v.z
        ))
    }
}
