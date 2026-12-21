//! Bounded PELL history, original item fits and cold account validation.
use super::{
    Anchor, Desk, DockOrigin, Failure, Hit, INVALID, Intake, MAX_HITS, PellBody, RECORD, SaveError,
    State, SystemId, World, can_intake,
};
use crate::save::{Reader, Writer};
impl State {
    fn encode(&self, w: &mut Writer) {
        self.opening.encode(w);
        w.u16(self.fuel);
        for id in self.fit {
            w.u64(id);
        }
        for capture in self.captures {
            w.option(capture.as_ref(), |w, c| {
                c.site.encode(w);
                w.u64(c.revision);
                for id in c.fit {
                    w.u64(id);
                }
                w.u64(c.turn.to_bits());
            });
        }
        w.u8(self.hits.len() as u8);
        for h in &self.hits {
            w.u8(h.body.tag());
            h.site.encode(w);
            w.u64(h.emission);
            w.u64(h.item);
            w.u8(h.weapon.tag());
            w.u8(h.facing as u8);
        }
        w.option(self.failure.as_ref(), |w, f| {
            w.u64(f.tick);
            w.u64(f.revision);
            w.bool(f.carrier);
        });
        w.option(self.later_hull_loss.as_ref(), |w, (tick, revision)| {
            w.u64(*tick);
            w.u64(*revision);
        });
        w.option(self.closed.as_ref(), |w, (d, p)| {
            d.encode(w);
            w.bool(*p);
        });
        w.u64(self.turn.to_bits());
    }
    pub(in crate::flight) fn write(&self, w: &mut Writer) -> Result<(), SaveError> {
        let mut payload = Writer::new();
        self.encode(&mut payload);
        if payload.bytes.len() > RECORD {
            return Err(SaveError::TooLarge);
        }
        w.u16(payload.bytes.len() as u16);
        payload.bytes.resize(RECORD, 0);
        w.bytes.extend(payload.bytes);
        Ok(())
    }
    pub(in crate::flight) fn read(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let n = usize::from(r.u16()?);
        let bytes = r.fixed::<RECORD>()?;
        if n > RECORD || bytes[n..].iter().any(|x| *x != 0) {
            return Err(INVALID);
        }
        let mut r = Reader::new(&bytes[..n]);
        let opening = Desk::decode(&mut r)?;
        let fuel = r.u16()?;
        let fit = [r.u64()?, r.u64()?, r.u64()?];
        let mut caps = [None; 2];
        for c in &mut caps {
            *c = r.option(|r| {
                Ok(Intake {
                    site: Anchor::decode(r)?,
                    revision: r.u64()?,
                    fit: [r.u64()?, r.u64()?, r.u64()?],
                    turn: f64::from_bits(r.u64()?),
                })
            })?;
        }
        let count = usize::from(r.u8()?);
        if count > MAX_HITS {
            return Err(INVALID);
        }
        let mut hits = Vec::with_capacity(count);
        for _ in 0..count {
            let body = *PellBody::ALL.get(usize::from(r.u8()?)).ok_or(INVALID)?;
            hits.push(Hit {
                body,
                site: Anchor::decode(&mut r)?,
                emission: r.u64()?,
                item: r.u64()?,
                weapon: crate::OrdinaryWeapon::from_tag(r.u8()?)?,
                facing: *[
                    crate::FlightView::Front,
                    crate::FlightView::Rear,
                    crate::FlightView::Left,
                    crate::FlightView::Right,
                ]
                .get(usize::from(r.u8()?))
                .ok_or(INVALID)?,
            });
        }
        let failure = r.option(|r| {
            Ok(Failure {
                tick: r.u64()?,
                revision: r.u64()?,
                carrier: r.bool()?,
            })
        })?;
        let later_hull_loss = r.option(|r| Ok((r.u64()?, r.u64()?)))?;
        let closed = r.option(|r| Ok((Desk::decode(r)?, r.bool()?)))?;
        let turn = f64::from_bits(r.u64()?);
        if !r.finished() {
            return Err(INVALID);
        }
        Ok(Self {
            opening,
            fuel,
            fit,
            captures: caps,
            hits,
            failure,
            later_hull_loss,
            closed,
            turn,
        })
    }
}
impl State {
    pub(in crate::flight) fn validate(&self, w: &World) -> Result<(), SaveError> {
        let owner = w.commander_id().ok_or(INVALID)?.seed();
        let revision = w.commander_account.as_ref().ok_or(INVALID)?.revision();
        let desk = |d: Desk| {
            if d.dock.system() != SystemId::AVENOR
                || d.dock.owner().seed() != owner
                || d.dock.ship() != self.opening.dock.ship()
                || d.tick > w.state.tick
                || d.tick < d.dock.tick()
                || d.revision == 0
                || d.revision > revision
            {
                return Err(INVALID);
            }
            w.jump_journal.validate_passenger_berth(d.dock, d.tick)
        };
        desk(self.opening)?;
        if self.fuel < 68
            || w.modular.recovery_fit_at(self.opening.revision, owner)? != Some(self.fit)
            || !(0. ..=400.).contains(&self.turn)
        {
            return Err(INVALID);
        }
        for (i, c) in self
            .captures
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.map(|c| (i, c)))
        {
            c.site.validate(w)?;
            if c.site.system != SystemId::RENAS
                || c.site.visit <= self.opening.dock.visit()
                || c.site.tick <= self.opening.tick
                || c.revision <= self.opening.revision
                || c.revision > revision
                || w.modular.recovery_fit_at(c.revision, owner)? != Some(c.fit)
                || !can_intake(PellBody::ALL[i + 1], c.site, c.turn)
                || self.energy(PellBody::ALL[i + 1], c.site.tick, u64::MAX) == 0
            {
                return Err(INVALID);
            }
        }
        self.validate_hits(w)?;
        if let Some(f) = self.failure
            && (f.tick > w.state.tick
                || f.tick < self.opening.tick
                || f.revision <= self.opening.revision
                || f.revision > revision
                || self
                    .captures
                    .iter()
                    .flatten()
                    .any(|c| c.revision >= f.revision || c.site.tick > f.tick)
                || f.carrier && w.pulse.alive())
        {
            return Err(INVALID);
        }
        if let Some((tick, rev)) = self.later_hull_loss
            && (w.pulse.alive()
                || self.held() == 0
                || self.closed.is_some()
                || tick > w.state.tick
                || rev > revision
                || self
                    .failure
                    .is_none_or(|f| f.carrier || f.tick > tick || f.revision >= rev))
        {
            return Err(INVALID);
        }
        if let Some((d, paid)) = self.closed {
            desk(d)?;
            if d.revision <= self.opening.revision
                || d.tick < self.opening.tick
                || self
                    .captures
                    .iter()
                    .flatten()
                    .any(|c| c.revision >= d.revision || c.site.tick > d.tick)
                || self
                    .failure
                    .is_some_and(|f| f.revision >= d.revision || f.tick > d.tick)
                || paid
                    && (self.failure.is_some()
                        || self.held() != 2
                        || d.dock.origin() != DockOrigin::PhysicalEntry
                        || self
                            .captures
                            .iter()
                            .flatten()
                            .any(|c| c.site.visit >= d.dock.visit()))
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn validate_hits(&self, w: &World) -> Result<(), SaveError> {
        let mut previous = 0;
        let mut first_package_loss = None;
        for h in &self.hits {
            h.site.validate(w)?;
            let ray = h.facing.laser_ray(h.site.pose().ok_or(INVALID)?);
            if h.site.system != SystemId::RENAS
                || h.site.tick <= self.opening.tick
                || h.emission <= previous
                || h.emission > w.combat.emissions
                || !self.present(h.body, h.site.tick, h.emission)
                || h.body
                    .model()
                    .mesh()
                    .ok_or(INVALID)?
                    .ray_distance(h.body.pose(), ray, crate::flight::weapons::PULSE_RANGE)
                    .is_none()
                || w.historical_fitted_laser_item(h.item, h.site.tick, h.emission)
                    .and_then(|i| crate::OrdinaryWeapon::from_module(i.kind))
                    != Some(h.weapon)
            {
                return Err(INVALID);
            }
            if h.body.index().is_some()
                && self.energy(h.body, h.site.tick, h.emission) <= h.weapon.damage_hundredths()
            {
                first_package_loss.get_or_insert(h.site.tick);
            }
            previous = h.emission;
        }
        if first_package_loss != self.failure.filter(|f| !f.carrier).map(|f| f.tick) {
            return Err(INVALID);
        }
        Ok(())
    }
}

#[cfg(test)]
pub(in crate::flight) fn assert_loss_history_is_authenticated(
    original: &World,
) -> Result<(), SaveError> {
    let saved = original.save_bytes()?;
    let mut changed = World::from_save_bytes(&saved)?;
    changed.pell.as_mut().ok_or(INVALID)?.hits[0].site.clock -= 1;
    assert!(World::from_save_bytes(&changed.unchecked_test_save()?).is_err());
    let mut changed = World::from_save_bytes(&saved)?;
    changed
        .pell
        .as_mut()
        .and_then(|s| s.failure.as_mut())
        .ok_or(INVALID)?
        .tick += 1;
    assert!(World::from_save_bytes(&changed.unchecked_test_save()?).is_err());
    Ok(())
}
