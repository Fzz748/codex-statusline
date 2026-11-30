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
    command.env("CODEX_HOME", home).arg("--install");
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
    let executable = doc["mcp_servers"]["codex-statusline"]["command"]
        .as_str()
        .unwrap();
    let version = Command::new(executable).arg("--version").output().unwrap();
    assert!(version.status.success());

    assert!(install(&home.0, true).status.success());
    assert_eq!(fs::read_to_string(&config).unwrap(), saved);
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
