//! The Wayfarer charter is a single bounded case. A service signature authorises
//! a capacity audit only. Neither the audit nor accreditation issues a W01-W06 job.
use super::{InductionAction, InductionReview, utility::Kits};
use crate::{
    flight::{World, cold_chain::Contact, navigation_trade::stock_at},
    navigation::{DockContext, SystemId, stock_jump_fuel_cost},
    save::{Reader, SaveError, Writer},
    station_services::{CommodityId, MarketSite},
};

const INVALID: SaveError = SaveError::InvalidState("C08 Wayfarer Exchange receiving chain");
const FEE: u32 = 76_000;
const LOCAL: u8 = 2;
const WINDOWS: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharterPolicy {
    Pool,
    Protect,
}
impl CharterPolicy {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pool => "Pool unused windows above the local minimum",
            Self::Protect => "Protect reservations and share only released windows",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Clinic,
    Workshop,
    Seed,
}
impl Operator {
    const ALL: [Self; 3] = [Self::Clinic, Self::Workshop, Self::Seed];
    pub fn name(self) -> &'static str {
        match self {
            Self::Clinic => "Renas clinic",
            Self::Workshop => "Enmadan workshop",
            Self::Seed => "Enlirin seed custodian",
        }
    }
    fn system(self) -> SystemId {
        match self {
            Self::Clinic => SystemId::RENAS,
            Self::Workshop => SystemId::ENMADAN,
            Self::Seed => SystemId::ENLIRIN,
        }
    }
    // Windows 1 and 2 never leave the local operator. A protected operator
    // releases just its sixth window, explicitly and only at signature.
    fn offered(self, policy: CharterPolicy) -> std::ops::RangeInclusive<u8> {
        let first = match policy {
            CharterPolicy::Pool => LOCAL + 1,
            CharterPolicy::Protect => WINDOWS,
        };
        first..=WINDOWS
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeAction {
    Receive,
    Choose(Option<CharterPolicy>),
    Sign(Operator, CharterPolicy),
    Audit {
        policy: CharterPolicy,
        window: u8,
        stock: u64,
        ask: u32,
        fuel: u16,
    },
    Certify(CharterPolicy),
    Close(CharterPolicy),
}
impl InductionReview {
    pub fn choose_policy(&mut self, policy: CharterPolicy) {
        if let InductionAction::Exchange(ExchangeAction::Choose(value)) = &mut self.action {
            *value = Some(policy);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Stamp {
    contact: Contact,
    revision: u64,
}
impl Stamp {
    fn encode(self, w: &mut Writer) {
        self.contact.encode(w);
        w.u64(self.revision);
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self, SaveError> {
        Ok(Self {
            contact: Contact::decode(r)?,
            revision: r.u64()?,
        })
    }
    fn validate(self, world: &World, system: SystemId, prior: Self) -> Result<(), SaveError> {
        self.contact.validate(system, world)?;
        let now = self.contact;
        let old = prior.contact;
        if self.revision < prior.revision
            || self.revision > world.commander_account.as_ref().ok_or(INVALID)?.revision()
            || now.tick < old.tick
            || now.clock < old.clock
            || (now.dock != old.dock
                && (now.dock.visit() <= old.dock.visit()
                    || now.dock.sequence() <= old.dock.sequence()
                    || now.dock.tick() <= old.tick))
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Audit {
    window: u8,
    transaction: u64,
    stock: u64,
    ask: u32,
    fuel: u16,
}
impl Audit {
    fn quote(
        world: &World,
        stamp: Stamp,
        policy: CharterPolicy,
        transaction: u64,
    ) -> Result<Self, SaveError> {
        let markets = world.station_markets.as_ref().ok_or(INVALID)?;
        if markets.transactions_through(stamp.revision) != transaction {
            return Err(INVALID);
        }
        let site = MarketSite::Avenor;
        let id = CommodityId::Food;
        let counts = markets
            .commodity_counts_at(transaction, site, id)
            .ok_or(INVALID)?;
        let stock = stock_at(
            markets,
            &world.traffic,
            stamp.contact.tick,
            transaction,
            site,
            id,
            counts,
        )
        .ok_or(INVALID)?;
        let ask = markets.quote(site).ask_tenths;
        let distance = world
            .navigation_catalogue
            .as_ref()
            .ok_or(INVALID)?
            .distance_ly(SystemId::AVENOR, SystemId::RENAS)
            .map_err(|_| INVALID)?;
        let reach = world
            .modular
            .jump_reach_at_revision(stamp.contact.dock.owner().seed(), stamp.revision)?;
        let (_, fuel) = world.xyzzy.historical_fuel(
            world,
            markets,
            stamp.contact.dock,
            stamp.contact.tick,
            stamp.revision,
        )?;
        let window = Operator::Clinic.offered(policy).next().ok_or(INVALID)?;
        if ask == 0
            || stock == 0
            || window <= LOCAL
            || distance > reach
            || distance > f64::from(fuel) / 10.
            || stock_jump_fuel_cost(distance).map_err(|_| INVALID)? > fuel
        {
            return Err(INVALID);
        }
        Ok(Self {
            window,
            transaction,
            stock,
            ask,
            fuel,
        })
    }
    fn action(self, policy: CharterPolicy) -> ExchangeAction {
        ExchangeAction::Audit {
            policy,
            window: self.window,
            stock: self.stock,
            ask: self.ask,
            fuel: self.fuel,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(in crate::flight) struct Exchange {
    pub(super) kits: Kits,
    received: Option<Stamp>,
    choice: Option<(CharterPolicy, Stamp)>,
    signatures: Vec<(Operator, Stamp)>,
    audit: Option<(Stamp, Audit)>,
    certified: Option<Stamp>,
    closed: Option<Stamp>,
}
impl Exchange {
    pub(in crate::flight) fn started(&self) -> bool {
        self.kits.started()
    }
    pub(super) fn pending_receipt(&self) -> bool {
        self.received.is_none()
    }
    pub(in crate::flight) fn accepts_balance(&self, revision: u64, cash: u32) -> bool {
        self.audit
            .is_none_or(|(stamp, audit)| stamp.revision != revision || cash >= audit.ask)
    }

    pub(super) fn payment(&self) -> Option<u64> {
        self.closed.map(|s| s.revision)
    }
    pub(in crate::flight) fn reward(&self) -> u32 {
        if self.closed.is_some() { FEE } else { 0 }
    }
    fn signed(&self, op: Operator) -> bool {
        self.signatures.iter().any(|(o, _)| *o == op)
    }
    pub(in crate::flight) fn encode(&self, w: &mut Writer) {
        self.kits.encode(w);
        w.option(self.received.as_ref(), |w, s| s.encode(w));
        let Some((policy, stamp)) = self.choice else {
            w.u8(0);
            return;
        };
        w.u8(policy as u8 + 1);
        stamp.encode(w);
        w.u8(self.signatures.len() as u8);
        for (op, s) in &self.signatures {
            w.u8(*op as u8);
            w.u8(policy as u8);
            w.u8(*op.offered(policy).start());
            s.encode(w);
        }
        w.option(self.audit.as_ref(), |w, (s, a)| {
            s.encode(w);
            w.u8(a.window);
            w.u64(a.transaction);
            w.u64(a.stock);
            w.u32(a.ask);
            w.u16(a.fuel);
        });
        w.option(self.certified.as_ref(), |w, s| s.encode(w));
        w.option(self.closed.as_ref(), |w, s| s.encode(w));
    }
    pub(in crate::flight) fn validate(&self, world: &World) -> Result<(), SaveError> {
        let auth = world.c08.utility.ok_or(INVALID)?;
        if !self.started() {
            return Err(INVALID);
        }
        let Some(received) = self.received else {
            return if self.choice.is_none() {
                Ok(())
            } else {
                Err(INVALID)
            };
        };
        if !self.kits.received_before(received.contact) {
            return Err(INVALID);
        }
        received.validate(
            world,
            SystemId::ENRON,
            Stamp {
                contact: auth.berth,
                revision: auth.revision,
            },
        )?;
        let Some((policy, choice)) = self.choice else {
            return Ok(());
        };
        choice.validate(world, SystemId::AVENOR, received)?;
        let mut prior = choice;
        for (op, s) in &self.signatures {
            s.validate(world, op.system(), prior)?;
            prior = *s;
        }
        if let Some((audit, quote)) = self.audit {
            audit.validate(world, SystemId::AVENOR, prior)?;
            if !Operator::ALL.into_iter().all(|op| self.signed(op))
                || Audit::quote(world, audit, policy, quote.transaction)? != quote
            {
                return Err(INVALID);
            }
        }
        if let Some(cert) = self.certified {
            cert.validate(world, SystemId::AVENOR, self.audit.ok_or(INVALID)?.0)?;
            if !world.induction_receipts_complete() {
                return Err(INVALID);
            }
        }
        if let Some(close) = self.closed {
            let cert = self.certified.ok_or(INVALID)?;
            close.validate(world, SystemId::AVENOR, cert)?;
            if close.revision <= cert.revision {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
impl World {
    pub(in crate::flight) fn decode_exchange(
        &mut self,
        r: &mut Reader<'_>,
    ) -> Result<(), SaveError> {
        let mut case = Exchange {
            kits: Kits::decode(r, self)?,
            ..Exchange::default()
        };
        if r.bool()? {
            case.received = Some(Stamp::decode(r)?);
        }
        let tag = r.u8()?;
        if tag != 0 {
            let policy = match tag {
                1 => CharterPolicy::Pool,
                2 => CharterPolicy::Protect,
                _ => return Err(INVALID),
            };
            case.choice = Some((policy, Stamp::decode(r)?));
            for _ in 0..r.u8()? {
                let op = *Operator::ALL.get(usize::from(r.u8()?)).ok_or(INVALID)?;
                if case.signed(op)
                    || r.u8()? != policy as u8
                    || r.u8()? != *op.offered(policy).start()
                {
                    return Err(INVALID);
                }
                case.signatures.push((op, Stamp::decode(r)?));
            }
            if r.bool()? {
                case.audit = Some((
                    Stamp::decode(r)?,
                    Audit {
                        window: r.u8()?,
                        transaction: r.u64()?,
                        stock: r.u64()?,
                        ask: r.u32()?,
                        fuel: r.u16()?,
                    },
                ));
            }
            if r.bool()? {
                case.certified = Some(Stamp::decode(r)?);
            }
            if r.bool()? {
                case.closed = Some(Stamp::decode(r)?);
            }
        }
        self.c08.exchange = case;
        Ok(())
    }
    fn induction_receipts_complete(&self) -> bool {
        [self.c08.sample, self.c08.cassette, self.c08.seed_key]
            .into_iter()
            .all(|c| c.and_then(super::clinic::Consignment::received).is_some())
            && self.c08.crew_received.is_some()
            && self.c08.recorder.is_some_and(|r| r.lost.is_none())
    }
    pub fn wayfarer_accreditation(&self) -> Option<CharterPolicy> {
        let case = &self.c08.exchange;
        case.closed?;
        Some(case.choice?.0)
    }
    pub(in crate::flight) fn exchange_hint(&self, station: SystemId) -> &'static str {
        let case = &self.c08.exchange;
        if let Some(policy) = self.wayfarer_accreditation() {
            return match policy {
                CharterPolicy::Pool => {
                    "Accredited. Pooled windows with two local windows protected per operator. Senn paid 7,600 CR."
                }
                CharterPolicy::Protect => {
                    "Accredited. Local reservations protected. Only released windows shared. Senn paid 7,600 CR."
                }
            };
        }
        if !case.kits.complete() {
            return "Launch at Enron. Approach each module in Front view. Enter reviews, then arms. Hold 50-150 m for 20 s within 2 degrees and 1 m/s.";
        }
        if case.received.is_none() {
            return "Return to Enron and confirm the three utility handoffs.";
        }
        if case.choice.is_none() {
            return "Return to Avenor to choose the route charter.";
        }
        if let Some(op) = Operator::ALL.into_iter().find(|o| !case.signed(*o)) {
            if Operator::ALL
                .into_iter()
                .any(|o| o.system() == station && case.signed(o))
            {
                return "Already signed here. Visit the other operators at Renas, Enmadan and Enlirin.";
            }
            return match op {
                Operator::Clinic => "The Renas clinic signature is outstanding.",
                Operator::Workshop => "The Enmadan workshop signature is outstanding.",
                Operator::Seed => "The Enlirin seed custodian signature is outstanding.",
            };
        }
        "Return to Avenor for the route audit, Veil's certification and Senn's reception."
    }
    fn exchange_stamp(&self, dock: DockContext) -> Result<Stamp, &'static str> {
        Ok(Stamp {
            contact: Contact {
                dock,
                tick: self.state.tick,
                clock: self.combat.physical_tick(),
            },
            revision: self
                .commander_account
                .as_ref()
                .ok_or("Commander required")?
                .revision(),
        })
    }
    fn audit_quote(&self, stamp: Stamp, policy: CharterPolicy) -> Result<Audit, &'static str> {
        let cargo = self
            .service_snapshot()
            .ok_or("Cargo manifest unavailable")?;
        let markets = self.station_markets.as_ref().ok_or("Market unavailable")?;
        let quote = Audit::quote(self, stamp, policy, markets.transaction_revision()).map_err(|_| {
            "Audit needs Avenor food stock and enough fuel and range to reach Renas. Refuel and retry."
        })?;
        if self.test_tank_overfit()
            || cargo.used_tonnes >= cargo.hold_capacity_tonnes
            || self.credits_tenths().is_none_or(|c| c < quote.ask)
        {
            return Err(
                "Audit requires one free tonne and funds for one food lot. Nothing will be bought.",
            );
        }
        Ok(quote)
    }
    pub(super) fn exchange_action(
        &self,
        dock: DockContext,
    ) -> Result<ExchangeAction, &'static str> {
        let case = &self.c08.exchange;
        let system = dock.system();
        if case.received.is_none() && case.kits.complete() && system == SystemId::ENRON {
            return Ok(ExchangeAction::Receive);
        }
        if case.received.is_some() && case.closed.is_none() {
            if let Some((policy, _)) = case.choice {
                // Signatures can be collected in any order.
                if let Some(op) = Operator::ALL
                    .into_iter()
                    .find(|o| o.system() == system && !case.signed(*o))
                {
                    return Ok(ExchangeAction::Sign(op, policy));
                }
                if system == SystemId::AVENOR && case.signatures.len() == 3 {
                    if case.audit.is_none() {
                        return Ok(self
                            .audit_quote(self.exchange_stamp(dock)?, policy)?
                            .action(policy));
                    }
                    if case.certified.is_none() {
                        return Ok(ExchangeAction::Certify(policy));
                    }
                    return Ok(ExchangeAction::Close(policy));
                }
            } else if system == SystemId::AVENOR {
                return Ok(ExchangeAction::Choose(None));
            }
        }
        Err(self.exchange_hint(system))
    }
    pub(super) fn confirm_exchange<T>(
        &mut self,
        review: InductionReview,
        action: ExchangeAction,
        publish: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut case = self.c08.exchange.clone();
        let mut stamp = self.exchange_stamp(review.dock)?;
        let account = self
            .commander_account
            .as_ref()
            .ok_or("Commander required")?;
        match action {
            ExchangeAction::Receive => case.received = Some(stamp),
            ExchangeAction::Choose(None) => {
                return Err("Select Pool or Protect before confirming.".into());
            }
            ExchangeAction::Choose(Some(policy)) => case.choice = Some((policy, stamp)),
            ExchangeAction::Sign(op, _) => case.signatures.push((op, stamp)),
            ExchangeAction::Audit { policy, .. } => {
                case.audit = Some((stamp, self.audit_quote(stamp, policy)?))
            }
            ExchangeAction::Certify(_) => case.certified = Some(stamp),
            ExchangeAction::Close(_) => {
                stamp.revision = stamp
                    .revision
                    .checked_add(1)
                    .ok_or("Account revision exhausted")?;

                case.closed = Some(stamp);
            }
        }
        let account = account
            .prepare_service_cargo_delta(0, 0, case.reward(), stamp.revision)
            .ok_or("Accreditation payment refused")?;
        let old = std::mem::replace(&mut self.c08.exchange, case);
        let previous = self.commander_account.replace(account);
        let bytes = self
            .c08
            .exchange
            .validate(self)
            .and_then(|_| self.save_bytes());
        let case = std::mem::replace(&mut self.c08.exchange, old);
        let account = std::mem::replace(&mut self.commander_account, previous);
        let result = publish(&bytes.map_err(|e| e.to_string())?)?;
        self.c08.exchange = case;
        self.commander_account = account;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn c08_local_minimum_and_release_are_enforced_by_every_operator() {
        for policy in [CharterPolicy::Pool, CharterPolicy::Protect] {
            let mut offered = 0;
            for op in Operator::ALL {
                let windows = op.offered(policy);
                assert!(!windows.contains(&1) && !windows.contains(&2));
                assert_eq!(windows.clone().last(), Some(6));
                offered += windows.count();
            }
            assert_eq!(offered, if policy == CharterPolicy::Pool { 12 } else { 3 });
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    #[ignore = "requires the earned certified C08 checkpoint"]
    fn c08_replay_rejects_missing_consent_reused_windows_and_false_quotes() {
        let bytes =
            std::fs::read(std::env::var_os("MERIDIAN_C08_CERTIFIED_CHECKPOINT").unwrap()).unwrap();
        let mut w = World::from_save_bytes(&bytes).unwrap();
        let case = w.c08.exchange.clone();
        for defect in 0..6 {
            w.c08.exchange = case.clone();
            let c = &mut w.c08.exchange;
            match defect {
                0 => c.signatures[2] = c.signatures[1],
                1 => c.audit.as_mut().unwrap().1.window = LOCAL,
                2 => c.choice.as_mut().unwrap().0 = CharterPolicy::Protect,
                3 => c.audit.as_mut().unwrap().1.ask += 1,
                4 => c.audit.as_mut().unwrap().1.stock += 1,
                _ => c.received = None,
            }
            let forged = w.unchecked_test_save().unwrap();
            assert!(
                World::from_save_bytes(&forged).is_err(),
                "accepted altered record {defect}"
            );
        }
    }
}
