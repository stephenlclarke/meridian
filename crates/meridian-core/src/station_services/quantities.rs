//! Atomic ordinary trades and compact Singularity Store orders.
use super::{
    AccountProjection, CommodityId, Error, Event, MarketSite, ServiceFacts, StationMarkets,
    history, validate_account, validate_service,
};

/// Maximum bounded request, subject to the fitted hold, quote and market history.
pub const MAX_TRADE_QUANTITY: u64 = crate::medusa_tuning::SINGULARITY_TONNES as u64;

/// Maximum order for the current hold. Funds, stock and reservations may reduce it.
pub fn trade_quantity_limit(hold_capacity_tonnes: u16) -> u64 {
    if hold_capacity_tonnes == crate::medusa_tuning::SINGULARITY_TONNES {
        MAX_TRADE_QUANTITY
    } else {
        history::MAX_RECEIPTS as u64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommodityTrade {
    pub side: TradeSide,
    pub commodity: CommodityId,
    pub quantity: u64,
}

impl CommodityTrade {
    pub(crate) fn single_command(self) -> super::Command {
        match self.side {
            TradeSide::Buy => super::Command::BuyCommodity(self.commodity),
            TradeSide::Sell => super::Command::SellCommodity(self.commodity),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommodityTradeEvent {
    pub site: MarketSite,
    pub side: TradeSide,
    pub commodity: CommodityId,
    pub quantity: u64,
    pub unit_price_tenths: u32,
    pub gross_tenths: u64,
    pub paid_tenths: u32,
    pub credited_tenths: u32,
}

impl CommodityTradeEvent {
    /// Only the quantity-one T04 path may obtain its exact ordinary event.
    pub(crate) fn single_event(self) -> Result<Event, Error> {
        if self.quantity != 1 {
            return Err(Error::InvalidAccount);
        }
        self.receipt_event()
    }

    fn receipt_event(self) -> Result<Event, Error> {
        let bid = u32::try_from(self.gross_tenths).map_err(|_| Error::PriceOverflow)?;
        Ok(match (self.side, self.commodity) {
            (TradeSide::Buy, CommodityId::Food) => Event::BoughtFood {
                site: self.site,
                paid_tenths: self.paid_tenths,
            },
            (TradeSide::Sell, CommodityId::Food) => Event::SoldFood {
                site: self.site,
                bid_tenths: bid,
                credited_tenths: self.credited_tenths,
            },
            (TradeSide::Buy, commodity) => Event::BoughtCommodity {
                site: self.site,
                commodity,
                paid_tenths: self.paid_tenths,
            },
            (TradeSide::Sell, commodity) => Event::SoldCommodity {
                site: self.site,
                commodity,
                bid_tenths: bid,
                credited_tenths: self.credited_tenths,
            },
        })
    }
}

impl StationMarkets {
    /// The existing single-unit kernel is evaluated on local prospective values. One
    /// bounded receipt vector is copied, then all units are staged before any publication.
    pub(crate) fn prepare_commodity_trade(
        &self,
        account: AccountProjection,
        facts: ServiceFacts,
        trade: CommodityTrade,
    ) -> Result<(Self, AccountProjection, CommodityTradeEvent), Error> {
        validate_account(account)?;
        let facts = validate_service(self.data.owner, account, Some(facts))?;
        if trade.quantity == 0 {
            return Err(Error::ZeroQuantity);
        }
        let compact = account.hold_capacity_tonnes == crate::medusa_tuning::SINGULARITY_TONNES
            && trade.quantity > 1;
        if trade.quantity > trade_quantity_limit(account.hold_capacity_tonnes) {
            return Err(Error::QuantityLimit);
        }
        let count = usize::try_from(trade.quantity).map_err(|_| Error::QuantityLimit)?;
        let needed = if compact { 1 } else { count };
        if needed > history::MAX_RECEIPTS.saturating_sub(self.receipts.len()) {
            return Err(Error::SequenceExhausted);
        }
        let quote = self.commodity_quote(facts.site, trade.commodity);
        let unit_price = match trade.side {
            TradeSide::Buy => quote.ask_tenths,
            TradeSide::Sell => quote.bid_tenths,
        };
        let gross = u64::from(unit_price)
            .checked_mul(trade.quantity)
            .ok_or(Error::PriceOverflow)?;
        let mut candidate = Self {
            data: self.data,
            receipts: self.receipts.clone(),
        };
        let mut receipts = self.receipts.as_ref().clone();
        let mut after = account;
        for _ in 0..count {
            // No caller prices or projection are installed into the real market. The
            // same single-unit stock, cash, hold, reserved cargo and saturation rules run.
            let unit = candidate.prepare(after, Some(facts), trade.single_command())?;
            candidate.data = unit.next;
            after = unit.next_account;
            if !compact {
                receipts.push(history::Receipt {
                    revision: after.revision,
                    event: unit.event,
                    quantity: 1,
                });
            }
        }
        let event = CommodityTradeEvent {
            site: facts.site,
            side: trade.side,
            commodity: trade.commodity,
            quantity: trade.quantity,
            unit_price_tenths: unit_price,
            gross_tenths: gross,
            paid_tenths: account.credits_tenths.saturating_sub(after.credits_tenths),
            credited_tenths: after.credits_tenths.saturating_sub(account.credits_tenths),
        };
        if compact {
            // Staging still uses the exact native per-unit rules. The accepted
            // order gets one account revision and one quantity-bearing receipt.
            candidate.data.revision = self
                .data
                .revision
                .checked_add(1)
                .ok_or(Error::SequenceExhausted)?;
            after.revision = account
                .revision
                .checked_add(1)
                .ok_or(Error::SequenceExhausted)?;
            receipts.push(history::Receipt {
                revision: after.revision,
                event: event.receipt_event()?,
                quantity: u16::try_from(trade.quantity).map_err(|_| Error::QuantityLimit)?,
            });
        }
        validate_account(after)?;
        candidate.receipts = std::sync::Arc::new(receipts);
        Ok((candidate, after, event))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn market_fixture(site: MarketSite) -> (StationMarkets, ServiceFacts, AccountProjection) {
        let facts = ServiceFacts {
            owner: 101,
            hull: 102,
            site,
            station_entity: 1,
            visit: 1,
            dock_sequence: 1,
            epoch: 1,
            paused: false,
        };
        let account = AccountProjection {
            owner: facts.owner,
            hull: facts.hull,
            revision: 0,
            credits_tenths: u32::MAX / 2,
            fuel_tenths: 130,
            fuel_capacity_tenths: 130,
            food_tonnes: 0,
            reserved_food_tonnes: 0,
            used_tonnes: 0,
            hold_capacity_tonnes: 92,
            other_commodities: [0; 16],
            reserved_commodities: [0; 16],
        };
        (
            StationMarkets::new_commander(facts.owner).unwrap(),
            facts,
            account,
        )
    }

    #[test]
    fn singularity_orders_at_capacity_use_two_receipts_and_round_trip_through_save() {
        use crate::save::{Reader, Writer};

        let (mut market, facts, mut account) = market_fixture(MarketSite::Avenor);
        account.hold_capacity_tonnes = crate::medusa_tuning::SINGULARITY_TONNES;
        let opening_credits = account.credits_tenths;
        let quote = market.commodity_quote(facts.site, CommodityId::Food);
        let mut traffic = crate::traffic::Flows::default();
        traffic.sold[facts.site.index()][0] = MAX_TRADE_QUANTITY - quote.stock;
        market.data.quotes[facts.site.index()].stock = MAX_TRADE_QUANTITY;

        for (side, held) in [(TradeSide::Buy, MAX_TRADE_QUANTITY), (TradeSide::Sell, 0)] {
            let trade = CommodityTrade {
                side,
                commodity: CommodityId::Food,
                quantity: MAX_TRADE_QUANTITY,
            };
            let (candidate, after, event) = market
                .prepare_commodity_trade(account, facts, trade)
                .unwrap();
            let mut writer = Writer::new();
            candidate.encode_save(&mut writer);
            market = StationMarkets::decode_save(&mut Reader::new(&writer.bytes)).unwrap();
            account = after;

            let saved = market
                .validate_save_with_traffic(
                    account.owner,
                    account.hold_capacity_tonnes,
                    account.hold_capacity_tonnes,
                    traffic,
                )
                .unwrap();
            assert_eq!(saved.food, held);
            assert_eq!(u64::from(account.food_tonnes), held);
            assert_eq!(account.used_tonnes, u16::try_from(held).unwrap());
            assert_eq!(saved.revision, account.revision);
            assert_eq!(market.receipts.len() as u64, account.revision);
            assert_eq!(event.quantity, MAX_TRADE_QUANTITY);
        }
        let quantity = u32::from(account.hold_capacity_tonnes);
        assert_eq!(account.revision, 2);
        assert_eq!(
            market.cargo_mass_events(),
            vec![
                (1, i32::try_from(quantity).unwrap()),
                (2, -i32::try_from(quantity).unwrap())
            ]
        );
        assert_eq!(
            account.credits_tenths,
            opening_credits - quantity * (quote.ask_tenths - quote.bid_tenths)
        );
    }

    #[test]
    fn every_available_native_row_matches_the_complete_state_of_repeated_single_trades() {
        for site in [MarketSite::Avenor, MarketSite::Renas, MarketSite::Lareria] {
            let (_, facts, opening) = market_fixture(site);
            for commodity in CommodityId::ALL {
                let mut bulk_market = StationMarkets::new_commander(facts.owner).unwrap();
                let mut single_market = StationMarkets::new_commander(facts.owner).unwrap();
                let mut bulk_account = opening;
                let mut single_account = opening;
                let quote = bulk_market.commodity_quote(site, commodity);
                let quantity = quote.stock.min(3);
                if quantity == 0 {
                    let purchase = CommodityTrade {
                        side: TradeSide::Buy,
                        commodity,
                        quantity: 1,
                    };
                    assert!(matches!(
                        bulk_market.prepare_commodity_trade(opening, facts, purchase),
                        Err(Error::OutOfStock)
                    ));
                    assert!(bulk_market.receipts.is_empty());
                    assert_eq!(bulk_market.commodity_quote(site, commodity), quote);
                    continue;
                }

                for (side, price) in [
                    (TradeSide::Buy, quote.ask_tenths),
                    (TradeSide::Sell, quote.bid_tenths),
                ] {
                    let trade = CommodityTrade {
                        side,
                        commodity,
                        quantity,
                    };
                    let (candidate, after, event) = bulk_market
                        .prepare_commodity_trade(bulk_account, facts, trade)
                        .unwrap();
                    for _ in 0..quantity {
                        let change = single_market
                            .prepare(single_account, Some(facts), trade.single_command())
                            .unwrap()
                            .checked_change(&single_market, single_account, Some(facts))
                            .unwrap();
                        single_account = change.account_after;
                        single_market = change.market;
                    }

                    assert_eq!(after, single_account, "{site:?}, {trade:?}");
                    assert_eq!(candidate.data, single_market.data, "{site:?}, {trade:?}");
                    assert!(
                        candidate
                            .receipts
                            .iter()
                            .map(|r| (r.revision, r.event))
                            .eq(single_market.receipts.iter().map(|r| (r.revision, r.event))),
                        "{site:?}, {trade:?}"
                    );
                    assert_eq!(event.gross_tenths, quantity * u64::from(price));
                    match side {
                        TradeSide::Buy => {
                            assert_eq!(u64::from(event.paid_tenths), event.gross_tenths)
                        }
                        TradeSide::Sell => {
                            assert_eq!(u64::from(event.credited_tenths), event.gross_tenths)
                        }
                    }
                    bulk_account = after;
                    bulk_market = candidate;
                }
                assert_eq!(bulk_market.commodity_quote(site, commodity), quote);
            }
        }
    }

    #[test]
    fn quantity_one_retains_all_original_food_and_other_events_and_ledger_bytes() {
        for site in [MarketSite::Avenor, MarketSite::Renas, MarketSite::Lareria] {
            for commodity in CommodityId::ALL {
                let (mut market, facts, mut account) = market_fixture(site);
                if market.commodity_quote(site, commodity).stock == 0 {
                    continue;
                }
                for side in [TradeSide::Buy, TradeSide::Sell] {
                    let trade = CommodityTrade {
                        side,
                        commodity,
                        quantity: 1,
                    };
                    let single = market
                        .prepare(account, Some(facts), trade.single_command())
                        .unwrap()
                        .checked_change(&market, account, Some(facts))
                        .unwrap();
                    let (candidate, after, event) = market
                        .prepare_commodity_trade(account, facts, trade)
                        .unwrap();
                    assert_eq!(
                        event.single_event().unwrap(),
                        single.event,
                        "{site:?}, {trade:?}"
                    );
                    assert_eq!(after, single.account_after);
                    assert_eq!(candidate.data, single.market.data);
                    assert!(
                        candidate
                            .receipts
                            .iter()
                            .map(|r| (r.revision, r.event))
                            .eq(single.market.receipts.iter().map(|r| (r.revision, r.event)))
                    );
                    market = candidate;
                    account = after;
                }
            }
        }
    }

    #[test]
    fn ordinary_sale_preserves_cash_saturation_and_reports_exact_gross_and_actual_credit() {
        let (market, facts, mut account) = market_fixture(MarketSite::Avenor);
        let commodity = CommodityId::Gold;
        let index = commodity.index() - 1;
        account.credits_tenths = u32::MAX - 100;
        account.other_commodities[index] = 3;
        let sale = CommodityTrade {
            side: TradeSide::Sell,
            commodity,
            quantity: 3,
        };
        let bid = market.commodity_quote(facts.site, commodity).bid_tenths;
        assert!(bid > 100);
        let (candidate, after, event) = market
            .prepare_commodity_trade(account, facts, sale)
            .unwrap();
        assert_eq!(event.unit_price_tenths, bid);
        assert_eq!(event.gross_tenths, u64::from(bid) * 3);
        assert_eq!(event.credited_tenths, 100);
        assert_eq!(after.credits_tenths, u32::MAX);
        assert_eq!(after.other_commodities[index], 0);
        assert_eq!(candidate.data.credited_tenths, 100);
        let credited = candidate
            .receipts
            .iter()
            .map(|receipt| match receipt.event {
                Event::SoldCommodity {
                    commodity: traded,
                    credited_tenths,
                    ..
                } if traded == commodity => credited_tenths,
                other => panic!("unexpected sale receipt {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(credited, [100, 0, 0]);

        // The account fixture can hold more units than a single bounded request accepts.
        let over_limit = MAX_TRADE_QUANTITY + 1;
        account.other_commodities[index] = over_limit;
        let before = market.data;
        assert!(matches!(
            market.prepare_commodity_trade(
                account,
                facts,
                CommodityTrade {
                    quantity: over_limit,
                    ..sale
                }
            ),
            Err(Error::QuantityLimit)
        ));
        assert_eq!(market.data, before);
        assert!(market.receipts.is_empty());
    }

    #[test]
    fn exact_funds_stock_and_hold_limits_are_all_or_nothing_and_not_a_partial_purchase() {
        let (mut market, facts, opening) = market_fixture(MarketSite::Avenor);
        let commodity = CommodityId::Minerals;
        let trade = CommodityTrade {
            side: TradeSide::Buy,
            commodity,
            quantity: 2,
        };
        let ask = market.commodity_quote(facts.site, commodity).ask_tenths;
        let baseline = market.data;
        for (account, expected) in [
            (
                AccountProjection {
                    credits_tenths: 2 * ask - 1,
                    ..opening
                },
                Error::InsufficientFunds,
            ),
            (
                AccountProjection {
                    food_tonnes: 91,
                    used_tonnes: 91,
                    ..opening
                },
                Error::HoldFull,
            ),
        ] {
            assert!(matches!(
                market.prepare_commodity_trade(account, facts, trade),
                Err(error) if error == expected
            ));
            assert_eq!(market.data, baseline);
            assert!(market.receipts.is_empty());
        }

        let cash = AccountProjection {
            credits_tenths: 2 * ask,
            ..opening
        };
        let (candidate, after, event) = market.prepare_commodity_trade(cash, facts, trade).unwrap();
        assert_eq!(after.credits_tenths, 0);
        assert_eq!(candidate.receipts.len(), 2);
        assert_eq!(event.quantity, 2);

        // Component fixture: the second purchase cannot be filled from the final unit.
        market.data.other_quotes[facts.site.index()][commodity.index() - 1].stock = 1;
        let one_left = market.data;
        assert!(matches!(
            market.prepare_commodity_trade(opening, facts, trade),
            Err(Error::OutOfStock)
        ));
        assert_eq!(market.data, one_left);
        assert!(market.receipts.is_empty());

        let full = AccountProjection {
            food_tonnes: 92,
            used_tonnes: 92,
            ..opening
        };
        for commodity in [
            CommodityId::Gold,
            CommodityId::Platinum,
            CommodityId::GemStones,
        ] {
            let trade = CommodityTrade {
                side: TradeSide::Buy,
                commodity,
                quantity: 3,
            };
            let (_, after, _) = market.prepare_commodity_trade(full, facts, trade).unwrap();
            assert_eq!(after.used_tonnes, 92);
            assert_eq!(after.other_commodities[commodity.index() - 1], 3);
        }
    }

    #[test]
    fn bulk_market_rejects_late_native_counter_and_stock_overflow_without_partial_changes() {
        use crate::station_services::MAX_MARKET_QUANTITY;

        let (market, facts, opening) = market_fixture(MarketSite::Avenor);
        let commodity = CommodityId::Gold;
        let site = facts.site.index();
        let index = commodity.index() - 1;
        let buy = CommodityTrade {
            side: TradeSide::Buy,
            commodity,
            quantity: 2,
        };
        let sell = CommodityTrade {
            side: TradeSide::Sell,
            ..buy
        };
        let mut stocked = opening;
        stocked.other_commodities[index] = 2;
        let mut at_cap = opening;
        at_cap.other_commodities[index] = MAX_MARKET_QUANTITY - 1;
        let mut market_at_revision_limit = market.data;
        market_at_revision_limit.revision = u64::MAX - 1;
        let mut market_at_buy_limit = market.data;
        market_at_buy_limit.other_bought[site][index] = u64::MAX - 1;
        let mut market_at_sale_limit = market.data;
        market_at_sale_limit.other_sold[site][index] = u64::MAX - 1;
        let mut market_at_stock_limit = market.data;
        market_at_stock_limit.other_quotes[site][index].stock = MAX_MARKET_QUANTITY - 1;
        let price = market.commodity_quote(facts.site, commodity);
        let market_at_debit_limit = super::super::MarketData {
            paid_tenths: u64::MAX - u64::from(price.ask_tenths),
            ..market.data
        };
        let market_at_credit_limit = super::super::MarketData {
            credited_tenths: u64::MAX - u64::from(price.bid_tenths),
            ..market.data
        };

        // In each fixture the first native unit fits. The second must refuse the entire batch.
        for (data, account, trade, expected) in [
            (
                market.data,
                AccountProjection {
                    revision: u64::MAX - 1,
                    ..opening
                },
                buy,
                Error::SequenceExhausted,
            ),
            (
                market_at_revision_limit,
                opening,
                buy,
                Error::SequenceExhausted,
            ),
            (market_at_buy_limit, opening, buy, Error::SequenceExhausted),
            (
                market_at_debit_limit,
                opening,
                buy,
                Error::SequenceExhausted,
            ),
            (
                market_at_sale_limit,
                stocked,
                sell,
                Error::SequenceExhausted,
            ),
            (
                market_at_credit_limit,
                stocked,
                sell,
                Error::SequenceExhausted,
            ),
            (market_at_stock_limit, stocked, sell, Error::QuantityLimit),
            (market.data, at_cap, buy, Error::QuantityLimit),
        ] {
            let market = StationMarkets {
                data,
                receipts: market.receipts.clone(),
            };
            assert!(
                matches!(
                    market.prepare_commodity_trade(account, facts, trade),
                    Err(error) if error == expected
                ),
                "{trade:?}, {expected:?}"
            );
            assert_eq!(market.data, data);
            assert!(market.receipts.is_empty());
        }
    }

    #[test]
    fn bulk_market_rejects_wrong_owner_hull_and_berth_without_changes() {
        let (market, facts, account) = market_fixture(MarketSite::Avenor);
        let trade = CommodityTrade {
            side: TradeSide::Buy,
            commodity: CommodityId::Minerals,
            quantity: 2,
        };
        for (invalid, expected) in [
            (
                ServiceFacts {
                    owner: facts.owner + 1,
                    ..facts
                },
                Error::WrongOwner,
            ),
            (
                ServiceFacts {
                    hull: facts.hull + 1,
                    ..facts
                },
                Error::WrongOwner,
            ),
            (
                ServiceFacts {
                    dock_sequence: 0,
                    ..facts
                },
                Error::NotDocked,
            ),
            (
                ServiceFacts {
                    paused: true,
                    ..facts
                },
                Error::Paused,
            ),
        ] {
            assert!(matches!(
                market.prepare_commodity_trade(account, invalid, trade),
                Err(error) if error == expected
            ));
            assert!(market.receipts.is_empty());
        }
    }

    #[test]
    fn protected_native_units_are_never_sold_with_unreserved_units_or_as_a_partial_batch() {
        use crate::station_services::CargoUnit;

        let (market, facts, opening) = market_fixture(MarketSite::Avenor);
        let before = market.data;
        for commodity in CommodityId::ALL {
            let mut account = opening;
            if commodity == CommodityId::Food {
                account.food_tonnes = 5;
                account.reserved_food_tonnes = 2;
            } else {
                account.other_commodities[commodity.index() - 1] = 5;
                account.reserved_commodities[commodity.index() - 1] = 2;
            }
            account.used_tonnes = if commodity.unit() == CargoUnit::Tonne {
                5
            } else {
                0
            };
            let sale = |quantity| CommodityTrade {
                side: TradeSide::Sell,
                commodity,
                quantity,
            };
            assert!(matches!(
                market.prepare_commodity_trade(account, facts, sale(4)),
                Err(Error::NoSellableCargo)
            ));
            assert_eq!(market.data, before);
            assert!(market.receipts.is_empty());
            let (candidate, after, event) = market
                .prepare_commodity_trade(account, facts, sale(3))
                .unwrap();
            assert_eq!(candidate.receipts.len(), 3);
            assert_eq!(event.quantity, 3);
            assert!(matches!(
                candidate.prepare_commodity_trade(after, facts, sale(1)),
                Err(Error::NoSellableCargo)
            ));
        }
    }

    #[test]
    fn bulk_trade_preserves_reserved_food_and_saturating_per_unit_sale_receipts() {
        let markets = StationMarkets::new_commander(61103).unwrap();
        let mut account = AccountProjection {
            owner: 61103,
            hull: 61104,
            revision: 3,
            credits_tenths: u32::MAX - 1,
            fuel_tenths: 130,
            fuel_capacity_tenths: 130,
            food_tonnes: 2,
            reserved_food_tonnes: 1,
            used_tonnes: 2,
            hold_capacity_tonnes: 92,
            other_commodities: [0; 16],
            reserved_commodities: [0; 16],
        };
        let facts = ServiceFacts {
            owner: 61103,
            hull: 61104,
            site: MarketSite::Avenor,
            station_entity: 1,
            visit: 1,
            dock_sequence: 1,
            epoch: 1,
            paused: false,
        };
        let trade = CommodityTrade {
            side: TradeSide::Sell,
            commodity: CommodityId::Food,
            quantity: 2,
        };
        assert!(matches!(
            markets.prepare_commodity_trade(account, facts, trade),
            Err(Error::NoSellableCargo)
        ));
        assert!(markets.receipts.is_empty());
        account.reserved_food_tonnes = 0;
        let (candidate, after, event) = markets
            .prepare_commodity_trade(account, facts, trade)
            .unwrap();
        assert_eq!(event.credited_tenths, 1);
        assert_eq!(after.credits_tenths, u32::MAX);
        assert_eq!(after.food_tonnes, 0);
        assert_eq!(candidate.receipts.len(), 2);
        assert!(matches!(
            candidate.receipts[0].event,
            Event::SoldFood {
                credited_tenths: 1,
                ..
            }
        ));
        assert!(matches!(
            candidate.receipts[1].event,
            Event::SoldFood {
                credited_tenths: 0,
                ..
            }
        ));
        assert_eq!(
            (
                candidate.receipts[0].revision,
                candidate.receipts[1].revision
            ),
            (4, 5)
        );
    }
}
