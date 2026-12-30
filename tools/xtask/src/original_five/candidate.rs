//! A second exact implementation checks the emitted records without calling
//! reconstruct, its spatial index, or its witness checker.
use super::*;
use halfplane::*;
use num_traits::{One, Signed, Zero};
mod sections;
mod topology;
type V = [Q; 3];
type Tri = [V; 3];
type Edge = [P; 2];
type Key = [usize; 2];
#[derive(Clone)]
struct Face {
    key: Key,
    style: String,
    xyz: Tri,
    uv: [P; 3],
}
fn rational(s: &str, coordinate: bool) -> Result<Q> {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    ensure(
        s.len() <= 2500
            && digits(a.strip_prefix('-').unwrap_or(a))
            && digits(b)
            && b.bytes().any(|c| c != b'0'),
        "invalid rational",
    )?;
    let q: Q = s.parse()?;
    ensure(
        !coordinate || q.numer().bits().max(q.denom().bits()) <= 4096,
        "rational bit limit",
    )?;
    Ok(q)
}
fn face(s: &str) -> Result<Face> {
    let v = s.split(' ').collect::<Vec<_>>();
    ensure(
        v.len() == 18 && v[2].len() % 2 == 0 && v[2].bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid facet",
    )?;
    let mut xyz: Tri = Default::default();
    let mut uv: [P; 3] = Default::default();
    for (i, s) in v[3..].iter().enumerate() {
        ensure(s.contains('/'), "incomplete coordinate")?;
        let q = rational(s, true)?;
        if i % 5 < 3 {
            xyz[i / 5][i % 5] = q
        } else {
            uv[i / 5][i % 5 - 3] = q
        }
    }
    Ok(Face {
        key: [v[0].parse()?, v[1].parse()?],
        style: v[2].to_lowercase(),
        xyz,
        uv,
    })
}
fn faces(text: &str) -> Result<Vec<Face>> {
    let mut lines = text.lines();
    let head = lines.next().ok_or("header")?;
    let data = lines.map(face).collect::<Result<Vec<_>>>()?;
    ensure(
        !data.is_empty() && head == format!("meridian-exact-facets-v1 {}", data.len()),
        "facet count",
    )?;
    Ok(data)
}
fn xyz(a: &V, b: &V) -> V {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        &a[j] * &b[k] - &a[k] * &b[j]
    })
}
fn dot(a: &V, b: &V) -> Q {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn sub(a: &V, b: &V) -> V {
    std::array::from_fn(|i| &a[i] - &b[i])
}
fn normal([a, b, c]: &Tri) -> V {
    xyz(&sub(b, a), &sub(c, a))
}
fn axis(t: &Tri) -> usize {
    let n = normal(t);
    (0..3).rev().max_by_key(|&k| n[k].abs()).unwrap_or(0)
}
fn project(v: &V, k: usize) -> P {
    [
        v[usize::from(k == 0)].clone(),
        v[2 - usize::from(k == 2)].clone(),
    ]
}
fn projected(t: &Tri, k: usize) -> [P; 3] {
    t.each_ref().map(|p| project(p, k))
}
fn volume([a, b, c]: &Tri) -> Q {
    dot(a, &xyz(b, c)) / num_bigint::BigInt::from(6)
}
fn field(original: &Face, emitted: &Face) -> Result<[P; 3]> {
    ensure(original.style == emitted.style, "source style")?;
    let k = axis(&original.xyz);
    let [a, b, c] = projected(&original.xyz, k);
    let mut tri = projected(&emitted.xyz, k);
    let d = cross(&a, &b, &c);
    ensure((&d * area(&tri)).is_positive(), "source winding")?;
    for (i, p) in tri.iter().enumerate() {
        let weights = [
            cross(p, &b, &c) / &d,
            cross(&a, p, &c) / &d,
            cross(&a, &b, p) / &d,
        ];
        ensure(weights.iter().all(|v| !v.is_negative()), "outside original")?;
        let interp = |v: [&Q; 3]| -> Q { v.iter().zip(&weights).map(|(v, w)| *v * w).sum() };
        ensure(
            interp(original.xyz.each_ref().map(|v| &v[k])) == emitted.xyz[i][k]
                && (0..2)
                    .all(|j| interp(original.uv.each_ref().map(|v| &v[j])) == emitted.uv[i][j]),
            "source plane or UV",
        )?;
    }
    tri.sort();
    Ok(tri)
}
fn point(v: &Value) -> Result<P> {
    ensure(array(v)?.len() == 2, "point size")?;
    Ok([
        rational(string(&v[0])?, true)?,
        rational(string(&v[1])?, true)?,
    ])
}
fn points(v: &Value) -> Result<Vec<P>> {
    array(v)?.iter().map(point).collect()
}
fn fixed<const N: usize>(v: &Value) -> Result<[P; N]> {
    points(v)?
        .try_into()
        .map_err(|_| "incorrect polygon size".into())
}
fn regions(cells: &[Vec<P>], total: &Q) -> Result<()> {
    ensure(
        cells.iter().map(|c| area(c)).sum::<Q>() == *total,
        "area mismatch",
    )?;
    for (i, c) in cells.iter().enumerate() {
        ensure(
            c.len() >= 3
                && area(c).is_positive()
                && edges(c).all(|(a, b)| a != b && c.iter().all(|p| !cross(a, b, p).is_negative())),
            "nonconvex cell",
        )?;
        ensure(
            cells[..i]
                .iter()
                .all(|other| intersection(c, other).is_zero()),
            "overlap",
        )?;
    }
    Ok(())
}
fn witness(v: &Value, src: &Face, all: &BTreeMap<Key, Face>) -> Result<Vec<[P; 3]>> {
    let k = axis(&src.xyz);
    let mut domain = projected(&src.xyz, k);
    if area(&domain).is_negative() {
        domain.reverse()
    }
    let cells = array(&v["classifiedCells"])?
        .iter()
        .map(points)
        .collect::<Result<Vec<_>>>()?;
    let mut tris = array(&v["outputTriangles"])?
        .iter()
        .map(fixed::<3>)
        .collect::<Result<Vec<_>>>()?;
    let total = rational(string(&v["twiceArea"])?, false)?;
    ensure(total.is_positive(), "area")?;
    regions(&cells, &total)?;
    regions(&tris.iter().map(|t| t.to_vec()).collect::<Vec<_>>(), &total)?;
    ensure(
        cells.iter().all(|c| intersection(c, &domain) == area(c))
            && tris
                .iter()
                .all(|t| cells.iter().map(|c| intersection(t, c)).sum::<Q>() == area(t)),
        "classified region",
    )?;
    let protected = points(&v["protectedPoints"])?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut segments = BTreeSet::new();
    for line in array(&v["physicalSegments"])? {
        let mut seg = fixed::<2>(line)?;
        seg.sort();
        segments.insert(seg);
    }
    let expected = sections::source(src, all, &domain, k);
    ensure(
        expected == segments && protected == sections::contacts(&expected),
        "physical section or protected contact",
    )?;
    topology::stars(v, &tris, &protected)?;
    sections::covered(&cells, &tris, &protected, &segments)?;
    for t in &mut tris {
        t.sort()
    }
    tris.sort();
    Ok(tris)
}
pub(super) fn verify(source: &str, mesh: &str, cert: &Value) -> Result<()> {
    let originals = faces(source)?
        .into_iter()
        .map(|f| (f.key, f))
        .collect::<BTreeMap<_, _>>();
    let emitted = faces(mesh)?;
    ensure(emitted.len() <= 512, "triangle limit")?;
    let mut by_source: BTreeMap<Key, Vec<[P; 3]>> = BTreeMap::new();
    for part in &emitted {
        by_source.entry(part.key).or_default().push(field(
            originals.get(&part.key).ok_or("unknown source")?,
            part,
        )?)
    }
    let geometry = emitted.into_iter().map(|f| f.xyz).collect::<Vec<_>>();
    let sum = geometry.iter().map(volume).sum::<Q>();
    ensure(
        sum.is_positive() && sum == rational(string(&cert["exactVolume"])?, false)?,
        "exact volume",
    )?;
    for v in array(&cert["witnesses"])? {
        let key: Key = serde_json::from_value(v["source"].clone())?;
        let mut actual = by_source.remove(&key).ok_or("unexpected witness")?;
        actual.sort();
        ensure(
            actual == witness(v, &originals[&key], &originals)?,
            "triangle witness",
        )?;
    }
    ensure(by_source.is_empty(), "missing witnesses")?;
    topology::closed(&geometry)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_and_witness() -> Result<()> {
        let s = "meridian-exact-facets-v1 1\n0 0 61 0/1 0/1 1/1 0/1 0/1 1/1 0/1 1/1 1/1 0/1 0/1 1/1 1/1 0/1 1/1\n";
        let (a, b, c) = (json!(["0", "0"]), json!(["1", "0"]), json!(["0", "1"]));
        let v = json!({"source":[0,0],"twiceArea":"1","classifiedCells":[[a,b,c]],"physicalSegments":[[a,b],[b,c],[c,a]],"protectedPoints":[a,b,c],"outputTriangles":[[a,b,c]],"contactStars":[{"point":a,"boundaryPath":true,"sectors":[[c,b]]},{"point":b,"boundaryPath":true,"sectors":[[a,c]]},{"point":c,"boundaryPath":true,"sectors":[[b,a]]}]});
        let t = faces(s)?.remove(0);
        let map = BTreeMap::from([(t.key, t.clone())]);
        witness(&v, &t, &map)?;
        for (k, value) in [
            ("contactStars", json!([])),
            ("physicalSegments", json!([[a, b], [b, c]])),
            ("protectedPoints", json!([a, b])),
            ("protectedPoints", json!([a, b, c, ["1/4", "1/4"]])),
            ("classifiedCells", json!([[a, b, ["2", "2"]]])),
            ("outputTriangles", json!([[c, b, a]])),
            ("twiceArea", json!("99")),
        ] {
            let mut changed = v.clone();
            changed[k] = value;
            assert!(witness(&changed, &t, &map).is_err(), "{k}");
        }
        let cert = json!({"exactVolume":"1/6","witnesses":[v]});
        assert!(verify(s, s, &cert).is_err());
        for m in [
            s.replace(" 61 ", " 62 "),
            s.replace(" 1/1\n", " 1/2\n"),
            s.replace("1/1", "1/0"),
            s.replace("1/1 0/1 1/1 1/1 0/1", "2/1 0/1 1/1 2/1 0/1"),
        ] {
            assert!(faces(&m).and_then(|a| field(&t, &a[0])).is_err())
        }
        assert!(
            rational(
                &format!("1/{}", num_bigint::BigInt::one() << 4096usize),
                true
            )
            .is_err()
        );
        let p = |x: i64, y: i64| [x, y].map(|i| Q::from_integer(i.into()));
        let set = sections::contacts(&BTreeSet::from([[p(0, 0), p(4, 4)], [p(0, 4), p(4, 0)]]));
        assert_eq!(set.len(), 5);
        assert!(set.contains(&p(2, 2)));
        Ok(())
    }
    #[test]
    fn nested_winding() -> Result<()> {
        let tetra = |o: i32, w: i32| {
            let p = |x, y, z| [x, y, z].map(|n: i32| Q::from_integer((o + w * n).into()));
            let points = [p(0, 0, 0), p(1, 0, 0), p(0, 1, 0), p(0, 0, 1)];
            [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]
                .map(|t| t.map(|i: usize| points[i].clone()))
        };
        let mut all = tetra(0, 10).to_vec();
        topology::closed(&all)?;
        all.extend(tetra(1, 1));
        assert!(topology::closed(&all).is_err());
        for t in &mut all[4..] {
            t.reverse()
        }
        topology::closed(&all)?;
        all.pop();
        assert!(topology::closed(&all).is_err());
        Ok(())
    }
}
