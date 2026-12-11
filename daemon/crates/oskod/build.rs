fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/mac_ffi.c");
        cc::Build::new()
            .file("src/mac_ffi.c")
            .flag("-O2")
            .compile("oskod_mac_ffi");

        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
    }
}
