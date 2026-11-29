use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const URI: &str = "ui://codex-statusline/footer";
const SNAPSHOT: &str = "com.openai/codex-statusline-state";

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

fn exchange(input: impl IntoIterator<Item = String>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_codex-statusline"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in input {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn read(id: u64, snapshot: Value) -> Value {
    request(
        json!(id),
        "resources/read",
        json!({
            "uri": URI,
            "_meta": {SNAPSHOT: snapshot, "future_client_metadata": null},
            "threadId": "ignored-in-favor-of-snapshot"
        }),
    )
}

fn footer(reply: &Value) -> Value {
    let contents = reply["result"]["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["uri"], URI);
    assert_eq!(contents[0]["mimeType"], "application/json");
    serde_json::from_str(contents[0]["text"].as_str().unwrap()).unwrap()
}

fn powerline_labels(tree: &Value) -> Vec<&str> {
    tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .step_by(2)
        .map(|child| child["children"][0]["children"][0].as_str().unwrap().trim())
        .collect()
}

#[test]
fn official_discovery_methods_and_footer_envelope() {
    let replies = exchange([
        request(json!("init"), "initialize", json!({"protocolVersion":"2025-06-18"})),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        request(json!(1), "ping", json!({})),
        request(json!(2), "tools/list", json!({})),
        request(json!(3), "tools/call", json!({"name":"statusline"})),
        request(json!(4), "resources/list", json!({})),
        request(json!(5), "resources/templates/list", json!({})),
        read(6, json!({
            "app": {"cli_version":"0.172.0", "display_mode":"standard"},
            "config": {"statusline_items":[]}, "thread": {
                "id":"a", "agent":{"state":"working"},
                "model":{"display_name":"GPT Test","provider":"openai","reasoning_level":"high"},
                "usage":{"context":{"used_percentage":42},"total":{"output_tokens":12345}}
            }, "account": {"rate_limits":[{
                "limit_id":"codex",
                "primary_limit":{"window_minutes":300,"used_percent":20},
                "secondary_limit":{"window_minutes":10080,"used_percent":30.5}
            }]}
        })),
        read(7, json!({"thread":{"id":"b","model":{"display_name":"Different","provider":"other"}}})),
        read(8, json!({"thread":{"id":"a","model":{"display_name":"GPT Test"}}})),
    ].into_iter().map(|message| message.to_string()));
    assert_eq!(replies.len(), 9);
    assert_eq!(replies[0]["id"], "init");
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        replies[0]["result"]["capabilities"],
        json!({"tools":{},"resources":{}})
    );
    assert_eq!(replies[1]["result"], json!({}));
    let tools = replies[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["name"], "statusline");
    assert_eq!(
        tools[0]["_meta"]["openai/ui"]["entrypoints"],
        json!([{
            "type":"statusline","resourceUri":URI
        }])
    );
    assert!(
        replies[3]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(URI)
    );
    assert_eq!(replies[4]["result"]["resources"][0]["uri"], URI);
    assert_eq!(replies[5]["result"]["resourceTemplates"], json!([]));

    let tree = footer(&replies[6]);
    assert_eq!(tree["type"], "row");
    assert_eq!(tree["props"], json!({"gap":0,"wrap":"nowrap"}));
    let panels = tree["children"].as_array().unwrap();
    assert_eq!(panels.len(), 6);
    let backgrounds: Vec<_> = panels
        .iter()
        .step_by(2)
        .map(|panel| panel["props"]["background"].as_str().unwrap())
        .collect();
    assert!(backgrounds.iter().all(|color| color.starts_with('#')));
    assert!(backgrounds.windows(2).all(|pair| pair[0] != pair[1]));
    assert_eq!(
        powerline_labels(&tree),
        ["GPT Test", "Ctx █████░░░ 58% left", "— tok/s",]
    );
    assert_eq!(powerline_labels(&footer(&replies[7]))[0], "Different");
    assert_eq!(
        powerline_labels(&footer(&replies[8])),
        ["GPT Test", "Ctx —", "— tok/s"]
    );
}

#[test]
fn protocol_errors_preserve_ids_and_allow_following_requests() {
    let replies = exchange([
        "{".to_owned(),
        "[]".to_owned(),
        json!({"jsonrpc":"3","id":2,"method":"ping"}).to_string(),
        request(json!({"bad":"id"}), "ping", json!({})).to_string(),
        request(json!("unknown"), "unknown/method", json!({})).to_string(),
        request(json!(5), "tools/call", json!({"name":"invalid"})).to_string(),
        request(json!(6), "resources/read", json!({"uri":"ui://unknown"})).to_string(),
        request(json!(7), "resources/read", json!(23)).to_string(),
        json!({"jsonrpc":"2.0","method":"future/notification"}).to_string(),
        " ".repeat(1024 * 1024 + 1),
        request(json!(8), "initialize", json!({"protocolVersion":"future"})).to_string(),
        request(json!(9), "resources/read", json!({"uri":URI})).to_string(),
    ]);
    let errors: Vec<_> = replies[..9]
        .iter()
        .map(|reply| reply["error"]["code"].as_i64().unwrap())
        .collect();
    assert_eq!(
        errors,
        [
            -32700, -32600, -32600, -32600, -32601, -32602, -32602, -32602, -32700
        ]
    );
    assert_eq!(replies[4]["id"], "unknown");
    assert_eq!(replies[6]["id"], 6);
    assert_eq!(replies[8]["id"], Value::Null);
    assert_eq!(replies[9]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(powerline_labels(&footer(&replies[10]))[0], "Codex");
}
