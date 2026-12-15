use super::{KiteInterceptorHullSource, MEMBERSHIP, VERTICES, decode_point};
use crate::OriginalStationData;
use crate::hull_package::source_contract_tests::{
    assert_solid_contacts, assert_support_streams, inward, route_triangle, translated,
};
use crate::mule::EnvelopeError;

const TRIANGLES: &[u8] = include_bytes!("../../../../assets/fleet/sh031/source-triangles.bin");

#[test]
fn kite_interceptor_original_detailed_and_native_faces_share_complete_local_supports()
-> Result<(), EnvelopeError> {
    let hull = KiteInterceptorHullSource::bundled()?;
    assert_support_streams(
        hull.pieces(),
        VERTICES,
        MEMBERSHIP,
        TRIANGLES,
        (25, 1708, 3108 + 160),
        decode_point,
        KiteInterceptorHullSource::from_bytes,
    )
}

#[test]
fn kite_interceptor_sweeps_clear_the_bow_and_blade_channels_and_contact_solid_sources()
-> Result<(), EnvelopeError> {
    let hull = KiteInterceptorHullSource::bundled()?;
    for sign in [-1.0, 1.0] {
        for (x, bottom, top, z, travel) in [
            (sign * 3.65, 0.4, 0.5, 20.0, 18.5),
            (sign * 1.8, 4.55, 4.65, 1.0, 16.0),
            (sign * 4.3, 4.25, 4.35, 1.0, 16.0),
        ] {
            let triangle = route_triangle(x, bottom, top, z);
            assert!(hull.sweep_clears_triangle(
                translated(0.0),
                translated(travel),
                0.0,
                triangle
            )?);
        }
    }
    assert_solid_contacts(
        &[0, 194, 602],
        |index| decode_point(&VERTICES[16..].as_chunks::<24>().0[index]),
        |start, end, angular, triangle| hull.sweep_clears_triangle(start, end, angular, triangle),
    )
}

#[test]
fn kite_interceptor_original_sh028_aligned_crossing_clears_before_offset_native_lip_contact()
-> Result<(), Box<dyn std::error::Error>> {
    let hull = KiteInterceptorHullSource::bundled()?;
    let station = OriginalStationData::bundled()?;
    assert!(station.kite_interceptor_motion_clear(
        &hull,
        inward(0.0, 137.32),
        inward(0.0, 135.32),
        0.0
    ));
    let before = inward(69.994, 156.82);
    let after = inward(69.994, 154.82);
    assert!(station.kite_interceptor_motion_clear(&hull, before, before, 0.0));
    assert!(!station.kite_interceptor_motion_clear(&hull, before, after, 0.0));
    Ok(())
}
