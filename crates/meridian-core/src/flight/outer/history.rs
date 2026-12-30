use super::*;
use crate::save::Mission;
const CAMPAIGNS: [Mission; STORIES.len()] = [
    Mission::C02,
    Mission::C03,
    Mission::C04,
    Mission::C05,
    Mission::C06,
    Mission::C07,
];
const TAG: &[u8; 8] = b"MEROUT02";
const INLINE: &[u8; 8] = b"MEROUT01";

impl Log {
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        if self.entries.is_empty() {
            return;
        }
        w.bytes.extend(TAG);
        w.u16(self.entries.len() as u16);
        for e in &self.entries {
            let start = w.bytes.len();
            w.u8(e.story);
            w.u8(e.index);
            w.u8(e.decision);
            w.u64(e.tick);
            w.u64(e.revision);
            match e.proof {
                Witness::Station(d) => {
                    w.bool(false);
                    d.encode_save(w);
                }
                Witness::Field(a) => {
                    w.bool(true);
                    a.encode(w);
                }
            }
            // A drive purchase (GATE) is still shared ship history.
            if let Some(&id) = CAMPAIGNS.get(usize::from(e.story)) {
                w.record_mission(id, start);
            }
        }
    }
    pub(in crate::flight) fn track_bytes(&self) -> usize {
        self.tracks.iter().map(Vec::len).sum::<usize>() * 59
    }
    pub(in crate::flight) fn encode_tracks(&self, w: &mut Writer) {
        for track in &self.tracks {
            w.u8(track.len() as u8);
            for a in track {
                a.encode(w)
            }
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let inline = r.starts(INLINE);
        if !inline && !r.starts(TAG) {
            return Ok(Self::default());
        }
        r.fixed::<8>()?;
        let n = usize::from(r.u16()?);
        if !(1..=MAX).contains(&n) {
            return Err(INVALID);
        }
        let mut entries = Vec::with_capacity(n);
        for _ in 0..n {
            entries.push(Entry {
                story: r.u8()?,
                index: r.u8()?,
                decision: r.u8()?,
                tick: r.u64()?,
                revision: r.u64()?,
                proof: if r.bool()? {
                    Witness::Field(Anchor::decode(r)?)
                } else {
                    Witness::Station(DockContext::decode_save(r)?)
                },
            })
        }
        let mut log = Self {
            entries,
            ..Self::default()
        };
        if inline {
            log.decode_tracks(r)?;
        }
        Ok(log)
    }
    pub(in crate::flight) fn decode_tracks(&mut self, r: &mut Reader<'_>) -> Result<(), SaveError> {
        if self.track_bytes() != 0 {
            return Err(INVALID);
        }
        for track in &mut self.tracks {
            let count = r.u8()?;
            if count > 120 {
                return Err(INVALID);
            }
            for _ in 0..count {
                track.push(Anchor::decode(r)?);
            }
        }
        Ok(())
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        let mut past = Self::default();
        self.check_tracks(w)?;
        self.settlement()?;
        past.tracks.clone_from(&self.tracks);
        let account = w.commander_account.as_ref().ok_or(INVALID)?;
        let mut visit = 0;
        let mut revision = 0;
        let mut tick = 0;
        let mut crossings = w.jump_journal.crossings();
        let mut next = crossings.next();
        let mut last = 0;
        for &e in &self.entries {
            if e.revision <= revision
                || e.revision > account.revision()
                || e.tick < tick
                || e.proof.visit() < visit
            {
                return Err(INVALID);
            }
            revision = e.revision;
            tick = e.tick;
            visit = e.proof.visit();
            match e.proof {
                Witness::Station(d) => {
                    if d.origin() != DockOrigin::PhysicalEntry {
                        return Err(INVALID);
                    }
                    super::super::ammunition::validate_physical_berth_event(
                        w, account, d, tick, revision, None,
                    )?;
                    w.jump_journal.validate_berth_at(d, tick)?;
                }
                Witness::Field(a) => {
                    a.validate(w).map_err(|_| {
                        SaveError::InvalidState("expedition observation chronology")
                    })?;
                    if a.tick != tick {
                        return Err(INVALID);
                    }
                }
            }
            let system = e.proof.system();
            if e.story == GATE {
                if e.index != 0
                    || e.decision != 0
                    || !matches!(e.proof, Witness::Station(_))
                    || VENDORS.get(system.galaxy as usize) != Some(&system.system)
                    || revision <= last
                {
                    return Err(INVALID);
                }
                if let Some((origin, v, r, t)) = next {
                    if origin.galaxy != system.galaxy || v <= visit || r <= revision || t < tick {
                        return Err(INVALID);
                    }
                    last = r;
                    next = crossings.next();
                } else {
                    last = u64::MAX
                }
            } else {
                let (index, s) = past.next(e.story).ok_or(INVALID)?;
                let story = &STORIES[e.story as usize];
                if e.index != index
                    || story.site(s) != system
                    || s.space() != matches!(e.proof, Witness::Field(_))
                    || (if matches!(s.action, Kind::Decide(..)) {
                        !matches!(e.decision, 1 | 2)
                    } else {
                        e.decision != 0
                    })
                {
                    return Err(INVALID);
                }
                past.authorise(e.story, index, tick).map_err(|_| INVALID)?;
                past.admission(w, e.story, tick, revision - 1)
                    .map_err(|_| INVALID)?;
                if let Witness::Field(a) = e.proof {
                    past.contact(w, e, s, a, false).map_err(|_| INVALID)?;
                }
                if s.action == Kind::Receive
                    && !past.records(e.story).next_back().is_some_and(|x| {
                        x.proof.visit() <= visit
                            && x.tick < tick
                            && x.step().is_some_and(|p| p.action == Kind::Escort)
                    })
                {
                    return Err(INVALID);
                }
            }
            past.entries.push(e);
        }
        let nav = w.navigation.ok_or(INVALID)?.snapshot(0);
        if next.is_some()
            || nav.travel.is_some_and(|p| {
                p.destination.galaxy != nav.system.galaxy
                    && (last != u64::MAX || w.navigation_trade.carries_lesson())
            })
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
