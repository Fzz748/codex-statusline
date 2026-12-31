//! Add a fallback to selected terminal settings while keeping JSONC comments.
use super::font::{FAMILY, directory};
use super::{Result, atomic_write, read_optional};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstObject, CstObjectProp, CstRootNode};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum App {
    VsCode,
    Cursor,
    WindowsTerminal,
}

impl App {
    fn paths(self) -> Result<Vec<PathBuf>> {
        if self == Self::WindowsTerminal {
            let root = directory("LOCALAPPDATA")?;
            let paths: Vec<_> = [
                "Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState/settings.json",
                "Packages/Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe/LocalState/settings.json",
                "Microsoft/Windows Terminal/settings.json",
            ]
            .iter()
            .map(|path| root.join(path))
            .filter(|path| path.is_file())
            .collect();
            if paths.is_empty() {
                return Err(
                    "open Windows Terminal 1.21 or later once to create settings.json, then retry"
                        .into(),
                );
            }
            return Ok(paths);
        }
        let base = if cfg!(windows) {
            directory("APPDATA")?
        } else if cfg!(target_os = "macos") {
            directory("HOME")?.join("Library/Application Support")
        } else {
            directory("XDG_CONFIG_HOME")
                .or_else(|_| directory("HOME").map(|p| p.join(".config")))?
        };
        let name = if self == Self::VsCode {
            "Code"
        } else {
            "Cursor"
        };
        Ok(vec![base.join(name).join("User/settings.json")])
    }

    fn edit(self, source: &str) -> Result<String> {
        let (bom, body) =
            source.split_at(source.len() - source.trim_start_matches('\u{feff}').len());
        let opts = ParseOptions {
            allow_comments: true,
            allow_trailing_commas: true,
            allow_loose_object_property_names: false,
            allow_missing_commas: false,
            allow_single_quoted_strings: false,
            allow_hexadecimal_numbers: false,
            allow_unary_plus_numbers: false,
            allow_bare_decimal_point_numbers: false,
            allow_non_finite_numbers: false,
            allow_extended_string_escapes: false,
        };
        let doc = CstRootNode::parse(body, &opts)?;
        let root = doc
            .object_value_or_create()
            .ok_or("expected a settings object")?;
        if self == Self::WindowsTerminal {
            windows_terminal(&root)?;
        } else {
            const KEY: &str = "terminal.integrated.fontFamily";
            let family = match nonempty(&root, KEY)? {
                Some(family) => family,
                None => nonempty(&root, "editor.fontFamily")?.unwrap_or_else(editor_default),
            };
            append_family(&root, KEY, &family, true)?;
        }
        let updated = doc.to_string();
        CstRootNode::parse(&updated, &opts)?;
        Ok(format!("{bom}{updated}"))
    }
}

fn editor_default() -> String {
    if cfg!(windows) {
        "Consolas, 'Courier New', monospace".into()
    } else if cfg!(target_os = "macos") {
        "Menlo, Monaco, 'Courier New', monospace".into()
    } else {
        let info = fs::read_to_string("/etc/os-release").unwrap_or_default();
        match info
            .lines()
            .find_map(|s| s.strip_prefix("ID="))
            .unwrap_or("")
            .trim_matches('"')
        {
            "ubuntu" => "'Ubuntu Mono', monospace",
            "fedora" => "'DejaVu Sans Mono', monospace",
            _ => "'Droid Sans Mono', monospace",
        }
        .into()
    }
}

fn unique(obj: &CstObject, key: &str) -> Result<Option<CstObjectProp>> {
    let mut matches = obj
        .properties()
        .into_iter()
        .filter(|p| p.decoded_name().as_deref() == Some(key));
    let prop = matches.next();
    if matches.next().is_some() {
        return Err(format!("duplicate {key} setting").into());
    }
    Ok(prop)
}

fn nonempty(obj: &CstObject, key: &str) -> Result<Option<String>> {
    let Some(prop) = unique(obj, key)? else {
        return Ok(None);
    };
    let value = prop
        .value()
        .and_then(|v| v.as_string_lit())
        .ok_or_else(|| format!("{key} must be a font name"))?;
    let family = value
        .decoded_value()
        .map_err(|_| format!("invalid font name in {key}"))?;
    Ok((!family.trim().is_empty()).then_some(family))
}

fn append_family(obj: &CstObject, key: &str, family: &str, css: bool) -> Result<()> {
    let has_icons = family.split(',').any(|name| {
        name.trim()
            .trim_matches(['\'', '"'])
            .eq_ignore_ascii_case(FAMILY)
    });
    let value = if has_icons {
        family.to_owned()
    } else if css {
        format!("{family}, '{FAMILY}'")
    } else {
        format!("{family}, {FAMILY}")
    };
    match unique(obj, key)? {
        Some(_) if nonempty(obj, key)?.as_deref() == Some(&value) => {}
        Some(prop) => prop.set_value(value.into()),
        None => {
            obj.append(key, value.into());
        }
    }
    Ok(())
}

fn child(obj: &CstObject, key: &str) -> Result<CstObject> {
    unique(obj, key)?;
    obj.object_value_or_create(key)
        .ok_or_else(|| format!("{key} must be an object").into())
}

fn windows_terminal(root: &CstObject) -> Result<()> {
    let profiles = child(root, "profiles")?;
    windows_font(&child(&profiles, "defaults")?, true)?;
    if let Some(list) = unique(&profiles, "list")? {
        for item in list
            .array_value()
            .ok_or("profiles.list must be an array")?
            .elements()
        {
            windows_font(&item.as_object().ok_or("expected a profile object")?, false)?;
        }
    }
    Ok(())
}

fn windows_font(profile: &CstObject, defaults: bool) -> Result<()> {
    let mut family = None;
    if let Some(prop) = unique(profile, "font")? {
        family = nonempty(
            &prop.object_value().ok_or("font must be an object")?,
            "face",
        )?;
    }
    if family.is_none() {
        family = nonempty(profile, "fontFace")?;
    }
    // Inherited profiles follow defaults. Keep explicit faces ahead of the icons.
    if defaults || family.is_some() {
        append_family(
            &child(profile, "font")?,
            "face",
            family.as_deref().unwrap_or("Cascadia Mono"),
            false,
        )?;
    }
    Ok(())
}

struct Change {
    path: PathBuf,
    original: Option<Vec<u8>>,
    updated: String,
}

impl Change {
    fn prepare(app: App, entry: &Path) -> Result<Self> {
        let path = match fs::symlink_metadata(entry) {
            Ok(_) => fs::canonicalize(entry)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => entry.to_owned(),
            Err(e) => return Err(e.into()),
        };
        let original = read_optional(&path)?;
        let updated = app.edit(std::str::from_utf8(original.as_deref().unwrap_or(b"{}\n"))?)?;
        Ok(Self {
            path,
            original,
            updated,
        })
    }

    fn save(self) -> Result<()> {
        let path = &self.path;
        if self.original.as_deref() == Some(self.updated.as_bytes()) {
            println!("Already configured: {}", path.display());
            return Ok(());
        }
        fs::create_dir_all(path.parent().unwrap())?;
        let mut permissions = None;
        if let Some(bytes) = &self.original {
            permissions = Some(path.metadata()?.permissions());
            let mut backup = path.as_os_str().to_owned();
            backup.push(".codex-statusline.bak");
            let backup = PathBuf::from(backup);
            if !backup.try_exists()? {
                atomic_write(&backup, bytes, None)?;
                println!("Original settings: {}", backup.display());
            }
        }
        if read_optional(path)? != self.original {
            return Err(format!(
                "{} changed during setup. Retry after saving settings",
                path.display()
            )
            .into());
        }
        atomic_write(path, self.updated.as_bytes(), permissions)?;
        println!("Configured {}", path.display());
        Ok(())
    }
}

pub(super) fn configure(apps: &[App]) -> Result<()> {
    let mut changes = Vec::new();
    for &app in apps {
        for path in app.paths()? {
            let change =
                Change::prepare(app, &path).map_err(|e| format!("{}: {e}", path.display()))?;
            if !changes.iter().any(|c: &Change| c.path == change.path) {
                changes.push(change);
            }
        }
    }
    for change in changes {
        change.save()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn appends_only_to_the_terminal_font_and_preserves_jsonc() {
        let source = concat!(
            "\u{feff}{\r\n  // keep this\r\n",
            "  \"editor.fontFamily\": \"Source Code Pro\",\r\n",
            "  \"terminal.integrated.fontFamily\": \"'等距', Consolas, monospace\", // my list\r\n",
            "  \"terminal.integrated.fontSize\": 14,\r\n}\r\n"
        );
        for app in [App::VsCode, App::Cursor] {
            let output = app.edit(source).unwrap();
            assert_eq!(
                output,
                source.replace("monospace", "monospace, 'Symbols Nerd Font Mono'")
            );
            assert_eq!(app.edit(&output).unwrap(), output);
        }
    }

    #[test]
    fn respects_inherited_and_already_configured_fonts() {
        let output = App::Cursor
            .edit(r#"{"editor.fontFamily":"JetBrains Mono","other":true}"#)
            .unwrap();
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["editor.fontFamily"], "JetBrains Mono");
        assert_eq!(
            value["terminal.integrated.fontFamily"],
            "JetBrains Mono, 'Symbols Nerd Font Mono'"
        );
        assert_eq!(value["other"], true);
        let configured = r#"{"terminal.integrated.fontFamily":"Consolas, \"symbols nerd font mono\", monospace"}"#;
        assert_eq!(App::VsCode.edit(configured).unwrap(), configured);
        let output = App::VsCode.edit("{}").unwrap();
        assert!(output.contains(&editor_default()));
    }

    #[test]
    fn windows_defaults_and_explicit_faces_keep_their_own_fonts() {
        let input = r#"{
            "profiles": {
                "defaults": {"font": {"face":"Consolas", "size":13}},
                "list": [
                    {"name":"pwsh", "font":{"face":"Fira Code, Courier New", "weight":500}},
                    {"name":"legacy","fontFace":"Cascadia Code"},
                    {"name":"uses defaults", "font":{"size":11}},
                    {"name":"untouched"}
                ]
            }
        }"#;
        let output = App::WindowsTerminal.edit(input).unwrap();
        let value: Value = serde_json::from_str(&output).unwrap();
        let profiles = &value["profiles"];
        assert_eq!(
            profiles["defaults"]["font"]["face"],
            "Consolas, Symbols Nerd Font Mono"
        );
        assert_eq!(profiles["defaults"]["font"]["size"], 13);
        let list = &profiles["list"];
        assert_eq!(
            list[0]["font"]["face"],
            "Fira Code, Courier New, Symbols Nerd Font Mono"
        );
        assert_eq!(list[0]["font"]["weight"], 500);
        assert_eq!(
            list[1]["font"]["face"],
            "Cascadia Code, Symbols Nerd Font Mono"
        );
        assert!(list[2]["font"].get("face").is_none());
        assert!(list[3].get("font").is_none());
        assert_eq!(App::WindowsTerminal.edit(&output).unwrap(), output);
        let output = App::WindowsTerminal.edit("{ // settings\n}").unwrap();
        assert!(output.contains("Cascadia Mono, Symbols Nerd Font Mono"));
        assert!(output.contains("// settings"));
    }

    #[test]
    fn rejects_invalid_or_ambiguous_settings() {
        for source in [
            r#"{"a":1 "b":true}"#,
            r#"{"terminal.integrated.fontFamily":42}"#,
            r#"{"editor.fontFamily":"A","editor.fontFamily":"B"}"#,
            "[]",
        ] {
            assert!(App::VsCode.edit(source).is_err(), "{source}");
        }
        for source in [
            r#"{"profiles":[]}"#,
            r#"{"profiles":{"defaults":{"font":false}}}"#,
            r#"{"profiles":{"list":[{"font":{"face":1}}]}}"#,
        ] {
            assert!(App::WindowsTerminal.edit(source).is_err(), "{source}");
        }
    }
}
