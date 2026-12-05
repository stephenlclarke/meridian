//! Common assertions for the independently authenticated stock hull streams.
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::mule::{EnvelopeError, SmoothPiece};

pub(crate) fn assert_support_streams<T>(
    pieces: &[SmoothPiece],
    vertices: &[u8],
    membership: &[u8],
    triangles: &[u8],
    counts: (usize, usize, usize),
    decode: impl Fn(&[u8; 24]) -> Vec3,
    from_bytes: impl Fn(&[u8], &[u8]) -> Result<T, EnvelopeError>,
) -> Result<(), EnvelopeError> {
    let (piece_count, point_count, face_count) = counts;
    let (points, trailing) = vertices[16..].as_chunks::<24>();
    assert!(trailing.is_empty());
    assert_eq!(pieces.len(), piece_count);
    assert_eq!(points.len(), point_count);
    assert_eq!(triangles.len(), face_count * 12);
    assert_eq!(membership.len(), point_count);
    for (point, &slot) in points.iter().zip(membership) {
        let piece = &pieces[usize::from(slot)];
        assert!(piece.source_points().contains(&decode(point)));
        assert_eq!(piece.rounding_metres(), 0.02);
    }
    assert_face_membership(pieces, points, membership, triangles, decode)?;
    assert_source_refusals(vertices, membership, from_bytes);
    Ok(())
}

fn assert_face_membership(
    pieces: &[SmoothPiece],
    points: &[[u8; 24]],
    membership: &[u8],
    triangles: &[u8],
    decode: impl Fn(&[u8; 24]) -> Vec3,
) -> Result<(), EnvelopeError> {
    for face in triangles.as_chunks::<12>().0 {
        let [a, b, c] = face.as_chunks::<4>().0 else {
            return Err(EnvelopeError::InvalidContent);
        };
        let [a, b, c] = [*a, *b, *c].map(|word| u32::from_le_bytes(word) as usize);
        let slots = [a, b, c].map(|i| membership[i]);
        assert_eq!(slots, [slots[0]; 3]);
        let corners = [a, b, c].map(|i| decode(&points[i]));
        let center = centroid(corners);
        assert!(pieces[usize::from(slots[0])].contains(center));
    }
    Ok(())
}

fn centroid([a, b, c]: [Vec3; 3]) -> Vec3 {
    Vec3::new(
        (a.x + b.x + c.x) / 3.0,
        (a.y + b.y + c.y) / 3.0,
        (a.z + b.z + c.z) / 3.0,
    )
}

fn assert_source_refusals<T>(
    vertices: &[u8],
    membership: &[u8],
    from_bytes: impl Fn(&[u8], &[u8]) -> Result<T, EnvelopeError>,
) {
    let mut rewritten = vertices.to_vec();
    rewritten[16] ^= 1;
    let mut shifted = membership.to_vec();
    shifted[0] ^= 1;
    let other_hull = include_bytes!("../../../../assets/fleet/sh008/source.vertices");
    for (source, slots) in [
        (rewritten.as_slice(), membership),
        (other_hull.as_slice(), membership),
        (vertices, shifted.as_slice()),
    ] {
        assert_eq!(
            from_bytes(source, slots).err(),
            Some(EnvelopeError::ChangedSource)
        );
    }
}

pub(crate) fn translated(z: f64) -> RigidPose {
    RigidPose {
        position: Vec3::new(0.0, 0.0, z),
        orientation: Basis3::IDENTITY,
    }
}

pub(crate) fn route_triangle(x: f64, bottom: f64, top: f64, z: f64) -> [Vec3; 3] {
    [
        Vec3::new(x - 0.08, bottom, z),
        Vec3::new(x + 0.08, bottom, z),
        Vec3::new(x, top, z),
    ]
}

pub(crate) fn assert_solid_contacts(
    indices: &[usize],
    vertex: impl Fn(usize) -> Vec3,
    sweep: impl Fn(RigidPose, RigidPose, f64, [Vec3; 3]) -> Result<bool, EnvelopeError>,
) -> Result<(), EnvelopeError> {
    let pose = translated(0.0);
    for &index in indices {
        let point = vertex(index);
        let triangle = [
            point,
            Vec3::new(point.x + 0.001, point.y, point.z),
            Vec3::new(point.x, point.y + 0.001, point.z),
        ];
        assert!(!sweep(pose, pose, 0.0, triangle)?);
    }
    Ok(())
}

pub(crate) fn inward(x: f64, z: f64) -> RigidPose {
    RigidPose {
        position: Vec3::new(x, 0.0, z),
        orientation: Basis3 {
            x: Vec3::new(-1.0, 0.0, 0.0),
            y: Vec3::new(0.0, 1.0, 0.0),
            z: Vec3::new(0.0, 0.0, -1.0),
        },
    }
}
