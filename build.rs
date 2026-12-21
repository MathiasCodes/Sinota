fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Link the VC++ runtime statically, so the Windows executable runs without
    // the VC++ Redistributable (spec 92 §6). The Universal C Runtime stays
    // dynamic; it ships with Windows. static_vcruntime acts only on MSVC
    // release builds; Linux and MinGW builds are unaffected.
    #[cfg(windows)]
    static_vcruntime::metabuild();
}
