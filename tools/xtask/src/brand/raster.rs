use super::*;
use std::{io::Write, process::Stdio};

pub(super) struct Raster {
    pub hit: Vec<i32>,
    pub depth: Vec<f32>,
    pub bary: Vec<[f32; 2]>,
}
pub(super) fn build(dir: &Path, compiler: &Path, instrument: bool) -> Result<PathBuf> {
    let binary = dir.join("raster.instrumented");
    let mut cmd = Command::new(compiler);
    if instrument {
        cmd.args(["-fprofile-instr-generate", "-fcoverage-mapping"]);
    }
    if cfg!(target_os = "macos") && std::env::var_os("SDKROOT").is_none() {
        let sdk = Command::new("xcrun")
            .args(["--sdk", "macosx", "--show-sdk-path"])
            .output()?;
        if !sdk.status.success() {
            return Err("cannot locate SDK".into());
        }
        cmd.env("SDKROOT", String::from_utf8(sdk.stdout)?.trim());
    }
    if !cmd
        .arg("-O3")
        .arg(root().join("assets/branding/raster.cpp"))
        .arg(root().join("tools/xtask/src/brand/bridge.cpp"))
        .arg("-o")
        .arg(&binary)
        .status()?
        .success()
    {
        return Err("branding raster compile failed".into());
    }
    Ok(binary)
}
pub(super) fn draw(binary: &Path, size: usize, p: &[V], f: &[[usize; 3]]) -> Result<Raster> {
    let dir = binary.parent().ok_or("no raster folder")?;
    let mut stream = Vec::new();
    for n in [size, p.len(), f.len()] {
        stream.extend_from_slice(&i32::try_from(n)?.to_ne_bytes());
    }
    for v in p.iter().flatten() {
        stream.extend_from_slice(&v.to_ne_bytes());
    }
    for i in f.iter().flatten() {
        stream.extend_from_slice(&i32::try_from(*i)?.to_ne_bytes());
    }
    let mut proc = Command::new(binary)
        .env("LLVM_PROFILE_FILE", dir.join("raster-%p-%m.profraw"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    proc.stdin
        .take()
        .ok_or("no raster pipe")?
        .write_all(&stream)?;
    let res = proc.wait_with_output()?;
    let n = size * size;
    if !res.status.success() || res.stdout.len() != 16 * n {
        return Err("invalid raster reply".into());
    }
    let (v, _) = res.stdout.as_chunks::<4>();
    let hit = v[..n].iter().copied().map(i32::from_ne_bytes).collect();
    let depth = v[n..2 * n]
        .iter()
        .copied()
        .map(f32::from_ne_bytes)
        .collect();
    let bary = v[2 * n..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| v.map(f32::from_ne_bytes))
        .collect();
    Ok(Raster { hit, depth, bary })
}
pub(super) fn guard(binary: &Path) -> Result<()> {
    let f = [[0, 1, 2]];
    let r = draw(
        binary,
        2,
        &[[0., 0., 0.25], [2., 2., 0.25], [1., 1., 0.25]],
        &f,
    )?;
    if r.hit != [-1; 4] || r.depth != [f32::NEG_INFINITY; 4] || r.bary != [[77.; 2]; 4] {
        return Err("degenerate triangle guard failed".into());
    }
    let r = draw(
        binary,
        2,
        &[[0., 0., 0.25], [2., 0., 0.25], [0., 2., 0.25]],
        &f,
    )?;
    if r.hit[0] != 0 || r.depth[0] != 0.25 || r.bary[0] != [0.25; 2] {
        return Err("triangle sample failed".into());
    }
    Ok(())
}
