//! Each attained 60 Hz step transfers one sixtieth of a unit while connected.
use super::{INVALID, WorkAuthority};
use crate::save::{Reader, SaveError, Writer};

pub(super) const CAPACITY: u32 = 10_000 * 60;
const OPEN: u16 = 20 * 60;
const VERIFY: u16 = 60;
const MAX_SEGMENTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::flight) struct Reading {
    pub range: f64,
    pub speed: f64,
    pub aim: f64,
}

impl Reading {
    pub fn qualifies(self) -> bool {
        (50.0..=150.0).contains(&self.range)
            && (0.0..=1.0).contains(&self.speed)
            && (0.0..=2f64.to_radians()).contains(&self.aim)
    }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    visit: u64,
    revision: u64,
    first: u64,
    last: u64,
    ticks: u16,
    observation: bool,
    dry: bool,
    endpoint: Reading,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Meter {
    pub opened: Option<u64>,
    pub verified: Option<u64>,
    history: Vec<Segment>,
}

impl Meter {
    pub fn load(&self, sequence: u64) -> u32 {
        self.opened.unwrap_or(sequence).min(u64::from(CAPACITY)) as u32
    }

    pub fn elapsed(&self, observation: bool) -> u16 {
        self.history
            .iter()
            .filter(|s| s.observation == observation)
            .map(|s| s.ticks)
            .sum()
    }

    pub fn ready(&self) -> bool {
        self.verified.is_none()
            && if self.opened.is_some() {
                self.elapsed(true) == VERIFY
            } else {
                self.elapsed(false) == OPEN
            }
    }

    /// The World supplies two matching, attained endpoints around a physical step.
    /// A gap in this visit can share the authority segment, but earns no intervals.
    pub fn credit(&mut self, who: WorkAuthority, sequence: u64, sample: Reading) {
        let observation = self.opened.is_some();
        let target = if observation { VERIFY } else { OPEN };
        if self.verified.is_some() || !sample.qualifies() || self.elapsed(observation) >= target {
            return;
        }
        let dry = self.opened.unwrap_or(sequence - 1) >= u64::from(CAPACITY);
        if let Some(s) = self.history.last_mut()
            && (s.visit, s.revision, s.observation, s.dry)
                == (who.visit, who.revision, observation, dry)
        {
            s.last = sequence;
            s.ticks += 1;
            s.endpoint = sample;
        } else if self.history.len() < MAX_SEGMENTS {
            self.history.push(Segment {
                visit: who.visit,
                revision: who.revision,
                first: sequence,
                last: sequence,
                ticks: 1,
                observation,
                dry,
                endpoint: sample,
            });
        }
    }

    pub fn publish(&mut self, sequence: u64) {
        if self.opened.is_none() {
            self.opened = Some(sequence);
        } else {
            self.verified = Some(sequence);
        }
    }

    pub fn write(&self, w: &mut Writer) {
        w.option(self.opened.as_ref(), |w, v| w.u64(*v));
        w.option(self.verified.as_ref(), |w, v| w.u64(*v));
        w.u16(self.history.len() as u16);
        for s in &self.history {
            w.u64(s.visit);
            w.u64(s.revision);
            w.u64(s.first);
            w.u64(s.last);
            w.u16(s.ticks);
            w.bool(s.observation);
            w.bool(s.dry);
            for x in [s.endpoint.range, s.endpoint.speed, s.endpoint.aim] {
                w.u64(x.to_bits());
            }
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let opened = r.option(Reader::u64)?;
        let verified = r.option(Reader::u64)?;
        let count = usize::from(r.u16()?);
        if count > MAX_SEGMENTS {
            return Err(INVALID);
        }
        let mut history = Vec::with_capacity(count);
        for _ in 0..count {
            history.push(Segment {
                visit: r.u64()?,
                revision: r.u64()?,
                first: r.u64()?,
                last: r.u64()?,
                ticks: r.u16()?,
                observation: r.bool()?,
                dry: r.bool()?,
                endpoint: Reading {
                    range: f64::from_bits(r.u64()?),
                    speed: f64::from_bits(r.u64()?),
                    aim: f64::from_bits(r.u64()?),
                },
            });
        }
        Ok(Self {
            opened,
            verified,
            history,
        })
    }

    pub fn validate(&self, state: &super::State, world: &super::World) -> Result<(), SaveError> {
        let mut previous = 0;
        let mut ticks = [0u16; 2];
        for s in &self.history {
            if s.first <= previous
                || s.last < s.first
                || s.last > state.sequence
                || s.ticks == 0
                || u64::from(s.ticks) > s.last - s.first + 1
                || !s.endpoint.qualifies()
                || s.revision < state.issue.revision
                || world
                    .commander_account
                    .as_ref()
                    .is_none_or(|a| s.revision > a.revision())
                || !state.segment_in_visit(s.visit, s.first, s.last)
            {
                return Err(INVALID);
            }
            let start = s.first - 1;
            let dry = if s.observation {
                self.opened.ok_or(INVALID)? >= u64::from(CAPACITY)
            } else {
                start >= u64::from(CAPACITY)
            };
            if s.dry != dry
                || self.opened.is_some_and(|opening| {
                    if s.observation {
                        s.first <= opening
                    } else {
                        s.last > opening
                    }
                })
                || self.verified.is_some_and(|v| s.last > v)
                || !s.observation && !dry && s.last > u64::from(CAPACITY)
            {
                return Err(INVALID);
            }
            let t = &mut ticks[usize::from(s.observation)];
            *t = t.checked_add(s.ticks).ok_or(INVALID)?;
            previous = s.last;
        }
        if ticks[0] > OPEN
            || ticks[1] > VERIFY
            || self.opened.is_some_and(|s| {
                s == 0 || s == u64::from(CAPACITY) || s > state.sequence || ticks[0] != OPEN
            })
            || self.verified.is_some_and(|s| {
                self.opened.is_none_or(|o| s <= o) || s > state.sequence || ticks[1] != VERIFY
            })
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
