#![allow(clippy::unwrap_used)]

use super::*;
use crate::flight::consented_survey::tests::fly_to_selected_orbital;
use crate::flight::modular::outlook::tests::jump_from_current_mode;
use crate::{FlightInput, FlightView, TargetIdentity};

const ELIGIBLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/glass-meridian-eligible-v17.bin");

fn commissioned() -> World {
    let mut world = World::from_save_bytes(ELIGIBLE).unwrap();
    let terms = world.review_glass_meridian().unwrap();
    world
        .prepare_glass_meridian(&terms)
        .unwrap()
        .publish_with(|_| Ok::<_, ()>(()))
        .unwrap();
    world.request_refuel(world.snapshot().tick).unwrap();
    jump_from_current_mode(&mut world, SystemId::RENAS);
    assert_eq!(world.glass_meridian_clocks().len(), 2);
    world
}

fn fly(world: &mut World, lineage: ClockLineage) -> ClockId {
    let clock = world
        .glass_meridian_clocks()
        .into_iter()
        .find(|c| c.id.lineage == lineage)
        .unwrap();
    fly_to_selected_orbital(world, clock.pose.position, |identity| {
        identity == TargetIdentity::GlassClock(clock.id)
    });
    clock.id
}

fn step(world: &mut World, n: u64) {
    for _ in 0..n {
        world.step(FlightInput::default()).unwrap();
    }
}

#[test]
fn glass_clock_both_orders_require_continuous_front_aim_and_publish_once() {
    let source = commissioned().save_bytes().unwrap();
    for order in [
        [ClockLineage::Clinic, ClockLineage::Freight],
        [ClockLineage::Freight, ClockLineage::Clinic],
    ] {
        let mut world = World::from_save_bytes(&source).unwrap();
        let cash = world.credits_tenths();
        for lineage in order {
            fly(&mut world, lineage);
            step(&mut world, 360);
            assert_eq!(world.glass_clock_elapsed_ticks(), 360);
            world.request_pause(true, world.snapshot().tick).unwrap();
            assert_eq!(world.glass_clock_elapsed_ticks(), 360);
            world.request_pause(false, world.snapshot().tick).unwrap();
            world
                .request_flight_view(FlightView::Rear, world.snapshot().tick)
                .unwrap();
            step(&mut world, 1);
            assert_eq!(world.glass_clock_elapsed_ticks(), 0);
            world
                .request_flight_view(FlightView::Front, world.snapshot().tick)
                .unwrap();
            fly(&mut world, lineage);
            step(&mut world, 719);
            assert!(!world.glass_clock_reading_pending());
            let cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
            assert_eq!(cold.glass_clock_elapsed_ticks(), 0);
            assert!(!cold.glass_clock_read(lineage));
            step(&mut world, 1);
            assert!(world.glass_clock_reading_pending());
            let original = world.save_bytes().unwrap();
            assert!(
                world
                    .publish_glass_clock_reading(|_| Err::<(), _>("disk full".into()))
                    .is_err()
            );
            assert_eq!(world.save_bytes().unwrap(), original);
            assert!(world.glass_clock_reading_pending());
            let (got, bytes) = world
                .publish_glass_clock_reading(|bytes| Ok(bytes.to_vec()))
                .unwrap();
            assert_eq!(got, lineage);
            world = World::from_save_bytes(&bytes).unwrap();
            assert!(world.glass_clock_read(lineage));
            assert!(!world.glass_clock_reading_pending());
        }
        assert_eq!(world.credits_tenths(), cash);
    }
}

#[test]
fn destroyed_unread_clock_has_new_identity_and_preserves_only_the_original_booking() {
    let mut world = commissioned();
    let original = fly(&mut world, ClockLineage::Freight);
    step(&mut world, 90);
    for _ in 0..7 {
        let shot = world
            .request_fire_front_laser(world.snapshot().tick)
            .unwrap();
        assert!(
            matches!(shot.contact, crate::PulseContact::GlassClock { id, .. } if id == original)
        );
        step(&mut world, 32);
    }
    assert!(!world.glass_clock_reading_pending());
    let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert!(!cold.glass_clock_read(original.lineage));
    let replacement = fly(&mut cold, original.lineage);
    assert_eq!(replacement.generation, original.generation + 1);
    assert_eq!(replacement.contents, original.contents);
    assert_eq!(replacement.carrier, original.carrier);
    step(&mut cold, 720);
    let (_, bytes) = cold
        .publish_glass_clock_reading(|bytes| Ok(bytes.to_vec()))
        .unwrap();
    assert!(
        World::from_save_bytes(&bytes)
            .unwrap()
            .glass_clock_read(original.lineage)
    );
}

#[test]
fn earlier_survey_marker_and_venn_clock_keep_distinct_readings_and_hits() {
    use crate::flight::modular::outlook::Sample;
    let mut world = World::from_save_bytes(ELIGIBLE).unwrap();
    world.request_refuel(world.snapshot().tick).unwrap();
    let survey = world
        .review_consented_survey(crate::SurveyAction::Accept)
        .unwrap();
    world
        .publish_consented_survey(survey, |_| Ok::<_, String>(()))
        .unwrap();
    let venn = world.review_glass_meridian().unwrap();
    world
        .prepare_glass_meridian(&venn)
        .unwrap()
        .publish_with(|_| Ok::<_, ()>(()))
        .unwrap();
    jump_from_current_mode(&mut world, SystemId::RENAS);
    let clock = fly(&mut world, ClockLineage::Clinic);
    let ray = Sample::capture(&world).ray().unwrap();
    let (other, sd) = world.nearest_survey_marker(ray, 1500.).unwrap();
    let (_, cd) = world.nearest_glass_clock(ray, 1500.).unwrap();
    assert_eq!(sd, cd);
    assert_eq!(
        world.nearest_orbital_marker(ray, 1500.).unwrap().0,
        TargetIdentity::Survey(other.id)
    );
    step(&mut world, 720);
    assert!(!world.glass_clock_reading_pending());
    assert_eq!(world.survey_readings(), 0);
    for _ in 0..7 {
        let shot = world
            .request_fire_front_laser(world.snapshot().tick)
            .unwrap();
        assert!(matches!(shot.contact,crate::PulseContact::SurveyMarker{id,..} if id==other.id));
        step(&mut world, 32);
    }
    assert_eq!(world.survey_unread_loss(), Some("calibration-a"));
    let mut cold = World::from_save_bytes(&world.save_bytes().unwrap()).unwrap();
    assert_eq!(fly(&mut cold, ClockLineage::Clinic), clock);
    step(&mut cold, 720);
    let (_, bytes) = cold
        .publish_glass_clock_reading(|b| Ok(b.to_vec()))
        .unwrap();
    assert!(
        World::from_save_bytes(&bytes)
            .unwrap()
            .glass_clock_read(ClockLineage::Clinic)
    );
}

mod journey;
