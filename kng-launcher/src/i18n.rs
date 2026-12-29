#[derive(Clone, Copy)]
pub enum Key {
    Brand,
    Play,
    Settings,
    HomeEyebrow,
    HomeTitle,
    HomeDescription,
    ClientExecutable,
    NoClientSelected,
    ChooseExecutable,
    LaunchClient,
    ClientPath,
    Appearance,
    DarkAppearance,
    LightAppearance,
    LauncherOnlyNotice,
    SettingsTitle,
    SettingsDescription,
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
        Key::Play => "Play",
        Key::Settings => "Settings",
        Key::HomeEyebrow => "THE NEXT MATCH STARTS HERE",
        Key::HomeTitle => "Your client, ready.",
        Key::HomeDescription => "Choose a locally installed King Client executable to launch it.",
        Key::ClientExecutable => "Client executable",
        Key::NoClientSelected => "No client executable selected",
        Key::ChooseExecutable => "Choose executable",
        Key::LaunchClient => "Launch client",
        Key::ClientPath => "Executable path",
        Key::Appearance => "Appearance",
        Key::DarkAppearance => "Dark",
        Key::LightAppearance => "Light",
        Key::LauncherOnlyNotice => {
            "This installer currently includes the launcher only. Client installation, accounts, updates, and server management are being rebuilt."
        }
        Key::SettingsTitle => "Launcher settings",
        Key::SettingsDescription => "Set the local client executable and launcher appearance.",
        Key::SelectedPath => "Selected: {path}",
        Key::SelectExecutableFirst => "Choose a client executable before launching.",
        Key::InvalidExecutable => "That path is not a file: {path}",
        Key::PickerFailed => "Could not open the file picker: {error}",
        Key::SettingsSaveFailed => "Could not save launcher settings: {error}",
        Key::ClientStarted => "Client started.",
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
