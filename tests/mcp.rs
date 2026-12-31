use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const URI: &str = "ui://codex-statusline/footer";
const SNAPSHOT: &str = "com.openai/codex-statusline-state";

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

struct McpHome {
    root: PathBuf,
    binary: PathBuf,
}

impl McpHome {
    fn new() -> Self {
        let program = Path::new(env!("CARGO_BIN_EXE_codex-statusline"));
        let root = program.parent().unwrap();
        let pid = std::process::id();
        for index in 0.. {
            let dir = root.join(format!("codex-statusline-mcp-home-{pid}-{index}"));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let install_dir = dir.join("codex-statusline");
                    fs::create_dir(&install_dir).unwrap();
                    let binary = install_dir.join(program.file_name().unwrap());
                    // Parallel subprocesses can inherit an open writer to a freshly
                    // copied executable across fork on Unix, making exec return ETXTBSY.
                    #[cfg(unix)]
                    fs::hard_link(program, &binary).unwrap();
                    #[cfg(not(unix))]
                    fs::copy(program, &binary).unwrap();
                    return Self { root: dir, binary };
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("could not create MCP test home: {e}"),
            }
        }
        unreachable!()
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.binary);
        command
            .env("CODEX_HOME", &self.root)
            .env_remove("NO_COLOR")
            .env("FORCE_COLOR", "3");
        command
    }
}

impl Drop for McpHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn exchange_with_config(
    input: impl IntoIterator<Item = String>,
    config: Option<&Path>,
) -> Vec<Value> {
    let home = McpHome::new();
    let (replies, warnings) = exchange_in_home(input, config, &home);
    assert!(warnings.is_empty(), "{warnings}");
    replies
}

fn exchange_in_home(
    input: impl IntoIterator<Item = String>,
    config: Option<&Path>,
    home: &McpHome,
) -> (Vec<Value>, String) {
    let mut command = home.command();
    if let Some(config) = config {
        command.arg("--config").arg(config);
    }
    exchange_with_command(input, &mut command)
}

fn exchange_with_command(
    input: impl IntoIterator<Item = String>,
    command: &mut Command,
) -> (Vec<Value>, String) {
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
    let replies = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (replies, String::from_utf8(output.stderr).unwrap())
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
    let home = McpHome::new();
    let config = home.binary.with_file_name("config.json");
    fs::write(
        &config,
        r#"{"fields":["model","git_branch","context_remaining","tps"]}"#,
    )
    .unwrap();
    let (replies, warnings) = exchange_in_home([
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
    ].into_iter().map(|message| message.to_string()), Some(&config), &home);
    assert!(warnings.is_empty(), "{warnings}");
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
        ["✦ Different", "ctx —", "—\u{a0}tok/s"]
    );
    assert_eq!(
        powerline_labels(&footer(&replies[8])),
        ["✦ GPT Test", "ctx —", "—\u{a0}tok/s"]
    );
}

#[test]
fn polls_fill_in_repository_fields_in_the_inherited_order() {
    let home = McpHome::new();
    fs::write(
        home.root.join("config.toml"),
        "[tui]\nstatus_line = ['model', 'project-name', 'git-branch']\n",
    )
    .unwrap();
    let repo = home.root.join("sample-project");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::write(repo.join(".git/HEAD"), "ref: refs/heads/release/twilight\n").unwrap();
    let state = json!({"thread":{"id":"t", "workspace":{"cwd":repo},"model":{"id":"Model"}}});
    let mut child = home
        .command()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    for id in 1.. {
        writeln!(input, "{}", read(id, state.clone())).unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id);
        let tree = footer(&reply);
        if !tree.is_null() {
            let labels = powerline_labels(&tree);
            assert_eq!(labels.first().unwrap(), "✦ Model");
            assert_eq!(labels.last().unwrap(), "—\u{a0}tok/s");
            if labels
                == [
                    "✦ Model",
                    "sample-project",
                    "\u{e0a0} release/twilight",
                    "—\u{a0}tok/s",
                ]
            {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "repository fields did not appear: {tree}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[test]
fn protocol_errors_preserve_ids_and_allow_following_requests() {
    let replies = exchange_with_config(
        [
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
        ],
        None,
    );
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
    assert_supported_ui(&footer(&replies[10]));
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

fn startup_request(id: u64) -> String {
    read(
        id,
        json!({
            "thread": {
                "id":"t", "name":"Demo",
                "workspace":{"cwd":"/demo"},
                "model":{"display_name":"Model","provider":"acme","reasoning_level":"high"},
                "agent":{"state":"working"},
                "usage":{"total":{"output_tokens":12}}
            }
        }),
    )
    .to_string()
}

#[test]
fn defaults_follow_codex_and_reloading_native_config_can_leave_only_tps() {
    let home = McpHome::new();
    let config = home.root.join("config.toml");
    let start = || {
        let (replies, warnings) = exchange_in_home([startup_request(1)], None, &home);
        assert!(warnings.is_empty(), "{warnings}");
        powerline_labels(&footer(&replies[0]))
    };
    let defaults = ["Model high", "/demo", "Demo", "—\u{a0}tok/s"];
    assert_eq!(start(), defaults);
    assert!(!config.exists());
    let unnamed = read(
        1,
        json!({"thread":{
            "id":"unnamed-thread-id", "model":{"id":"Model"}, "workspace":{"cwd":"/demo"}
        }}),
    );
    let (replies, warnings) = exchange_in_home([unnamed.to_string()], None, &home);
    assert!(warnings.is_empty(), "{warnings}");
    assert_eq!(
        powerline_labels(&footer(&replies[0])),
        ["Model", "/demo", "—\u{a0}tok/s"]
    );
    for (contents, expected) in [
        ("[tui]\ntheme = 'dark'\n", defaults.as_slice()),
        ("[tui]\nstatus_line = []\n", &["—\u{a0}tok/s"][..]),
    ] {
        fs::write(&config, contents).unwrap();
        assert_eq!(start(), expected);
        assert_eq!(fs::read(&config).unwrap(), contents.as_bytes());
    }
}

#[test]
fn installed_provider_finds_its_codex_home_when_the_launcher_filters_environment() {
    let home = McpHome::new();
    let user_home = home.root.join("unrelated-user-home");
    let decoy = user_home.join(".codex");
    let explicit = home.root.join("explicit-codex-home");
    fs::create_dir_all(&decoy).unwrap();
    fs::create_dir(&explicit).unwrap();
    for (dir, field) in [
        (&home.root, "thread-name"),
        (&decoy, "thread-id"),
        (&explicit, "current-dir"),
    ] {
        fs::write(
            dir.join("config.toml"),
            format!("[tui]\nstatus_line = [\"{field}\"]\n"),
        )
        .unwrap();
    }
    for (codex_home, expected) in [(None, "Demo"), (Some(&explicit), "/demo")] {
        let mut command = home.command();
        command
            .env_remove("CODEX_HOME")
            .env("HOME", &user_home)
            .env("USERPROFILE", &user_home);
        if let Some(path) = codex_home {
            command.env("CODEX_HOME", path);
        }
        let (replies, warnings) = exchange_with_command([startup_request(1)], &mut command);
        assert!(warnings.is_empty(), "{warnings}");
        assert_eq!(
            powerline_labels(&footer(&replies[0])),
            [expected, "—\u{a0}tok/s"]
        );
    }
}

#[test]
fn colored_row_renders_only_foreground_text_in_native_field_order() {
    let home = McpHome::new();
    fs::write(
        home.root.join("config.toml"),
        "[tui]\nstatus_line = ['thread-name', 'model']\n",
    )
    .unwrap();
    fs::write(
        home.binary.with_file_name("config.json"),
        r##"{"layout":"row","use_colors":true,"gap":1,"wrap":false,"colors":{"thread_name":"#CBA6F7"}}"##,
    )
    .unwrap();
    let (replies, warnings) = exchange_in_home([startup_request(1)], None, &home);
    assert!(warnings.is_empty(), "{warnings}");
    assert_eq!(
        footer(&replies[0]),
        json!({"type":"row","props":{"gap":1,"wrap":"nowrap"},"children":[
            {"type":"text","props":{"color":"#CBA6F7"},"children":["Demo"]},
            {"type":"text","props":{"color":"status-model"},"children":["Model"]},
            {"type":"text","props":{"color":"status-usage"},"children":["TPS —"]}
        ]})
    );
}

#[test]
fn powerline_adapts_its_colors_to_the_provider_environment() {
    const ANSI: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let home = McpHome::new();
    let settings = home.binary.with_file_name("config.json");
    let snapshot = json!({"thread":{"model":{"id":"Model"},
        "usage":{"context":{"used_percentage":60}}}});
    let render = |force: Option<&str>, no_color: bool, use_colors: bool| {
        fs::write(
            &settings,
            json!({"fields":["model","context_remaining","tps"],"use_colors":use_colors})
                .to_string(),
        )
        .unwrap();
        let mut command = home.command();
        command.env_remove("FORCE_COLOR");
        if let Some(level) = force {
            command.env("FORCE_COLOR", level);
        }
        if no_color {
            command.env("NO_COLOR", "1");
        }
        let (replies, warnings) =
            exchange_with_command([read(1, snapshot.clone()).to_string()], &mut command);
        assert!(warnings.is_empty(), "{warnings}");
        let tree = footer(&replies[0]);
        assert_supported_ui(&tree);
        tree
    };
    let rich = render(Some("3"), false, true);
    let basic = render(Some("1"), false, true);
    let expected = ["✦ Model", "━━─── 40%", "—\u{a0}tok/s"];
    assert_eq!(powerline_labels(&rich), expected);
    assert_eq!(powerline_labels(&basic), expected);
    let rich_rows = rich["children"].as_array().unwrap();
    assert_eq!(rich_rows[1]["props"]["background"], "#4E3357");
    assert_eq!(rich_rows[5]["props"]["background"], "#80514C");

    let rows = basic["children"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    let glyph = |row: usize| &rows[row]["children"][0];
    let bg = |row: usize| &rows[row]["props"]["background"];
    assert!(bg(0).is_null());
    assert_eq!(glyph(0)["children"][0], "\u{e0ba}");
    assert_eq!(&glyph(0)["props"]["color"], bg(1));
    for index in [1, 3, 5] {
        let background = bg(index).as_str().unwrap();
        assert!(ANSI.contains(&background), "{background}");
        let bridge = glyph(index + 1);
        assert_eq!(bridge["children"][0], "\u{e0bc}");
        assert_eq!(bridge["props"]["color"], background);
        if index + 2 < rows.len() {
            assert_eq!(bg(index + 1), bg(index + 2));
            assert_ne!(bg(index), bg(index + 2));
        } else {
            assert!(bg(index + 1).is_null());
        }
        let text = rows[index]["children"].as_array().unwrap().last().unwrap();
        for run in text["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|run| run.is_object())
        {
            let foreground = run["props"]["color"].as_str().unwrap();
            assert!(ANSI.contains(&foreground), "{foreground}");
            assert_ne!(foreground, background);
        }
    }

    let disabled = render(Some("3"), false, false);
    assert_eq!(render(None, true, true), disabled);
    let serialized = disabled.to_string();
    assert!(!serialized.contains("color") && !serialized.contains("background"));
    assert!(!serialized.contains(['\u{e0ba}', '\u{e0bc}', '\u{e0b0}']));
    assert_eq!(serialized.matches(" · ").count(), 2);
}

#[test]
fn cache_hit_rate_uses_reported_input_counts_and_preserves_zero() {
    let home = McpHome::new();
    let config = home.binary.with_file_name("config.json");
    let totals = [
        json!({"cache_read_input_tokens":80, "total_input_tokens":100, "output_tokens":400}),
        json!({"cache_read_input_tokens":0, "total_input_tokens":100}),
        json!({"cache_read_input_tokens":0, "total_input_tokens":0}),
        json!({"total_input_tokens":100}),
        json!({"cache_read_input_tokens":80}),
    ];
    for show_missing in [true, false] {
        fs::write(
            &config,
            json!({"fields":["cache_hit_rate"], "layout":"plain", "show_missing":show_missing})
                .to_string(),
        )
        .unwrap();
        let reads = totals.iter().enumerate().map(|(i, total)| {
            read(i as u64 + 1, json!({"thread":{"usage":{"total":total}}})).to_string()
        });
        let (replies, warnings) = exchange_in_home(reads, None, &home);
        assert!(warnings.is_empty(), "{warnings}");
        let missing = if show_missing {
            json!("Cache —")
        } else {
            Value::Null
        };
        assert_eq!(
            replies.iter().map(footer).collect::<Vec<_>>(),
            [
                json!("Cache 80%"),
                json!("Cache 0%"),
                missing.clone(),
                missing.clone(),
                missing
            ]
        );
    }
}

#[test]
fn inherits_supported_native_items_in_order_and_warns_once_at_startup() {
    let home = McpHome::new();
    let native = home.root.join("config.toml");
    let contents = r#"# user comment
[tui]
status_line = [
    "tps", "run-state", "task-progress", "thread-name", "model-name", "pull-request-number",
    "total-output-tokens", "future-field", "status", "session-id", "thread-name",
    "model-provider", "provider", "tps",
]
"#;
    fs::write(&native, contents).unwrap();
    let plugin = home.binary.with_file_name("style.json");
    fs::write(&plugin, r#"{"layout":"plain","gap":1}"#).unwrap();
    let (replies, warnings) = exchange_in_home(
        [startup_request(1), startup_request(2)],
        Some(&plugin),
        &home,
    );
    assert_eq!(replies.len(), 2);
    for reply in &replies {
        assert_eq!(
            footer(reply),
            "Agent working Demo Model Out 12 Agent working Thread t Demo Provider acme Provider acme TPS —"
        );
    }
    for unsupported in ["task-progress", "pull-request-number", "future-field"] {
        assert_eq!(warnings.matches(unsupported).count(), 1, "{warnings}");
    }
    assert_eq!(fs::read(&native).unwrap(), contents.as_bytes());
}

#[test]
fn explicit_plugin_fields_bypass_native_configuration_entirely() {
    let home = McpHome::new();
    let native = home.root.join("config.toml");
    let invalid = "[tui\n";
    fs::write(&native, invalid).unwrap();
    let plugin = home.binary.with_file_name("config.json");
    for (fields, expected) in [
        (json!(["thread_name", "model"]), json!("Demo Model")),
        (json!([]), Value::Null),
    ] {
        fs::write(
            &plugin,
            json!({"fields":fields,"layout":"plain","gap":1}).to_string(),
        )
        .unwrap();
        let (replies, warnings) = exchange_in_home([startup_request(1)], None, &home);
        assert!(warnings.is_empty(), "{warnings}");
        assert_eq!(footer(&replies[0]), expected);
        assert_eq!(fs::read(&native).unwrap(), invalid.as_bytes());
    }
}

#[test]
fn invalid_native_configuration_falls_back_without_echoing_values() {
    let home = McpHome::new();
    let native = home.root.join("config.toml");
    for contents in [
        "some_unrelated_key = 'private-test-value' invalid TOML",
        "[tui]\nstatus_line = 'private-test-value'\n",
    ] {
        fs::write(&native, contents).unwrap();
        let (replies, warnings) = exchange_in_home([startup_request(1)], None, &home);
        assert!(!warnings.is_empty());
        assert!(!warnings.contains("private-test-value"));
        assert_eq!(
            powerline_labels(&footer(&replies[0])),
            ["Model high", "/demo", "Demo", "—\u{a0}tok/s"]
        );
        assert_eq!(fs::read(&native).unwrap(), contents.as_bytes());
    }
}

#[test]
fn cometix_preset_survives_native_selection_and_uses_supported_rows_on_older_clients() {
    let home = McpHome::new();
    fs::write(home.root.join("config.toml"), "[tui]\nstatus_line = []\n").unwrap();
    fs::write(
        home.binary.with_file_name("config.json"),
        r#"{"layout":"cometix"}"#,
    )
    .unwrap();
    let apps = [
        json!({"cli_version":"0.171.0"}),
        json!({"cli_version":"0.174.0-alpha.4"}),
        json!({"cli_version":"0.174.0"}),
        json!({"ui_extensions_version":1}),
    ];
    let input = apps.into_iter().enumerate().map(|(id, app)| {
        read(
            id as u64,
            json!({"app":app, "thread":{"model":{"display_name":"Model"}}}),
        )
        .to_string()
    });
    let (replies, warnings) = exchange_in_home(input, None, &home);
    assert!(warnings.is_empty());
    assert_eq!(replies.len(), 4);
    for (i, reply) in replies.iter().enumerate() {
        let tree = footer(reply);
        if i < 2 {
            assert_supported_ui(&tree);
            assert_eq!(tree["type"], "row");
            assert_eq!(tree["props"]["wrap"], "wrap");
        } else {
            assert_eq!(tree["type"], "col");
        }
        let rows = tree["children"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].to_string().contains("Model"));
        assert!(rows[1].to_string().contains("tok/s"));
    }
}
