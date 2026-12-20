use super::{
    Batch, CAPACITY, Contact, DockOrigin, End, EngineerInspection, INVALID, Installation,
    Materials, Reader, Record, SaveError, State, SystemId, World, Writer,
};
impl Record {
    fn encode(self, w: &mut Writer) {
        self.contact.encode(w);
        w.u64(self.revision);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            contact: Contact::decode(r)?,
            revision: r.u64()?,
        })
    }
    fn validate(self, w: &World, source: bool) -> Result<(), SaveError> {
        let d = self.contact.dock;
        if self.revision == 0
            || Some(d.owner()) != w.commander_id()
            || Some(d.ship()) != w.player_ship_id()
            || self.contact.tick < d.tick()
            || self.contact.tick > w.state.tick
            || self.contact.clock > self.contact.tick
            || self.contact.clock > w.combat.physical_tick()
        {
            return Err(INVALID);
        }
        if source {
            if d.system() != SystemId::AVENOR
                || !matches!(
                    d.origin(),
                    DockOrigin::PhysicalEntry | DockOrigin::InitialStart
                )
            {
                return Err(INVALID);
            }
        } else if !w.utility_berths.contains(d) {
            return Err(INVALID);
        }
        w.jump_journal
            .validate_passenger_berth(d, self.contact.tick)
    }
    fn follows(self, prior: Self) -> bool {
        self.revision > prior.revision
            && self.contact.tick >= prior.contact.tick
            && self.contact.clock >= prior.contact.clock
            && self.contact.dock.visit() >= prior.contact.dock.visit()
    }
}
impl State {
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        w.u8(self.batches.len() as u8);
        for b in &self.batches {
            b.issue.encode(w);
            b.materials.encode(w);
            w.u16(b.fuel_at_issue);
            w.u64(b.first_reach.to_bits());
            w.u64(b.full_reach.to_bits());
            w.u16(b.route.len() as u16);
            for s in &b.route {
                w.u16(s.system);
            }
            w.option(b.installation.as_ref(), |w, s| {
                s.record.encode(w);
                w.u8(s.socket);
                s.authority.encode(w);
            });
            match b.end {
                None => w.u8(0),
                Some(End::Returned(r)) => {
                    w.u8(1);
                    r.encode(w)
                }
                Some(End::Received(r, authority)) => {
                    w.u8(2);
                    authority.encode(w);
                    r.encode(w)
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
        let n = usize::from(r.u8()?);
        if !(1..=CAPACITY).contains(&n) {
            return Err(INVALID);
        }
        let mut state = Self::default();
        for _ in 0..n {
            let issue = Record::decode(r)?;
            let materials = Materials::decode(r)?;
            let fuel_at_issue = r.u16()?;
            let first_reach = f64::from_bits(r.u64()?);
            let full_reach = f64::from_bits(r.u64()?);
            let count = r.u16()?;
            if !(2..=256).contains(&count) {
                return Err(INVALID);
            }
            let route = (0..count)
                .map(|_| {
                    Ok(SystemId {
                        galaxy: 0,
                        system: r.u16()?,
                    })
                })
                .collect::<Result<Vec<_>, SaveError>>()?;
            let installation = r.option(|r| {
                Ok(Installation {
                    record: Record::decode(r)?,
                    socket: r.u8()?,
                    authority: EngineerInspection::decode(r)?,
                })
            })?;
            let end = match r.u8()? {
                0 => None,
                1 => Some(End::Returned(Record::decode(r)?)),
                2 => {
                    let authority = EngineerInspection::decode(r)?;
                    Some(End::Received(Record::decode(r)?, authority))
                }
                3 => Some(End::Lost {
                    clock: r.u64()?,
                    revision: r.u64()?,
                }),
                _ => return Err(INVALID),
            };
            state.batches.push(Batch {
                issue,
                materials,
                fuel_at_issue,
                first_reach,
                full_reach,
                route,
                installation,
                end,
            });
        }
        Ok(state)
    }
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        let mut installed = 0;
        let mut prior = None;
        for (i, b) in self.batches.iter().enumerate() {
            b.issue.validate(w, true)?;
            if b.materials != Materials::new(b.issue.contact.dock.owner().seed(), i) {
                return Err(INVALID);
            }
            if b.end.is_none() && i + 1 != self.batches.len()
                || prior.is_some_and(|prior| !b.issue.follows(prior))
            {
                return Err(INVALID);
            }
            validate_issue_route(b, w)?;
            let mut latest = b.issue;
            if let Some(record) = validate_installation(b, w, installed, latest)? {
                installed += 1;
                latest = record;
            }
            match b.end {
                Some(End::Received(r, authority)) => {
                    let installed = b.installation.ok_or(INVALID)?;
                    if authority
                        != EngineerInspection::at(
                            w,
                            installed.socket,
                            b.materials,
                            r,
                            b"receive",
                            Some(installed.authority),
                        )?
                    {
                        return Err(INVALID);
                    }
                    r.validate(w, false)?;
                    if b.installation.is_none() || !r.follows(latest) {
                        return Err(INVALID);
                    }
                    latest = r;
                }
                Some(End::Returned(r)) => {
                    r.validate(w, true)?;
                    if b.installation.is_some() || !r.follows(latest) {
                        return Err(INVALID);
                    }
                    latest = r;
                }
                Some(End::Lost { clock, revision }) => {
                    if i + 1 != self.batches.len()
                        || b.installation.is_some()
                        || w.pulse.alive()
                        || clock != w.combat.physical_tick()
                        || clock < latest.contact.clock
                        || revision <= latest.revision
                    {
                        return Err(INVALID);
                    }
                }
                None if b.held() && !w.pulse.alive() => return Err(INVALID),
                _ => {}
            }
            prior = Some(latest);
        }
        Ok(())
    }
}

fn validate_installation(
    batch: &Batch,
    w: &World,
    installed: u8,
    latest: Record,
) -> Result<Option<Record>, SaveError> {
    let Some(s) = batch.installation else {
        return Ok(None);
    };
    s.record.validate(w, false)?;
    if s.authority
        != EngineerInspection::at(w, s.socket, batch.materials, s.record, b"install", None)?
        || s.socket != installed
        || !s.record.follows(latest)
        || s.record.contact.dock.visit() <= latest.contact.dock.visit()
    {
        return Err(INVALID);
    }
    Ok(Some(s.record))
}

fn validate_issue_route(batch: &Batch, w: &World) -> Result<(), SaveError> {
    let owner = batch.issue.contact.dock.owner().seed();
    let ledger = w
        .modular
        .ledger_at_revision(owner, batch.issue.revision - 1)?;
    let tank = w
        .modular
        .fuel_capacity_at_revision(owner, batch.issue.revision - 1)?;
    let full = ledger.jump_reach_ly().min(f64::from(tank) / 10.0);
    if batch.first_reach
        != ledger
            .jump_reach_ly()
            .min(f64::from(batch.fuel_at_issue) / 10.0)
        || batch.full_reach != full
        || !(0.0..=full).contains(&batch.first_reach)
        || w.navigation_catalogue
            .as_ref()
            .ok_or(INVALID)?
            .fewest_jumps(SystemId::AVENOR, SystemId::MAMANAR, batch.first_reach, full)
            .map_err(|_| INVALID)?
            != batch.route
    {
        return Err(INVALID);
    }
    Ok(())
}
