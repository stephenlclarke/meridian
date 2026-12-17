//! The original material, component and resident engineer have distinct owner-bound identities.
use super::{INVALID, Record, World};
use crate::{
    navigation::SystemId,
    save::{Reader, SaveError, Writer, checksum},
};
fn identity(kind: &[u8], owner: u64, ordinal: u64) -> u64 {
    let mut w = Writer::new();
    w.bytes.extend(kind);
    w.u64(owner);
    w.u64(ordinal);
    checksum(&w.bytes)
}
/// Both source members belong to the one validated arrival scene. The berth's
/// later visits replace the local body binding and preserve its resident owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::flight) struct Birth {
    owner: u64,
    visit: u64,
    tick: u64,
    clock: u64,
}
impl Birth {
    pub(super) fn resident(
        self,
        incident: Option<crate::station::remote_utility::StationLoss>,
    ) -> crate::station::remote_utility::Resident {
        use crate::station::remote_utility::{Resident, ResidentLocation};
        Resident {
            owner: self.owner,
            engineer: identity(b"field-relief-engineer-v1", self.owner, 0),
            birth_visit: self.visit,
            birth_tick: self.tick,
            location: incident.map_or(
                ResidentLocation::AtDholeHaven,
                ResidentLocation::UnobservedAfterStationLoss,
            ),
        }
    }
    pub(super) fn clock(self) -> u64 {
        self.clock
    }

    pub(super) fn tick(self) -> u64 {
        self.tick
    }
    pub(in crate::flight) const EXTENSION_BYTES: usize = 8 + 4 * 8;
    pub(in crate::flight) fn admitted(owner: u64, visit: u64, tick: u64, clock: u64) -> Self {
        Self {
            owner,
            visit,
            tick,
            clock,
        }
    }
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        for value in [self.owner, self.visit, self.tick, self.clock] {
            w.u64(value);
        }
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let [owner, visit, tick, clock] = r.array(Reader::u64)?;
        Ok(Self {
            owner,
            visit,
            tick,
            clock,
        })
    }
    pub(in crate::flight) fn validate(self, world: &World) -> Result<(), SaveError> {
        let timing = world
            .jump_journal
            .completed_timing(self.visit.checked_sub(1).ok_or(INVALID)?)?
            .ok_or(INVALID)?;
        if world.commander_id().map(|id| id.seed()) != Some(self.owner)
            || timing.destination != SystemId::MAMANAR
            || (timing.arrival_tick, timing.arrival_clock) != (self.tick, self.clock)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Materials {
    consignment: u64,
    pub(super) units: [u64; 4],
}
impl Materials {
    pub(super) fn new(owner: u64, batch: usize) -> Self {
        Self {
            consignment: identity(b"field-relief-consignment-v1", owner, batch as u64),
            units: std::array::from_fn(|index| {
                identity(
                    b"field-relief-material-v1",
                    owner,
                    (batch * 4 + index) as u64,
                )
            }),
        }
    }
    pub(super) fn encode(self, w: &mut Writer) {
        w.u64(self.consignment);
        for id in self.units {
            w.u64(id);
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            consignment: r.u64()?,
            units: r.array(Reader::u64)?,
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct EngineerInspection {
    birth_visit: u64,
    birth_clock: u64,
    engineer: u64,
    component: u64,
    operation: u64,
}
impl EngineerInspection {
    pub(super) fn at(
        world: &World,
        socket: u8,
        materials: Materials,
        record: Record,
        stage: &[u8],
        installation: Option<Self>,
    ) -> Result<Self, SaveError> {
        let birth = world.utility_birth.ok_or(INVALID)?;
        let (birth_visit, birth_clock) = (birth.visit, birth.clock);
        let d = record.contact.dock;
        if world.utility_energy_at(record.contact.clock) == 0
            || d.owner().seed() != birth.owner
            || !world.utility_berths.contains(d)
            || d.visit() < birth_visit
            || record.contact.clock < birth_clock
        {
            return Err(INVALID);
        }
        let owner = d.owner().seed();
        let engineer = identity(b"field-relief-engineer-v1", owner, 0);
        let component = identity(b"field-relief-regulator-v1", owner, u64::from(socket));
        let mut key = Writer::new();
        key.bytes.extend(b"field-relief-operation-v1");
        key.bytes.extend(stage);
        materials.encode(&mut key);
        record.contact.encode(&mut key);
        key.u64(record.revision);
        key.u64(engineer);
        key.u64(component);
        key.u64(birth_visit);
        key.u64(birth_clock);
        if let Some(prior) = installation {
            key.u64(prior.operation);
        }
        Ok(Self {
            birth_visit,
            birth_clock,
            engineer,
            component,
            operation: checksum(&key.bytes),
        })
    }
    pub(super) fn encode(self, w: &mut Writer) {
        for id in [
            self.birth_visit,
            self.birth_clock,
            self.engineer,
            self.component,
            self.operation,
        ] {
            w.u64(id);
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        let [birth_visit, birth_clock, engineer, component, operation] = r.array(Reader::u64)?;
        Ok(Self {
            birth_visit,
            birth_clock,
            engineer,
            component,
            operation,
        })
    }
}
