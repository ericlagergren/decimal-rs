fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    assert!(
        std::process::Command::new("cc")
            .args([
                "-O3",
                "-fPIC",
                "-c",
                "cbench.c",
                "-o",
                &format!("{out}/cbench.o")
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rerun-if-changed=cbench.c");
    // Link the native object before the system runtime libraries. Passing it
    // as a trailing link argument leaves stack-protector symbols unresolved
    // on AArch64 GNU/Linux.
    assert!(
        std::process::Command::new("ar")
            .args([
                "crs",
                &format!("{out}/libcbench.a"),
                &format!("{out}/cbench.o")
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=cbench");
    println!("cargo:rustc-link-lib=flint");
    println!("cargo:rustc-link-lib=gmp");
}
