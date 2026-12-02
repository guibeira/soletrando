use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
use anyhow::bail;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(crate) enum EnginePreference {
    Local,
    Remote { address: String },
}

#[derive(Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ShortcutMode {
    #[default]
    Hold,
    Toggle,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Preferences {
    pub(crate) engine: EnginePreference,
    pub(crate) microphone: Option<String>,
    pub(crate) language: String,
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) shortcut_mode: ShortcutMode,
    #[serde(default)]
    pub(crate) shortcut_enabled: bool,
    #[serde(default = "default_recording_limit")]
    pub(crate) recording_limit: u32,
    #[serde(default = "enabled")]
    pub(crate) show_indicator: bool,
    #[serde(default)]
    pub(crate) history_enabled: bool,
    #[serde(default)]
    pub(crate) capitalize_text: bool,
    #[serde(default)]
    pub(crate) leading_space: bool,
}

pub(crate) fn default_recording_limit() -> u32 {
    60
}

fn enabled() -> bool {
    true
}

#[derive(Clone)]
pub(crate) struct Paths {
    pub(crate) data: PathBuf,
    config: PathBuf,
}

impl Paths {
    #[cfg(test)]
    pub(crate) fn isolated(root: &Path) -> Self {
        Self {
            data: root.join("data"),
            config: root.join("config"),
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn starts_at_login(&self) -> bool {
        self.config.join("autostart/soletrando.desktop").is_file()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn starts_at_login(&self) -> bool {
        crate::macos::starts_at_login()
    }

    pub(crate) fn discover() -> Result<Self> {
        let home = std::env::var_os("HOME").context("The home directory is unavailable")?;
        #[cfg(target_os = "macos")]
        {
            let support = Path::new(&home).join("Library/Application Support/Soletrando");
            Ok(Self {
                data: support.clone(),
                config: support,
            })
        }
        #[cfg(target_os = "linux")]
        {
            let root = |variable, fallback: &str| {
                std::env::var_os(variable)
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .unwrap_or_else(|| Path::new(&home).join(fallback))
            };
            Ok(Self {
                data: root("XDG_DATA_HOME", ".local/share").join("soletrando"),
                config: root("XDG_CONFIG_HOME", ".config"),
            })
        }
    }

    fn settings_dir(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        return self.config.join("soletrando");
        #[cfg(target_os = "macos")]
        self.config.clone()
    }

    fn file(&self) -> PathBuf {
        self.settings_dir().join("preferences.json")
    }

    pub(crate) fn load(&self) -> Result<Option<Preferences>> {
        match fs::read(self.file()) {
            Ok(data) => Ok(Some(
                serde_json::from_slice(&data).context("Invalid saved preferences")?,
            )),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).context("Cannot read saved preferences"),
        }
    }

    pub(crate) fn save(&self, preferences: &Preferences) -> Result<()> {
        atomic_write(&self.file(), &serde_json::to_vec_pretty(preferences)?)
            .context("Cannot save preferences")
    }

    pub(crate) fn load_history(&self) -> Result<Vec<String>> {
        match fs::read(self.settings_dir().join("history.json")) {
            Ok(data) => serde_json::from_slice(&data).context("Invalid dictation history"),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error).context("Cannot read dictation history"),
        }
    }

    pub(crate) fn save_history(&self, history: &[String]) -> Result<()> {
        atomic_write(
            &self.settings_dir().join("history.json"),
            &serde_json::to_vec(history)?,
        )
        .context("Cannot save dictation history")
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn autostart(&self, enabled: bool) -> Result<()> {
        crate::macos::set_login(enabled)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn autostart(&self, enabled: bool) -> Result<()> {
        let path = self.config.join("autostart/soletrando.desktop");
        if !enabled {
            return match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error).context("Cannot turn off start at sign-in"),
            };
        }
        atomic_write(&path, desktop_entry()?.as_bytes()).context("Cannot enable start at sign-in")
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn ensure_desktop_entry(&self) -> Result<()> {
        if ashpd::is_sandboxed() {
            return Ok(());
        }
        let filename = format!("{}.desktop", crate::APP_ID);
        let path = self.data.with_file_name("applications").join(&filename);
        let system_dirs = std::env::var_os("XDG_DATA_DIRS")
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        if path.is_file()
            || std::env::split_paths(&system_dirs)
                .any(|dir| dir.is_absolute() && dir.join("applications").join(&filename).is_file())
        {
            return Ok(());
        }
        atomic_write(&path, desktop_entry()?.as_bytes())
    }
}

#[cfg(target_os = "linux")]
fn desktop_entry() -> Result<String> {
    let executable = std::env::current_exe()?;
    let path_text = executable
        .to_str()
        .context("The app path is not valid UTF-8")?;
    if path_text.contains(['\n', '\r', '\t']) {
        bail!("The app path contains an unsupported character");
    }
    let escaped = path_text
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace('`', "\\\\`")
        .replace('%', "%%");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Soletrando\nExec=\"{escaped}\"\nIcon=audio-input-microphone\nTerminal=false\n"
    ))
}

pub(crate) fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("The file path has no parent directory")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(data)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_setup_from_an_older_version_still_loads() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let paths = Paths::isolated(directory.path());
        atomic_write(
            &paths.file(),
            br#"{"engine":{"mode":"remote","address":"ws://127.0.0.1:49134/"},"language":"pt","model":"whisper-small","microphone":null}"#,
        )?;
        let saved = paths.load()?.context("Expected a completed setup")?;
        assert_eq!(saved.language, "pt");
        assert_eq!(saved.model, "whisper-small");
        assert!(saved.shortcut_mode == ShortcutMode::Hold);
        assert!(!saved.shortcut_enabled);
        assert!(!saved.history_enabled);
        assert_eq!(saved.recording_limit, default_recording_limit());
        paths.save(&Preferences {
            shortcut_mode: ShortcutMode::Toggle,
            ..saved
        })?;
        let saved = paths.load()?.context("Expected saved shortcut mode")?;
        assert!(saved.shortcut_mode == ShortcutMode::Toggle);
        Ok(())
    }
}
