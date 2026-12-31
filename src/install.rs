mod font;
mod terminal;

use crate::codex_home;
use crate::mcp::{NAME, TOOL};
use std::env;
use std::error::Error;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const FEATURE: &str = "tui_extensions_statusline";
const PROVIDER: &str = "status_line_provider";
const TERMINAL_ENV_VARS: &[&str] = &[
    "TERM",
    "COLORTERM",
    "TERM_PROGRAM",
    "WT_SESSION",
    "FORCE_COLOR",
    "NO_COLOR",
];

pub fn run(args: impl Iterator<Item = std::ffi::OsString>, icons_only: bool) -> Result<()> {
    let mut activate = false;
    let mut skip_font = false;
    let mut targets = Vec::new();
    for arg in args {
        match arg.to_str() {
            Some("--activate") if !icons_only => activate = true,
            Some("--skip-font") => skip_font = true,
            Some("--vscode") => targets.push(terminal::App::VsCode),
            Some("--cursor") => targets.push(terminal::App::Cursor),
            Some("--windows-terminal") if cfg!(windows) => {
                targets.push(terminal::App::WindowsTerminal)
            }
            _ => {
                return Err(format!(
                    "invalid installation option {} (see --help)",
                    arg.to_string_lossy()
                )
                .into());
            }
        }
    }
    if icons_only && skip_font && targets.is_empty() {
        return Err("select a terminal when using --setup-icons with --skip-font".into());
    }
    if !icons_only {
        install_provider(activate)?;
    }
    if !skip_font && let Err(error) = font::install() {
        if icons_only || !targets.is_empty() {
            return Err(format!("font setup failed: {error}").into());
        }
        eprintln!("Warning: {error}. Retry with codex-statusline --setup-icons.");
        return Ok(());
    }
    terminal::configure(&targets)?;
    if !skip_font || !targets.is_empty() {
        println!("Restart your terminal or editor to reload fonts.");
    }
    Ok(())
}

fn install_provider(activate: bool) -> Result<()> {
    let codex_home = codex_home(None)?;
    fs::create_dir_all(&codex_home)?;
    let codex_home = fs::canonicalize(codex_home)?;
    let _lock = lock_installation(&codex_home)?;
    let install_dir = codex_home.join(NAME);
    fs::create_dir_all(&install_dir)?;
    let install_dir = fs::canonicalize(install_dir)?;
    let mut config = CodexConfig::read(&codex_home)?;
    let binary = executable_in(&install_dir);
    let active = register(&mut config.document, &binary, activate)?;
    config.ensure_current()?;
    let executable = env::current_exe()?;
    let bytes = fs::read(&executable)?;
    if read_optional(&binary)
        .map_err(|error| executable_error(&binary, error))?
        .as_deref()
        != Some(bytes.as_slice())
    {
        atomic_write(
            &binary,
            &bytes,
            Some(fs::metadata(executable)?.permissions()),
        )
        .map_err(|error| executable_error(&binary, error))?;
    }
    config.save()?;
    println!("Installed {NAME} {}", env!("CARGO_PKG_VERSION"));
    println!("Registered {NAME} in {}", config.path.display());
    println!("Installed executable: {}", binary.display());
    println!(
        "Provider configuration: {}",
        install_dir.join("config.json").display()
    );
    if active {
        println!("Custom statusline enabled and selected. Restart the Codex TUI.");
    } else {
        println!(
            "Enable Custom status line in /experimental, restart Codex, then choose Codex Statusline in /statusline."
        );
    }
    Ok(())
}

pub fn uninstall(purge: bool) -> Result<()> {
    let codex_home = match fs::canonicalize(codex_home(None)?) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            println!("{NAME} is already uninstalled.");
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    let _lock = lock_installation(&codex_home)?;
    let install_dir = codex_home.join(NAME);
    let binary = match fs::canonicalize(&install_dir) {
        Ok(path) => executable_in(&path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => executable_in(&install_dir),
        Err(error) => return Err(error.into()),
    };
    let mut config = CodexConfig::read(&codex_home)?;
    unregister(&mut config.document, &binary);
    config.ensure_current()?;

    if cfg!(windows) && fs::canonicalize(env::current_exe()?)? == binary {
        return Err("run the PowerShell installer with -Uninstall so it can remove the installed executable from a temporary copy".into());
    }
    // Stage removal first. An executable locked by another process leaves the
    // original configuration in place, and a failed TOML write restores the file.
    let staged = binary.with_file_name(temporary_name());
    let moved = match fs::rename(&binary, &staged) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(executable_error(&binary, error)),
    };
    if let Err(error) = config.save() {
        if moved {
            fs::rename(&staged, &binary)?;
        }
        return Err(error);
    }
    if moved {
        fs::remove_file(&staged).map_err(|error| executable_error(&staged, error))?;
    }
    remove_file_if_present(&install_dir.join("install.lock"))?;
    if purge {
        remove_file_if_present(&install_dir.join("config.json"))?;
    }
    match fs::remove_dir(&install_dir) {
        Ok(()) => {}
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) => {}
        Err(error) => return Err(error.into()),
    }
    println!("Uninstalled {NAME}. Restart the Codex TUI.");
    Ok(())
}

fn executable_in(directory: &Path) -> PathBuf {
    directory.join(format!("{NAME}{}", env::consts::EXE_SUFFIX))
}

fn lock_installation(home: &Path) -> Result<File> {
    // Keep the lock path stable when an uninstall removes the installation directory.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join(".codex-statusline.lock"))?;
    lock.lock()?;
    Ok(lock)
}

fn remove_file_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn executable_error(path: &Path, error: io::Error) -> Box<dyn Error> {
    if cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)) {
        return format!("{}: {error}. Close Codex and stop any running codex-statusline.exe processes, then retry.", path.display()).into();
    }
    format!("{}: {error}", path.display()).into()
}

struct CodexConfig {
    path: PathBuf,
    original: Option<Vec<u8>>,
    document: DocumentMut,
}

impl CodexConfig {
    fn read(home: &Path) -> Result<Self> {
        let entry = home.join("config.toml");
        let path = match fs::symlink_metadata(&entry) {
            Ok(_) => fs::canonicalize(entry)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => entry,
            Err(error) => return Err(error.into()),
        };
        let original = read_optional(&path)?;
        let source = std::str::from_utf8(original.as_deref().unwrap_or_default())?;
        let document = source.parse().map_err(|error: toml_edit::TomlError| {
            format!("invalid TOML in {}: {}", path.display(), error.message())
        })?;
        Ok(Self {
            path,
            original,
            document,
        })
    }

    fn ensure_current(&self) -> Result<()> {
        if read_optional(&self.path)? != self.original {
            return Err("Codex configuration changed during the operation; retry".into());
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        let updated = self.document.to_string();
        if updated.as_bytes() != self.original.as_deref().unwrap_or_default() {
            let permissions = self
                .path
                .metadata()
                .ok()
                .map(|metadata| metadata.permissions());
            self.ensure_current()?;
            atomic_write(&self.path, updated.as_bytes(), permissions)?;
        }
        Ok(())
    }
}

fn register(config: &mut DocumentMut, executable: &Path, activate: bool) -> Result<bool> {
    let command = executable
        .to_str()
        .ok_or("Codex requires a UTF-8 MCP executable path")?;
    let servers = table(config.as_table_mut(), "mcp_servers")?;
    if !servers.contains_key(NAME) {
        let mut server = Table::new();
        server.insert("command", value(command));
        servers.insert(NAME, Item::Table(server));
    }
    let server = table(servers, NAME)?;
    if !owns_server(server, command)
        || !server
            .get("args")
            .is_none_or(|args| args.as_array().is_some_and(|a| a.is_empty()))
    {
        return Err(format!(
            "existing MCP server {NAME} points elsewhere; configuration preserved"
        )
        .into());
    }

    if server.get("enabled").and_then(Item::as_bool) == Some(false) {
        return Ok(false);
    }
    forward_terminal_hints(server)?;
    // Codex 0.175+ retries a slow read only once the previous request has
    // finished. Bound it to the TUI's 5 s deadline so it can retry during a stall.
    server.entry("tool_timeout_sec").or_insert(value(5));
    if !activate {
        return Ok(false);
    }
    let root = config.as_table_mut();
    let flag = root
        .get("features")
        .and_then(Item::as_table_like)
        .and_then(|features| features.get(FEATURE));
    if flag.is_some_and(|item| item.as_bool() != Some(true)) {
        return Ok(false);
    }
    let current_provider = root
        .get("tui")
        .and_then(Item::as_table_like)
        .and_then(|tui| tui.get(PROVIDER));
    if let Some(current) = current_provider {
        if !selected_provider(current) {
            return Ok(false);
        }
    } else {
        let mut selection = InlineTable::new();
        selection.insert("server", Value::from(NAME));
        selection.insert("tool", Value::from(TOOL));
        table(root, "tui")?.insert(PROVIDER, value(selection));
    }
    let features = table(root, "features")?;
    if !features.contains_key(FEATURE) {
        features.insert(FEATURE, value(true));
    }
    Ok(true)
}

fn forward_terminal_hints(server: &mut dyn TableLike) -> Result<()> {
    let env_vars = server.entry("env_vars").or_insert(value(Array::new()));
    let mut missing = TERMINAL_ENV_VARS.to_vec();
    let mut existing = |name: &str| {
        missing.retain(|hint| {
            if cfg!(windows) {
                !hint.eq_ignore_ascii_case(name)
            } else {
                *hint != name
            }
        });
    };
    if let Some(vars) = env_vars.as_array_mut() {
        for var in vars.iter() {
            if let Some(name) = var.as_str() {
                existing(name);
            } else if let Some(config) = var.as_inline_table() {
                existing(scoped_env_name(config)?);
            } else {
                return Err(format!(
                    "mcp_servers.{NAME}.env_vars entries must be names or tables with a name"
                )
                .into());
            }
        }
        for name in missing {
            vars.push(name);
        }
    } else if let Some(vars) = env_vars.as_array_of_tables_mut() {
        for var in vars.iter() {
            existing(scoped_env_name(var)?);
        }
        for name in missing {
            let mut table = Table::new();
            table.insert("name", value(name));
            vars.push(table);
        }
    } else {
        return Err(format!(
            "mcp_servers.{NAME}.env_vars must be an array of environment variable names or tables"
        )
        .into());
    }
    Ok(())
}

fn scoped_env_name(var: &dyn TableLike) -> Result<&str> {
    var.get("name")
        .and_then(Item::as_str)
        .ok_or_else(|| format!("mcp_servers.{NAME}.env_vars entry requires a string name").into())
}

fn owns_server(server: &dyn TableLike, command: &str) -> bool {
    server.get("command").and_then(Item::as_str) == Some(command) && !server.contains_key("url")
}

fn selected_provider(current: &Item) -> bool {
    current.as_table_like().is_some_and(|provider| {
        provider.get("server").and_then(Item::as_str) == Some(NAME)
            && provider.get("tool").and_then(Item::as_str) == Some(TOOL)
    })
}

fn unregister(config: &mut DocumentMut, binary: &Path) {
    if let Some(servers) = config
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        && let Some(server) = servers.get(NAME)
    {
        let owned = server
            .as_table_like()
            .zip(binary.to_str())
            .is_some_and(|(server, command)| owns_server(server, command));
        if !owned {
            return;
        }
        servers.remove(NAME);
    }
    if let Some(tui) = config.get_mut("tui").and_then(Item::as_table_like_mut)
        && tui.get(PROVIDER).is_some_and(selected_provider)
    {
        tui.insert(PROVIDER, value("default"));
    }
}

fn table<'a>(parent: &'a mut dyn TableLike, key: &str) -> Result<&'a mut dyn TableLike> {
    if !parent.contains_key(key) {
        let mut table = Table::new();
        table.set_implicit(true);
        parent.insert(key, Item::Table(table));
    }
    parent
        .get_mut(key)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("Codex config key {key} must be a table").into())
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn atomic_write(path: &Path, data: &[u8], permissions: Option<Permissions>) -> io::Result<()> {
    let temp = path.with_file_name(temporary_name());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&temp)?;
    let result = write_and_replace(file, &temp, path, data, permissions);
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn temporary_name() -> String {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(".codex-statusline-{}-{nonce}", std::process::id())
}

fn write_and_replace(
    mut file: File,
    temp: &Path,
    path: &Path,
    data: &[u8],
    permissions: Option<Permissions>,
) -> io::Result<()> {
    file.write_all(data)?;
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_and_activates_without_replacing_existing_tables() {
        let source = "# Header\nmodel = 'example'\n[tui]\ntheme = 'dark'\n[mcp_servers.other]\ncommand = 'other'\n";
        let mut config = source.parse::<DocumentMut>().unwrap();
        assert!(register(&mut config, Path::new("test app"), true).unwrap());
        let saved = config.to_string();
        let config: DocumentMut = saved.parse().unwrap();
        assert!(saved.contains("# Header\nmodel = 'example'"));
        assert_eq!(
            config["mcp_servers"]["other"]["command"].as_str(),
            Some("other")
        );
        assert_eq!(
            config["mcp_servers"][NAME]["command"].as_str(),
            Some("test app")
        );
        assert_eq!(config["tui"]["theme"].as_str(), Some("dark"));
        assert_eq!(config["tui"][PROVIDER]["tool"].as_str(), Some(TOOL));
    }

    #[test]
    fn preserves_existing_choices_and_refuses_name_collision() {
        for source in [
            "[tui]\nstatus_line_provider = 'default'\n",
            "[features]\ntui_extensions_statusline = false\n",
        ] {
            let mut config = source.parse::<DocumentMut>().unwrap();
            assert!(!register(&mut config, Path::new("test app"), true).unwrap());
            assert!(config.to_string().starts_with(source));
            let saved = config.to_string();
            assert!(!register(&mut config, Path::new("test app"), true).unwrap());
            assert_eq!(saved, config.to_string());
            assert!(register(&mut config, Path::new("different"), true).is_err());
        }
    }

    #[test]
    fn leaves_disabled_servers_unchanged() {
        let source = "[mcp_servers.codex-statusline]\ncommand = 'test app'\nenabled = false\n";
        let mut config = source.parse::<DocumentMut>().unwrap();
        assert!(!register(&mut config, Path::new("test app"), true).unwrap());
        assert_eq!(source, config.to_string());
    }

    #[test]
    fn merges_terminal_hints_with_existing_names_and_scoped_entries() {
        let source = r#"[mcp_servers.codex-statusline]
command = 'test app'
env = { FORCE_COLOR = '2' }
env_vars = ['USER_CHOICE', { name = 'WT_SESSION', source = 'future-scope' }, 'TERM'] # custom scope
"#;
        let mut config = source.parse::<DocumentMut>().unwrap();
        let cmd = Path::new("test app");
        register(&mut config, cmd, false).unwrap();
        let saved = config.to_string();
        assert!(saved.contains("# custom scope"));
        let server = &config["mcp_servers"][NAME];
        assert_eq!(server["env"]["FORCE_COLOR"].as_str(), Some("2"));
        let vars = server["env_vars"].as_array().unwrap();
        assert_eq!(vars.len(), TERMINAL_ENV_VARS.len() + 1);
        assert_eq!(vars.get(0).unwrap().as_str(), Some("USER_CHOICE"));
        let scoped = vars.get(1).unwrap().as_inline_table().unwrap();
        assert_eq!(scoped["name"].as_str(), Some("WT_SESSION"));
        assert_eq!(scoped["source"].as_str(), Some("future-scope"));
        assert_eq!(vars.get(2).unwrap().as_str(), Some("TERM"));
        register(&mut config, cmd, false).unwrap();
        assert_eq!(saved, config.to_string());
    }

    #[test]
    fn preserves_table_array_form_and_reports_invalid_env_vars() {
        let cmd = Path::new("test app");
        let prefix = "[mcp_servers.codex-statusline]\ncommand = 'test app'\n";
        let original = format!(
            "{prefix}[[mcp_servers.codex-statusline.env_vars]]\nname = 'TERM'\nsource = 'local'\n"
        );
        let mut config = original.parse::<DocumentMut>().unwrap();
        register(&mut config, cmd, false).unwrap();
        let saved = config.to_string();
        let mut config = saved.parse::<DocumentMut>().unwrap();
        let vars = config["mcp_servers"][NAME]["env_vars"]
            .as_array_of_tables()
            .unwrap();
        assert_eq!(vars.len(), TERMINAL_ENV_VARS.len());
        assert_eq!(vars.get(0).unwrap()["source"].as_str(), Some("local"));
        register(&mut config, cmd, false).unwrap();
        assert_eq!(saved, config.to_string());

        for value in ["false", "[17]", "[{source='local'}]"] {
            let original = format!("{prefix}env_vars = {value}\n");
            let mut config = original.parse::<DocumentMut>().unwrap();
            let error = register(&mut config, cmd, true).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("mcp_servers.codex-statusline.env_vars")
            );
            assert_eq!(config.to_string(), original);
        }
    }

    #[test]
    fn handles_inline_server_tables() {
        let mut config = "mcp_servers = { other = { command = 'other' } }"
            .parse::<DocumentMut>()
            .unwrap();
        register(&mut config, Path::new("test app"), false).unwrap();
        let saved = config.to_string();
        let config: DocumentMut = saved.parse().unwrap();
        assert_eq!(
            config["mcp_servers"][NAME]["command"].as_str(),
            Some("test app")
        );
    }
}
