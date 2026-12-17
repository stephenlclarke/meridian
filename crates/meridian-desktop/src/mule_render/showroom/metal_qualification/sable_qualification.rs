//! SH012 production minimum viewport and cross-hull GPU cache evidence.
use super::{
    MIN_WINDOW_LOGICAL, Target,
    custom_qualification::{Capture, original_pass},
    metal_gpu_for, output_directory,
};
use crate::mule_render::showroom::{
    self, Hull,
    minimum_qualification::{self, Frames},
};

#[test]
#[ignore = "Mac owner only: independent SH012 production minimum Showroom RGB evidence"]
fn metal_sable_liner_minimum_showroom_model_pass() {
    let output = output_directory("MERIDIAN_SH012_MINIMUM_DIR");
    let gpu = metal_gpu_for("SH012", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH012");
    let mut sable_liner = original_pass(&gpu, Hull::SableLiner);
    for (pose, Frames { solo, comparison }) in minimum_qualification::POSES
        .into_iter()
        .zip(minimum_qualification::station_frames_for("Sable Liner"))
    {
        let [left, right] = comparison.models.as_slice() else {
            panic!("expected native SH025/SH012 Compare")
        };
        assert_eq!(left.object, "SH025");
        assert_eq!(showroom::hull(right), Some(Hull::SableLiner));
        capture.solo(&format!("{pose}-solo"), &solo, &mut sable_liner);
        capture.comparison(
            &format!("{pose}-compare"),
            &comparison,
            None,
            &mut sable_liner,
        );
    }
    println!(
        "SH012 minimum Showroom logical={MIN_WINDOW_LOGICAL:?} physical={:?}",
        capture.size()
    );
    capture.finish();
}

#[test]
#[ignore = "Mac owner only: SH012 production cache switch, return and mixed order RGB evidence"]
fn metal_sable_liner_cache_switching() {
    let output = output_directory("MERIDIAN_SH012_CACHE_DIR");
    let gpu = metal_gpu_for("SH012", false);
    let target = Target::new(&gpu.device, MIN_WINDOW_LOGICAL);
    let mut capture = Capture::new(&gpu, &target, &output, "SH012");
    let mut explorer_pass = original_pass(&gpu, Hull::Explorer);
    let mut sable_liner_pass = original_pass(&gpu, Hull::SableLiner);
    let explorer = minimum_qualification::station_frames().remove(0);
    let sable_liner = minimum_qualification::station_frames_for("Sable Liner").remove(0);
    let original = capture.solo("explorer-before", &explorer.solo, &mut explorer_pass);
    let revised = capture.solo(
        "sable_liner-before",
        &sable_liner.solo,
        &mut sable_liner_pass,
    );
    assert!(
        original != revised,
        "distinct original objects rendered identical full-target RGB"
    );
    assert!(original == capture.solo("explorer-return", &explorer.solo, &mut explorer_pass));
    assert!(
        revised
            == capture.solo(
                "sable_liner-return",
                &sable_liner.solo,
                &mut sable_liner_pass
            )
    );

    // A renderer-only fixture uses the actual station Compare pane geometry. It is separate
    // from the normal station's SH025 baseline and grants no hull exchange or gameplay state.
    let mut mixed = sable_liner.comparison.clone();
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
        ("explorer-sable_liner", [Hull::Explorer, Hull::SableLiner]),
        ("sable_liner-explorer", [Hull::SableLiner, Hull::Explorer]),
    ] {
        let [left, right] = mixed.models.as_slice() else {
            panic!("expected mixed model panes")
        };
        assert_eq!(
            [showroom::hull(left), showroom::hull(right)],
            expected.map(Some)
        );
        capture.comparison(
            name,
            &mixed,
            Some(&mut explorer_pass),
            &mut sable_liner_pass,
        );
        let [left, right] = mixed.models.as_mut_slice() else {
            unreachable!()
        };
        std::mem::swap(&mut left.object, &mut right.object);
        std::mem::swap(&mut left.geometry_key, &mut right.geometry_key);
    }
    assert!(original == capture.solo("explorer-final", &explorer.solo, &mut explorer_pass));
    assert!(
        revised
            == capture.solo(
                "sable_liner-final",
                &sable_liner.solo,
                &mut sable_liner_pass
            )
    );
    // Qualify all three registered originals, including the sibling cache transition.
    let mut custom_pass = original_pass(&gpu, Hull::Custom);
    let custom = minimum_qualification::station_frames_for("Goshawk Mk II Custom").remove(0);
    let custom_rgb = capture.solo("custom-before", &custom.solo, &mut custom_pass);
    assert!(original != custom_rgb && revised != custom_rgb);
    assert!(
        revised
            == capture.solo(
                "sable_liner-after-custom",
                &sable_liner.solo,
                &mut sable_liner_pass
            )
    );
    let mut mixed = sable_liner.comparison.clone();
    let [left, right] = mixed.models.as_mut_slice() else {
        panic!("expected mixed model panes")
    };
    let [source] = custom.solo.models.as_slice() else {
        panic!("expected one Custom")
    };
    left.object.clone_from(&source.object);
    left.geometry_key.clone_from(&source.geometry_key);
    left.orientation = right.orientation;
    for (name, expected) in [
        ("custom-sable_liner", [Hull::Custom, Hull::SableLiner]),
        ("sable_liner-custom", [Hull::SableLiner, Hull::Custom]),
    ] {
        let [left, right] = mixed.models.as_slice() else {
            panic!("expected mixed model panes")
        };
        assert_eq!(
            [showroom::hull(left), showroom::hull(right)],
            expected.map(Some)
        );
        capture.comparison(name, &mixed, Some(&mut custom_pass), &mut sable_liner_pass);
        let [left, right] = mixed.models.as_mut_slice() else {
            unreachable!()
        };
        std::mem::swap(&mut left.object, &mut right.object);
        std::mem::swap(&mut left.geometry_key, &mut right.geometry_key);
    }
    assert!(custom_rgb == capture.solo("custom-final", &custom.solo, &mut custom_pass));
    assert!(
        revised
            == capture.solo(
                "sable_liner-final-after-custom",
                &sable_liner.solo,
                &mut sable_liner_pass
            )
    );
    println!(
        "SH012 cache return and both pane identity orders passed at {:?}",
        capture.size()
    );
    capture.finish();
}
