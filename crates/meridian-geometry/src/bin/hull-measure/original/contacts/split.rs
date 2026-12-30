//! Replay both the intact artwork clearances and their local collision refinements.
use super::super::{Pair, Pieces, spans};
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Centre {
    point_metres: Vertex,
    #[serde(flatten)]
    hits: Pair<[usize; 2]>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Topology {
    vertices: usize,
    faces: usize,
    euler_characteristic: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Occupied {
    point_metres: Vertex,
    hit_counts_above_below: Pair<[usize; 2]>,
}
#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Body {
    Pods {
        occupied_collar_centres: Pieces<Centre>,
    },
    Wing {
        ring_topology: Pair<Topology>,
        occupied_centre_hull: Occupied,
    },
}
fn faces(m: &Mesh, name: &str, source: &[Face]) -> Result<Vec<Face>> {
    let ids = m.group(name)?;
    Ok(source
        .iter()
        .copied()
        .filter(|f| f.iter().all(|i| ids.binary_search(i).is_ok()))
        .collect())
}
fn occupied(
    h: &Hull,
    group: &str,
    point: Vertex,
    counts: Option<[usize; 2]>,
) -> Result<Pair<[usize; 2]>> {
    let m = Mesh::new(h, [point].into_iter())?;
    let q = contact::integer(&exact(point)?, &m.scale);
    let level = |source: &[Face], i: usize| -> Result<[usize; 2]> {
        let triangles = faces(&m, group, source)?
            .into_iter()
            .map(|f| m.triangle(f))
            .collect::<Vec<_>>();
        if counts.is_some_and(|n| triangles.len() != n[i]) {
            return Err("changed occupied solid".into());
        }
        Ok(contact::inside(&q, &triangles)?)
    };
    Ok(Pair {
        detailed: level(&h.faces.detailed, 0)?,
        native: level(&h.faces.native, 1)?,
    })
}
fn body(id: &str, h: &Hull) -> Result<Body> {
    if id == "sh078" {
        let m = Mesh::new(h, std::iter::empty())?;
        let topology = |raw: &[Face], expected| -> Result<Topology> {
            let f = faces(&m, "ring-wing", raw)?;
            let vertices = f.iter().flatten().collect::<BTreeSet<_>>().len();
            closed(&f, vertices, 0)?;
            if f.len() != expected {
                return Err("changed wing topology".into());
            }
            Ok(Topology {
                vertices,
                faces: f.len(),
                euler_characteristic: 0,
            })
        };
        let point_metres = [0.19, 0.13, -2.11];
        return Ok(Body::Wing {
            ring_topology: Pair {
                detailed: topology(&h.faces.detailed, 1536)?,
                native: topology(&h.faces.native, 64)?,
            },
            occupied_centre_hull: Occupied {
                point_metres,
                hit_counts_above_below: occupied(h, "central-hull", point_metres, None)?,
            },
        });
    }
    let mut rows = vec![];
    for (side, sign) in [("port", -1.), ("starboard", 1.)] {
        if id == "sh068" {
            let point_metres = [sign * 6.025, -1.96, 14.011];
            rows.push((
                side.to_owned(),
                Centre {
                    point_metres,
                    hits: occupied(
                        h,
                        &format!("{side}-forward-pod"),
                        point_metres,
                        Some([256, 24]),
                    )?,
                },
            ))
        } else {
            let (x, a, b) = if id == "sh074" {
                (7.025, -12.989, 12.011)
            } else {
                (7.865, -14.549, 13.451)
            };
            for (end, z) in [("aft", a), ("forward", b)] {
                let point_metres = [sign * x, -0.96, z];
                rows.push((
                    format!("{side}-{end}"),
                    Centre {
                        point_metres,
                        hits: occupied(h, &format!("{side}-float"), point_metres, Some([384, 32]))?,
                    },
                ))
            }
        }
    }
    Ok(Body::Pods {
        occupied_collar_centres: Pieces(rows),
    })
}
fn clearances(h: &Hull, routes: &[Route]) -> Result<Pieces<i64>> {
    let m = Mesh::new(
        h,
        routes
            .iter()
            .flat_map(|r| r.triangle.into_iter().chain([r.travel])),
    )?;
    routes
        .iter()
        .map(|r| Ok((r.name.clone(), m.distance(r)?)))
        .collect::<Result<_>>()
        .map(Pieces)
}
pub(super) fn verify(
    id: &str,
    h: &Hull,
    dir: &Path,
    routes: &[Route],
    names: Vec<String>,
) -> Result<String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ResultSet {
        clearance_millimetres: Pieces<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        collision_clearance_millimetres: Option<Pieces<i64>>,
        source_joint_names: Vec<String>,
        #[serde(flatten)]
        shape: Body,
    }
    let base = clearances(h, routes)?;
    let refinements = if id == "sh068" {
        None
    } else {
        let split = spans::split(h, id)?;
        let checks: Vec<Route> = serde_json::from_slice(&fs::read(dir.join("SPLIT-ROUTES.json"))?)?;
        let guards = clearances(&split, &checks)?;
        let mut expected = routes
            .iter()
            .map(|r| r.name.as_str())
            .collect::<BTreeSet<_>>();
        if id == "sh078" {
            expected.extend(["port-inner-ring", "starboard-inner-ring"])
        }
        if checks.len() != 7
            || checks
                .iter()
                .map(|r| r.name.as_str())
                .collect::<BTreeSet<_>>()
                != expected
        {
            return Err("changed split routes".into());
        }
        for (i, r) in routes.iter().enumerate() {
            let j = if id == "sh078" {
                checks
                    .iter()
                    .position(|s| s.name == r.name)
                    .ok_or("missing route")?
            } else {
                i
            };
            let s = &checks[j];
            if s.name != r.name
                || s.triangle != r.triangle
                || s.travel != r.travel
                || guards.0[j].1 < base.0[i].1
            {
                return Err("split changed route or reduced clearance".into());
            }
        }
        Some(guards)
    };
    Ok(serde_json::to_string(&ResultSet {
        clearance_millimetres: base,
        collision_clearance_millimetres: refinements,
        source_joint_names: names,
        shape: body(id, h)?,
    })?)
}

pub(in super::super) fn condor() -> Result<String> {
    #[derive(Deserialize)]
    struct Axes {
        pieces: Vec<String>,
        routes: BTreeMap<String, Vec<[i64; 3]>>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Coverage {
        support_groups: usize,
        overlapping_vertices: usize,
        source_faces_covered: Pair<usize>,
        wing_faces_covered: Pair<usize>,
        clearance_millimetres: Pieces<i64>,
    }
    let dir = Path::new("integration/sh055-condor");
    let h = spans::split(&Hull::read("sh055")?, "sh055")?;
    let mut axes: Axes = serde_json::from_slice(&fs::read(dir.join("COLLISION-ROUTE-AXES.json"))?)?;
    let mut routes: Vec<Route> =
        serde_json::from_slice(&fs::read(dir.join("CONTACT-CANDIDATE.json"))?)?;
    if !h.groups.iter().map(|g| &g.0).eq(&axes.pieces)
        || h.faces.detailed.len() != 4504
        || h.faces.native.len() != 244
    {
        return Err("Condor split inventory".into());
    }
    for r in &mut routes {
        r.axes = axes
            .routes
            .remove(&r.name)
            .ok_or("missing collision axes")?
    }
    if !axes.routes.is_empty() {
        return Err("unexpected collision route".into());
    }
    Ok(serde_json::to_string(&Coverage {
        support_groups: h.groups.len(),
        overlapping_vertices: h.groups.iter().map(|g| g.1.len()).sum::<usize>() - h.vertices.len(),
        source_faces_covered: Pair {
            detailed: h.faces.detailed.len(),
            native: h.faces.native.len(),
        },
        wing_faces_covered: Pair {
            detailed: 1432,
            native: 72,
        },
        clearance_millimetres: clearances(&h, &routes)?,
    })?)
}
