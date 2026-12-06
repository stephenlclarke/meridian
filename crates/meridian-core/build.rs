#[cfg(feature = "private-c08-development")]
use std::path::Path;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(c08_original_development_pack)");
    println!("cargo::rerun-if-env-changed=MERIDIAN_C08_DEVELOPMENT_PACK");
    #[cfg(feature = "private-c08-development")]
    if let Some(root) = std::env::var_os("MERIDIAN_C08_DEVELOPMENT_PACK") {
        verify_original_pack(Path::new(&root));
        println!("cargo::rustc-cfg=c08_original_development_pack");
    }
}

#[cfg(feature = "private-c08-development")]
fn verify_original_pack(root: &Path) {
    use sha2::{Digest, Sha256};
    assert!(
        root.is_absolute(),
        "Use an absolute path to the original C08 pack"
    );
    for (name, expected) in [
        (
            "manifest.toml",
            "51a47fe10fc6804259b5caff4c1825e46e2b716a784b961a1c83d23ffdcc2e76",
        ),
        (
            "scripts/main.lua",
            "a2df150539bc471814b1465f452f36415ffad739539d6ff98f213b7eb383153c",
        ),
    ] {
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
