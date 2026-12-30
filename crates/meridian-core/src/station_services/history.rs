//! Retained player service receipts, independent of the secret journal and final wallet.
use super::{
    CommodityId, DockContext, DockOrigin, Event, FUEL_PRICE_TENTHS, MarketData, MarketSite,
    StationMarkets, fuels_without_market, record_accounting, record_quantity,
};
use crate::flight::{AccountEffect, AccountEvent};
use crate::save::{MAX_SAVE_BYTES, Reader, SaveError, Writer};
pub(super) const MAX_RECEIPTS: usize = MAX_SAVE_BYTES / 25;
const INVALID_RECEIPT_PREFIX: SaveError = SaveError::InvalidState("service transaction prefix");
#[derive(Debug, Clone, Copy)]
pub(super) struct Receipt {
    pub(super) revision: u64,
    pub(super) event: Event,
    pub(super) quantity: u16,
}
impl StationMarkets {
    pub(crate) fn transactions_through(&self, revision: u64) -> u64 {
        self.receipts.partition_point(|r| r.revision <= revision) as u64
    }

    pub(crate) fn sales_through(&self, rev: u64) -> usize {
        self.receipts
            .iter()
            .filter(|r| {
                r.revision <= rev
                    && matches!(
                        r.event,
                        Event::SoldFood { .. } | Event::SoldCommodity { .. }
                    )
            })
            .count()
    }
    pub(crate) fn first_sale_revision(&self) -> Option<u64> {
        self.receipts.iter().find_map(|receipt| {
            matches!(
                receipt.event,
                Event::SoldFood { .. } | Event::SoldCommodity { .. }
            )
            .then_some(receipt.revision)
        })
    }

    pub(crate) fn orbital_refuel_berths(&self) -> impl Iterator<Item = (DockContext, u64)> + '_ {
        self.receipts
            .iter()
            .filter_map(|receipt| match receipt.event {
                Event::OrbitalRefuelled { berth, tick, .. } => Some((berth, tick)),
                _ => None,
            })
    }

    pub(crate) fn bulk_trade_revisions(&self) -> impl Iterator<Item = u64> + '_ {
        self.receipts
            .iter()
            .filter(|receipt| receipt.quantity > 1)
            .map(|receipt| receipt.revision)
    }

    /// Count native commodity units through an exact market transaction ordinal.
    pub(crate) fn commodity_counts_at(
        &self,
        transaction: u64,
        site: MarketSite,
        commodity: CommodityId,
    ) -> Option<(u64, u64)> {
        let prefix = self.receipts.get(..usize::try_from(transaction).ok()?)?;
        let mut bought = 0;
        let mut sold = 0;
        for receipt in prefix {
            let (location, id, side) = match receipt.event {
                Event::BoughtFood { site, .. } => (site, CommodityId::Food, super::TradeSide::Buy),
                Event::SoldFood { site, .. } => (site, CommodityId::Food, super::TradeSide::Sell),
                Event::BoughtCommodity {
                    site, commodity, ..
                } => (site, commodity, super::TradeSide::Buy),
                Event::SoldCommodity {
                    site, commodity, ..
                } => (site, commodity, super::TradeSide::Sell),
                Event::Refuelled { .. } | Event::OrbitalRefuelled { .. } => continue,
            };
            if location == site && id == commodity {
                match side {
                    super::TradeSide::Buy => bought += u64::from(receipt.quantity),
                    super::TradeSide::Sell => sold += u64::from(receipt.quantity),
                }
            }
        }
        Some((bought, sold))
    }

    pub(crate) fn cargo_mass_events(&self) -> Vec<(u64, i32)> {
        self.receipts
            .iter()
            .filter_map(|r| {
                let (commodity, delta) = match r.event {
                    Event::BoughtFood { .. } => (CommodityId::Food, 1),
                    Event::SoldFood { .. } => (CommodityId::Food, -1),
                    Event::BoughtCommodity { commodity, .. } => (commodity, 1),
                    Event::SoldCommodity { commodity, .. } => (commodity, -1),
                    Event::Refuelled { .. } | Event::OrbitalRefuelled { .. } => return None,
                };
                (commodity.unit() == super::CargoUnit::Tonne)
                    .then_some((r.revision, delta * i32::from(r.quantity)))
            })
            .collect()
    }
    #[cfg(test)]
    pub(crate) fn move_cargo_revision_for_test(&mut self, from: u64, to: u64) -> bool {
        let Some(receipt) = std::sync::Arc::make_mut(&mut self.receipts)
            .iter_mut()
            .find(|receipt| receipt.revision == from)
        else {
            return false;
        };
        receipt.revision = to;
        true
    }
    pub(crate) fn account_events(&self) -> Vec<AccountEvent> {
        self.receipts
            .iter()
            .map(|r| AccountEvent {
                revision: r.revision,
                effect: match r.event {
                    Event::BoughtFood { paid_tenths, .. }
                    | Event::BoughtCommodity { paid_tenths, .. } => {
                        AccountEffect::Debit(paid_tenths)
                    }
                    Event::SoldFood {
                        bid_tenths,
                        credited_tenths,
                        ..
                    }
                    | Event::SoldCommodity {
                        bid_tenths,
                        credited_tenths,
                        ..
                    } => AccountEffect::Sale {
                        bid: bid_tenths,
                        credited: credited_tenths,
                    },
                    Event::Refuelled {
                        added_fuel_tenths,
                        paid_tenths,
                        ..
                    }
                    | Event::OrbitalRefuelled {
                        added_fuel_tenths,
                        paid_tenths,
                        ..
                    } => AccountEffect::Refill {
                        units: added_fuel_tenths,
                        paid: paid_tenths,
                    },
                },
            })
            .collect()
    }
    pub(super) fn validate_receipts(
        &self,
        intakes: &[super::CargoIntake],
    ) -> Result<(), SaveError> {
        let invalid = INVALID_RECEIPT_PREFIX;
        if self.receipts.len() > MAX_RECEIPTS || self.receipts.len() as u64 != self.data.revision {
            return Err(invalid);
        }
        let mut replay = Self::new_commander(self.data.owner)
            .map_err(|_| invalid)?
            .data;
        let mut previous = 0;
        let mut held = [0_u64; 17];
        let mut incoming = intakes.to_vec();
        incoming.sort_unstable_by_key(|entry| entry.revision);
        if incoming
            .iter()
            .any(|entry| entry.revision == 0 || entry.commodity.departure_legal_weight() != 0)
            || incoming
                .windows(2)
                .any(|entries| entries[0].revision == entries[1].revision)
        {
            return Err(invalid);
        }
        let mut incoming = incoming.into_iter().peekable();
        for receipt in self.receipts.iter() {
            if receipt.revision <= previous {
                return Err(invalid);
            }
            while let Some(entry) = incoming.next_if(|entry| entry.revision < receipt.revision) {
                let slot = &mut held[entry.commodity.index()];
                *slot = slot
                    .checked_add(1)
                    .filter(|&n| n <= super::MAX_MARKET_QUANTITY)
                    .ok_or(invalid)?;
            }
            if incoming
                .peek()
                .is_some_and(|entry| entry.revision == receipt.revision)
            {
                return Err(invalid);
            }
            self.replay_receipt(*receipt, &mut replay, &mut held)?;
            previous = receipt.revision;
        }
        if replay.bought != self.data.bought
            || replay.sold != self.data.sold
            || replay.other_bought != self.data.other_bought
            || replay.other_sold != self.data.other_sold
            || replay.refills != self.data.refills
            || replay.refilled_units != self.data.refilled_units
            || replay.paid_tenths != self.data.paid_tenths
            || replay.credited_tenths != self.data.credited_tenths
        {
            return Err(invalid);
        }
        Ok(())
    }
    fn replay_receipt(
        &self,
        receipt: Receipt,
        replay: &mut MarketData,
        held: &mut [u64; 17],
    ) -> Result<(), SaveError> {
        let invalid = INVALID_RECEIPT_PREFIX;
        let Receipt {
            event, quantity, ..
        } = receipt;
        if quantity == 0 || quantity > crate::medusa_tuning::SINGULARITY_TONNES {
            return Err(invalid);
        }
        if let Event::OrbitalRefuelled { berth, tick, .. } = event
            && (berth.owner().seed() != self.data.owner
                || berth.origin() != DockOrigin::PhysicalEntry
                || berth.tick() > tick
                || !fuels_without_market(berth.system()))
        {
            return Err(invalid);
        }
        let (site, commodity, bought, amount) = match event {
            Event::BoughtFood { site, paid_tenths } => (site, CommodityId::Food, true, paid_tenths),
            Event::SoldFood {
                site, bid_tenths, ..
            } => (site, CommodityId::Food, false, bid_tenths),
            Event::BoughtCommodity {
                site,
                commodity,
                paid_tenths,
            } => (site, commodity, true, paid_tenths),
            Event::SoldCommodity {
                site,
                commodity,
                bid_tenths,
                ..
            } => (site, commodity, false, bid_tenths),
            Event::Refuelled {
                added_fuel_tenths,
                paid_tenths,
                ..
            }
            | Event::OrbitalRefuelled {
                added_fuel_tenths,
                paid_tenths,
                ..
            } => {
                if quantity != 1
                    || added_fuel_tenths > crate::navigation::MAX_FUEL_CAPACITY
                    || paid_tenths != u32::from(added_fuel_tenths) * FUEL_PRICE_TENTHS
                {
                    return Err(invalid);
                }
                return record_accounting(replay, event).map_err(|_| invalid);
            }
        };
        if commodity == CommodityId::Food
            && matches!(
                event,
                Event::BoughtCommodity { .. } | Event::SoldCommodity { .. }
            )
        {
            return Err(invalid);
        }
        let held = &mut held[commodity.index()];
        *held = if bought {
            held.checked_add(u64::from(quantity))
        } else {
            held.checked_sub(u64::from(quantity))
        }
        .ok_or(invalid)?;
        let quote = self.commodity_quote(site, commodity);
        let unit_price = if bought {
            quote.ask_tenths
        } else {
            quote.bid_tenths
        };
        if Some(amount) != unit_price.checked_mul(u32::from(quantity)) {
            return Err(invalid);
        }
        record_quantity(replay, event, quantity).map_err(|_| invalid)
    }
    pub(super) fn encode_receipts(&self, w: &mut Writer) {
        w.u32(self.receipts.len() as u32);
        for r in self.receipts.iter() {
            w.u64(r.revision);
            let (tag, site, commodity, amount, credited) = match r.event {
                Event::BoughtFood { site, paid_tenths } => {
                    (0, site, CommodityId::Food, paid_tenths, 0)
                }
                Event::SoldFood {
                    site,
                    bid_tenths,
                    credited_tenths,
                } => (1, site, CommodityId::Food, bid_tenths, credited_tenths),
                Event::BoughtCommodity {
                    site,
                    commodity,
                    paid_tenths,
                } => (2, site, commodity, paid_tenths, 0),
                Event::SoldCommodity {
                    site,
                    commodity,
                    bid_tenths,
                    credited_tenths,
                } => (3, site, commodity, bid_tenths, credited_tenths),
                Event::Refuelled {
                    site,
                    added_fuel_tenths,
                    paid_tenths,
                } => (
                    4,
                    site,
                    CommodityId::Food,
                    paid_tenths,
                    u32::from(added_fuel_tenths),
                ),
                Event::OrbitalRefuelled {
                    berth,
                    tick,
                    added_fuel_tenths,
                    paid_tenths,
                } => {
                    w.u8(5);
                    berth.encode_save(w);
                    w.u64(tick);
                    w.u16(added_fuel_tenths);
                    w.u32(paid_tenths);
                    continue;
                }
            };
            w.u8(if r.quantity == 1 { tag } else { tag | 0x80 });
            if r.quantity != 1 {
                w.u16(r.quantity);
            }
            w.u8(site.index() as u8);
            w.u8(commodity.index() as u8);
            w.u32(amount);
            w.u32(credited);
        }
    }
    pub(super) fn decode_receipts(r: &mut Reader<'_>) -> Result<Vec<Receipt>, SaveError> {
        let count = r.u32()? as usize;
        if count > MAX_RECEIPTS {
            return Err(SaveError::TooLarge);
        }
        let mut receipts = Vec::new();
        for _ in 0..count {
            let revision = r.u64()?;
            let encoded_tag = r.u8()?;
            let tag = encoded_tag & 0x7f;
            let quantity = if encoded_tag & 0x80 != 0 {
                let quantity = r.u16()?;
                if tag > 3 || !(2..=crate::medusa_tuning::SINGULARITY_TONNES).contains(&quantity) {
                    return Err(SaveError::InvalidEncoding);
                }
                quantity
            } else {
                1
            };
            if tag == 5 {
                let event = Event::OrbitalRefuelled {
                    berth: DockContext::decode_save(r)?,
                    tick: r.u64()?,
                    added_fuel_tenths: r.u16()?,
                    paid_tenths: r.u32()?,
                };
                receipts.push(Receipt {
                    revision,
                    event,
                    quantity,
                });
                continue;
            }
            let site = match r.u8()? {
                0 => MarketSite::Avenor,
                1 => MarketSite::Renas,
                2 => MarketSite::Lareria,
                _ => return Err(SaveError::InvalidEncoding),
            };
            let commodity =
                CommodityId::from_index(usize::from(r.u8()?)).ok_or(SaveError::InvalidEncoding)?;
            let amount = r.u32()?;
            let credited = r.u32()?;
            let event = match tag {
                0 if commodity == CommodityId::Food && credited == 0 => Event::BoughtFood {
                    site,
                    paid_tenths: amount,
                },
                1 if commodity == CommodityId::Food => Event::SoldFood {
                    site,
                    bid_tenths: amount,
                    credited_tenths: credited,
                },
                2 if credited == 0 && commodity != CommodityId::Food => Event::BoughtCommodity {
                    site,
                    commodity,
                    paid_tenths: amount,
                },
                3 if commodity != CommodityId::Food => Event::SoldCommodity {
                    site,
                    commodity,
                    bid_tenths: amount,
                    credited_tenths: credited,
                },
                4 if commodity == CommodityId::Food => Event::Refuelled {
                    site,
                    added_fuel_tenths: u16::try_from(credited)
                        .map_err(|_| SaveError::InvalidEncoding)?,
                    paid_tenths: amount,
                },
                _ => return Err(SaveError::InvalidEncoding),
            };
            receipts.push(Receipt {
                revision,
                event,
                quantity,
            });
        }
        Ok(receipts)
    }
}
