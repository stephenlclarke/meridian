//! Production minimum viewport and cross-hull GPU cache evidence shared by original hulls.
use super::{
    Crop, FORMAT, Gpu, MIN_WINDOW_LOGICAL, SCALE, Target, metal_gpu_for, ok, output_directory,
    write_new,
};
use crate::docked_screens::{Frame, ModelPreview};
use crate::mule_render::showroom::{
    self, Hull,
    minimum_qualification::{self, Frames},
    minimum_rgb,
};
use std::{fmt::Write as _, path::Path};

pub(super) struct Capture<'a> {
    object: &'static str,
    gpu: &'a Gpu,
    target: &'a Target,
    crop: Crop,
    output: &'a Path,
    docked: crate::docked_render::Pass,
    isolated_docked: Option<crate::docked_render::Pass>,
    raw_showroom: bool,
    panes: String,
    measurements: String,
}

impl<'a> Capture<'a> {
    pub(super) fn new(
        gpu: &'a Gpu,
        target: &'a Target,
        output: &'a Path,
        object: &'static str,
    ) -> Self {
        Self::with_showroom_mode(gpu, target, output, object, false)
    }

    pub(super) fn new_raw(
        gpu: &'a Gpu,
        target: &'a Target,
        output: &'a Path,
        object: &'static str,
    ) -> Self {
        Self::with_showroom_mode(gpu, target, output, object, true)
    }

    fn with_showroom_mode(
        gpu: &'a Gpu,
        target: &'a Target,
        output: &'a Path,
        object: &'static str,
        raw_showroom: bool,
    ) -> Self {
        Self {
            object,
            gpu,
            target,
            output,
            crop: Crop {
                origin: wgpu::Origin3d::ZERO,
                extent: target.extent,
            },
            docked: Self::new_docked(gpu, raw_showroom),
            isolated_docked: None,
            raw_showroom,
            panes: String::from("image\tship\tx\ty\twidth\theight\tpitch\troll\tyaw\n"),
            measurements: String::from(
                "image\tship\tgeometry_key\tnonblack_pixels\tminimum_gutter_logical\n",
            ),
        }
    }

    fn new_docked(gpu: &Gpu, raw_showroom: bool) -> crate::docked_render::Pass {
        use crate::docked_render::Pass;
        if raw_showroom {
            ok(Pass::new_raw_showroom(&gpu.device, &gpu.queue, FORMAT))
        } else {
            ok(Pass::new(&gpu.device, &gpu.queue, FORMAT))
        }
    }

    pub(super) fn size(&self) -> [u32; 2] {
        [self.target.extent.width, self.target.extent.height]
    }

    fn frame(&mut self, name: &str, frame: &Frame) -> Vec<u8> {
        self.frame_on(name, frame, false)
    }

    fn frame_on(&mut self, name: &str, frame: &Frame, isolated: bool) -> Vec<u8> {
        let image = format!("{name}.ppm");
        for model in &frame.models {
            let bounds = model.bounds;
            let orientation = model.orientation;
            ok(writeln!(
                self.panes,
                "{image}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                model.object,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                orientation.pitch,
                orientation.roll,
                orientation.yaw
            ));
        }
        let size = self.size();
        let docked = if isolated {
            self.isolated_docked
                .get_or_insert_with(|| Self::new_docked(self.gpu, self.raw_showroom))
        } else {
            &mut self.docked
        };
        ok(docked.prepare(
            &self.gpu.device,
            &self.gpu.queue,
            frame,
            MIN_WINDOW_LOGICAL,
            size,
            None,
        ));
        assert_eq!(
            docked
                .retained_original_hulls()
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
            frame
                .models
                .iter()
                .filter_map(showroom::hull)
                .collect::<Vec<_>>(),
            "retain only the original passes for this visible capture"
        );
        let rgb = self
            .crop
            .capture(self.gpu, self.target, |render| docked.draw_models(render));
        self.crop.save(self.output.join(image), &rgb);
        rgb
    }

    fn own_pixels(&mut self, name: &str, model: &ModelPreview, rgb: &[u8]) -> usize {
        let measured = ok(minimum_rgb::isolated_pane(
            rgb,
            self.size(),
            SCALE,
            model.bounds,
        ));
        ok(writeln!(
            self.measurements,
            "{name}.ppm\t{}\t{}\t{}\t{:.6}",
            model.object, model.geometry_key, measured.nonblack, measured.minimum_gutter_logical
        ));
        measured.nonblack
    }

    // Independent production hull pass, without the docked renderer's cache. The identical
    // pane and orientation must produce exactly the same full target in both routes.
    fn direct(&self, name: &str, model: &ModelPreview, pass: &mut showroom::Pass) -> Vec<u8> {
        assert_eq!(showroom::hull(model), Some(pass.hull()));
        ok(pass.prepare(
            &self.gpu.queue,
            model,
            model.bounds,
            SCALE,
            FORMAT.is_srgb(),
        ));
        assert!(
            pass.assets.shimmer,
            "{} support qualification failed",
            model.object
        );
        let rgb = self
            .crop
            .capture_preview(self.gpu, self.target, pass, false);
        self.crop
            .save(self.output.join(format!("{name}-direct.ppm")), &rgb);
        rgb
    }

    pub(super) fn solo(
        &mut self,
        name: &str,
        frame: &Frame,
        reference: &mut showroom::Pass,
    ) -> Vec<u8> {
        let [model] = frame.models.as_slice() else {
            panic!("expected a single original model")
        };
        let rgb = self.frame(name, frame);
        self.own_pixels(name, model, &rgb);
        ok(minimum_rgb::exact_original(
            &rgb,
            &self.direct(name, model, reference),
            self.size(),
        ));
        rgb
    }

    pub(super) fn comparison(
        &mut self,
        name: &str,
        frame: &Frame,
        alternate: Option<&mut showroom::Pass>,
        selected: &mut showroom::Pass,
    ) -> ([usize; 2], Vec<u8>) {
        let [left, right] = frame.models.as_slice() else {
            panic!("expected two model panes")
        };
        let selected_hull = Some(selected.hull());
        let references = match (showroom::hull(left), showroom::hull(right)) {
            (None, hull) if hull == selected_hull => [None, Some(selected)],
            (hull, None) if hull == selected_hull => [Some(selected), None],
            (left, right) if left == selected_hull && right != selected_hull => {
                [Some(selected), alternate]
            }
            (left, right) if right == selected_hull && left != selected_hull => {
                [alternate, Some(selected)]
            }
            _ => panic!("comparison requires independent pane references for duplicate hulls"),
        };
        self.comparison_by_pane(name, frame, references)
    }

    pub(super) fn comparison_by_pane(
        &mut self,
        name: &str,
        frame: &Frame,
        references: [Option<&mut showroom::Pass>; 2],
    ) -> ([usize; 2], Vec<u8>) {
        let [left, right] = frame.models.as_slice() else {
            panic!("expected two model panes")
        };
        assert!(left.bounds.x + left.bounds.width <= right.bounds.x);
        let combined = self.frame(name, frame);
        let goshawk_cache_check = [left, right].into_iter().any(|model| {
            matches!(
                showroom::hull(model),
                Some(Hull::Explorer | Hull::Mk2 | Hull::Custom)
            )
        });
        let mut images = Vec::with_capacity(2);
        let mut counts = [0; 2];
        for (index, ((model, reference), side)) in [left, right]
            .into_iter()
            .zip(references)
            .zip(["left", "right"])
            .enumerate()
        {
            let mut isolated = frame.clone();
            isolated.models = vec![model.clone()];
            let isolated_name = if left.object == right.object {
                format!("{name}-{side}-{}", model.object)
            } else {
                format!("{name}-{}", model.object)
            };
            let rgb = self.frame_on(&isolated_name, &isolated, true);
            if goshawk_cache_check {
                let shared_cache = self.frame(&format!("{isolated_name}-shared-cache"), &isolated);
                ok(minimum_rgb::exact_original(
                    &shared_cache,
                    &rgb,
                    self.size(),
                ));
            }
            counts[index] = self.own_pixels(&isolated_name, model, &rgb);
            if let Some(reference) = reference {
                ok(minimum_rgb::exact_original(
                    &rgb,
                    &self.direct(&isolated_name, model, reference),
                    self.size(),
                ));
            } else {
                assert!(
                    model.object == "SH025" || showroom::hull(model) == Some(Hull::Medusa),
                    "missing independent original reference: {}",
                    model.object
                );
            }
            images.push(rgb);
        }
        ok(minimum_rgb::exact_pane_union(
            &combined,
            [&images[0], &images[1]],
            self.size(),
        ));
        if goshawk_cache_check {
            let returned = self.frame(&format!("{name}-shared-cache-return"), frame);
            ok(minimum_rgb::exact_original(
                &returned,
                &combined,
                self.size(),
            ));
        }
        println!(
            "{} {name}: full-target exact isolated RGB union at {:?}",
            self.object,
            self.size()
        );
        (counts, combined)
    }

    pub(super) fn finish(self) {
        write_new(self.output.join("model-panes.tsv"), self.panes.as_bytes());
        write_new(
            self.output.join("rgb-measurements.tsv"),
            self.measurements.as_bytes(),
        );
    }
}

pub(super) fn original_pass(gpu: &Gpu, hull: Hull) -> showroom::Pass {
    ok(showroom::Pass::for_hull(
        &gpu.device,
        &gpu.queue,
        FORMAT,
        hull,
    ))
}

pub(super) fn original_pass_raw(gpu: &Gpu, hull: Hull) -> showroom::Pass {
    let assets = std::sync::Arc::new(ok(showroom::Assets::new_raw(
        &gpu.device,
        &gpu.queue,
        FORMAT,
        hull,
    )));
    showroom::Pass::from_assets(&gpu.device, &gpu.queue, assets)
}

#[test]
#[ignore = "Mac owner only: independent SH010 production minimum Showroom RGB evidence"]
fn metal_goshawk_custom_minimum_showroom_model_pass() {
    let output = output_directory("MERIDIAN_SH010_MINIMUM_DIR");
    let gpu = metal_gpu_for("SH010", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH010");
    let mut custom = original_pass(&gpu, Hull::Custom);
    for (pose, Frames { solo, comparison }) in
        minimum_qualification::POSES
            .into_iter()
            .zip(minimum_qualification::station_frames_for(
                "Goshawk Mk II Custom",
            ))
    {
        let [left, right] = comparison.models.as_slice() else {
            panic!("expected native SH025/SH010 Compare")
        };
        assert_eq!(left.object, "SH025");
        assert_eq!(showroom::hull(right), Some(Hull::Custom));
        capture.solo(&format!("{pose}-solo"), &solo, &mut custom);
        capture.comparison(&format!("{pose}-compare"), &comparison, None, &mut custom);
    }
    println!(
        "SH010 minimum Showroom logical={MIN_WINDOW_LOGICAL:?} physical={:?}",
        capture.size()
    );
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: SH010 production cache switch, return and mixed order RGB evidence"]
fn metal_goshawk_custom_cache_switching() {
    let output = output_directory("MERIDIAN_SH010_CACHE_DIR");
    let gpu = metal_gpu_for("SH010", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH010");
    let mut explorer_pass = original_pass(&gpu, Hull::Explorer);
    let mut custom_pass = original_pass(&gpu, Hull::Custom);
    let explorer = minimum_qualification::station_frames().remove(0);
    let custom = minimum_qualification::station_frames_for("Goshawk Mk II Custom").remove(0);
    let original = capture.solo("explorer-before", &explorer.solo, &mut explorer_pass);
    let revised = capture.solo("custom-before", &custom.solo, &mut custom_pass);
    assert!(
        original != revised,
        "distinct original objects rendered identical full-target RGB"
    );
    assert!(original == capture.solo("explorer-return", &explorer.solo, &mut explorer_pass));
    assert!(revised == capture.solo("custom-return", &custom.solo, &mut custom_pass));

    // A renderer-only fixture uses the actual station Compare pane geometry. It is separate
    // from the normal station's SH025 baseline and grants no hull exchange or gameplay state.
    let mut mixed = custom.comparison.clone();
    let [left, right] = mixed.models.as_mut_slice() else {
        panic!("expected mixed model panes")
    };
    let [source] = explorer.solo.models.as_slice() else {
        panic!("expected one Explorer")
    };
    left.object.clone_from(&source.object);
    left.geometry_key.clone_from(&source.geometry_key);
    left.orientation = right.orientation;
    for (name, expected) in [
        ("explorer-custom", [Hull::Explorer, Hull::Custom]),
        ("custom-explorer", [Hull::Custom, Hull::Explorer]),
    ] {
        let [left, right] = mixed.models.as_slice() else {
            panic!("expected mixed model panes")
        };
        assert_eq!(
            [showroom::hull(left), showroom::hull(right)],
            expected.map(Some)
        );
        capture.comparison(name, &mixed, Some(&mut explorer_pass), &mut custom_pass);
        let [left, right] = mixed.models.as_mut_slice() else {
            unreachable!()
        };
        std::mem::swap(&mut left.object, &mut right.object);
        std::mem::swap(&mut left.geometry_key, &mut right.geometry_key);
    }
    assert!(original == capture.solo("explorer-final", &explorer.solo, &mut explorer_pass));
    assert!(revised == capture.solo("custom-final", &custom.solo, &mut custom_pass));
    println!(
        "SH010 cache return and both pane identity orders passed at {:?}",
        capture.size()
    );
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: independent SH009 production minimum Showroom RGB evidence"]
fn metal_goshawk_mk2_minimum_showroom_model_pass() {
    let output = output_directory("MERIDIAN_SH009_MINIMUM_DIR");
    let gpu = metal_gpu_for("SH009", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH009");
    let mut mk2 = original_pass(&gpu, Hull::Mk2);
    let mut report = String::from("pose\tsolo_visible\tleft_visible\tright_visible\tstatus\n");
    let mut first_failure = None;
    let mut completed = 0;
    for (pose, Frames { solo, comparison }) in minimum_qualification::POSES
        .into_iter()
        .zip(minimum_qualification::station_frames_for("Goshawk Mk II"))
    {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let [standalone] = solo.models.as_slice() else {
                panic!("expected one Mk II model")
            };
            let [left, right] = comparison.models.as_slice() else {
                panic!("expected native SH025/SH009 Compare")
            };
            assert_eq!(left.object, "SH025");
            assert_eq!(showroom::hull(right), Some(Hull::Mk2));
            let rgb = capture.solo(&format!("{pose}-solo"), &solo, &mut mk2);
            let solo_count = ok(minimum_rgb::isolated_pane(
                &rgb,
                capture.size(),
                SCALE,
                standalone.bounds,
            ))
            .nonblack;
            let ([left_count, right_count], _) =
                capture.comparison(&format!("{pose}-compare"), &comparison, None, &mut mk2);
            (solo_count, left_count, right_count)
        }));
        completed += 1;
        match outcome {
            Ok((solo_count, left_count, right_count)) => ok(writeln!(
                report,
                "{pose}\t{solo_count}\t{left_count}\t{right_count}\tPASS"
            )),
            Err(failure) => {
                let reason = failure
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| failure.downcast_ref::<&str>().copied())
                    .unwrap_or("unknown qualification failure");
                let reason = reason.replace(['\t', '\r', '\n'], " ");
                ok(writeln!(report, "{pose}\t0\t0\t0\t{reason}"));
                first_failure.get_or_insert(failure);
            }
        }
    }
    write_new(output.join("rgb-qualification.tsv"), report.as_bytes());
    capture.finish();
    assert_eq!(completed, minimum_qualification::POSES.len());
    if let Some(failure) = first_failure {
        std::panic::resume_unwind(failure);
    }
}

#[test]
#[ignore = "Mac owner only: original-hull renderer cache switching and mixed panes"]
fn metal_goshawk_mk2_cache_switching() {
    let output = output_directory("MERIDIAN_SH009_CACHE_DIR");
    let gpu = metal_gpu_for("SH009", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH009");
    let mut explorer_pass = original_pass(&gpu, Hull::Explorer);
    let mut mk2_pass = original_pass(&gpu, Hull::Mk2);
    let explorer = minimum_qualification::station_frames().remove(0);
    let mk2 = minimum_qualification::station_frames_for("Goshawk Mk II").remove(0);
    let original = capture.solo("explorer-before", &explorer.solo, &mut explorer_pass);
    let revised = capture.solo("mk2-before", &mk2.solo, &mut mk2_pass);
    assert!(
        original != revised,
        "distinct original hulls rendered identically"
    );
    assert_eq!(
        original,
        capture.solo("explorer-return", &explorer.solo, &mut explorer_pass)
    );
    assert_eq!(
        revised,
        capture.solo("mk2-return", &mk2.solo, &mut mk2_pass)
    );

    // Renderer-only fixture, with real station pane bounds and independent source-bound passes.
    let mut mixed = mk2.comparison.clone();
    let [left, right] = mixed.models.as_mut_slice() else {
        panic!("expected comparison panes")
    };
    let [source] = explorer.solo.models.as_slice() else {
        panic!("expected one Explorer")
    };
    left.object.clone_from(&source.object);
    left.geometry_key.clone_from(&source.geometry_key);
    left.orientation = right.orientation;
    let mut report = String::from(
        "order\tleft_hull\tright_hull\tleft_visible\tright_visible\tfull_union\tindependent_references\n",
    );
    let mut previous_combined = None;
    for (order, ids, expected) in [
        (
            "explorer-mk2",
            ["SH008", "SH009"],
            [Hull::Explorer, Hull::Mk2],
        ),
        (
            "mk2-explorer",
            ["SH009", "SH008"],
            [Hull::Mk2, Hull::Explorer],
        ),
    ] {
        let [left, right] = mixed.models.as_slice() else {
            panic!("expected two panes")
        };
        assert_eq!(
            [showroom::hull(left), showroom::hull(right)],
            expected.map(Some)
        );
        let ([a, b], combined) =
            capture.comparison(order, &mixed, Some(&mut explorer_pass), &mut mk2_pass);
        // The current composite already matches the exact union of its independently
        // verified panes. The first order must fail that same reference comparison.
        if let Some(previous) = previous_combined.take() {
            assert!(
                previous != combined,
                "the old hull order must fail against the current independent references"
            );
        } else {
            previous_combined = Some(combined);
        }
        ok(writeln!(
            report,
            "{order}\t{}\t{}\t{a}\t{b}\tPASS\tPASS",
            ids[0], ids[1]
        ));
        let [left, right] = mixed.models.as_mut_slice() else {
            unreachable!()
        };
        std::mem::swap(&mut left.object, &mut right.object);
        std::mem::swap(&mut left.geometry_key, &mut right.geometry_key);
    }
    assert_eq!(
        original,
        capture.solo("explorer-final", &explorer.solo, &mut explorer_pass)
    );
    assert_eq!(revised, capture.solo("mk2-final", &mk2.solo, &mut mk2_pass));
    write_new(output.join("rgb-qualification.tsv"), report.as_bytes());
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: joined Mk II/Custom mixed and duplicate pane Metal evidence"]
fn metal_goshawk_mk2_custom_cache_orders() {
    let output = output_directory("MERIDIAN_SH009_CUSTOM_CACHE_DIR");
    let gpu = metal_gpu_for("SH009", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH009");
    let mut mk2_pass = original_pass(&gpu, Hull::Mk2);
    let mut mk2_duplicate = original_pass(&gpu, Hull::Mk2);
    let mut custom_pass = original_pass(&gpu, Hull::Custom);
    let mut custom_duplicate = original_pass(&gpu, Hull::Custom);
    let mk2 = minimum_qualification::station_frames_for("Goshawk Mk II");
    let custom = minimum_qualification::station_frames_for("Goshawk Mk II Custom");
    let mut mixed = mk2[0].comparison.clone();
    let first = capture.solo("mk2-before", &mk2[0].solo, &mut mk2_pass);
    let second = capture.solo("custom-before", &custom[0].solo, &mut custom_pass);
    assert!(first != second, "distinct originals produced identical RGB");
    let mut first_order = None;
    for (name, a, b) in [
        ("mk2-custom", &mk2, &custom),
        ("custom-mk2", &custom, &mk2),
        ("mk2-mk2", &mk2, &mk2),
        ("custom-custom", &custom, &custom),
    ] {
        let [left, right] = mixed.models.as_mut_slice() else {
            panic!("expected two station Compare panes")
        };
        for (pane, pose) in [(left, &a[0]), (right, &b[2])] {
            let [model] = pose.solo.models.as_slice() else {
                panic!("expected one selected hull")
            };
            *pane = ModelPreview {
                bounds: pane.bounds,
                ..model.clone()
            };
        }
        assert_ne!(mixed.models[0].orientation, mixed.models[1].orientation);
        let references = match (
            showroom::hull(&mixed.models[0]),
            showroom::hull(&mixed.models[1]),
        ) {
            (Some(Hull::Mk2), Some(Hull::Custom)) => [Some(&mut mk2_pass), Some(&mut custom_pass)],
            (Some(Hull::Custom), Some(Hull::Mk2)) => [Some(&mut custom_pass), Some(&mut mk2_pass)],
            (Some(Hull::Mk2), Some(Hull::Mk2)) => [Some(&mut mk2_pass), Some(&mut mk2_duplicate)],
            (Some(Hull::Custom), Some(Hull::Custom)) => {
                [Some(&mut custom_pass), Some(&mut custom_duplicate)]
            }
            _ => panic!("unexpected source in Mk II/Custom comparison"),
        };
        // The reference checks deliberately hide each pane in turn, which releases
        // its pass. Measure the immediate swap before those isolated draws.
        let swapped = capture.frame(&format!("{name}-immediate"), &mixed);
        let live = capture.docked.original_view_buffers();
        let (_, combined) = capture.comparison_by_pane(name, &mixed, references);
        ok(minimum_rgb::exact_original(
            &swapped,
            &combined,
            capture.size(),
        ));
        assert!(live.iter().all(Option::is_some));
        assert_ne!(live[0], live[1], "each pane needs its own view buffer");
        match name {
            "mk2-custom" => first_order = Some(capture.docked.original_view_buffers()),
            "custom-mk2" => {
                let Some([mk2, custom]) = first_order.take() else {
                    panic!("missing first mixed order");
                };
                assert_eq!(live, [custom, mk2], "swap must reuse both live GPU passes");
            }
            _ => {}
        }
    }
    assert_eq!(
        first,
        capture.solo("mk2-return", &mk2[0].solo, &mut mk2_pass)
    );
    assert_eq!(
        second,
        capture.solo("custom-return", &custom[0].solo, &mut custom_pass)
    );
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: independent SH016 production minimum Showroom RGB evidence"]
fn metal_mole_miner_minimum_showroom_model_pass() {
    let output = output_directory("MERIDIAN_SH016_MINIMUM_DIR");
    let gpu = metal_gpu_for("SH016", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH016");
    let mut miner = original_pass(&gpu, Hull::MoleMiner);
    assert_eq!(
        miner.assets.vertex_count,
        super::super::MOLE_MINER_FACES as u32 * 3
    );
    for (pose, Frames { solo, comparison }) in minimum_qualification::POSES
        .into_iter()
        .zip(minimum_qualification::station_frames_for("Mole Miner"))
    {
        let [left, right] = comparison.models.as_slice() else {
            panic!("expected SH025/SH016 Compare")
        };
        assert_eq!(left.object, "SH025");
        assert_eq!(showroom::hull(right), Some(Hull::MoleMiner));
        capture.solo(&format!("{pose}-solo"), &solo, &mut miner);
        capture.comparison(&format!("{pose}-compare"), &comparison, None, &mut miner);
    }
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: SH016 original hull cache identity and duplicate panes"]
fn metal_mole_miner_cache_switching() {
    let output = output_directory("MERIDIAN_SH016_CACHE_DIR");
    let gpu = metal_gpu_for("SH016", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH016");
    let mut miner_pass = original_pass(&gpu, Hull::MoleMiner);
    let mut duplicate_pass = original_pass(&gpu, Hull::MoleMiner);
    let mut custom_pass = original_pass(&gpu, Hull::Custom);
    let miner = minimum_qualification::station_frames_for("Mole Miner");
    let custom = minimum_qualification::station_frames_for("Goshawk Mk II Custom");
    let first = capture.solo("miner-before", &miner[0].solo, &mut miner_pass);
    let second = capture.solo("custom-before", &custom[0].solo, &mut custom_pass);
    assert!(first != second, "different hulls produced identical RGB");
    // Renderer-only mixed and duplicate fixtures reuse real station pane bounds.
    let mut mixed = miner[0].comparison.clone();
    for (name, a, b) in [
        ("miner-custom", &miner, &custom),
        ("custom-miner", &custom, &miner),
        ("miner-miner", &miner, &miner),
    ] {
        let [left, right] = mixed.models.as_mut_slice() else {
            panic!("expected two panes")
        };
        for (pane, frame) in [(left, &a[0]), (right, &b[2])] {
            let [model] = frame.solo.models.as_slice() else {
                panic!("expected original model")
            };
            *pane = ModelPreview {
                bounds: pane.bounds,
                ..model.clone()
            };
        }
        assert_ne!(mixed.models[0].orientation, mixed.models[1].orientation);
        if name == "miner-miner" {
            capture.comparison_by_pane(
                name,
                &mixed,
                [Some(&mut miner_pass), Some(&mut duplicate_pass)],
            );
        } else {
            capture.comparison(name, &mixed, Some(&mut custom_pass), &mut miner_pass);
        }
    }
    assert!(first == capture.solo("miner-return", &miner[0].solo, &mut miner_pass));
    assert!(second == capture.solo("custom-return", &custom[0].solo, &mut custom_pass));
    capture.finish();
}
