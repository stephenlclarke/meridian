fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS");
    let environment = std::env::var("CARGO_CFG_TARGET_ENV");
    if target.as_deref() == Ok("windows") && environment.as_deref() == Ok("msvc") {
        let resource = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/branding/meridian.res");
        println!("cargo:rerun-if-changed={resource}");
        println!("cargo:rustc-link-arg-bin=meridian-desktop={resource}");
    }
}
