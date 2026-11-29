use crate::mcp::{NAME, TOOL};
use std::env;
use std::error::Error;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const FEATURE: &str = "tui_extensions_statusline";
const PROVIDER: &str = "status_line_provider";

pub fn run(activate: bool) -> Result<()> {
    let codex_home = fs::canonicalize(codex_home()?)?;
    let install_dir = codex_home.join(NAME);
    fs::create_dir_all(&install_dir)?;
    let install_dir = fs::canonicalize(install_dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(install_dir.join("install.lock"))?;
    lock.lock()?;

    let entry = codex_home.join("config.toml");
    let path = match fs::symlink_metadata(&entry) {
        Ok(_) => fs::canonicalize(entry)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => entry,
        Err(error) => return Err(error.into()),
    };
    let original = read_optional(&path)?;
    let source = std::str::from_utf8(original.as_deref().unwrap_or_default())?;
    let mut config: DocumentMut = source.parse().map_err(|error: toml_edit::TomlError| {
        // A parse error can include excerpts of unrelated user configuration.
        format!("invalid TOML in {}: {}", path.display(), error.message())
    })?;
    let binary = install_dir.join(format!("{NAME}{}", env::consts::EXE_SUFFIX));
    let active = register(&mut config, &binary, activate)?;

    let executable = env::current_exe()?;
    let bytes = fs::read(&executable)?;
    if read_optional(&binary)?.as_deref() != Some(bytes.as_slice()) {
        atomic_write(
            &binary,
            &bytes,
            Some(fs::metadata(executable)?.permissions()),
        )?;
    }

    let updated = config.to_string();
    if source != updated {
        let permissions = path.metadata().ok().map(|metadata| metadata.permissions());
        if read_optional(&path)? != original {
            return Err(
                "Codex configuration changed during installation; retry the installer".into(),
            );
        }
        atomic_write(&path, updated.as_bytes(), permissions)?;
    }
    println!("Registered {NAME} in {}", path.display());
    println!("Installed executable: {}", binary.display());
    if active {
        println!("Custom statusline enabled and selected. Restart the Codex TUI.");
    } else {
        println!(
            "Enable Custom status line in /experimental, restart Codex, then choose Codex Statusline in /statusline."
        );
    }
    Ok(())
}

fn codex_home() -> Result<PathBuf> {
    if let Some(path) = env::var_os("CODEX_HOME").filter(|path| !path.is_empty()) {
        return Ok(path.into());
    }
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = env::var_os(key)
        .filter(|path| !path.is_empty())
        .ok_or("cannot resolve Codex home")?;
    let path = PathBuf::from(home).join(".codex");
    fs::create_dir_all(&path)?;
    Ok(path)
}

fn register(config: &mut DocumentMut, executable: &Path, activate: bool) -> Result<bool> {
    let command = executable
        .to_str()
        .ok_or("Codex requires a UTF-8 MCP executable path")?;
    let servers = table(config.as_table_mut(), "mcp_servers")?;
    if let Some(previous) = servers.get(NAME) {
        let Some(server) = previous.as_table_like().filter(|server| {
            server.get("command").and_then(Item::as_str) == Some(command)
                && !server.contains_key("url")
                && server
                    .get("args")
                    .is_none_or(|args| args.as_array().is_some_and(|a| a.is_empty()))
        }) else {
            return Err(format!(
                "existing MCP server {NAME} points elsewhere; configuration preserved"
            )
            .into());
        };
        if server.get("enabled").and_then(Item::as_bool) == Some(false) {
            return Ok(false);
        }
    } else {
        let mut server = Table::new();
        server.insert("command", value(command));
        servers.insert(NAME, Item::Table(server));
    }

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
        let same = current.as_table_like().is_some_and(|provider| {
            provider.get("server").and_then(Item::as_str) == Some(NAME)
                && provider.get("tool").and_then(Item::as_str) == Some(TOOL)
        });
        if !same {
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
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_file_name(format!(".codex-statusline-{}-{nonce}", std::process::id()));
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
