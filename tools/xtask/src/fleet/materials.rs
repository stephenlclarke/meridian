//! Independent SH012 / SH019 source, GPU grid and whole-hull material checks.
use super::*;
use serde_json::json;
use std::collections::BTreeSet;
mod shimmer;
#[cfg(test)]
mod tests;
mod visible;
const RAW: [[u8; 3]; 2] = [[116, 191, 204], [185, 235, 217]];
const STYLED: [[u8; 3]; 2] = [[100, 175, 188], [100, 150, 132]];
struct FaceColour {
    face: usize,
    colour: usize,
}
fn source(id: &str, styled: bool) -> Result<(Vec<FaceColour>, Value)> {
    let (magic, marker, count) = match id {
        "SH012" => (b"SBLRVIZ1", u32::MAX, 1240),
        "SH019" => (b"SH019VZ1", 3, 1216),
        _ => return Err("unknown material hull".into()),
    };
    let folder = root().join("assets/fleet").join(id.to_lowercase());
    let resource = fs::read(folder.join("resource.toml"))?;
    let design = &model(&resource)?["design"];
    let packed = fs::read(folder.join("visual.bin"))?;
    let n = array(&design["faces"])?.len();
    if packed.len() != 16 + 168 * n
        || &packed[..8] != magic
        || packed[8..12] != u32::try_from(3 * n)?.to_le_bytes()
        || packed[12..16] != 56u32.to_le_bytes()
        || array(&design["faceMaterials"])?.len() != n
        || array(&design["faceTextures"])?.len() != n
    {
        return Err("visual header, face or corner count mismatch".into());
    }
    let mut faces = Vec::new();
    for (i, triangle) in packed[16..].as_chunks::<168>().0.iter().enumerate() {
        let material = &design["materials"][index(&design["faceMaterials"][i])?];
        let mapping = &design["faceTextures"][i];
        let bytes = u32::try_from(index(&material["colour"])?)?.to_be_bytes();
        let t = mapping["texture"].as_i64().ok_or("texture")?;
        let slot = if t == -1 { marker } else { u32::try_from(t)? };
        let glow = u32::from(material["emissive"].as_bool().ok_or("emissive")?);
        for (j, row) in triangle.as_chunks::<56>().0.iter().enumerate() {
            let uv: [f64; 2] = serde_json::from_value(mapping["uv"][j].clone())?;
            if row[48..52] != slot.to_le_bytes()
                || row[52..] != glow.to_le_bytes()
                || row[24..40]
                    != *bytes
                        .map(|b| ((f64::from(b) / 255.) as f32).to_le_bytes())
                        .as_flattened()
                || row[40..48] != *uv.map(|x| (x as f32).to_le_bytes()).as_flattened()
            {
                return Err(format!("{id} face {i} corner {j} material mismatch").into());
            }
        }
        if t == -1 {
            let colour = RAW
                .iter()
                .position(|c| bytes[..3] == *c)
                .ok_or("unknown original colour")?;
            faces.push(FaceColour { face: i, colour })
        }
    }
    if faces.len() != count {
        return Err("wrong unmapped face count".into());
    }
    let mut report = json!({"sourceSha256":sha(&resource),"visualSha256":sha(&packed)});
    if styled {
        report["styledFaceCount"] = json!(count);
        report["colours"]=json!([0,1].map(|j|json!({"raw":RAW[j],"styled":STYLED[j],"faces":faces.iter().filter(|f|f.colour==j).count()})));
    } else {
        report["sourceFaces"] = json!(count)
    }
    Ok((faces, report))
}
fn pixels(ppm: &[u8], width: usize, height: usize) -> Result<&[[u8; 3]]> {
    let bytes = ppm
        .strip_prefix(format!("P6\n{width} {height}\n255\n").as_bytes())
        .ok_or("invalid PPM header")?;
    if bytes.len() != width * height * 3 {
        return Err("invalid PPM size".into());
    }
    Ok(bytes.as_chunks::<3>().0)
}
fn receipt(path: &Path, header: &str, count: usize) -> Result<Vec<String>> {
    let text = fs::read_to_string(path)?;
    let mut rows = text.lines();
    if rows.next() != Some(header) || rows.clone().count() != count {
        return Err("incomplete receipt".into());
    }
    Ok(rows.map(String::from).collect())
}
fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("{r},{g},{b}")
}
fn grid(dir: &Path, id: &str, faces: &[FaceColour], styled: bool) -> Result<()> {
    let (prefix, header) = if styled {
        (
            "styled-",
            "source_face\tx\ty\tsource_raw_rgb\tstyled_expected_rgb\tactual_rgb",
        )
    } else {
        ("", "source_face\tx\ty\traw_expected_rgb\tactual_rgb")
    };
    let path = dir.join(format!("{id}-{prefix}material-faces"));
    let ppm = fs::read(path.with_extension("ppm"))?;
    let image = pixels(&ppm, 320, 256)?;
    let rows = receipt(&path.with_extension("tsv"), header, faces.len())?;
    for (i, (item, row)) in faces.iter().zip(rows).enumerate() {
        let x = i % 40 * 8 + 4;
        let y = i / 40 * 8 + 4;
        let raw = RAW[item.colour];
        let expected = if styled { STYLED[item.colour] } else { raw };
        let mut line = format!("{}\t{x}\t{y}\t{}\t{}", item.face, rgb(raw), rgb(expected));
        if styled {
            line.push('\t');
            line.push_str(&rgb(expected))
        }
        if line != row || image[y * 320 + x] != expected {
            return Err(format!("{id} face {} receipt or pixel mismatch", item.face).into());
        }
    }
    Ok(())
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (kind, flags) = args.split_first().ok_or("materials raw|styled")?;
    let styled = match kind.as_str() {
        "raw" => false,
        "styled" => true,
        "shimmer" => return shimmer::run(flags),
        _ => return Err("select raw or styled".into()),
    };
    let (mut evidence, mut cache) = (None, None);
    let mut iter = flags.iter();
    while let Some(flag) = iter.next() {
        let dest = match flag.as_str() {
            "--evidence" => &mut evidence,
            "--cache-evidence" if styled => &mut cache,
            _ => return Err("unknown material argument".into()),
        };
        if dest
            .replace(Path::new(iter.next().ok_or("missing evidence directory")?))
            .is_some()
        {
            return Err("duplicate argument".into());
        }
    }
    let mut seen = BTreeSet::new();
    let mut report = json!({});
    for id in ["SH012", "SH019"] {
        let (faces, mut data) = source(id, styled)?;
        if let Some(dir) = evidence {
            grid(dir, id, &faces, styled)?;
            data[if styled {
                "verifiedStyledGpuFaces"
            } else {
                "verifiedRawGpuFaces"
            }] = json!(faces.len())
        }
        if let Some(dir) = cache {
            data["visibleStyledPixels"] = json!(visible::verify(dir, id, &mut seen)?)
        }
        report[id] = data;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
