//! Front-view clipping for the detailed SH001 and SH025 meshes used in flight.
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
    size: [u32; 2],
) -> bool {
    let [width, height] = size;
    if width == 0 || height == 0 {
        return false;
    }
    let projection = [width as f32 / height as f32, 1.6, 1.0, 20_000.0];
    let mesh = if mule { &*SH001 } else { &*SH025 };
    mesh.iter().any(|tri| {
        triangle_visible(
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

pub fn triangle_visible(triangle: [[f32; 3]; 3], projection: [f32; 4]) -> bool {
    let triangle = triangle.map(|vertex| vertex.map(f64::from));
    let projection = projection.map(f64::from);
    if triangle.iter().flatten().any(|v| !v.is_finite()) {
        return false;
    }
    if (0..6).any(|side| {
        triangle
            .iter()
            .all(|&point| plane(point, projection, side) < 0.0)
    }) {
        return false;
    }
    // Clip entire triangles, including ones whose three vertices lie outside different planes.
    let mut polygon = triangle.to_vec();
    let mut clipped = Vec::with_capacity(9);
    for side in 0..6 {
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
            // A square viewport's right edge at z=100 is x=62.5.
            assert!(ship_visible(mule, camera, pose(63., 100.), [600, 600]));
            assert!(!ship_visible(mule, camera, pose(200., 100.), [600, 600]));
            assert!(!ship_visible(mule, camera, pose(0., -100.), [1280, 720]));
            assert!(!ship_visible(mule, camera, pose(0., 100.), [0, 720]));
        }
    }
}
