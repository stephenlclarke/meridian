//! Replay custody, timing and physical receiving before allowing Continue.
use super::{
    Anchor, Case, Contact, INVALID, LedgerRelease, Reader, Recovery, Repair, SaveError, Site, Trip,
    WORK, World, Writer, scene,
};
impl Recovery {
    fn encode(&self, w: &mut Writer) {
        self.site.encode(w);
        w.u64(self.revision);
        w.u64(self.scoop);
        for c in self.controls {
            w.f32(c)
        }
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            site: Anchor::decode(r)?,
            revision: r.u64()?,
            scoop: r.u64()?,
            controls: r.array(|r| r.f32())?,
        })
    }
    fn check(self, w: &World, site: Site, tick: u64, revision: u64) -> Result<(), SaveError> {
        self.site.validate(w)?;
        if self.site.system != site
            || self.site.tick <= tick
            || self.revision <= revision
            || self.revision > w.commander_account.as_ref().ok_or(INVALID)?.revision()
            || !self.valid(w)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
impl Case {
    pub(in crate::flight) fn encode(&self, w: &mut Writer) -> Result<(), SaveError> {
        self.encode_impacts(w)?;
        w.option(self.recorder.as_ref(), |w, r| r.encode(w));
        w.option(self.audit.as_ref(), |w, a| a.encode(w));
        w.option(self.standard.as_ref(), |w, s| s.encode(w));
        for item in &self.repairs {
            w.option(item.as_ref(), |w, k| {
                k.start.encode(w);
                k.end.encode(w);
                w.u16(k.ticks)
            })
        }
        w.option(self.installed.as_ref(), |w, r| w.u64(*r));
        w.u8(self.trips.len().try_into().map_err(|_| INVALID)?);
        for trip in &self.trips {
            trip.encode(w)?
        }
        w.option(self.release.as_ref(), |w, (a, p)| {
            a.encode(w);
            w.bool(*p == LedgerRelease::Public)
        });
        w.option(self.archive.as_ref(), |w, (a, r)| {
            a.encode(w);
            w.u64(*r)
        });
        Ok(())
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        let impacts = Self::decode_impacts(r)?;
        let recorder = r.option(Recovery::decode)?;
        let audit = r.option(Contact::decode)?;
        let standard = r.option(Recovery::decode)?;
        let repairs = r.array(|r| {
            r.option(|r| {
                Ok(Repair {
                    start: Anchor::decode(r)?,
                    end: Anchor::decode(r)?,
                    ticks: r.u16()?,
                })
            })
        })?;
        let installed = r.option(|r| r.u64())?;
        let count = r.u8()?;
        if count > 2 {
            return Err(INVALID);
        }
        let trips = (0..count)
            .map(|_| Trip::decode(r, w))
            .collect::<Result<Vec<_>, _>>()?;
        let release = r.option(|r| {
            Ok((
                Contact::decode(r)?,
                if r.bool()? {
                    LedgerRelease::Public
                } else {
                    LedgerRelease::Arbitration
                },
            ))
        })?;
        let archive = r.option(|r| Ok((Contact::decode(r)?, r.u64()?)))?;
        Ok(Self {
            impacts,
            recorder,
            audit,
            standard,
            repairs,
            installed,
            trips,
            release,
            archive,
            ..Self::default()
        })
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        self.validate_impacts(w)?;
        if self.recorder.is_none()
            && (self.audit.is_some()
                || self.standard.is_some()
                || self.installed.is_some()
                || !self.trips.is_empty()
                || self.repairs.iter().any(Option::is_some)
                || self.release.is_some()
                || self.archive.is_some())
        {
            return Err(INVALID);
        }
        let Some(rec) = self.recorder else {
            return Ok(());
        };
        let permission = w.glass_meridian.ok_or(INVALID)?;
        rec.check(
            w,
            Site::NAVIDOR,
            w.clocks_measured().ok_or(INVALID)?,
            permission.revision(),
        )?;
        if let Some(a) = self.audit {
            a.validate(Site::ENMADAN, w)?;
            if a.clock <= rec.site.clock
                || a.tick <= rec.site.tick
                || a.dock.visit() <= rec.site.visit
            {
                return Err(INVALID);
            }
        }
        if let Some(s) = self.standard {
            let a = self.audit.ok_or(INVALID)?;
            s.check(w, Site::ENLIRIN, a.tick, rec.revision)?;
            if s.site.clock <= a.clock || s.site.visit <= a.dock.visit() {
                return Err(INVALID);
            }
        }
        self.check_repairs(w)?;
        if !self.trips.is_empty() {
            self.installed.ok_or(INVALID)?;
            let last = self
                .repairs
                .iter()
                .flatten()
                .map(|k| k.end.tick)
                .max()
                .ok_or(INVALID)?;
            self.validate_trips(w, last)?;
        }
        if let Some((a, _)) = self.release {
            let last = self.trips.last().and_then(Trip::end).ok_or(INVALID)?;
            a.validate(Site::AVENOR, w)?;
            if !self.delivered()
                || a.tick <= last.tick
                || a.clock <= last.clock
                || a.dock.visit() <= last.visit
            {
                return Err(INVALID);
            }
        }
        if let Some((a, r)) = self.archive {
            let (prior, _) = self.release.ok_or(INVALID)?;
            a.validate(Site::AVENOR, w)?;
            if a.tick < prior.tick
                || a.clock < prior.clock
                || a.dock.sequence() < prior.dock.sequence()
                || r <= self.installed.ok_or(INVALID)?
                || r > w.commander_account.as_ref().ok_or(INVALID)?.revision()
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    fn check_repairs(&self, w: &World) -> Result<(), SaveError> {
        for (i, row) in self.repairs.iter().enumerate() {
            let Some(k) = row else { continue };
            let s = self.standard.ok_or(INVALID)?;
            for a in [k.start, k.end] {
                a.validate(w)?;
                if a.visit <= s.site.visit
                    || a.tick <= s.site.tick
                    || a.clock <= s.site.clock
                    || scene::face(w, i, a).is_none()
                {
                    return Err(INVALID);
                }
            }
            if k.ticks == 0
                || k.ticks > WORK
                || k.end.visit < k.start.visit
                || k.end
                    .tick
                    .checked_sub(k.start.tick)
                    .is_none_or(|d| d < u64::from(k.ticks))
            {
                return Err(INVALID);
            }
            for other in self.repairs.iter().flatten() {
                let total: u64 = self
                    .repairs
                    .iter()
                    .flatten()
                    .filter(|a| a.start.clock >= k.start.clock && a.end.clock <= other.end.clock)
                    .map(|a| u64::from(a.ticks))
                    .sum();
                if total > other.end.clock.saturating_sub(k.start.clock) {
                    return Err(INVALID);
                }
            }
        }
        if let Some(rev) = self.installed
            && (!(0..3).all(|i| self.done(i))
                || rev <= self.standard.ok_or(INVALID)?.revision
                || rev > w.commander_account.as_ref().ok_or(INVALID)?.revision())
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
