//! Accounted callback entry point for the original planar decomposition.
//! Live corner counts follow actual retained chains and finished cells.
//! The historical public `build` oracle stays byte exact;
//! sealing checks the normalized source against the immutable parent.
use crate::BudgetPhase;
use crate::exact::{add, area, cross2, orient, point, scale, sub};
use crate::{
    Arrangement, ArrangementWork, Budget, Cell, Failure, FailureKind, Point2, Rational, Segment,
    integer,
};
use num_traits::{Signed, Zero};
use std::collections::{BTreeMap, BTreeSet};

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

fn clip_reusing_endpoints(
    domain: &[Point2],
    segment: &Segment,
    b: &mut Budget,
) -> Result<Option<Segment>, Failure> {
    let [first, second] = segment;
    point(first, b)?;
    point(second, b)?;
    let (mut low, mut high) = (integer(0), integer(1));
    let mut changed = [false; 2];
    for i in 0..domain.len() {
        let a = &domain[i];
        let c = &domain[(i + 1) % domain.len()];
        let x = orient(a, c, first, b)?;
        let y = orient(a, c, second, b)?;
        if x.is_negative() && y.is_negative() {
            return Ok(None);
        }
        if x.is_negative() {
            changed[0] = true;
            low = low.max(&x / (&x - &y));
        } else if y.is_negative() {
            changed[1] = true;
            high = high.min(&x / (&x - &y));
        }
    }
    if low > high {
        return Ok(None);
    }
    if !changed[0] && !changed[1] {
        return Ok(Some(key(segment.clone())));
    }
    let delta = sub(second, first);
    let a = if changed[0] {
        let p = add(first, &scale(&delta, &low));
        point(&p, b)?;
        p
    } else {
        first.clone()
    };
    let c = if changed[1] {
        let p = add(first, &scale(&delta, &high));
        point(&p, b)?;
        p
    } else {
        second.clone()
    };
    Ok(Some(key([a, c])))
}

type SectionSegments = (BTreeSet<Segment>, BTreeSet<Point2>, BTreeSet<Rational>);
type VerticalContacts = BTreeMap<Rational, Vec<[Rational; 2]>>;

fn validate_section_domain(
    domain: &[Point2],
    barriers: &[Segment],
    b: &mut Budget,
) -> Result<(), Failure> {
    b.state([
        domain.len() * 4 + barriers.len() * 6 + 64,
        barriers.len(),
        0,
        0,
        0,
        0,
        0,
        0,
    ]);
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
    for (i, a) in domain.iter().enumerate() {
        point(a, b)?;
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

fn clip_section_segments(
    domain: &[Point2],
    barriers: &[Segment],
    reuse: bool,
    b: &mut Budget,
) -> Result<SectionSegments, Failure> {
    let mut segments = BTreeSet::new();
    let mut protected = BTreeSet::new();
    let mut events = BTreeSet::new();
    let base = domain.len() * 4 + barriers.len() * 6 + 64;
    for (ordinal, segment) in (0..domain.len())
        .map(|i| [domain[i].clone(), domain[(i + 1) % domain.len()].clone()])
        .chain(barriers.iter().cloned())
        .enumerate()
    {
        let clipped = if reuse && ordinal < domain.len() {
            // Domain validation already proved both original corners and
            // every domain edge lies in this closed convex domain.
            b.step(1)?;
            Some(key(segment))
        } else if reuse {
            clip_reusing_endpoints(domain, &segment, b)?
        } else {
            clip(domain, &segment, b)?
        };
        if let Some(value) = clipped {
            b.state([
                base,
                segments.len(),
                0,
                protected.len(),
                events.len(),
                0,
                0,
                0,
            ]);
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
    Ok((segments, protected, events))
}

struct SectionBounds {
    base: usize,
    protected: usize,
    events: usize,
}

fn add_vertical_contact_chords(
    domain: &[Point2],
    physical: &BTreeSet<Segment>,
    segments: &mut BTreeSet<Segment>,
    counts: SectionBounds,
    work: &mut ArrangementWork,
    b: &mut Budget,
) -> Result<VerticalContacts, Failure> {
    let SectionBounds {
        base,
        protected: protected_count,
        events: event_count,
    } = counts;
    let mut vertical: VerticalContacts = BTreeMap::new();
    for [a, c] in physical {
        b.step(1)?;
        if a[0] != c[0] {
            continue;
        }
        b.state([
            base,
            segments.len(),
            physical.len(),
            protected_count,
            event_count,
            0,
            0,
            0,
        ]);
        b.guard(base + 32 * (segments.len() + protected_count + event_count + physical.len() + 1))?;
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
    b.state([
        base,
        segments.len(),
        physical.len(),
        protected_count,
        event_count,
        0,
        0,
        0,
    ]);
    b.guard(base + 32 * (segments.len() + protected_count + event_count + physical.len() + 1))?;
    Ok(vertical)
}

fn collect_crossings(
    ordered: &[Segment],
    physical: &BTreeSet<Segment>,
    protected: &mut BTreeSet<Point2>,
    events: &mut BTreeSet<Rational>,
    base: usize,
    work: &mut ArrangementWork,
    b: &mut Budget,
) -> Result<(), Failure> {
    b.phase(BudgetPhase::ArrangementPairs);
    b.state([
        base,
        ordered.len(),
        physical.len(),
        protected.len(),
        events.len(),
        0,
        0,
        0,
    ]);
    for (i, [a, c]) in ordered.iter().enumerate() {
        for [d, e] in &ordered[i + 1..] {
            b.state([
                base,
                ordered.len(),
                physical.len(),
                protected.len(),
                events.len(),
                work.segment_pairs as usize,
                0,
                0,
            ]);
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
                base + 32 * (ordered.len() + protected.len() + events.len() + physical.len() + 1),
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

impl Arrangement {
    /// Finite clipped constraints and exact sampling, ported from PlanarArrangement.
    /// `visible` receives a strict interior sample of one fully noded atomic region.
    #[cfg(test)]
    pub(crate) fn build_accounted<F>(
        domain: &[Point2],
        barriers: &[Segment],
        b: &mut Budget,
        visible: F,
    ) -> Result<Self, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        Self::build_mode(domain, barriers, b, visible, false)
    }

    pub(crate) fn build_source<F>(
        domain: &[Point2],
        barriers: &[Segment],
        b: &mut Budget,
        visible: F,
    ) -> Result<Self, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        Self::build_mode(domain, barriers, b, visible, true)
    }

    fn build_mode<F>(
        domain: &[Point2],
        barriers: &[Segment],
        b: &mut Budget,
        mut visible: F,
        reuse: bool,
    ) -> Result<Self, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        validate_section_domain(domain, barriers, b)?;
        let (mut segments, mut protected, mut events) =
            clip_section_segments(domain, barriers, reuse, b)?;
        let mut work = ArrangementWork::default();
        let physical = segments.clone();
        let mut base = domain.len() * 4 + barriers.len() * 6 + 64 + physical.len() * 6;
        let vertical = add_vertical_contact_chords(
            domain,
            &physical,
            &mut segments,
            SectionBounds {
                base,
                protected: protected.len(),
                events: events.len(),
            },
            &mut work,
            b,
        )?;
        let ordered: Vec<_> = segments.into_iter().collect();
        collect_crossings(
            &ordered,
            &physical,
            &mut protected,
            &mut events,
            base,
            &mut work,
            b,
        )?;
        let events: Vec<_> = events.into_iter().collect();
        base += 32 * (ordered.len() + protected.len() + events.len() + physical.len() + 1);
        let cells = SectionSlabs {
            base,
            ordered: &ordered,
            physical_count: physical.len(),
            protected: &protected,
            events: &events,
            vertical: &vertical,
        }
        .publish(domain, &mut visible, &mut work, b)?;
        Ok(Self {
            cells,
            physical,
            protected,
            work,
        })
    }
}
type ActiveRuns = BTreeMap<[Rational; 3], Run>;
type SlabLevels = Vec<(Rational, [Rational; 2])>;

struct SectionSlabs<'a> {
    base: usize,
    ordered: &'a [Segment],
    physical_count: usize,
    protected: &'a BTreeSet<Point2>,
    events: &'a [Rational],
    vertical: &'a VerticalContacts,
}

#[derive(Default)]
struct SlabOutput {
    cells: Vec<Cell>,
    active: ActiveRuns,
    members: usize,
}

impl SectionSlabs<'_> {
    fn publish<F>(
        self,
        domain: &[Point2],
        visible: &mut F,
        work: &mut ArrangementWork,
        b: &mut Budget,
    ) -> Result<Vec<Cell>, Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        let mut output = SlabOutput::default();
        b.phase(BudgetPhase::ArrangementSlabs);
        for event in self.events.windows(2) {
            b.step(1)?;
            work.slabs += 1;
            self.publish_slab(
                domain,
                [&event[0], &event[1]],
                &mut output,
                work,
                visible,
                b,
            )?;
        }
        for run in output.active.into_values() {
            finish(run, &mut output.cells, &mut output.members, work, b)?;
        }
        Ok(output.cells)
    }

    fn levels(
        &self,
        middle: &Rational,
        members: usize,
        active_count: usize,
        b: &mut Budget,
    ) -> Result<SlabLevels, Failure> {
        let mut levels = BTreeMap::new();
        for [a, c] in self.ordered {
            b.step(1)?;
            if !(a[0] < *middle && *middle < c[0]) {
                continue;
            }
            let slope = (&c[1] - &a[1]) / (&c[0] - &a[0]);
            let intercept = &a[1] - &slope * &a[0];
            b.state([
                self.base,
                self.ordered.len(),
                self.physical_count,
                self.protected.len(),
                self.events.len(),
                members,
                levels.len(),
                active_count,
            ]);
            b.guard(self.base + 16 * (members + levels.len() + 1))?;
            tree_work(levels.len(), b)?;
            levels.insert(&slope * middle + &intercept, [slope, intercept]);
        }
        Ok(levels.into_iter().collect())
    }

    fn publish_slab<F>(
        &self,
        domain: &[Point2],
        [left, right]: [&Rational; 2],
        output: &mut SlabOutput,
        work: &mut ArrangementWork,
        visible: &mut F,
        b: &mut Budget,
    ) -> Result<(), Failure>
    where
        F: FnMut(&Point2, &mut Budget) -> Result<bool, Failure>,
    {
        let SlabOutput {
            cells,
            active,
            members,
        } = output;
        let middle = (left + right) / integer(2);
        let levels = self.levels(&middle, *members, active.len(), b)?;
        let mut following = BTreeMap::new();
        for bands in levels.windows(2) {
            let [(bottom, lower), (top, upper)] = [&bands[0], &bands[1]];
            let sample = [middle.clone(), (bottom + top) / integer(2)];
            point(&sample, b)?;
            if !inside(domain, &sample, true, b)? {
                continue;
            }
            b.step(1)?;
            work.classified_cells += 1;
            b.state([
                self.base,
                self.ordered.len(),
                self.physical_count,
                self.protected.len(),
                self.events.len(),
                *members,
                levels.len(),
                following.len() + active.len(),
            ]);
            let exposed = b.with_retained(
                self.base + 16 * (*members + levels.len() + following.len() + active.len() + 1),
                |local| visible(&sample, local),
            )?;
            if !exposed {
                continue;
            }
            // Admit four prospective corner records before constructing
            // or transferring them; the callback's scratch is gone here.
            b.guard(
                self.base + 16 * (*members + levels.len() + following.len() + active.len() + 5),
            )?;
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
            if let Some(previous) = run.as_ref() {
                let contacts = self.vertical.get(left).into_iter().flatten();
                if !strip_can_extend(
                    previous,
                    contacts,
                    [&lo_left, &hi_left],
                    [&lo_right, &hi_right],
                    b,
                )? && let Some(done) = run.take()
                {
                    finish(done, cells, members, work, b)?;
                }
            }
            let run = extend_strip(
                run,
                [lo_left, hi_left],
                [&lo_right, &hi_right],
                self.protected,
                members,
                work,
                b,
            )?;
            b.state([
                self.base,
                self.ordered.len(),
                self.physical_count,
                self.protected.len(),
                self.events.len(),
                *members,
                levels.len(),
                following.len() + active.len(),
            ]);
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
                finish(run, cells, members, work, b)?;
            }
        }
        for run in std::mem::take(active).into_values() {
            finish(run, cells, members, work, b)?;
        }
        *active = following;
        Ok(())
    }
}

fn strip_can_extend<'a>(
    previous: &Run,
    contacts: impl Iterator<Item = &'a [Rational; 2]>,
    [lo_left, hi_left]: [&Point2; 2],
    [lo_right, hi_right]: [&Point2; 2],
    b: &mut Budget,
) -> Result<bool, Failure> {
    let mut blocked = false;
    for [low, high] in contacts {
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
    let convex = orient(&previous.lower[n - 2], &previous.lower[n - 1], lo_right, b)? >= integer(0)
        && orient(&previous.upper[m - 2], &previous.upper[m - 1], hi_right, b)? <= integer(0);
    Ok(!blocked && convex)
}

fn extend_strip(
    run: Option<Run>,
    [lo_left, hi_left]: [Point2; 2],
    [lo_right, hi_right]: [&Point2; 2],
    protected: &BTreeSet<Point2>,
    members: &mut usize,
    work: &mut ArrangementWork,
    b: &mut Budget,
) -> Result<Run, Failure> {
    if let Some(mut old) = run {
        extend(&mut old.lower, lo_right.clone(), protected, members, b)?;
        extend(&mut old.upper, hi_right.clone(), protected, members, b)?;
        work.strips_extended += 1;
        return Ok(old);
    }
    *members += 4;
    Ok(Run {
        lower: vec![lo_left, lo_right.clone()],
        upper: vec![hi_left, hi_right.clone()],
    })
}

fn extend(
    chain: &mut Cell,
    p: Point2,
    protected: &BTreeSet<Point2>,
    members: &mut usize,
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
        // The charged collinearity/protection visit already identified this
        // exact retiring record. Debit it after its owning point is dropped.
        chain.pop();
        *members -= 1;
    }
    b.step(1)?;
    chain.push(p);
    *members += 1;
    Ok(())
}
fn finish(
    run: Run,
    cells: &mut Vec<Cell>,
    members: &mut usize,
    work: &mut ArrangementWork,
    b: &mut Budget,
) -> Result<(), Failure> {
    b.step((run.lower.len() + run.upper.len()) as u64)?;
    let mut result = run.lower;
    result.extend(run.upper.into_iter().rev());
    // The original charged incoming-record traversal covers this dedup pass.
    // Record each retired duplicate during that visit, without a new recount.
    result.dedup_by(|a, c| {
        let duplicate = a == c;
        if duplicate {
            *members -= 1;
        }
        duplicate
    });
    if result.len() > 1 && result.first() == result.last() {
        result.pop();
        *members -= 1;
    }
    if result.len() < 3 || area(&result, b)? <= integer(0) {
        return Err(b.fail(FailureKind::Degenerate, "strip lost positive area"));
    }
    cells.push(result);
    work.retained_cells += 1;
    Ok(())
}

#[cfg(test)]
#[path = "live_run_tests.rs"]
mod live_run_tests;
