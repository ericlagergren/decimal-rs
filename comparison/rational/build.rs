fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    assert!(
        std::process::Command::new("cc")
            .args(["-O3", "-c", "cbench.c", "-o", &format!("{out}/cbench.o")])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rerun-if-changed=cbench.c");
    println!("cargo:rustc-link-arg={out}/cbench.o");
    println!("cargo:rustc-link-arg=-lflint");
    println!("cargo:rustc-link-arg=-lgmp");
}
