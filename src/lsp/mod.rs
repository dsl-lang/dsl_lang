// DSL-Lang Language Server Protocol server
//
// Provides: hover, completion, formatting, and diagnostics (sema errors +
// lint warnings) over stdio using the Language Server Protocol.

#![allow(dead_code)]

use tower_lsp::jsonrpc::Result as JsonRpcResult;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer, LspService, Server};

use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::sema::Analyzer;
use crate::lint;
use crate::fmt;

// ─── Server struct ────────────────────────────────────────────────────────

pub struct DslLangServer {
    client: Client,
}

// ─── LanguageServer impl ──────────────────────────────────────────────────

#[tower_lsp::async_trait]
impl LanguageServer for DslLangServer {
    async fn initialize(&self, _params: InitializeParams) -> JsonRpcResult<InitializeResult> {
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                completion_provider: Some(CompletionOptions::default()),
                document_formatting_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "dsl-lang-lsp".to_string(),
                version: Some("0.1.0".to_string()),
            }),
        })
    }

    async fn initialized(&self, _params: InitializedParams) {
        self.client
            .log_message(MessageType::INFO, "DSL-Lang LSP server initialized")
            .await;
    }

    async fn shutdown(&self) -> JsonRpcResult<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let text = params.text_document.text;
        self.analyze_and_publish(uri, text).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        if let Some(change) = params.content_changes.into_iter().last() {
            let uri = params.text_document.uri;
            self.analyze_and_publish(uri, change.text).await;
        }
    }

    async fn hover(&self, params: HoverParams) -> JsonRpcResult<Option<Hover>> {
        let uri = &params.text_document_position_params.text_document.uri;
        let pos = params.text_document_position_params.position;

        // Try to read the file from the URI path
        let path = match uri.to_file_path() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };

        let tokens = match Lexer::new(&source).tokenize() {
            Ok(t) => t,
            Err(_) => return Ok(None),
        };
        let program = match Parser::new(tokens).parse_program() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };

        // Find top-level item containing the cursor position
        let line = pos.line + 1; // LSP is 0-based, our spans are 1-based
        let col = pos.character + 1;

        for item in &program.items {
            if let Some(info) = item_hover_info(item, line as usize, col as usize) {
                return Ok(Some(Hover {
                    contents: HoverContents::Markup(MarkupContent {
                        kind: MarkupKind::Markdown,
                        value: info,
                    }),
                    range: None,
                }));
            }
        }

        Ok(None)
    }

    async fn formatting(
        &self,
        params: DocumentFormattingParams,
    ) -> JsonRpcResult<Option<Vec<TextEdit>>> {
        let path = match params.text_document.uri.to_file_path() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };

        let tokens = match Lexer::new(&source).tokenize() {
            Ok(t) => t,
            Err(_) => return Ok(None),
        };
        let program = match Parser::new(tokens).parse_program() {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };

        let formatted = fmt::format(&program);

        // Replace the entire document
        let line_count = source.lines().count() as u32;
        let last_col = source.lines().last().map(|l| l.len() as u32).unwrap_or(0);

        Ok(Some(vec![TextEdit {
            range: Range {
                start: Position { line: 0, character: 0 },
                end: Position { line: line_count, character: last_col },
            },
            new_text: formatted,
        }]))
    }

    async fn completion(
        &self,
        _params: CompletionParams,
    ) -> JsonRpcResult<Option<CompletionResponse>> {
        let items = completion_items();
        Ok(Some(CompletionResponse::Array(items)))
    }
}

// ─── analyze_and_publish ──────────────────────────────────────────────────

impl DslLangServer {
    async fn analyze_and_publish(&self, uri: Url, text: String) {
        let mut diagnostics = Vec::new();

        // Lex
        let tokens = match Lexer::new(&text).tokenize() {
            Ok(t) => t,
            Err(e) => {
                diagnostics.push(Diagnostic {
                    range: Range {
                        start: Position { line: 0, character: 0 },
                        end: Position { line: 0, character: 1 },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    message: format!("Lex error: {}", e),
                    ..Default::default()
                });
                self.client.publish_diagnostics(uri, diagnostics, None).await;
                return;
            }
        };

        // Parse
        let program = match Parser::new(tokens).parse_program() {
            Ok(p) => p,
            Err(e) => {
                diagnostics.push(Diagnostic {
                    range: Range {
                        start: Position { line: 0, character: 0 },
                        end: Position { line: 0, character: 1 },
                    },
                    severity: Some(DiagnosticSeverity::ERROR),
                    message: format!("Parse error: {}", e),
                    ..Default::default()
                });
                self.client.publish_diagnostics(uri, diagnostics, None).await;
                return;
            }
        };

        // Sema errors → Error diagnostics
        let mut analyzer = Analyzer::new();
        if let Err(errors) = analyzer.analyze(&program) {
            for err in errors {
                let range = span_to_range_sema(&err.span);
                diagnostics.push(Diagnostic {
                    range,
                    severity: Some(DiagnosticSeverity::ERROR),
                    code: None,
                    source: Some("dsl-lang-sema".to_string()),
                    message: err.message.clone(),
                    ..Default::default()
                });
            }
        }

        // Lint warnings → Warning diagnostics
        let lint_warnings = lint::lint(&program);
        for w in lint_warnings {
            let range = span_to_range_lint(&w.span);
            diagnostics.push(Diagnostic {
                range,
                severity: Some(DiagnosticSeverity::WARNING),
                code: Some(NumberOrString::String(w.code.to_string())),
                source: Some("dsl-lang-lint".to_string()),
                message: w.message.clone(),
                ..Default::default()
            });
        }

        self.client.publish_diagnostics(uri, diagnostics, None).await;
    }
}

// ─── Span → LSP Range helpers ─────────────────────────────────────────────

fn span_to_range_sema(span: &crate::lexer::Span) -> Range {
    Range {
        start: Position {
            line: span.line as u32 - 1,
            character: span.col as u32 - 1,
        },
        end: Position {
            line: span.line as u32 - 1,
            character: span.col as u32 + (span.end - span.start) as u32 - 1,
        },
    }
}

fn span_to_range_lint(span: &crate::lexer::Span) -> Range {
    Range {
        start: Position {
            line: span.line as u32 - 1,
            character: span.col as u32 - 1,
        },
        end: Position {
            line: span.line as u32 - 1,
            character: span.col as u32 + (span.end - span.start) as u32 - 1,
        },
    }
}

// ─── Hover helper: find item at position ─────────────────────────────────

fn item_hover_info(item: &crate::ast::Item, line: usize, _col: usize) -> Option<String> {
    use crate::ast::Item;
    match item {
        Item::Function(decl) => {
            if decl.span.line == line {
                let params: Vec<String> = decl.params.iter().map(|p| p.name.clone()).collect();
                let ret = decl
                    .return_type
                    .as_ref()
                    .map(|t| format!(" -> {}", fmt_type_hover(t)))
                    .unwrap_or_default();
                return Some(format!(
                    "**fn** `{}`({}){}",
                    decl.name,
                    params.join(", "),
                    ret
                ));
            }
        }
        Item::Struct(decl) => {
            if decl.span.line == line {
                return Some(format!("**struct** `{}`", decl.name));
            }
        }
        Item::Enum(decl) => {
            if decl.span.line == line {
                return Some(format!("**enum** `{}`", decl.name));
            }
        }
        Item::Trait(decl) => {
            if decl.span.line == line {
                return Some(format!("**trait** `{}`", decl.name));
            }
        }
        Item::Impl(block) => {
            if block.span.line == line {
                return Some(format!("**impl** `{}`", block.target));
            }
        }
        _ => {}
    }
    None
}

fn fmt_type_hover(ty: &crate::ast::TypeAnnotation) -> String {
    use crate::ast::TypeAnnotation;
    match ty {
        TypeAnnotation::Named(n) => n.clone(),
        TypeAnnotation::Array(inner) => format!("[{}]", fmt_type_hover(inner)),
        TypeAnnotation::Function(params, ret) => {
            let ps: Vec<String> = params.iter().map(fmt_type_hover).collect();
            format!("({}) -> {}", ps.join(", "), fmt_type_hover(ret))
        }
        TypeAnnotation::Generic(name, args) => {
            let as_: Vec<String> = args.iter().map(fmt_type_hover).collect();
            format!("{}[{}]", name, as_.join(", "))
        }
        TypeAnnotation::Tensor(inner, _) => format!("tensor[{}]", fmt_type_hover(inner)),
    }
}

// ─── Completion items ─────────────────────────────────────────────────────

fn completion_items() -> Vec<CompletionItem> {
    let keywords = [
        "let", "let mut", "fn", "return", "if", "else", "while", "for", "in",
        "break", "continue", "struct", "impl", "trait", "match", "enum",
        "true", "false", "and", "or", "not", "import", "grad",
    ];

    let builtins = [
        "show", "len", "push", "range", "type_of", "to_string", "to_int",
        "to_float", "input", "map", "filter", "reduce", "unwrap", "is_some",
        "is_ok", "tensor", "zeros", "ones", "tensor_shape", "reshape",
        "transpose", "matmul", "arange", "linspace", "sum", "mean", "max_val",
        "min_val", "flatten", "eye", "dot", "std_dev", "variance",
        "read_csv", "read_json", "read_excel", "write_csv", "write_json",
        "df_shape", "df_column", "df_head",
        "plot_line", "plot_bar", "plot_scatter", "plot_hist", "plot_save", "plot_show",
        "parallel_map", "parallel_reduce", "pfor", "num_threads",
    ];

    let mut items: Vec<CompletionItem> = keywords
        .iter()
        .map(|kw| CompletionItem {
            label: kw.to_string(),
            kind: Some(CompletionItemKind::KEYWORD),
            ..Default::default()
        })
        .collect();

    for builtin in &builtins {
        items.push(CompletionItem {
            label: builtin.to_string(),
            kind: Some(CompletionItemKind::FUNCTION),
            ..Default::default()
        });
    }

    items
}

// ─── Public entry point ───────────────────────────────────────────────────

/// Start the LSP server reading/writing on stdio.
pub fn run_lsp_server() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(run_lsp_async());
}

async fn run_lsp_async() {
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();
    let (service, socket) = LspService::new(|client| DslLangServer { client });
    Server::new(stdin, stdout, socket).serve(service).await;
}
