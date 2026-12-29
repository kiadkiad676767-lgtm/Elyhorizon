use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Preferences {
    pub client_executable: Option<PathBuf>,
    pub game_directory: Option<PathBuf>,
    pub dark_appearance: bool,
    pub ram_gb: u8,
    pub mod_keystrokes: bool,
    pub mod_cps: bool,
    pub mod_armor: bool,
    pub mod_potions: bool,
    pub mod_crosshair: bool,
    pub mod_fps: bool,
    pub mod_coordinates: bool,
    pub mod_ping: bool,
    pub mod_speed: bool,
    pub mod_stopwatch: bool,
    pub mod_combo: bool,
    pub mod_attack_indicator: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModSetting {
    Keystrokes,
    Cps,
    Armor,
    Potions,
    Crosshair,
    Fps,
    Coordinates,
    Ping,
    Speed,
    Stopwatch,
    Combo,
    AttackIndicator,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            client_executable: None,
            game_directory: None,
            dark_appearance: true,
            ram_gb: 4,
            mod_keystrokes: true,
            mod_cps: true,
            mod_armor: true,
            mod_potions: false,
            mod_crosshair: false,
            mod_fps: true,
            mod_coordinates: false,
            mod_ping: false,
            mod_speed: false,
            mod_stopwatch: false,
            mod_combo: false,
            mod_attack_indicator: false,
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
            Ok(bytes) => {
                let preferences: Self = serde_json::from_slice(&bytes)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                preferences
                    .validate()
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                Ok(preferences)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        self.validate()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let parent = path
            .parent()
            .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
    }

    fn validate(&self) -> Result<(), String> {
        if !(2..=32).contains(&self.ram_gb) {
            return Err(format!(
                "memory allocation must be between 2 and 32 GB (got {})",
                self.ram_gb
            ));
        }
        Ok(())
    }

    pub fn mod_enabled(&self, setting: ModSetting) -> bool {
        match setting {
            ModSetting::Keystrokes => self.mod_keystrokes,
            ModSetting::Cps => self.mod_cps,
            ModSetting::Armor => self.mod_armor,
            ModSetting::Potions => self.mod_potions,
            ModSetting::Crosshair => self.mod_crosshair,
            ModSetting::Fps => self.mod_fps,
            ModSetting::Coordinates => self.mod_coordinates,
            ModSetting::Ping => self.mod_ping,
            ModSetting::Speed => self.mod_speed,
            ModSetting::Stopwatch => self.mod_stopwatch,
            ModSetting::Combo => self.mod_combo,
            ModSetting::AttackIndicator => self.mod_attack_indicator,
        }
    }

    pub fn set_mod_enabled(&mut self, setting: ModSetting, enabled: bool) {
        match setting {
            ModSetting::Keystrokes => self.mod_keystrokes = enabled,
            ModSetting::Cps => self.mod_cps = enabled,
            ModSetting::Armor => self.mod_armor = enabled,
            ModSetting::Potions => self.mod_potions = enabled,
            ModSetting::Crosshair => self.mod_crosshair = enabled,
            ModSetting::Fps => self.mod_fps = enabled,
            ModSetting::Coordinates => self.mod_coordinates = enabled,
            ModSetting::Ping => self.mod_ping = enabled,
            ModSetting::Speed => self.mod_speed = enabled,
            ModSetting::Stopwatch => self.mod_stopwatch = enabled,
            ModSetting::Combo => self.mod_combo = enabled,
            ModSetting::AttackIndicator => self.mod_attack_indicator = enabled,
        }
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
            game_directory: Some(PathBuf::from("game")),
            dark_appearance: false,
            ram_gb: 8,
            mod_coordinates: true,
            ..Preferences::default()
        };

        preferences.save_to(&path).unwrap();

        assert_eq!(Preferences::load_from(&path).unwrap(), preferences);
    }

    #[test]
    fn old_settings_load_with_defaults_for_new_options() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(
            &path,
            br#"{"client_executable":"client.exe","dark_appearance":false}"#,
        )
        .unwrap();

        let loaded = Preferences::load_from(&path).unwrap();

        assert_eq!(loaded.client_executable, Some(PathBuf::from("client.exe")));
        assert!(!loaded.dark_appearance);
        assert_eq!(loaded.ram_gb, Preferences::default().ram_gb);
        assert!(loaded.mod_keystrokes);
        assert!(!loaded.mod_coordinates);
    }

    #[test]
    fn invalid_memory_allocation_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(&path, br#"{"ram_gb":1}"#).unwrap();

        assert!(
            Preferences::load_from(&path)
                .unwrap_err()
                .contains("between 2 and 32 GB")
        );
    }

    #[test]
    fn malformed_settings_are_reported_instead_of_silently_discarded() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(&path, b"{").unwrap();

        assert!(Preferences::load_from(&path).is_err());
    }
}
