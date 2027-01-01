//! The trade desk and mission manager share the same supported recovery routes.
use crate::{NavigationTradeSnapshot, navigation::SystemId, station_services::CommodityId};

impl NavigationTradeSnapshot {
    pub fn trade_objective(
        &self,
        berth: Option<SystemId>,
        current: Option<SystemId>,
        selected: Option<CommodityId>,
        destination: Option<SystemId>,
    ) -> String {
        fn system_name(id: SystemId) -> &'static str {
            match id {
                SystemId::AVENOR => "AVENOR",
                SystemId::RENAS => "RENAS",
                SystemId::LARERIA => "LARERIA",
                _ => "UNAVAILABLE",
            }
        }

        let Some(attempt) = self
            .attempts
            .last()
            .filter(|attempt| Some(attempt.id) == self.active)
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
            if attempt.sale.is_some() && current == Some(issuer) && !self.return_arrival_current {
                return format!(
                    "Jump to another system, then return and dock at {home} for the debrief."
                );
            }
            return match attempt.plan {
                Some(plan) if attempt.held_tonne.is_some() => {
                    let destination = system_name(plan.destination);
                    if self.sale_arrival_current {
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
        if self.ready {
            return "Press R for the debrief. Enter confirms the trade and saves.".into();
        }
        let Some(plan) = attempt.plan else {
            if berth != Some(issuer) {
                return format!("Return to {home} to review the trade plan.");
            }
            let Some(selected) = selected else {
                return format!(
                    "At {home}, choose a destination on the chart and a commodity at the market."
                );
            };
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
        if self.sale_berth_ready {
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
}
