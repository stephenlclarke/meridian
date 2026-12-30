use super::*;

const ORIGIN: &str = "0 0 0  4 0 0  0 4 0";
const FAN: &str = "1 4 0 0 0  1 0 0  0 1 0  0 0 1  4 0 2 1  0 1 3  0 3 2  1 2 3";

fn run(command: &str) -> ResultOf<String> {
    request(command, &mut Vec::new())
}

#[test]
fn exact_face_segment_and_vertex_distances() -> ResultOf<()> {
    for (point, expected) in [
        ("1 1 2", "1024 256"),
        ("2 -1 0", "16 16"),
        ("-3 -4 0", "25 1"),
        ("4 4 0", "256 32"),
    ] {
        assert_eq!(run(&format!("distance {point} {ORIGIN}"))?, expected);
    }
    assert_eq!(run("distance 0 0 1  0 0 0  0 0 0  0 0 0")?, "1 1");
    let large = Z::from(1) << 140usize;
    assert_eq!(
        run(&format!("distance 1 1 {large} {ORIGIN}"))?,
        format!("{} 256", &large * &large * 256)
    );
    Ok(())
}

#[test]
fn split_tree_keeps_equal_faces_and_original_indices() -> ResultOf<()> {
    let mut indices = Vec::new();
    let faces = (0..16)
        .map(|i| {
            if i % 3 == 0 {
                ORIGIN
            } else {
                "-9 0 0 -8 0 0 -9 1 0"
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(request(&format!("mesh 16 {faces}"), &mut indices)?, "0");
    assert_eq!(
        request("nearest 0 1 1 2", &mut indices)?,
        "1024 256 0 3 6 9 12 15"
    );
    assert_eq!(
        request("nearest 0 -9 0 0", &mut indices)?,
        "0 1 1 2 4 5 7 8 10 11 13 14"
    );
    Ok(())
}

#[test]
fn outward_fans_reject_inverted_duplicate_open_and_unknown_faces() -> ResultOf<()> {
    assert_eq!(run(&format!("fan {FAN}"))?, "");
    for invalid in ["1 3 2", "0 2 1", "1 2 4"] {
        assert!(run(&format!("fan {}", FAN.replace("1 2 3", invalid))).is_err());
    }
    assert_eq!(
        run(&format!(
            "fan {}",
            FAN.replace("4 0 2 1", "3 0 2 1").replace("1 2 3", "")
        )),
        Err("open fan")
    );
    assert!(run("fan 1 0 0").is_err());
    Ok(())
}

#[test]
fn refinement_is_outward_with_negative_coordinates() -> ResultOf<()> {
    let mut meshes = Vec::new();
    request(&format!("mesh 1 {ORIGIN}"), &mut meshes)?;
    let fan = "0 0 1048576  4 0 1048576  0 4 1048576";
    assert_eq!(
        request(&format!("upper 0 5000 1 {fan}"), &mut meshes)?,
        "1021"
    );
    assert_eq!(request(&format!("upper 0 1 1 {fan}"), &mut meshes)?, "1021");
    assert_eq!(
        request(&format!("adaptive 0 1 1 1 1 1048576 1 {fan}"), &mut meshes)?,
        "1021"
    );
    let tri = [[-4, -3, -2], [0, 0, 0], [0, 0, 0]].map(|p| p.map(Z::from));
    assert_eq!(surface::centre(&tri), [-2, -1, -1].map(Z::from));
    assert_eq!(surface::subdivide(tri)[0][1], [-2, -2, -1].map(Z::from));
    Ok(())
}

#[test]
fn directed_fit_retains_first_witness_and_subdivides_across_a_seam() -> ResultOf<()> {
    let mut indices = Vec::new();
    request(&format!("mesh 2 {ORIGIN}  4 0 0 4 4 0 0 4 0"), &mut indices)?;
    assert_eq!(
        request(&format!("directed 0 1 1 {ORIGIN}"), &mut indices)?,
        "0 0 0 0 0 0 0 0"
    );
    // The original dyadic source has twelve bits of midpoint precision.
    // A coarser lattice must be rejected rather than signing a false bound.
    assert_eq!(
        request("directed 0 40 1 0 0 0 4 0 0 4 4 0", &mut indices),
        Err("directed fit exceeds subdivision limit")
    );
    request(
        "mesh 2 0 0 0 4096 0 0 0 4096 0 4096 0 0 4096 4096 0 0 4096 0",
        &mut indices,
    )?;
    let result = request("directed 1 4096 1 0 0 0 4096 0 0 4096 4096 0", &mut indices)?;
    let fields: Vec<_> = result.split_whitespace().collect();
    assert_eq!(fields[0], "0");
    assert_ne!(fields[2], "0");
    assert!(request("directed 0 1 0", &mut indices).is_err());
    assert!(request("directed 0 0 0", &mut indices).is_err());
    Ok(())
}

#[test]
fn route_planes_and_station_motion_preserve_exact_guard() -> ResultOf<()> {
    assert_eq!(run("bounds 2 -1 2 3  4 -5 0")?, "-1 -5 0 4 2 3");
    assert_eq!(run("planes 2 1 2 2 2 1 3 4 0 1 0 0 0")?, "1379");
    assert!(run("planes 1 1 1 1 1 1 0 0 0 1 0 0 0").is_err());
    assert!(run("planes 1 1 1 1 1 1 1 0 0 1 1 1 1").is_err());
    for travel in ["-2 2", "2 -2"] {
        assert_eq!(
            run(&format!(
                "station 1 2 -1 -1 -1 1 1 1 1 2 -1 -1 3 1 1 0 {travel}"
            ))?,
            "979"
        );
    }
    assert_eq!(
        run("station 1 2 -1 -1 -1 1 1 1 1 2 -1 -1 3 1 1 1001/1000 0 0")?,
        "-22"
    );
    Ok(())
}

#[test]
fn ray_and_lip_contacts_reject_edges_and_endpoints() -> ResultOf<()> {
    let slab = "2 0 -1 0 4 -1 0 0 -1 4  0 1 0 4 1 0 0 1 4";
    assert_eq!(run(&format!("inside 1 0 1 {slab}"))?, "1 1");
    for point in ["0 0 0", "1 1 1", "1 2 1", "5 0 5"] {
        assert!(run(&format!("inside {point} {slab}")).is_err());
    }
    assert_eq!(run("weights 0 0 4 0 0 4 1 1")?, "1/2 1/4 1/4");
    assert_eq!(run("weights 0 0 4 0 1 0 1 1")?, "");
    assert_eq!(
        run(&format!("lip {ORIGIN} 0 1 0 1 -1 1"))?,
        "1/2 1 1 0 1/2 1/4 1/4"
    );
    for travel in ["0 1", "0 0", "-1 0"] {
        assert!(run(&format!("lip {ORIGIN} 0 1 0 1 {travel}")).is_err());
    }
    Ok(())
}

#[test]
fn rejects_malformed_commands() {
    for line in [
        "",
        "not-an-operation",
        "mesh 0",
        "mesh 1000001",
        "mesh 1",
        "mesh abc",
        "nearest 1 0 0 0",
        "bounds 0",
        "bounds 1 0 0 0 junk",
        "bounds 1 1/0 2 3",
    ] {
        assert!(run(line).is_err(), "{line}");
    }
}

#[test]
fn tetra_interior_excludes_boundary_and_flat_cells() -> ResultOf<()> {
    for last in ["0 0 4", "0 0 -4"] {
        let inner = if last.ends_with("-4") {
            "1 1 -1"
        } else {
            "1 1 1"
        };
        assert_eq!(run(&format!("tetra {ORIGIN} {last} {inner}"))?, "1");
    }
    for last in ["0 0 4 1 1 0", "0 0 4 1 1 2", "0 0 4 1 1 3", "0 0 0 1 1 1"] {
        assert_eq!(run(&format!("tetra {ORIGIN} {last}"))?, "0");
    }
    Ok(())
}

#[test]
fn lower_bound_is_strict_across_all_faces() {
    let command = |mm| {
        run(&format!(
            "lower 1 1 2 4 {mm} 2 0 0 -1 4 0 -1 0 4 -1 {ORIGIN}"
        ))
    };
    assert!(command(499).is_ok());
    assert!(command(500).is_err());
    assert!(command(501).is_err());
    assert!(run("lower 0 0 0 1 1 0").is_err());
}

#[test]
fn a_rejected_mesh_never_reserves_an_index() -> io::Result<()> {
    let lines = format!("mesh 1 {ORIGIN} extra\nmesh 1 {ORIGIN}\nnearest 0 1 1 2\n");
    let mut result = Vec::new();
    serve(lines.as_bytes(), &mut result)?;
    assert_eq!(result, b"error unexpected fields\nok 0\nok 1024 256 0\n");
    Ok(())
}

#[test]
fn binary64_receipts_round_only_at_the_requested_grid() -> ResultOf<()> {
    let one = 1_f64.to_bits();
    let half = 0.5_f64.to_bits();
    let triangle = format!("0 0 0 {one} 0 0 0 {one} 0");
    let mut indices = Vec::new();
    assert_eq!(request(&format!("grid 1 {triangle}"), &mut indices)?, "0");
    let patch = format!("0 0 0 {half} 0 0 0 {half} 0");
    for op in ["upper-bits 0 100", "adaptive-bits 0 100 0"] {
        assert_eq!(request(&format!("{op} 1 {patch}"), &mut indices)?, "21");
    }
    assert_eq!(run("project 1/2 1 0 1/4 1 0")?, "9/8");
    let source = format!("3 {triangle}");
    let line = format!("report {one} {source} {source} 1 0 1 2 1 0 1 2");
    assert_eq!(run(&line)?, "0 0 0 0 0 0 0 0 0 1 0 1 0 0 0");
    assert!(run(&line.replace("0 1 2", "0 1 3")).is_err());
    assert!(run(&format!("grid 1 0 0 {} {patch}", f64::NAN.to_bits())).is_err());
    assert!(run(&format!("fan-bits 3 {triangle} 1 0 1 2")).is_err());
    Ok(())
}

#[test]
fn rational_contacts_share_units_without_rounding() -> ResultOf<()> {
    assert_eq!(run("planes 1 1 2/3 1/4 0 1 1 0 0 1 1/6 0 0")?, "479");
    assert_eq!(
        run("tetra 0 0 0 1/2 0 0 0 1/3 0 0 0 1/5 1/20 1/20 1/20")?,
        "1"
    );
    assert!(run("planes 1 1 2/0 0 0 1 1 0 0 1 0 0 0").is_err());
    Ok(())
}
