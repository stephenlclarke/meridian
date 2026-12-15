use super::{MEMBERSHIP, OkapiHullSource, VERTICES};
use crate::OriginalStationData;
use crate::docking::Vec3;
use crate::hull_package::source_contract_tests::{
    assert_solid_contacts, assert_support_streams, inward, translated,
};
use crate::mule::EnvelopeError;

const TRIANGLES: &[u8] = include_bytes!("../../../../assets/fleet/sh029/source-triangles.bin");

fn decode_point(point: &[u8; 24]) -> Vec3 {
    let mut coordinates = [0.0; 3];
    for (value, word) in coordinates.iter_mut().zip(point.as_chunks::<8>().0) {
        *value = f64::from_le_bytes(*word);
    }
    Vec3::new(coordinates[0], coordinates[1], coordinates[2])
}

#[test]
fn okapi_original_detailed_and_native_faces_share_complete_local_supports()
-> Result<(), EnvelopeError> {
    let hull = OkapiHullSource::bundled()?;
    assert_support_streams(
        hull.pieces(),
        VERTICES,
        MEMBERSHIP,
        TRIANGLES,
        (26, 1324, 2376 + 120),
        decode_point,
        OkapiHullSource::from_bytes,
    )
}

#[test]
fn okapi_pallet_and_pipe_lanes_and_rail_gaps_clear_but_original_rails_contact()
-> Result<(), EnvelopeError> {
    let hull = OkapiHullSource::bundled()?;
    for x in [-3.0, 3.0] {
        let pallet = [
            Vec3::new(x - 0.1, -0.4, 3.3),
            Vec3::new(x + 0.1, -0.4, 3.3),
            Vec3::new(x, -0.2, 3.3),
        ];
        assert!(hull.sweep_clears_triangle(translated(0.0), translated(16.6), 0.0, pallet)?);
    }
    for x in [-3.51, 3.51] {
        let pipe = [
            Vec3::new(x - 0.04, 2.1, -3.62),
            Vec3::new(x + 0.04, 2.1, -3.62),
            Vec3::new(x, 2.15, -3.62),
        ];
        assert!(hull.sweep_clears_triangle(translated(0.0), translated(3.9), 0.0, pipe)?);
    }
    for x in [-6.0, 0.0, 6.0] {
        let rail = [
            Vec3::new(x - 0.03, 1.75, 0.6),
            Vec3::new(x + 0.03, 1.75, 0.6),
            Vec3::new(x, 1.75, 0.54),
        ];
        assert!(hull.sweep_clears_triangle(translated(0.0), translated(10.0), 0.0, rail)?);
    }
    assert_solid_contacts(
        &[210, 226, 242],
        |index| decode_point(&VERTICES[16..].as_chunks::<24>().0[index]),
        |start, end, angular, triangle| hull.sweep_clears_triangle(start, end, angular, triangle),
    )
}

#[test]
fn okapi_original_sh028_aligned_crossing_clears_before_offset_native_lip_contact()
-> Result<(), Box<dyn std::error::Error>> {
    let hull = OkapiHullSource::bundled()?;
    let station = OriginalStationData::bundled()?;
    assert!(station.okapi_motion_clear(&hull, inward(0.0, 137.32), inward(0.0, 135.32), 0.0));
    let before = inward(67.90400000000001, 153.32);
    let after = inward(67.90400000000001, 151.32);
    assert!(station.okapi_motion_clear(&hull, before, before, 0.0));
    assert!(!station.okapi_motion_clear(&hull, before, after, 0.0));
    Ok(())
}

#[test]
fn okapi_stock_routes_clear_the_gaps_and_refuse_all_three_original_rails()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::hull_package::{Clearance, HullPackage, validate_package};

    let mut package = HullPackage::from_json(include_bytes!(
        "../../../../integration/sh029-okapi/OKAPI-STUDIO.json"
    ))?;
    let original = OkapiHullSource::bundled()?;
    assert_eq!(package.pieces()?.as_slice(), original.pieces().as_slice());
    let clear = validate_package(&package);
    assert!(clear.valid && clear.clearances.iter().all(|route| route.passed));
    assert_eq!(clear.clearances.len(), 7);
    let mut single = package.clone();
    single.detail.groups.fill(0);
    single.native.groups.fill(0);
    let combined = validate_package(&single);
    assert_eq!(combined.support_groups.len(), 1);
    assert!(!combined.valid);
    assert_eq!(combined.clearances.len(), 7);
    assert!(combined.clearances.iter().all(|route| !route.passed));
    let evidence: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../integration/sh029-okapi/FIXTURES.json"
    ))?;
    let indices: Vec<usize> = serde_json::from_value(evidence["sourceRailContacts"].clone())?;
    assert_eq!(indices.len(), 3);
    for index in indices {
        let start = package.detail.vertices[index];
        let mut end = start;
        end[1] += 0.01;
        package.clearances.push(Clearance {
            name: format!("solid-rail-{index}"),
            start,
            end,
            radius_metres: 0.02,
        });
    }
    let blocked = validate_package(&package);
    assert!(!blocked.valid);
    assert_eq!(blocked.support_groups, clear.support_groups);
    assert_eq!(blocked.clearances.len(), 10);
    assert_eq!(blocked.clearances[..7], clear.clearances);
    assert!(blocked.clearances[7..].iter().all(|route| !route.passed));
    Ok(())
}
