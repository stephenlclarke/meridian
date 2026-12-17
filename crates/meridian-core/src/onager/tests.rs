use super::{MEMBERSHIP, OnagerHullSource, VERTICES};
use crate::OriginalStationData;
use crate::docking::Vec3;
use crate::goshawk::source_vertex;
use crate::hull_package::source_contract_tests::{assert_support_streams, inward, translated};
use crate::mule::EnvelopeError;

const TRIANGLES: &[u8] = include_bytes!("../../../../assets/fleet/sh018/source-triangles.bin");

#[test]
fn onager_original_detailed_and_native_faces_share_complete_local_supports()
-> Result<(), EnvelopeError> {
    let hull = OnagerHullSource::bundled()?;
    assert_support_streams(
        hull.pieces(),
        VERTICES,
        MEMBERSHIP,
        TRIANGLES,
        (26, 2132, 3864 + 236),
        |point| {
            let [a, b, c] = core::array::from_fn(|i| {
                let offset = i * 8;
                let mut word = [0; 8];
                word.copy_from_slice(&point[offset..offset + 8]);
                f64::from_le_bytes(word)
            });
            Vec3::new(a, b, c)
        },
        OnagerHullSource::from_bytes,
    )
}

#[test]
fn onager_keeps_pod_gaps_underframe_and_both_recessed_pipe_runs_clear() -> Result<(), EnvelopeError>
{
    let hull = OnagerHullSource::bundled()?;
    let routes = [
        (-8.0, 0.1, -2.1, -1.9, 2.35, 4.7),
        (8.0, 0.1, -2.1, -1.9, 2.35, 4.7),
        (0.0, 0.1, -4.83, -4.73, 10.0, 20.0),
        (-3.51, 0.04, 2.67, 2.72, -0.9, 2.3),
        (3.51, 0.04, 2.67, 2.72, -0.9, 2.3),
    ];
    for (x, half_width, bottom, top, z, travel) in routes {
        let triangle = [
            Vec3::new(x - half_width, bottom, z),
            Vec3::new(x + half_width, bottom, z),
            Vec3::new(x, top, z),
        ];
        assert!(hull.sweep_clears_triangle(translated(0.0), translated(travel), 0.0, triangle)?);
    }
    for index in [234, 828] {
        let vertex = source_vertex(VERTICES, index)?;
        let triangle = [
            vertex,
            Vec3::new(vertex.x, vertex.y + 0.001, vertex.z),
            Vec3::new(vertex.x, vertex.y, vertex.z + 0.001),
        ];
        assert!(!hull.sweep_clears_triangle(translated(0.0), translated(0.0), 0.0, triangle)?);
    }
    Ok(())
}

#[test]
fn onager_original_hatch_retains_local_rounded_stand_off() -> Result<(), EnvelopeError> {
    let hull = OnagerHullSource::bundled()?;
    let strip = |x| {
        [
            Vec3::new(x, -0.9, 1.0),
            Vec3::new(x, -0.7, 1.0),
            Vec3::new(x, -0.8, 0.95),
        ]
    };
    assert!(hull.sweep_clears_triangle(translated(0.0), translated(2.0), 0.0, strip(6.526))?);
    assert!(!hull.sweep_clears_triangle(translated(0.0), translated(2.0), 0.0, strip(6.519))?);
    Ok(())
}

#[test]
fn onager_original_sh028_aligned_crossing_clears_before_offset_native_lip_contact()
-> Result<(), Box<dyn std::error::Error>> {
    let hull = OnagerHullSource::bundled()?;
    let station = OriginalStationData::bundled()?;
    assert!(station.onager_motion_clear(&hull, inward(0.0, 137.32), inward(0.0, 135.32), 0.0));
    let before = inward(68.3, 151.82);
    let after = inward(68.3, 149.82);
    assert!(station.onager_motion_clear(&hull, before, before, 0.0));
    assert!(!station.onager_motion_clear(&hull, before, after, 0.0));
    Ok(())
}
