use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=art/Wayglass.ico");
    println!("cargo:rerun-if-changed=wayglass.rc");
    let obj = PathBuf::from(env::var("OUT_DIR").unwrap()).join("wayglass.o");
    assert!(Command::new("windres")
        .args(["-i", "wayglass.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .expect("windres on PATH")
        .success());
    println!("cargo:rustc-link-arg-bin=wayglass={}", obj.display());
}
