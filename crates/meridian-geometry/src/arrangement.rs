use crate::exact::{add, area, cross2, orient, point, scale, sub};
use crate::{Budget, Failure, FailureKind, Point2, Rational, integer};
use num_traits::{Signed, Zero};
use std::collections::{BTreeMap, BTreeSet};

pub type Segment = [Point2; 2];
pub type Cell = Vec<Point2>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArrangementWork {
    pub segment_pairs: u64,
    pub slabs: u64,
    pub classified_cells: u64,
    pub retained_cells: u64,
    pub point_contact_chords: u64,
    pub vertical_contact_chords: u64,
    pub strips_extended: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    pub cells: Vec<Cell>,
    pub physical: BTreeSet<Segment>,
    pub protected: BTreeSet<Point2>,
    pub work: ArrangementWork,
}
#[derive(Debug)]
struct Run {
    lower: Cell,
    upper: Cell,
}

fn key(mut segment: Segment) -> Segment {
    if segment[1] < segment[0] {
        segment.swap(0, 1);
    }
    segment
}
fn tree_work(len: usize, b: &mut Budget) -> Result<(), Failure> {
    b.step((len.saturating_add(1).ilog2() + 1).into())
}
fn inside(domain: &[Point2], p: &Point2, strict: bool, b: &mut Budget) -> Result<bool, Failure> {
    for i in 0..domain.len() {
        let side = orient(&domain[i], &domain[(i + 1) % domain.len()], p, b)?;
        if side.is_negative() || strict && side.is_zero() {
            return Ok(false);
        }
    }
    Ok(true)
}
fn clip(domain: &[Point2], segment: &Segment, b: &mut Budget) -> Result<Option<Segment>, Failure> {
    let [first, second] = segment;
    point(first, b)?;
    point(second, b)?;
    let (mut low, mut high) = (integer(0), integer(1));
    for i in 0..domain.len() {
        let a = &domain[i];
        let c = &domain[(i + 1) % domain.len()];
        let x = orient(a, c, first, b)?;
        let y = orient(a, c, second, b)?;
        if x.is_negative() && y.is_negative() {
            return Ok(None);
        }
        if x.is_negative() {
            low = low.max(&x / (&x - &y));
        } else if y.is_negative() {
            high = high.min(&x / (&x - &y));
        }
    }
    if low > high {
        return Ok(None);
    }
    let delta = sub(second, first);
    let result = [
        add(first, &scale(&delta, &low)),
        add(first, &scale(&delta, &high)),
    ];
    for p in &result {
        point(p, b)?;
    }
    Ok(Some(key(result)))
}

impl Arrangement {
    /// Finite clipped constraints and exact sampling, ported from PlanarArrangement.
    /// `visible` receives a strict interior sample of one fully noded atomic region.
    pub fn build<F>(
        domain: &[Point2],
        barriers: &[Segment],
        b: &mut Budget,
        mut visible: F,
    ) -> Result<Self, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        validate_domain(domain, barriers, b)?;
        let (geometry, events) = prepare_original_sweep(domain, barriers, b)?;
        geometry.finish_arrangement(domain, &events, &mut visible, b)
    }
}

fn validate_domain(domain: &[Point2], barriers: &[Segment], b: &mut Budget) -> Result<(), Failure> {
    b.step(1)?;
    b.guard(domain.len())?;
    b.guard(barriers.len())?;
    b.guard(domain.len() * 4 + barriers.len() * 6 + 64)?;
    if domain.len() < 3 {
        return Err(b.fail(
            FailureKind::InvalidInput,
            "facet needs a positive convex domain",
        ));
    }
    for corner in domain {
        point(corner, b)?;
    }
    for (i, a) in domain.iter().enumerate() {
        if a == &domain[(i + 1) % domain.len()] {
            return Err(b.fail(FailureKind::Degenerate, "duplicate domain corner"));
        }
        for p in domain {
            if orient(a, &domain[(i + 1) % domain.len()], p, b)?.is_negative() {
                return Err(b.fail(
                    FailureKind::InvalidInput,
                    "nonconvex or reversed facet domain",
                ));
            }
        }
    }
    if area(domain, b)? <= integer(0) {
        return Err(b.fail(FailureKind::Degenerate, "zero-area domain"));
    }
    Ok(())
}

type VerticalEdges = BTreeMap<Rational, Vec<[Rational; 2]>>;
type ActiveStrips = BTreeMap<[Rational; 3], Run>;
type BandLevels = Vec<(Rational, [Rational; 2])>;

struct OriginalSweep {
    ordered: Vec<Segment>,
    physical: BTreeSet<Segment>,
    protected: BTreeSet<Point2>,
    vertical: VerticalEdges,
    base: usize,
    work: ArrangementWork,
}

#[derive(Default)]
struct StripOutput {
    cells: Vec<Cell>,
    active: ActiveStrips,
    members: usize,
}

fn prepare_original_sweep(
    domain: &[Point2],
    barriers: &[Segment],
    b: &mut Budget,
) -> Result<(OriginalSweep, Vec<Rational>), Failure> {
    let mut segments = BTreeSet::new();
    let mut protected = BTreeSet::new();
    let mut events = BTreeSet::new();
    let mut work = ArrangementWork::default();
    let mut base = domain.len() * 4 + barriers.len() * 6 + 64;
    for segment in (0..domain.len())
        .map(|i| [domain[i].clone(), domain[(i + 1) % domain.len()].clone()])
        .chain(barriers.iter().cloned())
    {
        if let Some(value) = clip(domain, &segment, b)? {
            b.guard(base + 32 * (segments.len() + protected.len() + events.len() + 1))?;
            tree_work(segments.len(), b)?;
            for p in &value {
                tree_work(protected.len(), b)?;
                protected.insert(p.clone());
                tree_work(events.len(), b)?;
                events.insert(p[0].clone());
            }
            segments.insert(value);
        }
    }
    let physical = segments.clone();
    base += physical.len() * 6;
    let mut vertical: BTreeMap<Rational, Vec<[Rational; 2]>> = BTreeMap::new();
    for [a, c] in &physical {
        b.step(1)?;
        if a[0] != c[0] {
            continue;
        }
        b.guard(
            base + 32 * (segments.len() + protected.len() + events.len() + physical.len() + 1),
        )?;
        tree_work(vertical.len(), b)?;
        vertical
            .entry(a[0].clone())
            .or_default()
            .push([a[1].clone(), c[1].clone()]);
        let left = domain
            .iter()
            .map(|p| &p[0])
            .min()
            .ok_or_else(|| b.fail(FailureKind::InvalidInput, "missing domain"))?;
        let right = domain
            .iter()
            .map(|p| &p[0])
            .max()
            .ok_or_else(|| b.fail(FailureKind::InvalidInput, "missing domain"))?;
        for p in [a, c] {
            if let Some(chord) = clip(
                domain,
                &[[left.clone(), p[1].clone()], [right.clone(), p[1].clone()]],
                b,
            )? {
                tree_work(segments.len(), b)?;
                segments.insert(chord);
            }
            if a == c {
                work.point_contact_chords += 1;
            } else {
                work.vertical_contact_chords += 1;
            }
        }
    }
    b.guard(base + 32 * (segments.len() + protected.len() + events.len() + physical.len() + 1))?;
    let ordered: Vec<_> = segments.into_iter().collect();
    let mut geometry = OriginalSweep {
        ordered,
        physical,
        protected,
        vertical,
        base,
        work,
    };
    geometry.insert_crossing_events(&mut events, b)?;
    let events: Vec<_> = events.into_iter().collect();
    geometry.base += 32
        * (geometry.ordered.len()
            + geometry.protected.len()
            + events.len()
            + geometry.physical.len()
            + 1);
    Ok((geometry, events))
}

impl OriginalSweep {
    fn insert_crossing_events(
        &mut self,
        events: &mut BTreeSet<Rational>,
        b: &mut Budget,
    ) -> Result<(), Failure> {
        let Self {
            ordered,
            physical,
            protected,
            work,
            base,
            ..
        } = self;
        for (i, [a, c]) in ordered.iter().enumerate() {
            for [d, e] in &ordered[i + 1..] {
                b.step(1)?;
                work.segment_pairs += 1;
                let first = sub(c, a);
                let second = sub(e, d);
                let den = cross2(&first, &second);
                if den.is_zero() {
                    continue;
                }
                let t = cross2(&sub(d, a), &second) / &den;
                let u = cross2(&sub(d, a), &first) / &den;
                if t < integer(0) || t > integer(1) || u < integer(0) || u > integer(1) {
                    continue;
                }
                let hit = add(a, &scale(&first, &t));
                point(&hit, b)?;
                b.guard(
                    *base
                        + 32 * (ordered.len()
                            + protected.len()
                            + events.len()
                            + physical.len()
                            + 1),
                )?;
                tree_work(events.len(), b)?;
                events.insert(hit[0].clone());
                tree_work(physical.len() * 2, b)?;
                if physical.contains(&key([a.clone(), c.clone()]))
                    && physical.contains(&key([d.clone(), e.clone()]))
                {
                    tree_work(protected.len(), b)?;
                    protected.insert(hit);
                }
            }
        }
        Ok(())
    }

    fn finish_arrangement<F>(
        mut self,
        domain: &[Point2],
        events: &[Rational],
        visible: &mut F,
        b: &mut Budget,
    ) -> Result<Arrangement, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        let mut output = StripOutput::default();
        for event in events.windows(2) {
            b.step(1)?;
            self.work.slabs += 1;
            self.collect_visible_strips(domain, [&event[0], &event[1]], &mut output, visible, b)?;
        }
        for run in output.active.into_values() {
            finish(run, &mut output.cells, &mut self.work, b)?;
        }
        Ok(Arrangement {
            cells: output.cells,
            physical: self.physical,
            protected: self.protected,
            work: self.work,
        })
    }

    fn interval_levels(
        &self,
        middle: &Rational,
        members: usize,
        b: &mut Budget,
    ) -> Result<BandLevels, Failure> {
        let mut levels = BTreeMap::new();
        for [a, c] in &self.ordered {
            b.step(1)?;
            if !(a[0] < *middle && *middle < c[0]) {
                continue;
            }
            let slope = (&c[1] - &a[1]) / (&c[0] - &a[0]);
            let intercept = &a[1] - &slope * &a[0];
            b.guard(self.base + 16 * (members + levels.len() + 1))?;
            tree_work(levels.len(), b)?;
            levels.insert(&slope * middle + &intercept, [slope, intercept]);
        }
        Ok(levels.into_iter().collect())
    }

    fn collect_visible_strips<F>(
        &mut self,
        domain: &[Point2],
        [left, right]: [&Rational; 2],
        output: &mut StripOutput,
        visible: &mut F,
        b: &mut Budget,
    ) -> Result<(), Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        let StripOutput {
            cells,
            members,
            active,
        } = output;
        let middle = (left + right) / integer(2);
        let levels = self.interval_levels(&middle, *members, b)?;
        let mut following = BTreeMap::new();
        for bands in levels.windows(2) {
            let [(bottom, lower), (top, upper)] = [&bands[0], &bands[1]];
            let sample = [middle.clone(), (bottom + top) / integer(2)];
            point(&sample, b)?;
            if !inside(domain, &sample, true, b)? {
                continue;
            }
            b.step(1)?;
            self.work.classified_cells += 1;
            let live =
                self.base + 16 * (*members + levels.len() + following.len() + active.len() + 1);
            if !b.with_external_reservation(live, |budget| visible(&sample, budget))? {
                continue;
            }
            b.guard(live + 16 * 4)?;
            let lo_left = [left.clone(), &lower[0] * left + &lower[1]];
            let lo_right = [right.clone(), &lower[0] * right + &lower[1]];
            let hi_left = [left.clone(), &upper[0] * left + &upper[1]];
            let hi_right = [right.clone(), &upper[0] * right + &upper[1]];
            for p in [&lo_left, &lo_right, &hi_left, &hi_right] {
                point(p, b)?;
            }
            tree_work(active.len(), b)?;
            let mut run = if lo_left[1] < hi_left[1] {
                active.remove(&[left.clone(), lo_left[1].clone(), hi_left[1].clone()])
            } else {
                None
            };
            if let Some(previous) = run.as_ref()
                && self.retire_strip(
                    previous,
                    [&lo_left, &hi_left],
                    [&lo_right, &hi_right],
                    left,
                    b,
                )?
                && let Some(done) = run.take()
            {
                finish(done, cells, &mut self.work, b)?;
            }
            let run = self.resume_strip(run, [lo_left, hi_left], [&lo_right, &hi_right], b)?;
            *members += 4;
            b.guard(
                self.base + 16 * (*members + levels.len() + following.len() + active.len() + 1),
            )?;
            if lo_right[1] < hi_right[1] {
                tree_work(following.len(), b)?;
                if following
                    .insert(
                        [right.clone(), lo_right[1].clone(), hi_right[1].clone()],
                        run,
                    )
                    .is_some()
                {
                    return Err(b.fail(
                        FailureKind::InvalidWitness,
                        "overlapping complete vertical sides",
                    ));
                }
            } else {
                finish(run, cells, &mut self.work, b)?;
            }
        }
        for run in std::mem::take(active).into_values() {
            finish(run, cells, &mut self.work, b)?;
        }
        *active = following;
        Ok(())
    }

    fn retire_strip(
        &self,
        previous: &Run,
        [lo_left, hi_left]: [&Point2; 2],
        [lo_right, hi_right]: [&Point2; 2],
        left: &Rational,
        b: &mut Budget,
    ) -> Result<bool, Failure> {
        let mut blocked = false;
        for [low, high] in self.vertical.get(left).into_iter().flatten() {
            b.step(1)?;
            let low = low.max(&lo_left[1]);
            let high = high.min(&hi_left[1]);
            if low < high || low == high && lo_left[1] < *low && *low < hi_left[1] {
                blocked = true;
                break;
            }
        }
        let n = previous.lower.len();
        let m = previous.upper.len();
        let convex = orient(&previous.lower[n - 2], &previous.lower[n - 1], lo_right, b)?
            >= integer(0)
            && orient(&previous.upper[m - 2], &previous.upper[m - 1], hi_right, b)? <= integer(0);
        Ok(blocked || !convex)
    }

    fn resume_strip(
        &mut self,
        run: Option<Run>,
        [lo_left, hi_left]: [Point2; 2],
        [lo_right, hi_right]: [&Point2; 2],
        b: &mut Budget,
    ) -> Result<Run, Failure> {
        Ok(match run {
            Some(mut old) => {
                extend(&mut old.lower, lo_right.clone(), &self.protected, b)?;
                extend(&mut old.upper, hi_right.clone(), &self.protected, b)?;
                self.work.strips_extended += 1;
                old
            }
            None => Run {
                lower: vec![lo_left, lo_right.clone()],
                upper: vec![hi_left, hi_right.clone()],
            },
        })
    }
}

fn extend(
    chain: &mut Cell,
    p: Point2,
    protected: &BTreeSet<Point2>,
    b: &mut Budget,
) -> Result<(), Failure> {
    while chain.len() >= 2 {
        let n = chain.len();
        tree_work(protected.len(), b)?;
        if !orient(&chain[n - 2], &chain[n - 1], &p, b)?.is_zero()
            || protected.contains(&chain[n - 1])
        {
            break;
        }
        chain.pop();
    }
    b.step(1)?;
    chain.push(p);
    Ok(())
}
fn finish(
    run: Run,
    cells: &mut Vec<Cell>,
    work: &mut ArrangementWork,
    b: &mut Budget,
) -> Result<(), Failure> {
    b.step((run.lower.len() + run.upper.len()) as u64)?;
    let mut result = run.lower;
    result.extend(run.upper.into_iter().rev());
    result.dedup();
    if result.len() > 1 && result.first() == result.last() {
        result.pop();
    }
    if result.len() < 3 || area(&result, b)? <= integer(0) {
        return Err(b.fail(FailureKind::Degenerate, "strip lost positive area"));
    }
    cells.push(result);
    work.retained_cells += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;

    #[test]
    fn visibility_cannot_suppress_a_resource_refusal() -> Result<(), Failure> {
        let domain = [
            [integer(0), integer(0)],
            [integer(1), integer(0)],
            [integer(0), integer(1)],
        ];
        let limits = Limits::default();
        let mut reused = Budget::new(limits)?;
        assert!(reused.guard(limits.storage_memberships + 1).is_err());
        let first = reused.rejection();
        Arrangement::build(&domain, &[], &mut reused, |_, _| Ok(false))?;
        assert_eq!(reused.rejection(), first);
        for expected in [FailureKind::Operations, FailureKind::Storage] {
            let mut budget = Budget::new(limits)?;
            let result = Arrangement::build(&domain, &[], &mut budget, |_, active| {
                let refused = match expected {
                    FailureKind::Operations => active.step(limits.operations),
                    _ => active.guard(limits.storage_memberships),
                };
                assert_eq!(refused.err().map(|error| error.kind), Some(expected));
                Ok(false)
            });
            assert_eq!(result.err().map(|error| error.kind), Some(expected));
            assert_eq!(budget.retained_memberships(), 0);
            assert_eq!(budget.rejection().map(|event| event.kind), Some(expected));
        }
        Ok(())
    }

    #[test]
    fn replacing_the_visibility_budget_refuses_without_losing_the_caller_reservation()
    -> Result<(), Failure> {
        let domain = [
            [integer(0), integer(0)],
            [integer(1), integer(0)],
            [integer(0), integer(1)],
        ];
        let mut budget = Budget::new(Limits::default())?;
        budget.retain(17)?;
        let mut recorded = None;
        let result = Arrangement::build(&domain, &[], &mut budget, |_, active| {
            active.step(73)?;
            active.guard(1_000)?;
            assert!(active.guard(Limits::default().storage_memberships).is_err());
            recorded = Some((
                active.operations(),
                active.peak_memberships(),
                active.peak_admitted_memberships(),
                active.rejection(),
                *active.phase_operations(),
            ));
            *active = Budget::new(Limits::default())?;
            Ok(true)
        });
        assert_eq!(
            result.err().map(|failure| failure.detail),
            Some("visibility callback replaced its active budget")
        );
        assert_eq!(budget.retained_memberships(), 17);
        assert_eq!(
            recorded,
            Some((
                budget.operations(),
                budget.peak_memberships(),
                budget.peak_admitted_memberships(),
                budget.rejection(),
                *budget.phase_operations(),
            ))
        );
        Ok(())
    }

    #[test]
    fn visibility_unwind_restores_live_reservation_and_preserves_work() -> Result<(), Failure> {
        let domain = [
            [integer(0), integer(0)],
            [integer(1), integer(0)],
            [integer(0), integer(1)],
        ];
        for replace in [false, true] {
            let mut budget = Budget::new(Limits::default())?;
            budget.retain(17)?;
            let mut recorded = None;
            let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Arrangement::build(&domain, &[], &mut budget, |_, active| {
                    active.with_phase(crate::BudgetPhase::Occupancy, |active| {
                        active.step(73)?;
                        active.guard(1_000)?;
                        recorded = Some((active.operations(), active.peak_admitted_memberships()));
                        if replace {
                            *active = Budget::new(Limits::default())?;
                        }
                        std::panic::resume_unwind(Box::new("visibility test unwind"))
                    })
                })
            }));
            assert!(panic.is_err());
            assert_eq!(budget.retained_memberships(), 17);
            assert_eq!(
                recorded,
                Some((budget.operations(), budget.peak_admitted_memberships()))
            );
            let parent_work = budget.phase_operations()[crate::BudgetPhase::Other as usize];
            assert_eq!(
                budget.phase_operations()[crate::BudgetPhase::Occupancy as usize],
                73
            );
            budget.step(11)?;
            assert_eq!(
                budget.phase_operations()[crate::BudgetPhase::Other as usize],
                parent_work + 11
            );
            assert_eq!(
                budget.phase_operations()[crate::BudgetPhase::Occupancy as usize],
                73
            );
            Arrangement::build(&domain, &[], &mut budget, |_, _| Ok(true))?;
            assert_eq!(budget.retained_memberships(), 17);
        }
        Ok(())
    }

    #[test]
    fn visibility_scratch_shares_budget_with_live_arrangement() -> Result<(), Failure> {
        let domain = [
            [integer(0), integer(0)],
            [integer(1), integer(0)],
            [integer(0), integer(1)],
        ];
        let limits = Limits::default();
        let callback_scratch = limits.storage_memberships;
        let mut budget = Budget::new(limits)?;
        let mut called = false;
        let result = Arrangement::build(&domain, &[], &mut budget, |_, current| {
            called = true;
            assert!(current.retained_memberships() > 0);
            current.guard(callback_scratch)?;
            Ok(true)
        });
        assert!(called);
        assert_eq!(
            result.err().map(|failure| failure.kind),
            Some(FailureKind::Storage)
        );
        assert_eq!(budget.retained_memberships(), 0);
        Ok(())
    }
}
