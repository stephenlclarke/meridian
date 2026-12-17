//! Historical initial-bid arithmetic. The live profit scan and actual trading are independent.
use super::{World, cargo_quantity};
use crate::navigation::{
    BenchmarkRoute, DirectTradeBenchmark, RouteEconomy, RouteError, RouteTradeLeg, SystemId,
    TradeBenchmark, TradeExportEstimate, TradeRouteScoring, route_hop, route_station_index,
    scoped_route_alternatives,
};
use crate::station_services::{
    AccountProjection, CargoUnit, CommodityId, CommodityQuote, MarketSite, initial_bid_benchmarks,
};

const SITES: [(SystemId, MarketSite); 3] = [
    (SystemId::AVENOR, MarketSite::Avenor),
    (SystemId::LARERIA, MarketSite::Lareria),
    (SystemId::RENAS, MarketSite::Renas),
];

impl World {
    /// Compare the current cargo and market asks with the original destination bids.
    /// The direct allocation uses the current wallet. Each leg opportunity is independent.
    pub fn original_trade_benchmark(
        &self,
        target: SystemId,
        tick: u64,
    ) -> Result<TradeBenchmark, RouteError> {
        if tick != self.state.tick {
            return Err(RouteError::StalePlan);
        }
        if self.is_paused() {
            return Err(RouteError::Paused);
        }
        let dock = self
            .current_dock_context()
            .ok_or(RouteError::DockRequired)?;
        let origin = dock.system();
        let source_site = historical_market(origin)?;
        let target_site = historical_market(target)?;
        let (template, _) = self.route_template()?;
        let catalogue = self
            .navigation_catalogue
            .as_ref()
            .ok_or(RouteError::ComputerRequired)?;
        let markets = self
            .station_markets
            .as_ref()
            .ok_or(RouteError::UnsupportedSystem)?;
        let cargo = self
            .reserved_service_projection()
            .map_err(|_| RouteError::UnsupportedSystem)?;
        let bids = initial_bid_benchmarks().map_err(|_| RouteError::UnsupportedSystem)?;
        let reach = self.jump_reach_ly().ok_or(RouteError::ComputerRequired)?;
        let direct = route_hop(catalogue, origin, target)
            .is_ok_and(|(distance, debit)| {
                distance <= reach.min(f64::from(cargo.fuel_tenths) / 10.0)
                    && debit <= cargo.fuel_tenths
            })
            .then(|| {
                let quotes = CommodityId::ALL.map(|id| markets.commodity_quote(source_site, id));
                direct_estimate(cargo, &quotes, &bids[target_site.index()])
            });

        let room = independent_tonne_room(cargo);
        let mut legs = Vec::new();
        for (from, site) in SITES {
            let quotes = CommodityId::ALL.map(|id| markets.commodity_quote(site, id));
            for (to, target_site) in SITES {
                if from == to {
                    continue;
                }
                let bid = &bids[target_site.index()];
                let mut best = None;
                let mut gross = 0;
                for id in CommodityId::ALL {
                    let quote = quotes[id.index()];
                    let storage = if id.unit() == CargoUnit::Tonne {
                        room
                    } else {
                        63
                    };
                    let quantity = quote.stock.min(63).min(storage);
                    let price = bid[id.index()];
                    let gain = quantity * u64::from(price.saturating_sub(quote.ask_tenths));
                    if gain > gross {
                        gross = gain;
                        best = Some(TradeExportEstimate {
                            commodity: id,
                            quantity,
                            ask_tenths: quote.ask_tenths,
                            bid_tenths: price,
                        });
                    }
                }
                legs.push(RouteTradeLeg {
                    from,
                    to,
                    profit_tenths: gross,
                    exports: best.into_iter().collect(),
                });
            }
        }
        let mut economy = RouteEconomy::default();
        for leg in &legs {
            let from = route_station_index(leg.from).ok_or(RouteError::UnsupportedSystem)?;
            let to = route_station_index(leg.to).ok_or(RouteError::UnsupportedSystem)?;
            economy.trade[from][to] = leg.profit_tenths;
            economy.exports[from][to].clone_from(&leg.exports);
        }
        for (system, site) in SITES {
            let index = route_station_index(system).ok_or(RouteError::UnsupportedSystem)?;
            economy.sale[index] = CommodityId::ALL
                .into_iter()
                .map(|id| {
                    let (held, reserved) = cargo_quantity(cargo, id);
                    (held - reserved) * u64::from(bids[site.index()][id.index()])
                })
                .sum();
        }
        let scope = SITES.map(|(system, _)| system);
        let routes = scoped_route_alternatives(
            catalogue,
            &template,
            origin,
            target,
            &economy,
            &scope,
            TradeRouteScoring::Historical,
        )?
        .into_iter()
        .map(|route| BenchmarkRoute {
            preferences: route.preferences,
            systems: route.plan.systems().to_vec(),
            distance_ly: route.distance_ly,
            fuel_units: route.fuel_units,
            risk: route.risk,
            gross_opportunities_tenths: route.trade_tenths,
            best_carried_sale_tenths: route.cargo_sale_tenths,
        })
        .collect();
        Ok(TradeBenchmark {
            origin,
            target,
            direct,
            routes,
            legs,
        })
    }
}

fn historical_market(system: SystemId) -> Result<MarketSite, RouteError> {
    SITES
        .into_iter()
        .find_map(|(id, site)| (id == system).then_some(site))
        .ok_or(RouteError::UnsupportedSystem)
}

fn independent_tonne_room(cargo: AccountProjection) -> u64 {
    let sellable: u64 = CommodityId::ALL
        .into_iter()
        .filter(|id| id.unit() == CargoUnit::Tonne)
        .map(|id| {
            let (held, reserved) = cargo_quantity(cargo, id);
            held - reserved
        })
        .sum();
    u64::from(cargo.hold_capacity_tonnes) - (u64::from(cargo.used_tonnes) - sellable)
}

fn direct_estimate(
    cargo: AccountProjection,
    origin: &[CommodityQuote; 17],
    benchmark: &[u32; 17],
) -> DirectTradeBenchmark {
    // Bounded native quantities and validated source prices easily fit signed i128.
    let carried = CommodityId::ALL
        .into_iter()
        .map(|id| {
            let (held, reserved) = cargo_quantity(cargo, id);
            let i = id.index();
            i128::from(held - reserved)
                * (i128::from(benchmark[i]) - i128::from(origin[i].bid_tenths))
        })
        .sum();
    let mut priorities = CommodityId::ALL;
    priorities.sort_by_key(|id| {
        let i = id.index();
        (
            core::cmp::Reverse(benchmark[i].saturating_sub(origin[i].ask_tenths)),
            i,
        )
    });
    let mut result = DirectTradeBenchmark {
        carried_delta_tenths: carried,
        estimated_delta_tenths: carried,
        unspent_cash_tenths: u64::from(cargo.credits_tenths),
        exports: Vec::new(),
    };
    let mut room = u64::from(cargo.hold_capacity_tonnes - cargo.used_tonnes);
    for id in priorities {
        let i = id.index();
        let quote = origin[i];
        let bid = benchmark[i];
        if bid <= quote.ask_tenths {
            continue;
        }
        let tonnes = id.unit() == CargoUnit::Tonne;
        let storage = if tonnes {
            room
        } else {
            63_u64.saturating_sub(cargo_quantity(cargo, id).0)
        };
        let affordable = result
            .unspent_cash_tenths
            .checked_div(u64::from(quote.ask_tenths))
            .unwrap_or(quote.stock);
        let quantity = quote.stock.min(storage).min(affordable);
        if quantity == 0 {
            continue;
        }
        if tonnes {
            room -= quantity;
        }
        result.unspent_cash_tenths -= quantity * u64::from(quote.ask_tenths);
        result.estimated_delta_tenths += i128::from(quantity) * i128::from(bid - quote.ask_tenths);
        result.exports.push(TradeExportEstimate {
            commodity: id,
            quantity,
            ask_tenths: quote.ask_tenths,
            bid_tenths: bid,
        });
    }
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::station_services::{CommodityTrade, TradeSide};

    #[test]
    fn original_bids_give_separate_direct_and_independent_leg_estimates_without_mutation() {
        let mut world = World::new_commander(24103).unwrap();
        let before = world.save_bytes().unwrap();
        let tick = world.snapshot().tick;
        let view = world
            .original_trade_benchmark(SystemId::RENAS, tick)
            .unwrap();
        let direct = view.direct.unwrap();
        assert_eq!(view.routes.len(), 1);
        assert_eq!(view.routes[0].systems, [SystemId::AVENOR, SystemId::RENAS]);
        assert_eq!(view.routes[0].gross_opportunities_tenths, 61_711);
        assert_eq!(direct.estimated_delta_tenths, 2618);
        assert_eq!(direct.unspent_cash_tenths, 173);
        assert_eq!(
            direct.exports,
            [
                TradeExportEstimate {
                    commodity: CommodityId::Gold,
                    quantity: 1,
                    ask_tenths: 4345,
                    bid_tenths: 5658
                },
                TradeExportEstimate {
                    commodity: CommodityId::GemStones,
                    quantity: 3,
                    ask_tenths: 894,
                    bid_tenths: 1329
                },
            ]
        );
        let leg = |from, to| {
            view.legs
                .iter()
                .find(|leg| (leg.from, leg.to) == (from, to))
                .unwrap()
        };
        assert_eq!(leg(SystemId::AVENOR, SystemId::RENAS).profit_tenths, 61_711);
        assert_eq!(leg(SystemId::RENAS, SystemId::LARERIA).profit_tenths, 945);
        assert!(world.active_route_progress().is_none());
        assert_eq!(world.save_bytes().unwrap(), before);

        world
            .request_commodity_trade(
                CommodityTrade {
                    side: TradeSide::Buy,
                    commodity: CommodityId::GemStones,
                    quantity: 1,
                },
                tick,
            )
            .unwrap();
        let purchased = world.save_bytes().unwrap();
        let changed = world
            .original_trade_benchmark(SystemId::RENAS, tick)
            .unwrap()
            .direct
            .unwrap();
        assert_eq!(changed.carried_delta_tenths, 505);
        assert_eq!(changed.estimated_delta_tenths, 2688);
        assert_eq!(world.save_bytes().unwrap(), purchased);
    }

    #[test]
    fn historical_price_preview_requires_a_supported_current_berth_and_tick() {
        let mut world = World::new_commander(24104).unwrap();
        let tick = world.snapshot().tick;
        assert_eq!(
            world.original_trade_benchmark(SystemId::AELAVIA, tick),
            Err(RouteError::UnsupportedSystem)
        );
        assert_eq!(
            world.original_trade_benchmark(SystemId::RENAS, tick + 1),
            Err(RouteError::StalePlan)
        );
        world.request_pause(true, tick).unwrap();
        assert_eq!(
            world.original_trade_benchmark(SystemId::RENAS, tick),
            Err(RouteError::Paused)
        );
        world.request_pause(false, tick).unwrap();
        world.request_launch(tick).unwrap();
        let before = world.save_bytes().unwrap();
        assert_eq!(
            world.original_trade_benchmark(SystemId::RENAS, tick),
            Err(RouteError::DockRequired)
        );
        assert_eq!(world.save_bytes().unwrap(), before);
    }
}
