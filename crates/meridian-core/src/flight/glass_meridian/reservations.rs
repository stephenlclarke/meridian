//! NativeC01ReservationSource.swift. These are the customers' books, never player money.
use crate::save::{Writer, checksum};

const TICKS_PER_SECOND: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    IssueCertificate,
    ReserveClinic,
    PayClinic,
    ContractorPromise,
    PayFreight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Claim {
    certificate: u64,
    customer: u8,
    local_start: u64,
    local_end: u64,
    offset: u64,
}

#[derive(Debug, Default)]
struct Ledger {
    certificate: Option<u64>,
    allocation: Option<u8>,
    claims: [Option<Claim>; 2],
    paid: [bool; 2],
    balances: [u16; 3],
}

impl Ledger {
    fn apply(&mut self, entry: Entry, source: u64, epoch: u64) -> Option<()> {
        match entry {
            Entry::IssueCertificate if self.certificate.is_none() => {
                self.certificate = Some(source)
            }
            Entry::ReserveClinic | Entry::ContractorPromise => {
                let index = usize::from(entry == Entry::ContractorPromise);
                if self.claims[index].is_some()
                    || self.certificate? != source
                    || (index == 0 && self.allocation.is_some())
                    || (index == 1 && (self.allocation != Some(0) || !self.paid[0]))
                {
                    return None;
                }
                // The second promise uses the occupied certificate. It issues no second slot.
                if index == 0 {
                    self.allocation = Some(0);
                }
                let offset = if index == 0 { 0 } else { 60 * TICKS_PER_SECOND };
                let start = epoch
                    .checked_add((if index == 0 { 600 } else { 630 }) * TICKS_PER_SECOND)?
                    .checked_add(offset)?;
                self.claims[index] = Some(Claim {
                    certificate: source,
                    customer: index as u8,
                    local_start: start,
                    local_end: start.checked_add(60 * TICKS_PER_SECOND)?,
                    offset,
                });
            }
            Entry::PayClinic | Entry::PayFreight => {
                let index = usize::from(entry == Entry::PayFreight);
                if self.claims[index]?.customer != index as u8 || self.paid[index] {
                    return None;
                }
                self.balances[index] = self.balances[index].checked_sub(500)?;
                self.balances[2] = self.balances[2].checked_add(500)?;
                self.paid[index] = true;
            }
            _ => return None,
        }
        (self.balances.iter().map(|v| u32::from(*v)).sum::<u32>() == 1000).then_some(())
    }

    fn fingerprint(&self, source: u64, entry: Entry, previous: u64) -> u64 {
        let mut bytes = Writer::new();
        bytes.u64(source);
        bytes.u64(previous);
        bytes.u8(entry as u8);
        bytes.option(self.certificate.as_ref(), |w, id| w.u64(*id));
        bytes.option(self.allocation.as_ref(), |w, index| w.u8(*index));
        for claim in self.claims {
            bytes.option(claim.as_ref(), |w, c| {
                w.u64(c.certificate);
                w.u8(c.customer);
                w.u64(c.local_start);
                w.u64(c.local_end);
                w.u64(c.offset);
            });
        }
        for paid in self.paid {
            bytes.bool(paid);
        }
        for balance in self.balances {
            bytes.u16(balance);
        }
        checksum(&bytes.bytes)
    }
}

/// The clock contents include different accepted-payment prefixes of the same immutable case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Case {
    pub(super) clinic_prefix: u64,
    pub(super) freight_prefix: u64,
}

impl Case {
    pub(super) fn issue(source: u64, epoch_tick: u64) -> Option<Self> {
        use Entry::*;
        let mut ledger = Ledger {
            balances: [500, 500, 0],
            ..Default::default()
        };
        let mut previous = source;
        let mut clinic_prefix = None;
        for event in [
            IssueCertificate,
            ReserveClinic,
            PayClinic,
            ContractorPromise,
            PayFreight,
        ] {
            ledger.apply(event, source, epoch_tick)?;
            previous = ledger.fingerprint(source, event, previous);
            if event == PayClinic {
                clinic_prefix = Some(previous);
            }
        }
        Some(Self {
            clinic_prefix: clinic_prefix?,
            freight_prefix: previous,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry::*, Ledger, TICKS_PER_SECOND};

    #[test]
    fn glass_meridian_customer_books_preserve_one_slot_and_exact_overlap() {
        let source = 57;
        let epoch = 79;
        let mut ledger = Ledger {
            balances: [500, 500, 0],
            ..Default::default()
        };
        assert!(ledger.apply(PayClinic, source, epoch).is_none());
        for event in [
            IssueCertificate,
            ReserveClinic,
            PayClinic,
            ContractorPromise,
            PayFreight,
        ] {
            assert_eq!(ledger.apply(event, source, epoch), Some(()));
        }
        let [Some(clinic), Some(freight)] = ledger.claims else {
            panic!("both reservations required")
        };
        assert_eq!(clinic.certificate, freight.certificate);
        assert_eq!(ledger.allocation, Some(0));
        assert_eq!(ledger.balances, [0, 0, 1000]);
        assert_eq!(clinic.local_start, epoch + 600 * TICKS_PER_SECOND);
        assert_eq!(freight.offset, 60 * TICKS_PER_SECOND);
        assert_eq!(
            clinic.local_end - (freight.local_start - freight.offset),
            30 * TICKS_PER_SECOND
        );
        assert!(ledger.apply(PayFreight, source, epoch).is_none());
    }
}
