//! Resolve the installed laser and body-space direction of each supported mount.
use super::{FlightView, FrontLaserSnapshot, OrdinaryWeapon, World};
use crate::docking::{Basis3, RigidPose, Vec3};

pub(super) const INTEGRAL: [FlightView; 3] =
    [FlightView::Left, FlightView::Right, FlightView::Rear];

impl FlightView {
    pub(super) fn integral_tag(self, base: u8) -> u8 {
        match self {
            Self::Left => base,
            Self::Right => base + 1,
            Self::Rear => base + 2,
            Self::Front => u8::MAX,
        }
    }
    pub(crate) fn laser_ray(self, body: RigidPose) -> RigidPose {
        let neg = |v: Vec3| Vec3::new(-v.x, -v.y, -v.z);
        let b = body.orientation;
        let (x, z) = match self {
            Self::Front => (b.x, b.z),
            Self::Left => (b.z, neg(b.x)),
            Self::Right => (neg(b.z), b.x),
            Self::Rear => (neg(b.x), neg(b.z)),
        };
        RigidPose {
            position: body.position,
            orientation: Basis3 { x, y: b.y, z },
        }
    }
}
impl World {
    pub fn selected_laser_view(&self) -> FlightView {
        if self.xyzzy_medusa_active() {
            self.flight_view()
        } else {
            FlightView::Front
        }
    }
    pub(super) fn selected_fit(&self) -> Option<(u64, OrdinaryWeapon)> {
        weapon_fit(self.fitted_laser_item(self.selected_laser_view())?)
    }
    pub fn selected_laser_snapshot(&self) -> Option<FrontLaserSnapshot> {
        self.laser_mount_snapshot(self.selected_laser_view())
    }
    pub fn laser_mount_snapshot(&self, facing: FlightView) -> Option<FrontLaserSnapshot> {
        let (fitted_item_id, weapon) = weapon_fit(self.fitted_laser_item(facing)?)?;
        Some(FrontLaserSnapshot {
            fitted_item_id,
            weapon,
            damage_hundredths: weapon.damage_hundredths(),
            range: 6000,
            cooldown_ticks_per_shot: weapon.cooldown_ticks(),
        })
    }
    pub(super) fn laser_fit_at_tick(
        &self,
        facing: FlightView,
        tick: u64,
        emission: u64,
    ) -> Option<(u64, OrdinaryWeapon)> {
        weapon_fit(self.historical_laser_at_tick(facing, tick, emission)?)
    }
    pub(super) fn laser_weapon_at_tick(
        &self,
        item: u64,
        tick: u64,
        emission: u64,
    ) -> Option<OrdinaryWeapon> {
        OrdinaryWeapon::from_module(
            self.historical_fitted_laser_item(item, tick, emission)?
                .kind,
        )
    }
}

fn weapon_fit(item: super::modular::OwnedModule) -> Option<(u64, OrdinaryWeapon)> {
    Some((item.id, OrdinaryWeapon::from_module(item.kind)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::practice::tests::{launch, step};
    use crate::{FireError, FlightInput, ModuleAction, XyzzyAction};
    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|e| panic!("{e:?}"))
    }
    fn issue(w: &mut World) {
        let tick = w.snapshot().tick;
        let review = ok(w.review_xyzzy(XyzzyAction::ActivateMedusa, tick));
        ok(w.prepare_xyzzy(review, tick)).commit();
    }
    fn cold(w: &World) -> World {
        ok(World::from_save_bytes(&ok(w.save_bytes())))
    }
    fn select(w: &mut World, view: FlightView) {
        ok(w.request_flight_view(view, w.snapshot().tick));
    }
    #[test]
    fn sh171_lasers_four_owned_emissions_follow_the_current_body_axes_after_continue() {
        let mut w = ok(World::new_commander(31811));
        issue(&mut w);
        let first = w.xyzzy_medusa_issue();
        let ids = INTEGRAL.map(|f| w.laser_mount_snapshot(f).map(|s| s.fitted_item_id));
        issue(&mut w);
        let mut w = cold(&w);
        assert_eq!(w.xyzzy_medusa_issue(), first);
        assert_eq!(
            INTEGRAL.map(|f| w.laser_mount_snapshot(f).map(|s| s.fitted_item_id)),
            ids
        );
        launch(&mut w);
        let mut fired = std::collections::BTreeSet::new();
        for f in [
            FlightView::Rear,
            FlightView::Left,
            FlightView::Right,
            FlightView::Front,
        ] {
            select(&mut w, f);
            let body = super::super::flight_pose(w.state.position, w.state.orientation)
                .unwrap_or_else(|| panic!("missing body"));
            let expected = match f {
                FlightView::Left => Vec3::new(
                    -body.orientation.x.x,
                    -body.orientation.x.y,
                    -body.orientation.x.z,
                ),
                FlightView::Right => body.orientation.x,
                FlightView::Rear => Vec3::new(
                    -body.orientation.z.x,
                    -body.orientation.z.y,
                    -body.orientation.z.z,
                ),
                FlightView::Front => body.orientation.z,
            };
            let fit = w
                .selected_laser_snapshot()
                .unwrap_or_else(|| panic!("missing selected fit"));
            let before = w
                .flight_resources_snapshot()
                .unwrap_or_else(|| panic!("missing bus"));
            let shot = ok(w.request_fire_selected_laser(w.snapshot().tick));
            assert_eq!(fit.weapon, OrdinaryWeapon::FrontNavalLaser);
            assert_eq!(
                (shot.origin, shot.direction, shot.fitted_item_id),
                (body.position, expected, fit.fitted_item_id)
            );
            assert!(fired.insert(shot.fitted_item_id));
            let after = w
                .flight_resources_snapshot()
                .unwrap_or_else(|| panic!("missing bus"));
            assert!(
                after.energy_hundredths < before.energy_hundredths
                    && after.heat_fifths > before.heat_fifths
            );
            assert_eq!(after.cooldown_ticks, fit.cooldown_ticks_per_shot);
            let mut restored = cold(&w);
            assert_eq!(restored.flight_resources_snapshot(), Some(after));
            assert_eq!(restored.selected_laser_snapshot(), Some(fit));
            select(
                &mut restored,
                if f == FlightView::Rear {
                    FlightView::Left
                } else {
                    FlightView::Rear
                },
            );
            assert_eq!(
                restored.request_fire_selected_laser(restored.snapshot().tick),
                Err(FireError::CoolingDown)
            );
            w = restored;
            step(&mut w, after.cooldown_ticks);
        }
        assert_eq!(fired.len(), 4);
    }
    fn outfit(w: &mut World, action: ModuleAction) -> u64 {
        let tick = w.snapshot().tick;
        let review = ok(w.review_module(action, tick));
        ok(w.prepare_module(review, tick)).commit()
    }

    #[test]
    fn sh171_lasers_mixed_station_fits_fire_their_own_class_and_replay_after_refit() {
        use crate::flight::missiles::tests::dock;
        use crate::{ModuleKind, PulseContact};
        use FlightView::{Front, Left, Rear, Right};
        use OrdinaryWeapon::{FrontBeamLaser, FrontMiningLaser, FrontNavalLaser, FrontPulseLaser};

        let mut w = ok(World::new_commander(31814));
        issue(&mut w);
        let naval = [Front, Left, Right, Rear].map(|v| {
            w.laser_mount_snapshot(v)
                .unwrap_or_else(|| panic!("issued laser"))
                .fitted_item_id
        });
        let selections = [
            (Left, ModuleKind::BeamLaser),
            (Right, ModuleKind::PulseLaser),
            (Rear, ModuleKind::MiningLaser),
        ];
        let [beam, pulse, mining] = selections
            .map(|(facing, kind)| outfit(&mut w, ModuleAction::PurchaseLaser { kind, facing }));
        assert_eq!(
            w.credits_tenths(),
            Some(10_000_000 - 47_000 - 14_500 - 33_000)
        );
        let mixed = [
            (Rear, mining, FrontMiningLaser),
            (Right, pulse, FrontPulseLaser),
            (Left, beam, FrontBeamLaser),
            (Front, naval[0], FrontNavalLaser),
        ];
        let mut w = cold(&w);
        launch(&mut w);
        for (facing, id, class) in mixed {
            select(&mut w, facing);
            let fit = w
                .selected_laser_snapshot()
                .unwrap_or_else(|| panic!("fitted laser"));
            assert_eq!(
                (fit.fitted_item_id, fit.weapon, fit.damage_hundredths),
                (id, class, class.damage_hundredths())
            );
            let shot = ok(w.request_fire_selected_laser(w.snapshot().tick));
            assert_eq!(shot.fitted_item_id, id);
            if let PulseContact::StationBlocked { .. } = shot.contact {
                let hit = w
                    .combat_snapshot()
                    .and_then(|s| s.last_ordinary_impact)
                    .unwrap_or_else(|| panic!("ordinary station hit"));
                assert_eq!((hit.item, hit.weapon), (id, class));
            }
            w = cold(&w);
            assert_eq!(w.selected_laser_snapshot(), Some(fit));
            assert_eq!(
                w.flight_resources_snapshot()
                    .unwrap_or_else(|| panic!("resources"))
                    .cooldown_ticks,
                class.cooldown_ticks()
            );
            step(&mut w, class.cooldown_ticks());
        }
        dock(&mut w);
        // The same Beam item can leave port, replace the aft Mining laser, then
        // return to port. Its past shots must still replay from the original mount.
        outfit(&mut w, ModuleAction::Store { item: beam });
        outfit(
            &mut w,
            ModuleAction::InstallLaser {
                item: beam,
                replacing: Some(mining),
                facing: Rear,
            },
        );
        let mut w = cold(&w);
        launch(&mut w);
        select(&mut w, Left);
        assert!(w.selected_laser_snapshot().is_none());
        let before = ok(w.save_bytes());
        assert_eq!(
            w.request_fire_selected_laser(w.snapshot().tick),
            Err(FireError::NoFittedFrontLaser)
        );
        assert_eq!(ok(w.save_bytes()), before);
        select(&mut w, Rear);
        assert_eq!(
            ok(w.request_fire_selected_laser(w.snapshot().tick)).fitted_item_id,
            beam
        );
        w = cold(&w);
        assert_eq!(
            w.selected_laser_snapshot().map(|fit| fit.weapon),
            Some(FrontBeamLaser)
        );
        dock(&mut w);
        outfit(&mut w, ModuleAction::Store { item: beam });
        outfit(
            &mut w,
            ModuleAction::InstallLaser {
                item: beam,
                replacing: None,
                facing: Left,
            },
        );
        outfit(
            &mut w,
            ModuleAction::InstallLaser {
                item: naval[3],
                replacing: None,
                facing: Rear,
            },
        );
        let w = cold(&w);
        for (facing, id) in [
            (Left, beam),
            (Right, pulse),
            (Rear, naval[3]),
            (Front, naval[0]),
        ] {
            assert_eq!(
                w.laser_mount_snapshot(facing)
                    .unwrap_or_else(|| panic!("restored fit"))
                    .fitted_item_id,
                id
            );
        }
    }

    #[test]
    fn sh171_lasers_keep_the_front_item_removable_and_leave_other_ships_unchanged() {
        let mut w = ok(World::new_commander(31812));
        launch(&mut w);
        select(&mut w, FlightView::Right);
        assert_eq!(w.selected_laser_view(), FlightView::Front);
        assert_eq!(w.selected_laser_snapshot(), w.front_laser_snapshot());
        assert!(
            INTEGRAL
                .iter()
                .all(|v| w.laser_mount_snapshot(*v).is_none())
        );
        let preview = ok(World::new_medusa_preview());
        assert!(preview.selected_laser_snapshot().is_none());
        let mut w = ok(World::new_commander(31813));
        issue(&mut w);
        let front = w
            .front_laser_snapshot()
            .unwrap_or_else(|| panic!("no front laser"));
        let tick = w.snapshot().tick;
        let review = ok(w.review_module(
            ModuleAction::Store {
                item: front.fitted_item_id,
            },
            tick,
        ));
        ok(w.prepare_module(review, tick)).commit();
        let mut w = cold(&w);
        launch(&mut w);
        assert!(w.selected_laser_snapshot().is_none());
        assert_eq!(
            w.request_fire_selected_laser(w.snapshot().tick),
            Err(FireError::NoFittedFrontLaser)
        );
        select(&mut w, FlightView::Left);
        assert!(w.request_fire_front_laser(w.snapshot().tick).is_err());
        let shot = ok(w.request_fire_selected_laser(w.snapshot().tick));
        assert_ne!(shot.fitted_item_id, front.fitted_item_id);
        ok(w.step(FlightInput::default()));
        assert_eq!(
            cold(&w).selected_laser_snapshot(),
            w.selected_laser_snapshot()
        );
    }
    #[test]
    fn sh171_lasers_all_side_mounts_hit_the_pinned_station_trim_after_public_steering() {
        use crate::PulseContact;
        use crate::flight::missiles::tests::{fly_axis, stop};
        use crate::flight::practice::tests::aim_at;

        let mut world = ok(World::new_commander(31831));
        issue(&mut world);
        launch(&mut world);
        stop(&mut world);
        // Original station trim faces 482/483 span this strip in front of the port.
        fly_axis(&mut world, 0, (68.12 + 70.12) / 2.0, 0.25);
        for (facing, forward_x, forward_z) in [
            (FlightView::Left, -10_000.0, 0.0),
            (FlightView::Right, 10_000.0, 0.0),
            (FlightView::Rear, 0.0, 10_000.0),
        ] {
            let [x, y, z] = world.snapshot().position.map(f64::from);
            aim_at(&mut world, Vec3::new(x + forward_x, y, z + forward_z));
            select(&mut world, facing);
            let body = world.snapshot();
            let firing_pose = super::super::flight_pose(body.position, body.orientation)
                .unwrap_or_else(|| panic!("valid flight pose"));
            let ray = facing.laser_ray(firing_pose);
            let distance = (136.32 - ray.position.z) / ray.orientation.z.z;
            let point = ray.position.add(ray.orientation.z.scale(distance));
            assert!(distance > 0.0 && distance < crate::PULSE_RANGE);
            assert!((68.12..70.12).contains(&point.x) && point.y.abs() < 48.384);

            let fit = world
                .selected_laser_snapshot()
                .unwrap_or_else(|| panic!("issued mount"));
            let shot = ok(world.request_fire_selected_laser(body.tick));
            assert!(matches!(shot.contact, PulseContact::StationBlocked { .. }));
            assert_eq!(shot.fitted_item_id, fit.fitted_item_id);
            assert!((shot.end.z - 136.32).abs() < 1e-6);
            assert_eq!(world.snapshot().orientation, body.orientation);
            let impact = world
                .combat_snapshot()
                .and_then(|state| state.last_ordinary_impact)
                .unwrap_or_else(|| panic!("ordinary station impact"));
            assert_eq!((impact.item, impact.point), (fit.fitted_item_id, shot.end));

            world = cold(&world);
            assert_eq!(world.selected_laser_snapshot(), Some(fit));
            assert_eq!(
                world
                    .combat_snapshot()
                    .and_then(|state| state.last_ordinary_impact),
                Some(impact)
            );
            step(&mut world, fit.cooldown_ticks_per_shot);
        }
    }

    #[test]
    fn sh171_lasers_rear_mount_hits_the_original_practice_beacon_in_clear_sight() {
        use crate::PulseContact;
        use crate::flight::missiles::tests::stop;
        use crate::flight::practice::tests::{aim_at, consent};

        let mut world = ok(World::new_commander(31833));
        issue(&mut world);
        consent(&mut world);
        launch(&mut world);
        stop(&mut world);
        let target = world
            .practice_snapshot()
            .and_then(|state| state.beacons)
            .unwrap_or_else(|| panic!("three genuine practice beacons"))[1];
        let [x, y, z] = world.snapshot().position.map(f64::from);
        aim_at(
            &mut world,
            Vec3::new(
                2.0 * x - target.pose.position.x,
                y,
                2.0 * z - target.pose.position.z,
            ),
        );
        select(&mut world, FlightView::Rear);
        let fit = world
            .selected_laser_snapshot()
            .unwrap_or_else(|| panic!("issued rear laser"));
        let shot = ok(world.request_fire_selected_laser(world.snapshot().tick));
        assert!(
            matches!(shot.contact, PulseContact::PracticeBeacon { id, first_hit: true, .. }
            if id == target.id)
        );
        assert_eq!(shot.fitted_item_id, fit.fitted_item_id);

        select(&mut world, FlightView::Front);
        let restored = cold(&world);
        let practice = restored
            .practice_snapshot()
            .unwrap_or_else(|| panic!("continued practice"));
        assert_eq!(practice.first_hits, 1);
        assert_eq!(restored.laser_mount_snapshot(FlightView::Rear), Some(fit));

        let mut world = restored;
        crate::flight::missiles::tests::dock(&mut world);
        let tick = world.snapshot().tick;
        let closure = ok(world.review_practice_closure(tick));
        ok(world.prepare_practice_closure(closure, tick)).commit();
        let closed = world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("closed practice"));
        assert_eq!(closed.attempts.len(), 1);
        assert_eq!(closed.attempts[0].first_hits, 1);
        assert_eq!(
            closed.attempts[0].outcome,
            Some(crate::PracticeOutcome::Abandoned)
        );

        consent(&mut world);
        let retried = world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("retried practice"));
        assert_eq!(retried.attempts.len(), 2);
        assert_eq!(retried.attempts[0], closed.attempts[0]);
        let continued = cold(&world);
        assert_eq!(continued.practice_ledger_snapshot(), Some(retried));
        assert_eq!(continued.practice_snapshot(), world.practice_snapshot());
    }

    #[test]
    fn sh171_lasers_rear_ray_hits_station_wall_before_the_original_practice_beacon() {
        use crate::PulseContact;
        use crate::flight::missiles::tests::{fly_axis, stop};
        use crate::flight::practice::tests::{aim_at, consent};

        let mut world = ok(World::new_commander(31832));
        issue(&mut world);
        consent(&mut world);
        launch(&mut world);
        stop(&mut world);
        let target = world
            .practice_snapshot()
            .and_then(|state| state.beacons)
            .unwrap_or_else(|| panic!("three genuine practice beacons"))[2];
        fly_axis(&mut world, 0, 1000.0, 4.0);
        fly_axis(&mut world, 2, -1000.0, 4.0);
        // Original back wall faces 384/387 share the edge used to aim for its middle.
        let wall = Vec3::new((105.632 + 96.8) / 2.0, 0.0, (-112.0 - 76.16) / 2.0);
        let z = f64::from(world.snapshot().position[2]);
        let x = wall.x
            + (target.pose.position.x - wall.x) * (z - wall.z) / (target.pose.position.z - wall.z);
        fly_axis(&mut world, 0, x, 0.25);
        let [x, y, z] = world.snapshot().position.map(f64::from);
        aim_at(
            &mut world,
            Vec3::new(
                2.0 * x - target.pose.position.x,
                y,
                2.0 * z - target.pose.position.z,
            ),
        );
        select(&mut world, FlightView::Rear);
        let state = world.snapshot();
        let body = super::super::flight_pose(state.position, state.orientation)
            .unwrap_or_else(|| panic!("valid flight pose"));
        let ray = FlightView::Rear.laser_ray(body);
        let d = ray.orientation.z;
        let wall_distance = -(35.84 * (ray.position.x - 105.632)
            + 8.832 * (ray.position.z + 112.0))
            / (35.84 * d.x + 8.832 * d.z);
        let beacon_distance = (target.pose.position.z - ray.position.z) / d.z;
        let wall_z = ray.position.z + wall_distance * d.z;
        assert!(wall_distance > 0.0 && (-112.0..-76.16).contains(&wall_z));
        assert!(wall_distance < beacon_distance && beacon_distance < crate::PULSE_RANGE);
        assert!(
            (ray.position.x + beacon_distance * d.x - target.pose.position.x).abs()
                < crate::PRACTICE_HALF_SIDE
        );
        assert!(
            (ray.position.y + beacon_distance * d.y - target.pose.position.y).abs()
                < crate::PRACTICE_HALF_SIDE
        );

        let shot = ok(world.request_fire_selected_laser(state.tick));
        let PulseContact::StationBlocked { distance } = shot.contact else {
            panic!("pinned back wall refused the rear ray: {:?}", shot.contact);
        };
        assert!(
            (distance - wall_distance).abs() < 1e-5,
            "actual contact distance {distance} differs from the source wall intersection {wall_distance}"
        );
        let expected = ray.position.add(d.scale(wall_distance));
        assert!(shot.end.subtract(expected).length() < 1e-5);
        let impact = world
            .combat_snapshot()
            .and_then(|state| state.last_ordinary_impact)
            .unwrap_or_else(|| panic!("station impact"));
        assert_eq!((impact.item, impact.point), (shot.fitted_item_id, shot.end));

        let restored = cold(&world);
        let practice = restored
            .practice_snapshot()
            .unwrap_or_else(|| panic!("continued practice"));
        assert_eq!(practice.status, crate::PracticeStatus::Failed);
        assert_eq!(practice.first_hits, 0);
        assert_eq!(
            restored.practice.and_then(|record| record.ordinary_hit),
            Some(impact)
        );
        assert_eq!(restored.selected_laser_view(), FlightView::Rear);
    }

    #[test]
    fn sh171_right_laser_reaches_the_actual_attacker_and_preserves_cargo_after_continue() {
        use crate::PulseContact;
        use crate::flight::missiles::tests::{fly_axis, stop};
        use crate::station_services::{Command, CommodityId};

        let mut world = ok(World::new_commander(12001));
        issue(&mut world);
        let tick = world.snapshot().tick;
        ok(world.request_station_service(Command::BuyFood, tick));
        launch(&mut world);
        stop(&mut world);
        fly_axis(&mut world, 0, -600.0, 10.0);
        let attacker = (0..24_000)
            .find_map(|_| {
                ok(world.step(FlightInput::default()));
                let hit = world.traffic_snapshot()?.last_player_hit?;
                (hit.world_tick == world.snapshot().tick).then_some(hit.attacker)
            })
            .unwrap_or_else(|| panic!("the ordinary trader route did not produce an attacker"));
        select(&mut world, FlightView::Right);
        let fit = world
            .selected_laser_snapshot()
            .unwrap_or_else(|| panic!("issued right laser"));
        let credits = world.credits_tenths();
        let food = world.commodity_quantity(CommodityId::Food);
        let actor = |w: &World| {
            w.traffic_snapshot()
                .and_then(|traffic| {
                    traffic
                        .actors
                        .into_iter()
                        .find(|actor| actor.id == attacker)
                })
                .unwrap_or_else(|| panic!("actual attacker left before contact"))
        };
        let shield = |actor: &crate::traffic::NpcSnapshot| {
            u32::from(actor.front_shield_hundredths) + u32::from(actor.rear_shield_hundredths)
        };

        for _ in 0..1_200 {
            let target = actor(&world);
            let snapshot = world.snapshot();
            let body = super::super::flight_pose(snapshot.position, snapshot.orientation)
                .unwrap_or_else(|| panic!("valid flight pose"));
            let ray = FlightView::Right.laser_ray(body);
            if matches!(
                world.pulse_scene_facing(ray, FlightView::Right),
                Ok((_, PulseContact::Npc { id, .. }, _)) if id == attacker
            ) {
                let shot = ok(world.request_fire_selected_laser(snapshot.tick));
                assert!(matches!(shot.contact, PulseContact::Npc { id, .. } if id == attacker));
                assert_eq!(shot.fitted_item_id, fit.fitted_item_id);
                let after = actor(&world);
                assert!(shield(&after) < shield(&target));
                assert!(after.energy_hundredths > 0);

                let restored = cold(&world);
                assert_eq!(restored.laser_mount_snapshot(FlightView::Right), Some(fit));
                assert_eq!(shield(&actor(&restored)), shield(&after));
                assert_eq!(actor(&restored).energy_hundredths, after.energy_hundredths);
                world.damage.write_legacy_right_naval_tag_for_test();
                let recovered = ok(World::from_save_bytes(&ok(world.unchecked_test_save())));
                assert_eq!(ok(recovered.save_bytes()), ok(restored.save_bytes()));
                for candidate in [&world, &restored, &recovered] {
                    assert_eq!(candidate.credits_tenths(), credits);
                    assert_eq!(candidate.commodity_quantity(CommodityId::Food), food);
                }
                return;
            }
            let station = world
                .station_data
                .as_ref()
                .unwrap_or_else(|| panic!("station geometry"));
            let aim = ok(station
                .npc_geometry()
                .player_planar_aimpoint(target.pose, body.position))
            .unwrap_or_else(|| panic!("actual attacker has no visible source surface"));
            let desired = (aim.x - body.position.x).atan2(aim.z - body.position.z)
                - core::f64::consts::FRAC_PI_2;
            let current = body.orientation.z.x.atan2(body.orientation.z.z);
            let error = (desired - current).sin().atan2((desired - current).cos());
            ok(world.step(FlightInput {
                yaw: (error / (0.65 / 60.0)).clamp(-1.0, 1.0) as f32,
                ..FlightInput::default()
            }));
        }
        panic!("right laser never reached the actual attacker's source surface");
    }
}
