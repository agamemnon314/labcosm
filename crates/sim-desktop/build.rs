fn main() {
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("libshlwapi.a"), b"!<arch>\n").expect("write stub libshlwapi.a");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
}
