// DSL-Lang Debug Adapter Protocol (DAP) server
//
// Implements the Debug Adapter Protocol over stdio (Content-Length framing,
// same wire format as LSP). Provides:
//   - Breakpoints (setBreakpoints, line-based)
//   - Launch / attach
//   - Step over, step in, step out, continue
//   - Stack frames + scopes
//   - Variable inspection (locals, globals)
//   - Output events (show() output forwarded to Debug Console)
//
// The server drives DSL-Lang's tree-walking interpreter in a "debuggable"
// mode: before each statement is executed, the runtime checks whether a
// breakpoint is set on that line and, if so, suspends execution and waits
// for a DAP request before proceeding.
//
// Wire protocol:  Content-Length: <N>\r\n\r\n<JSON>
// Entry point:    dap::run_dap_server()   (called from main.rs via --dap)

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ─── DAP message types ────────────────────────────────────────────────────

/// Every message on the wire is one of these three shapes.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum DapMessage {
    Request(DapRequest),
    Response(DapResponse),
    Event(DapEvent),
}

#[derive(Debug, Serialize, Deserialize)]
struct DapRequest {
    seq: i64,
    command: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Debug, Serialize, Deserialize)]
struct DapResponse {
    seq: i64,
    request_seq: i64,
    success: bool,
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DapEvent {
    seq: i64,
    event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
}

// ─── Debugger state ───────────────────────────────────────────────────────

/// Reason the program paused.
#[derive(Debug, Clone, PartialEq)]
pub enum StopReason {
    Breakpoint,
    Step,
    Pause,
    Entry,
    Exception,
}

impl StopReason {
    fn as_str(&self) -> &'static str {
        match self {
            StopReason::Breakpoint => "breakpoint",
            StopReason::Step       => "step",
            StopReason::Pause      => "pause",
            StopReason::Entry      => "entry",
            StopReason::Exception  => "exception",
        }
    }
}

/// Execution control commands sent from the DAP handler to the interpreter.
#[derive(Debug, Clone, PartialEq)]
pub enum DebugControl {
    /// Run until next breakpoint or end.
    Continue,
    /// Execute one statement then pause.
    StepOver,
    /// Step into a function call (same as StepOver in tree-walker, we track depth).
    StepIn,
    /// Step out of current function.
    StepOut,
    /// Kill the program.
    Terminate,
}

/// Shared debug state between the DAP handler thread and the interpreter thread.
#[derive(Debug)]
pub struct DebugState {
    /// Active breakpoints: source_path → set of 1-based line numbers.
    pub breakpoints: HashMap<String, HashSet<u32>>,
    /// Pending control action for the interpreter.
    pub control: Option<DebugControl>,
    /// Whether the interpreter is currently paused.
    pub paused: bool,
    /// Current source file being executed.
    pub current_file: String,
    /// Current line being executed (1-based).
    pub current_line: u32,
    /// Current column (1-based).
    pub current_col: u32,
    /// Call stack frames: (function_name, file, line).
    pub call_stack: Vec<StackFrame>,
    /// Local variables per frame (frame_id → [(name, value_str)]).
    pub locals: HashMap<usize, Vec<(String, String)>>,
    /// Global variables [(name, value_str)].
    pub globals: Vec<(String, String)>,
    /// Whether --stop-on-entry was requested.
    pub stop_on_entry: bool,
    /// Whether the program has finished.
    pub terminated: bool,
}

#[derive(Debug, Clone)]
pub struct StackFrame {
    pub id: usize,
    pub name: String,
    pub file: String,
    pub line: u32,
    pub col: u32,
}

impl DebugState {
    fn new() -> Self {
        DebugState {
            breakpoints: HashMap::new(),
            control: None,
            paused: false,
            current_file: String::new(),
            current_line: 0,
            current_col: 0,
            call_stack: vec![StackFrame {
                id: 0,
                name: "<main>".into(),
                file: String::new(),
                line: 1,
                col: 1,
            }],
            locals: HashMap::new(),
            globals: Vec::new(),
            stop_on_entry: false,
            terminated: false,
        }
    }

    /// Returns true if execution should pause at (file, line).
    pub fn should_break(&self, file: &str, line: u32) -> bool {
        if let Some(lines) = self.breakpoints.get(file) {
            lines.contains(&line)
        } else {
            false
        }
    }
}

// ─── DAP server ───────────────────────────────────────────────────────────

struct DapServer {
    seq: i64,
    state: Arc<Mutex<DebugState>>,
    /// Source file path received in the launch request.
    launch_path: Option<String>,
}

impl DapServer {
    fn new(state: Arc<Mutex<DebugState>>) -> Self {
        DapServer { seq: 1, state, launch_path: None }
    }

    // ── Wire I/O ──────────────────────────────────────────────────────────

    /// Read one DAP message from stdin (Content-Length framing).
    fn read_message(reader: &mut dyn BufRead) -> io::Result<Option<Value>> {
        // Read headers until blank line
        let mut content_length: usize = 0;
        loop {
            let mut header = String::new();
            let n = reader.read_line(&mut header)?;
            if n == 0 {
                return Ok(None); // EOF
            }
            let header = header.trim_end_matches(|c| c == '\r' || c == '\n');
            if header.is_empty() {
                break; // blank line = end of headers
            }
            if let Some(rest) = header.strip_prefix("Content-Length: ") {
                content_length = rest.trim().parse().unwrap_or(0);
            }
        }
        if content_length == 0 {
            return Ok(None);
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body)?;
        let v: Value = serde_json::from_slice(&body)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Some(v))
    }

    /// Write one DAP message to stdout (Content-Length framing).
    fn write_message(writer: &mut dyn Write, seq: &mut i64, msg: Value) -> io::Result<()> {
        let mut obj = msg;
        // Stamp seq if not already set
        if obj.get("seq").is_none() {
            obj["seq"] = json!(*seq);
            *seq += 1;
        }
        let json_str = serde_json::to_string(&obj)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        let bytes = json_str.as_bytes();
        write!(writer, "Content-Length: {}\r\n\r\n", bytes.len())?;
        writer.write_all(bytes)?;
        writer.flush()?;
        Ok(())
    }

    // ── Response / event helpers ──────────────────────────────────────────

    fn success_response(&self, req_seq: i64, command: &str, body: Value) -> Value {
        json!({
            "type": "response",
            "seq": 0,       // will be stamped by write_message
            "request_seq": req_seq,
            "success": true,
            "command": command,
            "body": body
        })
    }

    fn error_response(&self, req_seq: i64, command: &str, msg: &str) -> Value {
        json!({
            "type": "response",
            "seq": 0,
            "request_seq": req_seq,
            "success": false,
            "command": command,
            "message": msg,
            "body": {}
        })
    }

    fn event(&self, event: &str, body: Value) -> Value {
        json!({
            "type": "event",
            "seq": 0,
            "event": event,
            "body": body
        })
    }

    // ── Request handlers ──────────────────────────────────────────────────

    fn handle_initialize(&self, req_seq: i64) -> Value {
        self.success_response(req_seq, "initialize", json!({
            "supportsConfigurationDoneRequest": true,
            "supportsFunctionBreakpoints": false,
            "supportsConditionalBreakpoints": false,
            "supportsHitConditionalBreakpoints": false,
            "supportsEvaluateForHovers": true,
            "supportsStepBack": false,
            "supportsSetVariable": false,
            "supportsRestartFrame": false,
            "supportsGotoTargetsRequest": false,
            "supportsStepInTargetsRequest": false,
            "supportsCompletionsRequest": false,
            "supportsModulesRequest": false,
            "supportsRestartRequest": false,
            "supportsExceptionOptions": false,
            "supportsValueFormattingOptions": false,
            "supportsExceptionInfoRequest": false,
            "supportTerminateDebuggee": true,
            "supportsDelayedStackTraceLoading": false,
            "supportsLoadedSourcesRequest": false,
            "supportsLogPoints": false,
            "supportsTerminateThreadsRequest": false,
            "supportsSetExpression": false,
            "supportsTerminateRequest": true,
            "supportsDataBreakpoints": false,
            "supportsReadMemoryRequest": false,
            "supportsDisassembleRequest": false,
        }))
    }

    fn handle_launch(&mut self, req_seq: i64, args: &Value) -> Value {
        let path = args.get("program")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let stop_on_entry = args.get("stopOnEntry")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        self.launch_path = Some(path.clone());

        {
            let mut st = self.state.lock().unwrap();
            st.current_file = path.clone();
            st.stop_on_entry = stop_on_entry;
            if let Some(frame) = st.call_stack.first_mut() {
                frame.file = path;
            }
        }

        self.success_response(req_seq, "launch", json!({}))
    }

    fn handle_set_breakpoints(&self, req_seq: i64, args: &Value) -> Value {
        let source_path = args
            .get("source").and_then(|s| s.get("path"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let requested: Vec<u32> = args
            .get("breakpoints")
            .and_then(|b| b.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|bp| bp.get("line").and_then(|l| l.as_u64()))
                    .map(|l| l as u32)
                    .collect()
            })
            .unwrap_or_default();

        {
            let mut st = self.state.lock().unwrap();
            if requested.is_empty() {
                st.breakpoints.remove(&source_path);
            } else {
                st.breakpoints.insert(source_path, requested.iter().cloned().collect());
            }
        }

        // Echo back all breakpoints as "verified"
        let verified: Vec<Value> = requested.iter().map(|&line| {
            json!({ "verified": true, "line": line })
        }).collect();

        self.success_response(req_seq, "setBreakpoints", json!({
            "breakpoints": verified
        }))
    }

    fn handle_configuration_done(&self, req_seq: i64) -> Value {
        // Signal interpreter to start (or stop at entry if requested)
        {
            let mut st = self.state.lock().unwrap();
            if st.stop_on_entry {
                st.control = Some(DebugControl::StepOver);
            } else {
                st.control = Some(DebugControl::Continue);
            }
        }
        self.success_response(req_seq, "configurationDone", json!({}))
    }

    fn handle_threads(&self, req_seq: i64) -> Value {
        self.success_response(req_seq, "threads", json!({
            "threads": [{ "id": 1, "name": "main" }]
        }))
    }

    fn handle_stack_trace(&self, req_seq: i64, _args: &Value) -> Value {
        let st = self.state.lock().unwrap();
        let frames: Vec<Value> = st.call_stack.iter().rev().map(|f| {
            json!({
                "id": f.id,
                "name": f.name,
                "source": { "path": f.file, "name": std::path::Path::new(&f.file)
                    .file_name().and_then(|n| n.to_str()).unwrap_or(&f.file) },
                "line": f.line,
                "column": f.col
            })
        }).collect();
        self.success_response(req_seq, "stackTrace", json!({
            "stackFrames": frames,
            "totalFrames": frames.len()
        }))
    }

    fn handle_scopes(&self, req_seq: i64, args: &Value) -> Value {
        let frame_id = args.get("frameId").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        self.success_response(req_seq, "scopes", json!({
            "scopes": [
                {
                    "name": "Locals",
                    "variablesReference": frame_id + 1,
                    "expensive": false
                },
                {
                    "name": "Globals",
                    "variablesReference": 9999,
                    "expensive": false
                }
            ]
        }))
    }

    fn handle_variables(&self, req_seq: i64, args: &Value) -> Value {
        let vref = args.get("variablesReference")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;

        let st = self.state.lock().unwrap();

        let vars: Vec<Value> = if vref == 9999 {
            // Globals
            st.globals.iter().map(|(name, val)| {
                json!({
                    "name": name,
                    "value": val,
                    "variablesReference": 0,
                    "type": infer_type_str(val)
                })
            }).collect()
        } else {
            // Locals for frame (variablesReference = frame_id + 1)
            let frame_id = vref.saturating_sub(1);
            st.locals.get(&frame_id).map(|locals| {
                locals.iter().map(|(name, val)| {
                    json!({
                        "name": name,
                        "value": val,
                        "variablesReference": 0,
                        "type": infer_type_str(val)
                    })
                }).collect()
            }).unwrap_or_default()
        };

        self.success_response(req_seq, "variables", json!({ "variables": vars }))
    }

    fn handle_continue(&self, req_seq: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::Continue);
            st.paused = false;
        }
        self.success_response(req_seq, "continue", json!({ "allThreadsContinued": true }))
    }

    fn handle_next(&self, req_seq: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::StepOver);
            st.paused = false;
        }
        self.success_response(req_seq, "next", json!({}))
    }

    fn handle_step_in(&self, req_seq: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::StepIn);
            st.paused = false;
        }
        self.success_response(req_seq, "stepIn", json!({}))
    }

    fn handle_step_out(&self, req_seq: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::StepOut);
            st.paused = false;
        }
        self.success_response(req_seq, "stepOut", json!({}))
    }

    fn handle_pause(&self, req_seq: i64) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::StepOver); // stop at next statement
        }
        self.success_response(req_seq, "pause", json!({}))
    }

    fn handle_evaluate(&self, req_seq: i64, args: &Value) -> Value {
        // Best-effort: return the value of a variable name from current locals/globals
        let expr = args.get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let st = self.state.lock().unwrap();

        // Search locals (top frame) then globals
        let frame_id = st.call_stack.len().saturating_sub(1);
        let found = st.locals.get(&frame_id)
            .and_then(|locals| locals.iter().find(|(n, _)| n == &expr).map(|(_, v)| v.clone()))
            .or_else(|| {
                st.globals.iter().find(|(n, _)| n == &expr).map(|(_, v)| v.clone())
            });

        match found {
            Some(val) => self.success_response(req_seq, "evaluate", json!({
                "result": val,
                "variablesReference": 0,
                "type": infer_type_str(&val)
            })),
            None => self.error_response(req_seq, "evaluate",
                &format!("'{}' not found in current scope", expr)),
        }
    }

    fn handle_disconnect(&self, req_seq: i64, _args: &Value) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::Terminate);
            st.terminated = true;
        }
        self.success_response(req_seq, "disconnect", json!({}))
    }

    fn handle_terminate(&self, req_seq: i64, _args: &Value) -> Value {
        {
            let mut st = self.state.lock().unwrap();
            st.control = Some(DebugControl::Terminate);
            st.terminated = true;
        }
        self.success_response(req_seq, "terminate", json!({}))
    }

    // ── Main dispatch loop ────────────────────────────────────────────────

    fn run(
        &mut self,
        reader: &mut dyn BufRead,
        writer: &mut dyn Write,
    ) -> io::Result<()> {
        // Interpreter runs in a separate thread and signals back via `state`.
        // Main loop: read requests → handle → write responses + events.

        loop {
            // Check if interpreter signalled a stopped event (paused = true)
            let stopped_event = {
                let st = self.state.lock().unwrap();
                if st.paused {
                    let reason = if st.terminated {
                        "exited".to_string()
                    } else {
                        // Determine reason from context
                        let file = &st.current_file;
                        let line = st.current_line;
                        let hit_bp = st.should_break(file, line);
                        if hit_bp { "breakpoint".to_string() } else { "step".to_string() }
                    };
                    Some((reason, st.current_line, st.current_file.clone()))
                } else if st.terminated {
                    Some(("exited".to_string(), 0, String::new()))
                } else {
                    None
                }
            };

            if let Some((reason, line, _file)) = stopped_event {
                // Clear paused flag before emitting event
                {
                    let mut st = self.state.lock().unwrap();
                    st.paused = false;
                }

                if reason == "exited" {
                    let exit_ev = self.event("exited", json!({ "exitCode": 0 }));
                    Self::write_message(writer, &mut self.seq, exit_ev)?;
                    let term_ev = self.event("terminated", json!({}));
                    Self::write_message(writer, &mut self.seq, term_ev)?;
                    return Ok(());
                } else {
                    let stopped_ev = self.event("stopped", json!({
                        "reason": reason,
                        "threadId": 1,
                        "allThreadsStopped": true,
                        "line": line
                    }));
                    Self::write_message(writer, &mut self.seq, stopped_ev)?;
                }
            }

            // Read next request (non-blocking via a short read timeout would be ideal;
            // here we use a simple blocking read since the protocol is request/response)
            let msg = match Self::read_message(reader)? {
                Some(m) => m,
                None => break, // stdin closed
            };

            let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let seq = msg.get("seq").and_then(|v| v.as_i64()).unwrap_or(0);
            let command = msg.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let args = msg.get("arguments").cloned().unwrap_or(json!({}));

            if msg_type != "request" {
                continue;
            }

            let response = match command.as_str() {
                "initialize" => {
                    let r = self.handle_initialize(seq);
                    // After initialize, emit "initialized" event
                    let init_ev = self.event("initialized", json!({}));
                    Self::write_message(writer, &mut self.seq, init_ev)?;
                    r
                }
                "launch"              => self.handle_launch(seq, &args),
                "setBreakpoints"      => self.handle_set_breakpoints(seq, &args),
                "configurationDone"   => {
                    let resp = self.handle_configuration_done(seq);
                    // If stop_on_entry, emit initial stopped event after config
                    let stop_on_entry = self.state.lock().unwrap().stop_on_entry;
                    if stop_on_entry {
                        let file = self.state.lock().unwrap().current_file.clone();
                        let stopped_ev = self.event("stopped", json!({
                            "reason": "entry",
                            "threadId": 1,
                            "allThreadsStopped": true,
                            "description": "Stopped at program entry",
                            "text": file
                        }));
                        Self::write_message(writer, &mut self.seq, stopped_ev)?;
                    }
                    resp
                }
                "threads"             => self.handle_threads(seq),
                "stackTrace"          => self.handle_stack_trace(seq, &args),
                "scopes"              => self.handle_scopes(seq, &args),
                "variables"           => self.handle_variables(seq, &args),
                "continue"            => self.handle_continue(seq),
                "next"                => self.handle_next(seq),
                "stepIn"              => self.handle_step_in(seq),
                "stepOut"             => self.handle_step_out(seq),
                "pause"               => self.handle_pause(seq),
                "evaluate"            => self.handle_evaluate(seq, &args),
                "disconnect"          => {
                    let r = self.handle_disconnect(seq, &args);
                    Self::write_message(writer, &mut self.seq, r)?;
                    return Ok(());
                }
                "terminate"           => {
                    let r = self.handle_terminate(seq, &args);
                    Self::write_message(writer, &mut self.seq, r)?;
                    return Ok(());
                }
                // Gracefully ignore unknown requests
                other => {
                    self.error_response(seq, other, "not supported")
                }
            };

            Self::write_message(writer, &mut self.seq, response)?;
        }

        Ok(())
    }
}

// ─── Debuggable interpreter integration ───────────────────────────────────

/// Run DSL-Lang source in debug mode, pausing at breakpoints and step points.
/// This function is called from the interpreter thread spawned by run_dap_server.
///
/// It drives the normal interpreter pipeline but calls `debug_hook` before
/// each statement, which checks the DebugState and blocks when paused.
pub fn run_debug_session(
    source_path: &str,
    state: Arc<Mutex<DebugState>>,
    output_tx: std::sync::mpsc::Sender<String>,
) {
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::sema::Analyzer;
    use crate::types::infer::InferCtx;
    use crate::codegen::Interpreter;

    let source = match std::fs::read_to_string(source_path) {
        Ok(s) => s,
        Err(e) => {
            let _ = output_tx.send(format!("error: cannot read {}: {}", source_path, e));
            state.lock().unwrap().terminated = true;
            return;
        }
    };

    // Lex
    let tokens = match Lexer::new(&source).tokenize() {
        Ok(t) => t,
        Err(e) => {
            let _ = output_tx.send(format!("Lex error: {}", e));
            state.lock().unwrap().terminated = true;
            return;
        }
    };

    // Parse
    let program = match Parser::new(tokens).parse_program() {
        Ok(p) => p,
        Err(e) => {
            let _ = output_tx.send(format!("Parse error: {}", e));
            state.lock().unwrap().terminated = true;
            return;
        }
    };

    // Semantic analysis (skip for import-heavy programs)
    let has_imports = program.items.iter().any(|i| matches!(i, crate::ast::Item::Import { .. }));
    if !has_imports {
        let mut analyzer = Analyzer::new();
        if let Err(errors) = analyzer.analyze(&program) {
            for e in &errors {
                let _ = output_tx.send(format!("Sema error: {}", e));
            }
            state.lock().unwrap().terminated = true;
            return;
        }
        let mut type_ctx = InferCtx::new();
        if let Err(errors) = type_ctx.infer_program(&program) {
            for e in &errors {
                let _ = output_tx.send(format!("Type error: {}", e));
            }
            state.lock().unwrap().terminated = true;
            return;
        }
    }

    // Wait for configurationDone before starting execution
    // (control will be set to Continue or StepOver by handle_configuration_done)
    loop {
        let ctrl = state.lock().unwrap().control.clone();
        if ctrl.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    // Build a debug-aware interpreter and run
    let mut interp = Interpreter::new();
    let abs = std::path::Path::new(source_path)
        .canonicalize()
        .unwrap_or_else(|_| std::path::PathBuf::from(source_path));
    if let Some(parent) = abs.parent() {
        interp.set_source_dir(parent.to_path_buf());
    }

    // Attach debug hook
    let state_for_hook = Arc::clone(&state);
    let output_tx_hook = output_tx.clone();
    let source_path_str = source_path.to_string();

    interp.set_debug_hook(Box::new(move |line: u32, col: u32, locals: Vec<(String, String)>, globals: Vec<(String, String)>, call_stack: Vec<(String, u32)>| {
        let mut st = state_for_hook.lock().unwrap();

        // Update state
        st.current_line = line;
        st.current_col = col;

        // Update call stack
        let file = st.current_file.clone();
        st.call_stack.clear();
        for (i, (fname, fline)) in call_stack.iter().enumerate() {
            st.call_stack.push(StackFrame {
                id: i,
                name: fname.clone(),
                file: file.clone(),
                line: *fline,
                col: 1,
            });
        }
        if st.call_stack.is_empty() {
            st.call_stack.push(StackFrame {
                id: 0,
                name: "<main>".into(),
                file: file.clone(),
                line,
                col,
            });
        }

        // Update locals/globals
        let frame_id = st.call_stack.len().saturating_sub(1);
        st.locals.insert(frame_id, locals);
        st.globals = globals;

        // Check if we need to pause
        let ctrl = st.control.clone();
        let bp_hit = st.should_break(&source_path_str, line);

        let should_pause = bp_hit || matches!(ctrl, Some(DebugControl::StepOver) | Some(DebugControl::StepIn));

        if bp_hit {
            st.control = None; // clear StepOver after stopping at breakpoint
        } else if matches!(ctrl, Some(DebugControl::StepOver) | Some(DebugControl::StepIn)) {
            st.control = None;
        }

        if should_pause {
            st.paused = true;
            drop(st); // release lock before spinning

            // Spin-wait until the DAP handler sets a new control command
            loop {
                std::thread::sleep(std::time::Duration::from_millis(5));
                let st = state_for_hook.lock().unwrap();
                if st.control.is_some() || st.terminated {
                    // Check terminate
                    if st.terminated || matches!(st.control, Some(DebugControl::Terminate)) {
                        let _ = output_tx_hook.send("__terminate__".to_string());
                        return false; // signal interpreter to stop
                    }
                    return true; // resume
                }
            }
        }

        // Check StepOut: keep running until we're back at a shallower stack depth
        if matches!(ctrl, Some(DebugControl::StepOut)) {
            // Just continue — we don't track depth in this simplified version
        }

        // Terminate if requested
        if matches!(ctrl, Some(DebugControl::Terminate)) || st.terminated {
            return false;
        }

        true // continue execution
    }));

    match interp.eval_program(&program) {
        Ok(val) => {
            if !matches!(val, crate::codegen::Value::Unit) {
                let _ = output_tx.send(format!("{}", val));
            }
        }
        Err(e) => {
            // Emit exception stopped event info
            {
                let mut st = state.lock().unwrap();
                st.paused = true;
            }
            let _ = output_tx.send(format!("Runtime error: {}", e));
        }
    }

    state.lock().unwrap().terminated = true;
}

// ─── Interpreter debug hook integration ───────────────────────────────────
// The Interpreter in codegen/mod.rs needs a hook slot. We add a `set_debug_hook`
// method and call it before each statement execution.
// See codegen/mod.rs — DebugHook type alias is defined there.

// ─── Output forwarding thread ─────────────────────────────────────────────

/// Spawn a thread that reads from `rx` and writes DAP Output events to `writer`.
fn spawn_output_forwarder(
    rx: std::sync::mpsc::Receiver<String>,
    _state: Arc<Mutex<DebugState>>,
    // We send output events back through the same stdout, but we can't share
    // the writer across threads easily. Instead, we buffer outputs in state
    // and the main loop emits them.
) -> std::sync::mpsc::Receiver<String> {
    // Just return rx — the main loop will drain it and emit Output events.
    // This avoids sharing stdout across threads.
    rx
}

// ─── Public entry point ───────────────────────────────────────────────────

/// Start the DAP server reading/writing on stdio.
/// Usage: `dsl-lang --dap`
/// The client (VS Code, nvim-dap, etc.) sends a `launch` request with
/// `{ "program": "path/to/script.dsl" }`.
pub fn run_dap_server() {
    let state = Arc::new(Mutex::new(DebugState::new()));
    let state_for_interp = Arc::clone(&state);

    // Channel for interpreter → DAP output events
    let (output_tx, output_rx) = std::sync::mpsc::channel::<String>();

    // We start the interpreter thread only after receiving the launch request.
    // The launch path is stored in DapServer and the thread is spawned from
    // handle_configuration_done indirectly — here we use a one-shot flag.
    let launch_path_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let launch_path_for_server = Arc::clone(&launch_path_slot);

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());

    let mut server = DapServer::new(Arc::clone(&state));

    // We inline the run loop here so we can spawn the interpreter thread
    // precisely when launch happens.

    let mut interp_started = false;
    let mut seq: i64 = 1;

    loop {
        // Drain any output from the interpreter and emit Output events
        while let Ok(msg) = output_rx.try_recv() {
            if msg == "__terminate__" {
                break;
            }
            let out_ev = server.event("output", json!({
                "category": "stdout",
                "output": format!("{}\n", msg)
            }));
            if DapServer::write_message(&mut writer, &mut seq, out_ev).is_err() {
                return;
            }
        }

        // Check interpreter terminated
        {
            let st = state.lock().unwrap();
            if st.terminated && interp_started {
                let exit_ev = server.event("exited", json!({ "exitCode": 0 }));
                let _ = DapServer::write_message(&mut writer, &mut seq, exit_ev);
                let term_ev = server.event("terminated", json!({}));
                let _ = DapServer::write_message(&mut writer, &mut seq, term_ev);
                return;
            }
        }

        // Check for stopped event (paused by breakpoint/step)
        let stopped = {
            let st = state.lock().unwrap();
            if st.paused {
                let file = st.current_file.clone();
                let line = st.current_line;
                let bp_hit = st.should_break(&file, line);
                let reason = if bp_hit { "breakpoint" } else { "step" }.to_string();
                Some((reason, line))
            } else {
                None
            }
        };
        if let Some((reason, line)) = stopped {
            {
                let mut st = state.lock().unwrap();
                st.paused = false;
            }
            let stopped_ev = server.event("stopped", json!({
                "reason": reason,
                "threadId": 1,
                "allThreadsStopped": true,
                "line": line
            }));
            if DapServer::write_message(&mut writer, &mut seq, stopped_ev).is_err() {
                return;
            }
        }

        // Read next DAP request (with a tiny timeout via non-blocking + sleep)
        // We use a separate thread for blocking reads to avoid starving the event loop.
        // For simplicity in this implementation, we use a blocking read here.
        // In production this would use async I/O (tokio select!).
        let msg = match DapServer::read_message(&mut reader) {
            Ok(Some(m)) => m,
            Ok(None) => break,
            Err(_) => break,
        };

        let msg_type = msg.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if msg_type != "request" {
            continue;
        }

        let req_seq = msg.get("seq").and_then(|v| v.as_i64()).unwrap_or(0);
        let command = msg.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let args = msg.get("arguments").cloned().unwrap_or(json!({}));

        let response = match command.as_str() {
            "initialize" => {
                let r = server.handle_initialize(req_seq);
                let init_ev = server.event("initialized", json!({}));
                if DapServer::write_message(&mut writer, &mut seq, init_ev).is_err() { return; }
                r
            }
            "launch" => {
                let r = server.handle_launch(req_seq, &args);
                // Store path for interpreter thread
                if let Some(path) = server.launch_path.clone() {
                    *launch_path_for_server.lock().unwrap() = Some(path);
                }
                r
            }
            "setBreakpoints"    => server.handle_set_breakpoints(req_seq, &args),
            "setFunctionBreakpoints" => server.success_response(req_seq, "setFunctionBreakpoints", json!({ "breakpoints": [] })),
            "setExceptionBreakpoints" => server.success_response(req_seq, "setExceptionBreakpoints", json!({ "breakpoints": [] })),
            "configurationDone" => {
                let r = server.handle_configuration_done(req_seq);
                // Spawn interpreter thread now (once)
                if !interp_started {
                    if let Some(path) = launch_path_slot.lock().unwrap().clone() {
                        interp_started = true;
                        let st2 = Arc::clone(&state_for_interp);
                        let tx2 = output_tx.clone();
                        std::thread::spawn(move || {
                            run_debug_session(&path, st2, tx2);
                        });
                    }
                }
                let stop_on_entry = state.lock().unwrap().stop_on_entry;
                if stop_on_entry {
                    let file = state.lock().unwrap().current_file.clone();
                    let stopped_ev = server.event("stopped", json!({
                        "reason": "entry",
                        "threadId": 1,
                        "allThreadsStopped": true,
                        "description": "Stopped at entry",
                        "text": file
                    }));
                    if DapServer::write_message(&mut writer, &mut seq, stopped_ev).is_err() { return; }
                }
                r
            }
            "threads"           => server.handle_threads(req_seq),
            "stackTrace"        => server.handle_stack_trace(req_seq, &args),
            "scopes"            => server.handle_scopes(req_seq, &args),
            "variables"         => server.handle_variables(req_seq, &args),
            "continue"          => server.handle_continue(req_seq),
            "next"              => server.handle_next(req_seq),
            "stepIn"            => server.handle_step_in(req_seq),
            "stepOut"           => server.handle_step_out(req_seq),
            "pause"             => server.handle_pause(req_seq),
            "evaluate"          => server.handle_evaluate(req_seq, &args),
            "source"            => server.error_response(req_seq, "source", "not supported"),
            "loadedSources"     => server.success_response(req_seq, "loadedSources", json!({ "sources": [] })),
            "disconnect" | "terminate" => {
                let r = server.handle_disconnect(req_seq, &args);
                if DapServer::write_message(&mut writer, &mut seq, r).is_err() { return; }
                return;
            }
            other => server.error_response(req_seq, other, "not supported"),
        };

        if DapServer::write_message(&mut writer, &mut seq, response).is_err() {
            return;
        }
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────

/// Infer a display type string from a value's string representation.
fn infer_type_str(val: &str) -> &'static str {
    if val == "true" || val == "false" { return "bool"; }
    if val.starts_with('"') { return "string"; }
    if val.starts_with('[') { return "array"; }
    if val.contains('.') {
        if val.parse::<f64>().is_ok() { return "float"; }
    }
    if val.parse::<i64>().is_ok() { return "int"; }
    "value"
}
