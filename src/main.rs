// DSL-Lang — A programming language for Data Science and Machine Learning
// Copyright (C) 2026 Samant Sagar
// SPDX-License-Identifier: AGPL-3.0-only
// Commercial licenses available — see LICENSE-COMMERCIAL.md

mod lexer;
mod ast;
mod parser;
mod sema;
mod types;
mod codegen;
mod fmt;
mod lint;
mod lsp;
mod doc;
mod dap;

use std::io::{self, Write, BufRead};

#[allow(dead_code)]
fn run(source: &str) -> Result<codegen::Value, Box<dyn std::error::Error>> {
    let mut lex = lexer::Lexer::new(source);
    let tokens = lex.tokenize()?;
    let mut parser = parser::Parser::new(tokens);
    let program = parser.parse_program()?;

    // Semantic analysis
    let mut analyzer = sema::Analyzer::new();
    if let Err(errors) = analyzer.analyze(&program) {
        let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
        return Err(msgs.join("\n").into());
    }

    // Type inference
    let mut type_ctx = types::infer::InferCtx::new();
    if let Err(errors) = type_ctx.infer_program(&program) {
        let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
        return Err(msgs.join("\n").into());
    }

    let mut interp = codegen::Interpreter::new();
    let result = interp.eval_program(&program)?;
    Ok(result)
}

fn run_file(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(path)?;
    let mut lex = lexer::Lexer::new(&source);
    let tokens = lex.tokenize()?;
    let mut parser = parser::Parser::new(tokens);
    let program = parser.parse_program()?;

    // If the program uses imports, skip sema/type-checking (imports bring
    // definitions at runtime that static analysis can't see yet)
    let has_imports = program.items.iter().any(|i| matches!(i, ast::Item::Import { .. }));
    if !has_imports {
        let mut analyzer = sema::Analyzer::new();
        if let Err(errors) = analyzer.analyze(&program) {
            let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
            return Err(msgs.join("\n").into());
        }

        let mut type_ctx = types::infer::InferCtx::new();
        if let Err(errors) = type_ctx.infer_program(&program) {
            let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
            return Err(msgs.join("\n").into());
        }
    }

    let mut interp = codegen::Interpreter::new();
    // Set source directory for import resolution
    let abs_path = std::path::Path::new(path).canonicalize()?;
    if let Some(parent) = abs_path.parent() {
        interp.set_source_dir(parent.to_path_buf());
    }
    let result = interp.eval_program(&program)?;
    if !matches!(result, codegen::Value::Unit) {
        println!("{}", result);
    }
    Ok(())
}

#[cfg(feature = "llvm")]
fn compile_file(input: &str, output: &str, debug: bool) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(input)?;

    // Lex + Parse
    let tokens = lexer::Lexer::new(&source).tokenize()?;
    let program = parser::Parser::new(tokens).parse_program()?;

    // Semantic analysis
    let mut analyzer = sema::Analyzer::new();
    if let Err(errors) = analyzer.analyze(&program) {
        let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
        return Err(msgs.join("\n").into());
    }

    // Type inference
    let mut type_ctx = types::infer::InferCtx::new();
    if let Err(errors) = type_ctx.infer_program(&program) {
        let msgs: Vec<String> = errors.iter().map(|e| format!("{}", e)).collect();
        return Err(msgs.join("\n").into());
    }

    // LLVM compilation
    let context = inkwell::context::Context::create();
    let mut compiler = codegen::llvm::Compiler::new(&context, "dsl_program");

    // Enable DWARF debug info when requested (-g / --compile-debug)
    if debug {
        compiler.enable_debug_info(input);
    }

    compiler.compile_program(&program.items)
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;

    // Finalize DWARF metadata before verification (LLVM requires this ordering)
    compiler.finalize_debug_info();

    compiler.verify()
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;

    // Skip IR optimization in debug builds so DWARF line info is not reordered
    if !debug {
        compiler.optimize();
    }

    compiler.compile_to_binary(std::path::Path::new(output))
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;

    println!("Compiled to: {}", output);
    Ok(())
}

#[cfg(feature = "llvm")]
fn emit_ir(path: &str, optimized: bool) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(path)?;
    let tokens = lexer::Lexer::new(&source).tokenize()?;
    let program = parser::Parser::new(tokens).parse_program()?;

    let context = inkwell::context::Context::create();
    let mut compiler = codegen::llvm::Compiler::new(&context, "dsl_program");
    compiler.compile_program(&program.items)
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;
    compiler.verify()
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;

    if optimized {
        compiler.optimize();
    }

    println!("{}", compiler.print_ir());
    Ok(())
}

#[cfg(feature = "llvm")]
fn emit_ptx_file(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let source = std::fs::read_to_string(path)?;
    let tokens = lexer::Lexer::new(&source).tokenize()?;
    let program = parser::Parser::new(tokens).parse_program()?;

    let context = inkwell::context::Context::create();
    let mut compiler = codegen::llvm::Compiler::new(&context, "dsl_program");
    compiler.compile_program(&program.items)
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;
    compiler.verify()
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;

    if !compiler.has_gpu_kernels() {
        eprintln!("No @gpu-annotated functions found in {}", path);
        std::process::exit(1);
    }

    let ptx = compiler.emit_ptx()
        .map_err(|e| -> Box<dyn std::error::Error> { Box::new(e) })?;
    print!("{}", ptx);
    Ok(())
}

fn repl() {
    println!("DSL-Lang REPL v{}", env!("CARGO_PKG_VERSION"));
    println!("A language for Data Science & Machine Learning");
    println!("Type expressions to evaluate. Ctrl+D to exit.\n");

    let stdin = io::stdin();
    let mut interp = codegen::Interpreter::new();

    loop {
        print!(">> ");
        io::stdout().flush().unwrap();

        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => {
                println!("\nGoodbye!");
                break;
            }
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() { continue; }

                match lexer::Lexer::new(trimmed).tokenize() {
                    Ok(tokens) => {
                        match parser::Parser::new(tokens).parse_program() {
                            Ok(program) => {
                                // Skip sema in REPL for now (state carries across lines)
                                match interp.eval_program(&program) {
                                    Ok(val) => println!("{}", val),
                                    Err(e) => eprintln!("{}", e),
                                }
                            }
                            Err(e) => eprintln!("{}", e),
                        }
                    }
                    Err(e) => eprintln!("{}", e),
                }
            }
            Err(e) => {
                eprintln!("Error reading input: {}", e);
                break;
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    match args.get(1).map(|s| s.as_str()) {
        None => repl(),
        Some("--compile") => {
            #[cfg(not(feature = "llvm"))]
            {
                eprintln!("error: --compile requires the LLVM build of dsl-lang.");
                eprintln!("Install dsl-lang-full, or rebuild with: cargo build --features llvm");
                eprintln!("The REPL and interpreter work without LLVM: dsl-lang <script.dsl>");
                std::process::exit(1);
            }
            #[cfg(feature = "llvm")]
            {
                if args.len() < 3 {
                    eprintln!("Usage: dsl-lang --compile <input.dsl> [output] [-g]");
                    std::process::exit(1);
                }
                let input = &args[2];
                let rest: Vec<&str> = args[3..].iter().map(|s| s.as_str()).collect();
                let debug = rest.contains(&"-g") || rest.contains(&"--debug");
                let output = rest.iter()
                    .find(|s| !s.starts_with('-'))
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| input.trim_end_matches(".dsl").to_string());
                if let Err(e) = compile_file(input, &output, debug) {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some("--emit-ir") => {
            #[cfg(not(feature = "llvm"))]
            {
                eprintln!("error: --emit-ir requires the LLVM build of dsl-lang.");
                eprintln!("Install dsl-lang-full, or rebuild with: cargo build --features llvm");
                std::process::exit(1);
            }
            #[cfg(feature = "llvm")]
            {
                if args.len() < 3 {
                    eprintln!("Usage: dsl-lang --emit-ir <input.dsl> [--opt]");
                    std::process::exit(1);
                }
                let optimized = args.get(3).map(|s| s.as_str()) == Some("--opt");
                if let Err(e) = emit_ir(&args[2], optimized) {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some("--emit-ptx") => {
            #[cfg(not(feature = "llvm"))]
            {
                eprintln!("error: --emit-ptx requires the LLVM build of dsl-lang.");
                eprintln!("Install dsl-lang-full, or rebuild with: cargo build --features llvm");
                std::process::exit(1);
            }
            #[cfg(feature = "llvm")]
            {
                if args.len() < 3 {
                    eprintln!("Usage: dsl-lang --emit-ptx <input.dsl>");
                    std::process::exit(1);
                }
                if let Err(e) = emit_ptx_file(&args[2]) {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some("--fmt") => {
            if args.len() < 3 {
                eprintln!("Usage: dsl-lang --fmt <file.dsl> [--write]");
                std::process::exit(1);
            }
            let write_in_place = args.get(3).map(|s| s.as_str()) == Some("--write");
            let source = std::fs::read_to_string(&args[2]).unwrap_or_else(|e| {
                eprintln!("{}", e);
                std::process::exit(1);
            });
            let tokens = match lexer::Lexer::new(&source).tokenize() {
                Ok(t) => t,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let program = match parser::Parser::new(tokens).parse_program() {
                Ok(p) => p,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let formatted = fmt::format(&program);
            if write_in_place {
                std::fs::write(&args[2], &formatted).unwrap_or_else(|e| {
                    eprintln!("{}", e);
                    std::process::exit(1);
                });
                println!("Formatted: {}", args[2]);
            } else {
                print!("{}", formatted);
            }
        }
        Some("--lint") => {
            if args.len() < 3 {
                eprintln!("Usage: dsl-lang --lint <file.dsl>");
                std::process::exit(1);
            }
            let source = std::fs::read_to_string(&args[2]).unwrap_or_else(|e| {
                eprintln!("{}", e);
                std::process::exit(1);
            });
            let tokens = match lexer::Lexer::new(&source).tokenize() {
                Ok(t) => t,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let program = match parser::Parser::new(tokens).parse_program() {
                Ok(p) => p,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let warnings = lint::lint(&program);
            if warnings.is_empty() {
                println!("No warnings.");
            } else {
                for w in &warnings {
                    eprintln!("warning[{}] at {}:{}: {}", w.code, w.span.line, w.span.col, w.message);
                }
                std::process::exit(1);
            }
        }
        Some("--doc") => {
            if args.len() < 3 {
                eprintln!("Usage: dsl-lang --doc <file.dsl> [--html] [-o output]");
                std::process::exit(1);
            }
            let path = &args[2];
            let source = std::fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("{}", e);
                std::process::exit(1);
            });
            let module_name = std::path::Path::new(path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let tokens = match lexer::Lexer::new(&source).tokenize() {
                Ok(t) => t,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let program = match parser::Parser::new(tokens).parse_program() {
                Ok(p) => p,
                Err(e) => { eprintln!("Error: {}", e); std::process::exit(1); }
            };
            let emit_html = args.iter().any(|a| a == "--html");
            let output_path = args.windows(2)
                .find(|w| w[0] == "-o")
                .map(|w| w[1].clone());
            let content = if emit_html {
                doc::generate_html(&program, &module_name)
            } else {
                doc::generate_markdown(&program, &module_name)
            };
            if let Some(out) = output_path {
                std::fs::write(&out, &content).unwrap_or_else(|e| {
                    eprintln!("Error writing {}: {}", out, e);
                    std::process::exit(1);
                });
                println!("Documentation written to {}", out);
            } else {
                print!("{}", content);
            }
        }
        Some("--lsp") => {
            lsp::run_lsp_server();
        }
        Some("--dap") => {
            dap::run_dap_server();
        }
        Some("--version") | Some("-V") => {
            println!("dsl-lang {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        Some("--help") | Some("-h") => {
            println!("DSL-Lang v{} — A language for Data Science & Machine Learning\n", env!("CARGO_PKG_VERSION"));
            println!("Usage:");
            println!("  dsl-lang                         Start REPL");
            println!("  dsl-lang <script.dsl>            Interpret a script");
            println!("  dsl-lang --compile <file> [out] [-g]  Compile to native binary (add -g for DWARF debug info)");
            println!("  dsl-lang --emit-ir <file> [--opt] Print LLVM IR (pre- or post-optimization)");
            println!("  dsl-lang --emit-ptx <file>       Print PTX for @gpu-annotated functions");
            println!("  dsl-lang --fmt <file> [--write]  Format source file");
            println!("  dsl-lang --lint <file>           Lint source file for warnings");
            println!("  dsl-lang --doc <file> [--html] [-o out]  Generate documentation");
            println!("  dsl-lang --lsp                   Start LSP server (stdio)");
            println!("  dsl-lang --dap                   Start DAP debug server (stdio)");
            println!("  dsl-lang --version               Show version");
            println!("  dsl-lang --help                  Show this help");
            std::process::exit(0);
        }
        Some(file) => {
            let file = file.to_string();
            if let Err(e) = run_file(&file) {
                eprintln!("Error: {}", e);
                std::process::exit(1);
            }
        }
    }
}
