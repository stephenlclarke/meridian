use super::*;
use crate::save::{Reader, Writer};
const INVALID: SaveError = SaveError::InvalidState("original clinic custody");

impl Contact {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        self.dock.encode_save(w);
        w.u64(self.tick);
        w.u64(self.clock);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            dock: DockContext::decode_save(r)?,
            tick: r.u64()?,
            clock: r.u64()?,
        })
    }
    pub(in crate::flight) fn validate(
        self,
        system: SystemId,
        world: &World,
    ) -> Result<(), SaveError> {
        if self.dock.origin() != DockOrigin::PhysicalEntry
            || self.dock.system() != system
            || Some(self.dock.owner()) != world.commander_id()
            || Some(self.dock.ship()) != world.player_ship_id()
            || self.dock.tick() > self.tick
            || self.tick > world.state.tick
            || self.clock > self.tick
            || self.clock > world.combat.physical_tick()
            || world
                .jump_journal
                .visit_origin(self.dock.visit())
                .1
                .is_some_and(|arrival| self.clock < arrival)
        {
            return Err(INVALID);
        }
        world
            .jump_journal
            .validate_passenger_berth(self.dock, self.tick)
    }
}

impl State {
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.samples.len() as u8);
        for sample in &self.samples {
            sample.pickup.encode(w);
            w.u64(sample.pickup_revision);
            w.option(sample.objective.as_ref(), |w, c| c.encode(w));
            match sample.end {
                None => w.u8(0),
                Some(End::Received(c, rev)) => {
                    w.u8(1);
                    c.encode(w);
                    w.u64(rev);
                }
                Some(End::Expired(revision)) => {
                    w.u8(2);
                    w.u64(revision);
                }
                Some(End::Lost { clock, revision }) => {
                    w.u8(3);
                    w.u64(clock);
                    w.u64(revision);
                }
            }
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let count = usize::from(r.u8()?);
        if !(1..=STOCK).contains(&count) {
            return Err(INVALID);
        }
        let mut samples = Vec::with_capacity(count);
        for _ in 0..count {
            samples.push(Sample {
                pickup: Contact::decode(r)?,
                pickup_revision: r.u64()?,
                objective: r.option(Contact::decode)?,
                end: match r.u8()? {
                    0 => None,
                    1 => Some(End::Received(Contact::decode(r)?, r.u64()?)),
                    2 => Some(End::Expired(r.u64()?)),
                    3 => Some(End::Lost {
                        clock: r.u64()?,
                        revision: r.u64()?,
                    }),
                    _ => return Err(INVALID),
                },
            });
        }
        Ok(Self { samples })
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let mut prior = None;
        for sample in &self.samples {
            let p = sample.pickup;
            p.validate(SystemId::CEDAMAR, world)?;
            let deadline = p.clock.checked_add(BUDGET).ok_or(INVALID)?;
            if sample
                .end
                .is_some_and(|e| e.revision() <= sample.pickup_revision)
                || sample.pickup_revision == 0
                || prior.is_some_and(|(revision, tick, clock)| {
                    sample.pickup_revision <= revision || p.tick < tick || p.clock < clock
                })
            {
                return Err(INVALID);
            }
            prior = Some((sample.pickup_revision, p.tick, p.clock));
            if let Some(o) = sample.objective {
                o.validate(SystemId::CELALEN, world)?;
                if o.dock.visit() <= p.dock.visit()
                    || o.tick <= p.tick
                    || o.clock <= p.clock
                    || o.clock >= deadline
                {
                    return Err(INVALID);
                }
            }
            match sample.end {
                Some(End::Received(c, _)) => {
                    let o = sample.objective.ok_or(INVALID)?;
                    c.validate(SystemId::CELALEN, world)?;
                    if c.dock.visit() < o.dock.visit()
                        || c.tick < o.tick
                        || c.clock < o.clock
                        || c.clock >= deadline
                    {
                        return Err(INVALID);
                    }
                }
                Some(End::Expired(_)) if world.combat.physical_tick() < deadline => {
                    return Err(INVALID);
                }
                Some(End::Lost { clock, .. })
                    if world.pulse.alive()
                        || clock < sample.objective.unwrap_or(p).clock
                        || clock > deadline
                        || clock != world.combat.physical_tick() =>
                {
                    return Err(INVALID);
                }
                None if !world.pulse.alive() || world.combat.physical_tick() >= deadline => {
                    return Err(INVALID);
                }
                _ => {}
            }
        }
        Ok(())
    }
}
