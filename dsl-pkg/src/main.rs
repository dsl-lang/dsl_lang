use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

// ─── Manifest types ──────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Manifest {
    package: PackageInfo,
    #[serde(default)]
    dependencies: HashMap<String, Dependency>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct PackageInfo {
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_dsl_version")]
    dsl_version: String,
}

fn default_dsl_version() -> String {
    "0.1.0".to_string()
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum Dependency {
    Path { path: String },
    Version(String),
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn find_dsl_lang() -> String {
    // 1. Check DSL_LANG env var
    if let Ok(p) = std::env::var("DSL_LANG") {
        return p;
    }
    // 2. Check relative paths (useful when running from project root)
    for p in &[
        "./target/release/dsl-lang",
        "./target/debug/dsl-lang",
        "../target/release/dsl-lang",
        "../target/debug/dsl-lang",
    ] {
        if Path::new(p).exists() {
            return p.to_string();
        }
    }
    // 3. Fall back to PATH
    "dsl-lang".to_string()
}

fn read_manifest() -> Manifest {
    let content = match fs::read_to_string("dsl-pkg.toml") {
        Ok(c) => c,
        Err(_) => {
            eprintln!("error: no dsl-pkg.toml found in current directory");
            eprintln!("hint: run `dsl-pkg init <name>` to create one");
            std::process::exit(1);
        }
    };

    match toml::from_str::<Manifest>(&content) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("error: failed to parse dsl-pkg.toml: {}", e);
            std::process::exit(1);
        }
    }
}

fn write_manifest(manifest: &Manifest) {
    let content = match toml::to_string_pretty(manifest) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to serialize manifest: {}", e);
            std::process::exit(1);
        }
    };
    if let Err(e) = fs::write("dsl-pkg.toml", content) {
        eprintln!("error: failed to write dsl-pkg.toml: {}", e);
        std::process::exit(1);
    }
}

// ─── Commands ────────────────────────────────────────────────────────────────

fn cmd_init(name: Option<&str>) {
    let pkg_name = name.unwrap_or("my-project");

    // Check if already initialised
    if Path::new("dsl-pkg.toml").exists() {
        eprintln!("error: dsl-pkg.toml already exists in this directory");
        std::process::exit(1);
    }

    let manifest = Manifest {
        package: PackageInfo {
            name: pkg_name.to_string(),
            version: "0.1.0".to_string(),
            description: String::new(),
            dsl_version: default_dsl_version(),
        },
        dependencies: HashMap::new(),
    };

    let toml_content = format!(
        r#"[package]
name = "{}"
version = "0.1.0"
description = ""
dsl_version = "0.1.0"

[dependencies]
# dsl-math = {{ path = "../dsl-math" }}
"#,
        pkg_name
    );

    if let Err(e) = fs::write("dsl-pkg.toml", &toml_content) {
        eprintln!("error: failed to create dsl-pkg.toml: {}", e);
        std::process::exit(1);
    }

    // Create src/ directory and main.dsl
    if let Err(e) = fs::create_dir_all("src") {
        eprintln!("error: failed to create src/ directory: {}", e);
        std::process::exit(1);
    }

    let main_dsl_path = "src/main.dsl";
    if !Path::new(main_dsl_path).exists() {
        let hello = format!(
            r#"# {} — main entry point
show "Hello from {}!"
"#,
            pkg_name, pkg_name
        );
        if let Err(e) = fs::write(main_dsl_path, hello) {
            eprintln!("error: failed to create src/main.dsl: {}", e);
            std::process::exit(1);
        }
    }

    // Suppress unused variable warning — manifest was used for type-checking init logic above
    let _ = manifest;

    println!("Initialized package `{}`", pkg_name);
    println!("  Created dsl-pkg.toml");
    println!("  Created src/main.dsl");
}

fn cmd_add(package: &str, path: &str) {
    let mut manifest = read_manifest();

    if manifest.dependencies.contains_key(package) {
        eprintln!(
            "warning: dependency `{}` already exists — updating path",
            package
        );
    }

    manifest
        .dependencies
        .insert(package.to_string(), Dependency::Path {
            path: path.to_string(),
        });

    write_manifest(&manifest);
    println!("Added dependency `{}` at path `{}`", package, path);
}

fn cmd_build() {
    let manifest = read_manifest();
    let dsl = find_dsl_lang();

    // Create build/ directory
    if let Err(e) = fs::create_dir_all("build") {
        eprintln!("error: failed to create build/ directory: {}", e);
        std::process::exit(1);
    }

    let src = "src/main.dsl";
    if !Path::new(src).exists() {
        eprintln!("error: src/main.dsl not found");
        std::process::exit(1);
    }

    println!(
        "Building `{}` v{} ...",
        manifest.package.name, manifest.package.version
    );

    let output = Command::new(&dsl)
        .args(["--compile", src, "build/main"])
        .output();

    match output {
        Ok(out) => {
            if !out.stdout.is_empty() {
                print!("{}", String::from_utf8_lossy(&out.stdout));
            }
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if out.status.success() {
                println!("Build succeeded → build/main");
            } else {
                eprintln!(
                    "error: build failed (exit code {})",
                    out.status.code().unwrap_or(-1)
                );
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("error: failed to run `{}`: {}", dsl, e);
            eprintln!("hint: set the DSL_LANG environment variable to the path of your dsl-lang binary");
            std::process::exit(1);
        }
    }
}

fn cmd_run() {
    let manifest = read_manifest();
    let dsl = find_dsl_lang();

    let src = "src/main.dsl";
    if !Path::new(src).exists() {
        eprintln!("error: src/main.dsl not found");
        std::process::exit(1);
    }

    println!(
        "Running `{}` v{} ...",
        manifest.package.name, manifest.package.version
    );

    let status = Command::new(&dsl).arg(src).status();

    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            eprintln!(
                "error: program exited with code {}",
                s.code().unwrap_or(-1)
            );
            std::process::exit(s.code().unwrap_or(1));
        }
        Err(e) => {
            eprintln!("error: failed to run `{}`: {}", dsl, e);
            eprintln!("hint: set the DSL_LANG environment variable to the path of your dsl-lang binary");
            std::process::exit(1);
        }
    }
}

fn cmd_check() {
    let manifest = read_manifest();
    let dsl = find_dsl_lang();

    let src = "src/main.dsl";
    if !Path::new(src).exists() {
        eprintln!("error: src/main.dsl not found");
        std::process::exit(1);
    }

    println!(
        "Checking `{}` v{} ...",
        manifest.package.name, manifest.package.version
    );

    let output = Command::new(&dsl).args(["--lint", src]).output();

    match output {
        Ok(out) => {
            if !out.stdout.is_empty() {
                print!("{}", String::from_utf8_lossy(&out.stdout));
            }
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if out.status.success() {
                println!("Check passed");
            } else {
                eprintln!(
                    "error: check failed (exit code {})",
                    out.status.code().unwrap_or(-1)
                );
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("error: failed to run `{}`: {}", dsl, e);
            std::process::exit(1);
        }
    }
}

fn cmd_fmt() {
    let manifest = read_manifest();
    let dsl = find_dsl_lang();

    let src = "src/main.dsl";
    if !Path::new(src).exists() {
        eprintln!("error: src/main.dsl not found");
        std::process::exit(1);
    }

    println!("Formatting `{}` ...", manifest.package.name);

    let output = Command::new(&dsl)
        .args(["--fmt", src, "--write"])
        .output();

    match output {
        Ok(out) => {
            if !out.stdout.is_empty() {
                print!("{}", String::from_utf8_lossy(&out.stdout));
            }
            if !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            if out.status.success() {
                println!("Formatted src/main.dsl");
            } else {
                eprintln!(
                    "error: fmt failed (exit code {})",
                    out.status.code().unwrap_or(-1)
                );
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("error: failed to run `{}`: {}", dsl, e);
            std::process::exit(1);
        }
    }
}

fn cmd_list() {
    let manifest = read_manifest();

    println!(
        "Package: {} v{}",
        manifest.package.name, manifest.package.version
    );
    if !manifest.package.description.is_empty() {
        println!("Description: {}", manifest.package.description);
    }
    println!("DSL version: {}", manifest.package.dsl_version);
    println!();

    if manifest.dependencies.is_empty() {
        println!("Dependencies: (none)");
    } else {
        println!("Dependencies:");
        let mut names: Vec<&String> = manifest.dependencies.keys().collect();
        names.sort();
        for name in names {
            match &manifest.dependencies[name] {
                Dependency::Path { path } => {
                    println!("  {} (path: {})", name, path);
                }
                Dependency::Version(v) => {
                    println!("  {} (version: {})", name, v);
                }
            }
        }
    }
}

fn cmd_help() {
    println!(
        r#"dsl-pkg — Package manager for DSL-Lang

USAGE:
    dsl-pkg <COMMAND> [OPTIONS]

COMMANDS:
    init [name]          Initialize a new DSL-Lang package in the current directory
    add <pkg> <path>     Add a local path dependency to dsl-pkg.toml
    build                Compile src/main.dsl → build/main (uses --compile flag)
    run                  Run src/main.dsl in interpreter mode
    check                Lint src/main.dsl without running
    fmt                  Format src/main.dsl in place
    list                 List all dependencies declared in dsl-pkg.toml
    help                 Show this help message

ENVIRONMENT:
    DSL_LANG             Path to the dsl-lang binary (overrides auto-detection)

EXAMPLES:
    dsl-pkg init my-analysis
    dsl-pkg run
    dsl-pkg build
    dsl-pkg add dsl-math ../dsl-math
    dsl-pkg list

MANIFEST (dsl-pkg.toml):
    [package]
    name = "my-analysis"
    version = "0.1.0"
    description = "My DSL-Lang project"
    dsl_version = "0.1.0"

    [dependencies]
    dsl-math = {{ path = "../dsl-math" }}
"#
    );
}

// ─── Entry point ─────────────────────────────────────────────────────────────

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        cmd_help();
        return;
    }

    match args[1].as_str() {
        "init" => {
            let name = args.get(2).map(|s| s.as_str());
            cmd_init(name);
        }
        "add" => {
            if args.len() < 4 {
                eprintln!("usage: dsl-pkg add <package> <path>");
                std::process::exit(1);
            }
            cmd_add(&args[2], &args[3]);
        }
        "build" => cmd_build(),
        "run" => cmd_run(),
        "check" => cmd_check(),
        "fmt" => cmd_fmt(),
        "list" => cmd_list(),
        "help" | "--help" | "-h" => cmd_help(),
        unknown => {
            eprintln!("error: unknown command `{}`", unknown);
            eprintln!("Run `dsl-pkg help` to see available commands.");
            std::process::exit(1);
        }
    }
}
