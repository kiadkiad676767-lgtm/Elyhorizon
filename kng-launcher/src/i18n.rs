#[derive(Clone, Copy)]
pub enum Key {
    Brand,
    BrandSubtitle,
    Play,
    Mods,
    Settings,
    HomeEyebrow,
    HomeTitle,
    HomeDescription,
    Ready,
    ClientExecutable,
    NoClientSelected,
    ChooseExecutable,
    LaunchClient,
    ClientPath,
    GameDirectory,
    NoGameDirectory,
    ChooseGameDirectory,
    SelectedGameDirectory,
    InvalidGameDirectory,
    GameDirectoryPickerFailed,
    WorkingDirectoryDetail,
    Appearance,
    DarkAppearance,
    LightAppearance,
    SettingsTitle,
    SettingsDescription,
    SettingsClientDetail,
    SettingsAppearanceDetail,
    RamTitle,
    RamDescription,
    RamValue,
    RamRangeNote,
    RamRuntimeNote,
    ModPageTitle,
    ModPageDescription,
    ModPreferencesNote,
    ModKeystrokes,
    ModKeystrokesDetail,
    ModCps,
    ModCpsDetail,
    ModArmor,
    ModArmorDetail,
    ModPotions,
    ModPotionsDetail,
    ModCrosshair,
    ModCrosshairDetail,
    ModFps,
    ModFpsDetail,
    ModCoordinates,
    ModCoordinatesDetail,
    ModPing,
    ModPingDetail,
    ModSpeed,
    ModSpeedDetail,
    ModStopwatch,
    ModStopwatchDetail,
    ModCombo,
    ModComboDetail,
    ModAttackIndicator,
    ModAttackIndicatorDetail,
    FeatureMods,
    FeatureModsDetail,
    FeatureSettings,
    FeatureSettingsDetail,
    FeaturePerformance,
    FeaturePerformanceDetail,
    LauncherOnlyNotice,
    SelectedPath,
    SelectExecutableFirst,
    InvalidExecutable,
    PickerFailed,
    SettingsSaveFailed,
    ClientStarted,
    LaunchFailed,
}

pub fn tr(key: Key) -> &'static str {
    match key {
        Key::Brand => "KING CLIENT",
        Key::BrandSubtitle => "PVP PERFORMANCE CLIENT",
        Key::Play => "Play",
        Key::Mods => "Built-in mods",
        Key::Settings => "Settings",
        Key::HomeEyebrow => "KING CLIENT  /  PVP",
        Key::HomeTitle => "Your PvP setup, in one place.",
        Key::HomeDescription => {
            "Choose your client build, set up your HUD preferences, and get ready for your next match."
        }
        Key::Ready => "Ready • launcher only",
        Key::ClientExecutable => "Client executable",
        Key::NoClientSelected => "No client executable selected",
        Key::ChooseExecutable => "Choose executable",
        Key::LaunchClient => "Launch client",
        Key::ClientPath => "Executable path",
        Key::GameDirectory => "Game directory",
        Key::NoGameDirectory => "Use the executable's default working directory",
        Key::ChooseGameDirectory => "Choose folder",
        Key::SelectedGameDirectory => "Game directory: {path}",
        Key::InvalidGameDirectory => "That path is not a directory: {path}",
        Key::GameDirectoryPickerFailed => "Could not open the folder picker: {error}",
        Key::WorkingDirectoryDetail => {
            "Used as the client process working directory when launching."
        }
        Key::Appearance => "Launcher appearance",
        Key::DarkAppearance => "Dark",
        Key::LightAppearance => "Light",
        Key::SettingsTitle => "Launcher settings",
        Key::SettingsDescription => {
            "Configure the launcher and save preferences for the King Client runtime."
        }
        Key::SettingsClientDetail => "The selected executable is launched directly.",
        Key::SettingsAppearanceDetail => "Changes the launcher theme immediately.",
        Key::RamTitle => "Memory allocation",
        Key::RamDescription => "Preferred maximum memory for the game process",
        Key::RamValue => "{value} GB",
        Key::RamRangeNote => "Choose between 2 and 32 GB.",
        Key::RamRuntimeNote => {
            "Saved locally; this preference takes effect when the game runtime reads the King Client settings."
        }
        Key::ModPageTitle => "Built-in PvP mods",
        Key::ModPageDescription => {
            "Choose the HUD preferences you want saved with this launcher profile."
        }
        Key::ModPreferencesNote => {
            "These preferences are saved locally. The game runtime must be connected before they affect gameplay."
        }
        Key::ModKeystrokes => "Keystrokes",
        Key::ModKeystrokesDetail => "Movement keys and mouse buttons",
        Key::ModCps => "CPS counter",
        Key::ModCpsDetail => "Clicks per second display",
        Key::ModArmor => "Armor HUD",
        Key::ModArmorDetail => "Equipped armor status",
        Key::ModPotions => "Potion HUD",
        Key::ModPotionsDetail => "Active status effects",
        Key::ModCrosshair => "Custom crosshair",
        Key::ModCrosshairDetail => "Save a preferred crosshair style",
        Key::ModFps => "FPS display",
        Key::ModFpsDetail => "Current frame-rate indicator",
        Key::ModCoordinates => "Coordinates",
        Key::ModCoordinatesDetail => "Local position display",
        Key::ModPing => "Ping display",
        Key::ModPingDetail => "Connection latency indicator",
        Key::ModSpeed => "Speed indicator",
        Key::ModSpeedDetail => "Local movement speed",
        Key::ModStopwatch => "Stopwatch",
        Key::ModStopwatchDetail => "In-game elapsed-time display",
        Key::ModCombo => "Combo counter",
        Key::ModComboDetail => "Track consecutive hits",
        Key::ModAttackIndicator => "Attack indicator",
        Key::ModAttackIndicatorDetail => "Vanilla attack cooldown indicator",
        Key::FeatureMods => "PvP modules",
        Key::FeatureModsDetail => "Configure your HUD preferences",
        Key::FeatureSettings => "Launcher settings",
        Key::FeatureSettingsDetail => "Tune memory, appearance, and paths",
        Key::FeaturePerformance => "Client performance",
        Key::FeaturePerformanceDetail => "Memory preference and launch directory",
        Key::LauncherOnlyNotice => {
            "This installer currently includes the launcher only. Client installation, accounts, updates, and server management are being rebuilt."
        }
        Key::SelectedPath => "Selected: {path}",
        Key::SelectExecutableFirst => "Choose a client executable before launching.",
        Key::InvalidExecutable => "That path is not a file: {path}",
        Key::PickerFailed => "Could not open the file picker: {error}",
        Key::SettingsSaveFailed => "Could not save launcher settings: {error}",
        Key::ClientStarted => "Client process started.",
        Key::LaunchFailed => "Could not start the client: {error}",
    }
}

pub fn trf(key: Key, arguments: &[(&str, &str)]) -> String {
    let mut result = tr(key).to_owned();
    for (name, value) in arguments {
        result = result.replace(&format!("{{{name}}}"), value);
    }
    result
}
