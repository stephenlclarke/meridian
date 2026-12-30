use super::*;
#[test]
fn verified_publication_requires_each_exact_output() -> Result<()> {
    let (m, _) = source()?;
    outputs(&m, None)?;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    for (name, e) in m["outputs"].as_object().ok_or("outputs")? {
        fs::copy(root().join(string(&e["path"])?), dir.join(name))?;
    }
    let dest = dir.join("verified");
    outputs(&m, Some((dir, &dest)))?;
    for name in [
        "meridian.png",
        "meridian-window.rgba",
        "meridian.icns",
        "meridian.res",
    ] {
        let path = dir.join(name);
        let mut bytes = fs::read(&path)?;
        assert_eq!(bytes, fs::read(dest.join(name))?);
        bytes[0] ^= 1;
        fs::write(&path, &bytes)?;
        let invalid = dir.join("rejected");
        assert!(outputs(&m, Some((dir, &invalid))).is_err());
        assert!(!invalid.exists());
        bytes[0] ^= 1;
        fs::write(path, bytes)?;
    }
    Ok(())
}
#[test]
fn all_package_formats_and_iconset_sizes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut cmds = vec![];
    package(temp.path(), "llvm-rc", |p, args| {
        cmds.push(format!("{p} {}", args.join(" ")));
        Ok(())
    })?;
    assert_eq!(cmds.len(), 16);
    assert_eq!(
        cmds[0],
        "magick -size 1536x1536 -depth 8 RGBA:medusa.rgba -resize 1254x1254 PNG32:medusa-source.png"
    );
    assert_eq!(
        cmds[1],
        "magick medusa-source.png -resize 1024x1024 -strip PNG32:meridian.png"
    );
    assert_eq!(
        cmds[2],
        "magick meridian.png -resize 64x64 -depth 8 RGBA:meridian-window.rgba"
    );
    for (i, (width, name)) in [
        (16, "16x16"),
        (32, "16x16@2x"),
        (32, "32x32"),
        (64, "32x32@2x"),
        (128, "128x128"),
        (256, "128x128@2x"),
        (256, "256x256"),
        (512, "256x256@2x"),
        (512, "512x512"),
        (1024, "512x512@2x"),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            cmds[i + 3],
            format!(
                "magick meridian.png -resize {width}x{width} PNG32:Meridian.iconset/icon_{name}.png"
            )
        );
    }
    assert_eq!(
        cmds[13],
        "iconutil -c icns Meridian.iconset -o meridian.icns"
    );
    assert_eq!(
        cmds[14],
        "magick meridian.png -define icon:auto-resize=256,64,48,32,16 meridian.ico"
    );
    assert_eq!(cmds[15], "llvm-rc /fo meridian.res meridian.rc");
    assert_eq!(
        fs::read_to_string(temp.path().join("meridian.rc"))?,
        "1 ICON \"meridian.ico\"\n"
    );
    Ok(())
}
#[cfg(unix)]
#[test]
fn native_medusa_render() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    exercise(tmp.path(), Path::new("clang++"), false)
}
