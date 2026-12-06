#[cfg(feature = "private-c08-development")]
use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(c08_original_development_pack)");
    println!("cargo::rustc-check-cfg=cfg(c08_original_ark_pack)");
    println!("cargo::rerun-if-env-changed=MERIDIAN_C08_DEVELOPMENT_PACK");
    println!("cargo::rerun-if-env-changed=MERIDIAN_C08_DEVELOPMENT_ARK_PACK");
    #[cfg(feature = "private-c08-development")]
    if let Some(root) = std::env::var_os("MERIDIAN_C08_DEVELOPMENT_PACK") {
        verify_original_pack(
            Path::new(&root),
            &[
                (
                    "manifest.toml",
                    "51a47fe10fc6804259b5caff4c1825e46e2b716a784b961a1c83d23ffdcc2e76",
                ),
                (
                    "scripts/main.lua",
                    "a2df150539bc471814b1465f452f36415ffad739539d6ff98f213b7eb383153c",
                ),
            ],
        );
        println!("cargo::rustc-cfg=c08_original_development_pack");
        if let Some(ark) = std::env::var_os("MERIDIAN_C08_DEVELOPMENT_ARK_PACK") {
            verify_original_pack(
                Path::new(&ark),
                &[
                    (
                        "manifest.toml",
                        "f6a53f7eff835c198ca7402b6fdcdf76ee0c575d0e51ea95e228d95712348559",
                    ),
                    (
                        "scripts/main.lua",
                        "4373073ea7af24b0e9bade5880751dad22056c712701aca7ef3e5802a961867d",
                    ),
                    (
                        "models/haflinger.json",
                        "51861a1df520adb42e23df112c910cd2660eff9500b501e6b14368b135b80a04",
                    ),
                ],
            );
            // Bind the exact original service to the independently preserved fleet revision.
            // The historical pack names Haflinger. The November SH061 contract names Saiga.
            let fleet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fleet/sh061");
            verify_original_pack(
                &fleet,
                &[
                    (
                        "contract.toml",
                        "a5b9e65f897bebac9f94ab7ba88c5f38908bf13da7c85c5c3eff5b74ed96a4a4",
                    ),
                    (
                        "native-export.json",
                        "ac825d17ed17bfdec737597211647411b2e96ecd0bbf9788e8b449e0aaf2d312",
                    ),
                ],
            );
            println!("cargo::rustc-cfg=c08_original_ark_pack");
        }
    }
}

#[cfg(feature = "private-c08-development")]
fn verify_original_pack(root: &Path, pins: &[(&str, &str)]) {
    use sha2::{Digest, Sha256};
    assert!(
        root.is_absolute(),
        "Use an absolute path to the original C08 pack"
    );
    for &(name, expected) in pins {
        let path = root.join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            expected,
            "Original C08 pack mismatch in {name}"
        );
    }
}
