//! Rebuild the Medusa artwork from its pinned design. Publish only verified outputs.
pub(crate) mod icon;
mod image;
mod math;
mod raster;
mod shade;
#[cfg(test)]
mod tests;
use crate::{
    Result, array, fleet, index, num, root, string,
    vectors::{face, point},
};
use math::*;
use raster::Raster;
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};
type V = [f32; 3];
const SIZE: usize = 1536;
fn verify(data: &[u8], entry: &Value, name: &str) -> Result<()> {
    if data.len() != index(&entry["bytes"])? || fleet::sha(data) != entry["sha256"] {
        return Err(format!("branding content mismatch: {name}").into());
    }
    Ok(())
}
fn source() -> Result<(Value, Vec<u8>)> {
    let manifest: Value =
        serde_json::from_slice(&fs::read(root().join("assets/branding/manifest.json"))?)?;
    let source = &manifest["source"];
    let path = string(&source["localInput"])?;
    let mut mesh = Vec::new();
    flate2::read::MultiGzDecoder::new(fs::File::open(root().join(path))?).read_to_end(&mut mesh)?;
    verify(&mesh, source, path)?;
    Ok((manifest, mesh))
}
fn render(mesh: &[u8], manifest: &Value, binary: &Path) -> Result<Vec<u8>> {
    let design = &fleet::model(mesh)?["design"];
    let points = array(&design["vertices"])?
        .iter()
        .map(|v| Ok(point(v)?.map(|x| x as f32)))
        .collect::<Result<Vec<_>>>()?;
    let mut faces = Vec::new();
    let mut materials = Vec::new();
    let mut used = vec![false; points.len()];
    let mat = array(&design["faceMaterials"])?;
    if array(&design["faces"])?.len() != mat.len() {
        return Err("missing face materials".into());
    }
    for (v, m) in array(&design["faces"])?.iter().zip(mat) {
        let m = index(m)?;
        if m == 6 {
            continue;
        }
        if m > 5 {
            return Err("invalid hull material".into());
        }
        let f = face(v, points.len())?;
        for j in f {
            used[j] = true;
        }
        faces.push(f);
        materials.push(m as u8);
    }
    let mut remap = vec![0; points.len()];
    let mut solid = Vec::new();
    for (i, p) in points.into_iter().enumerate() {
        if used[i] {
            remap[i] = solid.len();
            solid.push(p)
        }
    }
    for f in &mut faces {
        *f = f.map(|j| remap[j]);
    }
    let a = &manifest["cameraEulerRadians"];
    let c = camera([num(&a[0])?, num(&a[1])?, num(&a[2])?]);
    let xyz = project(&solid, &c, SIZE as f32);
    if xyz.iter().any(|p| {
        p[..2]
            .iter()
            .any(|v| !(85.0..SIZE as f32 - 85.).contains(v))
    }) {
        return Err("hull outside camera margin".into());
    }
    let r = raster::draw(binary, SIZE, &xyz, &faces)?;
    let normals = normals(&solid, &faces);
    let (halo, sq) = image::field(&r);
    let mut data = Vec::with_capacity(SIZE * SIZE * 4);
    for (i, &hit) in r.hit.iter().enumerate() {
        let x = (i % SIZE) as f32;
        let y = (i / SIZE) as f32;
        let colour = if let Ok(j) = usize::try_from(hit) {
            let f = *faces.get(j).ok_or("unknown triangle")?;
            let local = unit(interpolate(&normals, f, r.bary[i]));
            let mut n = rotate(local, &c);
            if n[2] < 0. {
                n = n.map(|v| -v);
            }
            shade::shade(
                interpolate(&solid, f, r.bary[i]),
                local,
                n,
                materials[j],
                image::shadow(&r.depth, i),
                image::edge(&sq, i),
            )
        } else {
            image::background(x, y, halo[i])
        };
        data.extend_from_slice(&image::rgba(x, y, colour));
    }
    Ok(data)
}
fn package(
    dir: &Path,
    compiler: &str,
    mut exec: impl FnMut(&str, &[&str]) -> Result<()>,
) -> Result<()> {
    const PNG: &str = "meridian.png";
    fs::create_dir(dir.join("Meridian.iconset"))?;
    exec(
        "magick",
        &[
            "-size",
            "1536x1536",
            "-depth",
            "8",
            "RGBA:medusa.rgba",
            "-resize",
            "1254x1254",
            "PNG32:medusa-source.png",
        ],
    )?;
    exec(
        "magick",
        &[
            "medusa-source.png",
            "-resize",
            "1024x1024",
            "-strip",
            "PNG32:meridian.png",
        ],
    )?;
    exec(
        "magick",
        &[
            PNG,
            "-resize",
            "64x64",
            "-depth",
            "8",
            "RGBA:meridian-window.rgba",
        ],
    )?;
    for size in [16, 32, 128, 256, 512] {
        for (w, suffix) in [(size, ""), (2 * size, "@2x")] {
            exec(
                "magick",
                &[
                    PNG,
                    "-resize",
                    &format!("{w}x{w}"),
                    &format!("PNG32:Meridian.iconset/icon_{size}x{size}{suffix}.png"),
                ],
            )?;
        }
    }
    exec(
        "iconutil",
        &["-c", "icns", "Meridian.iconset", "-o", "meridian.icns"],
    )?;
    exec(
        "magick",
        &[
            PNG,
            "-define",
            "icon:auto-resize=256,64,48,32,16",
            "meridian.ico",
        ],
    )?;
    fs::write(dir.join("meridian.rc"), "1 ICON \"meridian.ico\"\n")?;
    exec(compiler, &["/fo", "meridian.res", "meridian.rc"])
}
fn outputs(m: &Value, publish: Option<(&Path, &Path)>) -> Result<()> {
    let entries = m["outputs"].as_object().ok_or("invalid icons")?;
    let mut files = Vec::new();
    for name in [
        "meridian.png",
        "meridian-window.rgba",
        "meridian.icns",
        "meridian.res",
    ] {
        let pin = entries.get(name).ok_or("missing icon")?;
        let path = match publish {
            None => root().join(string(&pin["path"])?),
            Some((dir, _)) => dir.join(name),
        };
        let data = fs::read(path)?;
        verify(&data, pin, name)?;
        files.push((name, data));
    }
    if entries.len() != files.len() {
        return Err("unexpected icon".into());
    }
    if let Some((_, dest)) = publish {
        fs::create_dir(dest)?;
        for (name, bytes) in files {
            fs::write(dest.join(name), bytes)?;
        }
    }
    Ok(())
}
pub fn exercise(dir: &Path, compiler: &Path, coverage: bool) -> Result<()> {
    let (m, mesh) = source()?;
    let binary = raster::build(dir, compiler, coverage)?;
    raster::guard(&binary)?;
    let raw = render(&mesh, &m, &binary)?;
    if raw.len() != index(&m["render"]["bytes"])? {
        return Err("wrong image size".into());
    }
    for (x, y, expected) in [
        (0, 0, [0u8; 4]),
        (768, 768, [113, 120, 126, 255]),
        (1160, 500, [120, 116, 107, 255]),
        (760, 1400, [9, 14, 24, 255]),
    ] {
        let i = 4 * (x + y * SIZE);
        if raw[i..i + 4]
            .iter()
            .zip(expected)
            .any(|(a, b)| a.abs_diff(b) > if i == 0 { 0 } else { 2 })
        {
            return Err("Medusa colour probe failed".into());
        }
    }
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        verify(&raw, &m["render"], "medusa.rgba")?;
    }
    Ok(())
}
pub fn run(args: &[String]) -> Result<()> {
    let (m, mesh) = source()?;
    let (dest, compiler) = match args {
        [v] if v == "--verify" => return outputs(&m, None),
        [v] if !v.starts_with('-') => (v, "llvm-rc"),
        [v, k, c] if !v.starts_with('-') && k == "--llvm-rc" => (v, c.as_str()),
        _ => return Err("branding --verify | NEW_DIRECTORY [--llvm-rc PATH]".into()),
    };
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let binary = raster::build(dir, Path::new("clang++"), false)?;
    let raw = render(&mesh, &m, &binary)?;
    verify(&raw, &m["render"], "medusa.rgba")?;
    fs::write(dir.join("medusa.rgba"), raw)?;
    let absolute = if Path::new(compiler).components().count() > 1 {
        std::path::absolute(compiler)?
    } else {
        PathBuf::from(compiler)
    };
    package(
        dir,
        absolute.to_str().ok_or("invalid compiler")?,
        |prog, args| {
            if !Command::new(prog)
                .args(args)
                .current_dir(dir)
                .status()?
                .success()
            {
                return Err(format!("{prog} failed").into());
            }
            Ok(())
        },
    )?;
    outputs(&m, Some((dir, Path::new(dest))))
}
