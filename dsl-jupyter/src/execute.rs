// Cell execution engine for the DSL-Lang Jupyter kernel.
//
// Maintains persistent interpreter state across cells (like IPython).
// Each call to run_cell() runs through the full DSL pipeline:
//   Lex → Parse → (Sema) → Eval
//
// Output is captured from interpreter.output (Vec<String>).
// Plot HTML is captured from interpreter.plot_html (Option<String>).

use dsl_lang::lexer::Lexer;
use dsl_lang::parser::Parser;
use dsl_lang::codegen::Interpreter;

pub enum CellResult {
    Ok {
        text_output: Vec<String>,
        html_output: Option<String>,
    },
    Err {
        ename: String,
        evalue: String,
        traceback: Vec<String>,
    },
}

/// Wraps an `Interpreter` with persistent state across Jupyter cells.
pub struct KernelInterpreter {
    interp: Interpreter,
}

impl KernelInterpreter {
    pub fn new() -> Self {
        KernelInterpreter {
            interp: Interpreter::new(),
        }
    }

    /// Execute one cell. Returns captured output and/or an error.
    pub fn run_cell(&mut self, code: &str) -> CellResult {
        // Clear per-cell output buffer before running
        self.interp.output.clear();
        self.interp.plot_html = None;

        // Lex
        let tokens = match Lexer::new(code).tokenize() {
            Ok(t) => t,
            Err(e) => return CellResult::Err {
                ename: "LexError".to_string(),
                evalue: e.to_string(),
                traceback: vec![format!("LexError: {}", e)],
            },
        };

        // Parse
        let program = match Parser::new(tokens).parse_program() {
            Ok(p) => p,
            Err(e) => return CellResult::Err {
                ename: "ParseError".to_string(),
                evalue: e.to_string(),
                traceback: vec![format!("ParseError: {}", e)],
            },
        };

        // Evaluate (using the persistent interpreter — state carries across cells)
        match self.interp.eval_program(&program) {
            Ok(_) => {
                let text_output = self.interp.output.clone();
                let html_output = self.interp.plot_html.clone();
                // Don't clear plot_html here — it persists until next plot call overwrites it
                CellResult::Ok { text_output, html_output }
            }
            Err(e) => {
                // Still capture any output that was emitted before the error
                let text_output = self.interp.output.clone();
                // Emit partial output as a side effect by including it in traceback
                let mut traceback = Vec::new();
                if !text_output.is_empty() {
                    traceback.push(format!("(output before error)\n{}", text_output.join("\n")));
                }
                traceback.push(format!("RuntimeError: {}", e));
                CellResult::Err {
                    ename: "RuntimeError".to_string(),
                    evalue: e.to_string(),
                    traceback,
                }
            }
        }
    }
}
