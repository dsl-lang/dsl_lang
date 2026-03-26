fn main() {
    // The GC runtime and LLVM link paths are only needed when the "llvm" feature
    // is enabled (i.e., the user wants --compile / --emit-ir support).
    // The base build (REPL + interpreter) compiles cleanly without any of this.
    if std::env::var("CARGO_FEATURE_LLVM").is_ok() {
        // Compile the GC runtime from C
        cc::Build::new()
            .file("runtime/gc.c")
            .opt_level(2)
            .compile("dsl_gc");

        println!("cargo:rerun-if-changed=runtime/gc.c");

        // Add the LLVM library search path so the linker can find zstd and other
        // LLVM-bundled deps.  Priority:
        //   1. LLVM_SYS_180_PREFIX env var (set by the user or CI) — most reliable
        //   2. Platform-specific well-known defaults
        //   3. Nothing (system linker may find them on its own)
        if let Ok(prefix) = std::env::var("LLVM_SYS_180_PREFIX") {
            println!("cargo:rustc-link-search={}/lib", prefix);
        } else if cfg!(target_os = "macos") {
            println!("cargo:rustc-link-search=/opt/homebrew/lib");   // Apple Silicon
            println!("cargo:rustc-link-search=/usr/local/lib");      // Intel Mac / MacPorts
        } else if cfg!(target_os = "linux") {
            println!("cargo:rustc-link-search=/usr/lib/llvm-18/lib"); // apt (Ubuntu/Debian)
            println!("cargo:rustc-link-search=/usr/lib64/llvm18/lib"); // dnf (Fedora/RHEL)
            println!("cargo:rustc-link-search=/usr/lib");
            println!("cargo:rustc-link-search=/usr/local/lib");
        }
        // Windows: LLVM is typically found via LLVM_SYS_180_PREFIX or the system PATH.
    }
}
