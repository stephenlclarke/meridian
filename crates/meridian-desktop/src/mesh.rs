use meridian_core::docking::{Basis3, DockingPort, RigidPose, StationPose, Vec3};
use meridian_core::{PRACTICE_HALF_SIDE, PracticeBeaconSnapshot, PulseShot, Snapshot};

pub(crate) mod paint;
mod station_finish;
mod station_seams;
pub mod traffic;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

pub fn load_ship() -> Result<Vec<Vertex>, String> {
    let mut ship = decode_mesh(include_bytes!("../../../assets/legacy/sh025.mesh"))?;
    for vertex in &mut ship {
        vertex.color = paint::ship_linear(vertex.color);
    }
    Ok(ship)
}

pub fn load_station() -> Result<Vec<Vertex>, String> {
    let mut mesh = decode_mesh(include_bytes!("../../../assets/legacy/sh028.mesh"))?;
    station_seams::append(&mut mesh)?;
    station_finish::apply(&mut mesh);
    Ok(mesh)
}

pub fn load_remote_utility() -> Result<Vec<Vertex>, String> {
    decode_mesh(include_bytes!("../../../assets/legacy/sh102.mesh"))
}

/// Build one ordered corner per original face corner in the station-local flight frame.
pub fn senn_geometry(station: &[Vertex]) -> Result<(Vec<Vertex>, usize), String> {
    use meridian_core::station::recovery::RecoveryModel;
    let scene = meridian_core::CrewRecorderScene::deploy(RigidPose {
        position: Vec3::new(0., 0., 0.),
        orientation: Basis3::IDENTITY,
    });
    let mut vertices = station.to_vec();
    let mut cradle_end = 0;
    for (model, pose) in [
        (RecoveryModel::SalamanderCradle, scene.cradle),
        (RecoveryModel::MuskoxPackage, scene.recorder),
    ] {
        let mesh = model.mesh().ok_or("Missing original SENN geometry")?;
        for (triangle, index) in mesh.triangles.iter().zip(&mesh.face_materials) {
            let color = paint::linear(mesh.palette[*index].rgb);
            for i in triangle {
                let p = pose.orientation.apply(mesh.vertices[*i]);
                vertices.push(Vertex {
                    position: [
                        (p.x + pose.position.x) as f32,
                        (p.y + pose.position.y) as f32,
                        (p.z + pose.position.z) as f32,
                    ],
                    color,
                });
            }
        }
        if model == RecoveryModel::SalamanderCradle {
            cradle_end = vertices.len();
        }
    }
    Ok((vertices, cradle_end))
}
/// Presentation borrows content and the authoritative station frame; it grants no admission.
#[derive(Clone, Copy)]
pub struct StationRender<'a> {
    pub vertices: &'a [Vertex],
    pub pose: StationPose,
    pub port: &'a DockingPort,
    pub docked: bool,
    pub(crate) medusa_preview: bool,
}

struct Camera {
    pose: RigidPose,
    draw_ship: bool,
}

fn point(values: [f32; 3]) -> Vec3 {
    Vec3::new(values[0].into(), values[1].into(), values[2].into())
}

pub(crate) fn player_pose(snapshot: &Snapshot) -> RigidPose {
    let [x, y, z, w] = snapshot.orientation.map(f64::from);
    RigidPose {
        position: point(snapshot.position),
        orientation: Basis3 {
            x: Vec3::new(
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
            ),
            y: Vec3::new(
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
            ),
            z: Vec3::new(
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ),
        },
    }
}

fn difference(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn camera_for(snapshot: &Snapshot, station: StationRender<'_>) -> Result<Camera, String> {
    let entrance = station
        .pose
        .entrance_frame(station.port)
        .map_err(|e| e.to_string())?;
    let player = player_pose(snapshot);
    if station.docked {
        // A docked exterior observer is presentation only; World retains the parked pose.
        let outward = entrance.outward();
        let forward = Vec3::new(-outward.x, -outward.y, -outward.z);
        let right = cross(entrance.up(), forward);
        return Ok(Camera {
            pose: RigidPose {
                position: entrance.approach_point(600.0).map_err(|e| e.to_string())?,
                orientation: Basis3 {
                    x: right,
                    y: cross(forward, right),
                    z: forward,
                },
            },
            draw_ship: false,
        });
    }
    let distance = difference(player.position, entrance.position());
    // Use the pilot's pose near the door so the chase camera cannot sit inside a wall.
    // This threshold is a view convention, not a docking or collision condition.
    if !station.medusa_preview || distance.dot(distance) < 500.0 * 500.0 {
        return Ok(Camera {
            pose: player,
            draw_ship: false,
        });
    }
    let local_offset = Vec3::new(0.0, 15.0, -76.0);
    let offset = player.orientation.apply(local_offset);
    Ok(Camera {
        pose: RigidPose {
            position: Vec3::new(
                player.position.x + offset.x,
                player.position.y + offset.y,
                player.position.z + offset.z,
            ),
            orientation: player.orientation,
        },
        draw_ship: true,
    })
}

pub(crate) fn scene_camera_pose(
    snapshot: &Snapshot,
    station: StationRender<'_>,
) -> Result<RigidPose, String> {
    Ok(camera_for(snapshot, station)?.pose)
}

/// Only the isolated Medusa inspection preview draws the player hull.
pub(crate) fn medusa_chase_camera(
    snapshot: &Snapshot,
    station: StationRender<'_>,
) -> Result<Option<RigidPose>, String> {
    if !station.medusa_preview {
        return Ok(None);
    }
    let camera = camera_for(snapshot, station)?;
    Ok(camera.draw_ship.then_some(camera.pose))
}

/// Controlled World-owned observer: draw the actual station in its first-person frame.
/// The observing pilot's own hull is omitted; this does not change player ownership.
pub(crate) fn station_from_observer(
    station: StationRender<'_>,
    observer: RigidPose,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    output.clear();
    append_mesh(
        station.vertices,
        station.pose.model_pose().map_err(|e| e.to_string())?,
        &Camera {
            pose: observer,
            draw_ship: false,
        },
        output,
    )
}
/// Reframe actual scene vertices emitted by the normal camera, without moving actors.
pub(crate) fn reframe_observer(
    vertices: &mut [Vertex],
    from: RigidPose,
    to: RigidPose,
) -> Result<(), String> {
    for vertex in vertices {
        let world = from.orientation.apply(point(vertex.position));
        let world = Vec3::new(
            world.x + from.position.x,
            world.y + from.position.y,
            world.z + from.position.z,
        );
        let view = to
            .orientation
            .inverse_coordinates(difference(world, to.position));
        let position = [view.x as f32, view.y as f32, view.z as f32];
        if position.iter().any(|v| !v.is_finite()) {
            return Err("Observer transform produced a non-finite vertex".into());
        }
        vertex.position = position;
    }
    Ok(())
}

fn append_mesh(
    vertices: &[Vertex],
    model: RigidPose,
    camera: &Camera,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    for vertex in vertices {
        let local = model.orientation.apply(point(vertex.position));
        let world = Vec3::new(
            local.x + model.position.x,
            local.y + model.position.y,
            local.z + model.position.z,
        );
        let view = camera
            .pose
            .orientation
            .inverse_coordinates(difference(world, camera.pose.position));
        let position = [view.x as f32, view.y as f32, view.z as f32];
        if position.iter().any(|v| !v.is_finite()) {
            return Err("Scene transform produced a non-finite vertex".into());
        }
        output.push(Vertex {
            position,
            color: vertex.color,
        });
    }
    Ok(())
}

pub const CHARTER_VERTEX_COUNT: usize = 4 * 6 * 6;

pub fn append_charter_apparatus(
    snapshot: &Snapshot,
    station: StationRender<'_>,
    fixture: meridian_core::CharterApparatus,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let camera = camera_for(snapshot, station)?;
    for (member, face, points) in fixture.local_faces() {
        let color = match (member, face) {
            (0, _) => [0.48, 0.50, 0.54],
            (_, 0) => [0.85, 0.68, 0.25],
            _ => [0.55, 0.57, 0.60],
        };
        let vertices = [0, 1, 2, 0, 2, 3].map(|index| {
            let p = points[index];
            Vertex {
                position: [p.x as f32, p.y as f32, p.z as f32],
                color,
            }
        });
        append_mesh(&vertices, fixture.frame(), &camera, output)?;
    }
    Ok(())
}

// Three closed cubes, with two triangles per face.
pub const PRACTICE_VERTEX_COUNT: usize = 3 * 6 * 6;

pub fn outlook_vertices() -> Result<&'static [Vertex], String> {
    static GEOMETRY: std::sync::LazyLock<Result<Vec<Vertex>, String>> =
        std::sync::LazyLock::new(|| newt_vertices(false));
    GEOMETRY.as_deref().map_err(Clone::clone)
}

pub fn rescue_vertices() -> Result<&'static [Vertex], String> {
    static GEOMETRY: std::sync::LazyLock<Result<Vec<Vertex>, String>> =
        std::sync::LazyLock::new(|| newt_vertices(true));
    GEOMETRY.as_deref().map_err(Clone::clone)
}

fn newt_vertices(calibrated: bool) -> Result<Vec<Vertex>, String> {
    let raw = include_bytes!("../../../integration/sh040-newt-escape-pod/NEWT-STUDIO.json");
    let hull = meridian_core::hull_package::HullPackage::from_json(raw)
        .map_err(|error| error.to_string())?;
    if hull.id() != "SH040" || hull.detail.triangles.len() != hull.face_materials.len() {
        return Err("Outlook marker geometry does not match SH040".into());
    }
    let mut vertices = Vec::with_capacity(hull.detail.triangles.len() * 3);
    for (triangle, material) in hull.detail.triangles.iter().zip(hull.face_materials) {
        let rgb = hull
            .materials
            .get(material)
            .ok_or("Missing Outlook marker material")?
            .rgb;
        for index in triangle {
            let point = hull
                .detail
                .vertices
                .get(*index)
                .ok_or("Missing Outlook marker vertex")?;
            vertices.push(Vertex {
                position: point.map(|value| {
                    (value
                        * if calibrated {
                            hull.metres_per_unit
                        } else {
                            1.0
                        }) as f32
                }),
                color: rgb.map(|value| f32::from(value) / 255.0),
            });
        }
    }
    Ok(vertices)
}

pub fn append_newt_bodies(
    vertices: &[Vertex],
    snapshot: &Snapshot,
    station: StationRender<'_>,
    poses: impl Iterator<Item = meridian_core::docking::RigidPose>,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let mut poses = poses.peekable();
    if poses.peek().is_none() {
        return Ok(());
    }
    let camera = camera_for(snapshot, station)?;
    for pose in poses {
        append_mesh(vertices, pose, &camera, output)?;
    }
    Ok(())
}

pub fn append_practice_beacons(
    snapshot: &Snapshot,
    station: StationRender<'_>,
    beacons: &[PracticeBeaconSnapshot; 3],
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let camera = camera_for(snapshot, station)?;
    let side = PRACTICE_HALF_SIDE as f32;
    let corners = [
        [-side, -side, -side],
        [side, -side, -side],
        [side, side, -side],
        [-side, side, -side],
        [-side, -side, side],
        [side, -side, side],
        [side, side, side],
        [-side, side, side],
    ];
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
    ];
    for beacon in beacons {
        let color = if beacon.flashing {
            [1.0, 1.0, 1.0]
        } else {
            [0.0, 1.0, 1.0]
        };
        let vertices: [Vertex; 36] = std::array::from_fn(|index| Vertex {
            position: corners[faces[index / 6][[0, 1, 2, 0, 2, 3][index % 6]]],
            color,
        });
        append_mesh(&vertices, beacon.pose, &camera, output)?;
    }
    Ok(())
}

// Every retained launch has a checked u8 ordinal; each mesh has ten triangles.
pub const MAX_MISSILE_PROJECTILES: usize = u8::MAX as usize + 1;
pub const MISSILE_VERTEX_COUNT: usize = MAX_MISSILE_PROJECTILES * 10 * 3;

pub fn append_missiles(
    snapshot: &Snapshot,
    station: StationRender<'_>,
    missiles: &[meridian_core::ProjectileSnapshot],
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let camera = camera_for(snapshot, station)?;
    let mut vertices = [Vertex {
        position: [0.0; 3],
        color: [0.8; 3],
    }; 30];
    let mut count = 0;
    for face in meridian_core::MISSILE_FACES {
        for corner in 1..face.len() - 1 {
            for index in [face[0], face[corner], face[corner + 1]] {
                let point = meridian_core::MISSILE_VERTICES[index];
                vertices[count].position = [point.x as f32, point.y as f32, point.z as f32];
                count += 1;
            }
        }
    }
    for projectile in missiles.iter().filter(|p| p.ended.is_none()) {
        append_mesh(
            &vertices,
            RigidPose {
                position: projectile.position,
                orientation: projectile.origin.orientation,
            },
            &camera,
            output,
        )?;
    }
    Ok(())
}

pub const PULSE_VERTEX_COUNT: usize = 12;

pub fn append_pulse(
    snapshot: &Snapshot,
    station: StationRender<'_>,
    shot: &PulseShot,
    facing: meridian_core::FlightView,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let camera = camera_for(snapshot, station)?;
    append_segment(&camera, shot.origin, shot.end, facing, output)
}

fn append_segment(
    camera: &Camera,
    origin: Vec3,
    endpoint: Vec3,
    facing: meridian_core::FlightView,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    let view = |world| {
        camera
            .pose
            .orientation
            .inverse_coordinates(difference(world, camera.pose.position))
    };
    let start = view(origin);
    let end = view(endpoint);
    let extent = difference(end, start);
    let length = extent.dot(extent).sqrt();
    if !length.is_finite() {
        return Err("Pulse transform produced a non-finite segment".into());
    }
    if length == 0.0 {
        return Ok(());
    }
    use meridian_core::FlightView;
    let (right, forward) = match facing {
        FlightView::Front => (Vec3::new(1., 0., 0.), Vec3::new(0., 0., 1.)),
        FlightView::Rear => (Vec3::new(-1., 0., 0.), Vec3::new(0., 0., -1.)),
        FlightView::Left => (Vec3::new(0., 0., 1.), Vec3::new(-1., 0., 0.)),
        FlightView::Right => (Vec3::new(0., 0., -1.), Vec3::new(1., 0., 0.)),
    };
    let vertex = |center: Vec3, x: f64, y: f64| Vertex {
        position: [
            (center.x + x * right.x) as f32,
            (center.y + y) as f32,
            (center.z + x * right.z) as f32,
        ],
        color: [1.0, 0.24, 0.09],
    };
    let ribbon = [
        vertex(start, -1.0, 0.0),
        vertex(start, 1.0, 0.0),
        vertex(end, 1.0, 0.0),
        vertex(end, -1.0, 0.0),
    ];
    // An end-on beam projects to a line. Put a depth-tested flash on its
    // centerline near the emitter, inside even a short obstructed segment.
    let mut along = (12.0 / length).min(0.5);
    // Match the flight projection's near plane for a short visible segment.
    let near = 1.0;
    let start_depth = start.dot(forward);
    let end_depth = end.dot(forward);
    if start_depth + along * (end_depth - start_depth) <= near
        && start_depth <= near
        && end_depth > near
    {
        let visible_start = (near - start_depth) / (end_depth - start_depth);
        along = (1.0 + visible_start) * 0.5;
    }
    let center = Vec3::new(
        start.x + along * extent.x,
        start.y + along * extent.y,
        start.z + along * extent.z,
    );
    let flash = [
        vertex(center, -0.35, -0.35),
        vertex(center, 0.35, -0.35),
        vertex(center, 0.35, 0.35),
        vertex(center, -0.35, 0.35),
    ];
    if ribbon
        .iter()
        .chain(&flash)
        .flat_map(|v| v.position)
        .any(|v| !v.is_finite())
    {
        return Err("Pulse transform produced a non-finite vertex".into());
    }
    for quad in [ribbon, flash] {
        output.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
    }
    Ok(())
}

fn decode_mesh(bytes: &[u8]) -> Result<Vec<Vertex>, String> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(72) {
        return Err("Imported ship must contain complete 24-byte triangle vertices".into());
    }
    bytes
        .as_chunks::<24>()
        .0
        .iter()
        .map(|vertex| {
            let mut values = [0.0; 6];
            for (value, chunk) in values.iter_mut().zip(vertex.as_chunks::<4>().0.iter()) {
                *value = f32::from_le_bytes(*chunk);
            }
            if values.iter().any(|value| !value.is_finite()) {
                return Err("Imported ship has non-finite vertex data".into());
            }
            Ok(Vertex {
                position: [values[0], values[1], values[2]],
                color: [values[3], values[4], values[5]],
            })
        })
        .collect()
}

pub(crate) fn rotate_inverse(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [-q[0], -q[1], -q[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t = cross(u, v).map(|x| 2.0 * x);
    let c = cross(u, t);
    std::array::from_fn(|i| v[i] + q[3] * t[i] + c[i])
}

pub(crate) fn frame_vertices_for_observer(
    snapshot: &Snapshot,
    ship: &[Vertex],
    station: Option<StationRender<'_>>,
    observer: Option<RigidPose>,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    if let (Some(station), Some(observer)) = (station, observer) {
        station_from_observer(station, observer, output)
    } else {
        frame_vertices(snapshot, ship, station, output)
    }
}

pub fn frame_vertices(
    snapshot: &Snapshot,
    ship: &[Vertex],
    station: Option<StationRender<'_>>,
    output: &mut Vec<Vertex>,
) -> Result<(), String> {
    output.clear();
    if let Some(station) = station {
        let camera = camera_for(snapshot, station)?;
        append_mesh(
            station.vertices,
            station.pose.model_pose().map_err(|e| e.to_string())?,
            &camera,
            output,
        )?;
        return Ok(());
    }
    let eye_offset = [0.0, -45.0, 220.0];
    output.extend(ship.iter().map(|vertex| Vertex {
        position: std::array::from_fn(|i| vertex.position[i] + eye_offset[i]),
        color: vertex.color,
    }));
    // Navigation markers are prototype fixtures, not station collision/admission geometry.
    for z in [0.0, 1200.0, 2400.0] {
        for segment in 0..32 {
            let angle = segment as f32 * std::f32::consts::TAU / 32.0;
            let next = (segment + 1) as f32 * std::f32::consts::TAU / 32.0;
            let p = |a: f32, radius: f32| [radius * a.cos(), radius * a.sin(), z];
            let quad = [
                p(angle, 150.0),
                p(next, 150.0),
                p(next, 155.0),
                p(angle, 155.0),
            ];
            for index in [0, 1, 2, 0, 2, 3] {
                let relative = std::array::from_fn(|i| quad[index][i] - snapshot.position[i]);
                let local = rotate_inverse(snapshot.orientation, relative);
                output.push(Vertex {
                    position: std::array::from_fn(|i| local[i] + eye_offset[i]),
                    color: [0.08, 0.65, 0.7],
                });
            }
        }
    }
    Ok(())
}

/// Rotate every scene primitive in the same camera frame. This never changes World pose or aim.
pub fn apply_flight_view(view: meridian_core::FlightView, vertices: &mut [Vertex]) {
    use meridian_core::FlightView;
    for vertex in vertices {
        let [x, y, z] = vertex.position;
        vertex.position = match view {
            FlightView::Front => [x, y, z],
            FlightView::Rear => [-x, y, -z],
            FlightView::Left => [z, y, -x],
            FlightView::Right => [-z, y, x],
        };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn c01_charter_renderer_emits_four_closed_parts_from_admitted_scene() {
        fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
            r.unwrap_or_else(|e| panic!("{e:?}"))
        }
        let mut world = ok(meridian_core::World::new_commander(929));
        let review = ok(world.review_charter_inquiry());
        ok(world.confirm_charter_inquiry(review, |_| Ok(())));
        ok(world.request_launch(world.snapshot().tick));
        ok(world.step(meridian_core::FlightInput::default()));
        let fixture = world
            .charter_apparatus()
            .unwrap_or_else(|| panic!("fixture"));
        let snapshot = world.snapshot();
        let vertices = ok(load_station());
        let station = StationRender {
            vertices: &vertices,
            pose: snapshot.station.unwrap_or_else(|| panic!("station")),
            port: world.station_port().unwrap_or_else(|| panic!("port")),
            docked: false,
            medusa_preview: false,
        };
        let mut frame = Vec::new();
        ok(append_charter_apparatus(
            &snapshot, station, fixture, &mut frame,
        ));
        assert_eq!(frame.len(), 144);
        assert_eq!(
            frame
                .iter()
                .filter(|v| v.color == [0.85, 0.68, 0.25])
                .count(),
            18
        );
        assert!(
            frame
                .iter()
                .all(|v| v.position.iter().all(|x| x.is_finite()))
        );
    }

    #[test]
    fn custody_rescue_renders_every_original_corner_in_metres() {
        let optics = super::outlook_vertices().unwrap_or_else(|error| panic!("{error}"));
        let rescue = super::rescue_vertices().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(rescue.len(), 416 * 3);
        assert_eq!(rescue.len(), optics.len());
        for (visual, body) in optics.iter().zip(rescue) {
            assert_eq!(visual.color, body.color);
            for (raw, metres) in visual.position.into_iter().zip(body.position) {
                assert!((metres - raw * 60.0 / 19.0).abs() < 2e-7);
            }
        }
    }
    #[test]
    fn actual_missile_renders_original_mesh_then_removes_ended_body() {
        let mut world =
            meridian_core::World::new_commander(992).unwrap_or_else(|error| panic!("{error}"));
        let review = world
            .review_practice(0)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .prepare_practice_confirmation(review, 0)
            .unwrap_or_else(|error| panic!("{error}"))
            .commit();
        world
            .request_launch(0)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .step(meridian_core::FlightInput::default())
            .unwrap_or_else(|error| panic!("{error}"));
        let target = world
            .practice_snapshot()
            .unwrap_or_else(|| panic!("Expected practice_snapshot"))
            .beacons
            .unwrap_or_else(|| panic!("Expected beacons"))[1]
            .id;
        let tick = world.snapshot().tick;
        world
            .request_missile_lock(Some(target), tick)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .request_missile_arm(true, tick)
            .unwrap_or_else(|error| panic!("{error}"));
        world
            .request_fire_missile(tick)
            .unwrap_or_else(|error| panic!("{error}"));
        let vertices = load_station().unwrap_or_else(|error| panic!("{error}"));
        let render = |world: &meridian_core::World| {
            let snapshot = world.snapshot();
            let station = StationRender {
                vertices: &vertices,
                pose: snapshot
                    .station
                    .unwrap_or_else(|| panic!("Expected station")),
                port: world
                    .station_port()
                    .unwrap_or_else(|| panic!("Expected station_port")),
                docked: false,
                medusa_preview: false,
            };
            let mut frame = Vec::new();
            append_missiles(
                &snapshot,
                station,
                &world.missile_projectiles().collect::<Vec<_>>(),
                &mut frame,
            )
            .unwrap_or_else(|error| panic!("{error}"));
            frame
        };
        let frame = render(&world);
        assert_eq!(frame.len(), 30);
        assert!(
            frame
                .iter()
                .all(|v| v.position.iter().all(|x| x.is_finite()))
        );
        for _ in 0..1500 {
            if world
                .missile_snapshot()
                .unwrap_or_else(|| panic!("Expected missile snapshot"))
                .projectiles
                .iter()
                .flatten()
                .all(|p| p.ended.is_some())
            {
                break;
            }
            world
                .step(meridian_core::FlightInput::default())
                .unwrap_or_else(|error| panic!("{error}"));
        }
        assert!(render(&world).is_empty());
    }

    use super::*;

    fn reference_port() -> DockingPort {
        DockingPort::new(
            Vec3::new(0.0, 0.0, 136.32),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 1.0, 0.0),
            53.52,
            vec![
                Vec3::new(-62.32, -50.8, 0.0),
                Vec3::new(62.32, -50.8, 0.0),
                Vec3::new(62.32, 50.8, 0.0),
                Vec3::new(-62.32, 50.8, 0.0),
            ],
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    fn reference_station_pose() -> StationPose {
        StationPose {
            pose: RigidPose {
                position: Vec3::new(0.0, 0.0, 0.0),
                orientation: Basis3::IDENTITY,
            },
            axial_rotation: 0.0,
            rotation_rate: 0.0,
        }
    }

    #[test]
    fn malformed_or_nonfinite_mesh_is_refused() {
        assert!(decode_mesh(&[]).is_err());
        assert!(decode_mesh(&[0; 73]).is_err());
        let mut bytes = [0; 72];
        bytes[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_mesh(&bytes).is_err());
    }

    #[test]
    fn imported_reference_is_complete_and_finite() {
        let ship = load_ship().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(ship.len(), 3484 * 3);
        assert!(
            ship.iter()
                .flat_map(|v| v.color)
                .all(|c| (0.0..=1.0).contains(&c))
        );
    }

    #[test]
    fn inverse_camera_rotation_has_the_expected_handedness() {
        let half = std::f32::consts::FRAC_PI_4;
        let actual = rotate_inverse([0.0, half.sin(), 0.0, half.cos()], [1.0, 0.0, 0.0]);
        assert!(actual[0].abs() < 0.00001);
        assert!((actual[2] - 1.0).abs() < 0.00001);
    }

    #[test]
    fn scene_buffers_are_reused_and_snapshots_are_not_mutated() {
        let snapshot = meridian_core::World::new().snapshot();
        let original = snapshot;
        let ship = load_ship().unwrap_or_else(|error| panic!("{error}"));
        let count = ship.len() + 3 * 32 * 6;
        let mut output = Vec::with_capacity(count);
        let capacity = output.capacity();
        for _ in 0..10 {
            frame_vertices(&snapshot, &ship, None, &mut output).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(output.len(), count);
            assert_eq!(output.capacity(), capacity);
            assert_eq!(snapshot, original);
        }
    }

    #[test]
    fn station_display_transform_preserves_roll_before_basis_and_translation() {
        let model = StationPose {
            pose: RigidPose {
                position: Vec3::new(10.0, 20.0, 30.0),
                orientation: Basis3 {
                    x: Vec3::new(0.0, 0.0, 1.0),
                    y: Vec3::new(0.0, 1.0, 0.0),
                    z: Vec3::new(-1.0, 0.0, 0.0),
                },
            },
            axial_rotation: std::f64::consts::FRAC_PI_2,
            rotation_rate: 0.0,
        };
        let camera = Camera {
            pose: RigidPose {
                position: Vec3::new(0.0, 0.0, 0.0),
                orientation: Basis3::IDENTITY,
            },
            draw_ship: true,
        };
        let vertex = Vertex {
            position: [1.0, 2.0, 3.0],
            color: [0.2, 0.3, 0.4],
        };
        let mut frame = Vec::new();
        append_mesh(
            &[vertex],
            model.model_pose().unwrap_or_else(|e| panic!("{e}")),
            &camera,
            &mut frame,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(frame[0].position, [7.0, 21.0, 28.0]);
        assert_eq!(frame[0].color, vertex.color);
    }

    #[test]
    fn docked_observer_faces_real_port_without_changing_world_pose() {
        let snapshot = meridian_core::World::new().snapshot();
        let before = snapshot;
        let port = reference_port();
        let station = StationRender {
            vertices: &[],
            pose: reference_station_pose(),
            port: &port,
            docked: true,
            medusa_preview: false,
        };
        let camera = camera_for(&snapshot, station).unwrap_or_else(|e| panic!("{e}"));
        assert!(!camera.draw_ship);
        assert_eq!(camera.pose.orientation.z, Vec3::new(0.0, 0.0, -1.0));
        assert!((camera.pose.position.z - 736.32).abs() < 1.0e-10);
        let vertex = Vertex {
            position: [0.0, 0.0, 136.32],
            color: [0.1, 0.2, 0.3],
        };
        let mut frame = Vec::new();
        append_mesh(
            &[vertex],
            station.pose.model_pose().unwrap_or_else(|e| panic!("{e}")),
            &camera,
            &mut frame,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(frame[0].position[0].abs() < 1.0e-5);
        assert!(frame[0].position[1].abs() < 1.0e-5);
        assert!((frame[0].position[2] - 600.0).abs() < 1.0e-4);
        assert_eq!(snapshot, before);
    }

    #[test]
    fn centered_pilot_pulse_has_visible_projected_area_before_clear_and_blocked_endpoints() {
        use meridian_core::PulseContact;

        let mut snapshot = meridian_core::World::new().snapshot();
        snapshot.position = [0.0, 0.0, 300.0];
        let port = reference_port();
        let station = StationRender {
            vertices: &[],
            pose: reference_station_pose(),
            port: &port,
            docked: false,
            medusa_preview: false,
        };
        assert!(
            !camera_for(&snapshot, station)
                .unwrap_or_else(|e| panic!("{e}"))
                .draw_ship
        );
        let origin = point(snapshot.position);
        for (distance, contact) in [
            (6000.0, PulseContact::Clear),
            (136.32, PulseContact::StationBlocked { distance: 136.32 }),
            (1.25, PulseContact::StationBlocked { distance: 1.25 }),
        ] {
            let shot = PulseShot {
                additional_ends: [None; 3],
                tick: snapshot.tick,
                fitted_item_id: 1,
                origin,
                direction: Vec3::new(0.0, 0.0, 1.0),
                end: Vec3::new(origin.x, origin.y, origin.z + distance),
                contact,
            };
            let mut output = Vec::with_capacity(PULSE_VERTEX_COUNT);
            append_pulse(
                &snapshot,
                station,
                &shot,
                meridian_core::FlightView::Front,
                &mut output,
            )
            .unwrap_or_else(|error| panic!("{error}"));
            // Match flight.wgsl's perspective division at aspect 1.
            let has_visible_triangle = output.as_chunks::<3>().0.iter().any(|vertices| {
                let [a, b, c] = vertices.map(|vertex| vertex.position);
                if [a, b, c]
                    .iter()
                    .any(|&[_, _, z]| z <= 1.0 || f64::from(z) >= distance)
                {
                    return false;
                }
                let project = |[x, y, z]: [f32; 3]| [x * 1.6 / z, y * 1.6 / z];
                let [[ax, ay], [bx, by], [cx, cy]] = [a, b, c].map(project);
                ((bx - ax) * (cy - ay) - (by - ay) * (cx - ax)).abs() > 0.0001
            });
            assert!(has_visible_triangle, "{contact:?}");
            assert_eq!(output.len(), PULSE_VERTEX_COUNT);
            assert!((f64::from(output[2].position[2]) - distance).abs() < 0.001);
        }
    }

    #[test]
    fn sh171_lasers_flash_has_projected_area_in_every_facing_at_the_near_plane() {
        use meridian_core::FlightView;
        let camera = Camera {
            pose: RigidPose {
                position: Vec3::new(0., 0., 0.),
                orientation: meridian_core::docking::Basis3::IDENTITY,
            },
            draw_ship: false,
        };
        for (facing, endpoint) in [
            (FlightView::Front, Vec3::new(0., 0., 1.25)),
            (FlightView::Rear, Vec3::new(0., 0., -1.25)),
            (FlightView::Left, Vec3::new(-1.25, 0., 0.)),
            (FlightView::Right, Vec3::new(1.25, 0., 0.)),
        ] {
            let mut vertices = Vec::new();
            append_segment(
                &camera,
                camera.pose.position,
                endpoint,
                facing,
                &mut vertices,
            )
            .unwrap_or_else(|e| panic!("{e}"));
            apply_flight_view(facing, &mut vertices);
            let flash = &vertices[6..9];
            assert!(
                flash
                    .iter()
                    .all(|v| v.position[2] > 1. && v.position[2] < 1.25)
            );
            let [a, b, c] = [flash[0], flash[1], flash[2]]
                .map(|v| [v.position[0] / v.position[2], v.position[1] / v.position[2]]);
            assert!(((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() > 0.001);
        }
    }
    #[test]
    fn close_station_view_uses_pilot_pose_and_has_no_fixture_rings() {
        let mut snapshot = meridian_core::World::new().snapshot();
        snapshot.position = [0.0, 0.0, 300.0];
        let port = reference_port();
        let vertices = [Vertex {
            position: [1.0, 2.0, 136.32],
            color: [0.2, 0.4, 0.6],
        }; 3];
        let station = StationRender {
            vertices: &vertices,
            pose: reference_station_pose(),
            port: &port,
            docked: false,
            medusa_preview: false,
        };
        let camera = camera_for(&snapshot, station).unwrap_or_else(|e| panic!("{e}"));
        assert!(!camera.draw_ship);
        assert_eq!(camera.pose.position, Vec3::new(0.0, 0.0, 300.0));
        let ship = load_ship().unwrap_or_else(|e| panic!("{e}"));
        let mut frame = Vec::with_capacity(vertices.len());
        let capacity = frame.capacity();
        for _ in 0..10 {
            frame_vertices(&snapshot, &ship, Some(station), &mut frame)
                .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(frame.len(), 3);
            assert_eq!(frame.capacity(), capacity);
            assert_eq!(frame[0].position, [1.0, 2.0, 136.32_f32 - 300.0]);
        }
    }

    #[test]
    fn ordinary_cockpit_uses_pilot_pose_and_only_the_isolated_medusa_preview_has_a_chase_camera() {
        let mut snapshot = meridian_core::World::new().snapshot();
        snapshot.position = [0.0, 0.0, 2000.0];
        snapshot.orientation = [0.0, 0.0, 0.0, 1.0];
        let port = reference_port();
        let vertices = [Vertex {
            position: [0.0, 0.0, 0.0],
            color: [1.0; 3],
        }; 3];
        let stock = StationRender {
            vertices: &vertices,
            pose: reference_station_pose(),
            port: &port,
            docked: false,
            medusa_preview: false,
        };
        let mut medusa = StationRender {
            medusa_preview: true,
            ..stock
        };
        let camera = camera_for(&snapshot, stock).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(camera.pose.position, player_pose(&snapshot).position);
        assert_eq!(medusa_chase_camera(&snapshot, stock), Ok(None));
        let camera = medusa_chase_camera(&snapshot, medusa).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            camera,
            Some(RigidPose {
                position: Vec3::new(0.0, 15.0, 1924.0),
                orientation: Basis3::IDENTITY
            })
        );
        assert_eq!(camera, scene_camera_pose(&snapshot, medusa).ok());
        let mut frame = Vec::new();
        frame_vertices(&snapshot, &vertices, Some(stock), &mut frame)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(frame.len(), 3);
        frame_vertices(&snapshot, &vertices, Some(medusa), &mut frame)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(frame.len(), 3);
        snapshot.position = [0.0, 0.0, 300.0];
        assert_eq!(medusa_chase_camera(&snapshot, medusa), Ok(None));
        assert_eq!(
            scene_camera_pose(&snapshot, medusa),
            Ok(player_pose(&snapshot))
        );
        snapshot.position = [0.0, 0.0, 2000.0];
        medusa.docked = true;
        assert_eq!(medusa_chase_camera(&snapshot, medusa), Ok(None));
    }
}

#[cfg(test)]
mod flight_view_tests {
    use super::{Vertex, apply_flight_view};
    use meridian_core::FlightView;

    #[test]
    fn actual_view_axes_keep_scene_distance_and_color_and_rear_objects_behind_front() {
        let original = Vertex {
            position: [-8.0, 3.0, 20.0],
            color: [0.1, 0.2, 0.3],
        };
        let mut scene = [original];
        apply_flight_view(FlightView::Front, &mut scene);
        assert_eq!(scene[0].position, original.position);
        apply_flight_view(FlightView::Rear, &mut scene);
        assert!(scene[0].position[2] < 0.0);
        assert_eq!(scene[0].position[0], 8.0);
        apply_flight_view(FlightView::Rear, &mut scene);
        assert_eq!(scene[0].position, original.position);
        apply_flight_view(FlightView::Left, &mut scene);
        assert!(scene[0].position[2] > 0.0); // The original port-side object is ahead in left view.
        assert_eq!(scene[0].position[0], 20.0);
        assert_eq!(scene[0].position[1], 3.0);
        assert_eq!(scene[0].position.iter().map(|v| v * v).sum::<f32>(), 473.0);
        assert_eq!(scene[0].color, original.color);
        apply_flight_view(FlightView::Right, &mut scene);
        assert_eq!(scene[0].position, original.position);
        apply_flight_view(FlightView::Right, &mut scene);
        assert!(scene[0].position[2] < 0.0); // The same port-side object is behind a right-facing camera.
    }
}
