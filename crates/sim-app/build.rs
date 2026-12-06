fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "gnu" {
        let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
        std::fs::write(out_dir.join("libshlwapi.a"), b"!<arch>\n")
            .expect("write stub libshlwapi.a");
        println!("cargo:rustc-link-search=native={}", out_dir.display());
    }
}
