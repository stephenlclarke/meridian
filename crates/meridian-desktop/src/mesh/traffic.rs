//! Actual admitted traffic hulls and retained beam segments, in the shared station camera.
use super::{StationRender, Vertex, append_mesh, append_segment, camera_for};
use meridian_core::docking::Vec3;
use meridian_core::traffic::{BeamSource, MAX_TRAFFIC_ACTORS, NpcPhase, TrafficSnapshot};
use meridian_core::{PulseShot, Snapshot};

const HIT_TICKS: u64 = 15;
const INCOMING_VERTICES: usize = 3 * 6 + 8 * 3;

/// Bounded lifetime bodies, including destroyed solids, and one retained latest discharge.
pub fn vertex_capacity(ship_vertices: usize) -> Option<usize> {
    ship_vertices
        .max(3016 * 3)
        .checked_mul(MAX_TRAFFIC_ACTORS)?
        .checked_add(INCOMING_VERTICES.max(super::PULSE_VERTEX_COUNT))
}

fn recent_beam(scene: &TrafficSnapshot, tick: u64) -> Option<&meridian_core::traffic::TrafficBeam> {
    scene
        .last_beam
        .as_ref()
        .filter(|beam| tick.checked_sub(beam.world_tick).is_some_and(|age| age < 5))
}

fn selected_player_hit(
    scene: &TrafficSnapshot,
    tick: u64,
) -> Option<&meridian_core::traffic::NpcPlayerHit> {
    scene.last_player_hit.as_ref().filter(|hit| {
        tick.checked_sub(hit.world_tick)
            .is_some_and(|age| age < HIT_TICKS)
            && scene
                .last_beam
                .as_ref()
                .filter(|beam| beam.world_tick <= tick)
                .is_none_or(|beam| hit.world_tick >= beam.world_tick)
    })
}

/// The same committed player discharge can appear in both immutable projections.
pub fn contains_pulse(scene: &TrafficSnapshot, tick: u64, pulse: &PulseShot) -> bool {
    selected_player_hit(scene, tick).is_none()
        && recent_beam(scene, tick).is_some_and(|beam| {
            matches!(beam.source, BeamSource::Player { item, .. } if item == pulse.fitted_item_id)
                && beam.world_tick == pulse.tick
                && beam.origin == pulse.origin
                && beam.point == pulse.end
        })
}

/// `ship` is the renderer's existing, decoded SH025 mesh, including its display finishes.
/// This consumes a World projection; it never creates an actor or reconstructs a hit.
pub fn append(
    snapshot: &Snapshot,
    station: StationRender<'_>,
    ship: &[Vertex],
    scene: &TrafficSnapshot,
    facing: meridian_core::FlightView,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    if scene.actors.len() > MAX_TRAFFIC_ACTORS {
        return Err("Traffic exceeds the admitted body bound".into());
    }
    let system = snapshot
        .navigation
        .ok_or("Traffic requires its actual navigation frame")?
        .system;
    for actor in &scene.actors {
        if actor.id.system() != system || !actor.admitted_traffic() {
            return Err("Traffic has no admitted render hull in this frame".into());
        }
    }
    let beam = recent_beam(scene, snapshot.tick);
    let incoming = selected_player_hit(scene, snapshot.tick);
    if beam.is_some_and(|beam| {
        beam.victim.system() != system || !scene.actors.iter().any(|a| a.id == beam.victim)
    }) {
        return Err("Traffic beam has no retained victim in this frame".into());
    }
    if incoming.is_some_and(|hit| {
        hit.attacker.system() != system
            || snapshot.navigation.is_none_or(|nav| nav.visit != hit.visit)
            || !scene.actors.iter().any(|actor| actor.id == hit.attacker)
    }) {
        return Err(
            "Incoming traffic beam has no retained attacker/player visit in this frame".into(),
        );
    }
    let camera = camera_for(snapshot, station)?;
    let opening = output.len();
    let result = (|| {
        for actor in &scene.actors {
            if actor.phase != NpcPhase::Complete {
                if let Some(triangles) = actor.traffic_triangles() {
                    for triangle in triangles {
                        let color = super::paint::linear(triangle.rgb);
                        let corners = triangle.vertices.map(|p| Vertex {
                            position: [p.x as f32, p.y as f32, p.z as f32],
                            color,
                        });
                        append_mesh(&corners, actor.pose, &camera, output)?;
                    }
                } else {
                    append_mesh(ship, actor.pose, &camera, output)?;
                }
            }
        }
        if let Some(hit) = incoming {
            // One latest traffic segment: on equal ticks prefer the incoming player hit.
            // This presentation tie rule changes no simulation receipt or event ordering.
            append_incoming(&camera, hit.source_pose.position, hit.point, facing, output)?;
        } else if let Some(beam) = beam {
            // The actual contact point is retained at discharge time. Current victim
            // motion, its phase or a UI target never extends or redirects this segment.
            append_segment(&camera, beam.origin, beam.point, facing, output)?;
        }
        Ok(())
    })();
    if result.is_err() {
        output.truncate(opening);
    }
    result
}

// A fixed horizontal ribbon disappears in the common case where the attacker
// and pilot share a flight plane. Use the normal of the projected segment,
// multiplying by depth so that the beam remains visible at engagement range.
fn append_incoming(
    camera: &super::Camera,
    origin: Vec3,
    impact: Vec3,
    view: meridian_core::FlightView,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    use meridian_core::FlightView;
    let (right, forward) = match view {
        FlightView::Front => (Vec3::new(1., 0., 0.), Vec3::new(0., 0., 1.)),
        FlightView::Rear => (Vec3::new(-1., 0., 0.), Vec3::new(0., 0., -1.)),
        FlightView::Left => (Vec3::new(0., 0., 1.), Vec3::new(-1., 0., 0.)),
        FlightView::Right => (Vec3::new(0., 0., -1.), Vec3::new(1., 0., 0.)),
    };
    let transform = |p| {
        camera
            .pose
            .orientation
            .inverse_coordinates(super::difference(p, camera.pose.position))
    };
    let a = transform(origin);
    let b = transform(impact);
    let za = a.dot(forward);
    let zb = b.dot(forward);
    let dx = b.dot(right) * za - a.dot(right) * zb;
    let dy = b.y * za - a.y * zb;
    let norm = dx.hypot(dy);
    if !norm.is_finite() {
        return Err("Non-finite incoming pulse".into());
    }
    if za.max(zb) <= 1.0 || a == b {
        return Ok(());
    }
    let (nx, ny) = if norm > 1e-9 {
        (-dy / norm, dx / norm)
    } else {
        (1., 0.)
    };
    let vertex = |p: Vec3, x: f64, y: f64, color| {
        let scale = p.dot(forward).abs().max(1.0);
        Vertex {
            position: [
                (p.x + scale * x * right.x) as f32,
                (p.y + scale * y) as f32,
                (p.z + scale * x * right.z) as f32,
            ],
            color,
        }
    };
    let hot = [1., 0.91, 0.54];
    let edge = [1., 0.025, 0.004];
    let line = |p, offset, colour| vertex(p, nx * offset, ny * offset, colour);
    let opening = output.len();
    for (lo, hi, colour) in [
        (-0.0018, 0.0018, hot),
        (-0.006, -0.0018, edge),
        (0.0018, 0.006, edge),
    ] {
        let q = [
            line(a, lo, colour),
            line(a, hi, colour),
            line(b, hi, colour),
            line(b, lo, colour),
        ];
        output.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    }
    // A direct, end-on hit projects to a point. Flare on the retained segment
    // just before impact, moving back towards the source if the near plane clips it.
    let t = if zb < 1.0 && za > 1.0 {
        ((za - 1.0) / (za - zb)) * 0.96
    } else {
        0.985
    };
    let p = Vec3::new(
        a.x + (b.x - a.x) * t,
        a.y + (b.y - a.y) * t,
        a.z + (b.z - a.z) * t,
    );
    let rim = [
        (0.032, 0.),
        (0.006, 0.006),
        (0., 0.023),
        (-0.006, 0.006),
        (-0.032, 0.),
        (-0.006, -0.006),
        (0., -0.023),
        (0.006, -0.006),
    ]
    .map(|(x, y)| vertex(p, x, y, edge));
    for i in 0..rim.len() {
        output.extend([vertex(p, 0., 0., hot), rim[i], rim[(i + 1) % rim.len()]]);
    }
    if output[opening..]
        .iter()
        .flat_map(|v| v.position)
        .any(|v| !v.is_finite())
    {
        return Err("Non-finite incoming vertex".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
