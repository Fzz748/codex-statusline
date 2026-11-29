use crate::render::Config;
use crate::snapshot::Snapshot;
use crate::speed::Tracker;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::time::Instant;

pub const NAME: &str = "codex-statusline";
pub const TOOL: &str = "statusline";
const URI: &str = "ui://codex-statusline/footer";
const SNAPSHOT: &str = "com.openai/codex-statusline-state";
const MAX_LINE_BYTES: usize = 1024 * 1024;

pub fn serve(mut input: impl BufRead, mut output: impl Write, config: Config) -> io::Result<()> {
    let mut tracker = Tracker::default();
    let mut line = Vec::new();
    while let Some(oversize) = read_line(&mut input, &mut line)? {
        let response = if oversize {
            Some(error(
                Value::Null,
                -32700,
                "Parse error: request exceeds size limit",
            ))
        } else {
            match serde_json::from_slice(&line) {
                Ok(request) => dispatch(&request, &config, &mut tracker),
                Err(_) => Some(error(Value::Null, -32700, "Parse error")),
            }
        };
        if let Some(reply) = response {
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

// Drain an oversized line through its delimiter without letting it allocate unbounded memory.
fn read_line(input: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Option<bool>> {
    line.clear();
    let mut oversize = false;
    loop {
        let buffer = input.fill_buf()?;
        if buffer.is_empty() {
            return Ok((oversize || !line.is_empty()).then_some(oversize));
        }
        let end = buffer.iter().position(|&byte| byte == b'\n');
        let length = end.unwrap_or(buffer.len());
        if !oversize {
            oversize = line.len() + length > MAX_LINE_BYTES;
            if !oversize {
                line.extend_from_slice(&buffer[..length]);
            }
        }
        input.consume(length + usize::from(end.is_some()));
        if end.is_some() {
            return Ok(Some(oversize));
        }
    }
}

fn dispatch(request: &Value, config: &Config, tracker: &mut Tracker) -> Option<Value> {
    let id = request.get("id");
    let Some(method) = request["method"]
        .as_str()
        .filter(|_| request["jsonrpc"] == "2.0")
    else {
        return Some(error(Value::Null, -32600, "Invalid request"));
    };
    let id = id?;
    if !(id.is_string() || id.is_number() || id.is_null()) {
        return Some(error(Value::Null, -32600, "Invalid request"));
    }
    let params = &request["params"];
    let result = if request.get("params").is_some() && !params.is_object() {
        Err((-32602, "Invalid parameters"))
    } else {
        respond(method, params, config, tracker)
    };
    Some(match result {
        Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
        Err((code, message)) => error(id.clone(), code, message),
    })
}

fn respond(
    method: &str,
    params: &Value,
    config: &Config,
    tracker: &mut Tracker,
) -> Result<Value, (i32, &'static str)> {
    Ok(match method {
        "initialize" => {
            let version = match params["protocolVersion"].as_str() {
                Some("2025-11-25") => "2025-11-25",
                _ => "2025-06-18",
            };
            json!({
                "protocolVersion": version, "capabilities": {"tools": {}, "resources": {}},
                "serverInfo": {"name": NAME, "version": env!("CARGO_PKG_VERSION")}
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":[{
            "name": TOOL, "title": "Codex Statusline",
            "description": "Show model, throughput, usage and agent state in the Codex footer.",
            "inputSchema": {"type":"object","properties":{}},
            "_meta": {"openai/ui":{"entrypoints":[{"type":"statusline","resourceUri":URI}]}}
        }]}),
        "tools/call" if params["name"] == TOOL => json!({"content":[{
            "type":"text", "text":format!("The statusline resource is {URI}.")
        }]}),
        "tools/call" => return Err((-32602, "Unknown tool name")),
        "resources/list" => {
            json!({"resources":[{"name":"footer","uri":URI,"mimeType":"application/json"}]})
        }
        "resources/templates/list" => json!({"resourceTemplates":[]}),
        "resources/read" if params["uri"] == URI => {
            let snapshot = Snapshot::new(&params["_meta"][SNAPSHOT]);
            let rates = tracker.observe(
                snapshot.id(),
                snapshot.output_tokens(),
                snapshot.agent(),
                Instant::now(),
            );
            let tree = config.render(snapshot, rates);
            json!({"contents":[{"uri":URI,"mimeType":"application/json","text":tree.to_string()}]})
        }
        "resources/read" => return Err((-32602, "Unknown resource URI")),
        _ => return Err((-32601, "Method not found")),
    })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
