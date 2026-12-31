//! Explicit component scenes; these fixtures are not public/native journey acceptance.
use super::{
    Arc, BeamSource, OriginalStationData, PlayerBeamInput, PlayerTarget, RigidPose, State,
    StationMarkets, SystemId, TickContext, Vec3, add, pose, scale, sub, unit,
};
fn ok<T, E: core::fmt::Debug>(value: Result<T, E>) -> T {
    value.unwrap_or_else(|e| panic!("unexpected refusal: {e:?}"))
}
fn scene() -> (
    State,
    StationMarkets,
    OriginalStationData,
    RigidPose,
    PlayerTarget,
) {
    let data = ok(OriginalStationData::bundled());
    let mut state = State::fresh(12001);
    let mut market = ok(StationMarkets::new_commander(12001));
    let player = pose(Vec3::new(0.0, 0.0, 7000.0), core::f64::consts::PI);
    for tick in 1..=900 {
        (state, market) = ok(state.prepare_step(
            TickContext {
                system: SystemId::AVENOR,
                data: &data,
                player_before: pose(Vec3::new(-600.0, 0.0, 1200.0), 0.0),
                player_after: pose(Vec3::new(-600.0, 0.0, 1200.0), 0.0),
                world_tick: tick,
                protected: false,
                celestial_clear: &|_, _, _| true,
                beam_clear: &|_, _, _| true,
                player_target: None,
            },
            &market,
        ));
    }
    let trader = state.actors[0]
        .as_mut()
        .unwrap_or_else(|| panic!("missing paid trader"));
    trader.position = Vec3::new(5000.0, 0.0, 6000.0);
    let pirate = state.actors[1]
        .as_mut()
        .unwrap_or_else(|| panic!("missing source pirate"));
    pirate.position = Vec3::new(0.0, 0.0, 6000.0);
    let aim = ok(data.player_planar_aimpoint(player, pirate.position))
        .unwrap_or_else(|| panic!("missing native planar surface"));
    let delta = sub(aim, pirate.position);
    pirate.yaw = delta.x.atan2(delta.z);
    pirate.speed = 0.0;
    (
        state,
        market,
        data,
        player,
        PlayerTarget {
            hull: 12002,
            visit: 2,
            physical_tick: 900,
            cargo: true,
        },
    )
}
fn fire(
    state: &mut State,
    data: &OriginalStationData,
    player: RigidPose,
    target: PlayerTarget,
    clear: bool,
) {
    ok(state.fire_npc_beams(
        SystemId::AVENOR,
        data,
        player,
        900,
        &|_, _, _| clear,
        (Some(target), Default::default()),
    ));
}
#[test]
fn npc_player_receipt_has_native_first_contact_facing_and_exact_attacker_resource_debit() {
    let (mut state, market, data, player, target) = scene();
    let before = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    fire(&mut state, &data, player, target, true);
    let hit = state.player_hits[0].clone();
    assert_eq!(hit.attacker, before.id);
    assert_eq!(hit.player_hull, 12002);
    assert_eq!(hit.source_pose, before.pose());
    assert_eq!(hit.player_pose, player);
    assert!(hit.front);
    let after = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    assert_eq!(after.resources.energy, before.resources.energy - 100);
    assert_eq!(after.resources.heat, before.resources.heat + 50);
    assert_eq!(after.resources.cooldown, 18);
    assert_eq!(after.resources.shots, before.resources.shots + 1);
    ok(state.validate(12001, 900, 0, &data, &market));
    let mut w = crate::save::Writer::new();
    state.encode(&mut w);
    let mut r = crate::save::Reader::new(&w.bytes);
    assert_eq!(ok(State::decode(&mut r)), state);
    assert!(r.finished());
    let mut bad = state.clone();
    let mut sibling = hit.clone();
    sibling.attacker =
        super::NpcId::pick(12001, SystemId::AVENOR, 3, &crate::FleetAccess::starting())
            .unwrap_or_else(|| panic!("missing patrol"));
    assert!(sibling.ordered_after(&hit));
    sibling.visit += 1;
    assert!(!sibling.ordered_after(&hit));
    sibling.visit = hit.visit;
    sibling.player_pose.position.x += 1.0;
    assert!(!sibling.ordered_after(&hit));
    let mut later = hit.clone();
    later.world_tick += 1;
    bad.player_hits.push(later);
    assert!(bad.validate_player_hits(901, &data, None).is_err());
    let mut bad = state.clone();
    bad.player_hits
        .get_mut(0)
        .unwrap_or_else(|| panic!("missing hit"))
        .front = false;
    assert!(bad.validate(12001, 900, 0, &data, &market).is_err());
    let mut bad = state.clone();
    let resources = &mut bad.actors[1]
        .as_mut()
        .unwrap_or_else(|| panic!("pirate"))
        .resources;
    resources.energy += 1;
    resources.energy_regen += 1; // aggregate conservation alone would accept this
    assert!(bad.validate(12001, 900, 0, &data, &market).is_err());
}
#[test]
fn patrol_avoids_a_pirate_wreck_even_without_a_pirate_offence() {
    let (mut state, market, data, _, target) = scene();
    let mut lead = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    lead.id = super::NpcId::pick(12001, SystemId::AVENOR, 3, &crate::FleetAccess::starting())
        .unwrap_or_else(|| panic!("lead"));
    lead.yaw = 0.0;
    lead.phase = super::NpcPhase::Hunting;
    state.actors[4] = Some(lead);
    let player = pose(Vec3::new(1000.0, 0.0, 9000.0), core::f64::consts::PI);
    let heading = |mut scene: State, offset| {
        let wreck = scene.actors[1]
            .as_mut()
            .unwrap_or_else(|| panic!("missing pirate"));
        wreck.position.x = offset;
        wreck.phase = super::NpcPhase::Destroyed;
        let (next, _) = ok(scene.prepare_local_step(
            TickContext {
                system: SystemId::AVENOR,
                data: &data,
                player_before: player,
                player_after: player,
                world_tick: 901,
                protected: false,
                celestial_clear: &|_, _, _| true,
                beam_clear: &|_, _, _| true,
                player_target: Some(target),
            },
            &market,
            &crate::FleetAccess::starting,
            true,
            false,
        ));
        next.actors[4]
            .unwrap_or_else(|| panic!("missing patrol"))
            .yaw
    };
    assert!(heading(state.clone(), 1000.0) > 0.0);
    assert!(heading(state, 75.0) < 0.0);
}

#[test]
fn second_baseline_kite_needs_an_offence_even_during_a_raid() {
    let (mut state, _, data, player, target) = scene();
    fire(&mut state, &data, player, target, true);
    assert_eq!(state.player_hits.len(), 1);
    let access = crate::FleetAccess::starting();
    let mut actor = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    actor.born_world_tick = 900;
    actor.id =
        super::NpcId::pick(12001, SystemId::AVENOR, 3, &access).unwrap_or_else(|| panic!("lead"));
    state.actors[4] = Some(actor);
    assert!(state.fleet_valid(&access, |_| false));
    actor.id =
        super::NpcId::pick(12001, SystemId::AVENOR, 4, &access).unwrap_or_else(|| panic!("wing"));
    state.actors[7] = Some(actor);
    assert!(!state.fleet_valid(&access, |_| false));
    assert!(state.fleet_valid(&access, |system| system == SystemId::AVENOR));
}

#[test]
fn empty_player_has_no_cargo_authority_and_backwards_or_blocked_beams_spend_nothing() {
    let (state, _, data, player, target) = scene();
    let mut empty = state.clone();
    fire(
        &mut empty,
        &data,
        player,
        PlayerTarget {
            cargo: false,
            ..target
        },
        true,
    );
    assert!(empty.player_hits.is_empty());
    let mut blocked = state.clone();
    fire(&mut blocked, &data, player, target, false);
    assert_eq!(blocked, state);
    let mut backwards = state.clone();
    backwards.actors[1]
        .as_mut()
        .unwrap_or_else(|| panic!("pirate"))
        .yaw = core::f64::consts::PI;
    let opening = backwards.clone();
    fire(&mut backwards, &data, player, target, true);
    assert_eq!(backwards, opening);
}
#[test]
fn actual_peer_mesh_occludes_and_missing_peer_or_changed_contact_cannot_load() {
    let (mut state, _, data, player, target) = scene();
    state.actors[0]
        .as_mut()
        .unwrap_or_else(|| panic!("trader"))
        .position = Vec3::new(0.0, 0.0, 6500.0);
    // Query the bounded native component boundary directly; this is not a public journey.
    let actor = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    let peer = state.actors[0].unwrap_or_else(|| panic!("trader"));
    let surface = ok(data.player_planar_aimpoint(peer.pose(), actor.position))
        .unwrap_or_else(|| panic!("missing native peer surface"));
    let desired = add(actor.position, scale(actor.pose().orientation.z, 500.0));
    state.actors[0]
        .as_mut()
        .unwrap_or_else(|| panic!("trader"))
        .position = add(peer.position, sub(desired, surface));
    let actor = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    let before = state.clone();
    ok(state.fire_at_player(
        1,
        actor,
        super::player_hits::PlayerEmission {
            data: &data,
            player,
            target,
            world_tick: 900,
            beam_clear: &|_, _, _| true,
        },
    ));
    assert_eq!(state, before);
    state.actors[0]
        .as_mut()
        .unwrap_or_else(|| panic!("trader"))
        .position = Vec3::new(5000.0, 0.0, 6000.0);
    fire(&mut state, &data, player, target, true);
    let hit = state.player_hits[0].clone();
    let mut missing = state.clone();
    missing
        .player_hits
        .get_mut(0)
        .unwrap_or_else(|| panic!("missing hit"))
        .peers[0] = None;
    assert!(missing.validate_player_hits(900, &data, None).is_err());
    let mut bad = state.clone();
    bad.player_hits
        .get_mut(0)
        .unwrap_or_else(|| panic!("missing hit"))
        .point
        .x = hit.point.x + 1.0;
    assert!(bad.validate_player_hits(900, &data, None).is_err());
}
#[test]
fn npc_fire_crosses_compact_count_and_preserves_every_retained_hit() {
    let (mut state, _, data, player, target) = scene();
    fire(&mut state, &data, player, target, true);
    let hit = state.player_hits[0].clone();
    let short = usize::from(u16::MAX);
    for _ in 1..short {
        state.player_hits.push(hit.clone());
    }
    let original = state.clone();
    state.actors[1]
        .as_mut()
        .unwrap_or_else(|| panic!("pirate"))
        .resources
        .cooldown = 0;
    state.actors[1]
        .as_mut()
        .unwrap_or_else(|| panic!("pirate"))
        .resources
        .shots = u32::from(u16::MAX);
    let before = state.actors[1]
        .unwrap_or_else(|| panic!("pirate"))
        .resources;
    fire(&mut state, &data, player, target, true);
    assert_eq!(state.receipt_count(), short + 1);
    assert_eq!(original.player_hits.len(), short);
    let mut fresh = state.player_hits.iter_from(original.player_hits.len());
    assert_eq!(fresh.next(), Some(&state.player_hits[short]));
    assert_eq!(fresh.next(), None);
    assert_eq!(state.player_hits.iter_from(short + 1).next(), None);
    assert!(Arc::ptr_eq(
        &state.player_hits.completed,
        &original.player_hits.completed
    ));
    let after = state.actors[1]
        .unwrap_or_else(|| panic!("pirate"))
        .resources;
    assert_eq!(after.shots, before.shots + 1);
    // Count-codec fixture only. Duplicated geometry is not an accepted career.
    let mut w = crate::save::Writer::new();
    state.encode(&mut w);
    let mut r = crate::save::Reader::new(&w.bytes);
    let restored = ok(State::decode(&mut r));
    assert!(r.finished());
    assert_eq!(restored.player_hits, state.player_hits);
    assert_eq!(restored.actors, state.actors);
    assert!(restored.validate_player_hits(900, &data, None).is_err());
}
#[test]
fn actual_native_player_hit_admits_pirate_retaliation_without_claiming_player_cargo() {
    let (state, _, data, player, target) = scene();
    let pirate = state.actors[1].unwrap_or_else(|| panic!("pirate"));
    let aim = ok(data.player_planar_aimpoint(pirate.pose(), player.position))
        .unwrap_or_else(|| panic!("missing native pirate surface"));
    let direction = unit(sub(aim, player.position)).unwrap_or_else(|| panic!("invalid native aim"));
    let contact = state
        .beam(&data, SystemId::AVENOR, player.position, direction, 6000.0)
        .unwrap_or_else(|| panic!("missing actual pirate surface"));
    assert_eq!(contact.id.serial(), 2);
    let mut state = ok(state.prepare_player_hit(
        &data,
        PlayerBeamInput {
            mounted_pose: None,
            weapon: crate::OrdinaryWeapon::FrontPulseLaser,
            system: SystemId::AVENOR,
            source: BeamSource::Player {
                owner: 12001,
                hull: 12002,
                item: 12005,
                emission: 1,
            },
            origin: player.position,
            direction,
            contact,
            world_tick: 900,
        },
    ));
    fire(
        &mut state,
        &data,
        player,
        PlayerTarget {
            cargo: false,
            ..target
        },
        true,
    );
    assert_eq!(state.player_hits.len(), 1);
    assert_eq!(state.player_hits[0].attacker, contact.id);
}

#[test]
fn a_peregrine_hit_before_medusa_issue_replays_against_the_earlier_player_mesh() {
    let (mut state, market, stock, player, target) = scene();
    fire(&mut state, &stock, player, target, true);
    assert_eq!(state.player_hits.len(), 1);
    let medusa = ok(OriginalStationData::medusa_bundled());
    ok(state.validate_with_hull_change(12001, 900, 0, &medusa, &market, Some(target.visit)));
    assert!(
        state
            .validate_player_hits(900, &medusa, Some(target.visit - 1))
            .is_err()
    );
    let mut wrong = state.clone();
    wrong
        .player_hits
        .get_mut(0)
        .unwrap_or_else(|| panic!("missing hit"))
        .point
        .x += 1.0;
    assert!(
        wrong
            .validate_player_hits(900, &medusa, Some(target.visit))
            .is_err()
    );
}
