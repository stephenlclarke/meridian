use super::*;
use meridian_core::{
    World,
    navigation::{OriginalNavigation, SystemId},
    station_services::CommodityId,
};

fn catalogue() -> Catalogue {
    Catalogue::bundled().unwrap_or_else(|e| panic!("{e}"))
}
fn world() -> World {
    World::new_commander(94001).unwrap_or_else(|e| panic!("{e}"))
}
fn context<'a>(world: &'a World, catalogue: &'a Catalogue) -> Context<'a> {
    Context {
        world,
        catalogue,
        stamp: Stamp {
            session: 1,
            revision: 1,
        },
        current_hull: "SH025",
        paused: false,
        current_reach_ly: Some(9.0),
        full_reach_ly: Some(9.0),
        route_targets: &[SystemId::AVENOR, SystemId::RENAS],
        models: &[],
        planet_previews: false,
        navigation_bodies: &[],
        exchanges: &[],
        equipment: None,
        review: None,
        bindings: &[],
    }
}
fn view() -> Viewport {
    Viewport::new(1280.0, 800.0).unwrap_or_else(|| panic!("valid viewport"))
}
#[test]
fn profit_scan_button_and_empty_state_use_chart_rows() {
    let world = world();
    let catalogue = catalogue();
    let context = context(&world, &catalogue);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    let frame = ui.frame(&context, view());
    let button = point(&frame, &Control::Key(Key::ProfitScan));
    assert_eq!(
        ui.handle(Input::Click(button), &frame, &context),
        Outcome::Updated
    );
    assert!(
        ui.frame(&context, view())
            .labels
            .iter()
            .any(|label| label.text.contains("Renas:"))
    );
    let frame = ui.frame(&context, view());
    assert!(
        frame
            .labels
            .iter()
            .any(|label| label.text.contains("ask") && label.text.contains("bid"))
    );
    assert_eq!(
        presentation::profit_fields(&catalogue, &[]),
        ["No profitable destinations in range"]
    );
    ui.open(Screen::System);
    assert_eq!(key(&mut ui, &context, Key::ProfitScan), Outcome::Ignored);
}

#[test]
fn route_trade_detail_draws_actual_rows_and_enter_only_closes_readout() {
    let world = world();
    let before = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
    let catalogue = catalogue();
    let ctx = context(&world, &catalogue);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    let frame = ui.frame(&ctx, view());
    let target = frame
        .markers
        .iter()
        .find(|m| m.system == SystemId::RENAS)
        .unwrap_or_else(|| panic!("Renas visible"));
    assert_eq!(
        ui.handle(Input::Click(target.point), &frame, &ctx),
        Outcome::Updated
    );
    assert_eq!(key(&mut ui, &ctx, Key::Route), Outcome::Updated);
    assert_eq!(
        click(&mut ui, &ctx, Control::Key(Key::Details)),
        Outcome::Updated
    );
    let detailed = ui.frame(&ctx, view());
    assert!(
        detailed
            .labels
            .iter()
            .any(|label| label.text.contains("Avenor > Renas"))
    );
    assert!(
        detailed
            .labels
            .iter()
            .any(|label| label.text.contains("ask") && label.text.contains("bid"))
    );
    assert!(
        !detailed
            .hits
            .iter()
            .any(|hit| hit.control == Control::Key(Key::Confirm))
    );
    let small = Viewport::new(320.0, 240.0).unwrap_or_else(|| panic!("small viewport"));
    let mut found = false;
    for _ in 0..10 {
        let frame = ui.frame(&ctx, small);
        if frame.labels.iter().any(|label| label.text.contains("ask")) {
            found = true;
            break;
        }
        assert_eq!(
            ui.handle(Input::Key(Key::PageNext), &frame, &ctx),
            Outcome::Updated
        );
    }
    assert!(found, "scrollable export row at minimum viewport");
    assert_eq!(key(&mut ui, &ctx, Key::Confirm), Outcome::Updated);
    assert!(world.active_route_progress().is_none());
    assert_eq!(
        world.save_bytes().unwrap_or_else(|error| panic!("{error}")),
        before
    );
    assert!(matches!(
        key(&mut ui, &ctx, Key::Confirm),
        Outcome::Request(Request::SetNavigationRoute(_))
    ));
}
fn key(ui: &mut DockedScreens, c: &Context<'_>, key: Key) -> Outcome {
    let frame = ui.frame(c, view());
    ui.handle(Input::Key(key), &frame, c)
}
fn point(frame: &Frame, control: &Control) -> [f64; 2] {
    frame
        .hits
        .iter()
        .find(|h| &h.control == control)
        .map(|h| h.bounds.centre())
        .unwrap_or_else(|| panic!("missing control {control:?}"))
}
fn click(ui: &mut DockedScreens, c: &Context<'_>, control: Control) -> Outcome {
    let frame = ui.frame(c, view());
    let p = point(&frame, &control);
    ui.handle(Input::Click(p), &frame, c)
}
fn equipment() -> EquipmentPanel {
    EquipmentPanel {
        selected_slot: "shield".into(),
        slots: vec![
            EquipmentSlot {
                id: "shield".into(),
                label: "Shield".into(),
                fitted: "Basic".into(),
                available: true,
            },
            EquipmentSlot {
                id: "energy".into(),
                label: "Energy".into(),
                fitted: "Basic".into(),
                available: true,
            },
        ],
        rows: vec![EquipmentRow {
            node: "fixture.shield".into(),
            name: "Shield projection fixture".into(),
            group: "Shield Modules".into(),
            price_tenths: Some(12345),
            quantity: OfferQuantity::NotTracked,
            instance: Some(77),
            owned: 2,
            fitted: 1,
            compatibility: "Fits selected shield slot".into(),
            refusal: None,
            readout: vec!["Offer % Basic: cap F/R 200%/200%; regen F/R 100%/100%".into()],
            options: vec![EquipmentOption {
                id: "fixture.capacity".into(),
                label: "Capacity".into(),
                value: "200%".into(),
                price_tenths: Some(3210),
                refusal: None,
            }],
            can_buy: true,
            can_fit: true,
            can_store: true,
        }],
        equipment_units: [5, 24],
        utility_mounts: [1, 3],
        assigned_crew: Some(1),
        required_crew: Some(1),
        feedback: "Fitted the same owned module".into(),
    }
}
#[test]
fn exact_catalogue_taxonomy_is_162_ships_not_171_ships() {
    let c = catalogue();
    assert_eq!(c.worlds.len(), 2048);
    assert_eq!(c.objects.len(), 171);
    assert_eq!(c.ship_count(), 162);
    assert_eq!(c.search_showroom("").len(), 171);
    assert_eq!(c.object("SH028").map(|o| o.kind), Some("station"));
    assert_eq!(c.object("SH025").map(|o| o.name), Some("Peregrine Mk V"));
    assert_eq!(
        c.search_showroom("SH028").first().map(|row| row.id),
        Some("SH028")
    );
    assert!(
        c.world(SystemId {
            galaxy: 0,
            system: 256
        })
        .is_none()
    );
    assert!(
        c.world(SystemId {
            galaxy: 8,
            system: 0
        })
        .is_none()
    );
}
#[test]
fn every_imported_g01_coordinate_and_name_matches_real_core_content() {
    let c = catalogue();
    let nav = OriginalNavigation::bundled().unwrap_or_else(|e| panic!("{e}"));
    for system in 0..256 {
        let id = SystemId { galaxy: 0, system };
        let actual = nav.system(id).unwrap_or_else(|e| panic!("{e}"));
        let row = c.world(id).unwrap_or_else(|| panic!("missing world"));
        assert_eq!(row.name, actual.name);
        assert_eq!(row.position, [actual.x_ly, actual.y_ly]);
    }
    assert!(
        c.distance(
            SystemId::AVENOR,
            SystemId {
                galaxy: 1,
                system: 7
            }
        )
        .is_none()
    );
}
#[test]
fn malformed_or_partial_catalogues_refuse_instead_of_fabricating_data() {
    assert!(Catalogue::decode("0\t7\tAvenor", "", " ").is_err());
    assert!(
        Catalogue::decode(
            "0\t0\tTest\tNaN\t1\t0\tA\t0\tA\t1\t1\t1\t1\tfalse\tx\ty",
            "",
            ""
        )
        .is_err()
    );
}
#[test]
fn search_orders_prefixes_and_retains_source_identities() {
    let c = catalogue();
    let results = c.search_worlds(0, "ave");
    assert!(!results.is_empty());
    assert!(results[0].name.to_lowercase().starts_with("ave"));
    assert_eq!(c.search_showroom("sh025")[0].id, "SH025");
    assert!(c.search_showroom("not-a-hull").is_empty());
}
#[test]
fn all_five_tabs_are_navigable_by_pointer_and_semantic_keyboard() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    for screen in Screen::ALL {
        assert_eq!(
            click(&mut ui, &ctx, Control::Open(screen)),
            Outcome::Updated
        );
        assert_eq!(ui.screen(), screen);
    }
    ui.open(Screen::Galaxy);
    for expected in [
        Screen::System,
        Screen::Showroom,
        Screen::Trading,
        Screen::Equipment,
        Screen::Galaxy,
    ] {
        assert_eq!(key(&mut ui, &ctx, Key::NextTab), Outcome::Updated);
        assert_eq!(ui.screen(), expected);
    }
    assert_eq!(
        key(&mut ui, &ctx, Key::Back),
        Outcome::Request(Request::Close)
    );
}
#[test]
fn actual_market_bid_ask_stock_hold_native_units_and_legal_colours_are_projected() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Trading);
    let buy = ui.frame(&ctx, view());
    let q = w
        .commodity_quote(CommodityId::Food)
        .unwrap_or_else(|| panic!("quote"));
    assert!(
        buy.labels
            .iter()
            .any(|l| l.text == super::money(u64::from(q.ask_tenths)))
    );
    assert_eq!(
        click(&mut ui, &ctx, Control::TradeMode(true)),
        Outcome::Updated
    );
    assert_eq!(key(&mut ui, &ctx, Key::BuyMode), Outcome::Updated);
    assert!(!ui.sell);
    assert_eq!(key(&mut ui, &ctx, Key::SellMode), Outcome::Updated);
    let sell = ui.frame(&ctx, view());
    assert!(
        sell.labels
            .iter()
            .any(|l| l.text == super::money(u64::from(q.bid_tenths)))
    );
    assert!(sell.labels.iter().any(|l| l.text == "kg"));
    assert!(sell.labels.iter().any(|l| l.text == "g"));
    assert!(
        sell.labels
            .iter()
            .any(|l| l.text.contains("Slaves") && l.ink == Ink::Orange)
    );
}
#[test]
fn market_keyboard_pointer_equivalence_outputs_review_only_and_preserves_world() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    let mut a = DockedScreens::new(SystemId::AVENOR, "SH025");
    a.open(Screen::Trading);
    let mut b = DockedScreens::new(SystemId::AVENOR, "SH025");
    b.open(Screen::Trading);
    let expected = Outcome::Request(Request::ReviewCommodity {
        commodity: CommodityId::Food,
        buy: true,
        quantity: 1,
    });
    assert_eq!(key(&mut a, &ctx, Key::Confirm), expected);
    assert_eq!(click(&mut b, &ctx, Control::Key(Key::Confirm)), expected);
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
}

#[test]
fn market_quantity_controls_are_bounded_read_only_and_reset_on_new_selection() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Trading);
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        click(&mut ui, &ctx, Control::Key(Key::QuantityMoreTen)),
        Outcome::Updated
    );
    assert_eq!(key(&mut ui, &ctx, Key::QuantityMore), Outcome::Updated);
    assert_eq!(
        key(&mut ui, &ctx, Key::Confirm),
        Outcome::Request(Request::ReviewCommodity {
            commodity: CommodityId::Food,
            buy: true,
            quantity: 12
        })
    );
    let min = Viewport::new(320.0, 240.0).unwrap_or_else(|| panic!("viewport"));
    let frame = ui.frame(&ctx, min);
    assert!(frame.labels.iter().any(|label| label.text == "Qty 12 t"));
    assert!(
        frame
            .hits
            .iter()
            .any(|hit| matches!(hit.control, Control::SelectCommodity(_)))
    );
    assert_eq!(
        click(&mut ui, &ctx, Control::SelectCommodity(CommodityId::Gold)),
        Outcome::Updated
    );
    assert_eq!(
        key(&mut ui, &ctx, Key::Sell),
        Outcome::Request(Request::ReviewCommodity {
            commodity: CommodityId::Gold,
            buy: false,
            quantity: 1
        })
    );
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
}
#[test]
fn selection_changes_do_not_execute_the_selected_commodity() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Trading);
    assert_eq!(
        click(&mut ui, &ctx, Control::SelectCommodity(CommodityId::Gold)),
        Outcome::Updated
    );
    assert_eq!(
        key(&mut ui, &ctx, Key::Sell),
        Outcome::Request(Request::ReviewCommodity {
            commodity: CommodityId::Gold,
            buy: false,
            quantity: 1,
        })
    );
}
#[test]
fn stale_painted_state_and_changed_session_refuse_without_actions() {
    let c = catalogue();
    let w = world();
    let mut ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Trading);
    let frame = ui.frame(&ctx, view());
    ctx.stamp.revision += 1;
    assert!(matches!(
        ui.handle(Input::Key(Key::Confirm), &frame, &ctx),
        Outcome::Refused(_)
    ));
    ctx.stamp = frame.stamp;
    ui.open(Screen::Equipment);
    assert!(matches!(
        ui.handle(
            Input::Click(point(&frame, &Control::Key(Key::Confirm))),
            &frame,
            &ctx
        ),
        Outcome::Refused(_)
    ));
}
#[test]
fn browsing_other_galaxies_never_authorises_travel_or_moves_commander() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let before = w.snapshot();
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    assert_eq!(click(&mut ui, &ctx, Control::Galaxy(1)), Outcome::Updated);
    assert_eq!(ui.selected_system().galaxy, 1);
    assert!(ui.frame(&ctx, view()).range_rings.is_empty());
    assert!(matches!(
        key(&mut ui, &ctx, Key::Route),
        Outcome::Refused(_)
    ));
    assert_eq!(w.snapshot(), before);
}
#[test]
fn chart_pointer_and_keyboard_select_the_same_source_world() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    let f = ui.frame(&ctx, view());
    let target = f
        .markers
        .iter()
        .find(|m| m.system == SystemId::RENAS)
        .copied()
        .unwrap_or_else(|| panic!("Renas visible"));
    assert_eq!(
        ui.handle(Input::Click(target.point), &f, &ctx),
        Outcome::Updated
    );
    assert_eq!(ui.selected_system(), SystemId::RENAS);
    assert_eq!(key(&mut ui, &ctx, Key::Route), Outcome::Updated);
    let frame = ui.frame(&ctx, view());
    assert!(
        frame
            .labels
            .iter()
            .any(|label| label.text.contains("Routes to Renas"))
    );
    assert!(frame.lines.iter().any(|line| line.from[0] != line.to[0]));
    assert!(matches!(key(&mut ui, &ctx, Key::Confirm),
        Outcome::Request(Request::SetNavigationRoute(plan)) if plan.destination() == SystemId::RENAS));
    assert!(w.active_route_progress().is_none());
    assert_eq!(key(&mut ui, &ctx, Key::Back), Outcome::Updated);
    assert_eq!(ui.selected_system(), SystemId::RENAS);
}
#[test]
fn search_consumes_text_and_navigation_keys_without_firing_other_actions() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    assert_eq!(key(&mut ui, &ctx, Key::Search), Outcome::Updated);
    let f = ui.frame(&ctx, view());
    assert_eq!(
        ui.handle(Input::Text("Renas".into()), &f, &ctx),
        Outcome::Updated
    );
    assert_eq!(key(&mut ui, &ctx, Key::Confirm), Outcome::Updated);
    assert_eq!(ui.selected_system(), SystemId::RENAS);
    assert_eq!(key(&mut ui, &ctx, Key::Search), Outcome::Updated);
    assert_eq!(key(&mut ui, &ctx, Key::Buy), Outcome::Ignored);
    assert_eq!(key(&mut ui, &ctx, Key::Back), Outcome::Updated);
    assert!(!ui.frame(&ctx, view()).search_active);
}
#[test]
fn model_previews_require_real_asset_handles_and_share_the_same_orientation() {
    let c = catalogue();
    let w = world();
    let models = [AvailableModel {
        object: "SH025",
        geometry_key: "assets/legacy/sh025.mesh",
    }];
    let mut ctx = context(&w, &c);
    ctx.models = &models;
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    let before = ui.frame(&ctx, view());
    assert_eq!(before.models.len(), 2);
    assert_eq!(before.models[0].orientation, before.models[1].orientation);
    let rect = before.model_bounds.unwrap_or_else(|| panic!("model"));
    let from = rect.centre();
    let to = [from[0] + 10.0, from[1] + 10.0];
    assert_eq!(
        ui.handle(
            Input::Drag {
                from,
                to,
                roll: false
            },
            &before,
            &ctx
        ),
        Outcome::Updated
    );
    let after = ui.frame(&ctx, view());
    assert_eq!(after.models[0].orientation, after.models[1].orientation);
    assert_ne!(after.models[0].orientation, before.models[0].orientation);
    ctx.models = &[];
    assert!(ui.frame(&ctx, view()).models.is_empty());
}
fn assert_inspection_only_catalogue_object(id: &str, name: &str, kind: &str, geometry_key: &str) {
    let catalogue = catalogue();
    let world = world();
    let offers = [ShipExchange {
        object: id,
        purchase_tenths: 1,
        trade_in_tenths: 0,
        refusal: None,
    }];
    let mut ctx = context(&world, &catalogue);
    ctx.models = &crate::authored_hull::STOCK_MODELS;
    ctx.exchanges = &offers;
    let policy = catalogue
        .object(id)
        .map(|row| (row.kind, row.player_flyable, row.purchase_policy));
    assert_eq!(policy, Some((kind, false, "never")));
    for query in [id, name] {
        let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
        ui.open(Screen::Showroom);
        key(&mut ui, &ctx, Key::Search);
        let before = ui.frame(&ctx, view());
        ui.handle(Input::Text(query.into()), &before, &ctx);
        let frame = ui.frame(&ctx, view());
        assert_eq!(ui.selected_ship(), id);
        assert!(
            frame
                .models
                .iter()
                .any(|model| model.object == id && model.geometry_key == geometry_key)
        );
        assert!(
            frame
                .hits
                .iter()
                .any(|hit| hit.control == Control::Key(Key::Exchange) && !hit.enabled)
        );
        key(&mut ui, &ctx, Key::Confirm);
        assert!(matches!(
            key(&mut ui, &ctx, Key::Exchange),
            Outcome::Refused(_)
        ));
    }
}

#[test]
fn salamander_station_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH141",
        "Salamander Station",
        "station",
        "integration/sh141-salamander-station/SALAMANDER-STUDIO.json",
    );
}

#[test]
fn lion_bastion_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH156",
        "Lion Bastion",
        "platform",
        "integration/sh156-lion-bastion/ORIGINAL-INSPECTION.json",
    );
}

#[test]
fn wolf_citadel_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH161",
        "Wolf Citadel",
        "station",
        "integration/sh161-wolf-citadel/ORIGINAL-INSPECTION.json",
    );
}

#[test]
fn showroom_empty_search_hides_models_and_refuses_stale_exchange_selection() {
    let catalogue = catalogue();
    let world = world();
    let before_world = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
    for id in ["SH141", "SH156", "SH161"] {
        let offers = [ShipExchange {
            object: id,
            purchase_tenths: 1,
            trade_in_tenths: 0,
            refusal: None,
        }];
        let mut ctx = context(&world, &catalogue);
        ctx.models = &crate::authored_hull::STOCK_MODELS;
        ctx.exchanges = &offers;
        let mut ui = DockedScreens::new(SystemId::AVENOR, id);
        ui.open(Screen::Showroom);
        assert!(
            ui.frame(&ctx, view())
                .models
                .iter()
                .any(|model| model.object == id)
        );
        assert_eq!(key(&mut ui, &ctx, Key::Search), Outcome::Updated);
        let frame = ui.frame(&ctx, view());
        let query = "no-such-catalogue-object-141-156-161";
        assert!(catalogue.search_showroom(query).is_empty());
        assert_eq!(
            ui.handle(Input::Text(query.into()), &frame, &ctx),
            Outcome::Updated
        );
        assert_eq!(ui.selected_ship(), id);
        let empty = ui.frame(&ctx, view());
        assert!(
            empty
                .labels
                .iter()
                .any(|label| label.text == "No matching catalogue object"
                    && label.ink == Ink::Orange)
        );
        assert!(empty.models.is_empty());
        assert!(!empty.hits.iter().any(|hit| matches!(
            hit.control,
            Control::SelectShip(_) | Control::Key(Key::Exchange)
        )));
        assert_eq!(key(&mut ui, &ctx, Key::Confirm), Outcome::Updated);
        assert_eq!(
            key(&mut ui, &ctx, Key::Exchange),
            Outcome::Refused("Select a visible catalogue entry".into())
        );
        assert_eq!(key(&mut ui, &ctx, Key::Search), Outcome::Updated);
        assert_eq!(key(&mut ui, &ctx, Key::ClearSearch), Outcome::Updated);
        assert!(
            ui.frame(&ctx, view())
                .models
                .iter()
                .any(|model| model.object == id)
        );
        assert_eq!(ui.selected_ship(), id);
    }
    assert_eq!(
        world.save_bytes().unwrap_or_else(|error| panic!("{error}")),
        before_world
    );
}

#[test]
fn larvaal_probe_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH162",
        "Larvaal Probe",
        "other",
        "integration/sh162-larvaal-probe/ORIGINAL-INSPECTION.json",
    );
}

#[test]
fn toad_drug_factory_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH164",
        "Toad Drug Factory",
        "station",
        "integration/sh164-toad-drug-factory/ORIGINAL-INSPECTION.json",
    );
}

#[test]
fn lion_citadel_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH028",
        "Lion Citadel",
        "station",
        "integration/sh028-lion-citadel/SH028-STUDIO.json",
    );
}

#[test]
fn frog_station_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH034",
        "Frog Station",
        "station",
        "integration/sh034-frog-station/SH034-STUDIO.json",
    );
}

#[test]
fn dhole_haven_showroom_inspection_preserves_catalogue_kind_and_refuses_exchange() {
    assert_inspection_only_catalogue_object(
        "SH102",
        "Dhole Haven",
        "station",
        "integration/sh102-dhole-haven/SH102-STUDIO.json",
    );
}

#[test]
fn newt_capsule_is_searchable_and_its_never_purchase_policy_refuses_an_offer() {
    let catalogue = catalogue();
    let world = world();
    let mut context = context(&world, &catalogue);
    context.models = &crate::authored_hull::STOCK_MODELS;
    context.exchanges = &[ShipExchange {
        object: "SH040",
        purchase_tenths: 1,
        trade_in_tenths: 0,
        refusal: None,
    }];
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    key(&mut ui, &context, Key::Search);
    let before = ui.frame(&context, view());
    ui.handle(Input::Text("Newt".into()), &before, &context);
    let frame = ui.frame(&context, view());
    assert!(frame.models.iter().any(|model| model.object == "SH040"));
    assert!(
        frame
            .hits
            .iter()
            .any(|hit| hit.control == Control::Key(Key::Exchange) && !hit.enabled)
    );
    key(&mut ui, &context, Key::Confirm);
    assert!(matches!(
        key(&mut ui, &context, Key::Exchange),
        Outcome::Refused(_)
    ));
    assert_eq!(
        catalogue
            .object("SH040")
            .map(|row| (row.kind, row.purchase_policy)),
        Some(("capsule", "never"))
    );
}

#[test]
fn ibex_showroom_search_requires_its_registered_stock_geometry() {
    let catalogue = catalogue();
    let world = world();
    let mut ctx = context(&world, &catalogue);
    let policy = catalogue
        .object("SH027")
        .map(|row| (row.name, row.purchase_policy));
    assert_eq!(policy, Some(("Ibex", "blueprintFabrication")));
    let stock = &crate::authored_hull::STOCK_MODELS[..];
    let without_ibex: Vec<_> = stock
        .iter()
        .copied()
        .filter(|asset| asset.object != "SH027")
        .collect();
    for query in ["Ibex", "SH027"] {
        let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
        ui.open(Screen::Showroom);
        ctx.models = &without_ibex;
        key(&mut ui, &ctx, Key::Search);
        let frame = ui.frame(&ctx, view());
        ui.handle(Input::Text(query.into()), &frame, &ctx);
        assert_eq!(ui.selected_ship(), "SH027");
        assert!(
            !ui.frame(&ctx, view())
                .models
                .iter()
                .any(|m| m.object == "SH027")
        );
        ctx.models = stock;
        assert!(
            ui.frame(&ctx, view())
                .models
                .iter()
                .any(|m| m.object == "SH027"
                    && m.geometry_key == "integration/sh027-ibex/IBEX-STUDIO.json")
        );
    }
}

#[test]
fn harrier_showroom_search_requires_its_registered_stock_geometry() {
    let catalogue = catalogue();
    let world = world();
    let mut ctx = context(&world, &catalogue);
    let policy = catalogue
        .object("SH026")
        .map(|row| (row.name, row.purchase_policy));
    assert_eq!(policy, Some(("Harrier", "blueprintFabrication")));
    let stock = &crate::authored_hull::STOCK_MODELS[..];
    let without_harrier: Vec<_> = stock
        .iter()
        .copied()
        .filter(|asset| asset.object != "SH026")
        .collect();
    for query in ["Harrier", "SH026"] {
        let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
        ui.open(Screen::Showroom);
        ctx.models = &without_harrier;
        key(&mut ui, &ctx, Key::Search);
        let frame = ui.frame(&ctx, view());
        ui.handle(Input::Text(query.into()), &frame, &ctx);
        assert_eq!(ui.selected_ship(), "SH026");
        assert!(
            !ui.frame(&ctx, view())
                .models
                .iter()
                .any(|m| m.object == "SH026")
        );
        ctx.models = stock;
        assert!(
            ui.frame(&ctx, view())
                .models
                .iter()
                .any(|m| m.object == "SH026"
                    && m.geometry_key == "integration/sh026-harrier/HARRIER-STUDIO.json")
        );
    }
}

#[test]
fn unsupported_exchange_cannot_be_inferred_from_catalogue_flyable_status() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    assert!(matches!(
        key(&mut ui, &ctx, Key::Exchange),
        Outcome::Refused(_)
    ));
    assert!(c.object("SH025").is_some_and(|o| o.player_flyable));
}
#[test]
fn modular_equipment_displays_authoritative_offer_owned_fit_readout_and_feedback() {
    let c = catalogue();
    let w = world();
    let panel = equipment();
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    let f = ui.frame(
        &ctx,
        Viewport::new(1440.0, 1000.0).unwrap_or_else(|| panic!("viewport")),
    );
    for expected in [
        "1234.5 CR",
        "Owned 2 | Fitted 1",
        "Equipment units 5/24",
        "Fitted the same owned module",
        "Offer % Basic",
    ] {
        assert!(
            f.labels.iter().any(|l| l.text.contains(expected)),
            "missing {expected}"
        );
    }
    assert!(!f.labels.iter().any(|l| l.text.starts_with("Available:")));
}
#[test]
fn modular_buy_fit_store_are_equivalent_review_intents_not_ui_owned_transactions() {
    let c = catalogue();
    let w = world();
    let panel = equipment();
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e}"));
    for (keycode, operation) in [
        (Key::Confirm, EquipmentOperation::Buy),
        (Key::Buy, EquipmentOperation::Buy),
        (Key::Fit, EquipmentOperation::Fit),
        (Key::Store, EquipmentOperation::Store),
    ] {
        let mut a = DockedScreens::new(SystemId::AVENOR, "SH025");
        a.open(Screen::Equipment);
        let mut b = DockedScreens::new(SystemId::AVENOR, "SH025");
        b.open(Screen::Equipment);
        let expected = Outcome::Request(Request::ReviewEquipment {
            node: panel.rows[0].node.clone(),
            instance: if operation == EquipmentOperation::Buy {
                None
            } else {
                Some(77)
            },
            slot: "shield".into(),
            operation,
            option: None,
        });
        assert_eq!(key(&mut a, &ctx, keycode), expected);
        assert_eq!(
            click(
                &mut b,
                &ctx,
                Control::Key(if keycode == Key::Buy {
                    Key::Confirm
                } else {
                    keycode
                })
            ),
            expected
        );
    }
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e}")), before);
}
#[test]
fn equipment_enter_and_the_visible_primary_button_review_the_selected_fit() {
    let c = catalogue();
    let w = world();
    let mut panel = equipment();
    panel.rows[0].can_buy = false;
    panel.rows[0].can_store = false;
    panel.rows[0].fitted = 0;
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    let expected = Outcome::Request(Request::ReviewEquipment {
        node: "fixture.shield".into(),
        instance: Some(77),
        slot: "shield".into(),
        operation: EquipmentOperation::Fit,
        option: None,
    });
    assert_eq!(key(&mut ui, &ctx, Key::Confirm), expected);
    assert_eq!(click(&mut ui, &ctx, Control::Key(Key::Confirm)), expected);
    assert_eq!(
        key(&mut ui, &ctx, Key::PreviousSlot),
        Outcome::Request(Request::InspectEquipmentSlot("energy".into()))
    );
    let view = Viewport::new(1280.0, 720.0).unwrap_or_else(|| panic!("viewport"));
    let frame = ui.frame(&ctx, view);
    let (systems, _, details) = view.equipment_panes();
    let systems = systems.unwrap_or_else(|| panic!("ship systems pane"));
    assert_eq!(
        ui.handle(
            Input::Scroll {
                point: systems.centre(),
                rows: 1
            },
            &frame,
            &ctx,
        ),
        Outcome::Request(Request::InspectEquipmentSlot("energy".into()))
    );
    let frame = ui.frame(&ctx, view);
    assert_eq!(
        ui.handle(
            Input::Scroll {
                point: details.centre(),
                rows: 1
            },
            &frame,
            &ctx,
        ),
        Outcome::Updated
    );
    assert_eq!(ui.scroll, 1);
}

#[test]
fn module_options_preserve_instance_and_slot_identity() {
    let c = catalogue();
    let w = world();
    let panel = equipment();
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    key(&mut ui, &ctx, Key::Options);
    assert_eq!(
        key(&mut ui, &ctx, Key::Confirm),
        Outcome::Request(Request::ReviewEquipment {
            node: "fixture.shield".into(),
            instance: Some(77),
            slot: "shield".into(),
            operation: EquipmentOperation::Configure,
            option: Some("fixture.capacity".into())
        })
    );
    assert_eq!(key(&mut ui, &ctx, Key::Back), Outcome::Updated);
    assert!(!ui.options);
}
#[test]
fn incompatible_unowned_and_paused_equipment_actions_refuse() {
    let c = catalogue();
    let w = world();
    let mut panel = equipment();
    panel.rows[0].can_fit = false;
    panel.rows[0].can_store = false;
    panel.rows[0].instance = None;
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    assert!(matches!(key(&mut ui, &ctx, Key::Fit), Outcome::Refused(_)));
    assert!(matches!(
        key(&mut ui, &ctx, Key::Store),
        Outcome::Refused(_)
    ));
    ctx.paused = true;
    assert!(matches!(
        key(&mut ui, &ctx, Key::Confirm),
        Outcome::Refused(_)
    ));
}
#[test]
fn slot_click_and_next_slot_request_real_projection_without_moving_equipment() {
    let c = catalogue();
    let w = world();
    let panel = equipment();
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    let expected = Outcome::Request(Request::InspectEquipmentSlot("energy".into()));
    assert_eq!(key(&mut ui, &ctx, Key::NextSlot), expected);
    assert_eq!(click(&mut ui, &ctx, Control::SelectSlot(1)), expected);
}
#[test]
fn modal_blocks_clickthrough_and_confirms_only_the_supplied_review_token() {
    let c = catalogue();
    let w = world();
    let review = Review {
        token: 655,
        title: "Fit owned module".into(),
        details: vec!["No charge".into()],
        can_confirm: true,
        refusal: None,
    };
    let mut ctx = context(&w, &c);
    ctx.review = Some(&review);
    let mut a = DockedScreens::new(SystemId::AVENOR, "SH025");
    let mut b = DockedScreens::new(SystemId::AVENOR, "SH025");
    assert_eq!(
        key(&mut a, &ctx, Key::Confirm),
        Outcome::Request(Request::ConfirmReview(655))
    );
    assert_eq!(
        click(&mut b, &ctx, Control::ReviewConfirm),
        Outcome::Request(Request::ConfirmReview(655))
    );
    let f = a.frame(&ctx, view());
    assert_eq!(f.hits.len(), 2);
    assert!(f.models.is_empty());
    assert_eq!(key(&mut a, &ctx, Key::NextTab), Outcome::Ignored);
    assert_eq!(
        key(&mut a, &ctx, Key::Back),
        Outcome::Request(Request::CancelReview(655))
    );
    assert_eq!(
        click(&mut b, &ctx, Control::ReviewCancel),
        Outcome::Request(Request::CancelReview(655))
    );
    ctx.paused = true;
    assert!(matches!(
        key(&mut a, &ctx, Key::Confirm),
        Outcome::Refused(_)
    ));
    assert!(matches!(
        click(&mut b, &ctx, Control::ReviewConfirm),
        Outcome::Refused(_)
    ));
}
#[test]
fn review_controls_without_a_current_review_never_issue_requests() {
    let c = catalogue();
    let w = world();
    let mut ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    let frame = ui.frame(&ctx, view());
    assert!(
        frame
            .hits
            .iter()
            .all(|hit| !matches!(hit.control, Control::ReviewConfirm | Control::ReviewCancel))
    );
    let review = Review {
        token: 655,
        title: "Expired review fixture".into(),
        details: vec![],
        can_confirm: true,
        refusal: None,
    };
    ctx.review = Some(&review);
    let painted = ui.frame(&ctx, view());
    // Retain a painted modal after its authority disappears, even without a stamp change.
    ctx.review = None;
    for control in [Control::ReviewConfirm, Control::ReviewCancel] {
        let input = Input::Click(point(&painted, &control));
        assert_eq!(ui.handle(input, &painted, &ctx), Outcome::Ignored);
    }
}
#[test]
fn missing_equipment_provider_is_visible_and_never_a_fake_shop() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Equipment);
    let f = ui.frame(&ctx, view());
    assert!(
        f.labels
            .iter()
            .any(|l| l.text.contains("Equipment service unavailable"))
    );
    assert!(matches!(
        key(&mut ui, &ctx, Key::Confirm),
        Outcome::Refused(_)
    ));
}
#[test]
fn real_body_identity_and_physical_position_flow_to_navigation_without_an_ore_store() {
    let c = catalogue();
    let w = world();
    let bodies = [NavigationBody {
        id: NavigationBodyId {
            system: SystemId::AVENOR,
            ordinal: 41,
        },
        name: "Avenor belt provider fixture".into(),
        position_world: [12.0, 345.0, -98.0],
        distance_world: Some(390.0),
        can_target: true,
        refusal: None,
    }];
    let mut ctx = context(&w, &c);
    ctx.navigation_bodies = &bodies;
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::System);
    assert_eq!(
        ui.frame(&ctx, view()).navigation_cues[0].position_world,
        bodies[0].position_world
    );
    assert_eq!(
        click(&mut ui, &ctx, Control::SelectBody(bodies[0].id)),
        Outcome::Request(Request::ReviewBodyRoute(bodies[0].id))
    );
    assert_eq!(
        key(&mut ui, &ctx, Key::BodyRoute),
        Outcome::Request(Request::ReviewBodyRoute(bodies[0].id))
    );
    ctx.navigation_bodies = &[];
    assert!(ui.frame(&ctx, view()).navigation_cues.is_empty());
    assert!(
        !ui.frame(&ctx, view())
            .hits
            .iter()
            .any(|h| matches!(h.control, Control::SelectBody(_)))
    );
}
#[test]
fn invalid_pointer_and_drag_values_do_not_change_orientation_or_issue_commands() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    let before = ui.orientation;
    let frame = ui.frame(&ctx, view());
    assert_eq!(
        ui.handle(
            Input::Drag {
                from: [f64::NAN, 0.0],
                to: [1.0, 1.0],
                roll: false
            },
            &frame,
            &ctx
        ),
        Outcome::Ignored
    );
    assert_eq!(ui.orientation, before);
    assert_eq!(
        ui.handle(Input::PointerMoved([f64::INFINITY, 0.0]), &frame, &ctx),
        Outcome::Updated
    );
    assert!(ui.hovered.is_none());
    ui.advance(f64::INFINITY);
    assert_eq!(ui.orientation, before);
}
#[test]
fn all_screen_geometry_is_finite_and_controls_stay_inside_supported_viewports() {
    let c = catalogue();
    let w = world();
    let panel = equipment();
    let mut ctx = context(&w, &c);
    ctx.equipment = Some(&panel);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    for (width, height) in [(640.0, 360.0), (1000.0, 700.0), (1440.0, 1000.0)] {
        let viewport = Viewport::new(width, height).unwrap_or_else(|| panic!("viewport"));
        for screen in Screen::ALL {
            ui.open(screen);
            let f = ui.frame(&ctx, viewport);
            for label in &f.labels {
                assert!(label.at.into_iter().all(f64::is_finite));
                assert!(label.clip.contains(label.at));
            }
            for (rect, _) in f.actionable_regions() {
                assert!(
                    rect.x >= 0.0
                        && rect.y >= 0.0
                        && rect.x + rect.width <= width + 0.001
                        && rect.y + rect.height <= height + 0.001,
                    "{screen:?}: {rect:?}"
                );
            }
        }
    }
    assert!(Viewport::new(f64::NAN, 800.0).is_none());
    assert!(Viewport::new(0.0, 0.0).is_none());
}
#[test]
fn chart_markers_carry_plot_clipping_for_both_chart_scales() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    for (width, height) in [(640.0, 360.0), (1000.0, 700.0), (1440.0, 1000.0)] {
        let viewport = Viewport::new(width, height).unwrap_or_else(|| panic!("viewport"));
        for local in [false, true] {
            ui.local = local;
            let nav = w
                .snapshot()
                .navigation
                .unwrap_or_else(|| panic!("navigation"));
            let origin = c.world(nav.system).unwrap_or_else(|| panic!("world"));
            let layout = ChartLayout::new(
                viewport,
                &c,
                ui.galaxy,
                local.then_some((origin, nav.fuel_units)),
            );
            let frame = ui.frame(&ctx, viewport);
            assert!(!frame.markers.is_empty());
            for marker in &frame.markers {
                assert_eq!(marker.clip, layout.plot);
                assert!(marker.clip.contains(marker.point));
            }
        }
    }
}
#[test]
fn visible_shortcuts_are_from_the_supplied_binding_map() {
    let c = catalogue();
    let w = world();
    let hints = [
        BindingHint {
            key: Key::Confirm,
            label: "Enter: review",
        },
        BindingHint {
            key: Key::Back,
            label: "Esc: back",
        },
    ];
    let mut ctx = context(&w, &c);
    ctx.bindings = &hints;
    let ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    let f = ui.frame(&ctx, view());
    assert!(
        f.labels
            .iter()
            .any(|l| l.text.contains("Esc: back BACK | H / ? HELP"))
    );
}

#[test]
fn focus_loss_stops_text_and_rotation_without_changing_the_commander() {
    let c = catalogue();
    let w = world();
    let ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::Showroom);
    key(&mut ui, &ctx, Key::Search);
    let before = w.snapshot();
    let frame = ui.frame(&ctx, view());
    assert_eq!(ui.handle(Input::FocusLost, &frame, &ctx), Outcome::Updated);
    assert!(!ui.searching);
    assert!(ui.rotation_paused);
    assert_eq!(w.snapshot(), before);
}
#[test]
fn planet_preview_is_a_provider_request_for_the_selected_real_world_only() {
    let c = catalogue();
    let w = world();
    let mut ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::System);
    assert!(ui.frame(&ctx, view()).planets.is_empty());
    ctx.planet_previews = true;
    let frame = ui.frame(&ctx, view());
    assert_eq!(frame.planets.len(), 1);
    assert_eq!(frame.planets[0].system, SystemId::AVENOR);
}

#[test]
fn showroom_help_matches_actual_search_and_ignored_options_dispatch() {
    let catalogue = catalogue();
    let world = world();
    let context = context(&world, &catalogue);
    let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
    screens.open(Screen::Showroom);
    let before = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(key(&mut screens, &context, Key::Options), Outcome::Ignored);
    let card = crate::help::Panel::station(Screen::Showroom, None, false, false);
    assert!(!card.lines.iter().any(|line| line.contains("O Options")));
    assert!(
        card.lines
            .iter()
            .any(|line| line.contains("/ Search ships"))
    );
    assert_eq!(key(&mut screens, &context, Key::Search), Outcome::Updated);
    assert!(screens.frame(&context, view()).search_active);
    assert_eq!(
        world.save_bytes().unwrap_or_else(|error| panic!("{error}")),
        before
    );
}

#[test]
fn market_help_describes_enter_in_both_real_trade_modes() {
    let catalogue = catalogue();
    let world = world();
    let context = context(&world, &catalogue);
    let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
    screens.open(Screen::Trading);
    let card = crate::help::Panel::station(Screen::Trading, None, false, false);
    assert!(
        card.lines
            .iter()
            .any(|line| line.contains("Enter Review current trade mode"))
    );
    assert!(
        !card
            .lines
            .iter()
            .any(|line| line.contains("Enter Review purchase"))
    );
    for (mode, buy) in [(Key::BuyMode, true), (Key::SellMode, false)] {
        assert_eq!(key(&mut screens, &context, mode), Outcome::Updated);
        assert_eq!(
            key(&mut screens, &context, Key::Confirm),
            Outcome::Request(Request::ReviewCommodity {
                commodity: CommodityId::Food,
                buy,
                quantity: 1,
            })
        );
    }
}

#[test]
fn mining_projection_retains_real_centre_all_12_body_ids_positions_and_measured_ranges() {
    let w = world();
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    let belt = w
        .mining_belt_snapshot()
        .unwrap_or_else(|| panic!("actual belt"));
    let projected = mining_navigation_bodies(&w, SystemId::AVENOR);
    assert_eq!(projected.len(), 13);
    assert_eq!(projected[5].name, "Field 5, rock 0");
    assert_eq!(projected[0].id.ordinal, MINING_BELT_CUE_ORDINAL);
    assert_eq!(projected[0].position_world, [4000.0, 0.0, 8000.0]);
    assert_eq!(projected[1].position_world, [4000.0, 0.0, 7000.0]);
    let origin = w.snapshot().position.map(f64::from);
    for (view, actual) in projected[1..].iter().zip(belt.bodies) {
        assert_eq!(view.id.system, actual.id.system());
        assert_eq!(view.id.ordinal, u64::from(actual.id.ordinal()));
        assert_eq!(
            view.position_world,
            [actual.position.x, actual.position.y, actual.position.z]
        );
        let distance = (actual.position.x - origin[0])
            .hypot(actual.position.y - origin[1])
            .hypot(actual.position.z - origin[2]);
        assert_eq!(view.distance_world, Some(distance));
        assert!(view.can_target);
    }
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e:?}")), before);
}

#[test]
fn no_mining_provider_means_no_belt_and_renas_has_no_fabricated_rocks() {
    assert!(mining_navigation_bodies(&World::new(), SystemId::AVENOR).is_empty());
    let w = world();
    assert!(w.mining_destination(SystemId::RENAS).is_none());
    assert!(mining_navigation_bodies(&w, SystemId::RENAS).is_empty());
    let c = catalogue();
    let bodies = mining_navigation_bodies(&w, SystemId::RENAS);
    let mut ctx = context(&w, &c);
    ctx.navigation_bodies = &bodies;
    let mut ui = DockedScreens::new(SystemId::RENAS, "SH025");
    ui.open(Screen::System);
    let frame = ui.frame(&ctx, view());
    assert!(frame.navigation_cues.is_empty());
    assert!(!frame.labels.iter().any(|l| l.text.contains("Local XYZ")));
    assert!(matches!(
        key(&mut ui, &ctx, Key::BodyRoute),
        Outcome::Refused(_)
    ));
}

#[test]
fn foreign_system_belt_inspection_never_measures_against_the_wrong_coordinate_frame() {
    let mut w = world();
    let c = catalogue();
    let local = mining_navigation_bodies(&w, SystemId::AVENOR);
    let mut ctx = context(&w, &c);
    ctx.navigation_bodies = &local;
    let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
    screens.open(Screen::System);
    for _ in 0..4 {
        assert_eq!(key(&mut screens, &ctx, Key::NextBody), Outcome::Updated);
    }
    w.request_launch(w.snapshot().tick)
        .unwrap_or_else(|e| panic!("{e:?}"));
    w.step(meridian_core::FlightInput::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    w.request_jump(SystemId::RENAS, w.snapshot().tick)
        .unwrap_or_else(|e| panic!("{e:?}"));
    for _ in 0..meridian_core::navigation::BASIC_SPOOL_TICKS {
        w.step(meridian_core::FlightInput::default())
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    assert_eq!(
        w.snapshot()
            .navigation
            .unwrap_or_else(|| panic!("navigation"))
            .system,
        SystemId::RENAS
    );
    w.toggle_auto_docking().unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..60_000 {
        if w.current_dock_context().is_some() {
            break;
        }
        w.step(meridian_core::FlightInput::default())
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    assert_eq!(
        w.current_dock_context().map(|dock| dock.system()),
        Some(SystemId::RENAS)
    );
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    let projected = mining_navigation_bodies(&w, SystemId::AVENOR);
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].position_world, [4000.0, 0.0, 8000.0]);
    assert_eq!(projected[0].distance_world, None);
    assert!(!projected[0].can_target);
    assert!(projected[0].refusal.is_some());
    let mut ctx = context(&w, &c);
    ctx.navigation_bodies = &projected;
    screens.open(Screen::System);
    let frame = screens.frame(&ctx, view());
    assert!(
        frame
            .labels
            .iter()
            .any(|label| label.text == "Local XYZ: 4000, 0, 8000")
    );
    assert!(
        frame
            .labels
            .iter()
            .any(|label| label.text == "> Avenor ore belt")
    );
    assert_eq!(
        screens.handle(Input::Key(Key::BodyRoute), &frame, &ctx),
        Outcome::Refused("Travel to this system before selecting a local position cue".into())
    );
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e:?}")), before);
}

#[test]
fn actual_rock_pointer_and_keyboard_select_the_same_position_without_travel_or_work() {
    let c = catalogue();
    let w = world();
    let bodies = mining_navigation_bodies(&w, SystemId::AVENOR);
    let mut ctx = context(&w, &c);
    ctx.navigation_bodies = &bodies;
    ctx.bindings = crate::docked::BINDINGS;
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    let mut keyboard = DockedScreens::new(SystemId::AVENOR, "SH025");
    keyboard.open(Screen::System);
    let mut pointer = DockedScreens::new(SystemId::AVENOR, "SH025");
    pointer.open(Screen::System);
    assert_eq!(key(&mut keyboard, &ctx, Key::NextBody), Outcome::Updated);
    let expected = Outcome::Request(Request::ReviewBodyRoute(bodies[1].id));
    assert_eq!(key(&mut keyboard, &ctx, Key::BodyRoute), expected);
    assert_eq!(
        click(&mut pointer, &ctx, Control::SelectBody(bodies[1].id)),
        expected
    );
    let a = keyboard.frame(&ctx, view());
    let b = pointer.frame(&ctx, view());
    assert!(
        a.labels
            .iter()
            .any(|l| l.text == "Local XYZ: 4000, 0, 7000 | T cue")
    );
    assert_eq!(a.labels, b.labels);
    let range = bodies[1]
        .distance_world
        .unwrap_or_else(|| panic!("actual local range"));
    let rock_label = format!("> Field 4, rock 0: {range:.0} m");
    assert!(a.labels.iter().any(|label| label.text == rock_label));
    for planet_preview in [false, true] {
        ctx.planet_previews = planet_preview;
        for (width, height) in [(640.0, 360.0), (1000.0, 700.0), (1440.0, 1000.0)] {
            let viewport = Viewport::new(width, height).unwrap_or_else(|| panic!("viewport"));
            let frame = keyboard.frame(&ctx, viewport);
            assert!(
                frame
                    .labels
                    .iter()
                    .any(|l| l.text == "Local XYZ: 4000, 0, 7000 | T cue")
            );
            assert!(frame.labels.iter().any(|label| label.text == rock_label));
            for text in ["Prev target (M)", "Next target (N)"] {
                assert!(frame.labels.iter().any(|label| label.text == text));
            }
            for (rect, _) in frame.actionable_regions() {
                assert!(rect.x >= 0.0 && rect.y >= 0.0);
                assert!(rect.x + rect.width <= width && rect.y + rect.height <= height);
            }
        }
    }
    ctx.bindings = &[BindingHint {
        key: Key::BodyRoute,
        label: "K",
    }];
    let remapped = keyboard.frame(&ctx, view());
    assert!(
        remapped
            .labels
            .iter()
            .any(|label| label.text == "Local XYZ: 4000, 0, 7000 | K cue")
    );
    assert!(
        remapped
            .labels
            .iter()
            .any(|label| label.text == "Prev target")
    );
    assert!(
        remapped
            .labels
            .iter()
            .any(|label| label.text == "Next target")
    );
    for _ in 1..12 {
        key(&mut keyboard, &ctx, Key::NextBody);
    }
    assert_eq!(
        key(&mut keyboard, &ctx, Key::BodyRoute),
        Outcome::Request(Request::ReviewBodyRoute(bodies[12].id))
    );
    let last = keyboard.frame(&ctx, view());
    assert!(
        last.navigation_cues
            .iter()
            .any(|body| body.id == bodies[12].id)
    );
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e:?}")), before);
}

#[test]
fn changed_body_position_availability_or_identity_refuses_even_with_an_unchanged_stamp() {
    let c = catalogue();
    let w = world();
    let bodies = mining_navigation_bodies(&w, SystemId::AVENOR);
    let before = w.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    for mutation in 0..4 {
        let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
        ui.open(Screen::System);
        let mut ctx = context(&w, &c);
        ctx.navigation_bodies = &bodies;
        key(&mut ui, &ctx, Key::NextBody);
        let painted = ui.frame(&ctx, view());
        let at = point(&painted, &Control::SelectBody(bodies[1].id));
        let mut changed = bodies.clone();
        // Negative provider fixtures; these do not change the actual World or asteroid ledger.
        match mutation {
            0 => changed[1].position_world[0] += 1.0,
            1 => changed[1].can_target = false,
            2 => changed[1].id.ordinal += 100,
            _ => {
                changed.remove(1);
            }
        }
        ctx.navigation_bodies = &changed;
        assert!(matches!(
            ui.handle(Input::Click(at), &painted, &ctx),
            Outcome::Refused(_)
        ));
        assert!(matches!(
            ui.handle(Input::Key(Key::BodyRoute), &painted, &ctx),
            Outcome::Refused(_)
        ));
    }
    assert_eq!(w.save_bytes().unwrap_or_else(|e| panic!("{e:?}")), before);
}

#[test]
fn newly_available_belt_cannot_be_selected_from_an_older_empty_frame() {
    let c = catalogue();
    let w = world();
    let mut ctx = context(&w, &c);
    let mut ui = DockedScreens::new(SystemId::AVENOR, "SH025");
    ui.open(Screen::System);
    let painted = ui.frame(&ctx, view());
    let bodies = mining_navigation_bodies(&w, SystemId::AVENOR);
    ctx.navigation_bodies = &bodies;
    assert!(matches!(
        ui.handle(Input::Key(Key::BodyRoute), &painted, &ctx),
        Outcome::Refused(_)
    ));
    assert_eq!(
        key(&mut ui, &ctx, Key::BodyRoute),
        Outcome::Request(Request::ReviewBodyRoute(bodies[0].id))
    );
}

#[test]
fn galaxy_fact_pages_reach_route_availability_with_mining_facts_present() {
    let world = world();
    let c = catalogue();
    let bodies = mining_navigation_bodies(&world, SystemId::AVENOR);
    let mut ctx = context(&world, &c);
    ctx.navigation_bodies = &bodies;
    let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
    let viewport = Viewport::new(640.0, 360.0).unwrap_or_else(|| panic!("viewport"));
    let first = screens.frame(&ctx, viewport);
    assert!(first.fact_page_rows < 8);
    let mut visible = Vec::new();
    for _ in 0..12 {
        let frame = screens.frame(&ctx, viewport);
        visible.extend(frame.labels.iter().map(|label| label.text.clone()));
        assert_eq!(
            screens.handle(Input::Key(Key::PageNext), &frame, &ctx),
            Outcome::Updated
        );
    }
    assert!(
        visible
            .iter()
            .any(|text| text.starts_with("Route available"))
    );
    assert!(
        visible
            .iter()
            .any(|text| text.starts_with("Local destinations:"))
    );
    let last = screens.frame(&ctx, viewport);
    assert_eq!(screens.scroll, last.fact_last_page);
    assert_eq!(
        screens.handle(Input::Key(Key::PagePrevious), &last, &ctx),
        Outcome::Updated
    );
    assert_ne!(screens.frame(&ctx, viewport).labels, last.labels);
    assert_eq!(
        screens.scroll,
        last.fact_last_page
            .saturating_sub(last.fact_page_rows as usize)
    );
}

#[test]
fn system_fact_pages_do_not_skip_rows_at_minimum_playable_size() {
    let world = world();
    let c = catalogue();
    let bodies = mining_navigation_bodies(&world, SystemId::AVENOR);
    let mut ctx = context(&world, &c);
    ctx.navigation_bodies = &bodies;
    let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
    screens.open(Screen::System);
    let viewport = Viewport::new(640.0, 360.0).unwrap_or_else(|| panic!("viewport"));
    let first = screens.frame(&ctx, viewport);
    assert_eq!(first.fact_page_rows, 4);
    assert!(
        !first
            .labels
            .iter()
            .any(|label| label.text.starts_with("Population:"))
    );
    assert_eq!(
        screens.handle(Input::Key(Key::PageNext), &first, &ctx),
        Outcome::Updated
    );
    let second = screens.frame(&ctx, viewport);
    for fact in [
        "Population:",
        "Gross productivity:",
        "Average radius:",
        "Planet rings:",
    ] {
        assert!(
            second
                .labels
                .iter()
                .any(|label| label.text.starts_with(fact)),
            "{fact}"
        );
    }
    assert_eq!(
        screens.handle(Input::Key(Key::PagePrevious), &second, &ctx),
        Outcome::Updated
    );
    assert_eq!(screens.frame(&ctx, viewport).labels, first.labels);
}

#[test]
fn exhausted_contract_rock_keeps_its_address_but_refuses_a_cue_after_continue() {
    // The earned G12 profile has mined field 5, rock 0 and carried twelve fragments to Renas.
    let before_grading = include_bytes!(
        "../../../../integration/g12-measured-extraction/renas-before-grading.meridian"
    );
    let mut world = World::from_save_bytes(before_grading).unwrap_or_else(|e| panic!("{e:?}"));
    world
        .request_launch(world.snapshot().tick)
        .unwrap_or_else(|e| panic!("{e:?}"));
    world
        .step(meridian_core::FlightInput::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    world
        .request_jump(SystemId::AVENOR, world.snapshot().tick)
        .unwrap_or_else(|e| panic!("{e:?}"));
    for _ in 0..meridian_core::navigation::BASIC_SPOOL_TICKS {
        if world
            .snapshot()
            .navigation
            .is_some_and(|nav| nav.system == SystemId::AVENOR)
        {
            break;
        }
        world
            .step(meridian_core::FlightInput::default())
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    world
        .toggle_auto_docking()
        .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..60_000 {
        if world.current_dock_context().is_some() {
            break;
        }
        world
            .step(meridian_core::FlightInput::default())
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    assert_eq!(
        world.current_dock_context().map(|dock| dock.system()),
        Some(SystemId::AVENOR)
    );
    let bytes = world.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    let cold = World::from_save_bytes(&bytes).unwrap_or_else(|e| panic!("{e:?}"));
    for world in [&world, &cold] {
        let bodies = mining_navigation_bodies(world, SystemId::AVENOR);
        let belt = world
            .mining_belt_snapshot()
            .unwrap_or_else(|| panic!("Avenor belt"));
        let rock = belt.bodies[4];
        assert_eq!((rock.id.original_field(), rock.id.original_rock()), (5, 0));
        assert_eq!(rock.remaining_energy, 0.0);
        assert_eq!(bodies[5].name, "Field 5, rock 0");
        assert_eq!(bodies[5].id.ordinal, u64::from(rock.id.ordinal()));
        assert!(!bodies[5].can_target);
        assert_eq!(
            bodies[5].refusal.as_deref(),
            Some("This asteroid has been depleted")
        );
        assert!(bodies[1].can_target);

        let c = catalogue();
        let mut ctx = context(world, &c);
        ctx.navigation_bodies = &bodies;
        let mut screens = DockedScreens::new(SystemId::AVENOR, "SH025");
        screens.open(Screen::System);
        for _ in 0..5 {
            assert_eq!(key(&mut screens, &ctx, Key::NextBody), Outcome::Updated);
        }
        assert_eq!(
            key(&mut screens, &ctx, Key::BodyRoute),
            Outcome::Refused("This asteroid has been depleted".into())
        );
    }
}

#[test]
fn cold_continue_preserves_all_mining_selection_addresses_and_actual_positions() {
    let w = world();
    let bytes = w.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    let cold = World::from_save_bytes(&bytes).unwrap_or_else(|e| panic!("{e:?}"));
    let cold_before = cold.save_bytes().unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        mining_navigation_bodies(&w, SystemId::AVENOR),
        mining_navigation_bodies(&cold, SystemId::AVENOR)
    );
    assert_eq!(
        cold.save_bytes().unwrap_or_else(|e| panic!("{e:?}")),
        cold_before
    );
}

#[test]
fn historical_trade_card_uses_initial_bids_and_keeps_route_controls_inactive() {
    let world = World::new_commander(24103).unwrap_or_else(|error| panic!("{error}"));
    let before = world.save_bytes().unwrap_or_else(|error| panic!("{error}"));
    let catalogue = catalogue();
    let ctx = context(&world, &catalogue);
    for screen in [Screen::Galaxy, Screen::System] {
        let mut state = DockedScreens::new(SystemId::RENAS, "SH025");
        state.open(screen);
        assert_eq!(key(&mut state, &ctx, Key::TradeBenchmark), Outcome::Updated);
        let frame = state.frame(&ctx, view());
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text.contains("Historical trade: Avenor > Renas"))
        );
        assert!(
            frame
                .labels
                .iter()
                .any(|label| label.text.contains("Direct est. 261.8 CR"))
        );
        assert!(
            frame
                .hits
                .iter()
                .all(|hit| hit.control == Control::Key(Key::Back))
        );
        assert!(
            frame
                .labels
                .iter()
                .all(|label| !label.text.contains("COMMANDER"))
        );
        assert_eq!(key(&mut state, &ctx, Key::Route), Outcome::Ignored);
        assert_eq!(key(&mut state, &ctx, Key::Buy), Outcome::Ignored);
        assert_eq!(key(&mut state, &ctx, Key::PageNext), Outcome::Updated);
        assert_eq!(key(&mut state, &ctx, Key::Confirm), Outcome::Updated);
        assert!(!state.benchmark_open());
        assert_eq!(state.selected_system(), SystemId::RENAS);
    }
    assert_eq!(
        world.save_bytes().unwrap_or_else(|error| panic!("{error}")),
        before
    );
}

#[test]
fn historical_trade_card_scrolls_wrapped_lines_at_minimum_viewport() {
    let world = world();
    let catalogue = catalogue();
    let ctx = context(&world, &catalogue);
    let viewport = Viewport::new(320.0, 240.0).unwrap_or_else(|| panic!("minimum viewport"));
    let mut state = DockedScreens::new(SystemId::RENAS, "SH025");
    assert_eq!(key(&mut state, &ctx, Key::TradeBenchmark), Outcome::Updated);
    let start = state.frame(&ctx, viewport);
    assert!(start.fact_last_page > 0);
    assert_eq!(
        state.handle(Input::Key(Key::PageNext), &start, &ctx),
        Outcome::Updated
    );
    let after = state.frame(&ctx, viewport);
    assert!(
        after
            .labels
            .iter()
            .any(|label| label.text == "Reopen to update.")
    );
    assert!(
        !after
            .labels
            .iter()
            .any(|label| label.text.starts_with("Uses current asks"))
    );
}
