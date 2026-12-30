use super::*;
use visible::*;
#[test]
fn source_colours_and_grid_receipts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    for (id, glazing) in [("SH012", 984), ("SH019", 960)] {
        let (faces, _) = source(id, true)?;
        assert_eq!(faces.iter().filter(|f| f.colour == 0).count(), glazing);
        assert_eq!(faces.iter().filter(|f| f.colour == 1).count(), 256);
        for styled in [false, true] {
            let prefix = if styled { "styled-" } else { "" };
            let file = dir.join(format!("{id}-{prefix}material-faces"));
            let header = if styled {
                "source_face\tx\ty\tsource_raw_rgb\tstyled_expected_rgb\tactual_rgb\n"
            } else {
                "source_face\tx\ty\traw_expected_rgb\tactual_rgb\n"
            };
            let mut rows = header.to_owned();
            let mut image = b"P6\n320 256\n255\n".to_vec();
            let n = image.len();
            image.resize(n + 3 * 320 * 256, 0);
            for (i, f) in faces.iter().enumerate() {
                let (x, y) = (4 + 8 * (i % 40), 4 + 8 * (i / 40));
                let raw = RAW[f.colour];
                let colour = if styled { STYLED[f.colour] } else { raw };
                let offset = n + 3 * (320 * y + x);
                image[offset..offset + 3].copy_from_slice(&colour);
                let mid = if styled {
                    format!("{}\t", rgb(colour))
                } else {
                    String::new()
                };
                rows += &format!("{}\t{x}\t{y}\t{}\t{mid}{}\n", f.face, rgb(raw), rgb(colour));
            }
            let ppm = file.with_extension("ppm");
            let tsv = file.with_extension("tsv");
            fs::write(&ppm, &image)?;
            fs::write(&tsv, header)?;
            assert!(grid(dir, id, &faces, styled).is_err());
            fs::write(&tsv, rows.replacen("116,191,204", "0,0,0", 1))?;
            assert!(grid(dir, id, &faces, styled).is_err());
            fs::write(&tsv, rows)?;
            grid(dir, id, &faces, styled)?;
            for rgb in [RAW[faces[0].colour], [0; 3]] {
                if !styled && rgb != [0; 3] {
                    continue;
                }
                let offset = n + 3 * 1284;
                image[offset..offset + 3].copy_from_slice(&rgb);
                fs::write(&ppm, &image)?;
                assert!(grid(dir, id, &faces, styled).is_err());
            }
        }
    }
    Ok(())
}
fn captures(dir: &Path, id: &str, donor: &str) -> Result<()> {
    let masks = masks()?;
    let mut rows = "pose\tstyled_glazing_pixels\tstyled_emitter_pixels\n".to_owned();
    for pose in POSES {
        let mut image = vec![[0; 3]; W * H];
        for (plane, rgb) in PLANES.into_iter().zip([[64; 3], STYLED[0], STYLED[1]]) {
            let mask = decode(&masks["poses"][donor][pose][plane])?;
            for (i, pixel) in image.iter_mut().enumerate() {
                if mask[i / 8] & (1 << (i % 8)) != 0 {
                    *pixel = rgb
                }
            }
        }
        let [a, b] = STYLED.map(|rgb| image.iter().filter(|&&c| c == rgb).count());
        rows += &format!("{pose}\t{a}\t{b}\n");
        let mut raw = format!("P6\n{W} {H}\n255\n").into_bytes();
        raw.extend_from_slice(image.as_flattened());
        fs::write(dir.join(format!("{id}-{pose}-styled-solid.ppm")), raw)?;
    }
    fs::write(dir.join(format!("{id}-styled-visible.tsv")), rows)?;
    Ok(())
}
#[test]
fn whole_hull_pose_count_location_and_occupancy() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut seen = BTreeSet::new();
    for (id, counts) in [("SH019", [1738, 510]), ("SH012", [2485, 675])] {
        captures(dir, id, id)?;
        assert_eq!(visible::verify(dir, id, &mut seen)?, counts);
    }
    let rejects = |kind: &str| -> Result<()> {
        let err = visible::verify(dir, "SH019", &mut BTreeSet::new())
            .err()
            .ok_or("accepted changed capture")?;
        assert!(err.to_string().contains(kind), "{err}");
        Ok(())
    };
    captures(dir, "SH012", "SH019")?;
    assert!(visible::verify(dir, "SH012", &mut seen).is_err());
    captures(dir, "SH019", "SH012")?;
    rejects("profile")?;
    captures(dir, "SH019", "SH019")?;
    let front = dir.join("SH019-front-styled-solid.ppm");
    let oblique = dir.join("SH019-oblique-styled-solid.ppm");
    let aft = dir.join("SH019-aft-styled-solid.ppm");
    let receipt = dir.join("SH019-styled-visible.tsv");
    let rows = fs::read_to_string(&receipt)?;
    let original = fs::read(&front)?;
    let side = fs::read(&oblique)?;
    fs::write(&receipt, rows.replace("316", "317"))?;
    rejects("receipt")?;
    fs::write(
        &receipt,
        rows.replace("front\t316", "front\t320")
            .replace("oblique\t320", "oblique\t316"),
    )?;
    fs::write(&front, &side)?;
    fs::write(&oblique, &original)?;
    rejects("centre")?;
    fs::write(&receipt, rows)?;
    fs::write(&front, &original)?;
    rejects("duplicated")?;
    fs::write(&oblique, side)?;
    fs::write(&front, b"P6\n2 1\n255\nabcdef")?;
    rejects("PPM")?;
    let offset = original.len() - 3 * W * H;
    for impostor in [false, true] {
        let mut changed = original.clone();
        let image = changed[offset..].as_chunks_mut::<3>().0;
        let mut count = 0;
        for p in &mut *image {
            if *p == [64; 3] {
                *p = [0; 3];
                count += 1
            }
        }
        if impostor {
            for i in [131 * W + 851, 232 * W + 1012]
                .into_iter()
                .chain((131..=232).flat_map(|y| (851..=1012).map(move |x| y * W + x)))
            {
                if image[i] == [0; 3] {
                    image[i] = [64; 3];
                    count -= 1;
                    if count == 0 {
                        break;
                    }
                }
            }
        }
        fs::write(&front, &changed)?;
        rejects(if impostor {
            "silhouette occupancy"
        } else {
            "coverage"
        })?;
    }
    fs::write(&front, original)?;
    let mut raw = fs::read(&aft)?;
    let image = raw[offset..].as_chunks_mut::<3>().0;
    let mut pairs = 0;
    for i in 0..135 * W + 932 {
        let j = 2 * (135 * W + 932) - i;
        if image[i] == [64; 3] && image[j] == [64; 3] {
            image[i] = [1; 3];
            image[j] = [1; 3];
            pairs += 1;
            if pairs == 255 {
                break;
            }
        }
    }
    assert_eq!(pairs, 255);
    for p in image {
        if *p == STYLED[1] {
            *p = [64; 3]
        } else if *p == [1; 3] {
            *p = STYLED[1]
        }
    }
    fs::write(aft, raw)?;
    rejects("emitter occupancy")
}
