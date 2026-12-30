//! Reconstruct transfers from the receiving operations. A restored save has
//! no independent fields for the amount paid, stored, or owned at each port.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flow {
    Grid,
    Store,
    Vent,
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Reservoir {
    remaining: u16,
    delivered: u16,
    recovered: u16,
    discharged: u16,
}
impl Reservoir {
    fn transfer(&mut self, plan: u8, flow: Flow, units: u16) -> Result<(), SaveError> {
        let destination = match (plan, flow) {
            (1, Flow::Grid) if self.delivered == 0 && units == 300 => &mut self.delivered,
            (2, Flow::Store) if self.recovered == 0 && units == 810 => &mut self.recovered,
            (2, Flow::Vent) if self.recovered == 810 && (1..=90).contains(&units) => {
                &mut self.discharged
            }
            _ => return Err(INVALID),
        };
        self.remaining = self.remaining.checked_sub(units).ok_or(INVALID)?;
        *destination += units;
        Ok(())
    }
    fn balanced(&self, plan: u8) -> bool {
        self.remaining + self.delivered + self.recovered + self.discharged == 900
            && matches!(
                (
                    plan,
                    self.remaining,
                    self.delivered,
                    self.recovered,
                    self.discharged
                ),
                (1, 600, 300, 0, 0) | (2, 0, 0, 810, 90)
            )
    }
}
#[derive(Default)]
pub(super) struct Settlement {
    marked: bool,
    freight: [u16; 2],
    union: [u16; 2],
    nodes: [u8; 3],
    control: u8,
    buffer: Option<Reservoir>,
    plan: u8,
}
impl Settlement {
    fn tithe(&mut self, e: Entry, s: Step) -> Result<(), SaveError> {
        match s.action {
            Kind::Consent => self.freight = [1, 1],
            Kind::Dispatch if self.freight != [1, 1] => return Err(INVALID),
            Kind::Receive if self.freight == [1, 1] => {
                self.union = std::mem::take(&mut self.freight)
            }
            Kind::Decide(..) => self.control = e.decision,
            Kind::Work | Kind::Scan if s.branch != 0 => {
                let i = match s.port {
                    20 => 0,
                    69 => 1,
                    245 => 2,
                    _ => return Err(INVALID),
                };
                if self.control != s.branch {
                    return Err(INVALID);
                }
                let required = if s.branch == 1 { 1 } else { 2 };
                match s.action {
                    Kind::Work if self.nodes[i] < required => self.nodes[i] += 1,
                    Kind::Scan if self.nodes[i] == required => self.nodes[i] = 3,
                    _ => return Err(INVALID),
                }
            }
            Kind::Final if self.nodes != [3; 3] || self.union != [1, 1] => return Err(INVALID),
            _ => {}
        }
        self.marked = true;
        Ok(())
    }
    fn current(&mut self, e: Entry, s: Step) -> Result<(), SaveError> {
        match s.action {
            Kind::Decide(..) => self.plan = e.decision,
            Kind::Work if s.branch != 0 && s.branch == self.plan => {
                self.buffer = Some(Reservoir {
                    remaining: 900,
                    ..Reservoir::default()
                });
            }
            Kind::Transfer(flow, units) => self
                .buffer
                .as_mut()
                .ok_or(INVALID)?
                .transfer(self.plan, flow, units)?,
            Kind::Final | Kind::Desk
                if (s.load < 0 || e.final_claim())
                    && !self.buffer.as_ref().is_some_and(|b| b.balanced(self.plan)) =>
            {
                return Err(INVALID);
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn accounting(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.marked {
            let secured = self.nodes.iter().filter(|&&n| n == 3).count();
            lines.push(format!(
                "Hearth Compact | Union food {} t, machinery {} t | {secured}/3 secured",
                self.union[0], self.union[1]
            ));
        }
        if let Some(b) = &self.buffer {
            lines.push(format!(
                "Charge | held {} | grid {} | stored {} | vented {}",
                b.remaining, b.delivered, b.recovered, b.discharged
            ));
        }
        lines
    }
}
impl Log {
    pub(super) fn settlement(&self) -> Result<Settlement, SaveError> {
        let mut accounts = Settlement::default();
        for &e in &self.entries {
            match e.story {
                4 => accounts.tithe(e, e.step().ok_or(INVALID)?)?,
                5 => accounts.current(e, e.step().ok_or(INVALID)?)?,
                _ => {}
            }
        }
        Ok(accounts)
    }
}
#[test]
fn isolation_denies_mixed_receivers_and_over_discharge() {
    let mut b = Reservoir {
        remaining: 900,
        ..Reservoir::default()
    };
    assert!(b.transfer(2, Flow::Grid, 300).is_err());
    assert!(b.transfer(2, Flow::Vent, 90).is_err());
    assert!(b.transfer(2, Flow::Store, 810).is_ok());
    assert!(b.transfer(2, Flow::Vent, 91).is_err());
    assert!(b.transfer(2, Flow::Vent, 90).is_ok());
    assert!(b.balanced(2));
    assert!(b.transfer(2, Flow::Vent, 1).is_err());
}
