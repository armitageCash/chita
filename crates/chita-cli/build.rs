use std::{env, fs, path::PathBuf};

fn main() {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo provides CARGO_MANIFEST_DIR"));
    let bundled_ui = manifest_dir.join("../../apps/admin/dist/index.html");
    let fallback_ui = manifest_dir.join("src/dashboard.html");
    let embedded_ui =
        PathBuf::from(env::var("OUT_DIR").expect("Cargo provides OUT_DIR")).join("dashboard.html");

    println!("cargo:rerun-if-changed={}", bundled_ui.display());
    println!("cargo:rerun-if-changed={}", fallback_ui.display());

    let source = if bundled_ui.is_file() {
        bundled_ui
    } else {
        println!("cargo:warning=Vue Admin bundle missing; dashboard will show build instructions");
        fallback_ui
    };

    fs::copy(source, embedded_ui).expect("copy dashboard HTML into Cargo output directory");
}
