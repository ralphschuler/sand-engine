fn main() {
    println!(
        "cargo:rustc-env=SAND_UPDATE_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    println!("cargo:rerun-if-changed=src/light.m");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        cc::Build::new()
            .file("src/light.m")
            .flag("-fobjc-arc")
            .compile("sandlight");
        for f in ["Metal", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={f}")
        }
    }
}
