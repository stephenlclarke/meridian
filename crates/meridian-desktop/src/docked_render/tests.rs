use super::*;
#[test]
fn code_generated_atlas_matches_existing_glyph_rows() {
    let a = atlas();
    assert_eq!(a.len(), 80 * 56);
    for ch in b'A'..=b'Z' {
        for (y, row) in crate::hud::glyph(char::from(ch)).into_iter().enumerate() {
            for x in 0..5 {
                assert_eq!(
                    a[(usize::from(ch) / 16 * 7 + y) * 80 + usize::from(ch) % 16 * 5 + x],
                    if row & (1 << (4 - x)) != 0 { 255 } else { 0 }
                );
            }
        }
    }
}
#[test]
fn text_shader_validates_and_atlas_coordinates_clip_instead_of_stretching() {
    let module = wgpu::naga::front::wgsl::parse_str(include_str!("text.wgsl"))
        .unwrap_or_else(|e| panic!("{e}"));
    wgpu::naga::valid::Validator::new(
        wgpu::naga::valid::ValidationFlags::all(),
        wgpu::naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{e}"));
    let mut out = Vec::new();
    let canvas = Rect::new(0.0, 0.0, 640.0, 360.0);
    let l = crate::docked_screens::Label {
        text: "A".into(),
        at: [8.0, 8.0],
        clip: Rect::new(10.0, 10.0, 2.0, 3.0),
        scale: 1.0,
        ink: Ink::White,
    };
    label(&mut out, &l, canvas, true).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.len(), 6);
    assert_eq!(out[0].uv, [(5.0 + 2.0) / 80.0, (28.0 + 2.0) / 56.0]);
    assert_eq!(out[0].position, position([10.0, 10.0], [640.0, 360.0]));
}
#[test]
fn lines_and_model_triangles_clip_all_edges_with_finite_preserved_depth() {
    let c = Rect::new(10.0, 20.0, 30.0, 40.0);
    let clipped = clip_segment([-100.0, 40.0], [100.0, 40.0], c)
        .unwrap_or_else(|| panic!("missing clipped line"));
    for (actual, expected) in clipped
        .0
        .into_iter()
        .chain(clipped.1)
        .zip([10.0, 40.0, 40.0, 40.0])
    {
        assert!((actual - expected).abs() < 1e-10);
    }
    assert!(clip_segment([f64::NAN, 0.0], [0.0; 2], c).is_none());
    let v = |x, y, z| ClipVertex {
        p: [x, y, z],
        c: [1.0; 3],
    };
    let mut out = Vec::new();
    triangle(
        &mut out,
        [v(0.0, 0.0, 0.2), v(100.0, 0.0, 0.4), v(20.0, 100.0, 0.8)],
        c,
        [640.0, 360.0],
    );
    assert!(!out.is_empty());
    for v in out {
        let x = (f64::from(v.position[0]) + 1.0) * 320.0;
        let y = (1.0 - f64::from(v.position[1])) * 180.0;
        assert!((10.0 - 0.0001..=40.0001).contains(&x));
        assert!((20.0 - 0.0001..=60.0001).contains(&y));
        assert!((0.2..=0.8).contains(&v.position[2]));
    }
}
#[test]
fn only_actual_matching_approved_model_renders_and_all_three_rotations_preserve_extent() {
    let m = Model::sh025().unwrap_or_else(|e| panic!("{e}"));
    let mut p = ModelPreview {
        object: "SH025".into(),
        geometry_key: SHIP_KEY.into(),
        bounds: Rect::new(20.0, 30.0, 200.0, 100.0),
        orientation: Orientation::default(),
    };
    assert!(m.matches(&p));
    let mut out = Vec::with_capacity(MAX_MODEL_VERTICES);
    for o in [
        Orientation {
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
        },
        Orientation {
            pitch: 1.0,
            roll: 2.0,
            yaw: 3.0,
        },
    ] {
        p.orientation = o;
        append_model(&mut out, &p, &m, Rect::new(0.0, 0.0, 640.0, 360.0))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            out.iter()
                .all(|v| v.position.into_iter().all(f32::is_finite))
        );
        out.clear();
    }
    p.object = "SH026".into();
    assert!(!m.matches(&p));
    p.object = "SH025".into();
    p.geometry_key = "wrong".into();
    assert!(!m.matches(&p));
}
fn context<'a>(
    world: &'a meridian_core::World,
    catalogue: &'a crate::docked_screens::Catalogue,
) -> crate::docked_screens::Context<'a> {
    crate::docked_screens::Context {
        world,
        catalogue,
        stamp: crate::docked_screens::Stamp {
            session: 1,
            revision: 1,
        },
        current_hull: "SH025",
        paused: false,
        current_reach_ly: Some(9.0),
        full_reach_ly: Some(9.0),
        route_targets: &[meridian_core::navigation::SystemId::AVENOR],
        models: &MODELS,
        planet_previews: true,
        navigation_bodies: &[],
        exchanges: &[],
        equipment: None,
        review: None,
        bindings: &[],
    }
}
#[test]
fn all_five_real_screen_projections_are_finite_bounded_and_reuse_render_storage() {
    let world = meridian_core::World::new_commander(95001).unwrap_or_else(|e| panic!("{e}"));
    let before = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    let catalogue = crate::docked_screens::Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let mut ui = crate::docked_screens::DockedScreens::new(
        meridian_core::navigation::SystemId::AVENOR,
        "SH025",
    );
    let model = Model::sh025().unwrap_or_else(|e| panic!("{e}"));
    let mut geometry = Geometry::with_capacity();
    let capacities = [
        geometry.shapes.capacity(),
        geometry.text.capacity(),
        geometry.models.capacity(),
    ];
    for [w, h] in [[640.0, 360.0], [1280.0, 800.0], [1920.0, 1080.0]] {
        for screen in crate::docked_screens::Screen::ALL {
            ui.open(screen);
            let frame = ui.frame(
                &ctx,
                crate::docked_screens::Viewport::new(w, h).unwrap_or_else(|| panic!("viewport")),
            );
            geometry
                .compose(&frame, &model, true, None)
                .unwrap_or_else(|e| panic!("{screen:?}: {e}"));
            assert!(!geometry.text.is_empty());
            assert!(geometry.shapes.iter().chain(&geometry.models).all(|v| {
                v.position
                    .into_iter()
                    .all(|p| p.is_finite() && p.abs() <= 1.00001)
            }));
            assert!(geometry.text.iter().all(|v| {
                v.position
                    .into_iter()
                    .all(|p| p.is_finite() && p.abs() <= 1.00001)
            }));
            assert_eq!(
                capacities,
                [
                    geometry.shapes.capacity(),
                    geometry.text.capacity(),
                    geometry.models.capacity()
                ]
            );
        }
    }
    assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
}
#[test]
fn actual_hover_geometry_and_pointer_coordinates_share_the_same_logical_frame_at_retina_scale() {
    let world = meridian_core::World::new_commander(95002).unwrap_or_else(|e| panic!("{e}"));
    let catalogue = crate::docked_screens::Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let mut ui = crate::docked_screens::DockedScreens::new(
        meridian_core::navigation::SystemId::AVENOR,
        "SH025",
    );
    let view = crate::docked_screens::Viewport::new(640.0, 360.0).unwrap_or_else(|| panic!("view"));
    let frame = ui.frame(&ctx, view);
    let bounds = frame
        .actionable_regions()
        .next()
        .map(|(r, _)| r)
        .unwrap_or_else(|| panic!("action"));
    let point = bounds.centre();
    let ndc = position(point, [640.0, 360.0]);
    let physical = [
        (f64::from(ndc[0]) + 1.0) * 640.0,
        (1.0 - f64::from(ndc[1])) * 360.0,
    ];
    let logical = physical.map(|v| v / 2.0);
    assert!(bounds.contains(logical));
    ui.handle(
        crate::docked_screens::Input::PointerMoved(logical),
        &frame,
        &ctx,
    );
    let painted = ui.frame(&ctx, view);
    assert_eq!(painted.hovered, Some(bounds));
    let mut geometry = Geometry::with_capacity();
    geometry
        .compose(
            &painted,
            &Model::sh025().unwrap_or_else(|e| panic!("{e}")),
            true,
            None,
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        geometry
            .shapes
            .iter()
            .any(|v| v.color == colour(Ink::Yellow, true))
    );
}
#[test]
fn oversized_inputs_refuse_before_buffer_growth_and_unknown_model_draws_no_substitute() {
    let world = meridian_core::World::new_commander(95003).unwrap_or_else(|e| panic!("{e}"));
    let catalogue = crate::docked_screens::Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let ui = crate::docked_screens::DockedScreens::new(
        meridian_core::navigation::SystemId::AVENOR,
        "SH025",
    );
    let mut frame = ui.frame(
        &ctx,
        crate::docked_screens::Viewport::new(640.0, 360.0).unwrap_or_else(|| panic!("view")),
    );
    let model = Model::sh025().unwrap_or_else(|e| panic!("{e}"));
    let mut geometry = Geometry::with_capacity();
    frame.models = vec![ModelPreview {
        object: "SH162".into(),
        geometry_key: SHIP_KEY.into(),
        bounds: Rect::new(20.0, 120.0, 200.0, 100.0),
        orientation: Orientation::default(),
    }];
    geometry
        .compose(&frame, &model, true, None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(geometry.unavailable_models, 1);
    assert!(geometry.models.is_empty());
    let capacity = geometry.text.capacity();
    frame.labels[0].text = "A".repeat(MAX_GLYPHS * 4 + 1);
    assert!(geometry.compose(&frame, &model, true, None).is_err());
    assert_eq!(geometry.text.capacity(), capacity);
}
#[test]
fn current_system_planet_preview_uses_actual_world_recipe_and_never_a_foreign_world_default() {
    let world = meridian_core::World::new_commander(95004).unwrap_or_else(|e| panic!("{e}"));
    let mut adapter = crate::celestial::WorldAdapter::default();
    let actual = world
        .snapshot()
        .navigation
        .unwrap_or_else(|| panic!("nav"))
        .system;
    let scene = adapter
        .preview(world.celestial_snapshot(), actual)
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("actual planet"));
    assert_eq!(scene.planet.as_ref().map(|p| p.id.system), Some(actual));
    assert!(
        adapter
            .preview(
                world.celestial_snapshot(),
                meridian_core::navigation::SystemId::RENAS
            )
            .unwrap_or_else(|e| panic!("{e}"))
            .is_none()
    );
}

#[test]
fn selecting_goshawk_routes_the_original_preview_without_granting_exchange() {
    assert_inspection_preview("Goshawk Explorer", "SH008", "assets/fleet/sh008/visual.bin");
}

#[test]
fn selecting_goshawk_mk2_routes_its_own_original_preview_without_granting_exchange() {
    assert_inspection_preview("Goshawk Mk II", "SH009", "assets/fleet/sh009/visual.bin");
}

#[test]
fn selecting_mk_ii_custom_routes_its_own_preview_without_granting_exchange() {
    assert_inspection_preview(
        "Goshawk Mk II Custom",
        "SH010",
        "assets/fleet/sh010/visual.bin",
    );
}

#[test]
fn showroom_registry_gives_each_native_and_package_hull_one_preview() {
    let mut objects = std::collections::BTreeSet::new();
    let mut keys = std::collections::BTreeSet::new();
    for model in MODELS {
        assert!(objects.insert(model.object), "duplicate {}", model.object);
        assert!(
            keys.insert(model.geometry_key),
            "duplicate {}",
            model.geometry_key
        );
    }
    assert_eq!(
        objects.len(),
        LEGACY_MODELS.len() + crate::authored_hull::STOCK_MODELS.len()
    );
}

#[test]
fn selecting_zebra_routes_its_own_preview_without_granting_exchange() {
    assert_inspection_preview("Zebra", "SH021", "assets/fleet/sh021/visual.bin");
}

#[test]
fn selecting_crow_does_not_select_zebra_or_its_geometry() {
    use crate::docked_screens::{Catalogue, DockedScreens, Input, Key, Outcome, Screen, Viewport};
    let world = meridian_core::World::new_commander(95006).unwrap_or_else(|e| panic!("{e}"));
    let catalogue = Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let mut ui = DockedScreens::new(meridian_core::navigation::SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Search), &frame, &ctx),
        Outcome::Updated
    ));
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Text("Crow Prototype".into()), &frame, &ctx),
        Outcome::Updated
    ));
    assert_eq!(ui.selected_ship(), "SH020");
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Confirm), &frame, &ctx),
        Outcome::Updated
    ));
    let frame = ui.frame(&ctx, viewport);
    assert!(
        frame.models.iter().all(|model| model.object != "SH021"
            && model.geometry_key != "assets/fleet/sh021/visual.bin")
    );
}

#[test]
fn selecting_medusa_routes_the_original_preview_without_granting_exchange() {
    assert_inspection_preview("Medusa", "SH171", "assets/fleet/sh171/visual.bin");
}

fn assert_inspection_preview(name: &str, id: &str, key: &str) {
    assert_original_preview(name, id, key, crate::mule_render::showroom::matches);
}

#[test]
fn selecting_peregrine_mk_i_routes_its_own_preview_without_granting_exchange() {
    assert_goshawk_preview("Peregrine Mk I", "SH022", "assets/fleet/sh022/visual.bin");
}

#[test]
fn selecting_raven_routes_its_own_preview_without_granting_exchange() {
    assert_goshawk_preview("Raven", "SH015", "assets/fleet/sh015/visual.bin");
}

#[test]
fn selecting_peregrine_mk_iii_does_not_select_peregrine_mk_i_or_its_geometry() {
    assert_goshawk_preview("Peregrine Mk III", "SH023", "assets/fleet/sh023/visual.bin");
    use crate::docked_screens::{Catalogue, DockedScreens, Input, Key, Outcome, Screen, Viewport};
    let world = meridian_core::World::new_commander(95006).unwrap_or_else(|e| panic!("{e}"));
    let catalogue = Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let mut ui = DockedScreens::new(meridian_core::navigation::SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    let save = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    for (name, id, key, peer) in [
        (
            "Peregrine Mk I",
            "SH022",
            "assets/fleet/sh022/visual.bin",
            "SH023",
        ),
        (
            "Peregrine Mk III",
            "SH023",
            "assets/fleet/sh023/visual.bin",
            "SH022",
        ),
        (
            "Peregrine Mk I",
            "SH022",
            "assets/fleet/sh022/visual.bin",
            "SH023",
        ),
    ] {
        for action in [
            Input::Key(Key::Search),
            Input::Key(Key::ClearSearch),
            Input::Text(name.into()),
            Input::Key(Key::Confirm),
        ] {
            let frame = ui.frame(&ctx, viewport);
            assert!(matches!(ui.handle(action, &frame, &ctx), Outcome::Updated));
        }
        assert_eq!(ui.selected_ship(), id);
        let frame = ui.frame(&ctx, viewport);
        let [baseline, selected] = frame.models.as_slice() else {
            panic!("expected default Compare");
        };
        assert_eq!(baseline.object, "SH025");
        assert_eq!(selected.object, id);
        assert_eq!(selected.geometry_key, key);
        assert!(crate::mule_render::showroom::matches(selected));
        assert!(frame.models.iter().all(|model| model.object != peer));
        assert!(matches!(
            ui.handle(Input::Key(Key::Exchange), &frame, &ctx),
            Outcome::Refused(_)
        ));
    }
    assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), save);
}

fn assert_goshawk_preview(name: &str, id: &str, key: &str) {
    assert_original_preview(name, id, key, crate::mule_render::showroom::matches);
}

#[test]
fn selecting_stock_sparrowhawk_routes_its_original_preview_without_granting_exchange() {
    assert_original_preview(
        "Sparrowhawk",
        "SH030",
        crate::authored_hull::SPARROWHAWK_GEOMETRY_KEY,
        |model| {
            crate::authored_hull::stock_visual_for(model)
                .unwrap_or_else(|error| panic!("{error}"))
                .is_some()
        },
    );
}

#[test]
fn selecting_stock_kite_routes_its_original_preview_without_granting_exchange() {
    assert_original_preview(
        "Kite Interceptor",
        "SH031",
        crate::authored_hull::KITE_GEOMETRY_KEY,
        |model| {
            crate::authored_hull::stock_visual_for(model)
                .unwrap_or_else(|error| panic!("{error}"))
                .is_some()
        },
    );
}

#[test]
fn selecting_stock_stag_routes_its_original_preview_without_granting_exchange() {
    assert_original_preview(
        "Stag Liner",
        "SH035",
        crate::authored_hull::STAG_GEOMETRY_KEY,
        |model| {
            crate::authored_hull::stock_visual_for(model)
                .unwrap_or_else(|error| panic!("{error}"))
                .is_some()
        },
    );
}

#[test]
fn every_admitted_stock_hull_routes_through_the_station_showroom_without_exchange() {
    for stock in crate::authored_hull::STOCK_MODELS {
        assert_original_preview(
            stock.object,
            stock.object,
            stock.geometry_key,
            crate::authored_hull::stock_matches,
        );
    }
}

fn assert_original_preview(
    name: &str,
    id: &str,
    key: &str,
    matches: impl Fn(&ModelPreview) -> bool,
) {
    use crate::docked_screens::{Catalogue, DockedScreens, Input, Key, Outcome, Screen, Viewport};
    let world = meridian_core::World::new_commander(95006).unwrap_or_else(|e| panic!("{e}"));
    let save = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    let catalogue = Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let mut ui = DockedScreens::new(meridian_core::navigation::SystemId::AVENOR, "SH025");
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    ui.open(Screen::Showroom);
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Search), &frame, &ctx),
        Outcome::Updated
    ));
    assert!(ui.search_active());
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Text(name.into()), &frame, &ctx),
        Outcome::Updated
    ));
    assert_eq!(ui.selected_ship(), id);
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Confirm), &frame, &ctx),
        Outcome::Updated
    ));
    assert!(!ui.search_active());
    assert!(!ui.details_open());

    // Compare starts enabled. Search changes the selected ship, not the current-hull baseline.
    let comparison = ui.frame(&ctx, viewport);
    let [baseline, selected] = comparison.models.as_slice() else {
        panic!("expected exactly two previews in default Compare");
    };
    let current_model = Model::sh025().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(baseline.object, "SH025");
    assert_eq!(baseline.geometry_key, SHIP_KEY);
    assert!(current_model.matches(baseline));
    assert_eq!(selected.object, id);
    assert_eq!(selected.geometry_key, key);
    assert!(matches(selected));
    assert!(baseline.bounds.x + baseline.bounds.width <= selected.bounds.x);
    let mut geometry = Geometry::with_capacity();
    geometry
        .compose(&comparison, &current_model, true, None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(geometry.unavailable_models, 0);
    assert!(
        !geometry.models.is_empty(),
        "SH025 baseline was not composed"
    );

    assert!(matches!(
        ui.handle(Input::Key(Key::Compare), &comparison, &ctx),
        Outcome::Updated
    ));
    let frame = ui.frame(&ctx, viewport);
    let [solo] = frame.models.as_slice() else {
        panic!("expected exactly one preview with Compare off");
    };
    assert_eq!(solo.object, selected.object);
    assert_eq!(solo.geometry_key, selected.geometry_key);
    assert!(matches(solo));
    if id == "SH171" {
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "Inspection only. Flight unavailable.")
        );
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "PLUGH fabrication is unavailable.")
        );
        assert!(
            !frame
                .labels
                .iter()
                .any(|label| label.text.contains("Authored flyable hull"))
        );
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "Empty stock dry mass: 40712 kg")
        );
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text == "Stock figures exclude paid upgrades.")
        );
    }
    assert!(solo.bounds.width > selected.bounds.width);
    assert!(
        frame
            .labels
            .iter()
            .any(|label| label.text.contains("Exchange unavailable"))
    );
    geometry
        .compose(&frame, &current_model, true, None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(geometry.unavailable_models, 0);
    assert!(
        geometry.models.is_empty(),
        "{id} entered the legacy hull path"
    );

    let outcome = ui.handle(Input::Key(Key::Exchange), &frame, &ctx);
    assert!(matches!(
        outcome,
        Outcome::Refused(reason) if reason == "No admitted ship exchange offer for this hull"
    ));
    assert_eq!(ui.selected_ship(), id);
    assert_eq!(ui.frame(&ctx, viewport), frame);
    assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), save);
}

#[test]
fn selecting_mole_miner_routes_its_original_preview_without_granting_exchange() {
    assert_goshawk_preview("Mole Miner", "SH016", "assets/fleet/sh016/visual.bin");
}

#[test]
fn mole_prospector_selection_does_not_fall_back_to_mole_miner() {
    use crate::docked_screens::{Catalogue, DockedScreens, Input, Key, Outcome, Screen, Viewport};
    let world = meridian_core::World::new_commander(95016).unwrap_or_else(|e| panic!("{e}"));
    let before = world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    let catalogue = Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let mut ui = DockedScreens::new(meridian_core::navigation::SystemId::AVENOR, "SH025");
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let assert_prospector = |frame: &crate::docked_screens::Frame, compare: bool| {
        assert!(frame.models.iter().all(|model| model.object != "SH016"
            && model.geometry_key != "assets/fleet/sh016/visual.bin"));
        let selected = frame.models.iter().find(|model| model.object == "SH017");
        if MODELS.iter().any(|model| model.object == "SH017") {
            let selected =
                selected.unwrap_or_else(|| panic!("registered SH017 must have its own model"));
            assert_eq!(selected.geometry_key, "assets/fleet/sh017/visual.bin");
            assert!(crate::mule_render::showroom::matches(selected));
            assert_eq!(frame.models.len(), if compare { 2 } else { 1 });
        } else {
            assert!(selected.is_none());
            assert_eq!(frame.models.len(), if compare { 1 } else { 0 });
            assert!(
                frame
                    .labels
                    .iter()
                    .any(|label| label.text.contains("SH017: preview unavailable"))
            );
        }
        if compare {
            assert_eq!(frame.models[0].object, "SH025");
        }
    };
    ui.open(Screen::Showroom);
    for (query, id) in [("Mole Miner", "SH016"), ("Mole Prospector", "SH017")] {
        for input in [
            Input::Key(Key::Search),
            Input::Key(Key::ClearSearch),
            Input::Text(query.into()),
            Input::Key(Key::Confirm),
        ] {
            let frame = ui.frame(&ctx, viewport);
            assert!(matches!(ui.handle(input, &frame, &ctx), Outcome::Updated));
        }
        assert_eq!(ui.selected_ship(), id);
        let frame = ui.frame(&ctx, viewport);
        if id == "SH016" {
            assert!(
                frame.models.iter().any(|model| model.object == id
                    && model.geometry_key == "assets/fleet/sh016/visual.bin")
            );
        } else {
            assert_prospector(&frame, true);
        }
    }
    let comparison = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Compare), &comparison, &ctx),
        Outcome::Updated
    ));
    let solo = ui.frame(&ctx, viewport);
    assert_prospector(&solo, false);
    assert!(matches!(
        ui.handle(Input::Key(Key::Exchange), &solo, &ctx),
        Outcome::Refused(_)
    ));
    assert_eq!(world.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
}

#[test]
fn selecting_mole_prospector_routes_its_own_preview_without_granting_exchange() {
    assert_goshawk_preview("Mole Prospector", "SH017", "assets/fleet/sh017/visual.bin");
}

#[test]
fn selecting_mole_miner_does_not_select_prospector_or_its_geometry() {
    use crate::docked_screens::{Catalogue, DockedScreens, Input, Key, Outcome, Screen, Viewport};
    let world = meridian_core::World::new_commander(95006).unwrap_or_else(|e| panic!("{e}"));
    let catalogue = Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"));
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let mut ui = DockedScreens::new(meridian_core::navigation::SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Search), &frame, &ctx),
        Outcome::Updated
    ));
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Text("Mole Miner".into()), &frame, &ctx),
        Outcome::Updated
    ));
    assert_eq!(ui.selected_ship(), "SH016");
    let frame = ui.frame(&ctx, viewport);
    assert!(matches!(
        ui.handle(Input::Key(Key::Confirm), &frame, &ctx),
        Outcome::Updated
    ));
    let frame = ui.frame(&ctx, viewport);
    assert!(
        frame.models.iter().all(|model| model.object != "SH017"
            && model.geometry_key != "assets/fleet/sh017/visual.bin")
    );
}

#[test]
fn selecting_sable_liner_routes_its_original_solo_and_compare_without_exchange() {
    assert_goshawk_preview("Sable Liner", "SH012", "assets/fleet/sh012/visual.bin");
}

#[test]
fn selecting_gazelle_routes_its_own_preview_without_granting_exchange() {
    assert_goshawk_preview("Gazelle Explorer", "SH019", "assets/fleet/sh019/visual.bin");
}
