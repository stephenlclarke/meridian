//! Escort progress is measured on the physical clock. Leaving the corridor
//! stops the tender at its next waypoint. A later visit may rejoin it.
use super::*;
const WAYPOINTS: usize = 120;
const SECOND: u64 = 60;
const PASSAGE: u64 = 900 * SECOND;
fn waypoint(w: &World, n: usize) -> Option<Vec3> {
    let centre = w.station_data.as_ref()?.station_pose().pose.position;
    Some(centre.add(Vec3::new(300., 300., 14000. - 105. * n as f64)))
}
fn accompanied(w: &World, observer: Anchor, n: usize) -> Option<bool> {
    Some(observer.pose()?.position.subtract(waypoint(w, n)?).length() <= 1500.)
}
impl Log {
    pub(in crate::flight) fn escort_reserve(&self) -> usize {
        // Encoded system, visit, two clocks, and eight f32 motion values.
        const ANCHOR_BYTES: usize = 3 + 3 * 8 + 8 * 4;
        self.tracks
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                self.next(*i as u8)
                    .is_some_and(|(_, s)| s.action == Kind::Escort)
            })
            .map(|(_, track)| WAYPOINTS.saturating_sub(track.len()) * ANCHOR_BYTES)
            .sum()
    }
    pub(super) fn elapsed(&self, id: u8, clock: u64, tick: u64) -> u64 {
        let track = &self.tracks[usize::from(id)];
        let track = &track[..track.partition_point(|a| a.tick <= tick)];
        let start = track
            .last()
            .map(|a| a.clock)
            .or_else(|| self.departure(id).map(|a| a.clock))
            .unwrap_or(clock);
        track.len() as u64 * SECOND + clock.saturating_sub(start).min(SECOND)
    }
    fn departure(&self, id: u8) -> Option<Anchor> {
        self.records(id)
            .find_map(|e| match (e.step()?.action, e.proof) {
                (Kind::Dispatch, Witness::Field(a)) => Some(a),
                _ => None,
            })
    }
    pub(super) fn check_tracks(&self, w: &World) -> Result<(), SaveError> {
        for (id, track) in self.tracks.iter().enumerate() {
            if track.is_empty() {
                continue;
            }
            let id = id as u8;
            let mut last = self.departure(id).ok_or(INVALID)?;
            for (i, &a) in track.iter().enumerate() {
                a.validate(w)
                    .map_err(|_| SaveError::InvalidState("escort waypoint flight chronology"))?;
                if a.system != last.system
                    || a.visit < last.visit
                    || a.clock.saturating_sub(last.clock) < SECOND
                    || a.tick.saturating_sub(last.tick) < SECOND
                    || accompanied(w, a, i + 1) != Some(true)
                {
                    return Err(INVALID);
                }
                last = a;
            }
            if let Some(e) = self
                .records(id)
                .find(|e| e.step().is_some_and(|s| s.action == Kind::Escort))
                && !matches!(e.proof,Witness::Field(a) if a.clock>=last.clock&&a.tick>=last.tick&&a.visit>=last.visit)
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    fn ready(&self) -> Option<Entry> {
        self.records(3)
            .find(|e| e.step().is_some_and(|s| s.action == Kind::Ready))
    }
    pub(super) fn tender_wait(&self, id: u8, index: u8, tick: u64) -> Option<u64> {
        if id != 3 || index != 15 {
            return None;
        }
        let elapsed = self.ready().map_or(0, |e| tick.saturating_sub(e.tick));
        let seconds = PASSAGE.saturating_sub(elapsed).div_ceil(SECOND);
        (seconds > 0).then_some(seconds)
    }
    pub(super) fn authorise(&self, id: u8, index: u8, tick: u64) -> Result<(), &'static str> {
        if self.tender_wait(id, index, tick).is_some() {
            return Err("Wait for the final impact before collecting the survivors.");
        }
        Ok(())
    }
    // The fixed train has one primary, six secondary bodies and 80 fragments.
    // Recharge is one normalised shield unit per active second. Each wave
    // applies its combined load before the next interval starts.
    fn impact(&self, now: u64) -> (u32, u32, u32) {
        let Some(start) = self.ready() else {
            return (100, 100, 0);
        };
        let seconds = (now.saturating_sub(start.tick) / SECOND).min(900) as u32;
        let anchors = self.records(3).any(|e| e.decision == 1);
        let redirect = self
            .records(3)
            .find(|e| e.index == 14)
            .map_or(u64::MAX, |e| e.tick.saturating_sub(start.tick) / SECOND);
        let mut shield = 100u32;
        let mut hull = 100u32;
        let mut previous = 0;
        for (time, fragments) in [(300u32, 26u32), (600, 27), (900, 27)] {
            if seconds < time {
                break;
            }
            let heavy = if anchors { 10 } else { 50 };
            let gravel = if anchors { 4 } else { 1 };
            let mut load = heavy * 2 + gravel * fragments;
            if redirect < u64::from(time) {
                load = load.saturating_sub(if anchors { 50 } else { 60 })
            } else if time == 900 {
                load += if anchors { 90 } else { 150 }
            }
            shield = (shield + time - previous).min(100);
            hull = hull.saturating_sub(load.saturating_sub(shield));
            shield = shield.saturating_sub(load);
            previous = time;
            if hull == 0 {
                break;
            }
        }
        if hull > 0 {
            shield = (shield + seconds - previous).min(100)
        }
        let evacuated = if hull > 0 || (anchors && redirect < 1080) {
            6
        } else if anchors {
            4
        } else {
            3
        };
        (shield, hull, evacuated)
    }
    pub(super) fn spindle(&self) -> (u32, u32, u32) {
        let (shield, hull, alive) = self.impact(u64::MAX);
        (
            shield,
            hull,
            if hull > 0 {
                78000
            } else if alive == 6 {
                48000
            } else {
                18000
            },
        )
    }
}
impl World {
    pub(in crate::flight) fn advance_escort(&mut self) {
        if self.outer.entries.is_empty()
            || self
                .navigation
                .is_none_or(|n| n.snapshot(0).system.galaxy == 0)
        {
            return;
        }
        let Some(a) = self.expedition_anchor() else {
            return;
        };
        let Some((id, _, s)) = self.field_step(a) else {
            return;
        };
        if s.action != Kind::Escort {
            return;
        }
        let n = self.outer.tracks[usize::from(id)].len() + 1;
        if n <= WAYPOINTS
            && self.outer.elapsed(id, a.clock, a.tick) >= n as u64 * SECOND
            && accompanied(self, a, n) == Some(true)
        {
            self.outer.tracks[usize::from(id)].push(a);
        }
    }
    pub fn expedition_status(&self) -> Vec<String> {
        let mut lines = self
            .outer
            .settlement()
            .map(|s| s.accounting())
            .unwrap_or_default();
        for (id, story) in STORIES.iter().enumerate() {
            let id = id as u8;
            let Some(last) = self.outer.records(id).next_back() else {
                continue;
            };
            if last.final_claim() {
                lines.push(format!(
                    "{} closed | {} CR | {}",
                    story.id,
                    self.outer.fee(last) / 10,
                    story.clue
                ));
            } else {
                lines.push(format!("{} | {}", story.id, story.title));
            }
            if self
                .outer
                .next(id)
                .is_some_and(|(_, s)| s.action == Kind::Escort)
            {
                lines.push(format!(
                    "Approach {} / 120 | Follow within 1500 m",
                    self.outer.tracks[id as usize].len()
                ));
            }
            if let Some(e) = self.outer.records(id).rev().find(|e| e.decision != 0)
                && let Some(Kind::Decide(left, right)) = e.step().map(|s| s.action)
            {
                lines.push(if e.decision == 1 { left } else { right }.into());
            }
        }
        if let Some(start) = self.outer.ready() {
            let (shield, hull, alive) = self.outer.impact(self.state.tick);
            lines.push(format!(
                "Spindle {}s | shield {shield} | hull {hull} | {alive}/6 accounted",
                PASSAGE.saturating_sub(self.state.tick - start.tick) / SECOND
            ));
        }
        lines
    }
}
