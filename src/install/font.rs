use super::{Result, atomic_write, read_optional};
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const FAMILY: &str = "Symbols Nerd Font Mono";
const FILE: &str = "SymbolsNerdFontMono-Regular.ttf";
const URL: &str = "https://raw.githubusercontent.com/ryanoasis/nerd-fonts/v3.5.1/patched-fonts/NerdFontsSymbolsOnly/SymbolsNerdFontMono-Regular.ttf";
const SHA256: &str = "fe471e538392f51910faab985fa8e192a39dd3426125edd15b71b3680df0e749";

pub(super) fn directory(name: &str) -> Result<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| format!("cannot resolve {name}").into())
}

fn destination() -> Result<PathBuf> {
    if cfg!(windows) {
        Ok(directory("LOCALAPPDATA")?.join(r"Microsoft\Windows\Fonts"))
    } else if cfg!(target_os = "macos") {
        Ok(directory("HOME")?.join("Library/Fonts"))
    } else {
        let data = directory("XDG_DATA_HOME")
            .or_else(|_| directory("HOME").map(|p| p.join(".local/share")))?;
        Ok(data.join("fonts"))
    }
}

fn download() -> Result<Vec<u8>> {
    let curl = if cfg!(windows) {
        directory("SystemRoot")?.join("System32/curl.exe")
    } else {
        PathBuf::from("curl")
    };
    let response = Command::new(curl)
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "60",
            "--max-filesize",
            "4000000",
            URL,
        ])
        .output()
        .map_err(|e| format!("could not run curl for {FAMILY}: {e}"))?;
    if !response.status.success() {
        return Err(format!(
            "could not download {FAMILY}: {}",
            String::from_utf8_lossy(&response.stderr).trim()
        )
        .into());
    }
    Ok(response.stdout)
}

fn ensure_file(path: &Path, fetch: impl FnOnce() -> Result<Vec<u8>>) -> Result<bool> {
    if let Some(existing) = read_optional(path)? {
        if format!("{:x}", Sha256::digest(existing)) != SHA256 {
            return Err(format!(
                "preserved a different font at {}. Use --skip-font to keep it",
                path.display()
            )
            .into());
        }
        return Ok(false);
    }
    let bytes = fetch()?;
    if format!("{:x}", Sha256::digest(&bytes)) != SHA256 {
        return Err(format!("SHA-256 mismatch for {FILE}").into());
    }
    fs::create_dir_all(path.parent().unwrap())?;
    atomic_write(path, &bytes, None)?;
    Ok(true)
}

pub(super) fn install() -> Result<()> {
    let dir = destination()?;
    let path = dir.join(FILE);
    #[cfg(windows)]
    if let Some(existing) = windows::registered()? {
        println!("Using registered {FAMILY} at {}", existing.display());
        return Ok(());
    }
    let created = ensure_file(&path, download)?;
    #[cfg(windows)]
    windows::register(&path)?;
    if cfg!(target_os = "linux") && created {
        // Fontconfig can also discover the file when the terminal next starts.
        if !Command::new("fc-cache")
            .arg(&dir)
            .status()
            .is_ok_and(|s| s.success())
        {
            eprintln!("Could not refresh fontconfig. Run fc-cache after installing fontconfig.");
        }
    }
    println!("{FAMILY}: {}", path.display());
    Ok(())
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::OsString;
    use std::io::ErrorKind;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SendNotifyMessageW, WM_FONTCHANGE,
    };
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    };

    const KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
    const NAME: &str = "Symbols Nerd Font Mono (TrueType)";

    pub(super) fn registered() -> Result<Option<PathBuf>> {
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let value = RegKey::predef(hive)
                .open_subkey(KEY)
                .and_then(|key| key.get_value::<OsString, _>(NAME));
            let path = match value {
                Ok(value) => PathBuf::from(value),
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            let path = if path.is_absolute() {
                path
            } else {
                directory("SystemRoot")?.join("Fonts").join(path)
            };
            if path.is_file() {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    pub(super) fn register(path: &Path) -> Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: wide holds a NUL-terminated local path for the duration of this call.
        if unsafe { AddFontResourceW(wide.as_ptr()) } == 0 {
            return Err(format!("Windows could not load {}", path.display()).into());
        }
        key.set_value(NAME, &path.as_os_str())?;
        // SAFETY: WM_FONTCHANGE takes no pointers or user data.
        unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_download_and_existing_files_are_never_overwritten() {
        let root = env::temp_dir().join(crate::install::temporary_name());
        let path = root.join(FILE);
        let error = ensure_file(&path, || Ok(vec![1, 2])).unwrap_err();
        assert!(error.to_string().contains("SHA-256"));
        assert!(!path.exists());
        fs::create_dir(&root).unwrap();
        fs::write(&path, b"original").unwrap();
        assert!(ensure_file(&path, || panic!("unexpected download")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
    }
}
