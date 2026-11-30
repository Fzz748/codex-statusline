use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const URI: &str = "ui://codex-statusline/footer";
const SNAPSHOT: &str = "com.openai/codex-statusline-state";

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

fn exchange(input: impl IntoIterator<Item = String>) -> Vec<Value> {
    exchange_with_config(input, None)
}

fn exchange_with_config(
    input: impl IntoIterator<Item = String>,
    config: Option<&Path>,
) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codex-statusline"));
    if let Some(config) = config {
        command.arg("--config").arg(config);
    }
    let mut child = command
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

#[test]
fn native_footer_fields_use_snapshot_and_server_local_hostname() {
    let settings = std::env::temp_dir().join(format!(
        "codex-statusline-native-fields-{}.json",
        std::process::id()
    ));
    fs::write(&settings, json!({
        "layout":"plain", "gap":1, "fields":[
            "model_with_reasoning","fast_mode","daybreak","raw_output","current_dir",
            "project_name","codex_version","profile","permissions","approval_mode","context_used",
            "context_window_size","used_tokens","total_input_tokens","total_output_tokens",
            "run_state","thread_id","thread_name","thread_title","workspace_headline","thread_credits",
            "estimated_thread_cost","pull_request_number","task_progress","hostname"
        ]
    }).to_string()).unwrap();
    let replies = exchange_with_config([read(1, json!({
        "app":{"cli_version":"0.171.0","display_mode":"raw","hostname":"client-only.example"},
        "config":{"profile":"review"},
        "account":{"workspace":{"headline":"Limited credits"}},
        "thread":{"id":"r-thread","name":"Remote thread",
            "workspace":{"cwd":"Z:\\remote\\repo"},
            "model":{"display_name":"Remote Model","reasoning_level":"high","service_tier":"fast",
                "service_tier_display_name":"Fast","access_program":"daybreak_blue"},
            "agent":{"state":"thinking"},
            "permissions":{"display_name":"Workspace","type":"managed"},
            "approval":{"policy":"on-request","reviewer":"auto-review"},
            "usage":{"context":{"context_window_size":2000000,"used_percentage":25,"used_tokens":999},
                "total":{"total_input_tokens":1250,"cache_read_input_tokens":1000,"output_tokens":60},
                "cost":{"total_credits":12.4}}
        }
    })).to_string()], Some(&settings));
    fs::remove_file(settings).unwrap();
    let host = Command::new("hostname").output().unwrap();
    assert!(host.status.success());
    let host = String::from_utf8_lossy(&host.stdout);
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let expected = format!(
        "Remote Model high fast Fast Daybreak on raw output Z:\\remote\\repo 0.171.0 Profile review \
         Permissions Workspace Approval Approve for me Ctx used 25% Window 2M Used 310 In 1.25K \
         Out 60 Agent thinking Thread r-thread Remote thread Remote thread Limited credits Credits 12.4 Cost — {host}"
    );
    assert_eq!(footer(&replies[0]), expected);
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

fn powerline_labels(tree: &Value) -> Vec<String> {
    tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .step_by(2)
        .map(|panel| {
            let content = panel["children"].as_array().unwrap().last().unwrap();
            content["children"]
                .as_array()
                .unwrap()
                .iter()
                .map(|child| {
                    child
                        .as_str()
                        .unwrap_or_else(|| child["children"][0].as_str().unwrap())
                })
                .collect()
        })
        .collect()
}

fn assert_supported_ui(node: &Value) {
    if node.is_string() {
        return;
    }
    let props = match node["type"].as_str() {
        Some("row") => &["gap", "wrap", "background"][..],
        Some("text") => &["color", "weight"][..],
        _ => panic!("unsupported UiTree node: {node}"),
    };
    if let Some(actual) = node["props"].as_object() {
        assert!(actual.keys().all(|key| props.contains(&key.as_str())));
    }
    for child in node["children"].as_array().unwrap() {
        assert_supported_ui(child);
    }
}

#[test]
fn official_discovery_methods_and_footer_envelope() {
    let workspace =
        std::env::temp_dir().join(format!("codex-statusline-mcp-{}", std::process::id()));
    fs::create_dir(&workspace).unwrap();
    fs::create_dir(workspace.join(".git")).unwrap();
    fs::write(
        workspace.join(".git/HEAD"),
        "ref: refs/heads/release/twilight\n",
    )
    .unwrap();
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
        read(7, json!({"thread":{"id":"b","model":{"display_name":"Different","provider":"other"},
            "workspace":{"cwd":&workspace}}})),
        read(8, json!({"thread":{"id":"a","model":{"display_name":"GPT Test"}}})),
    ].into_iter().map(|message| message.to_string()));
    fs::remove_dir_all(workspace).unwrap();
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
    assert_supported_ui(&tree);
    assert_eq!(tree["type"], "row");
    assert_eq!(tree["props"], json!({"gap":0,"wrap":"nowrap"}));
    let panels = tree["children"].as_array().unwrap();
    assert_eq!(panels.len(), 7);
    assert_eq!(panels[0]["props"]["background"], Value::Null);
    assert_eq!(panels[0]["children"][0]["children"][0], "\u{e0ba}");
    assert_eq!(panels[0]["children"][0]["props"]["color"], "#4E3357");
    let first = panels[1]["children"].as_array().unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["type"], "text");
    for panel in panels.iter().skip(3).step_by(2) {
        let content = panel["children"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0], "\u{a0}");
        assert_eq!(content[1]["type"], "text");
    }
    let backgrounds: Vec<_> = panels
        .iter()
        .skip(1)
        .step_by(2)
        .map(|panel| panel["props"]["background"].as_str().unwrap())
        .collect();
    assert_eq!(backgrounds, ["#4E3357", "#6C3D53", "#80514C"]);
    for bridge in panels.iter().skip(2).step_by(2) {
        assert_eq!(bridge["children"][0]["children"][0], "\u{e0bc}");
    }
    assert_eq!(
        panels[3]["children"][1]["children"][0]["props"]["color"],
        "#A6E3A1"
    );
    assert_eq!(
        powerline_labels(&tree),
        ["✦ GPT Test", "━━━── 58%", "—\u{a0}tok/s"]
    );
    assert_eq!(
        powerline_labels(&footer(&replies[7])),
        [
            "✦ Different",
            "\u{e0a0} release/twilight",
            "ctx —",
            "—\u{a0}tok/s"
        ]
    );
    assert_eq!(
        powerline_labels(&footer(&replies[8])),
        ["✦ GPT Test", "ctx —", "—\u{a0}tok/s"]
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
    assert_eq!(powerline_labels(&footer(&replies[10]))[0], "✦ Codex");
}

#[test]
fn quota_resets_use_snapshot_windows_in_the_mcp_response() {
    let settings = std::env::temp_dir().join(format!(
        "codex-statusline-quota-fields-{}.json",
        std::process::id()
    ));
    fs::write(
        &settings,
        json!({"layout":"row", "fields":[
            "five_hour_limit", "five_hour_limit_reset_at", "five_hour_limit_reset_in",
            "weekly_limit", "weekly_limit_reset_at", "weekly_limit_reset_in"
        ]})
        .to_string(),
    )
    .unwrap();
    let limits = json!({"account":{"rate_limits":[{
        "limit_id":"codex",
        "primary_limit":{"window_minutes":10080,"used_percent":69,"resets_at":null},
        "secondary_limit":{"window_minutes":300,"used_percent":18,"resets_at":946684800}
    }]}});
    let replies = exchange_with_config([read(1, limits).to_string()], Some(&settings));
    fs::remove_file(settings).unwrap();
    let tree = footer(&replies[0]);
    assert_supported_ui(&tree);
    let values: Vec<_> = tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["children"][0].as_str().unwrap())
        .collect();
    assert_eq!(
        values,
        [
            "5h 82%",
            "5h Reset Jan 1 2000 00:00 UTC",
            "5h Reset Due",
            "Week 31%",
            "W Reset —",
            "W Reset —"
        ]
    );
}
