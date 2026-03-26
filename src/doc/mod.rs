// Documentation generator for DSL-Lang
//
// Scans the AST for doc comments (## ...) on fn/struct/enum declarations
// and emits a self-contained Markdown document and an HTML page.
//
// Usage:
//   dsl-lang --doc <file.dsl>            → prints Markdown to stdout
//   dsl-lang --doc <file.dsl> --html     → prints self-contained HTML to stdout
//   dsl-lang --doc <file.dsl> -o out.md  → writes Markdown to file

use crate::ast::{Program, Item};

// ── Public entry points ──────────────────────────────────────────────────────

/// Generate Markdown documentation from a parsed program.
pub fn generate_markdown(program: &Program, module_name: &str) -> String {
    let mut out = String::new();

    out.push_str(&format!("# `{}` — DSL-Lang Module Documentation\n\n", module_name));

    let mut fn_entries: Vec<FnEntry> = Vec::new();
    let mut struct_entries: Vec<StructEntry> = Vec::new();
    let mut enum_entries: Vec<EnumEntry> = Vec::new();

    for item in &program.items {
        match item {
            Item::Function(f) if !f.doc_comment.is_empty() => {
                let params: Vec<String> = f.params.iter().map(|p| {
                    if let Some(ty) = &p.ty {
                        format!("{}: {}", p.name, crate::fmt::format_type(ty))
                    } else {
                        p.name.clone()
                    }
                }).collect();
                let ret = f.return_type.as_ref()
                    .map(|t| format!(" -> {}", crate::fmt::format_type(t)))
                    .unwrap_or_default();
                fn_entries.push(FnEntry {
                    signature: format!("fn {}({}){}", f.name, params.join(", "), ret),
                    doc: f.doc_comment.join("\n"),
                });
            }
            Item::Struct(s) if !s.doc_comment.is_empty() => {
                let fields: Vec<String> = s.fields.iter().map(|f| {
                    format!("  {}: {}", f.name, crate::fmt::format_type(&f.ty))
                }).collect();
                struct_entries.push(StructEntry {
                    name: s.name.clone(),
                    fields_str: fields.join("\n"),
                    doc: s.doc_comment.join("\n"),
                });
            }
            Item::Enum(e) if !e.doc_comment.is_empty() => {
                let variants: Vec<String> = e.variants.iter().map(|v| {
                    if v.fields.is_empty() {
                        format!("  {}", v.name)
                    } else {
                        let tys: Vec<String> = v.fields.iter()
                            .map(|t| crate::fmt::format_type(t))
                            .collect();
                        format!("  {}({})", v.name, tys.join(", "))
                    }
                }).collect();
                enum_entries.push(EnumEntry {
                    name: e.name.clone(),
                    variants_str: variants.join("\n"),
                    doc: e.doc_comment.join("\n"),
                });
            }
            _ => {}
        }
    }

    if !fn_entries.is_empty() {
        out.push_str("## Functions\n\n");
        for entry in &fn_entries {
            out.push_str(&format!("### `{}`\n\n", entry.signature));
            out.push_str(&entry.doc);
            out.push_str("\n\n---\n\n");
        }
    }

    if !struct_entries.is_empty() {
        out.push_str("## Structs\n\n");
        for entry in &struct_entries {
            out.push_str(&format!("### `{}`\n\n", entry.name));
            out.push_str(&entry.doc);
            out.push_str("\n\n```\n");
            out.push_str(&entry.fields_str);
            out.push_str("\n```\n\n---\n\n");
        }
    }

    if !enum_entries.is_empty() {
        out.push_str("## Enums\n\n");
        for entry in &enum_entries {
            out.push_str(&format!("### `{}`\n\n", entry.name));
            out.push_str(&entry.doc);
            out.push_str("\n\n```\n");
            out.push_str(&entry.variants_str);
            out.push_str("\n```\n\n---\n\n");
        }
    }

    if fn_entries.is_empty() && struct_entries.is_empty() && enum_entries.is_empty() {
        out.push_str("*No documented items found. Add `## doc comment` lines before fn/struct/enum declarations.*\n");
    }

    out
}

/// Generate self-contained HTML documentation.
pub fn generate_html(program: &Program, module_name: &str) -> String {
    let md = generate_markdown(program, module_name);
    // Convert basic Markdown to HTML (no external deps)
    let body = md_to_html(&md);

    format!(r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{} — DSL-Lang Docs</title>
<style>
  body {{ font-family: system-ui, sans-serif; max-width: 860px; margin: 40px auto; padding: 0 20px; line-height: 1.6; color: #1a1a1a; }}
  h1 {{ color: #2563eb; border-bottom: 2px solid #2563eb; padding-bottom: 8px; }}
  h2 {{ color: #1e40af; margin-top: 2em; }}
  h3 {{ font-family: monospace; background: #f1f5f9; padding: 6px 10px; border-radius: 4px; border-left: 3px solid #2563eb; }}
  pre, code {{ background: #f8fafc; border: 1px solid #e2e8f0; border-radius: 4px; padding: 2px 6px; font-family: monospace; }}
  pre {{ padding: 12px 16px; overflow-x: auto; }}
  hr {{ border: none; border-top: 1px solid #e2e8f0; margin: 24px 0; }}
  p {{ margin: 0.5em 0; }}
</style>
</head>
<body>
{}
<footer style="margin-top:3em;color:#64748b;font-size:0.85em">Generated by <strong>dsl-lang --doc</strong></footer>
</body>
</html>"#, module_name, body)
}

// ── Internal helpers ─────────────────────────────────────────────────────────

struct FnEntry { signature: String, doc: String }
struct StructEntry { name: String, fields_str: String, doc: String }
struct EnumEntry { name: String, variants_str: String, doc: String }

/// Very lightweight Markdown → HTML converter (handles headings, code blocks, hr, paragraphs).
fn md_to_html(md: &str) -> String {
    let mut html = String::new();
    let mut in_code_block = false;
    let mut para_lines: Vec<String> = Vec::new();

    let flush_para = |lines: &mut Vec<String>, out: &mut String| {
        let text = lines.join(" ").trim().to_string();
        if !text.is_empty() {
            out.push_str(&format!("<p>{}</p>\n", escape_html(&text)));
        }
        lines.clear();
    };

    for line in md.lines() {
        if line.starts_with("```") {
            flush_para(&mut para_lines, &mut html);
            if in_code_block {
                html.push_str("</pre>\n");
                in_code_block = false;
            } else {
                html.push_str("<pre><code>");
                in_code_block = true;
            }
            continue;
        }
        if in_code_block {
            html.push_str(&escape_html(line));
            html.push('\n');
            continue;
        }
        if line.starts_with("### ") {
            flush_para(&mut para_lines, &mut html);
            let text = &line[4..];
            // strip surrounding backticks if present
            let clean = text.trim_matches('`');
            html.push_str(&format!("<h3><code>{}</code></h3>\n", escape_html(clean)));
        } else if line.starts_with("## ") {
            flush_para(&mut para_lines, &mut html);
            html.push_str(&format!("<h2>{}</h2>\n", escape_html(&line[3..])));
        } else if line.starts_with("# ") {
            flush_para(&mut para_lines, &mut html);
            html.push_str(&format!("<h1>{}</h1>\n", escape_html(&line[2..])));
        } else if line == "---" {
            flush_para(&mut para_lines, &mut html);
            html.push_str("<hr>\n");
        } else if line.trim().is_empty() {
            flush_para(&mut para_lines, &mut html);
        } else {
            para_lines.push(line.to_string());
        }
    }
    flush_para(&mut para_lines, &mut html);
    html
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
     .replace('<', "&lt;")
     .replace('>', "&gt;")
     .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Program {
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        crate::parser::Parser::new(tokens).parse_program().unwrap()
    }

    #[test]
    fn test_doc_comment_attached_to_fn() {
        let src = "## Computes the square of x\nfn square(x) { x * x }";
        let prog = parse(src);
        if let Item::Function(f) = &prog.items[0] {
            assert_eq!(f.doc_comment, vec!["Computes the square of x"]);
        } else {
            panic!("expected function");
        }
    }

    #[test]
    fn test_doc_comment_multiple_lines() {
        let src = "## First line\n## Second line\nfn f(x) { x }";
        let prog = parse(src);
        if let Item::Function(f) = &prog.items[0] {
            assert_eq!(f.doc_comment.len(), 2);
            assert_eq!(f.doc_comment[0], "First line");
            assert_eq!(f.doc_comment[1], "Second line");
        } else {
            panic!("expected function");
        }
    }

    #[test]
    fn test_no_doc_comment_is_empty() {
        let src = "fn f(x) { x }";
        let prog = parse(src);
        if let Item::Function(f) = &prog.items[0] {
            assert!(f.doc_comment.is_empty());
        } else {
            panic!("expected function");
        }
    }

    #[test]
    fn test_doc_comment_on_struct() {
        let src = "## A 2D point\nstruct Point { x: int, y: int }";
        let prog = parse(src);
        if let Item::Struct(s) = &prog.items[0] {
            assert_eq!(s.doc_comment, vec!["A 2D point"]);
        } else {
            panic!("expected struct");
        }
    }

    #[test]
    fn test_generate_markdown_contains_fn_name() {
        let src = "## Returns x squared\nfn square(x) { x * x }";
        let prog = parse(src);
        let md = generate_markdown(&prog, "mymodule");
        assert!(md.contains("square"));
        assert!(md.contains("Returns x squared"));
    }

    #[test]
    fn test_generate_html_is_valid() {
        let src = "## A simple function\nfn add(a, b) { a + b }";
        let prog = parse(src);
        let html = generate_html(&prog, "mymodule");
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("A simple function"));
        assert!(html.contains("add"));
    }

    #[test]
    fn test_regular_comment_not_doc() {
        // Plain # comment should NOT produce a doc comment
        let src = "# regular comment\nfn f(x) { x }";
        let prog = parse(src);
        if let Item::Function(f) = &prog.items[0] {
            assert!(f.doc_comment.is_empty(), "plain comment should not be doc");
        } else {
            panic!("expected function");
        }
    }
}
