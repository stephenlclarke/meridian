//! Grow the inspection mesh from the source points. The recorded decisions
//! disambiguate tied scores only. Never use a tolerance on the contact test.
use super::*;
const CLEARANCE: f64 = 0.0001;
const ROUND: f64 = 1e-12;
type Tie = (usize, usize);
#[derive(Default)]
struct Ties {
    vertex: BTreeMap<(usize, Vec<usize>), Tie>,
    growth: BTreeMap<usize, Tie>,
}
impl Ties {
    fn decode(bytes: &[u8], pin: &str) -> Result<Self> {
        if sha(bytes) != pin {
            return Err("Tapir ties differ from pinned source".into());
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Record {
            vertex_additions: Vec<(usize, Vec<usize>, usize, usize)>,
            section_growth: Vec<(usize, usize)>,
        }
        let r: Record = serde_json::from_slice(bytes)?;
        let mut out = Ties::default();
        for (i, ids, c, k) in r.vertex_additions {
            if out.vertex.insert((i, ids), (c, k)).is_some() {
                return Err("duplicate decision".into());
            }
        }
        for (n, k) in r.section_growth {
            if out.growth.insert(n, (0, k)).is_some() {
                return Err("duplicate decision".into());
            }
        }
        Ok(out)
    }
    fn load(dir: &Path) -> Result<Self> {
        let file = dir.join("REPLAY-TIES.json");
        let key = file
            .strip_prefix(root())?
            .to_str()
            .ok_or("invalid replay path")?
            .replace('\\', "/");
        let criteria = read_json(&dir.join("CRITERIA.json"))?;
        Self::decode(&fs::read(&file)?, string(&criteria["replayPins"][key])?)
    }
}
fn winner<const N: usize>(mut scores: Vec<(usize, [f64; N])>, tie: Option<Tie>) -> Result<usize> {
    for c in 0..N {
        let best = scores.iter().map(|s| s.1[c]).fold(f64::INFINITY, f64::min);
        scores.retain(|s| s.1[c] <= best + ROUND);
        if let Some((criterion, k)) = tie
            && criterion == c
        {
            if scores.len() > 1 && scores.iter().any(|s| s.0 == k) {
                return Ok(k);
            }
            return Err(
                format!("Recorded Tapir choice {k} outside score tie {c}: {scores:?}").into(),
            );
        }
    }
    if tie.is_some() {
        return Err("Recorded Tapir tie has unknown criterion".into());
    }
    scores
        .iter()
        .map(|s| s.0)
        .min()
        .ok_or("no eligible Tapir candidate".into())
}

struct State {
    points: Vec<Point>,
    required: Vec<Point>,
    ids: Vec<usize>,
}
fn seed(p: &[Point]) -> Vec<usize> {
    let pick = |score: &dyn Fn(Point) -> f64| {
        (1..p.len()).fold(0, |b, k| if score(p[k]) > score(p[b]) { k } else { b })
    };
    let a = pick(&|v| -v[2]);
    let b = pick(&|v| v[2]);
    let axis = sub(p[b], p[a]);
    let c = pick(&|v| norm(cross(sub(v, p[a]), axis)));
    let n = cross(axis, sub(p[c], p[a]));
    let d = pick(&|v| dot(sub(v, p[a]), n).abs());
    let mut ids = vec![a, b, c, d];
    ids.sort_unstable();
    ids.dedup();
    ids
}
impl State {
    // For these small clouds enumerate the supporting planes directly. Reject
    // a triple as soon as samples occur on both sides of its plane.
    fn score(&self, ids: &[usize]) -> Option<[f64; 3]> {
        let p = &self.points;
        let mut errors = [0f64; 64];
        let mut missing = f64::NEG_INFINITY;
        let mut boundary = 0u64;
        for (i, &a) in ids.iter().enumerate() {
            for (j, &b) in ids.iter().enumerate().skip(i + 1) {
                let u = sub(p[b], p[a]);
                'triple: for &c in &ids[j + 1..] {
                    let n = cross(u, sub(p[c], p[a]));
                    let length = norm(n);
                    if length < 1e-14 {
                        continue;
                    }
                    let eps = length * 1e-11;
                    let mut sign = 0.;
                    for &k in ids {
                        let d = dot(n, sub(p[k], p[a]));
                        if d.abs() > eps {
                            if d * sign > 0. {
                                continue 'triple;
                            }
                            sign = -d.signum();
                        }
                    }
                    if sign == 0. {
                        continue;
                    }
                    boundary |= (1 << a) | (1 << b) | (1 << c);
                    let normal = n.map(|x| x * sign / length);
                    let distance = |q| dot(normal, sub(q, p[a]));
                    for (&q, e) in p.iter().zip(&mut errors) {
                        *e = e.max(distance(q))
                    }
                    for &q in &self.required {
                        missing = missing.max(distance(q))
                    }
                }
            }
        }
        if boundary.count_ones() as usize != ids.len() {
            return None;
        }
        let max = errors.iter().copied().fold(0., f64::max);
        Some([
            missing + CLEARANCE,
            max,
            errors.iter().map(|x| x * x).sum::<f64>() / p.len() as f64,
        ])
    }
    fn add(&mut self, i: usize, ties: &mut Ties) -> Result<()> {
        let mut scores = vec![];
        for k in 0..self.points.len() {
            if self.ids.contains(&k) {
                continue;
            }
            let mut next = self.ids.clone();
            next.push(k);
            next.sort_unstable();
            let mut s = self.score(&next).ok_or("invalid Tapir growth")?;
            s[0] = s[0].max(0.);
            scores.push((k, s));
        }
        let k = winner(scores, ties.vertex.remove(&(i, self.ids.clone())))?;
        self.ids.push(k);
        self.ids.sort_unstable();
        Ok(())
    }
    fn minimise(&mut self) {
        let z = |k: usize| self.points[k][2];
        let lo = z(self.ids[0]);
        let (min, max) = self
            .points
            .iter()
            .fold((lo, lo), |(a, b), v| (a.min(v[2]), b.max(v[2])));
        while self.ids.len() > 4 {
            let mut choices = vec![];
            for j in 0..self.ids.len() {
                let mut trial = self.ids.clone();
                trial.remove(j);
                if trial.iter().any(|&k| z(k) == min)
                    && trial.iter().any(|&k| z(k) == max)
                    && let Some([gap, error, _]) = self.score(&trial)
                    && gap < 0.
                {
                    choices.push((error, trial));
                }
            }
            let best = choices.iter().map(|x| x.0).fold(f64::INFINITY, f64::min);
            let Some(next) = choices
                .into_iter()
                .filter_map(|(e, v)| (e <= best + ROUND).then_some(v))
                .min()
            else {
                break;
            };
            self.ids = next;
        }
    }
}

pub(super) fn select(
    dir: &Path,
    sections: &[Section],
    parts: &[Value],
    scale: f64,
    required: Vec<Vec<Point>>,
) -> Result<BTreeMap<usize, Vec<usize>>> {
    let mut ties = Ties::load(dir)?;
    let mut states = BTreeMap::new();
    let mut faces = 192;
    for (i, required) in required.into_iter().enumerate().skip(1) {
        if matches!(
            string(&parts[i]["creatorMethod"])?,
            "Mesh.strut / Hull.box" | "Mesh.well"
        ) {
            faces += sections[i].faces.len();
            continue;
        }
        let points = metres(&sections[i], scale)?;
        if !(4..=64).contains(&points.len()) {
            return Err("unexpected Tapir section size".into());
        }
        let ids = seed(&points);
        let mut state = State {
            points,
            required,
            ids,
        };
        if state
            .score(&(0..state.points.len()).collect::<Vec<_>>())
            .is_none()
        {
            return Err("source includes interior vertices".into());
        }
        while state.score(&state.ids).ok_or("invalid Tapir seed")?[0] >= 0. {
            state.add(i, &mut ties)?
        }
        state.minimise();
        faces += 2 * state.ids.len() - 4;
        states.insert(i, state);
    }
    if faces > 512 || faces % 2 != 0 {
        return Err("infeasible Tapir budget".into());
    }
    while faces < 512 {
        let mut scores = vec![];
        for (&i, s) in &states {
            if s.ids.len() < s.points.len() {
                scores.push((i, [-s.score(&s.ids).ok_or("invalid Tapir subset")?[1]]))
            }
        }
        let i = winner(scores, ties.growth.remove(&faces))?;
        states
            .get_mut(&i)
            .ok_or("unknown section")?
            .add(i, &mut ties)?;
        faces += 2;
    }
    if !ties.vertex.is_empty() || !ties.growth.is_empty() {
        return Err("unused Tapir replay decisions".into());
    }
    Ok(states.into_iter().map(|(i, s)| (i, s.ids)).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_top_rank_is_required() -> Result<()> {
        let scores = vec![
            (1, [0., 2.]),
            (2, [0., 2. + ROUND / 4.]),
            (3, [2. * ROUND, 1.]),
        ];
        assert_eq!(winner(scores.clone(), None)?, 1);
        assert_eq!(winner(scores.clone(), Some((1, 2)))?, 2);
        for tie in [(1, 3), (1, 4), (2, 1)] {
            assert!(winner(scores.clone(), Some(tie)).is_err())
        }
        Ok(())
    }
    #[test]
    fn refuse_changed_or_duplicate_decisions() -> Result<()> {
        let dir = root().join("integration/sh105-tapir-shuttle");
        let mut bytes = fs::read(dir.join("REPLAY-TIES.json"))?;
        let pin = sha(&bytes);
        bytes.push(b'\n');
        assert!(Ties::decode(&bytes, &pin).is_err());
        let bad = [br#"{"sectionGrowth":[],"#.as_slice(), &bytes[1..]].concat();
        assert!(
            Ties::decode(&bad, &sha(&bad))
                .err()
                .is_some_and(|e| e.to_string().contains("duplicate field"))
        );
        for key in ["vertexAdditions", "sectionGrowth"] {
            let mut value = parse(&bytes)?;
            let rows = value[key].as_array_mut().ok_or("missing ties")?;
            rows.insert(0, rows[0].clone());
            let bad = encode_line(&value)?;
            assert!(
                Ties::decode(&bad, &sha(&bad))
                    .err()
                    .is_some_and(|e| e.to_string().contains("duplicate decision"))
            );
        }
        Ok(())
    }
}
