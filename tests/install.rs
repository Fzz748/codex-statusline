use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use toml_edit::DocumentMut;

struct TestHome(PathBuf);

impl TestHome {
    fn new() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir();
        let pid = std::process::id();
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("statusline test {pid}-{time}-{id}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("could not create test directory {}: {err}", dir.display()),
            }
        }
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install(home: &Path, activate: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codex-statusline"));
    command
        .env("CODEX_HOME", home)
        .args(["--install", "--skip-font"]);
    if activate {
        command.arg("--activate");
    }
    command.output().unwrap()
}

#[test]
fn installs_and_reruns_with_a_global_config_containing_existing_settings() {
    let home = TestHome::new();
    let config = home.0.join("config.toml");
    fs::write(
        &config,
        "# user comment\nmodel = 'example'\n[mcp_servers.existing]\ncommand = 'another server'\n",
    )
    .unwrap();

    let result = install(&home.0, true);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved = fs::read_to_string(&config).unwrap();
    assert!(saved.starts_with("# user comment\nmodel = 'example'"));
    let doc: DocumentMut = saved.parse().unwrap();
    assert_eq!(
        doc["mcp_servers"]["existing"]["command"].as_str(),
        Some("another server")
    );
    assert_eq!(
        doc["features"]["tui_extensions_statusline"].as_bool(),
        Some(true)
    );
    assert_eq!(
        doc["tui"]["status_line_provider"]["server"].as_str(),
        Some("codex-statusline")
    );
    let variables: Vec<_> = doc["mcp_servers"]["codex-statusline"]["env_vars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert_eq!(
        variables,
        [
            "TERM",
            "COLORTERM",
            "TERM_PROGRAM",
            "WT_SESSION",
            "FORCE_COLOR",
            "NO_COLOR"
        ]
    );
    assert!(doc["mcp_servers"]["existing"].get("env_vars").is_none());
    assert!(
        doc["mcp_servers"]["existing"]
            .get("tool_timeout_sec")
            .is_none()
    );
    assert_eq!(
        doc["mcp_servers"]["codex-statusline"]["tool_timeout_sec"].as_integer(),
        Some(5)
    );
    let executable = doc["mcp_servers"]["codex-statusline"]["command"]
        .as_str()
        .unwrap();
    let version = Command::new(executable).arg("--version").output().unwrap();
    assert!(version.status.success());

    assert!(install(&home.0, true).status.success());
    assert_eq!(fs::read_to_string(&config).unwrap(), saved);
}

#[test]
fn upgrades_missing_timeout_and_preserves_an_explicit_one() {
    let home = TestHome::new();
    let config = home.0.join("config.toml");
    assert!(install(&home.0, false).status.success());
    let mut doc: DocumentMut = fs::read_to_string(&config).unwrap().parse().unwrap();
    let server = doc["mcp_servers"]["codex-statusline"]
        .as_table_mut()
        .unwrap();
    server.remove("tool_timeout_sec");
    server.insert("startup_timeout_sec", toml_edit::value(30));
    fs::write(&config, doc.to_string()).unwrap();

    assert!(install(&home.0, false).status.success());
    let upgraded = fs::read_to_string(&config).unwrap();
    let mut doc: DocumentMut = upgraded.parse().unwrap();
    let server = &mut doc["mcp_servers"]["codex-statusline"];
    assert_eq!(server["tool_timeout_sec"].as_integer(), Some(5));
    assert_eq!(server["startup_timeout_sec"].as_integer(), Some(30));

    server["tool_timeout_sec"] = toml_edit::value(12.5);
    let custom = doc.to_string();
    fs::write(&config, &custom).unwrap();
    assert!(install(&home.0, false).status.success());
    assert_eq!(fs::read_to_string(&config).unwrap(), custom);
}

#[test]
fn leaves_a_colliding_global_mcp_entry_intact() {
    let home = TestHome::new();
    let config = home.0.join("config.toml");
    let original = "[mcp_servers.codex-statusline]\ncommand = 'another executable'\n";
    fs::write(&config, original).unwrap();
    let result = install(&home.0, false);
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    let binary = format!("codex-statusline{}", std::env::consts::EXE_SUFFIX);
    assert!(!home.0.join("codex-statusline").join(binary).exists());
}

fn uninstall(home: &Path, purge: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codex-statusline"));
    command.env("CODEX_HOME", home).arg("--uninstall");
    if purge {
        command.arg("--purge");
    }
    command.output().unwrap()
}

#[test]
fn updates_in_custom_home_and_uninstalls_only_managed_files() {
    let home = TestHome::new();
    let custom_home = home.0.join("custom codex home");
    assert!(install(&custom_home, true).status.success());
    let managed = custom_home.join("codex-statusline");
    let settings = managed.join("config.json");
    let binary = managed.join(format!("codex-statusline{}", std::env::consts::EXE_SUFFIX));
    let config = custom_home.join("config.toml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        format!("{original}\n# other provider\n[mcp_servers.other]\ncommand = 'other-binary'\n"),
    )
    .unwrap();
    fs::write(&settings, r#"{"fields":["model"]}"#).unwrap();
    fs::write(&binary, b"older executable").unwrap();
    fs::write(managed.join("user-note"), b"preserve me").unwrap();

    assert!(install(&custom_home, false).status.success());
    assert_eq!(
        fs::read(&binary).unwrap(),
        fs::read(env!("CARGO_BIN_EXE_codex-statusline")).unwrap()
    );
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        r#"{"fields":["model"]}"#
    );

    let result = uninstall(&custom_home, false);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!binary.exists());
    assert!(settings.exists());
    let after = fs::read_to_string(&config).unwrap();
    let doc: DocumentMut = after.parse().unwrap();
    assert!(doc["mcp_servers"].get("codex-statusline").is_none());
    assert_eq!(
        doc["mcp_servers"]["other"]["command"].as_str(),
        Some("other-binary")
    );
    assert_eq!(doc["tui"]["status_line_provider"].as_str(), Some("default"));
    assert_eq!(
        doc["features"]["tui_extensions_statusline"].as_bool(),
        Some(true)
    );
    assert!(after.contains("# other provider"));
    assert!(uninstall(&custom_home, true).status.success());
    assert!(uninstall(&custom_home, true).status.success());
    assert!(!settings.exists());
    assert!(managed.join("user-note").is_file());
    assert_eq!(fs::read_to_string(config).unwrap(), after);
}

#[test]
fn uninstall_preserves_other_provider_selection_and_foreign_registration() {
    let home = TestHome::new();
    let config = home.0.join("config.toml");
    let original = "[tui]\nstatus_line_provider = { server = 'other', tool = 'footer' }\n[mcp_servers.codex-statusline]\ncommand = 'foreign executable'\n";
    fs::write(&config, original).unwrap();
    assert!(uninstall(&home.0, true).status.success());
    assert_eq!(fs::read_to_string(config).unwrap(), original);
}

#[cfg(windows)]
#[test]
fn cleanly_reports_a_locked_windows_executable_during_update() {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;

    let home = TestHome::new();
    assert!(install(&home.0, false).status.success());
    let binary = home.0.join("codex-statusline/codex-statusline.exe");
    let config = home.0.join("config.toml");
    let previous = fs::read(&config).unwrap();
    fs::write(&binary, b"older executable").unwrap();
    // FILE_SHARE_READ permits the byte comparison and blocks a rename over the executable.
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&binary)
        .unwrap();
    let result = install(&home.0, false);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Close Codex"));
    assert_eq!(fs::read(&binary).unwrap(), b"older executable");
    assert_eq!(fs::read(config).unwrap(), previous);
    drop(lock);
    assert!(install(&home.0, false).status.success());
}

#[test]
fn icons_only_preserves_settings_and_backs_up_once_without_installing_the_provider() {
    let home = TestHome::new();
    let base = if cfg!(target_os = "macos") {
        home.0.join("Library/Application Support")
    } else {
        home.0.join("app data")
    };
    let code = base.join("Code/User/settings.json");
    let cursor = base.join("Cursor/User/settings.json");
    let backup = code.with_file_name("settings.json.codex-statusline.bak");
    fs::create_dir_all(code.parent().unwrap()).unwrap();
    let source = "{\n  // example\n  \"editor.fontFamily\": \"Fira Code\",\n}\n";
    fs::write(&code, source).unwrap();
    let setup = || {
        Command::new(env!("CARGO_BIN_EXE_codex-statusline"))
            .env("HOME", &home.0)
            .env("CODEX_HOME", home.0.join("codex"))
            .env("APPDATA", &base)
            .env("XDG_CONFIG_HOME", &base)
            .args(["--setup-icons", "--skip-font", "--vscode", "--cursor"])
            .output()
            .unwrap()
    };
    let output = setup();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!home.0.join("codex").exists());
    assert_eq!(fs::read_to_string(&backup).unwrap(), source);
    let once = fs::read_to_string(&code).unwrap();
    assert!(once.contains("// example"));
    assert!(once.contains("Fira Code, 'Symbols Nerd Font Mono'"));
    assert!(
        fs::read_to_string(&cursor)
            .unwrap()
            .contains("Symbols Nerd Font Mono")
    );
    assert!(setup().status.success());
    assert_eq!(fs::read_to_string(&code).unwrap(), once);
    assert_eq!(fs::read_to_string(backup).unwrap(), source);

    fs::write(&code, source).unwrap();
    fs::write(&cursor, "invalid JSON").unwrap();
    assert!(!setup().status.success());
    assert_eq!(fs::read_to_string(&code).unwrap(), source);
    assert_eq!(fs::read_to_string(&cursor).unwrap(), "invalid JSON");
}
