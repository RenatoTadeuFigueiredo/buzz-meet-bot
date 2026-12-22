//! What `buzz-meet create` asks Meet to start automatically, chosen by each
//! person.
//!
//! Kept in a plain file, `~/.config/buzz-meet/settings.json`. Nothing in it is
//! a secret; the Google sign-in stays in the keychain (see [`crate::keystore`]).

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

use crate::google::Artifacts;

/// The person's choices. A missing field means its default: transcript and
/// notes on, video recording off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Start a transcript automatically.
    pub transcription: bool,
    /// Have Gemini take notes automatically.
    pub smart_notes: bool,
    /// Start a video recording automatically.
    pub recording: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            transcription: true,
            smart_notes: true,
            recording: false,
        }
    }
}

impl Settings {
    /// The same choices, as `spaces.create` takes them.
    pub fn artifacts(self) -> Artifacts {
        Artifacts {
            transcription: self.transcription,
            smart_notes: self.smart_notes,
            recording: self.recording,
        }
    }
}

/// The person's home folder: `HOME`, or `USERPROFILE` on Windows.
///
/// On Windows `HOME` is ignored even when set. Git Bash sets it and the Start
/// menu does not, so the two would disagree.
pub fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Where the settings file is.
///
/// On Linux `XDG_CONFIG_HOME` is honoured. On macOS and Windows it is not: an
/// app started from the Dock or the Start menu does not see what a shell
/// profile exports, so Buzz and a terminal would read two different files.
pub fn path() -> Result<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let xdg = if cfg!(any(target_os = "macos", windows)) {
        None
    } else {
        var("XDG_CONFIG_HOME")
    };
    let base = match xdg {
        Some(dir) => PathBuf::from(dir),
        None => home()
            .ok_or_else(|| anyhow!("the home folder is not known"))?
            .join(".config"),
    };
    Ok(base.join("buzz-meet").join("settings.json"))
}

/// Load the person's settings; `Ok(None)` when nothing was saved yet.
///
/// A file that cannot be read is an error, never the defaults: the defaults
/// turn a transcript on, and the person may have turned it off.
pub fn load() -> Result<Option<Settings>> {
    load_from(&path()?)
}

/// Save the person's settings.
pub fn save(settings: Settings) -> Result<()> {
    save_to(&path()?, settings)
}

fn load_from(path: &Path) -> Result<Option<Settings>> {
    let fix = || {
        format!(
            "{} cannot be read as settings; delete it to go back to the defaults",
            path.display()
        )
    };
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map(Some).with_context(fix),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(fix),
    }
}

/// Write to a temporary file and rename it over the old one, so a reader
/// never finds a half-written file.
fn save_to(path: &Path, settings: Settings) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| anyhow!("{} has no parent folder", path.display()))?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let text = serde_json::to_string_pretty(&settings)? + "\n";
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, path))
        .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_transcript_and_notes_without_video() {
        let s = Settings::default();
        assert!(s.transcription && s.smart_notes && !s.recording);
        assert_eq!(
            s.artifacts(),
            Artifacts {
                transcription: true,
                smart_notes: true,
                recording: false,
            }
        );
    }

    #[test]
    fn settings_round_trip_and_a_bad_file_is_an_error() {
        let dir = std::env::temp_dir().join(format!("buzz-meet-test-{}", uuid::Uuid::new_v4()));
        let file = dir.join("settings.json");
        assert_eq!(load_from(&file).unwrap(), None);

        let changed = Settings {
            transcription: false,
            smart_notes: true,
            recording: true,
        };
        save_to(&file, changed).unwrap();
        assert_eq!(load_from(&file).unwrap(), Some(changed));
        // Only the settings file is left behind.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        std::fs::write(&file, r#"{"recording":true}"#).unwrap();
        let partial = load_from(&file).unwrap().unwrap();
        assert!(partial.recording && partial.transcription && partial.smart_notes);

        std::fs::write(&file, "not json").unwrap();
        let err = format!("{:#}", load_from(&file).unwrap_err());
        assert!(err.contains("delete it"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
