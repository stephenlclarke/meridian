//! Presentation of opaque T04 reviews and immutable World snapshots.
use meridian_core::{
    NavigationTradeAction, NavigationTradeReview, NavigationTradeSnapshot, World,
    navigation::{RouteError, SystemId},
    station_services::CommodityId,
};

fn system_name(id: SystemId) -> &'static str {
    match id {
        SystemId::AVENOR => "AVENOR",
        SystemId::RENAS => "RENAS",
        SystemId::LARERIA => "LARERIA",
        _ => "UNAVAILABLE",
    }
}

pub fn review_title(action: NavigationTradeAction) -> &'static str {
    match action {
        NavigationTradeAction::Accept => "TRADE LESSON CONSENT",
        NavigationTradeAction::Plan { .. } => "TRADE LESSON PLAN",
        NavigationTradeAction::Receive => "TRADE LESSON RECEPTION",
        NavigationTradeAction::Cancel => "CANCEL TRADE LESSON",
    }
}

pub fn append_review(review: NavigationTradeReview, lines: &mut Vec<String>) {
    let terms = match review.action() {
        NavigationTradeAction::Accept => {
            "Accept trade practice here. On the galaxy chart, 7 chooses a destination. In the lesson, [ / ] selects goods and R reviews the route, stock, price, hold and fuel. No lesson fee or cash reward."
        }
        NavigationTradeAction::Plan { .. } => {
            "Confirm this selected direct route and one tonne of this commodity using the current owned fit and stock. Reserve one hold tonne without buying it. G makes the ordinary purchase; travel, sell the same original tonne at the destination and return here. Trade may lose money."
        }
        NavigationTradeAction::Receive => {
            "Receive the actual original-tonne trade and return. Settle zero lesson cash and retain the first Navigation Trade Family Trace once. Ordinary purchases, sales and fuel payments remain charged."
        }
        NavigationTradeAction::Cancel => {
            "Cancel this trade lesson. Release its remaining reservation or held original tonne for ordinary use. Keep all history and actual expenses; no refund, restock or clue. A new attempt requires fresh consent."
        }
    };
    crate::session::append_paragraph(lines, terms);
    if let Some(plan) = review.plan() {
        let name = plan
            .commodity
            .definition()
            .map(|d| d.name)
            .unwrap_or("UNAVAILABLE");
        lines.push(format!(
            "SELECTED {name} | DESTINATION {} | {:.2} LY",
            system_name(plan.destination),
            plan.distance_ly
        ));
        lines.push(format!(
            "BUY {}.{} CR | STOCK {} | HOLD {}/{}T | FUEL {}.{}",
            plan.price_tenths / 10,
            plan.price_tenths % 10,
            plan.stock,
            plan.cargo_tonnes,
            plan.capacity_tonnes,
            plan.fuel_debit / 10,
            plan.fuel_debit % 10
        ));
    }
    lines.push("ENTER CONFIRM AND SAVE | B BACK | 7 DETAILS".into());
}

fn objective(
    state: &NavigationTradeSnapshot,
    berth: Option<SystemId>,
    current: Option<SystemId>,
    selected: CommodityId,
    destination: Option<SystemId>,
) -> String {
    let Some(attempt) = state
        .attempts
        .last()
        .filter(|attempt| Some(attempt.id) == state.active)
    else {
        return if berth.is_some() {
            "At Avenor, Renas or Lareria main orbital, press R to review trade practice."
        } else {
            "Dock at Avenor, Renas or Lareria main orbital for trade practice."
        }
        .into();
    };
    let issuer = attempt.issuing_dock.system();
    let home = system_name(issuer);
    let name = |id: CommodityId| id.definition().map_or("UNAVAILABLE", |d| d.name);
    if berth.is_none() {
        return match attempt.plan {
            Some(plan) if attempt.held_tonne.is_some() => {
                let destination = system_name(plan.destination);
                if state.sale_arrival_current {
                    format!("Dock at {destination} main orbital with the original tonne.")
                } else if attempt.outbound_leg_recorded && current == Some(plan.destination) {
                    format!(
                        "Jump to another system, then return and dock at {destination} to sell."
                    )
                } else if attempt.outbound_leg_recorded {
                    format!("Return to {destination} and dock there with the original tonne.")
                } else if current == Some(issuer) {
                    format!("Fly directly to {destination} and dock at its main orbital.")
                } else {
                    format!(
                        "Return to {home}, then fly directly to {destination} with the original tonne."
                    )
                }
            }
            _ => format!("Dock at {home} main orbital to continue the trade lesson."),
        };
    }
    if state.ready {
        return "Press R for the debrief. Enter confirms the trade and saves.".into();
    }
    let Some(plan) = attempt.plan else {
        if berth != Some(issuer) {
            return format!("Return to {home} to review the trade plan.");
        }
        return format!(
            "At {home}, select a legal tonne with [ / ]. R reviews the plan for {} to {}.",
            name(selected),
            destination.map_or("UNAVAILABLE", system_name)
        );
    };
    let goods = name(plan.commodity);
    if attempt.buy.is_none() {
        return format!("At {home}, select {goods} and buy one tonne with G.");
    }
    if attempt.sale.is_some() {
        return if berth == Some(issuer) {
            format!(
                "Fly to another system and return to {home} main orbital for the trade debrief."
            )
        } else {
            format!("Return to {home} main orbital for the trade debrief.")
        };
    }
    if state.sale_berth_ready {
        format!("Use Shift+G to sell the original tonne of {goods} here.")
    } else if attempt.outbound_leg_recorded && berth == Some(plan.destination) {
        let target = system_name(plan.destination);
        format!("Jump to another system, then return and dock at {target} to sell.")
    } else if attempt.outbound_leg_recorded {
        let target = system_name(plan.destination);
        format!("Return to {target} and dock there with the original tonne.")
    } else if berth.is_some_and(|current| current != issuer) {
        format!(
            "The original tonne needs the planned direct trip. Return to {home}, then fly directly to {}.",
            system_name(plan.destination)
        )
    } else {
        format!(
            "Deliver the original tonne of {goods} to {} main orbital.",
            system_name(plan.destination)
        )
    }
}

pub fn confirmed_commodity(world: &World) -> Option<CommodityId> {
    let state = world.navigation_trade_snapshot()?;
    let attempt = state
        .attempts
        .last()
        .filter(|a| Some(a.id) == state.active)?;
    attempt.plan.map(|plan| plan.commodity)
}

pub fn travel_target(world: &World, current: SystemId) -> Option<SystemId> {
    let state = world.navigation_trade_snapshot()?;
    let attempt = state
        .attempts
        .last()
        .filter(|a| Some(a.id) == state.active)?;
    let plan = attempt.plan?;
    let issuer = attempt.issuing_dock.system();
    if attempt.held_tonne.is_some() {
        if current == plan.destination && !state.sale_arrival_current {
            Some(issuer)
        } else if current != plan.destination
            && (current == issuer || attempt.outbound_leg_recorded)
        {
            Some(plan.destination)
        } else if !attempt.outbound_leg_recorded {
            Some(issuer)
        } else {
            None
        }
    } else if attempt.sale.is_some() && current != issuer {
        Some(issuer)
    } else {
        None
    }
}

pub fn travel_next_jump(world: &World, current: SystemId) -> Result<Option<SystemId>, RouteError> {
    let Some(goal) = travel_target(world, current) else {
        return Ok(None);
    };
    let direct_lesson_leg = world.navigation_trade_snapshot().is_some_and(|state| {
        state.attempts.last().is_some_and(|attempt| {
            attempt.issuing_dock.system() == current
                && attempt.held_tonne.is_some()
                && !attempt.outbound_leg_recorded
        })
    });
    if direct_lesson_leg {
        return Ok(Some(goal));
    }
    match world.route_alternatives(goal) {
        Ok(routes) => routes
            .first()
            .and_then(|route| route.plan.systems().get(1))
            .copied()
            .map(Some)
            .ok_or(RouteError::NoFeasibleRoute),
        Err(RouteError::ComputerRequired) => Ok(Some(goal)),
        Err(error) => Err(error),
    }
}

pub fn append_details(
    world: &World,
    selected: CommodityId,
    destination: Option<SystemId>,
    lines: &mut Vec<String>,
) {
    let Some(state) = world.navigation_trade_snapshot() else {
        return;
    };
    let berth = world.current_dock_context().map(|dock| dock.system());
    let current = world
        .snapshot()
        .navigation
        .map(|navigation| navigation.system);
    crate::session::append_paragraph(
        lines,
        &objective(&state, berth, current, selected, destination),
    );
    if berth.is_some()
        && state.active.is_none()
        && let Some(target) = destination
    {
        lines.push(format!(
            "DESTINATION {} | GALAXY CHART: 7 CHOOSES ANOTHER",
            system_name(target)
        ));
    }
    lines.push(
        if berth.is_some() {
            "7 TRADE GOAL | R REVIEW | 6 REVIEW CANCELLATION | F REFUEL"
        } else {
            "7 TRADE GOAL | J JUMP | N AUTO-DOCK"
        }
        .into(),
    );
    lines.push(format!(
        "RECORDS {} | ACTIVE SERVICES {} | RESERVED HOLD {}T",
        state.retained_mission_records, state.active_services, state.reserved_capacity_tonnes
    ));
    if let Some(attempt) = state.attempts.last() {
        lines.push(format!(
            "ATTEMPT {} | ISSUING {} | OUTCOME {:?}",
            attempt.id.ordinal(),
            system_name(attempt.issuing_dock.system()),
            attempt.outcome
        ));
        if let Some(plan) = attempt.plan {
            let name = plan
                .commodity
                .definition()
                .map(|d| d.name)
                .unwrap_or("UNAVAILABLE");
            lines.push(format!(
                "{name} | DESTINATION {} | BUY QUOTE {}.{} CR",
                system_name(plan.destination),
                plan.price_tenths / 10,
                plan.price_tenths % 10
            ));
        }
        lines.push(format!(
            "ORIGINAL PURCHASE {} | HELD {} | SELECTED SALE {}",
            attempt.buy.is_some(),
            attempt.held_tonne.is_some(),
            attempt.sale.is_some()
        ));
        lines.push(format!(
            "ADMITTED JOURNEYS {} | FUEL USED {} | FUEL PAID {}.{} CR",
            attempt.journeys,
            attempt.fuel_units_used,
            attempt.fuel_paid_tenths / 10,
            attempt.fuel_paid_tenths % 10
        ));
        if let Some(net) = attempt.cash_difference_tenths {
            lines.push(format!(
                "NET ORDINARY CASH {net} TENTHS CR | LESSON PAYMENT ZERO"
            ));
        }
    }
    lines.push(
        if state.trace.is_some() {
            "NAVIGATION TRADE FAMILY TRACE RETAINED ONCE"
        } else {
            "NAVIGATION TRADE FAMILY TRACE NOT YET RECORDED"
        }
        .into(),
    );
}
