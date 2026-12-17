use super::{CrowPrototypeHullSource, MEMBERSHIP, VERTICES};
use crate::OriginalStationData;
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::goshawk::source_vertex;
use crate::hull_package::source_contract_tests::{assert_support_streams, inward};
use crate::mule::EnvelopeError;

const TRIANGLES: &[u8] = include_bytes!("../../../../assets/fleet/sh020/source-triangles.bin");

#[test]
fn crow_prototype_original_detailed_and_native_faces_share_complete_local_supports()
-> Result<(), EnvelopeError> {
    let hull = CrowPrototypeHullSource::bundled()?;
    assert_support_streams(
        hull.pieces(),
        VERTICES,
        MEMBERSHIP,
        TRIANGLES,
        (68, 2592, 3472 + 952),
        |point| {
            let [x, y, z] = core::array::from_fn(|axis| {
                let start = axis * 8;
                let mut bytes = [0; 8];
                bytes.copy_from_slice(&point[start..start + 8]);
                f64::from_le_bytes(bytes)
            });
            Vec3::new(x, y, z)
        },
        CrowPrototypeHullSource::from_bytes,
    )
}

fn translated(x: f64, z: f64) -> RigidPose {
    RigidPose {
        position: Vec3::new(x, 0.0, z),
        orientation: Basis3::IDENTITY,
    }
}

#[test]
fn crow_prototype_separate_arms_keep_axial_and_lateral_fork_routes_clear()
-> Result<(), EnvelopeError> {
    let hull = CrowPrototypeHullSource::bundled()?;
    let axial = [
        Vec3::new(-0.15, -0.89, 15.1),
        Vec3::new(0.15, -0.89, 15.1),
        Vec3::new(0.0, -0.69, 15.1),
    ];
    assert!(hull.sweep_clears_triangle(translated(0.0, 0.0), translated(0.0, 9.6), 0.0, axial)?);
    let lateral = [
        Vec3::new(1.17, -0.94, 11.0),
        Vec3::new(1.17, -0.64, 11.0),
        Vec3::new(1.17, -0.79, 11.25),
    ];
    assert!(hull.sweep_clears_triangle(
        translated(0.0, 0.0),
        translated(2.34, 0.0),
        0.0,
        lateral
    )?);
    for [a, b, center] in [[-1.05, -0.85, -0.95], [0.85, 1.05, 0.95]] {
        let wall = [
            Vec3::new(a, -0.91, 14.85),
            Vec3::new(b, -0.91, 14.85),
            Vec3::new(center, -0.71, 14.85),
        ];
        assert!(hull.sweep_clears_triangle(
            translated(0.0, 0.0),
            translated(0.0, 9.1),
            0.0,
            wall
        )?);
    }
    for index in [112, 680] {
        let vertex = source_vertex(VERTICES, index)?;
        let triangle = [
            vertex,
            Vec3::new(vertex.x + 0.001, vertex.y, vertex.z),
            Vec3::new(vertex.x, vertex.y + 0.001, vertex.z),
        ];
        assert!(!hull.sweep_clears_triangle(
            translated(0.0, 0.0),
            translated(0.0, 0.0),
            0.0,
            triangle
        )?);
    }
    Ok(())
}

#[test]
fn crow_prototype_original_sh028_aligned_crossing_clears_before_offset_native_lip_contact()
-> Result<(), Box<dyn std::error::Error>> {
    let hull = CrowPrototypeHullSource::bundled()?;
    let station = OriginalStationData::bundled()?;
    assert!(station.crow_prototype_motion_clear(
        &hull,
        inward(0.0, 137.32),
        inward(0.0, 135.32),
        0.0
    ));
    let before = inward(64.14930911962101, 153.82611922621396);
    let after = inward(64.14930911962101, 151.82611922621396);
    assert!(station.crow_prototype_motion_clear(&hull, before, before, 0.0));
    assert!(!station.crow_prototype_motion_clear(&hull, before, after, 0.0));
    Ok(())
}
