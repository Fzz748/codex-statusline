mod git;
mod install;
mod mcp;
mod quota;
mod render;
mod snapshot;
mod speed;

use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("codex-statusline: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--version") => println!("codex-statusline {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => {
            println!(
                "codex-statusline [--config PATH]
codex-statusline --install [--activate] [icon options]
codex-statusline --setup-icons [icon options]
codex-statusline --uninstall [--purge]

Installation includes Symbols Nerd Font Mono unless you pass --skip-font.
Append it as a fallback with --vscode, --cursor or --windows-terminal (Windows Terminal 1.21+)."
            )
        }
        Some("--install") => install::run(args, false)?,
        Some("--setup-icons") => install::run(args, true)?,
        Some("--uninstall") => {
            let purge = match args.next() {
                None => false,
                Some(flag) if flag == "--purge" && args.next().is_none() => true,
                _ => return Err("usage: codex-statusline --uninstall [--purge]".into()),
            };
            install::uninstall(purge)?;
        }
        Some("--config") => {
            let path = args.next().ok_or("--config requires a path")?;
            if args.next().is_some() {
                return Err("usage: codex-statusline --config PATH".into());
            }
            serve(Some(PathBuf::from(path)))?;
        }
        None => serve(None)?,
        _ => return Err("unknown argument (see --help)".into()),
    }
    Ok(())
}

fn serve(path: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("statusline-config".into())
        .spawn(move || {
            let config = load_provider_config(path).map_err(|error| {
                let message = format!("Could not load provider configuration: {error}");
                eprintln!("codex-statusline: {message}");
                message
            });
            let _ = sender.send(config);
        })?;
    mcp::serve(io::stdin().lock(), io::stdout().lock(), receiver)?;
    Ok(())
}

fn load_provider_config(path: Option<PathBuf>) -> Result<render::Config, Box<dyn Error>> {
    let mut config = match path {
        Some(path) => load_config(&path)?,
        None => {
            let path = env::current_exe()?.with_file_name("config.json");
            match fs::read(&path) {
                Ok(data) => parse_config(&path, &data)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => render::Config::default(),
                Err(error) => return Err(format!("{}: {error}", path.display()).into()),
            }
        }
    };
    config.detect_terminal_colors();
    config.inherit_native_fields();
    Ok(config)
}

fn codex_home(provider_executable: Option<&Path>) -> Result<PathBuf, Box<dyn Error>> {
    if let Some(path) = env::var_os("CODEX_HOME").filter(|path| !path.is_empty()) {
        return Ok(path.into());
    }
    // Codex's stdio environment can omit CODEX_HOME. The installer places
    // the provider directly inside <Codex home>/codex-statusline/.
    if let Some(dir) = provider_executable.and_then(Path::parent)
        && dir.ends_with(mcp::NAME)
        && let Some(home) = dir.parent()
        && home.join("config.toml").try_exists()?
    {
        return Ok(home.to_path_buf());
    }
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = env::var_os(key)
        .filter(|path| !path.is_empty())
        .ok_or("cannot resolve Codex home")?;
    Ok(PathBuf::from(home).join(".codex"))
}

fn load_config(path: &Path) -> Result<render::Config, Box<dyn Error>> {
    let data = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_config(path, &data)
}

fn parse_config(path: &Path, data: &[u8]) -> Result<render::Config, Box<dyn Error>> {
    serde_json::from_slice(data).map_err(|error| format!("{}: {error}", path.display()).into())
}
