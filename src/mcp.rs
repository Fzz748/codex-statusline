use crate::render::Config;
use crate::snapshot::Snapshot;
use crate::speed::Tracker;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const NAME: &str = "codex-statusline";
pub const TOOL: &str = "statusline";
const URI: &str = "ui://codex-statusline/footer";
const SNAPSHOT: &str = "com.openai/codex-statusline-state";
const MAX_LINE_BYTES: usize = 1024 * 1024;
const FIRST_READ_GRACE: Duration = Duration::from_millis(50);

struct ConfigState {
    receiver: Receiver<Result<Config, String>>,
    result: Option<Result<Config, String>>,
    grace: Duration,
}

impl ConfigState {
    fn new(receiver: Receiver<Result<Config, String>>) -> Self {
        Self {
            receiver,
            result: None,
            grace: FIRST_READ_GRACE,
        }
    }

    fn for_resource_read(&mut self) -> Result<Option<&Config>, &str> {
        if self.result.is_none() {
            // A local config normally arrives by the first read. Give only that
            // request a short grace period, then let later polls check immediately.
            match self.receiver.recv_timeout(std::mem::take(&mut self.grace)) {
                Ok(config) => self.result = Some(config),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => {
                    let message = "Configuration loader stopped before returning a result";
                    eprintln!("codex-statusline: {message}");
                    self.result = Some(Err(message.into()));
                }
            }
        }
        self.result
            .as_ref()
            .map(Result::as_ref)
            .transpose()
            .map_err(String::as_str)
    }
}

pub fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    receiver: Receiver<Result<Config, String>>,
) -> io::Result<()> {
    let mut config = ConfigState::new(receiver);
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
                Ok(request) => dispatch(&request, &mut config, &mut tracker),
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

fn dispatch(request: &Value, config: &mut ConfigState, tracker: &mut Tracker) -> Option<Value> {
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

fn respond<'a>(
    method: &str,
    params: &Value,
    config: &'a mut ConfigState,
    tracker: &mut Tracker,
) -> Result<Value, (i32, &'a str)> {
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
            let tree = config
                .for_resource_read()
                .map_err(|message| (-32603, message))?
                .map_or(Value::Null, |config| config.render(snapshot, rates));
            json!({"contents":[{"uri":URI,"mimeType":"application/json","text":tree.to_string()}]})
        }
        "resources/read" => return Err((-32602, "Unknown resource URI")),
        _ => return Err((-32601, "Method not found")),
    })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn snapshot_read(tokens: u64) -> Value {
        json!({"uri": URI, "_meta": {SNAPSHOT: {"thread": {
            "id": "test", "agent": {"state": "working"},
            "usage": {"total": {"output_tokens": tokens}}
        }}}})
    }

    #[test]
    fn discovery_ignores_blocked_config_and_pending_reads_preserve_tps_baselines() {
        let (sender, receiver) = mpsc::channel();
        let mut state = ConfigState::new(receiver);
        let mut tracker = Tracker::default();
        for method in [
            "initialize",
            "tools/list",
            "resources/list",
            "resources/templates/list",
            "ping",
        ] {
            respond(method, &json!({}), &mut state, &mut tracker).unwrap();
        }
        assert_eq!(state.grace, FIRST_READ_GRACE);

        let pending = respond(
            "resources/read",
            &snapshot_read(100),
            &mut state,
            &mut tracker,
        )
        .unwrap();
        assert_eq!(pending["contents"][0]["text"], "null");
        assert!(state.grace.is_zero());
        let config = serde_json::from_value(json!({"layout":"plain","fields":["tps"]})).unwrap();
        sender.send(Ok(config)).unwrap();
        let ready = respond(
            "resources/read",
            &snapshot_read(200),
            &mut state,
            &mut tracker,
        )
        .unwrap();
        let footer: String =
            serde_json::from_str(ready["contents"][0]["text"].as_str().unwrap()).unwrap();
        let tps: f64 = footer.strip_prefix("TPS ").unwrap().parse().unwrap();
        assert!(tps > 0.0, "{footer}");
    }

    #[test]
    fn a_failed_config_returns_a_stable_resource_error_while_mcp_remains_available() {
        let (sender, receiver) = mpsc::channel();
        let mut state = ConfigState::new(receiver);
        let mut tracker = Tracker::default();
        let message = "Could not load provider configuration: provider.json: expected an array";
        sender.send(Err(message.to_owned())).unwrap();
        drop(sender);
        for _ in 0..2 {
            assert_eq!(
                respond(
                    "resources/read",
                    &snapshot_read(0),
                    &mut state,
                    &mut tracker
                )
                .unwrap_err(),
                (-32603, message)
            );
            assert_eq!(
                respond("ping", &Value::Null, &mut state, &mut tracker).unwrap(),
                json!({})
            );
        }
    }
}
