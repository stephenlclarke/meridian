use super::World;
use crate::save::SaveError;

const ELIGIBLE: &[u8] = include_bytes!("../../../tests/fixtures/glass-meridian-eligible-v17.bin");

#[test]
fn glass_meridian_venn_requires_current_terms_and_commits_once_after_publication()
-> Result<(), SaveError> {
    let mut world = World::from_save_bytes(ELIGIBLE)?;
    let before = world.save_bytes()?;
    let terms = world
        .review_glass_meridian()
        .unwrap_or_else(|reason| panic!("{reason}"));
    let mut cold = World::from_save_bytes(&before)?;
    assert!(cold.prepare_glass_meridian(&terms).is_err());
    let refused = world
        .prepare_glass_meridian(&terms)
        .unwrap_or_else(|reason| panic!("{reason}"))
        .publish_with(|_| Err::<(), _>("write failed"));
    assert_eq!(refused, Err("write failed"));
    assert_eq!(world.save_bytes()?, before);
    let bytes = world
        .prepare_glass_meridian(&terms)
        .unwrap_or_else(|reason| panic!("{reason}"))
        .publish_with(|bytes| Ok::<_, SaveError>(bytes.to_vec()))?;
    assert!(world.prepare_glass_meridian(&terms).is_err());
    let mut reopened = World::from_save_bytes(&bytes)?;
    assert!(reopened.review_glass_meridian().is_err());
    assert_eq!(reopened.credits_tenths(), Some(13_639));
    assert_eq!(reopened.glass_meridian, world.glass_meridian);
    // Remove just the commission to compare every unrelated byte with the eligible career.
    reopened.glass_meridian = None;
    // Both careers have now passed through the same number of cold loads.
    assert!(reopened.save_bytes()? == cold.save_bytes()?);
    Ok(())
}

#[test]
fn glass_meridian_replay_rejects_crossed_clock_contents() -> Result<(), SaveError> {
    let mut world = World::from_save_bytes(ELIGIBLE)?;
    let terms = world
        .review_glass_meridian()
        .unwrap_or_else(|reason| panic!("{reason}"));
    world
        .prepare_glass_meridian(&terms)
        .unwrap_or_else(|reason| panic!("{reason}"))
        .publish_with(|_| Ok::<_, SaveError>(()))?;
    let permission = world
        .glass_meridian
        .as_mut()
        .unwrap_or_else(|| panic!("commission missing"));
    std::mem::swap(
        &mut permission.case.clinic_prefix,
        &mut permission.case.freight_prefix,
    );
    assert!(world.save_bytes().is_err());
    Ok(())
}

#[test]
fn venn_and_three_original_services_can_be_accepted_in_either_order() -> Result<(), SaveError> {
    use crate::{FlightReceptionAction, NavigationTradeAction};
    fn accept(world: &mut World) {
        let terms = world
            .review_glass_meridian()
            .unwrap_or_else(|r| panic!("{r}"));
        world
            .prepare_glass_meridian(&terms)
            .unwrap_or_else(|r| panic!("{r}"))
            .publish_with(|_| Ok::<_, ()>(()))
            .unwrap_or_else(|_| panic!("publication"));
    }
    for story_first in [true, false] {
        let mut world = World::from_save_bytes(ELIGIBLE)?;
        let before = world.original_service_occupancy();
        if story_first {
            accept(&mut world);
        }
        let tick = world.snapshot().tick;
        let flight = world
            .review_flight_reception(FlightReceptionAction::Accept, tick)
            .unwrap_or_else(|e| panic!("{e:?}"));
        world
            .prepare_flight_reception(flight, tick)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .commit();
        crate::flight::practice::tests::consent(&mut world);
        let trade = world
            .review_navigation_trade(NavigationTradeAction::Accept, tick)
            .unwrap_or_else(|e| panic!("{e:?}"));
        world
            .prepare_navigation_trade(trade, tick)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .commit();
        if !story_first {
            accept(&mut world);
        }
        let cold = World::from_save_bytes(&world.save_bytes()?)?;
        assert!(cold.glass_meridian_accepted());
        assert_eq!(cold.original_service_occupancy(), (before.0 + 4, 3));
        assert!(!cold.original_service_has_capacity());
    }
    Ok(())
}
