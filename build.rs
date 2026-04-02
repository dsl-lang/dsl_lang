fn main() {
    // The GC runtime and LLVM link paths are only needed when the "llvm" feature
    // is enabled (i.e., the user wants --compile / --emit-ir support).
    // The base build (REPL + interpreter) compiles cleanly without any of this.
    if std::env::var("CARGO_FEATURE_LLVM").is_ok() {
        // Compile the GC runtime from C
        // -fPIC is required on Linux (Ubuntu 22.04+ enforces PIE for all binaries).
        cc::Build::new()
            .file("runtime/gc.c")
            .opt_level(2)
            .pic(true)
            .compile("dsl_gc");

        // Compile the CUDA launch shim from C (zero CUDA SDK dependency at
        // compile time — libcuda is dlopen'd at runtime).
        cc::Build::new()
            .file("runtime/cuda_launch.c")
            .opt_level(2)
            .pic(true)
            .compile("dsl_cuda_launch");

        println!("cargo:rerun-if-changed=runtime/gc.c");
        println!("cargo:rerun-if-changed=runtime/cuda_launch.c");

        // Add the LLVM library search path so the linker can find zstd and other
        // LLVM-bundled deps.  Priority:
        //   1. LLVM_SYS_211_PREFIX env var (set by the user or CI) — most reliable
        //   2. Platform-specific well-known defaults
        //   3. Nothing (system linker may find them on its own)
        if let Ok(prefix) = std::env::var("LLVM_SYS_211_PREFIX") {
            println!("cargo:rustc-link-search={}/lib", prefix);
            // Also search Homebrew's main lib dir for bundled deps like zstd
            // that LLVM links against but doesn't bundle itself.
            if cfg!(target_os = "macos") {
                println!("cargo:rustc-link-search=/opt/homebrew/lib");
                println!("cargo:rustc-link-search=/opt/homebrew/opt/zstd/lib");
            }
        } else if cfg!(target_os = "macos") {
            println!("cargo:rustc-link-search=/opt/homebrew/lib");              // Apple Silicon
            println!("cargo:rustc-link-search=/opt/homebrew/opt/zstd/lib");    // zstd (keg-only)
            println!("cargo:rustc-link-search=/opt/homebrew/opt/llvm@21/lib"); // LLVM 21 bundled libs
            println!("cargo:rustc-link-search=/usr/local/lib");                // Intel Mac / MacPorts
        } else if cfg!(target_os = "linux") {
            println!("cargo:rustc-link-search=/usr/lib/llvm-21/lib"); // apt (Ubuntu/Debian)
            println!("cargo:rustc-link-search=/usr/lib64/llvm21/lib"); // dnf (Fedora/RHEL)
            println!("cargo:rustc-link-search=/usr/lib/x86_64-linux-gnu"); // Ubuntu multiarch (zlib, zstd)
            println!("cargo:rustc-link-search=/usr/lib/aarch64-linux-gnu"); // Ubuntu arm64 multiarch
            println!("cargo:rustc-link-search=/usr/lib");
            println!("cargo:rustc-link-search=/usr/local/lib");
        }
        // Windows: LLVM is typically found via LLVM_SYS_211_PREFIX or the system PATH.
    }
}
