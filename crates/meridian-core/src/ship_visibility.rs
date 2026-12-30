//! Front-view clipping for the catalogue and traffic meshes used in flight.
use crate::docking::{RigidPose, Vec3};
use std::sync::LazyLock;
type Triangle = [[f32; 3]; 3];

fn triangles(bytes: &[u8], stride: usize) -> Vec<Triangle> {
    bytes
        .chunks_exact(3 * stride)
        .map(|triangle| {
            std::array::from_fn(|i| {
                std::array::from_fn(|axis| {
                    let at = i * stride + axis * 4;
                    f32::from_le_bytes([
                        triangle[at],
                        triangle[at + 1],
                        triangle[at + 2],
                        triangle[at + 3],
                    ])
                })
            })
        })
        .collect()
}

static SH025: LazyLock<Vec<Triangle>> =
    LazyLock::new(|| triangles(include_bytes!("../../../assets/legacy/sh025.mesh"), 24));
static SH001: LazyLock<Vec<Triangle>> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../assets/fleet/sh001/visual.bin");
    assert_eq!(&bytes[..8], b"MULEVIS1");
    assert_eq!(bytes[12..16], 56u32.to_le_bytes());
    triangles(&bytes[16..], 56)
});

pub(crate) fn ship_visible(
    mule: bool,
    camera: RigidPose,
    actor: RigidPose,
    viewport: Option<[u32; 2]>,
) -> bool {
    let mesh = if mule { &*SH001 } else { &*SH025 };
    visible(mesh.iter().copied(), camera, actor, viewport)
}
pub fn traffic_visible(
    id: crate::traffic::NpcId,
    camera: RigidPose,
    actor: RigidPose,
    viewport: [u32; 2],
) -> bool {
    let Some(mesh) = id.fleet_triangles() else {
        return false;
    };
    visible(
        mesh.iter().map(|triangle| {
            triangle
                .vertices
                .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        }),
        camera,
        actor,
        Some(viewport),
    )
}
fn visible(
    mut mesh: impl Iterator<Item = Triangle>,
    camera: RigidPose,
    actor: RigidPose,
    viewport: Option<[u32; 2]>,
) -> bool {
    // Old receipts identify a visible ship but do not store the window aspect.
    // The depth and vertical planes are common to every original front projection.
    let (aspect, planes) = match viewport {
        Some([0, _] | [_, 0]) => return false,
        Some([width, height]) => (width as f32 / height as f32, FRONT_PLANES),
        None => (1.0, LEGACY_FRONT_PLANES),
    };
    let projection = [aspect, 1.6, 1.0, 20_000.0];
    mesh.any(|tri| {
        clip_triangle(
            tri.map(|v| {
                let point =
                    actor
                        .orientation
                        .apply(Vec3::new(v[0].into(), v[1].into(), v[2].into()));
                let local = camera.orientation.inverse_coordinates(Vec3::new(
                    actor.position.x + point.x - camera.position.x,
                    actor.position.y + point.y - camera.position.y,
                    actor.position.z + point.z - camera.position.z,
                ));
                [local.x as f32, local.y as f32, local.z as f32]
            }),
            projection,
            planes,
        )
    })
}

fn plane(point: [f64; 3], projection: [f64; 4], side: usize) -> f64 {
    let [x, y, z] = point;
    let [aspect, focal, near, far] = projection;
    match side {
        0 => z - near,
        1 => far - z,
        2 => z + x * focal / aspect,
        3 => z - x * focal / aspect,
        4 => z + y * focal,
        _ => z - y * focal,
    }
}

const FRONT_PLANES: &[usize] = &[0, 1, 2, 3, 4, 5];
const LEGACY_FRONT_PLANES: &[usize] = &[0, 1, 4, 5];

pub fn triangle_visible(triangle: [[f32; 3]; 3], projection: [f32; 4]) -> bool {
    clip_triangle(triangle, projection, FRONT_PLANES)
}

fn clip_triangle(triangle: Triangle, projection: [f32; 4], planes: &[usize]) -> bool {
    let triangle = triangle.map(|vertex| vertex.map(f64::from));
    let projection = projection.map(f64::from);
    if triangle.iter().flatten().any(|v| !v.is_finite()) {
        return false;
    }
    if planes.iter().any(|&side| {
        triangle
            .iter()
            .all(|&point| plane(point, projection, side) < 0.0)
    }) {
        return false;
    }
    // Clip entire triangles, including ones whose three vertices lie outside different planes.
    let mut polygon = triangle.to_vec();
    let mut clipped = Vec::with_capacity(9);
    for &side in planes {
        clipped.clear();
        let Some(mut previous) = polygon.last().copied() else {
            return false;
        };
        let mut previous_distance = plane(previous, projection, side);
        for &point in &polygon {
            let distance = plane(point, projection, side);
            if (distance >= 0.0) != (previous_distance >= 0.0) {
                let fraction = previous_distance / (previous_distance - distance);
                clipped.push(std::array::from_fn(|i| {
                    previous[i] + fraction * (point[i] - previous[i])
                }));
            }
            if distance >= 0.0 {
                clipped.push(point);
            }
            previous = point;
            previous_distance = distance;
        }
        std::mem::swap(&mut polygon, &mut clipped);
    }
    if polygon.len() < 3 {
        return false;
    }
    let origin = polygon[0];
    let projected = |p: [f64; 3]| [p[0] / p[2], p[1] / p[2]];
    let origin = projected(origin);
    polygon[1..].windows(2).any(|pair| {
        let [a, b] = [projected(pair[0]), projected(pair[1])];
        (a[0] - origin[0]) * (b[1] - origin[1]) - (a[1] - origin[1]) * (b[0] - origin[0]) != 0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docking::Basis3;

    #[test]
    fn actual_hull_crossing_front_viewport_edge_survives_clipping() {
        let pose = |x, z| RigidPose {
            position: Vec3::new(x, 0., z),
            orientation: Basis3::IDENTITY,
        };
        let camera = pose(0., 0.);
        for mule in [false, true] {
            // G2's legacy off-centre case was visible in the ordinary widescreen window.
            let off_centre = pose(-47.229, 90.667);
            assert!(ship_visible(mule, camera, off_centre, Some([1280, 720])));
            assert!(ship_visible(mule, camera, off_centre, None));
            assert!(!ship_visible(mule, camera, pose(0., -100.), None));
            let above = RigidPose {
                position: Vec3::new(0., 200., 100.),
                ..camera
            };
            assert!(!ship_visible(mule, camera, above, None));
            // A square viewport's right edge at z=100 is x=62.5.
            assert!(ship_visible(
                mule,
                camera,
                pose(63., 100.),
                Some([600, 600])
            ));
            assert!(!ship_visible(
                mule,
                camera,
                pose(200., 100.),
                Some([600, 600])
            ));
            assert!(!ship_visible(
                mule,
                camera,
                pose(0., -100.),
                Some([1280, 720])
            ));
            assert!(!ship_visible(mule, camera, pose(0., 100.), Some([0, 720])));
        }
    }
}
