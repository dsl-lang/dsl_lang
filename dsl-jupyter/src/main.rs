// DSL-Lang Jupyter Kernel
//
// Implements the Jupyter Messaging Protocol (v5.3) over ZMQ.
// Sockets:
//   shell   — execute_request, kernel_info_request, complete_request
//   iopub   — stream, execute_result, display_data, status, error
//   stdin   — not used in v1
//   control — shutdown_request
//   heartbeat — echo loop
//
// Usage: dsl-jupyter --connection-file /path/to/kernel-XXXX.json
// Install: run install.sh to register the kernel with Jupyter

mod connection;
mod messages;
mod execute;

use connection::ConnectionInfo;
use messages::{JupyterMessage, frames_to_zmq};
use std::sync::Arc;
use tokio::sync::Mutex;
use zeromq::{Socket, SocketRecv, SocketSend, RouterSocket, PubSocket, RepSocket};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Parse --connection-file <path>
    let connection_file = args.windows(2)
        .find(|w| w[0] == "--connection-file")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| {
            eprintln!("Usage: dsl-jupyter --connection-file <path>");
            std::process::exit(1);
        });

    let conn: ConnectionInfo = {
        let text = std::fs::read_to_string(&connection_file)
            .unwrap_or_else(|e| { eprintln!("Cannot read connection file: {}", e); std::process::exit(1); });
        serde_json::from_str(&text)
            .unwrap_or_else(|e| { eprintln!("Cannot parse connection file: {}", e); std::process::exit(1); })
    };

    eprintln!("[dsl-jupyter] Starting kernel (transport={}, ip={})", conn.transport, conn.ip);

    // Bind all sockets
    let hb_addr      = conn.endpoint(conn.hb_port);
    let shell_addr   = conn.endpoint(conn.shell_port);
    let iopub_addr   = conn.endpoint(conn.iopub_port);
    let control_addr = conn.endpoint(conn.control_port);

    // Heartbeat — simple echo loop on a REP socket
    let hb_addr_clone = hb_addr.clone();
    tokio::spawn(async move {
        let mut hb: RepSocket = zeromq::RepSocket::new();
        hb.bind(&hb_addr_clone).await.expect("heartbeat bind failed");
        loop {
            if let Ok(msg) = hb.recv().await {
                let _ = hb.send(msg).await;
            }
        }
    });

    // IOPub socket — kernel broadcasts to all clients
    let mut iopub: PubSocket = zeromq::PubSocket::new();
    iopub.bind(&iopub_addr).await.expect("iopub bind failed");
    let iopub = Arc::new(Mutex::new(iopub));

    // Shared interpreter state (persistent across cells — like IPython)
    let interpreter = Arc::new(Mutex::new(execute::KernelInterpreter::new()));
    let execution_count = Arc::new(Mutex::new(0u32));

    // Control socket — handles shutdown
    let control_addr_clone = control_addr.clone();
    let iopub_ctrl = iopub.clone();
    let conn_key = conn.key.clone();
    tokio::spawn(async move {
        let mut ctrl: RouterSocket = zeromq::RouterSocket::new();
        ctrl.bind(&control_addr_clone).await.expect("control bind failed");
        loop {
            if let Ok(raw) = ctrl.recv().await {
                let msg = match JupyterMessage::from_zmq(&raw, &conn_key) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if msg.header.msg_type == "shutdown_request" {
                    let content = serde_json::json!({ "restart": false, "status": "ok" });
                    let reply = msg.reply("shutdown_reply", content, &conn_key);
                    let _ = ctrl.send(frames_to_zmq(reply.to_zmq(&conn_key))).await;
                    let status_msg = JupyterMessage::status("dead", &msg.header, &conn_key);
                    let _ = iopub_ctrl.lock().await.send(frames_to_zmq(status_msg.to_zmq(&conn_key))).await;
                    eprintln!("[dsl-jupyter] Shutdown requested.");
                    std::process::exit(0);
                }
            }
        }
    });

    // Shell socket — main request/reply channel
    let mut shell: RouterSocket = zeromq::RouterSocket::new();
    shell.bind(&shell_addr).await.expect("shell bind failed");

    eprintln!("[dsl-jupyter] Kernel ready.");

    loop {
        let raw = match shell.recv().await {
            Ok(r) => r,
            Err(e) => { eprintln!("[dsl-jupyter] shell recv error: {}", e); continue; }
        };

        let msg = match JupyterMessage::from_zmq(&raw, &conn.key) {
            Ok(m) => m,
            Err(e) => { eprintln!("[dsl-jupyter] message parse error: {}", e); continue; }
        };

        eprintln!("[dsl-jupyter] received: {}", msg.header.msg_type);

        match msg.header.msg_type.as_str() {
            "kernel_info_request" => {
                let content = kernel_info();
                let reply = msg.reply("kernel_info_reply", content, &conn.key);
                let _ = shell.send(frames_to_zmq(reply.to_zmq(&conn.key))).await;
            }

            "execute_request" => {
                let code = msg.content.get("code")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                // Publish "busy" status
                {
                    let status = JupyterMessage::status("busy", &msg.header, &conn.key);
                    let _ = iopub.lock().await.send(frames_to_zmq(status.to_zmq(&conn.key))).await;
                }

                // Increment execution counter
                let exec_count = {
                    let mut ec = execution_count.lock().await;
                    *ec += 1;
                    *ec
                };

                // Publish execute_input
                {
                    let input_content = serde_json::json!({
                        "code": code,
                        "execution_count": exec_count,
                    });
                    let input_msg = msg.publish("execute_input", input_content, &conn.key);
                    let _ = iopub.lock().await.send(frames_to_zmq(input_msg.to_zmq(&conn.key))).await;
                }

                // Run the code
                let result = {
                    let mut interp = interpreter.lock().await;
                    interp.run_cell(&code)
                };

                match result {
                    execute::CellResult::Ok { text_output, html_output } => {
                        // Stream text output (show() calls)
                        if !text_output.is_empty() {
                            let stream_content = serde_json::json!({
                                "name": "stdout",
                                "text": text_output.join("\n") + "\n",
                            });
                            let stream_msg = msg.publish("stream", stream_content, &conn.key);
                            let _ = iopub.lock().await.send(frames_to_zmq(stream_msg.to_zmq(&conn.key))).await;
                        }

                        // HTML output from plot_show() — emit as rich display_data
                        if let Some(html) = html_output {
                            let display_content = serde_json::json!({
                                "data": { "text/html": html },
                                "metadata": {},
                                "transient": {},
                            });
                            let display_msg = msg.publish("display_data", display_content, &conn.key);
                            let _ = iopub.lock().await.send(frames_to_zmq(display_msg.to_zmq(&conn.key))).await;
                        }

                        // execute_reply: ok
                        let reply_content = serde_json::json!({
                            "status": "ok",
                            "execution_count": exec_count,
                            "user_expressions": {},
                            "payload": [],
                        });
                        let reply = msg.reply("execute_reply", reply_content, &conn.key);
                        let _ = shell.send(frames_to_zmq(reply.to_zmq(&conn.key))).await;
                    }

                    execute::CellResult::Err { ename, evalue, traceback } => {
                        // Publish error on iopub
                        let error_content = serde_json::json!({
                            "ename": ename,
                            "evalue": evalue,
                            "traceback": traceback,
                        });
                        let error_msg = msg.publish("error", error_content, &conn.key);
                        let _ = iopub.lock().await.send(frames_to_zmq(error_msg.to_zmq(&conn.key))).await;

                        // execute_reply: error
                        let reply_content = serde_json::json!({
                            "status": "error",
                            "execution_count": exec_count,
                            "ename": ename,
                            "evalue": evalue,
                            "traceback": traceback,
                        });
                        let reply = msg.reply("execute_reply", reply_content, &conn.key);
                        let _ = shell.send(frames_to_zmq(reply.to_zmq(&conn.key))).await;
                    }
                }

                // Publish "idle" status
                {
                    let status = JupyterMessage::status("idle", &msg.header, &conn.key);
                    let _ = iopub.lock().await.send(frames_to_zmq(status.to_zmq(&conn.key))).await;
                }
            }

            "complete_request" => {
                let code = msg.content.get("code").and_then(|v| v.as_str()).unwrap_or("");
                let cursor_pos = msg.content.get("cursor_pos").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let completions = complete(code, cursor_pos);
                let reply_content = serde_json::json!({
                    "status": "ok",
                    "matches": completions,
                    "cursor_start": cursor_pos.saturating_sub(current_token_len(code, cursor_pos)),
                    "cursor_end": cursor_pos,
                    "metadata": {},
                });
                let reply = msg.reply("complete_reply", reply_content, &conn.key);
                let _ = shell.send(frames_to_zmq(reply.to_zmq(&conn.key))).await;
            }

            "is_complete_request" => {
                let reply_content = serde_json::json!({ "status": "complete", "indent": "" });
                let reply = msg.reply("is_complete_reply", reply_content, &conn.key);
                let _ = shell.send(frames_to_zmq(reply.to_zmq(&conn.key))).await;
            }

            other => {
                eprintln!("[dsl-jupyter] unhandled message type: {}", other);
            }
        }
    }
}

fn kernel_info() -> serde_json::Value {
    serde_json::json!({
        "status": "ok",
        "protocol_version": "5.3",
        "implementation": "dsl-jupyter",
        "implementation_version": "0.1.0",
        "language_info": {
            "name": "dsl",
            "version": "0.1.0",
            "mimetype": "text/x-dsl",
            "file_extension": ".dsl",
            "pygments_lexer": "python",
            "codemirror_mode": "python",
        },
        "banner": "DSL-Lang v0.1.0 — A language for Data Science & Machine Learning",
        "help_links": [],
    })
}

fn complete(code: &str, cursor_pos: usize) -> Vec<String> {
    let prefix = &code[..cursor_pos.min(code.len())];
    let token = prefix.split(|c: char| !c.is_alphanumeric() && c != '_')
        .last()
        .unwrap_or("");

    let keywords = [
        "let", "mut", "fn", "return", "if", "else", "while", "for", "in",
        "break", "continue", "struct", "impl", "trait", "self", "match",
        "enum", "true", "false", "and", "or", "not", "import", "grad",
    ];
    let builtins = [
        "show", "len", "push", "range", "type_of", "to_string", "to_int", "to_float",
        "input", "map", "filter", "reduce", "unwrap", "is_some", "is_ok",
        "tensor", "zeros", "ones", "tensor_shape", "reshape", "transpose",
        "matmul", "arange", "linspace", "sum", "mean", "max_val", "min_val",
        "flatten", "eye", "dot", "std_dev", "variance",
        "read_csv", "read_json", "read_excel", "write_csv", "write_json",
        "df_shape", "df_column", "df_head",
        "plot_line", "plot_bar", "plot_scatter", "plot_hist", "plot_save", "plot_show",
        "parallel_map", "parallel_reduce", "pfor", "num_threads",
    ];

    keywords.iter().chain(builtins.iter())
        .filter(|s| s.starts_with(token))
        .map(|s| s.to_string())
        .collect()
}

fn current_token_len(code: &str, cursor_pos: usize) -> usize {
    let prefix = &code[..cursor_pos.min(code.len())];
    prefix.chars().rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .count()
}
