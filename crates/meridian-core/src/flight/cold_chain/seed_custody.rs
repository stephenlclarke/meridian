//! The original seed bank records a distinct release and acceptance for each finite lot.
use super::Contact;
use crate::save::{Reader, SaveError, Writer, checksum};

const DEFINITION: &[u8] = b"l337.wayfarer-service/seed-transfer";
const DIGEST: &[u8] = b"feadc6cc8bed2b59a608dc0667afd11a5d7c1e790e2466e3b8c44974f9f03d54";
const BATCH: &[u8] = b"celalen-seed-bank-01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Custodian {
    Release,
    Receiver,
}
impl Custodian {
    fn identity(self) -> &'static [u8] {
        match self {
            Self::Release => b"release:celalen-seed-custodian",
            Self::Receiver => b"accept:cedamar-seed-custodian",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Custody {
    pub(super) epoch: u64,
    operation: u64,
}
impl Custody {
    pub(super) fn new(custodian: Custodian, serial: u8, epoch: u64, contact: Contact) -> Self {
        let mut identity = Writer::new();
        identity.bytes.extend(DEFINITION);
        identity.bytes.extend(DIGEST);
        identity.bytes.extend(BATCH);
        identity.bytes.extend(custodian.identity());
        identity.u8(serial);
        identity.u64(epoch);
        contact.encode(&mut identity);
        Self {
            epoch,
            operation: checksum(&identity.bytes),
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.u64(self.epoch);
        w.u64(self.operation);
    }
    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            epoch: r.u64()?,
            operation: r.u64()?,
        })
    }
}
