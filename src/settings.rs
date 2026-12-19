use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;

pub const DEFAULT_INCLUDE_PATTERNS: &str = "\
.env
.env.*
";

pub const DEFAULT_IGNORE_PATTERNS: &str = "\
node_modules/
target/
.git/
dist/
build/
.next/
Library/
.Trash/
*.bak
";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShortcutSettings {
    pub global_search: String,
    pub save_file: String,
    pub undo: String,
    pub redo: String,
    pub close_overlay: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            global_search: "cmd-k".into(),
            save_file: "cmd-s".into(),
            undo: "cmd-z".into(),
            redo: "cmd-r".into(),
            close_overlay: "escape".into(),
        }
    }
}

pub fn format_keybinding_display(spec: &str) -> String {
    let parts: Vec<&str> = spec.split('-').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return "Unbound".into();
    }
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let is_last = i + 1 == parts.len();
        if !is_last {
            match *part {
                "cmd" => out.push('⌘'),
                "ctrl" => out.push('⌃'),
                "alt" => out.push('⌥'),
                "shift" => out.push('⇧'),
                other => {
                    out.push_str(&other.to_uppercase());
                    out.push('+');
                }
            }
        } else {
            match *part {
                "escape" => out.push_str("Esc"),
                "space" => out.push_str("Space"),
                "enter" => out.push_str("↵"),
                "backspace" => out.push_str("⌫"),
                "tab" => out.push_str("⇥"),
                "up" => out.push('↑'),
                "down" => out.push('↓'),
                "left" => out.push('←'),
                "right" => out.push('→'),
                other => out.push_str(&other.to_uppercase()),
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    pub scan_roots: Vec<PathBuf>,
    pub scan_on_launch: bool,
    pub shortcuts: ShortcutSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        Self {
            scan_roots: vec![home],
            scan_on_launch: true,
            shortcuts: ShortcutSettings::default(),
        }
    }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub struct SettingsStore {
    base_dir: PathBuf,
}

impl SettingsStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn default_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("envy")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    pub fn ignore_path(&self) -> PathBuf {
        self.base_dir.join(".envyignore")
    }

    pub fn include_path(&self) -> PathBuf {
        self.base_dir.join(".envyinclude")
    }

    pub fn load_settings(&self) -> io::Result<AppSettings> {
        let path = self.settings_path();
        if !path.exists() {
            return Ok(AppSettings::default());
        }
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(self.settings_path(), json)
    }

    pub fn load_ignore_text(&self) -> io::Result<String> {
        let path = self.ignore_path();
        if !path.exists() {
            return Ok(DEFAULT_IGNORE_PATTERNS.to_string());
        }
        fs::read_to_string(path)
    }

    pub fn save_ignore_text(&self, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        fs::write(self.ignore_path(), text)
    }

    pub fn load_include_text(&self) -> io::Result<String> {
        let path = self.include_path();
        if !path.exists() {
            return Ok(DEFAULT_INCLUDE_PATTERNS.to_string());
        }
        fs::read_to_string(path)
    }

    pub fn save_include_text(&self, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        fs::write(self.include_path(), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_defaults_when_missing_and_roundtrips() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().to_path_buf());

        let loaded = store.load_settings().unwrap();
        assert!(loaded.scan_on_launch);
        assert!(!loaded.scan_roots.is_empty());

        let custom = AppSettings {
            scan_roots: vec![PathBuf::from("/tmp/projects")],
            scan_on_launch: false,
            shortcuts: ShortcutSettings::default(),
        };
        store.save_settings(&custom).unwrap();
        assert_eq!(store.load_settings().unwrap(), custom);
    }

    #[test]
    fn loads_default_ignore_and_roundtrips() {
        let dir = tempdir().unwrap();
        let store = SettingsStore::new(dir.path().to_path_buf());

        let ig = store.load_ignore_text().unwrap();
        assert!(ig.contains("node_modules/"));
        assert!(ig.contains("target/"));

        store.save_ignore_text("*.tmp\n!keep.tmp\n").unwrap();
        assert_eq!(store.load_ignore_text().unwrap(), "*.tmp\n!keep.tmp\n");

        let inc = store.load_include_text().unwrap();
        assert!(inc.contains(".env\n"));
        assert!(inc.contains(".env.*"));
        store.save_include_text(".env\n*.env\n").unwrap();
        assert_eq!(store.load_include_text().unwrap(), ".env\n*.env\n");
    }

    #[test]
    fn expands_tilde_prefix() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("~/Projects"), home.join("Projects"));
        assert_eq!(expand_tilde("/var/log"), PathBuf::from("/var/log"));
    }
}
