//! Quantity trading shares the actual berth, account, market, cabin and T04 admission.
use super::{Purpose, World};
use crate::freight::g02::CommanderAccount;
use crate::station_services::{CommodityTrade, CommodityTradeEvent, Error, StationMarkets};
use crate::{MissionError, NavigationTradeError};

pub struct PreparedCommodityTrade<'a> {
    world: &'a mut World,
    account: CommanderAccount,
    markets: StationMarkets,
    lesson: super::State,
    event: CommodityTradeEvent,
    bytes: Vec<u8>,
}

impl PreparedCommodityTrade<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn event(&self) -> CommodityTradeEvent {
        self.event
    }
    pub fn commit(self) -> CommodityTradeEvent {
        self.world.commander_account = Some(self.account);
        self.world.station_markets = Some(self.markets);
        self.world.navigation_trade = self.lesson;
        self.event
    }
    pub fn publish_with<E>(
        self,
        writer: impl FnOnce(&[u8]) -> Result<(), E>,
    ) -> Result<CommodityTradeEvent, E> {
        writer(&self.bytes)?;
        Ok(self.commit())
    }
}

impl World {
    pub fn request_commodity_trade(
        &mut self,
        trade: CommodityTrade,
        tick: u64,
    ) -> Result<CommodityTradeEvent, MissionError> {
        self.prepare_commodity_trade(trade, tick)
            .map(PreparedCommodityTrade::commit)
    }

    pub fn prepare_commodity_trade(
        &mut self,
        trade: CommodityTrade,
        tick: u64,
    ) -> Result<PreparedCommodityTrade<'_>, MissionError> {
        let facts = self.current_service_facts(tick)?;
        if trade.quantity == 0 {
            return Err(MissionError::Service(Error::ZeroQuantity));
        }
        let (reservations, purpose) = self
            .navigation_market_admission(trade.single_command())
            .map_err(MissionError::NavigationTrade)?;
        if trade.quantity != 1 && purpose != Purpose::Ordinary {
            return Err(MissionError::NavigationTrade(
                NavigationTradeError::SingleUnitRequired,
            ));
        }
        let account = self
            .commander_account
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let session = self
            .freight_session
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let markets = self
            .station_markets
            .as_ref()
            .ok_or(MissionError::NoCommander)?;
        let (account, markets, event) = account
            .prepare_commodity_trade(&session.state, markets, facts, trade, reservations)
            .map_err(MissionError::Service)?;
        let lesson = if trade.quantity == 1 {
            self.navigation_trade
                .after_service(
                    self,
                    &account,
                    &markets,
                    purpose,
                    event.single_event().map_err(MissionError::Service)?,
                )
                .map_err(MissionError::NavigationTrade)?
        } else {
            self.navigation_trade.clone()
        };
        let bytes = self
            .save_bytes_with_navigation_trade(&lesson, &account, &markets)
            .map_err(|error| MissionError::NavigationTrade(NavigationTradeError::Save(error)))?;
        Ok(PreparedCommodityTrade {
            world: self,
            account,
            markets,
            lesson,
            event,
            bytes,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::station_services::{CommodityId, MAX_TRADE_QUANTITY, TradeSide};

    fn order(side: TradeSide, commodity: CommodityId, quantity: u64) -> CommodityTrade {
        CommodityTrade {
            side,
            commodity,
            quantity,
        }
    }

    #[test]
    fn bulk_trade_exact_per_unit_history_matches_singles_and_failed_writer_is_atomic() {
        let mut bulk = World::new_commander(61101).unwrap();
        let mut singles = World::new_commander(61101).unwrap();
        let before = bulk.save_bytes().unwrap();
        let tick = bulk.snapshot().tick;
        let purchase = order(TradeSide::Buy, CommodityId::Food, 11);
        let failed = bulk
            .prepare_commodity_trade(purchase, tick)
            .unwrap()
            .publish_with(|_| Err("disk"));
        assert_eq!(failed, Err("disk"));
        assert_eq!(bulk.save_bytes().unwrap(), before);
        let event = bulk.request_commodity_trade(purchase, tick).unwrap();
        assert_eq!(event.quantity, 11);
        assert_eq!(event.gross_tenths, u64::from(event.unit_price_tenths) * 11);
        assert_eq!(event.paid_tenths, event.gross_tenths as u32);
        for _ in 0..11 {
            singles
                .request_station_service(purchase.single_command(), tick)
                .unwrap();
        }
        assert_eq!(bulk.save_bytes().unwrap(), singles.save_bytes().unwrap());
        assert_eq!(bulk.commodity_quantity(CommodityId::Food), Some(11));
        let sale = order(TradeSide::Sell, CommodityId::Food, 5);
        bulk.request_commodity_trade(sale, tick).unwrap();
        for _ in 0..5 {
            singles
                .request_station_service(sale.single_command(), tick)
                .unwrap();
        }
        let saved = bulk.save_bytes().unwrap();
        assert_eq!(saved, singles.save_bytes().unwrap());
        // Cold decoding rebinds the session review epoch for either trade path.
        let continued = World::from_save_bytes(&saved).unwrap();
        let control = World::from_save_bytes(&singles.save_bytes().unwrap()).unwrap();
        assert_eq!(
            continued.save_bytes().unwrap(),
            control.save_bytes().unwrap()
        );
        assert_eq!(continued.commodity_quantity(CommodityId::Food), Some(6));
        assert_eq!(continued.credits_tenths(), bulk.credits_tenths());
        assert_eq!(continued.service_snapshot(), bulk.service_snapshot());
    }

    fn bulk_trade(world: &mut World, side: TradeSide, commodity: CommodityId, quantity: u64) {
        world
            .request_commodity_trade(order(side, commodity, quantity), world.snapshot().tick)
            .unwrap();
    }

    fn funded_return_to_avenor(world: &mut World) {
        use crate::navigation::SystemId;
        if world.snapshot().navigation.unwrap().fuel_units < 34 {
            world.request_refuel(world.snapshot().tick).unwrap();
        }
        crate::flight::equipment::tests::journey(world, SystemId::AVENOR);
    }

    #[test]
    fn real_bulk_profit_funds_genuine_paid_tool_and_native_export_law_without_extra_rewards() {
        use crate::{
            ModuleAction,
            flight::equipment::tests::{earned_world, journey},
            navigation::SystemId,
        };
        use CommodityId as Id;

        let seed = 15201;
        let mut world = World::new_commander(seed).unwrap();
        let legs = [
            (SystemId::RENAS, Id::Minerals, 29, 11434),
            (SystemId::RENAS, Id::Minerals, 47, 18296),
            (SystemId::RENAS, Id::Minerals, 75, 29042),
            (SystemId::AVENOR, Id::Alloys, 48, 33650),
            (SystemId::RENAS, Id::GemStones, 37, 49541),
            (SystemId::AVENOR, Id::Alloys, 83, 57509),
            (SystemId::RENAS, Id::GemStones, 64, 85349),
        ];
        for (index, (destination, commodity, quantity, expected)) in legs.into_iter().enumerate() {
            if matches!(index, 1 | 2) {
                if world.snapshot().navigation.unwrap().fuel_units < 68 {
                    world.request_refuel(world.snapshot().tick).unwrap();
                }
                journey(&mut world, SystemId::AVENOR);
            } else if index == 4 {
                assert_eq!(world.request_refuel(world.snapshot().tick), Ok(204));
            }
            bulk_trade(&mut world, TradeSide::Buy, commodity, quantity);
            journey(&mut world, destination);
            bulk_trade(&mut world, TradeSide::Sell, commodity, quantity);
            assert_eq!(world.credits_tenths(), Some(expected));
        }
        assert_eq!(
            world.save_bytes().unwrap(),
            earned_world(seed).save_bytes().unwrap()
        );

        funded_return_to_avenor(&mut world);
        let cash = world.credits_tenths().unwrap();
        let tick = world.snapshot().tick;
        let review = world
            .review_module(ModuleAction::PurchaseMiningLaser, tick)
            .unwrap();
        let item = world.prepare_module(review, tick).unwrap().commit();
        assert_eq!(world.credits_tenths(), Some(cash - 33_000));
        assert_eq!(world.fitted_mining_tool().unwrap().item, item);
        for (commodity, quantity) in [(Id::Slaves, 3), (Id::Narcotics, 2), (Id::Weapons, 2)] {
            bulk_trade(&mut world, TradeSide::Buy, commodity, quantity);
        }
        assert_eq!(world.legal_value(), Some(0));
        let tick = world.snapshot().tick;
        assert!(world.request_launch(tick - 1).is_err());
        assert_eq!(world.legal_value(), Some(0));
        world.request_pause(true, tick).unwrap();
        assert!(world.request_launch(tick).is_err());
        assert_eq!(world.legal_value(), Some(0));
        world.request_pause(false, tick).unwrap();
        world.request_launch(tick).unwrap();
        assert_eq!(world.legal_value(), Some(9));
        let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(cold.legal_value(), Some(9));
    }

    #[test]
    fn actual_reserved_capacity_and_full_hold_preserve_tonne_vs_kg_and_gram_rules() {
        use crate::{
            NavigationTradeAction, flight::equipment::tests::earned_world, navigation::SystemId,
        };
        use CommodityId as Id;

        let mut world = earned_world(15601);
        funded_return_to_avenor(&mut world);
        for action in [
            NavigationTradeAction::Accept,
            NavigationTradeAction::Plan {
                destination: SystemId::RENAS,
                commodity: Id::Minerals,
            },
        ] {
            let tick = world.snapshot().tick;
            let review = world.review_navigation_trade(action, tick).unwrap();
            world
                .prepare_navigation_trade(review, tick)
                .unwrap()
                .commit();
        }
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(
                order(TradeSide::Buy, Id::Food, 92),
                world.snapshot().tick
            ),
            Err(MissionError::Service(Error::HoldFull))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        bulk_trade(&mut world, TradeSide::Buy, Id::Food, 91);
        assert_eq!(world.service_snapshot().unwrap().used_tonnes, 92);
        for commodity in [Id::Gold, Id::Platinum, Id::GemStones] {
            bulk_trade(&mut world, TradeSide::Buy, commodity, 2);
            assert_eq!(world.service_snapshot().unwrap().used_tonnes, 92);
        }
        let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(
            cold.navigation_trade_snapshot()
                .unwrap()
                .reserved_capacity_tonnes,
            1
        );
        assert_eq!(
            cold.service_snapshot().unwrap(),
            world.service_snapshot().unwrap()
        );
        let before = cold.save_bytes().unwrap();
        assert_eq!(
            cold.request_commodity_trade(
                order(TradeSide::Buy, Id::Alloys, 2),
                cold.snapshot().tick
            ),
            Err(MissionError::Service(Error::HoldFull))
        );
        assert_eq!(cold.save_bytes().unwrap(), before);
    }

    #[test]
    fn t04_keeps_single_identified_trade_receipts_and_protects_held_tonne_from_bulk_sales() {
        use crate::{NavigationTradeAction, navigation::SystemId};

        let mut world = World::new_commander(15501).unwrap();
        let commodity = CommodityId::Minerals;
        for action in [
            NavigationTradeAction::Accept,
            NavigationTradeAction::Plan {
                destination: SystemId::RENAS,
                commodity,
            },
        ] {
            let tick = world.snapshot().tick;
            let review = world.review_navigation_trade(action, tick).unwrap();
            world
                .prepare_navigation_trade(review, tick)
                .unwrap()
                .commit();
        }
        let tick = world.snapshot().tick;
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Buy, commodity, 2), tick),
            Err(MissionError::NavigationTrade(
                NavigationTradeError::SingleUnitRequired
            ))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        world
            .request_commodity_trade(order(TradeSide::Buy, commodity, 1), tick)
            .unwrap();
        let buy = world.navigation_trade_snapshot().unwrap().attempts[0]
            .buy
            .unwrap();
        assert_eq!((buy.cargo_before, buy.cargo_after), (0, 1));
        assert_eq!(world.reserved_commodity_quantity(commodity), Some(1));

        world
            .request_commodity_trade(order(TradeSide::Buy, commodity, 2), tick)
            .unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Sell, commodity, 3), tick),
            Err(MissionError::Service(Error::NoSellableCargo))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        world
            .request_commodity_trade(order(TradeSide::Sell, commodity, 2), tick)
            .unwrap();
        assert_eq!(world.commodity_quantity(commodity), Some(1));
        assert_eq!(
            world.navigation_trade_snapshot().unwrap().attempts[0].buy,
            Some(buy)
        );

        let mut world = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        crate::flight::equipment::tests::journey(&mut world, SystemId::RENAS);
        let tick = world.snapshot().tick;
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Sell, commodity, 2), tick),
            Err(MissionError::NavigationTrade(
                NavigationTradeError::SingleUnitRequired
            ))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        let opening_cash = world.credits_tenths().unwrap();
        let sale = world
            .request_commodity_trade(order(TradeSide::Sell, commodity, 1), tick)
            .unwrap();
        assert_eq!(
            world.credits_tenths(),
            Some(opening_cash + sale.credited_tenths)
        );
        let after = world.navigation_trade_snapshot().unwrap();
        assert_eq!(after.attempts[0].sale.unwrap().tonne, buy.tonne);
        assert_eq!(world.reserved_commodity_quantity(commodity), Some(0));
        let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
        assert_eq!(cold.navigation_trade_snapshot(), Some(after));
    }

    #[test]
    fn ordinary_bulk_machinery_never_replaces_g02_ids_or_changes_its_eight_receipts_and_once_reward()
     {
        use crate::{freight::g02, navigation::SystemId};

        let mut world = World::new_commander(15701).unwrap();
        let npc = world.station_contacts()[0];
        world.request_contact(npc, 0).unwrap();
        let offer = g02::Command::ReviewOffer { actor: npc.actor() };
        let g02::Event::Reviewed(review) = world.request_freight(offer, 0).unwrap() else {
            panic!("expected the original freight offer");
        };
        world
            .request_commodity_trade(order(TradeSide::Buy, CommodityId::Minerals, 2), 0)
            .unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_freight(
                g02::Command::Confirm {
                    review,
                    choice: g02::Choice::Accept
                },
                0
            ),
            Err(MissionError::Freight(g02::Error::StaleReview))
        );
        assert_eq!(world.save_bytes().unwrap(), before);

        let g02::Event::Reviewed(review) = world.request_freight(offer, 0).unwrap() else {
            panic!("expected a fresh freight offer");
        };
        let g02::Event::Accepted { job, units } = world
            .request_freight(
                g02::Command::Confirm {
                    review,
                    choice: g02::Choice::Accept,
                },
                0,
            )
            .unwrap()
        else {
            panic!("expected the original allocation");
        };
        let freight = world.mission_snapshot().unwrap().freight;
        assert_eq!(units.len(), 8);
        let commodity = CommodityId::Machinery;
        world
            .request_commodity_trade(order(TradeSide::Buy, commodity, 2), 0)
            .unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Sell, commodity, 3), 0),
            Err(MissionError::Service(Error::NoSellableCargo))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        assert_eq!(world.mission_snapshot().unwrap().freight, freight);

        let mut world = World::from_save_bytes(&before).unwrap();
        crate::flight::equipment::tests::journey(&mut world, SystemId::RENAS);
        let npc = world.station_contacts()[0];
        let tick = world.snapshot().tick;
        world.request_contact(npc, tick).unwrap();
        let opening_cash = world.credits_tenths().unwrap();
        for (index, unit) in units.into_iter().enumerate() {
            let g02::Event::Reviewed(review) = world
                .request_freight(
                    g02::Command::ReviewReceiving {
                        actor: npc.actor(),
                        job,
                    },
                    tick,
                )
                .unwrap()
            else {
                panic!("expected a review of the next original unit");
            };
            assert_eq!(review.next_unit(), Some(unit));
            world
                .request_freight(
                    g02::Command::Confirm {
                        review,
                        choice: g02::Choice::ReceiveOne(unit),
                    },
                    tick,
                )
                .unwrap();
            assert_eq!(
                world.credits_tenths(),
                Some(opening_cash + if index == 7 { 7300 } else { 0 })
            );
        }

        assert_eq!(world.mission_snapshot().unwrap().freight.held_tonnes, 0);
        assert_eq!(world.commodity_quantity(commodity), Some(2));
        world
            .request_commodity_trade(order(TradeSide::Sell, commodity, 2), tick)
            .unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Sell, commodity, 1), tick),
            Err(MissionError::Service(Error::NoSellableCargo))
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        let cold = World::from_save_bytes(&before).unwrap();
        assert_eq!(cold.mission_snapshot().unwrap().freight.completed_jobs, 1);
        assert_eq!(cold.credits_tenths(), world.credits_tenths());
    }

    #[test]
    fn current_tick_pause_and_real_airborne_berth_admission_guard_every_bulk_native_row() {
        let mut world = World::new_commander(15301).unwrap();
        let stale_tick = world.snapshot().tick;
        world.step(crate::FlightInput::default()).unwrap();
        let tick = world.snapshot().tick;
        assert!(tick > stale_tick);

        let before = world.save_bytes().unwrap();
        for commodity in CommodityId::ALL {
            assert_eq!(
                world.request_commodity_trade(order(TradeSide::Buy, commodity, 2), stale_tick),
                Err(MissionError::StaleCommand)
            );
            assert_eq!(world.save_bytes().unwrap(), before);
        }

        world.request_pause(true, tick).unwrap();
        let paused = world.save_bytes().unwrap();
        for commodity in CommodityId::ALL {
            assert_eq!(
                world.request_commodity_trade(order(TradeSide::Buy, commodity, 2), tick),
                Err(MissionError::Paused)
            );
            assert_eq!(world.save_bytes().unwrap(), paused);
        }

        world.request_pause(false, tick).unwrap();
        world.request_launch(tick).unwrap();
        assert!(world.current_dock_context().is_none());
        let airborne = world.save_bytes().unwrap();
        for commodity in CommodityId::ALL {
            assert_eq!(
                world.request_commodity_trade(order(TradeSide::Sell, commodity, 2), tick),
                Err(MissionError::NotDocked)
            );
            assert_eq!(world.save_bytes().unwrap(), airborne);
        }
    }

    #[test]
    fn actual_bulk_candidate_cancels_failed_publication_and_cold_commit_without_partial_live_changes()
     {
        let mut world = World::new_commander(15101).unwrap();
        let opening = world.save_bytes().unwrap();
        let tick = world.snapshot().tick;
        let purchase = order(TradeSide::Buy, CommodityId::Minerals, 29);
        let prepared = world.prepare_commodity_trade(purchase, tick).unwrap();
        let event = prepared.event();
        assert_eq!(
            (
                event.quantity,
                event.unit_price_tenths,
                event.gross_tenths,
                event.paid_tenths
            ),
            (29, 241, 6989, 6989)
        );
        let staged = World::from_save_bytes(prepared.bytes()).unwrap();
        assert_eq!(staged.commodity_quantity(CommodityId::Minerals), Some(29));
        assert_eq!(staged.credits_tenths(), Some(211));
        drop(prepared);
        assert_eq!(world.save_bytes().unwrap(), opening);

        assert_eq!(
            world
                .prepare_commodity_trade(purchase, tick)
                .unwrap()
                .publish_with(|_| Err("disk")),
            Err("disk")
        );
        assert_eq!(world.save_bytes().unwrap(), opening);
        let mut published = Vec::new();
        let actual = world
            .prepare_commodity_trade(purchase, tick)
            .unwrap()
            .publish_with(|bytes| {
                published.extend_from_slice(bytes);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(actual, event);
        assert_eq!(world.save_bytes().unwrap(), published);

        let mut singles = World::new_commander(15101).unwrap();
        for _ in 0..29 {
            singles
                .request_station_service(purchase.single_command(), tick)
                .unwrap();
        }
        assert_eq!(singles.save_bytes().unwrap(), published);
        let continued = World::from_save_bytes(&published).unwrap();
        assert_eq!(
            continued.save_bytes().unwrap(),
            staged.save_bytes().unwrap()
        );
    }

    #[test]
    fn actual_zero_stock_funds_and_unsellable_batch_refusals_keep_identical_complete_save_bytes() {
        let mut world = World::new_commander(15401).unwrap();
        let tick = world.snapshot().tick;
        let original = world.save_bytes().unwrap();
        for (trade, error) in [
            (
                order(TradeSide::Buy, CommodityId::AlienItems, 2),
                Error::OutOfStock,
            ),
            (
                order(TradeSide::Buy, CommodityId::Gold, 2),
                Error::InsufficientFunds,
            ),
            (
                order(TradeSide::Sell, CommodityId::Food, 2),
                Error::NoSellableCargo,
            ),
        ] {
            assert_eq!(
                world.request_commodity_trade(trade, tick),
                Err(MissionError::Service(error))
            );
            assert_eq!(world.save_bytes().unwrap(), original);
        }
        bulk_trade(&mut world, TradeSide::Buy, CommodityId::Minerals, 2);
        let purchased = world.save_bytes().unwrap();
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Sell, CommodityId::Minerals, 3), tick),
            Err(MissionError::Service(Error::NoSellableCargo))
        );
        assert_eq!(world.save_bytes().unwrap(), purchased);
        let cold = World::from_save_bytes(&purchased).unwrap();
        assert_eq!(cold.commodity_quantity(CommodityId::Minerals), Some(2));
        assert_eq!(cold.credits_tenths(), world.credits_tenths());
    }

    #[test]
    fn bulk_trade_native_units_and_over_limit_requests_leave_world_intact() {
        let mut world = World::new_commander(61102).unwrap();
        let tick = world.snapshot().tick;
        let before = world.save_bytes().unwrap();
        let id = CommodityId::Food;
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Buy, id, 0), tick),
            Err(MissionError::Service(Error::ZeroQuantity))
        );
        assert_eq!(
            world.request_commodity_trade(order(TradeSide::Buy, id, MAX_TRADE_QUANTITY + 1), tick),
            Err(MissionError::Service(Error::QuantityLimit))
        );
        assert!(
            world
                .request_commodity_trade(order(TradeSide::Buy, id, 1000), tick)
                .is_err()
        );
        assert_eq!(world.save_bytes().unwrap(), before);
        let hold = world.service_snapshot().unwrap().used_tonnes;
        let id = CommodityId::GemStones;
        let quote = world.commodity_quote(id).unwrap();
        assert!(
            quote.stock >= 3
                && u64::from(quote.ask_tenths) * 3 <= u64::from(world.credits_tenths().unwrap())
        );
        world
            .request_commodity_trade(order(TradeSide::Buy, id, 3), tick)
            .unwrap();
        assert_eq!(world.commodity_quantity(id), Some(3));
        assert_eq!(world.service_snapshot().unwrap().used_tonnes, hold);
        let saved = world.save_bytes().unwrap();
        assert!(
            world
                .request_commodity_trade(order(TradeSide::Sell, id, 4), tick)
                .is_err()
        );
        assert_eq!(world.save_bytes().unwrap(), saved);
    }
}
