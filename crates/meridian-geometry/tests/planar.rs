//! Exhaustive half-plane oracle, independent of strip sweep and triangulation.
//! Also used to verify the host harness's exact candidate certificates.
#[path = "../tools/halfplane.rs"]
mod halfplane;
use halfplane::*;
use meridian_geometry::{Arrangement, Budget, Limits, integer};
use num_traits::Signed;
use serde_json::Value;

fn points(value: &Value) -> Result<Vec<P>, Box<dyn std::error::Error>> {
    let mut result = vec![];
    for v in value.as_array().ok_or("points")? {
        let coord = |p: &Value| -> Result<Q, Box<dyn std::error::Error>> {
            if let Some(i) = p.as_i64() {
                Ok(integer(i))
            } else {
                Ok(p.as_str().ok_or("rational")?.parse()?)
            }
        };
        result.push([coord(&v[0])?, coord(&v[1])?]);
    }
    Ok(result)
}

fn partition(domain: Vec<P>, regions: &[Vec<P>], positive: bool) -> Vec<Vec<P>> {
    let mut pieces = vec![domain];
    for (a, b) in regions.iter().flat_map(|p| edges(p)) {
        let mut next = vec![];
        for piece in pieces {
            for (x, y) in [(a, b), (b, a)] {
                let part = clip(&piece, x, y);
                if area(&part).is_positive() {
                    next.push(part)
                }
            }
        }
        pieces = next;
    }
    pieces.retain(|p| {
        let sample =
            std::array::from_fn(|k| p.iter().map(|v| &v[k]).sum::<Q>() / integer(p.len() as i64));
        visible(regions, &sample) == positive
    });
    pieces
}
fn visible(regions: &[Vec<P>], sample: &P) -> bool {
    regions
        .iter()
        .any(|r| edges(r).all(|(a, b)| !cross(a, b, sample).is_negative()))
}

#[test]
fn classify_all_frozen_planar_contacts() -> Result<(), Box<dyn std::error::Error>> {
    let data: Value =
        serde_json::from_str(include_str!("../fixtures/reference/planar-cases.json"))?;
    let domain = points(&data["domain"])?;
    let cases = data["cases"].as_array().ok_or("cases")?;
    assert_eq!(cases.len(), 12);
    for case in cases {
        let regions = case["regions"]
            .as_array()
            .ok_or("regions")?
            .iter()
            .map(points)
            .collect::<Result<Vec<_>, _>>()?;
        let mut barriers: Vec<_> = regions
            .iter()
            .flat_map(|p| edges(p).map(|(a, b)| [a.clone(), b.clone()]))
            .collect();
        for pair in case["barriers"].as_array().ok_or("barriers")? {
            barriers.push(points(pair)?.try_into().map_err(|_| "segment")?)
        }
        let positive = case["visible"] == "inside";
        let oracle = partition(domain.clone(), &regions, positive);
        let expected = case["area"].as_str().ok_or("area")?.parse::<Q>()? * integer(2);
        assert_eq!(oracle.iter().map(|cell| area(cell)).sum::<Q>(), expected);
        let execute = |lines: &[_], limits| -> Result<_, meridian_geometry::Failure> {
            let mut b = Budget::new(limits)?;
            let a = Arrangement::build(&domain, lines, &mut b, |sample, _| {
                Ok(visible(&regions, sample) == positive)
            })?;
            Ok((a, b.operations(), b.peak_memberships()))
        };
        let (a, work, peak) = execute(&barriers, Limits::default())?;
        let total = a.cells.iter().map(|cell| area(cell)).sum::<Q>();
        assert_eq!(total, expected, "{}", case["id"]);
        let mut common = integer(0);
        for cell in &a.cells {
            for piece in &oracle {
                common += intersection(cell, piece);
            }
        }
        assert_eq!(common, expected);
        assert!(
            execute(
                &barriers,
                Limits {
                    operations: work - 1,
                    ..Limits::default()
                }
            )
            .is_err()
        );
        assert!(
            execute(
                &barriers,
                Limits {
                    storage_memberships: peak - 1,
                    ..Limits::default()
                }
            )
            .is_err()
        );
        barriers.reverse();
        for pair in &mut barriers {
            pair.reverse();
        }
        let (again, _, _) = execute(&barriers, Limits::default())?;
        assert_eq!(a.cells, again.cells);
        assert_eq!(a.physical, again.physical);
        assert_eq!(a.protected, again.protected);
    }
    Ok(())
}
