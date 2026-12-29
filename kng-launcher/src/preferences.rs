use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Preferences {
    pub client_executable: Option<PathBuf>,
    pub dark_appearance: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            client_executable: None,
            dark_appearance: true,
        }
    }
}

impl Preferences {
    pub fn load() -> Result<Self, String> {
        let path = settings_path()?;
        Self::load_from(&path)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_path()?;
        self.save_to(&path)
    }

    fn load_from(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
    }
}

fn settings_path() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|path| path.join("King Client").join("settings.json"))
        .ok_or_else(|| "the system configuration directory is unavailable".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_start_with_safe_defaults() {
        let root = tempfile::tempdir().unwrap();
        let preferences = Preferences::load_from(&root.path().join("settings.json")).unwrap();
        assert_eq!(preferences, Preferences::default());
    }

    #[test]
    fn settings_round_trip_without_losing_the_selected_executable() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let preferences = Preferences {
            client_executable: Some(PathBuf::from("client.exe")),
            dark_appearance: false,
        };

        preferences.save_to(&path).unwrap();

        assert_eq!(Preferences::load_from(&path).unwrap(), preferences);
    }

    #[test]
    fn malformed_settings_are_reported_instead_of_silently_discarded() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(&path, b"{").unwrap();

        assert!(Preferences::load_from(&path).is_err());
    }
}
