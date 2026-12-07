//! The supplier and the custodian settle only the missing original leg fuel at the actual berth.
use crate::{
    flight::World,
    navigation::SystemId,
    save::{Reader, SaveError, Writer},
    station_services::FUEL_PRICE_TENTHS,
};
const STOCK: u16 = 1000; // Original finite 100 LY mission supply at each actual main orbital.
const ESCROW: u16 = 10_000; // 1,000 CR in decicredits.
const INVALID: SaveError = SaveError::InvalidState("SH061 custodian fuel receipt");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustodianFuelPurchase {
    pub station: SystemId,
    pub berth_tick: u64,
    pub billed_tenths: u16,
    pub cost_decicredits: u16,
    pub stock_after: u16,
    pub escrow_after: u16,
    pub reservoir_after_ly: f64,
}
pub type ArkFuelPurchase = CustodianFuelPurchase;
#[derive(Debug, Clone, Copy)]
pub(in crate::flight) struct Purchase {
    pub(super) tick: u64,
    pub(super) visit: u64,
    pub(super) units: u16,
}
impl Purchase {
    pub(in crate::flight) fn encode(self, w: &mut Writer) {
        w.u64(self.tick);
        w.u64(self.visit);
        w.u16(self.units);
    }
    pub(in crate::flight) fn decode(r: &mut Reader<'_>, w: &World) -> Result<Self, SaveError> {
        Self::decode_for(r, w, w.ark_fuel_terms().ok_or(INVALID)?)
    }
    pub(super) fn decode_for(
        r: &mut Reader<'_>,
        w: &World,
        quote: CustodianFuelPurchase,
    ) -> Result<Self, SaveError> {
        let sale = Self {
            tick: r.u64()?,
            visit: r.u64()?,
            units: r.u16()?,
        };
        if sale.tick <= quote.berth_tick
            || sale.tick > w.state.tick
            || sale.units != quote.billed_tenths
            || w.jump_journal.system_at_visit(sale.visit, sale.tick)? != quote.station
        {
            return Err(INVALID);
        }
        Ok(sale)
    }
}
impl World {
    fn ark_fuel_terms(&self) -> Option<ArkFuelPurchase> {
        let leg = &self.c08.ark.as_ref()?.route;
        self.custodian_fuel_quote(leg, self.c08.first_leg.course.berth?)
    }
    pub(super) fn custodian_fuel_quote(
        &self,
        leg: &[SystemId],
        berth_tick: u64,
    ) -> Option<CustodianFuelPurchase> {
        let [from, station, next, ..] = leg.as_slice() else {
            return None;
        };
        let cat = self.navigation_catalogue.as_ref()?;
        let before = 13.0 - cat.distance_ly(*from, *station).ok()?;
        let needed = cat.distance_ly(*station, *next).ok()?;
        if before >= needed {
            return None;
        }
        let units = ((needed - before) * 10.0).ceil() as u16;
        let cost = units.checked_mul(u16::try_from(FUEL_PRICE_TENTHS).ok()?)?;
        let after = before + f64::from(units) / 10.0;
        if after > 13.0 || after < needed {
            return None;
        }
        Some(ArkFuelPurchase {
            station: *station,
            berth_tick,
            billed_tenths: units,
            cost_decicredits: cost,
            stock_after: STOCK.checked_sub(units)?,
            escrow_after: ESCROW.checked_sub(cost)?,
            reservoir_after_ly: after,
        })
    }
    pub fn wayfarer_ark_fuel_purchase(&self) -> Option<ArkFuelPurchase> {
        self.c08.ark_purchase?;
        self.ark_fuel_terms()
    }
    pub(in crate::flight) fn try_ark_fuel_purchase(&mut self) {
        if !cfg!(c08_original_ark_pack)
            || self.c08.ark_purchase.is_some()
            || self.c08.first_leg.course.berth.is_none()
        {
            return;
        }
        let Some(quote) = self.ark_fuel_terms() else {
            return;
        };
        let Some(nav) = self.navigation.map(|n| n.snapshot(0)) else {
            return;
        };
        if nav.system == quote.station && self.state.tick > quote.berth_tick {
            self.c08.ark_purchase = Some(Purchase {
                tick: self.state.tick,
                visit: nav.visit,
                units: quote.billed_tenths,
            });
        }
    }
}
