use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

const FILE: &str = "settings.json";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Gemini,
    Other,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub provider: ProviderKind,
    pub model: String,
    pub other_url: String,
    pub start_with_windows: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Alt+R".into(),
            provider: ProviderKind::Gemini,
            model: String::new(),
            // Where Ollama listens unless told otherwise.
            other_url: "http://localhost:11434/v1".into(),
            start_with_windows: false,
        }
    }
}

impl Settings {
    /// A missing file gives the defaults. So does a damaged one, which is kept
    /// as `settings.json.bad`.
    pub fn load(dir: &Path) -> Self {
        let file = dir.join(FILE);
        let Ok(json) = fs::read(&file) else {
            return Self::default();
        };
        serde_json::from_slice(&json).unwrap_or_else(|_| {
            let _ = fs::rename(&file, dir.join("settings.json.bad"));
            Self::default()
        })
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        write_whole(&dir.join(FILE), &serde_json::to_vec_pretty(self)?)
    }
}

/// Writes to a temporary file first, so a crash can't leave half a file.
pub fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = file.with_extension("tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let dir = tempfile::tempdir().unwrap();
        let expected = Settings {
            hotkey: "Ctrl+Alt+R".into(),
            provider: ProviderKind::Gemini,
            model: String::new(),
            other_url: "http://localhost:11434/v1".into(),
            start_with_windows: false,
        };
        assert_eq!(Settings::load(dir.path()), expected);
    }

    #[test]
    fn round_trips() {
        let dir = tempfile::tempdir().unwrap();
        // The folder doesn't exist on first launch.
        let folder = dir.path().join("new");
        let mut settings = Settings {
            model: "a".into(),
            start_with_windows: true,
            ..Default::default()
        };
        settings.save(&folder).unwrap();
        settings.model = "b".into();
        settings.save(&folder).unwrap();
        assert_eq!(Settings::load(&folder), settings);
        assert_eq!(
            std::fs::read_dir(&folder).unwrap().count(),
            1,
            "no leftover temporary file"
        );
    }

    #[test]
    fn missing_fields_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), r#"{"model":"x"}"#).unwrap();
        assert_eq!(
            Settings::load(dir.path()),
            Settings {
                model: "x".into(),
                ..Default::default()
            }
        );
    }

    #[test]
    fn damaged_file_gives_defaults_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{oops").unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        let kept = std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap();
        assert_eq!(kept, "{oops");
    }
}
