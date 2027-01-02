//! The options screens: OptionsScreen, Video Settings, Music & Sounds,
//! Controls, Key Binds, Mouse Settings, Chat Settings, Accessibility,
//! Language and Resource Packs, laid out like vanilla's HeaderAndFooter /
//! OptionsList screens and drawn with the shared widgets.
mod draw;
mod input;
mod opt;
mod pack_drop;
mod rows;
#[cfg(test)]
use opt::preset_from_slider;
pub use opt::{apply_preset, set_slider};
use opt::{drag_slider, graphics_api_tooltip};
use rows::{
    ListRows, MIN_KEY_GUI, Row, directional_audio_tooltip, narrate_widget, option_widget,
    tooltip_text,
};

use horizon_core::java_number::{float_to_string, format_fixed2};
use horizon_optifine::better_grass::Mode as BetterGrassMode;
use std::time::Instant;

pub use crate::settings::Opt;

/// `CommonLinks.SYMLINK_HELP`, shared by the world and pack symlink warnings.
pub const SYMLINK_HELP: &str = "https://aka.ms/MinecraftSymLinks";

#[path = "options_ui_widgets.rs"]
mod widgets;
use crate::{
    gamepad::{self, GlyphStyle},
    hdr_calibration::Picture,
    hud::{HudAtlas, HudBatch, rgba},
    keybinds::{self, CATEGORIES, KeyBinds},
    lang::{self, LanguageInfo},
    settings::{SOUND_SOURCES, Settings},
    settings_shell as shell,
    text::{self, Style, Text},
    ui,
};
pub(crate) use widgets::{button, inactive};

#[path = "options_ui_values.rs"]
mod values;
pub(crate) use values::{chat_delay_label, chat_px, generic, on_off, percent};

mod layout;
mod shell_pages;

use self::layout::OptionsLayout;
#[path = "options_ui_wheel.rs"]
mod wheel;
pub(crate) use wheel::slider_unsnapped;

fn tr(key: &str) -> Text {
    Text::translate(key, &[])
}

pub use crate::extras::HORIZON_EXTRAS;
fn horizon_extras() -> bool {
    HORIZON_EXTRAS.load(std::sync::atomic::Ordering::Relaxed)
}
/// `text` cut into lines of at most `width` characters, at spaces where it has them.
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let len = line.chars().count();
        if len > 0 && len + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        while line.chars().count() > width {
            let rest: String = line.chars().skip(width).collect();
            line = line.chars().take(width).collect();
            lines.push(std::mem::replace(&mut line, rest));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}
/// Setting `j` of the native mod in row `i` of Options > Mods.
fn mod_setting(s: &Settings, i: u16, j: u16) -> Option<&crate::mod_list::NativeSetting> {
    s.mods
        .installed
        .get(usize::from(i))?
        .native
        .as_ref()?
        .settings
        .get(usize::from(j))
}
/// A native mod's setting as its row says it: the label, then the value.
fn mod_setting_label(setting: &crate::mod_list::NativeSetting) -> Text {
    use crate::mod_list::NativeSettingValue as V;
    let value = match &setting.value {
        V::Toggle(on) => on_off(*on),
        V::Choice { options, index } => options
            .get(*index)
            .map_or_else(|| Text::literal(""), |o| tr(o)),
        V::Range { value, .. } => {
            let shown = format_fixed2(*value);
            Text::literal(shown.trim_end_matches('0').trim_end_matches('.'))
        }
        V::Color(rgb) => Text::literal(format!("#{rgb:06X}")).with_color(*rgb),
        // Their rows are fields under the label, not a button that says the value.
        V::Text { .. } | V::TextList { .. } => return tr(&setting.label),
    };
    Text::option_name_value(tr(&setting.label), value)
}
/// A music track's name as its row shows it: the file, without its folder
/// (`minecraft:music/game/calm1` -> `calm1`; the group names the situation).
fn track_name(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}
pub(crate) enum Kind {
    /// Slider position 0..1.
    Slider(f32),
    Cycle,
}
/// `PlayerModelPart` keys, in vanilla's bit order (`modelPart_*` in options.txt).
const MODEL_PART_KEYS: [&str; 7] = [
    "modelPart_cape",
    "modelPart_jacket",
    "modelPart_left_sleeve",
    "modelPart_right_sleeve",
    "modelPart_left_pants_leg",
    "modelPart_right_pants_leg",
    "modelPart_hat",
];
/// The Accessibility Settings page:
/// `AccessibilityOptionsScreen.options`, with the Controls link inserted separately.
pub(crate) const ACCESSIBILITY_OPTIONS: &[Opt] = &[
    Opt::Narrator,
    Opt::ShowSubtitles,
    Opt::HighContrast,
    Opt::MenuBlur,
    Opt::TextBackgroundOpacity,
    Opt::TextBackground,
    Opt::ChatOpacity,
    Opt::ChatLineSpacing,
    Opt::ChatDelay,
    Opt::NotificationDisplayTime,
    Opt::ViewBobbing,
    Opt::DistortionEffects,
    Opt::FovEffects,
    Opt::DarknessPulsing,
    Opt::DamageTilt,
    Opt::GlintSpeed,
    Opt::GlintStrength,
    Opt::HideLightningFlashes,
    Opt::MonochromeLogo,
    Opt::PanoramaSpeed,
    Opt::HideSplashTexts,
    Opt::AllowModScreenReplacement,
    Opt::NarratorHotkey,
    Opt::RotateWithMinecarts,
    Opt::HighContrastBlockOutlines,
];

/// `ControlsScreen.options`: the controls added by Java Edition 26.3, in
/// their vanilla order. The macOS-only Control-click switch is omitted on
/// other platforms just as `InputQuirks.EMULATE_RIGHT_CLICK_WITH_CTRL_KEY`
/// does in Java.
pub(crate) fn vanilla_control_options() -> Vec<Opt> {
    let mut options = vec![
        Opt::ToggleCrouch,
        Opt::ToggleSprint,
        Opt::ToggleAttack,
        Opt::ToggleUse,
        Opt::AutoJump,
        Opt::SprintWindow,
        Opt::QuitShortcuts,
    ];
    if cfg!(target_os = "macos") {
        options.push(Opt::CtrlClickEmulatesRightClick);
    }
    options.push(Opt::OperatorItemsTab);
    options
}

/// `MouseSettingsScreen.options` in Java Edition 26.3, in vanilla order.
pub(crate) const MOUSE_OPTIONS: &[Opt] = &[
    Opt::Sensitivity,
    Opt::WheelSensitivity,
    Opt::DiscreteScroll,
    Opt::InvertX,
    Opt::InvertY,
    Opt::AllowCursorChanges,
];

/// `selected_key` while a key a native mod registered waits (`selected_mod_key`).
const MOD_KEY: &str = "horizon.modKey";

/// The id of mod `i`'s registered key `k` in `mods.installed`, with the mod's id.
fn mod_mapping(s: &Settings, i: usize, k: usize) -> Option<(String, String)> {
    let m = s.mods.installed.get(i)?;
    let mapping = m.native.as_ref()?.mappings.get(k)?;
    Some((m.id.clone(), mapping.id.clone()))
}

fn key_conflicts(
    s: &Settings,
    owner: &str,
    id: &str,
    key: &str,
    modifiers: u32,
    context: crate::mod_list::KeyConflictContext,
    at_default: bool,
) -> Vec<String> {
    use crate::mod_list::{KeyConflictContext, bindings_conflict};
    let binding = (key, modifiers, context, at_default);
    let mut conflicts = Vec::new();
    for &(name, _, _) in keybinds::all_mappings() {
        if !(owner.is_empty() && name == id)
            && bindings_conflict(
                binding,
                (
                    s.keys.get(name),
                    0,
                    KeyConflictContext::Universal,
                    s.keys.is_default(name),
                ),
            )
        {
            conflicts.push(lang::get(name));
        }
    }
    for installed in &s.mods.installed {
        for mapping in installed.native.iter().flat_map(|page| &page.mappings) {
            if installed.id == owner && mapping.id == id {
                continue;
            }
            let (other_key, other_modifiers) = s.mods.binding(
                &installed.id,
                &mapping.id,
                (&mapping.key, mapping.modifiers),
            );
            if bindings_conflict(
                binding,
                (
                    &other_key,
                    other_modifiers,
                    mapping.context,
                    other_key == mapping.key && other_modifiers == mapping.modifiers,
                ),
            ) {
                conflicts.push(lang::get(&mapping.label));
            }
        }
    }
    conflicts
}

/// A native mod's title or key category on Controls: bold and underlined, centred on the row at `y`.
fn section_title(text: Text, y: f32, w: f32) -> Widget {
    Widget {
        x: 0.0,
        y: y + 7.0,
        w,
        h: 9.0,
        kind: WKind::Text {
            text: text.with_style(&Style {
                bold: Some(true),
                underlined: Some(true),
                ..Style::default()
            }),
            color: u32::MAX,
            centered: true,
        },
        list: false,
        row: 0,
    }
}

/// A registered key's binding as Controls shows it: its modifiers' key names, then its key's.
pub fn binding_text(key: &str, modifiers: u32) -> Text {
    let mut text = Text::empty();
    for (bit, name) in [
        (crate::mod_list::SHIFT, "key.keyboard.left.shift"),
        (crate::mod_list::CONTROL, "key.keyboard.left.control"),
        (crate::mod_list::ALT, "key.keyboard.left.alt"),
    ] {
        if modifiers & bit != 0 {
            text = text.append(keybinds::display_name(name)).append(" + ");
        }
    }
    text.append(keybinds::display_name(key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    Video,
    Sound,
    Controls,
    KeyBinds,
    Mouse,
    Chat,
    Accessibility,
    Language,
    Font,
    Packs,
    Mods,
    /// Browse mods: the registry's content mods, searched (`mod_browser`).
    ModBrowser,
    /// One registry project's page: `OptionsUi::mod_project`.
    ModProject,
    /// A native mod's settings page: its index in `mods.installed`.
    NativeMod(usize),
    /// A page a crate registered (`horizon_hooks::pages`): its index in `OptionsUi::pages`.
    Added(usize),
    /// Horizon's shader packs, either kind (`shader_pack_list`).
    ShaderPacks,
    /// The picked pack's options: the shader screen (`shader_ui`) at the pack's main screen.
    ShaderOptions,
    /// The selected resource packs' Polytone options (`pack_options_ui`), from the pack screen.
    PackOptions,
    /// Horizon's graphics settings (`graphics_ui`).
    Graphics,
    GraphicsAdvanced,
    GraphicsHdr,
    /// HDR calibration, full screen (`calibration`).
    HdrCalibration,
    /// Horizon's controller settings and button binds.
    Controller,
    PadBinds,
    /// The radial menu's pages (`radial_editor`), on the settings shell, and a page's name.
    ControllerRadial,
    ControllerRadialName,
    /// The list of every action for one of its slots.
    ControllerRadialPick,
    Extras,
    /// King Client Modules: Horizon-compatible modules in one searchable, categorized menu.
    KingModules,
    /// PvP & HUD (`pvp`): the extras a PvP player sets, on their own page.
    Pvp,
    /// CreditsAndAttributionScreen.
    Credits,
    /// Horizon Settings: every page Horizon adds, as a mod's settings
    /// screen hangs off vanilla's Options.
    Horizon,
    /// AI Agent: agent control on or off, whether an agent is connected, the connection details.
    Agent,
    /// SkinCustomizationScreen: the skin layers and Main Hand.
    Skin,
    /// OnlineOptionsScreen: server listing, Realms and friends notifications.
    Online,
    /// Splitscreen: the profile another player joins as (`split_profiles`).
    SplitProfiles,
    /// Splitscreen: the monitor map and draft window arrangement.
    SplitSetup,
    /// The built-in music tracks, by situation: play one, turn any off
    /// (vanilla's `minecraft:audio/background_music` pools).
    Music,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    None,
    Push(Page),
    Done,
    Cycle(Opt),
    Extra(crate::extras::Item),
    Key(&'static str),
    ResetKey(&'static str),
    ResetKeys,
    /// A native mod's key (mod, key) waits for a key; a button of its page.
    /// A key a native mod registered (mod, mapping) waits for a key, or is reset.
    ModKey(usize, usize),
    ResetModKey(usize, usize),
    /// Setting `.1` of native mod `.0`'s page clicked: a toggle, choice or colour steps on.
    NativeSetting(usize, usize),
    /// Entry `.2` of the text or text list setting `.1` of native mod `.0`: its text field.
    NativeField(usize, usize, usize),
    /// A text list's add button.
    NativeAdd(usize, usize),
    /// A text list's button that removes entry `.2`.
    NativeRemove(usize, usize, usize),
    /// Browse mods: the page of listing `.0` of `mod_browser`.
    ModProject(usize),
    /// The open project page's Install or Update.
    InstallMod,
    /// The open project page's page on the website.
    OpenModPage,
    /// Accessibility's "Accessibility Help" link
    /// (`AccessibilityOptionsScreen.addFooter`'s openLinkButton).
    AccessibilityHelp,
    /// Credits & Attribution's Credits button (WinScreen without the poem).
    Credits,
    CopyAgentDetails,
    /// AI Agent: start or stop the repro recording.
    ToggleRecording,
    /// AI Agent: write the repro bundle now.
    ExportRepro,
    /// The Music page: play this track of this event now.
    PlayMusicTrack(String, String),
    /// The Music page: turn this track off, or back on.
    MusicTrackOn(String, bool),
}
#[derive(Clone, Debug, PartialEq)]
enum WKind {
    Button {
        label: Text,
        active: bool,
        act: Act,
    },
    Slider {
        label: Text,
        value: f32,
        opt: Opt,
    },
    Text {
        text: Text,
        color: u32,
        centered: bool,
    },
    /// `OptionsList.HeaderEntry`'s `FocusableTextWidget` (also
    /// `KeyBindsList.CategoryEntry`): centred bold-underlined text in a
    /// focusable widget — Tab lands on it, and focused it fills black with
    /// a white border (`BackgroundFill.ON_FOCUS`, no border unfocused).
    Header {
        text: Text,
    },
    LanguageRow {
        label: Text,
        selected: bool,
        code: String,
    },
    /// A text field of a native mod's setting (`Act::NativeField`).
    Field {
        value: String,
        max_len: usize,
        act: Act,
        /// What the narrator calls it.
        message: String,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Widget {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    kind: WKind,
    /// Scrolls with the list (clipped to the list area).
    list: bool,
    /// The list row it sits in (`ContainerObjectSelectionList`'s entry).
    row: usize,
}

/// The keyboard-focused UI target on an options page.
#[derive(Clone, Debug, PartialEq)]
enum FocusId {
    Search,
    Slider(Opt),
    Cycle(Opt),
    Act(Act),
    Lang(String),
    Index(usize),
}

fn focus_id(i: usize, wd: &Widget) -> FocusId {
    match &wd.kind {
        WKind::Slider { opt, .. } => FocusId::Slider(*opt),
        WKind::Button {
            act: Act::Cycle(opt),
            ..
        } => FocusId::Cycle(*opt),
        WKind::Button { act, .. } if *act != Act::None => FocusId::Act(act.clone()),
        WKind::LanguageRow { code, .. } => FocusId::Lang(code.clone()),
        WKind::Field { act, .. } => FocusId::Act(act.clone()),
        _ => FocusId::Index(i),
    }
}

fn matches_focus(id: &FocusId, i: usize, wd: &Widget) -> bool {
    match (id, &wd.kind) {
        (FocusId::Slider(a), WKind::Slider { opt, .. }) => a == opt,
        (
            FocusId::Cycle(a),
            WKind::Button {
                act: Act::Cycle(opt),
                ..
            },
        ) => a == opt,
        (FocusId::Act(a), WKind::Button { act, .. } | WKind::Field { act, .. }) => a == act,
        (FocusId::Lang(a), WKind::LanguageRow { code, .. }) => a == code,
        (FocusId::Index(idx), _) => *idx == i,
        _ => false,
    }
}
/// What the game must do after an interaction.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Dropped resource packs accepted on the confirmation screen.
    ImportPacks(Vec<std::path::PathBuf>),
    /// The Pack Options page closed with changes: the player's choices of its entries, the
    /// ones that differ from their defaults (the others went back to theirs).
    PackOptions {
        entries: Vec<String>,
        chosen: std::collections::BTreeMap<String, horizon_polytone::pack::ConfigValue>,
    },
    /// An accepted button press or the release of a slider.
    ButtonClick,
    /// Horizon's own: download the Modrinth hit at this index of the pack
    /// screen's browser. The game owns the packs folder, not this screen.
    DownloadPack(usize),
    /// Close the options screens (back to the pause menu or title).
    Close,
    /// Settings changed: apply and save them.
    Changed,
    /// A player explicitly requested a local graphics benchmark action.
    GraphicsBenchmark(crate::graphics_ui::BenchmarkAction),
    /// The reduced-debug-info option rebuilt the debug entry list.
    DebugEntriesChanged,
    /// A slider is being dragged: apply settings live but defer saving.
    SliderDrag,
    /// A category volume slider (`SoundSource` index) moved to a new value,
    /// after its `SliderDrag` (the sound slider's `onValueUpdate`).
    Volume(usize, f32),
    /// The language changed (reload translations).
    Language(String),
    /// The pack selection changed (reload resources).
    Packs(Vec<String>),
    /// Create World's Data Packs screen closed with a new selection.
    DataPacks(Vec<String>),
    OpenPackFolder,
    /// Data Packs' Open Pack Folder: create the folder if needed and open it.
    OpenDataPackFolder(std::path::PathBuf),
    OpenModFolder,
    /// A link on the Mods screen (Homepage, Issues, a license): confirm and open it.
    OpenLink(String),
    /// A click on the Mods screen's mod id or version: copy it.
    CopyText(String),
    /// Browse mods opened: read the registry's index into `mod_browser`.
    BrowseMods,
    /// Install (or update) the registry's content mod with this id.
    InstallMod(String),
    /// Open a registry project's page on the website.
    OpenModPage(String),
    /// Accessibility's Help link: confirm and open
    /// `CommonLinks.ACCESSIBILITY_HELP` over the options screen.
    AccessibilityHelp,
    /// The Shader Packs page opened: list `shaderpacks/` into `shader_packs`.
    ListShaderPacks,
    /// A shader pack was picked or turned off: save and apply it.
    ShaderPack,
    OpenShaderPackFolder,
    /// The Shader Options page opened: read the picked pack's options into `shader_options`.
    OpenShaderOptions,
    /// The Shader Options page closed with changes: save them and load the pack again.
    ShaderOptions,
    /// The options of `shader_packs[.0]`, a Horizon pack, changed: save them (the pack reloads
    /// with them).
    NativePackOptions(usize),
    /// Native mod `.0`'s page opened: the game reads its settings' kept values again.
    NativeSettings(usize),
    /// Setting `.1` of native mod `.0`'s page changed (`settings.mods`): the game keeps it and
    /// tells the mod (`setting_changed`).
    NativeSetting(usize, usize),
    /// Roll the credits (`CreditsAndAttributionScreen.openCreditsScreen`).
    Credits,
    /// PvP & HUD's Edit HUD: open the HUD editor over the game.
    HudEditor,
    /// Copy how an agent connects (the AI Agent page).
    CopyAgentDetails,
    /// The AI Agent page's recording button: start or stop.
    ToggleRecording,
    /// The AI Agent page's export button.
    ExportRepro,
    /// The narrator option changed (after its `Changed`): the option's
    /// `onValueUpdate`, `GameNarrator.updateNarratorStatus`.
    Narrator,
    /// The Music page opened: fill `music_groups` from the sound registry
    /// (the game owns it).
    ListMusicTracks,
    /// A Music page row: play this track of this event now.
    PlayMusicTrack(String, String),
}
/// A row of the Music page: the track, and the pool it is played from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicTrack {
    /// The music event the track belongs to (`minecraft:music.game`).
    pub event: String,
    /// The sound id (`minecraft:music/game/calm1`).
    pub id: String,
}
/// One group of rows on the Music page: a situation, or a dimension's biomes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicGroup {
    /// The lang key of the heading the page shows (`horizon.pages.music.overworld`).
    pub label: String,
    /// The rows, in `sounds.json` order.
    pub tracks: Vec<MusicTrack>,
}
/// The held modifier that makes a text field's key a shortcut, in GLFW's bits
/// (`InputQuirks.EDIT_SHORTCUT_KEY_MODIFIER`): Command on macOS, else Ctrl.
const EDIT_MODIFIER: u32 = if cfg!(target_os = "macos") {
    8
} else {
    crate::mod_list::CONTROL
};
pub struct OptionsUi {
    frame_draw: Option<draw::FrameDraw>,
    pub stack: Vec<Page>,
    scroll: f32,
    pub(crate) dragging: Option<Opt>,
    /// Shift is held during the click (it resets a shader pack option to its default).
    pub shift: bool,
    /// The window's modifier keys (GLFW bits) when a key or button is bound: a mod's key keeps them.
    pub modifiers: u32,
    /// The pressed slider's own position (`AbstractSliderButton.value`) and
    /// when it last moved: the handle follows the pointer while the option
    /// keeps its stepped value, then snaps to it (`resetValue`).
    slider_value: Option<(Opt, f32, Instant)>,
    /// A touch press is driving: pressing a slider grabs it without the
    /// value jumping to the finger, and dragging adjusts by the finger's
    /// travel from the grab point (menu touch, parts 9a/11b).
    pub touch_relative_drag: bool,
    /// The grabbed slider and how far the finger sat from its value, in
    /// slider units, when the touch press landed.
    touch_slider_grab: Option<(Opt, f32)>,
    /// The pointer's last y while a scrollbar is held.
    pub(crate) scrollbar_drag_y: Option<f32>,
    /// Key Binds: the mapping waiting for a key (`MOD_KEY` for a registered mod key).
    pub selected_key: Option<&'static str>,
    /// The registered key waiting: (mod, mapping) in `mods.installed`.
    selected_mod_key: Option<(usize, usize)>,
    selected_page_key: Option<(usize, usize)>,
    pending_mod_key: Option<winit::keyboard::KeyCode>,
    /// Bindings: the action waiting for a pad button.
    pub selected_pad_action: Option<&'static str>,
    /// The glyphs menus show (`Glyphs::of`: the setting, else the pad's family, and a Nintendo
    /// pad's letters when it goes by them). The game sets it each frame.
    pub pad_glyphs: crate::pad_glyph::Glyphs,
    /// The pad's focus drives the page: its hidden pointer sits mid-widget, so a tooltip goes
    /// under the widget instead of beside the pointer.
    pub pad_driving: bool,
    pub languages: Vec<LanguageInfo>,
    language_choice: Option<String>,
    language_search: ui::EditBox,
    pub(crate) settings_search: ui::EditBox,
    /// The box of the mod text field last focused, by (mod, setting, entry).
    native_box: Option<((usize, usize, usize), ui::EditBox)>,
    /// That box holds typed text the setting doesn't have yet.
    native_typed: bool,
    /// The button is held since a press on a mod's field: moving the pointer selects.
    native_drag: bool,
    /// Browse mods: the registry's projects, filled by the game.
    pub mod_browser: crate::mod_browser::ModBrowser,
    /// The project whose page is open (`Page::ModProject`).
    pub mod_project: String,
    /// The line about mods that wait for a restart to switch, for Browse mods' message.
    pub mods_note: Option<String>,
    /// The Mods screen (`Page::Mods`), made when the page opens.
    pub mods_screen: Option<crate::mods_screen::ModsScreen>,
    /// Horizon's `packBrowser` extra: the pack screen's Add button.
    pub pack_browser: bool,
    /// Packs: the packs found and the selection the screen opens with.
    pub pack_infos: Vec<crate::pack_screen::PackInfo>,
    pub pack_selection: Vec<String>,
    /// The open pack screen, made at its first frame.
    pub pack_screen: Option<crate::pack_screen::PackScreen>,
    /// The Packs page is Create World's Data Packs screen on this folder.
    data_pack_dir: Option<std::path::PathBuf>,
    /// The game's resources, for the built-in data pack's icon.
    data_pack_resources: std::path::PathBuf,
    /// Additional repository entries retained while the folder watcher refreshes.
    additional_data_pack_infos: Vec<crate::pack_screen::PackInfo>,
    /// The folder's entries when its packs were listed, and when they were
    /// last compared with it.
    data_pack_stamp: (Vec<(String, Option<std::time::SystemTime>)>, Instant),
    /// A reload failure, dismissed before returning to the current page.
    pub resource_error: Option<String>,
    /// The title over `resource_error`, when it is not `resourcePack.load_fail`
    /// (a pack drop's alert, `pack_drop::show_drop_outcome`).
    resource_error_title: Option<Text>,
    /// When the pack screen's search box took the focus (its cursor blink).
    pack_focus: Instant,
    /// The selection carried over from a pack screen made again over a changed pack list
    /// (`update_pack_infos`) differs from the settings'.
    pack_reselected: bool,
    pub in_world: bool,
    /// AccessibilityOptionsScreen: the loaded world's experimental feature.
    pub minecart_improvements: bool,
    /// Scroll the selected language into the middle on the next layout.
    center_language: bool,
    /// The output of the renderer the options are drawn for, as of the last draw. It lives
    /// here, not on the graphics screen, which opening resets: `shell_mut` hands it over.
    output: crate::gfx::EffectiveOutput,
    graphics: shell::Shell<crate::graphics_ui::GraphicsScreen>,
    /// Controller Settings, on the settings shell.
    controller: shell::Shell<crate::controller_ui::ControllerScreen>,
    /// Horizon Extras, on the settings shell.
    pub(crate) extras: shell::Shell<crate::extras_ui::ExtrasScreen>,
    pub(crate) pvp: shell::Shell<crate::pvp_ui::PvpScreen>,
    /// A registered page of its own, on the settings shell.
    pub(crate) added: shell::Shell<crate::extras_ui::AddedScreen>,
    /// The radial menu's pages, on the settings shell.
    radial: shell::Shell<crate::radial_editor::RadialScreen>,
    /// The list of actions for one of the radial menu's slots.
    radial_pick: shell::Shell<crate::radial_editor::PickScreen>,
    /// Shaders: the shader packs and the picked one's options, on the settings shell.
    shader: shell::Shell<crate::shader_ui::ShaderScreen>,
    /// Pack Options, on the settings shell, and the packs' Polytone config entries by pack id
    /// (the game fills them beside `pack_infos`).
    pack_options: shell::Shell<crate::pack_options_ui::PackOptionsScreen>,
    pub pack_configs: std::collections::BTreeMap<String, horizon_polytone::pack::Configs>,
    pub split_profiles: crate::split_profiles::SplitProfiles,
    /// HDR calibration while its page is open.
    pub calibration: Option<crate::hdr_calibration::Calibration>,
    /// The window as calibration found it before making it fullscreen (the game keeps it).
    pub calibration_window: Option<crate::hdr_calibration::WindowState>,
    pub split_setup: crate::split_ui::SplitUi,
    /// The AI Agent page's status lines (set by the game while it shows).
    pub agent_status: Vec<String>,
    /// A repro recording is running: the AI Agent page's button says stop.
    pub agent_recording: bool,
    /// The Music page's groups (set by the game when it opens the page).
    pub music_groups: Vec<MusicGroup>,
    /// Keyboard focus: the interactive target currently focused.
    focus: Option<FocusId>,
    /// The focus came from keyboard or pad navigation, so the mouse wheel steps it
    /// from anywhere (`wheel`). A click focuses its widget too, for the highlight,
    /// but vanilla's wheel ignores that: only the hovered widget then reacts.
    focus_from_keyboard: bool,
    /// The shared keyboard/pad focus, which hides behind the pointer.
    pub nav_focus: Option<[f32; 4]>,
    /// `Minecraft.getLastInputType().isMouse()`.
    pub mouse_input: bool,
    /// Whether a focused slider is in value-editing mode (`AbstractSliderButton.canChangeValue`).
    pub(crate) can_change_value: bool,
    /// The current GUI size (w, h).
    pub size: (f32, f32),
    /// The current window framebuffer dimensions [w, h].
    pub framebuffer: [i32; 2],
    /// Splitscreen: another player's options. Language and resource packs are the whole
    /// process's (every player's text and textures), so they're P1's to change.
    pub split_guest: bool,
    /// Splitscreen: the first player's sound device, the one a guest's row shows.
    split_output: String,
    split_directional: bool,
    /// The list's rows as last laid out: each row's top and bottom (GUI
    /// pixels), for the narration's row under the mouse.
    row_bands: Vec<[f32; 2]>,
    /// The page layout's revision: every change to an input the layout reads
    /// (the page, the scroll, the search text, a setting's shown value) bumps
    /// it, so the layout is made again once and not on every draw or click.
    rev: u64,
    /// The page's layout at `layout_key`: shared by the drawing, the hit
    /// tests and the scroll, so all three read the same rectangles.
    layout_cache: Option<((f32, f32, u64, u32), std::sync::Arc<OptionsLayout>)>,
    /// How many layouts were made (the caching test).
    #[cfg(test)]
    layouts_built: u32,
}

impl Default for OptionsUi {
    fn default() -> Self {
        let mut search = ui::EditBox::new(0.0, 0.0, 200.0, 15.0);
        search.max_length = 32;
        let mut settings_search = ui::EditBox::new(0.0, 0.0, 200.0, 15.0);
        settings_search.focused = false;
        Self {
            frame_draw: None,
            stack: vec![Page::Main],
            scroll: 0.0,
            dragging: None,
            shift: false,
            modifiers: 0,
            slider_value: None,
            touch_relative_drag: false,
            touch_slider_grab: None,
            scrollbar_drag_y: None,
            selected_key: None,
            selected_mod_key: None,
            selected_page_key: None,
            pending_mod_key: None,
            selected_pad_action: None,
            pad_glyphs: crate::pad_glyph::Glyphs::default(),
            pad_driving: false,
            languages: Vec::new(),
            language_choice: None,
            language_search: search,
            settings_search,
            native_box: None,
            native_typed: false,
            native_drag: false,
            mod_browser: Default::default(),
            mod_project: String::new(),
            mods_note: None,
            mods_screen: None,
            pack_browser: false,
            pack_infos: Vec::new(),
            pack_selection: Vec::new(),
            pack_screen: None,
            data_pack_dir: None,
            data_pack_resources: Default::default(),
            additional_data_pack_infos: Vec::new(),
            data_pack_stamp: (Vec::new(), Instant::now()),
            resource_error: None,
            resource_error_title: None,
            pack_focus: Instant::now(),
            pack_reselected: false,
            in_world: false,
            minecart_improvements: false,
            center_language: false,
            output: crate::gfx::EffectiveOutput::NONE,
            graphics: Default::default(),
            controller: Default::default(),
            extras: Default::default(),
            pvp: Default::default(),
            added: Default::default(),
            radial: Default::default(),
            radial_pick: Default::default(),
            shader: Default::default(),
            pack_options: Default::default(),
            pack_configs: Default::default(),
            split_profiles: Default::default(),
            calibration: None,
            calibration_window: None,
            split_setup: Default::default(),
            agent_status: Vec::new(),
            agent_recording: false,
            music_groups: Vec::new(),
            focus: None,
            focus_from_keyboard: false,
            nav_focus: None,
            mouse_input: false,
            can_change_value: false,
            size: (427.0, 240.0),
            framebuffer: [1280, 720],
            split_guest: false,
            split_output: String::new(),
            split_directional: false,
            row_bands: Vec::new(),
            rev: 0,
            layout_cache: None,
            #[cfg(test)]
            layouts_built: 0,
        }
    }
}

impl OptionsUi {
    /// No widget keeps the highlight a click gave it; a focus the keyboard
    /// moved stays.
    pub fn clear_click_focus(&mut self) {
        if !self.focus_from_keyboard {
            self.focus = None;
        }
        if let Some(shell) = self.shell_mut() {
            shell.blur_search();
        }
    }
    /// A switch of `horizon-extras.txt` as the Extras page draws it: "Caption: On".
    fn extra_button(&self, s: &Settings, item: crate::extras::Item) -> Widget {
        let label = Text::option_name_value(
            Text::literal(item.caption_text()),
            Text::literal(item.value(&s.extras)),
        );
        button(0.0, 0.0, 150.0, label, Act::Extra(item))
    }
    fn settings_search_active(&self) -> bool {
        self.settings_search.focused
            && matches!(
                self.page(),
                Page::Video | Page::Controls | Page::KeyBinds | Page::ModBrowser
            )
    }
    pub fn page(&self) -> Page {
        *self.stack.last().unwrap_or(&Page::Main)
    }
    /// Whether the screen's focus is a search box that takes the keys (an
    /// `EditBox` that `canConsumeInput`): the language list's, the settings
    /// search, or the pack screen's.
    pub fn typing(&self) -> bool {
        self.resource_error.is_none()
            && match self.page() {
                Page::Language => true,
                Page::Packs => self
                    .pack_screen
                    .as_ref()
                    .is_some_and(|p| p.search_focused()),
                Page::Mods => self
                    .mods_screen
                    .as_ref()
                    .is_some_and(|p| p.search_focused()),
                Page::ControllerRadialName => self.radial_name_typing(),
                Page::NativeMod(_) => self.focused_field().is_some(),
                _ => match self.shell() {
                    Some(shell) => shell.typing(),
                    None => self.settings_search_active(),
                },
            }
    }
    /// The mod text field with the focus, by (mod, setting, entry).
    fn focused_field(&self) -> Option<(usize, usize, usize)> {
        match (self.page(), &self.focus) {
            (Page::NativeMod(_), Some(FocusId::Act(Act::NativeField(i, j, k)))) => {
                Some((*i, *j, *k))
            }
            _ => None,
        }
    }
    /// The box of the focused mod text field.
    fn focused_box(&mut self) -> Option<&mut ui::EditBox> {
        let at = self.focused_field()?;
        self.native_box
            .as_mut()
            .filter(|(key, _)| *key == at)
            .map(|(_, edit)| edit)
    }
    /// Makes the focused field's box, or makes it again when the setting changed elsewhere.
    fn sync_field(&mut self, s: &Settings) {
        use crate::mod_list::NativeSettingValue as V;
        let Some(at @ (i, j, k)) = self.focused_field() else {
            self.native_box = None;
            return;
        };
        let setting = u16::try_from(i)
            .ok()
            .zip(u16::try_from(j).ok())
            .and_then(|(i, j)| mod_setting(s, i, j));
        let found = match setting.map(|m| &m.value) {
            Some(V::Text { value, max_len }) => Some((value, *max_len)),
            Some(V::TextList {
                values, max_len, ..
            }) => values.get(k).map(|value| (value, *max_len)),
            _ => None,
        };
        let Some((value, max_len)) = found else {
            self.native_box = None;
            return;
        };
        if self
            .native_box
            .as_ref()
            .is_none_or(|(key, edit)| *key != at || edit.value != *value)
        {
            let mut edit = ui::EditBox::new(0.0, 0.0, 150.0, 20.0);
            edit.max_length = max_len;
            // Set whole: typing's character filter would drop what the setting keeps.
            edit.value.clone_from(value);
            edit.move_cursor_to_end(false);
            edit.focused = true;
            self.native_box = Some((at, edit));
        }
    }
    /// Puts text typed into a mod's field or a settings page's (`type_text`, `shortcut`, a key)
    /// into its setting, answering with the event that has the game keep it.
    pub fn take_typed(&mut self, s: &mut Settings) -> Vec<Event> {
        use crate::mod_list::NativeSettingValue as V;
        if let Some(shell) = self.shell_mut() {
            let outputs = shell.take_typed(s);
            return self.shell_events(s, outputs);
        }
        if !std::mem::take(&mut self.native_typed) {
            return Vec::new();
        }
        let Some(((i, j, k), edit)) = &self.native_box else {
            return Vec::new();
        };
        let (i, j, k, typed) = (*i, *j, *k, edit.value.clone());
        let Some(setting) = s
            .mods
            .installed
            .get_mut(i)
            .and_then(|m| m.native.as_mut())
            .and_then(|page| page.settings.get_mut(j))
        else {
            return Vec::new();
        };
        let value = match &mut setting.value {
            V::Text { value, .. } => value,
            V::TextList { values, .. } => match values.get_mut(k) {
                Some(value) => value,
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        if *value == typed {
            return Vec::new();
        }
        *value = typed;
        self.relayout();
        vec![Event::NativeSetting(i, j)]
    }
    /// A text list's add or remove button. Adding focuses the new, empty entry.
    fn change_list(&mut self, s: &mut Settings, act: &Act) -> Vec<Event> {
        let (Act::NativeAdd(i, j) | Act::NativeRemove(i, j, _)) = *act else {
            return Vec::new();
        };
        let Some(crate::mod_list::NativeSettingValue::TextList { values, most, .. }) = s
            .mods
            .installed
            .get_mut(i)
            .and_then(|m| m.native.as_mut())
            .and_then(|page| page.settings.get_mut(j))
            .map(|setting| &mut setting.value)
        else {
            return Vec::new();
        };
        self.native_box = None;
        match *act {
            Act::NativeRemove(_, _, k) if k < values.len() => {
                values.remove(k);
                self.focus = None;
            }
            Act::NativeAdd(..) if values.len() < *most => {
                values.push(String::new());
                self.focus = Some(FocusId::Act(Act::NativeField(i, j, values.len() - 1)));
                self.sync_field(s);
            }
            _ => return Vec::new(),
        }
        vec![Event::NativeSetting(i, j)]
    }
    /// Jump straight to a page (control socket / tests).
    pub fn show(&mut self, page: Page) {
        if page != Page::Main {
            self.push(page);
        }
    }
    pub fn open(&mut self, in_world: bool) {
        self.open_at(in_world, Page::Main);
    }
    /// Create World's Data Packs (`openDataPackSelectionScreen`): the Packs
    /// page on the new world's pack folder `dir`, `selected` chosen;
    /// `resources` holds the built-in pack's icon.
    pub fn open_data_packs(
        &mut self,
        dir: std::path::PathBuf,
        selected: Vec<String>,
        resources: std::path::PathBuf,
        additional: Vec<crate::pack_screen::PackInfo>,
    ) {
        self.open_at(false, Page::Packs);
        self.pack_infos = crate::datapack::screen_packs(&dir, &resources);
        self.pack_infos.extend(additional.iter().cloned());
        self.additional_data_pack_infos = additional;
        self.data_pack_resources = resources;
        self.pack_selection = selected;
        self.data_pack_stamp = (crate::datapack::folder_stamp(&dir), Instant::now());
        self.data_pack_dir = Some(dir);
    }
    /// `PackSelectionScreen.tick`'s watcher: once a second, the Data Packs
    /// folder's packs are listed again if it changed, the selection kept
    /// (the search text and scroll start over).
    fn watch_data_packs(&mut self, atlas: &HudAtlas, size: (f32, f32)) {
        let Some(dir) = &self.data_pack_dir else {
            return;
        };
        if self.data_pack_stamp.1.elapsed().as_secs() < 1 {
            return;
        }
        let stamp = crate::datapack::folder_stamp(dir);
        let changed = stamp != self.data_pack_stamp.0;
        self.data_pack_stamp = (stamp, Instant::now());
        if !changed {
            return;
        }
        self.pack_infos = crate::datapack::screen_packs(dir, &self.data_pack_resources);
        self.pack_infos
            .extend(self.additional_data_pack_infos.iter().cloned());
        if let Some(p) = self.pack_screen.take() {
            self.pack_selection = p.commit();
            self.packs(atlas, size).changed = p.changed;
        }
    }
    /// Steps a slider option forward or backward, derived from its own slider definition.
    pub fn step_slider_option(
        &mut self,
        s: &mut Settings,
        opt: Opt,
        forward: bool,
        width: f32,
    ) -> Vec<Event> {
        let volume = |s: &Settings| match opt {
            Opt::Volume(0) => Some(s.master_volume),
            Opt::Volume(i) => Some(s.volumes[i]),
            _ => None,
        };
        let before_vol = volume(s);
        opt.step_slider(s, forward, width);
        self.slider_value = None;
        let mut events = vec![Event::Changed, Event::SliderDrag];
        if let Opt::ModSetting(i, j) = opt {
            events.push(Event::NativeSetting(usize::from(i), usize::from(j)));
        }
        if let (Opt::Volume(source), Some(after)) = (opt, volume(s))
            && before_vol != Some(after)
        {
            events.push(Event::Volume(source, after));
        }
        events
    }
    /// Open a page whose Done/Escape returns directly to the calling screen.
    pub fn open_at(&mut self, in_world: bool, page: Page) {
        self.discard_draw();
        self.stack.clear();
        self.data_pack_dir = None;
        self.push(page);
        self.in_world = in_world;
        self.selected_key = None;
        self.selected_mod_key = None;
        self.pending_mod_key = None;
    }
    fn clear_widget_focus(&mut self) {
        self.focus = None;
        self.focus_from_keyboard = false;
        self.can_change_value = false;
    }
    fn push(&mut self, page: Page) {
        self.relayout();
        self.stack.push(page);
        self.scroll = 0.0;
        self.scrollbar_drag_y = None;
        self.clear_widget_focus();
        if matches!(
            page,
            Page::Video | Page::Controls | Page::KeyBinds | Page::ModBrowser
        ) {
            self.settings_search.set_value("");
            self.settings_search.focused = false;
        }
        if page == Page::Language {
            self.language_choice = None;
            self.language_search.set_value("");
            self.center_language = true;
        }
        if page == Page::Packs {
            self.pack_screen = None;
        }
        if page == Page::Mods {
            self.mods_screen = None;
        }
        if let Some(shell) = self.shell_mut() {
            shell.open();
        }
        if let Some(at) = Self::shader_page(page) {
            self.shader.show(at);
        }
        if let Some(at) = Self::graphics_page(page) {
            self.graphics.show(at);
        }
        if let Some(at) = Self::controller_page(page) {
            self.controller.show(at);
        }
        if page == Page::SplitSetup {
            self.split_setup.reset();
        }
        if page == Page::SplitProfiles {
            self.split_profiles.reset();
        }
    }
    /// Picks a shader pack (empty for none) through the Shader Packs screen's path: saves any
    /// unsaved options of the outgoing pack, updates `s.horizon.shader_pack`, and returns the
    /// events the screen emits.
    pub fn pick_shader_pack(&mut self, s: &mut Settings, key: String) -> Vec<Event> {
        self.shader.screen.pick_pack(s, key)
    }
    /// A controller's or the keyboard's focus landed on `rect`: a row of a shell screen's list
    /// that is partly hidden scrolls all into view. How far it moved down, when it moved.
    pub fn reveal(&mut self, s: &Settings, size: (f32, f32), rect: [f32; 4]) -> Option<f32> {
        self.shell_mut()?.reveal(s, size, rect)
    }
    pub fn set_graphics_benchmark(
        &mut self,
        view: Option<std::sync::Arc<crate::graphics_ui::BenchmarkView>>,
    ) {
        if horizon_extras() {
            self.graphics.screen.benchmark = view;
        }
    }
    /// Whether a video settings screen is open, Horizon's or vanilla's: the fullscreen mode
    /// waits for it to close, and Ctrl with the wheel steps the GUI scale.
    pub fn video_open(&self) -> bool {
        self.page() == Page::Video || Self::graphics_page(self.page()).is_some()
    }
    /// Where the graphics screen opens for `page`, if it is one of its pages.
    fn graphics_page(page: Page) -> Option<crate::graphics_ui::Page> {
        match page {
            Page::Graphics => Some(crate::graphics_ui::Page::General),
            Page::GraphicsAdvanced => Some(crate::graphics_ui::Page::Advanced),
            Page::GraphicsHdr => Some(crate::graphics_ui::Page::Hdr),
            _ => None,
        }
    }
    fn title(page: Page) -> &'static str {
        match page {
            Page::Main => "options.title",
            Page::Video => "options.videoTitle",
            Page::Sound => "options.sounds.title",
            Page::Skin => "options.skinCustomisation.title",
            Page::Online => "options.online.title",
            Page::Controls => "controls.title",
            Page::KeyBinds => "controls.keybinds.title",
            Page::Mouse => "options.mouse_settings.title",
            Page::Chat => "options.chat.title",
            Page::Accessibility => "options.accessibility.title",
            Page::Language => "options.language.title",
            Page::Font => "options.font.title",
            Page::Packs => "resourcePack.title",
            Page::Mods => "horizon.pages.mods",
            Page::ModBrowser => "horizon.mods.browse.title",
            Page::ModProject => "horizon.mods.browse.project",
            Page::NativeMod(_) => "Mod Settings",
            Page::Added(i) => pages::title(i),
            Page::ShaderPacks => "horizon.pages.shader_packs",
            Page::ShaderOptions => "horizon.pages.shader_options",
            Page::PackOptions => "horizon.pack.options.title",
            Page::Graphics | Page::GraphicsAdvanced | Page::GraphicsHdr | Page::HdrCalibration => {
                "options.videoTitle"
            }
            Page::Controller | Page::PadBinds => "horizon.pages.controller",
            Page::ControllerRadial => "horizon.pages.controller_radial",
            Page::ControllerRadialName => "horizon.radial.name_title",
            Page::ControllerRadialPick => "horizon.radial.pick_title",
            Page::Extras => "horizon.pages.extras",
            Page::KingModules => "king.modules.title",
            Page::Pvp => "horizon.pages.pvp",
            Page::Credits => "credits_and_attribution.screen.title",
            Page::Horizon => "horizon.pages.settings",
            Page::Agent => "horizon.pages.agent",
            Page::SplitProfiles => "horizon.pages.split_profiles",
            Page::SplitSetup => "horizon.pages.split_setup",
            Page::Music => "horizon.pages.music",
        }
    }
    fn scrollbar_x(&self, width: f32) -> f32 {
        (width / 2.0).floor()
            + match self.page() {
                Page::KeyBinds => 178.0,
                Page::Language => 118.0,
                _ => 163.0,
            }
    }
    fn clamp_scroll(&mut self, top: f32, bottom: f32, content: f32) {
        let max = (content - (bottom - top)).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max);
    }
    fn mods_page(&mut self, s: &Settings, size: (f32, f32)) -> &mut crate::mods_screen::ModsScreen {
        let (w, h) = (size.0 as i32, size.1 as i32);
        let in_world = self.in_world;
        let screen = self.mods_screen.get_or_insert_with(|| {
            let mut screen = crate::mods_screen::ModsScreen::new(w, h, in_world, &s.mods);
            let vanilla = self.pack_infos.iter().find(|p| p.id == "vanilla");
            screen.set_icon("minecraft", vanilla.and_then(|p| p.icon.clone()));
            let horizon = crate::window::icon_png().and_then(crate::pack_screen::load_icon);
            screen.set_icon("horizon", horizon);
            screen
        });
        if screen.width != w || screen.height != h {
            screen.resize(w, h);
        }
        screen
    }
    /// The pack screen at this GUI size, made on first use.
    fn packs(&mut self, atlas: &HudAtlas, size: (f32, f32)) -> &mut crate::pack_screen::PackScreen {
        let m = crate::screen_draw::Measure(&atlas.font);
        let (w, h) = (size.0 as i32, size.1 as i32);
        match &mut self.pack_screen {
            Some(p) => {
                if p.width != w || p.height != h {
                    p.resize(&m, w, h);
                }
            }
            None => {
                self.pack_focus = Instant::now();
                let title = if self.data_pack_dir.is_some() {
                    "dataPack.title"
                } else {
                    "resourcePack.title"
                };
                let mut screen = crate::pack_screen::PackScreen::new(
                    &m,
                    crate::text::Text::translate(title, &[]),
                    w,
                    h,
                    self.in_world,
                    self.pack_infos.clone(),
                    &self.pack_selection,
                );
                screen.browsing_allowed = self.pack_browser && crate::pack_browser::available();
                screen.changed = std::mem::take(&mut self.pack_reselected);
                self.pack_screen = Some(screen);
            }
        }
        // The cards of packs with Polytone options carry their button (data packs have none).
        let with_options = if self.data_pack_dir.is_none() {
            self.pack_configs
                .iter()
                .filter(|(_, c)| !c.entries().is_empty())
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            Default::default()
        };
        let screen = self.pack_screen.as_mut().expect("made above");
        screen.with_options = with_options;
        screen
    }
    /// Escape or Done: leave the current page, applying page results.
    /// After an input on HDR calibration: Save keeps what it landed on, Cancel what was
    /// set before; both go back to the graphics screen's HDR page.
    fn calibration_outcome(
        &mut self,
        s: &mut Settings,
        outcome: crate::hdr_calibration::Outcome,
    ) -> Vec<Event> {
        use crate::hdr_calibration::Outcome;
        match outcome {
            Outcome::Nothing | Outcome::Changed => Vec::new(),
            Outcome::Click => vec![Event::ButtonClick],
            Outcome::Save | Outcome::Cancel => {
                if let Some(c) = self.calibration.take()
                    && outcome == Outcome::Save
                {
                    c.save(s);
                }
                let mut events = vec![Event::ButtonClick];
                events.extend(self.back(s));
                events
            }
        }
    }
    /// HDR calibration's test picture, while its page is open, in a GUI of `size`.
    pub fn calibration_picture(&self, atlas: &HudAtlas, size: (f32, f32)) -> Option<Picture> {
        self.calibration
            .as_ref()
            .filter(|_| self.page() == Page::HdrCalibration)
            .map(|c| c.picture(&atlas.font, size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extras_ui::ExtraRow;
    use crate::gfx::EffectiveOutput;

    /// A renderer whose destination offers nothing and whose display reports nothing.
    const NONE: EffectiveOutput = EffectiveOutput::NONE;

    #[test]
    fn pack_options_leave_with_a_change_and_with_nothing_after_its_undo() {
        use crate::settings_shell::Screen as _;
        let mut s = Settings::default();
        let atlas = HudAtlas::build(&crate::resource_source::ResourceSource::directory(
            std::path::PathBuf::from("/nonexistent/horizon-test-assets"),
        ));
        let atlas = atlas.unwrap();
        let mut ui = OptionsUi::default();
        let mut configs = horizon_polytone::pack::Configs::default();
        let birds = serde_json::json!({"default_value": true});
        configs.add_entry("p:birds".into(), &birds);
        ui.pack_configs.insert("pack".into(), configs);
        for undone in [false, true] {
            ui.open_pack_options("pack");
            assert!(ui.shell().is_some(), "Pack Options is on the shell");
            let birds = crate::pack_options_ui::Item::Entry(0);
            ui.pack_options.screen.press(&mut s, birds, false);
            if undone {
                let before = s.clone();
                ui.pack_options.screen.undo(&mut s, &before);
            }
            let events = ui.key(&mut s, &atlas, winit::keyboard::KeyCode::Escape, None);
            let sent = events
                .iter()
                .any(|e| matches!(e, Event::PackOptions { .. }));
            assert_eq!(sent, !undone, "undone: {undone}");
        }
    }

    /// The window allows the input method only while `typing` says a search
    /// box has the focus (`Game::text_field_focused`), so a page without one
    /// must not claim the keys: the movement and menu keys keep working there.
    #[test]
    fn only_a_focused_search_box_takes_text() {
        let mut ui = OptionsUi::default();
        assert!(!ui.typing(), "the main page has no text box");
        ui.show(Page::Language);
        assert!(ui.typing(), "the language list's search takes the keys");
        ui.show(Page::Video);
        assert!(!ui.typing(), "the settings search is not focused");
        ui.settings_search.focused = true;
        assert!(ui.typing(), "the settings search, once focused, does");
        ui.settings_search.focused = false;
        ui.show(Page::Packs);
        assert!(!ui.typing(), "the pack screen's search is not open yet");
    }

    /// The page layout is made once per size and revision, not per frame,
    /// draw, hit test or scroll that changed nothing it reads.
    #[test]
    fn the_page_layout_is_built_once_per_size_and_revision() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        let size = (427.0, 240.0);
        let first = ui.built_layout(&s, size.0, size.1);
        assert_eq!(ui.layouts_built, 1);
        // Frames and hit tests read the built one.
        for _ in 0..3 {
            assert!(std::sync::Arc::ptr_eq(
                &first,
                &ui.built_layout(&s, size.0, size.1)
            ));
        }
        assert_eq!(ui.layouts_built, 1);
        // A click on empty space changed nothing the layout reads.
        let events = ui.click(&mut s, &atlas(), 2.0, 2.0, size, [854, 480], false, false);
        assert!(events.is_empty());
        assert_eq!(ui.layouts_built, 1);
        // A scroll is a revision: one rebuild, then quiet again.
        ui.scroll(&s, size, 1.0);
        ui.built_layout(&s, size.0, size.1);
        assert_eq!(ui.layouts_built, 2);
        ui.built_layout(&s, size.0, size.1);
        assert_eq!(ui.layouts_built, 2);
        // A page change is a revision too.
        ui.show(Page::Video);
        ui.built_layout(&s, size.0, size.1);
        assert_eq!(ui.layouts_built, 3);
        // A resize makes the layout once at the new size.
        ui.built_layout(&s, 854.0, 480.0);
        assert_eq!(ui.layouts_built, 4);
        ui.built_layout(&s, 854.0, 480.0);
        assert_eq!(ui.layouts_built, 4);
        // Search text changes the video page's rows.
        ui.settings_search.focused = true;
        ui.type_text(&atlas(), "abc");
        ui.built_layout(&s, 854.0, 480.0);
        assert_eq!(ui.layouts_built, 5);
    }

    /// Every operation that changes an input the page layout reads must show
    /// in the cached layout: after each step it equals one built fresh from
    /// the same state. Covers the wheel and a scrollbar drag, Tab and arrow
    /// focus movement that scrolls the list, search typing, clipboard paste
    /// and cut, a modifier-only key bind and the Agent page's status.
    #[test]
    fn the_cached_layout_follows_every_input() {
        use crate::clipboard::{EditShortcut, MemoryClipboard};
        use winit::keyboard::KeyCode as K;

        let atlas = atlas();
        let mut s = Settings::default();
        s.mods.installed.push(crate::mod_list::Installed {
            id: "sample".into(),
            title: "Sample".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                mappings: vec![crate::mod_list::KeyMapping {
                    id: "zoom".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
        });
        let mut ui = OptionsUi::default();
        ui.open_at(false, Page::Main);
        ui.size = (427.0, 240.0);
        fn fresh(ui: &mut OptionsUi, s: &Settings, step: &str, stale: &mut Vec<String>) {
            let size = ui.size;
            let built = ui.built_layout(s, size.0, size.1);
            let now = ui.layout_now(s, size.0, size.1);
            if *built != now {
                stale.push(step.to_owned());
            }
        }
        let mut stale = Vec::new();

        fresh(&mut ui, &s, "open", &mut stale);
        ui.size = (854.0, 480.0);
        fresh(&mut ui, &s, "resize", &mut stale);

        // A long page: the wheel, a scrollbar drag, Tab and the arrows all
        // move the list under the drawing.
        ui.show(Page::KeyBinds);
        fresh(&mut ui, &s, "Key Binds", &mut stale);
        ui.wheel(&mut s, ui.size, (200.0, 200.0), [1708, 960], -3.0);
        fresh(&mut ui, &s, "wheel scroll", &mut stale);
        let sx = ui.scrollbar_x(ui.size.0);
        ui.scrollbar_drag_y = Some(100.0);
        ui.click(
            &mut s,
            &atlas,
            sx + 1.0,
            120.0,
            ui.size,
            [1708, 960],
            true,
            false,
        );
        fresh(&mut ui, &s, "scrollbar drag", &mut stale);
        for step in 0..60 {
            ui.key(&mut s, &atlas, K::Tab, None);
            fresh(&mut ui, &s, &format!("Tab {step}"), &mut stale);
        }
        for step in 0..40 {
            ui.key(&mut s, &atlas, K::ArrowDown, None);
            fresh(&mut ui, &s, &format!("arrow down {step}"), &mut stale);
        }

        // Search typing, then the clipboard shortcuts in the same box.
        ui.show(Page::Video);
        ui.settings_search.focused = true;
        for (step, c) in ["a", "b", "c"].iter().enumerate() {
            ui.key(&mut s, &atlas, K::KeyA, Some(c));
            fresh(&mut ui, &s, &format!("typing {step}"), &mut stale);
        }
        // A query that matches options: the rows change with the text.
        let mut clipboard = MemoryClipboard("render".into());
        ui.shortcut(&atlas, EditShortcut::SelectAll, &mut clipboard);
        fresh(&mut ui, &s, "select all", &mut stale);
        ui.shortcut(&atlas, EditShortcut::Paste, &mut clipboard);
        assert_eq!(
            ui.settings_search.value, "render",
            "the clipboard went into the box"
        );
        fresh(&mut ui, &s, "paste", &mut stale);
        ui.shortcut(&atlas, EditShortcut::SelectAll, &mut clipboard);
        ui.shortcut(&atlas, EditShortcut::Cut, &mut clipboard);
        assert!(ui.settings_search.value.is_empty());
        fresh(&mut ui, &s, "cut", &mut stale);

        ui.languages = languages();
        ui.show(Page::Language);
        fresh(&mut ui, &s, "language open", &mut stale);
        let (widgets, top, bottom, _) = ui.layout(&s, ui.size.0, ui.size.1);
        let row = widgets
            .iter()
            .find(|w| {
                matches!(
                    &w.kind,
                    WKind::LanguageRow {
                        selected: false,
                        ..
                    }
                ) && w.y >= top
                    && w.y + w.h <= bottom
            })
            .unwrap();
        let WKind::LanguageRow { code, .. } = &row.kind else {
            unreachable!()
        };
        let code = code.clone();
        ui.click(
            &mut s,
            &atlas,
            row.x + 1.0,
            row.y + 1.0,
            ui.size,
            [1708, 960],
            false,
            false,
        );
        fresh(&mut ui, &s, "language selection", &mut stale);
        assert!(ui.built_layout(&s, ui.size.0, ui.size.1).parts().0.iter().any(|w|
            matches!(&w.kind, WKind::LanguageRow { code: selected, selected: true, .. } if selected == &code)));

        // A modifier-only key bind takes the waiting selection away.
        ui.show(Page::KeyBinds);
        ui.selected_key = Some(MOD_KEY);
        ui.selected_mod_key = Some((0, 0));
        ui.pending_mod_key = Some(K::ShiftLeft);
        fresh(&mut ui, &s, "waiting for a mod key", &mut stale);
        ui.key_released(&mut s, K::ShiftLeft);
        fresh(&mut ui, &s, "modifier-only bind", &mut stale);

        // The Agent page's status and recording, as the game's poll sets them.
        ui.show(Page::Agent);
        fresh(&mut ui, &s, "agent page", &mut stale);
        ui.set_agent_status(vec!["Running.".into()], true);
        fresh(&mut ui, &s, "agent status", &mut stale);

        // The language page's search click moves the list back to the top.
        ui.show(Page::Language);
        ui.wheel(&mut s, ui.size, (200.0, 200.0), [1708, 960], -3.0);
        fresh(&mut ui, &s, "language wheel", &mut stale);
        let (x, y) = (ui.language_search.x, ui.language_search.y);
        ui.click(
            &mut s,
            &atlas,
            x + 5.0,
            y + 5.0,
            ui.size,
            [1708, 960],
            false,
            false,
        );
        fresh(&mut ui, &s, "language search click", &mut stale);

        assert!(
            stale.is_empty(),
            "the cached layout is stale after: {stale:?}"
        );
    }

    #[test]
    fn accessibility_sliders_and_toggles_survive_options_round_trip() {
        let mut s = Settings::default();
        for opt in [
            Opt::FovEffects,
            Opt::DarknessPulsing,
            Opt::DamageTilt,
            Opt::PanoramaSpeed,
        ] {
            for position in [0.0, 0.5, 1.0] {
                opt.set_slider(&mut s, position);
                let loaded = Settings::parse(&s.serialize());
                assert_eq!(opt.slider_position(&loaded), Some(position));
                let expected = if matches!(opt, Opt::FovEffects | Opt::DarknessPulsing) {
                    f64::from(position).powi(2)
                } else {
                    f64::from(position)
                };
                assert_eq!(loaded.file.double(opt.file_key().unwrap()), expected);
            }
        }
        assert!(Opt::MonochromeLogo.available());
        for opt in [
            Opt::TextBackground,
            Opt::HideLightningFlashes,
            Opt::HideSplashTexts,
            Opt::MonochromeLogo,
        ] {
            let key = opt.file_key().unwrap();
            let before = s.file.bool(key);
            opt.cycle(&mut s, false, [854, 480]);
            assert_eq!(Settings::parse(&s.serialize()).file.bool(key), !before);
        }
        Opt::TextBackground.cycle(&mut s, false, [854, 480]);
        let chat_only = s.text_background(0.0);
        Opt::TextBackground.cycle(&mut s, false, [854, 480]);
        assert_ne!(s.text_background(0.0), chat_only);
    }

    #[test]
    fn mouse_settings_match_java_26_3_option_order() {
        let mut ui = OptionsUi::default();
        ui.show(Page::Mouse);
        let mut options = Vec::new();
        for row in ui.list_rows(&Settings::default()) {
            if let Row::Pair(a, b) = row {
                options.push(a);
                if let Some(b) = b {
                    options.push(b);
                }
            }
        }
        assert_eq!(
            options,
            vec![
                Opt::Sensitivity,
                Opt::WheelSensitivity,
                Opt::DiscreteScroll,
                Opt::InvertX,
                Opt::InvertY,
                Opt::AllowCursorChanges,
            ]
        );
    }

    #[test]
    fn mouse_settings_round_trip_with_java_defaults() {
        let mut settings = Settings::default();
        assert!(!settings.invert_x);
        assert!(settings.allow_cursor_changes);
        Opt::InvertX.cycle(&mut settings, false, [854, 480]);
        Opt::AllowCursorChanges.cycle(&mut settings, false, [854, 480]);
        let loaded = Settings::parse(&settings.serialize());
        assert!(loaded.invert_x);
        assert!(!loaded.allow_cursor_changes);
        assert!(!loaded.file.bool("allowCursorChanges"));
    }

    #[test]
    fn accessibility_has_all_options_and_disabled_placeholders() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Accessibility);
        let (widgets, _, _, _) = ui.layout(&s, 480.0, 1200.0);
        let options: Vec<_> = widgets
            .iter()
            .filter_map(|w| match w.kind {
                WKind::Button {
                    act: Act::Cycle(opt),
                    ..
                }
                | WKind::Slider { opt, .. } => Some(opt),
                _ => None,
            })
            .collect();
        assert_eq!(options, ACCESSIBILITY_OPTIONS);
        for &opt in ACCESSIBILITY_OPTIONS {
            let widget = widgets
                .iter()
                .find(|w| match w.kind {
                    WKind::Button {
                        act: Act::Cycle(o), ..
                    }
                    | WKind::Slider { opt: o, .. } => o == opt,
                    _ => false,
                })
                .expect("every accessibility option has a control");
            if !opt.available() {
                assert!(matches!(widget.kind, WKind::Button { active: false, .. }));
                let before = s.serialize();
                opt.cycle(&mut s, false, [854, 480]);
                opt.set_slider(&mut s, 0.0);
                assert_eq!(s.serialize(), before);
            }
        }
        assert!(widgets.iter().any(|w| matches!(
            w.kind,
            WKind::Button {
                act: Act::Push(Page::Controls),
                active: true,
                ..
            }
        )));
        // `AccessibilityOptionsScreen.addFooter`: the "Accessibility Help"
        // link button sits beside Done.
        assert!(widgets.iter().any(|w| matches!(
            w.kind,
            WKind::Button {
                act: Act::AccessibilityHelp,
                active: true,
                ..
            }
        )));
    }

    #[test]
    fn the_narrator_option_cycles_its_four_statuses_and_announces_them() {
        use horizon_narrator::Status;
        let mut s = Settings::default();
        for want in [Status::All, Status::Chat, Status::System, Status::Off] {
            Opt::Narrator.cycle(&mut s, false, [854, 480]);
            assert_eq!(s.narrator(), want);
        }
        Opt::Narrator.cycle(&mut s, true, [854, 480]);
        assert_eq!(s.narrator(), Status::System);
        let mut ui = OptionsUi::default();
        assert_eq!(
            ui.cycle_option(&mut s, Opt::Narrator, false, [854, 480]),
            [Event::Changed, Event::Narrator]
        );
        assert_eq!(
            ui.cycle_option(&mut s, Opt::NarratorHotkey, false, [854, 480]),
            [Event::Changed]
        );
        assert!(!s.file.bool("narratorHotkey"));
    }

    #[test]
    fn without_speech_the_narrator_button_is_inactive_and_not_available() {
        // Tests never open the narrator: text2speech's Narrator.EMPTY.
        let s = Settings::default();
        let widget = option_widget(&s, Opt::Narrator, 0.0, 0.0, 150.0);
        assert!(matches!(widget.kind, WKind::Button { active: false, .. }));
        assert_eq!(
            Opt::Narrator.value_text(&s).plain(),
            tr("options.narrator.notavailable").plain()
        );
        let hotkey = option_widget(&s, Opt::NarratorHotkey, 0.0, 0.0, 150.0);
        assert!(matches!(hotkey.kind, WKind::Button { active: true, .. }));
    }

    #[test]
    fn chat_settings_show_the_narrator_where_vanilla_does() {
        let mut ui = OptionsUi::default();
        ui.show(Page::Chat);
        let options: Vec<Opt> = ui
            .list_rows(&Settings::default())
            .into_iter()
            .flat_map(|row| match row {
                Row::Big(opt) => vec![opt],
                Row::Pair(a, b) => std::iter::once(a).chain(b).collect(),
                _ => Vec::new(),
            })
            .collect();
        let at = options.iter().position(|o| *o == Opt::Narrator).unwrap();
        assert_eq!(options[at - 1], Opt::ChatHeightUnfocused);
        assert_eq!(options[at + 1], Opt::AutoSuggestions);
    }

    #[test]
    fn controls_match_java_26_3_option_order() {
        let mut ui = OptionsUi::default();
        ui.show(Page::Controls);
        let options =
            ui.list_rows(&Settings::default())
                .into_iter()
                .fold(Vec::new(), |mut options, row| {
                    match row {
                        Row::Big(opt) => options.push(opt),
                        Row::Pair(a, b) => {
                            options.push(a);
                            options.extend(b);
                        }
                        _ => {}
                    }
                    options
                });
        assert_eq!(options, vanilla_control_options());
    }

    #[test]
    fn sprint_window_and_new_control_switches_round_trip() {
        let mut settings = Settings::default();
        set_slider(Opt::SprintWindow, &mut settings, 0.5);
        settings.operator_items_tab = true;
        settings.quit_shortcuts = false;
        settings.ctrl_click_emulates_right_click = true;
        settings.toggle_attack = true;
        settings.toggle_use = true;
        let loaded = Settings::parse(&settings.serialize());
        assert_eq!(loaded.sprint_window, 5);
        assert!(loaded.operator_items_tab);
        assert!(!loaded.quit_shortcuts);
        assert!(loaded.ctrl_click_emulates_right_click);
        assert!(loaded.toggle_attack && loaded.toggle_use);
    }

    #[test]
    fn quit_shortcuts_option_can_be_switched() {
        assert!(Opt::QuitShortcuts.available());
        let s = Settings::default();
        assert_eq!(Opt::QuitShortcuts.caption(), "options.quitShortcuts");
        assert_eq!(
            Opt::QuitShortcuts.tooltip_key(&s),
            "options.quitShortcuts.tooltip"
        );
    }

    /// The gating is for genuinely unread keys only: every option a system
    /// already consumes must stay clickable.
    #[test]
    fn read_options_are_not_greyed_out() {
        for opt in [
            Opt::ChunkFade,
            Opt::ImprovedTransparency,
            Opt::ChatDelay,
            Opt::SaveChatDrafts,
            Opt::HideMatchedNames,
            Opt::MusicToast,
            Opt::CtrlClickEmulatesRightClick,
        ] {
            assert!(opt.available(), "{opt:?} is read and must be clickable");
        }
        for opt in [
            Opt::OnlySecureChat,
            Opt::RealmsNotifications,
            Opt::InGameNotification,
            Opt::SharePresence,
            Opt::DirectionalAudio,
            Opt::ChunkBuilder,
        ] {
            assert!(!opt.available(), "{opt:?} still has no reader");
        }
    }

    #[test]
    fn operator_items_tab_option_can_be_switched() {
        // The creative screen reads it (CreativeModeInventoryScreen.hasPermissions).
        assert!(Opt::OperatorItemsTab.available());
        let mut s = Settings::default();
        assert!(!s.operator_items_tab);
        Opt::OperatorItemsTab.cycle(&mut s, false, [854, 480]);
        assert!(s.operator_items_tab);
    }

    #[test]
    fn render_distance_slider_round_trips_through_extended_options_range() {
        let mut s = Settings::default();
        for (position, distance) in [(0.0, 2), (0.5, 65), (1.0, 128)] {
            set_slider(Opt::RenderDistance, &mut s, position);
            assert_eq!(s.render_distance, distance);
            let reloaded = Settings::parse(&s.serialize());
            assert_eq!(reloaded.render_distance, distance);
            assert_eq!(
                Opt::RenderDistance.slider_position(&reloaded),
                Some(position)
            );
        }
        let mut file = crate::options_file::OptionsFile::default();
        file.set_text("renderDistance", "128").unwrap();
        assert!(file.set_text("renderDistance", "129").is_err());
        assert!(file.set_text("renderDistance", "1").is_err());
        assert_eq!(file.int("renderDistance"), 128);
    }
    pub(super) fn atlas() -> HudAtlas {
        HudAtlas::build(&horizon_assets::resource_source::ResourceSource::directory(
            (std::path::Path::new("/nonexistent/horizon-test-assets")).to_owned(),
        ))
        .unwrap()
    }

    /// Picking another pack keeps the last one's changed options before the next one's are
    /// read, and leaving the shader screen applies them.
    #[test]
    fn the_shader_screen_saves_changed_options_before_reading_the_next_packs() {
        use crate::shader_pack_list::{Entry, Kind};
        let entry = |file: &str| Entry {
            file: file.into(),
            key: file.into(),
            title: file.into(),
            kind: Kind::Classic,
            options: Vec::new(),
            values: Vec::new(),
            pages: Vec::new(),
            traces: false,
        };
        let mut s = Settings {
            shader_packs: vec![entry("A.zip"), entry("B.zip")],
            ..Settings::default()
        };
        s.horizon.shader_pack = "A.zip".into();
        let mut options = crate::shader_options::ShaderOptions::new(
            "A.zip".into(),
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        options.changed = true;
        s.shader_options = Some(options);
        let mut ui = OptionsUi::default();
        ui.open(false);
        ui.push(Page::ShaderPacks);
        let size = (854.0, 480.0);
        let (x, y) = ui
            .shader
            .point_at(&s, size, crate::shader_ui::Item::Pack(1));
        let events = ui.click(&mut s, &atlas(), x, y, size, [1708, 960], false, false);
        assert!(matches!(
            events[..],
            [
                Event::ButtonClick,
                Event::ShaderOptions,
                Event::ShaderPack,
                Event::OpenShaderOptions
            ]
        ));
        assert_eq!(s.horizon.shader_pack, "B.zip");
        let events = ui.back(&mut s);
        assert!(matches!(events[0], Event::ShaderOptions));
    }

    #[test]
    fn resource_reload_error_blocks_options_until_dismissed() {
        use winit::keyboard::KeyCode;
        let atlas = atlas();
        let mut settings = Settings::default();
        let mut ui = OptionsUi {
            resource_error: Some("broken pack".into()),
            ..Default::default()
        };
        let stack = ui.stack.clone();
        assert!(
            ui.click(
                &mut settings,
                &atlas,
                10.0,
                10.0,
                (480.0, 270.0),
                [960, 540],
                false,
                false
            )
            .is_empty()
        );
        assert!(ui.resource_error.is_some());
        assert!(
            ui.key(&mut settings, &atlas, KeyCode::KeyW, None)
                .is_empty()
        );
        assert!(ui.resource_error.is_some());
        ui.key(&mut settings, &atlas, KeyCode::Escape, None);
        assert!(ui.resource_error.is_none());
        assert_eq!(ui.stack, stack);
        ui.resource_error = Some("broken pack".into());
        assert_eq!(
            ui.click(
                &mut settings,
                &atlas,
                240.0,
                250.0,
                (480.0, 270.0),
                [960, 540],
                false,
                false
            ),
            vec![Event::ButtonClick]
        );
        assert!(ui.resource_error.is_none());
    }

    /// The Extras page joins caption and value with the language's `options.generic_value`
    /// (26.3's templates), not an English ": " (#6072).
    #[test]
    fn extras_captions_use_the_languages_separator() {
        struct Vanilla;
        impl lang::ResourceSource for Vanilla {
            fn read(&self, path: &str) -> Option<Vec<u8>> {
                let generic = match path {
                    "assets/minecraft/lang/fr_fr.json" => "%s : %s",
                    "assets/minecraft/lang/zh_cn.json" => "%s：%s",
                    _ => return None,
                };
                serde_json::to_vec(&serde_json::json!({ "options.generic_value": generic })).ok()
            }
        }
        let s = Settings::default();
        let ui = OptionsUi::default();
        for (code, shown) in [("fr_fr", "Sans IA : Non"), ("zh_cn", "关闭 AI：关")] {
            let (label, _) = lang::scoped(lang::Language::load(&[&Vanilla], code), || {
                match ui.extra_button(&s, crate::extras::Item::NoAi).kind {
                    WKind::Button { label, .. } => label.plain(),
                    _ => String::new(),
                }
            });
            assert_eq!(label, shown, "{code}");
        }
    }

    /// The texts of an options page, as laid out in `code`'s language, and the keys it lacked.
    fn page_texts(code: &str, pages: &[Page]) -> (Vec<String>, Vec<String>) {
        let s = Settings::default();
        lang::scoped(lang::Language::load(&[], code), || {
            let mut texts = Vec::new();
            for page in pages {
                let mut ui = OptionsUi::default();
                ui.show(*page);
                for w in ui.layout(&s, 480.0, 4000.0).0 {
                    match w.kind {
                        WKind::Button { label: t, .. }
                        | WKind::Slider { label: t, .. }
                        | WKind::Text { text: t, .. } => texts.push(t.plain()),
                        _ => {}
                    }
                }
                if ui.controller_open() {
                    texts.extend(ui.controller.row_names(&s));
                }
                if ui.page() == Page::Extras {
                    texts.extend(ui.extras.row_labels(&s));
                }
            }
            texts
        })
    }

    /// Horizon's own options pages said "Splitscreen...", "Hide block-break particles" and
    /// "Hotbar: Previous Slot" in every language (#1927).
    #[test]
    fn horizon_option_pages_follow_the_language() {
        let (texts, missed) = page_texts("de_de", &[Page::Horizon, Page::Extras, Page::PadBinds]);
        for want in [
            "Splitscreen …",
            "Weicher Chat: Aus",
            "Nachrichtenmarkierung: An",
            "Kanäle für UI-Töne: Aus",
            "Schnellzugriffsleiste: Vorheriger Platz",
            "Schnellzugriffsleiste: Nächster Platz",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want:?} not in {texts:?}");
        }
        // Every key these pages ask for is in the table; vanilla's own keys (`options.*`,
        // `key.*`: dotted ids without spaces) come from the prepared resources, which this
        // language does not have.
        let missed: Vec<_> = missed
            .into_iter()
            .filter(|k| k.starts_with("horizon.") || k.contains(' ') || !k.contains('.'))
            .collect();
        assert_eq!(missed, Vec::<String>::new());
        let (texts, _) = page_texts("pl_pl", &[Page::Extras, Page::PadBinds]);
        for want in [
            "Płynny czat: Wył.",
            "Pasek szybkiego wyboru: poprzednie pole",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want:?} not in {texts:?}");
        }
    }

    /// At 480x240, the list starts at (38, 32) and each row is 28 px tall.
    /// The panel buttons start at (190, 182), 84 px apart. The footer starts at y 213.
    #[test]
    fn the_mods_page_opens_the_folder_and_a_native_mods_settings() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        let size = (480.0, 240.0);
        assert!(ui.layout(&s, size.0, size.1).0.iter().any(|w| {
            matches!(
                w.kind,
                WKind::Button {
                    active: true,
                    act: Act::Push(Page::Mods),
                    ..
                }
            )
        }));
        s.mods.installed.push(crate::mod_list::Installed {
            id: "native".into(),
            title: "Native 1.0".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                settings: vec![crate::mod_list::NativeSetting {
                    key: "trails".into(),
                    label: "Trails".into(),
                    tooltip: None,
                    value: crate::mod_list::NativeSettingValue::Toggle(true),
                }],
                ..Default::default()
            }),
        });
        let click = |ui: &mut OptionsUi, s: &mut Settings, x: f32, y: f32| {
            ui.click(s, &atlas, x, y, size, [480, 240], false, false)
        };
        ui.show(Page::Mods);
        assert_eq!(
            click(&mut ui, &mut s, 160.0, 223.0),
            vec![Event::ButtonClick, Event::OpenModFolder]
        );
        // Config does nothing until a native mod with settings is picked from the list
        // (Horizon, Minecraft, then Native).
        assert!(click(&mut ui, &mut s, 397.0, 192.0).is_empty());
        assert!(click(&mut ui, &mut s, 61.0, 104.0).is_empty());
        let events = click(&mut ui, &mut s, 397.0, 192.0);
        // Its labels were made with the list, maybe in another language.
        assert_eq!(events, vec![Event::ButtonClick, Event::NativeSettings(0)]);
        assert_eq!(ui.page(), Page::NativeMod(0));
        ui.back(&mut s);
        assert_eq!(ui.page(), Page::Mods);
        // Back leaves the page.
        let events = click(&mut ui, &mut s, 320.0, 223.0);
        assert_eq!(events.first(), Some(&Event::ButtonClick));
        assert_eq!(ui.page(), Page::Main);
    }

    #[test]
    fn a_mod_page_draws_its_settings_and_a_change_reaches_the_game() {
        use crate::mod_list::{NativeSetting, NativeSettingValue as V};
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        let size = (480.0, 240.0);
        let setting = |key: &str, value: V| NativeSetting {
            key: key.into(),
            label: key.into(),
            tooltip: None,
            value,
        };
        s.mods.installed.push(crate::mod_list::Installed {
            id: "native".into(),
            title: "Native 1.0".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                settings: vec![
                    setting("trails", V::Toggle(true)),
                    setting(
                        "speed",
                        V::Range {
                            min: 0.0,
                            max: 4.0,
                            step: 1.0,
                            value: 1.0,
                        },
                    ),
                ],
                ..Default::default()
            }),
        });
        ui.show(Page::NativeMod(0));
        let (widgets, ..) = ui.layout(&s, size.0, size.1);
        let toggle = widgets
            .iter()
            .find(|w| {
                matches!(
                    w.kind,
                    WKind::Button {
                        act: Act::NativeSetting(0, 0),
                        ..
                    }
                )
            })
            .expect("a toggle is a button");
        let slider = widgets
            .iter()
            .find(|w| {
                matches!(
                    w.kind,
                    WKind::Slider {
                        opt: Opt::ModSetting(0, 1),
                        ..
                    }
                )
            })
            .expect("a range is a slider");
        let (slider_x, slider_y, slider_w) = (slider.x, slider.y, slider.w);
        let events = ui.click(
            &mut s,
            &atlas,
            toggle.x + 1.0,
            toggle.y + 1.0,
            size,
            [480, 240],
            false,
            false,
        );
        assert!(events.contains(&Event::NativeSetting(0, 0)), "{events:?}");
        let page = |s: &Settings| s.mods.installed[0].native.clone().unwrap();
        assert_eq!(page(&s).settings[0].value, V::Toggle(false));
        let events = ui.click(
            &mut s,
            &atlas,
            slider_x + slider_w - 1.0,
            slider_y + 1.0,
            size,
            [480, 240],
            false,
            false,
        );
        assert!(events.contains(&Event::NativeSetting(0, 1)), "{events:?}");
        assert_eq!(
            page(&s).settings[1].value,
            V::Range {
                min: 0.0,
                max: 4.0,
                step: 1.0,
                value: 4.0
            }
        );
    }

    /// Typing goes to the Mods search box once a click focuses it; the one match is selected,
    /// so Homepage opens that installed mod's declared link without product-global state.
    #[test]
    fn the_mods_search_takes_the_typing_after_a_click() {
        let atlas = atlas();
        let mut s = Settings::default();
        s.mods.installed.push(crate::mod_list::Installed {
            id: "search_fixture".into(),
            title: "Search fixture".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: None,
        });
        s.mods.info.insert(
            "search_fixture".into(),
            crate::mod_list::ModInfo {
                name: "Search fixture".into(),
                homepage: Some("https://example.org/search".into()),
                ..Default::default()
            },
        );
        let mut ui = OptionsUi::default();
        let size = (480.0, 240.0);
        ui.show(Page::Mods);
        assert!(!ui.typing());
        ui.click(&mut s, &atlas, 60.0, 16.0, size, [480, 240], false, false);
        assert!(ui.typing());
        ui.type_text(&atlas, "fixture");
        let events = ui.click(&mut s, &atlas, 229.0, 192.0, size, [480, 240], false, false);
        assert_eq!(
            events,
            vec![
                Event::ButtonClick,
                Event::OpenLink("https://example.org/search".into())
            ]
        );
        assert!(!ui.typing());
    }

    #[test]
    fn mod_mapping_labels_and_category_search_use_translations() {
        let mut settings = Settings::default();
        settings.mods.installed.push(crate::mod_list::Installed {
            id: "sample".into(),
            title: "Sample".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                mappings: vec![crate::mod_list::KeyMapping {
                    id: "zoom".into(),
                    label: "controls.reset".into(),
                    category: "controls.keybinds.title".into(),
                    key: "key.keyboard.z".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
        });
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        for (key, bound) in [("key.keyboard.z", true), ("key.keyboard.unknown", false)] {
            settings.mods.set_binding("sample", "zoom", key, 0);
            for act in [Act::ModKey(0, 0), Act::ResetModKey(0, 0)] {
                let reset = matches!(act, Act::ResetModKey(..));
                let widget = button(0.0, 0.0, 75.0, Text::literal("Z"), act);
                let mut narration = crate::widgets::Narratable::button("", [0.0; 4], true);
                narrate_widget(&mut narration, &settings, &widget, false, 0, [480, 240]);
                let name = tr("controls.reset");
                let expected = if reset {
                    Text::translate("narrator.controls.reset", &[name])
                } else if bound {
                    Text::translate(
                        "narrator.controls.bound",
                        &[
                            name,
                            Text::translate("gui.narrate.button", &[Text::literal("Z")]),
                        ],
                    )
                } else {
                    Text::translate("narrator.controls.unbound", &[name])
                };
                assert_eq!(
                    narration.what,
                    crate::widgets::What::Named {
                        title: expected.plain(),
                        active: true,
                    }
                );
                assert_eq!(
                    narration.hint,
                    tooltip_text(&settings, &widget).map(|tip| tip.plain())
                );
            }
        }
        for query in [
            lang::get("controls.reset"),
            lang::get("controls.keybinds.title"),
        ] {
            ui.settings_search.set_value(&query);
            let (widgets, ..) = ui.layout(&settings, 480.0, 240.0);
            assert!(widgets.iter().any(|widget| matches!(
                widget.kind,
                WKind::Button {
                    act: Act::ModKey(0, 0),
                    ..
                }
            )));
            assert!(widgets.iter().any(|widget| matches!(
                &widget.kind,
                WKind::Text { text, .. } if text.plain() == lang::get("controls.reset")
            )));
        }
    }

    #[test]
    fn conflicts_include_vanilla_mods_and_contexts() {
        use crate::mod_list::{Installed, KeyConflictContext as Context, KeyMapping, NativePage};
        let mut settings = Settings::default();
        for id in ["first", "second"] {
            settings.mods.installed.push(Installed {
                id: id.into(),
                title: id.into(),
                description: String::new(),
                problem: None,
                dev: false,
                native: Some(NativePage {
                    mappings: vec![KeyMapping {
                        id: "zoom".into(),
                        label: "key.zoom".into(),
                        key: "key.keyboard.z".into(),
                        context: Context::InGame,
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
            });
        }
        settings
            .mods
            .set_binding("first", "zoom", "key.keyboard.w", 0);
        assert!(
            !key_conflicts(
                &settings,
                "first",
                "zoom",
                "key.keyboard.w",
                0,
                Context::InGame,
                false
            )
            .is_empty()
        );
        assert!(
            !key_conflicts(
                &settings,
                "",
                "key.forward",
                "key.keyboard.w",
                0,
                Context::Universal,
                true
            )
            .is_empty()
        );
        settings
            .mods
            .set_binding("first", "zoom", "key.keyboard.f24", 0);
        settings
            .mods
            .set_binding("second", "zoom", "key.keyboard.f24", 0);
        assert_eq!(
            key_conflicts(
                &settings,
                "first",
                "zoom",
                "key.keyboard.f24",
                0,
                Context::InGame,
                false
            ),
            [lang::get("key.zoom")]
        );
        assert!(
            key_conflicts(
                &settings,
                "first",
                "zoom",
                "key.keyboard.f24",
                0,
                Context::Gui,
                false
            )
            .is_empty()
        );
        assert!(
            key_conflicts(
                &settings,
                "first",
                "zoom",
                "key.keyboard.f24",
                1,
                Context::InGame,
                false
            )
            .is_empty()
        );
        assert!(
            key_conflicts(
                &settings,
                "first",
                "zoom",
                "key.keyboard.unknown",
                0,
                Context::Universal,
                false
            )
            .is_empty()
        );
    }

    #[test]
    fn each_options_renderer_emits_one_phase_pair_around_contents() {
        use crate::screen_draw::RenderPhase::{Background, Foreground};
        let atlas = atlas();
        let settings = Settings::default();
        for page in [
            Page::Main,
            Page::Video,
            Page::Language,
            Page::Graphics,
            Page::Controller,
            Page::ControllerRadial,
            Page::Extras,
            Page::ShaderOptions,
            Page::PackOptions,
            Page::Mods,
            Page::Packs,
            Page::SplitSetup,
            Page::SplitProfiles,
            Page::Studio,
        ] {
            let mut ui = OptionsUi::default();
            ui.show(page);
            let mut batch = HudBatch::scratch([854, 480]);
            let mut calls = Vec::new();
            // A cancelled frame must release the hosted shell's prepared view too.
            ui.draw_background(&settings, NONE, &mut batch, &atlas);
            ui.discard_draw();
            batch = HudBatch::scratch([854, 480]);
            ui.draw_test_frame(
                &settings,
                NONE,
                &mut batch,
                &atlas,
                (-1.0, -1.0),
                &mut |phase, batch| calls.push((phase, batch.vertices.len())),
            );
            assert_eq!(
                calls.iter().map(|(phase, _)| *phase).collect::<Vec<_>>(),
                [Background, Foreground],
                "{page:?}",
            );
            assert!(calls[0].1 > 0, "{page:?}: background painted first");
            assert!(calls[1].1 > calls[0].1, "{page:?}: contents between phases");
            assert_eq!(calls[1].1, batch.vertices.len(), "{page:?}: no tooltip");
        }
    }

    #[test]
    fn mod_key_capture_waits_for_a_chord_or_modifier_release() {
        use winit::keyboard::KeyCode as K;
        let atlas = atlas();
        let mut settings = Settings::default();
        settings.mods.installed.push(crate::mod_list::Installed {
            id: "sample".into(),
            title: "Sample".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                mappings: vec![crate::mod_list::KeyMapping {
                    id: "zoom".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
        });
        let mut ui = OptionsUi::default();
        for (keys, modifiers, mouse, expected) in [
            (
                vec![K::ShiftLeft, K::KeyZ],
                1,
                false,
                "shift+key.keyboard.z",
            ),
            (
                vec![K::ControlLeft, K::AltLeft, K::KeyZ],
                6,
                false,
                "ctrl+alt+key.keyboard.z",
            ),
            (vec![K::ShiftLeft], 1, true, "shift+key.mouse.right"),
            (vec![K::ShiftLeft], 1, false, "key.keyboard.left.shift"),
        ] {
            ui.selected_key = Some(MOD_KEY);
            ui.selected_mod_key = Some((0, 0));
            ui.modifiers = modifiers;
            for key in &keys {
                ui.key(&mut settings, &atlas, *key, None);
            }
            if mouse {
                ui.bind_mouse(&mut settings, winit::event::MouseButton::Right);
            } else if keys.len() == 1 {
                ui.key_released(&mut settings, keys[0]);
            }
            assert_eq!(settings.mods.keys["sample"]["zoom"], expected);
            assert_eq!(ui.selected_key, None);
        }
    }

    #[test]
    fn a_native_mods_key_shows_and_keeps_the_key_pressed() {
        // #3539: Zoom's key set to R showed another key.
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        let size = (480.0, 240.0);
        s.mods.installed.push(crate::mod_list::Installed {
            id: "zoom".into(),
            title: "Zoom 2.0.0".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                mappings: vec![crate::mod_list::KeyMapping {
                    id: "zoom".into(),
                    label: "key.zoom".into(),
                    key: "key.keyboard.z".into(),
                    ..Default::default()
                }],
                settings: Vec::new(),
            }),
        });
        ui.show(Page::KeyBinds);
        ui.scroll(&s, size, -10_000.0);
        let key_label = |ui: &mut OptionsUi, s: &Settings| {
            let (widgets, ..) = ui.layout(s, size.0, size.1);
            widgets.into_iter().find_map(|w| match w.kind {
                WKind::Button {
                    label,
                    act: Act::ModKey(0, 0),
                    ..
                } => Some((label.plain(), w.x, w.y)),
                _ => None,
            })
        };
        let (label, x, y) = key_label(&mut ui, &s).expect("the key's row");
        let (_, top, bottom, _) = ui.layout(&s, size.0, size.1);
        assert!(y >= top && y + 20.0 <= bottom);
        assert_eq!(label, "Z");
        ui.click(
            &mut s,
            &atlas,
            x + 1.0,
            y + 1.0,
            size,
            [480, 240],
            false,
            false,
        );
        assert_eq!(ui.selected_key, Some(MOD_KEY));
        assert_eq!(
            ui.key(&mut s, &atlas, winit::keyboard::KeyCode::KeyR, Some("r")),
            vec![Event::Changed]
        );
        assert_eq!(key_label(&mut ui, &s).unwrap().0, "R");
        let saved = crate::mod_list::ModList::parse(&s.mods.serialize());
        assert_eq!(saved.keys_of("zoom"), vec![("zoom", "key.keyboard.r")]);
    }

    fn mode(width: i32, rate: f32) -> crate::window::VideoMode {
        crate::window::VideoMode {
            width,
            height: width * 9 / 16,
            red_bits: 8,
            green_bits: 8,
            blue_bits: 8,
            refresh_rate: rate,
        }
    }

    #[test]
    fn video_page_lists_vanilla_display_and_quality_options_in_order() {
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let rows = ui.list_rows(&Settings::default());
        let opts: Vec<Opt> = rows
            .iter()
            .flat_map(|r| match r {
                Row::Big(o) => vec![*o],
                Row::Pair(a, b) => std::iter::once(*a).chain(*b).collect(),
                _ => Vec::new(),
            })
            .collect();
        // VideoSettingsScreen.addOptions: the exclusive mode row, displayOptions, the preset,
        // qualityOptions, then the preferences.
        assert_eq!(
            opts[..9],
            [
                Opt::ExclusiveMode,
                Opt::MaxFps,
                Opt::Vsync,
                Opt::InactivityFps,
                Opt::GuiScale,
                Opt::Fullscreen,
                Opt::ExclusiveFullscreen,
                Opt::Gamma,
                Opt::GraphicsBackend,
            ]
        );
        let at = |o| opts.iter().position(|x| *x == o).unwrap();
        assert_eq!(at(Opt::ImprovedTransparency) + 1, at(Opt::TextureFiltering));
        assert_eq!(at(Opt::TextureFiltering) + 1, at(Opt::MaxAnisotropy));
        assert_eq!(at(Opt::MaxAnisotropy) + 1, at(Opt::WeatherRadius));
    }

    #[test]
    fn exclusive_fullscreen_mode_picks_a_monitor_mode_or_the_current_one() {
        let mut s = Settings::default();
        // No monitor mode: the slider changes nothing.
        Opt::ExclusiveMode.set_slider(&mut s, 1.0);
        assert_eq!(s.file.fullscreen_resolution, None);
        s.video_modes = vec![mode(1280, 60.0), mode(1920, 144.0), mode(2560, 59.94)];
        assert_eq!(s.video_mode_index(), -1);
        // IntRange(-1, 2): the slider's thirds are -1, 0, 1, 2.
        Opt::ExclusiveMode.set_slider(&mut s, 2.0 / 3.0);
        assert_eq!(s.video_mode_index(), 1);
        assert_eq!(Opt::ExclusiveMode.slider_position(&s), Some(2.0 / 3.0));
        Opt::ExclusiveMode.set_slider(&mut s, 1.0);
        assert_eq!(s.video_mode_index(), 2);
        Opt::ExclusiveMode.set_slider(&mut s, 0.0);
        assert_eq!(s.file.fullscreen_resolution, None);
    }

    #[test]
    fn pointer_cursor_leaves_a_clicked_option_while_its_focus_stays() {
        use crate::widgets::{Cursor, take_cursor};
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let size = (480.0, 480.0);
        let (widgets, top, bottom, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        active: true,
                        act: Act::Cycle(_),
                        ..
                    }
                ) && (!wd.list || wd.y >= top && wd.y + wd.h <= bottom)
            })
            .expect("visible cycle button");
        let over = (button.x + 1.0, button.y + 1.0);
        ui.click(
            &mut s,
            &atlas,
            over.0,
            over.1,
            size,
            [480, 480],
            false,
            false,
        );
        ui.release();
        assert!(
            ui.focus.is_some(),
            "the accepted click keeps vanilla's focus"
        );
        assert!(!ui.focus_from_keyboard);
        let _ = take_cursor();
        ui.draw_test_frame(
            &s,
            NONE,
            &mut HudBatch::new(
                [480, 480],
                crate::hud::GuiScale {
                    requested: 0,
                    unicode: false,
                },
            ),
            &atlas,
            over,
            &mut |_, _| {},
        );
        assert_eq!(take_cursor(), Cursor::PointingHand);
        ui.draw_test_frame(
            &s,
            NONE,
            &mut HudBatch::new(
                [480, 480],
                crate::hud::GuiScale {
                    requested: 0,
                    unicode: false,
                },
            ),
            &atlas,
            (-10.0, -10.0),
            &mut |_, _| {},
        );
        assert_eq!(take_cursor(), Cursor::Arrow, "focus is not mouse hover");
        assert!(
            ui.focus.is_some(),
            "moving the pointer does not clear focus"
        );
        ui.focus_from_keyboard = true;
        ui.draw_test_frame(
            &s,
            NONE,
            &mut HudBatch::new(
                [480, 480],
                crate::hud::GuiScale {
                    requested: 0,
                    unicode: false,
                },
            ),
            &atlas,
            (-10.0, -10.0),
            &mut |_, _| {},
        );
        assert_eq!(
            take_cursor(),
            Cursor::Arrow,
            "keyboard focus is not mouse hover either"
        );
    }

    #[test]
    fn pointer_cursor_on_the_list_scrollbar_points_then_resizes_while_dragged() {
        use crate::widgets::{Cursor, take_cursor};
        let atlas = atlas();
        let s = Settings::default();
        let mut ui = OptionsUi::default();
        // A long list at a size where it scrolls (the same page and window the
        // wheel test above uses); the bar code is shared by every list page.
        ui.show(Page::KeyBinds);
        let frame = |ui: &mut OptionsUi, cursor: (f32, f32)| {
            let _ = take_cursor();
            ui.draw_test_frame(
                &s,
                NONE,
                &mut HudBatch::new(
                    [1708, 960],
                    crate::hud::GuiScale {
                        requested: 0,
                        unicode: false,
                    },
                ),
                &atlas,
                cursor,
                &mut |_, _| {},
            );
            take_cursor()
        };
        // The first frame lays the page out at the batch's GUI size, which is
        // what `ui.size` then holds; the bar's x comes from that size, not the
        // window's pixels.
        let _ = frame(&mut ui, (-10.0, -10.0));
        let (w, h) = ui.size;
        let (_, top, bottom, content) = ui.layout(&s, w, h);
        assert!(
            ui::scrollbar_thumb(top, bottom, content, ui.scroll).is_some(),
            "the key binds list has more rows than the window"
        );
        // Just inside the bar's left edge, near its top.
        let over = (ui.scrollbar_x(w) + 1.0, top + 1.0);
        assert_eq!(frame(&mut ui, over), Cursor::PointingHand);
        // Pressing the bar holds it: the resize cursor, wherever the pointer is.
        ui.scrollbar_drag_y = Some(over.1);
        assert_eq!(frame(&mut ui, over), Cursor::ResizeNs);
        ui.scrollbar_drag_y = None;
        assert_eq!(frame(&mut ui, over), Cursor::PointingHand);
    }

    #[test]
    fn pointer_cursor_leaves_a_disabled_option_without_focusing_it() {
        use crate::widgets::{Cursor, take_cursor};
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        let size = (480.0, 480.0);
        let (widgets, top, bottom, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(wd.kind, WKind::Button { active: false, .. })
                    && (!wd.list || wd.y >= top && wd.y + wd.h <= bottom)
            })
            .expect("visible disabled button");
        let over = (button.x + 1.0, button.y + 1.0);
        let _ = take_cursor();
        ui.draw_test_frame(
            &s,
            NONE,
            &mut HudBatch::new(
                [480, 480],
                crate::hud::GuiScale {
                    requested: 0,
                    unicode: false,
                },
            ),
            &atlas,
            over,
            &mut |_, _| {},
        );
        assert_eq!(take_cursor(), Cursor::NotAllowed);
        assert!(
            ui.click(
                &mut s,
                &atlas,
                over.0,
                over.1,
                size,
                [480, 480],
                false,
                false
            )
            .is_empty()
        );
        assert!(
            ui.focus.is_none(),
            "an inactive widget rejects the click before focus"
        );
        ui.draw_test_frame(
            &s,
            NONE,
            &mut HudBatch::new(
                [480, 480],
                crate::hud::GuiScale {
                    requested: 0,
                    unicode: false,
                },
            ),
            &atlas,
            (-10.0, -10.0),
            &mut |_, _| {},
        );
        assert_eq!(take_cursor(), Cursor::Arrow);
    }

    #[test]
    fn a_clicked_extras_tooltip_leaves_with_the_pointer() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Pvp);
        let (widgets, _, _, _) = ui.layout(&s, 480.0, 480.0);
        let extra = widgets
            .iter()
            .find(|w| {
                matches!(
                    &w.kind,
                    WKind::Button {
                        act: Act::Extra(item),
                        ..
                    } if item.key_name().is_none()
                )
            })
            .unwrap();
        ui.click(
            &mut s,
            &atlas,
            extra.x + 1.0,
            extra.y + 1.0,
            (480.0, 480.0),
            [960, 540],
            false,
            false,
        );
        // The pointer is still on the clicked widget: it carries the
        // description (`setTooltip`, drawn while hovered).
        let mut on = HudBatch::scratch([480, 480]);
        ui.draw_test_frame(
            &s,
            NONE,
            &mut on,
            &atlas,
            (extra.x + extra.w / 2.0, extra.y + extra.h / 2.0),
            &mut |_, _| {},
        );
        // The pointer moved off: the description goes with it. A mouse
        // focus a click left behind (the look-up keeps the click's widget,
        // `focus_from_keyboard` false) does not keep the tooltip against
        // the widget, like vanilla's `MenuTooltipPositioner` does for a
        // keyboard focus.
        let mut off = HudBatch::scratch([480, 480]);
        ui.draw_test_frame(
            &s,
            NONE,
            &mut off,
            &atlas,
            (extra.x + extra.w + 40.0, extra.y + extra.h + 40.0),
            &mut |_, _| {},
        );
        assert!(
            off.vertices.len() < on.vertices.len(),
            "a click left {} tooltip vertices behind when the pointer left ({} vs {})",
            on.vertices.len() - off.vertices.len(),
            on.vertices.len(),
            off.vertices.len(),
        );
    }

    #[test]
    fn extras_reaches_the_zoom_mod_that_replaced_the_extra() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Extras);
        let english = || lang::Language::load(&[], "en_us");
        // Without the mod, Extras says where it is installed (a note, not a second way into
        // Options > Mods).
        let labels = lang::scoped(english(), || ui.extras.row_labels(&s)).0;
        assert!(
            labels.iter().any(|l| l == "Zoom: install from Mods"),
            "Extras has no hint for the Zoom mod: {labels:?}"
        );
        // Built in, Zoom's settings live on its page: Extras opens that page.
        s.mods.installed.push(crate::mod_list::Installed {
            id: "zoom".into(),
            title: "Zoom 2.0.0".into(),
            description: String::new(),
            problem: None,
            dev: false,
            native: Some(crate::mod_list::NativePage {
                mappings: Vec::new(),
                settings: vec![crate::mod_list::NativeSetting {
                    key: "trails".into(),
                    label: "Trails".into(),
                    tooltip: None,
                    value: crate::mod_list::NativeSettingValue::Toggle(true),
                }],
            }),
        });
        let labels = lang::scoped(english(), || ui.extras.row_labels(&s)).0;
        assert!(labels.iter().any(|l| l == "Settings"), "{labels:?}");
        // The mod's switch is beside it, so Extras keeps the Zoom setting it had.
        assert!(labels.iter().any(|l| l.starts_with("Zoom: ")), "{labels:?}");
        let size = (480.0, 480.0);
        let on = s.mods.is_on(0);
        let at = ui.extras.point_at(&s, size, ExtraRow::Zoom(0));
        assert_eq!(
            ui.click(&mut s, &atlas, at.0, at.1, size, [960, 960], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_ne!(s.mods.is_on(0), on);
        let at = ui.extras.settings_at(&s, size, ExtraRow::Zoom(0));
        assert_eq!(
            ui.click(&mut s, &atlas, at.0, at.1, size, [960, 960], false, false),
            vec![Event::ButtonClick, Event::NativeSettings(0)]
        );
        assert_eq!(ui.page(), Page::NativeMod(0));
    }

    #[test]
    fn exclusive_fullscreen_and_its_tooltips_follow_the_option() {
        let mut s = Settings::default();
        assert!(!s.file.bool("exclusiveFullscreen"));
        assert_eq!(
            Opt::ExclusiveFullscreen.tooltip_key(&s),
            "options.exclusiveFullscreen.off.tooltip"
        );
        Opt::ExclusiveFullscreen.cycle(&mut s, false, [854, 480]);
        assert!(s.file.bool("exclusiveFullscreen"));
        assert_eq!(
            Opt::ExclusiveFullscreen.tooltip_key(&s),
            "options.exclusiveFullscreen.on.tooltip"
        );
        // The mode row's own tooltip says it only matters with Exclusive Fullscreen.
        assert_eq!(
            Opt::ExclusiveMode.tooltip_key(&s),
            "options.fullscreen.exclusive.mode.tooltip"
        );
    }

    #[test]
    fn the_graphics_api_option_cycles_default_opengl_vulkan_and_asks_for_a_restart() {
        use crate::graphics::GraphicsApi;
        let mut s = Settings::default();
        s.startup_api = s.horizon.api;
        let offered = GraphicsApi::choices();
        let mut seen = vec![s.horizon.api];
        for _ in 1..offered.len() {
            Opt::GraphicsBackend.cycle(&mut s, false, [854, 480]);
            seen.push(s.horizon.api);
        }
        // Dx12 is Horizon's own Graphics page's; this option has the three of vanilla.
        assert!(!seen.contains(&GraphicsApi::Dx12));
        assert_eq!(seen[0], GraphicsApi::Auto);
        if offered.len() == 3 {
            assert_eq!(seen[1..], [GraphicsApi::OpenGl, GraphicsApi::Vulkan]);
            assert_eq!(s.file.name("preferredGraphicsBackend"), "vulkan");
            Opt::GraphicsBackend.cycle(&mut s, false, [854, 480]);
            assert_eq!(s.horizon.api, GraphicsApi::Auto);
            assert_eq!(s.file.name("preferredGraphicsBackend"), "default");
        }
    }

    #[test]
    fn texture_filtering_rows_exist_and_the_presets_set_them() {
        let mut s = Settings::default();
        for (preset, bit, filtering) in [("fast", 1, 0), ("fancy", 1, 1), ("fabulous", 2, 2)] {
            s.graphics_preset = preset.into();
            apply_preset(&mut s);
            assert_eq!(s.file.int("maxAnisotropyBit"), bit, "{preset}");
            assert_eq!(s.file.int("textureFiltering"), filtering, "{preset}");
        }
        assert!(Opt::TextureFiltering.available());
        assert!(Opt::MaxAnisotropy.available());
        // The anisotropy slider only works with Anisotropic filtering (VideoSettingsScreen.tick).
        let grey = |s: &Settings| {
            matches!(
                option_widget(s, Opt::MaxAnisotropy, 0.0, 0.0, 150.0).kind,
                WKind::Button { active: false, .. }
            )
        };
        s.file
            .set("textureFiltering", crate::options_file::V::Int(1));
        assert!(grey(&s));
        s.file
            .set("textureFiltering", crate::options_file::V::Int(2));
        assert!(!grey(&s));
    }

    #[test]
    #[ignore = "daily"]
    fn the_new_video_options_read_as_vanilla_words_them() {
        use crate::graphics::GraphicsApi;
        let root = std::path::PathBuf::from(
            std::env::var_os("HORIZON_TEST_RESOURCES").expect("HORIZON_TEST_RESOURCES"),
        );
        lang::scoped(lang::Language::load(&[&root], "en_us"), || {
            let mut s = Settings::default();
            assert_eq!(Opt::ExclusiveMode.label(&s).plain(), "Setting unavailable");
            s.video_modes = vec![mode(1280, 60.0), mode(1920, 144.0), mode(2560, 59.94)];
            assert_eq!(
                Opt::ExclusiveMode.label(&s).plain(),
                "Exclusive Fullscreen Mode: Current"
            );
            Opt::ExclusiveMode.set_slider(&mut s, 2.0 / 3.0);
            assert_eq!(
                Opt::ExclusiveMode.label(&s).plain(),
                "Exclusive Fullscreen Mode: 1920x1080@144 (24bit)"
            );
            Opt::ExclusiveMode.set_slider(&mut s, 1.0);
            assert_eq!(
                Opt::ExclusiveMode.label(&s).plain(),
                "Exclusive Fullscreen Mode: 2560x1440@59.94 (24bit)"
            );
            s.horizon.api = GraphicsApi::Vulkan;
            assert_eq!(
                Opt::GraphicsBackend.label(&s).plain(),
                "Graphics API: Prefer Vulkan (Experimental)"
            );
            assert!(
                graphics_api_tooltip(&s)
                    .plain()
                    .starts_with("Requires a game restart to take effect.\n\n")
            );
            s.startup_api = GraphicsApi::Vulkan;
            assert!(
                graphics_api_tooltip(&s)
                    .plain()
                    .starts_with("Which graphics API")
            );
            s.file
                .set("maxAnisotropyBit", crate::options_file::V::Int(2));
            s.file
                .set("textureFiltering", crate::options_file::V::Int(2));
            assert_eq!(
                Opt::MaxAnisotropy.label(&s).plain(),
                "Anisotropic Filtering: 4x"
            );
            assert_eq!(
                Opt::TextureFiltering.label(&s).plain(),
                "Texture Filtering: Anisotropic"
            );
        });
    }

    #[test]
    fn option_tooltip_keys_follow_value_dependent_descriptions() {
        let mut s = Settings::default();
        assert_eq!(
            Opt::InactivityFps.tooltip_key(&s),
            "options.inactivityFpsLimit.afk.tooltip"
        );
        s.inactivity_fps_limit = "minimized".into();
        assert_eq!(
            Opt::InactivityFps.tooltip_key(&s),
            "options.inactivityFpsLimit.minimized.tooltip"
        );
        for (value, name) in ["none", "byPlayer", "nearby"].iter().enumerate() {
            s.prioritize_chunk_updates = value as u8;
            assert_eq!(
                Opt::ChunkBuilder.tooltip_key(&s),
                format!("options.prioritizeChunkUpdates.{name}.tooltip")
            );
        }
        assert_eq!(
            Opt::MenuBlur.tooltip_key(&s),
            "options.accessibility.menu_background_blurriness.tooltip"
        );
    }

    #[test]
    #[ignore = "daily"]
    fn classic_hover_draws_the_selected_options_wrapped_tooltip() {
        let root = std::path::PathBuf::from(
            std::env::var_os("HORIZON_TEST_RESOURCES").expect("HORIZON_TEST_RESOURCES"),
        );
        lang::scoped(lang::Language::load(&[&root], "en_us"), || {
            let atlas = atlas();
            let mut s = Settings::default();
            let mut ui = OptionsUi::default();
            ui.show(Page::Video);
            for mode in ["afk", "minimized"] {
                s.inactivity_fps_limit = mode.into();
                let (widgets, _, _, _) = ui.layout(&s, 480.0, 480.0);
                let option = widgets
                    .iter()
                    .find(|w| {
                        matches!(
                            w.kind,
                            WKind::Button {
                                act: Act::Cycle(Opt::InactivityFps),
                                ..
                            }
                        )
                    })
                    .unwrap();
                let cursor = (option.x + 1.0, option.y + 1.0);
                let mut actual = HudBatch::scratch([480, 480]);
                let mut foreground_end = None;
                ui.draw_test_frame(
                    &s,
                    NONE,
                    &mut actual,
                    &atlas,
                    cursor,
                    &mut |phase, batch| {
                        if phase == crate::screen_draw::RenderPhase::Foreground {
                            foreground_end = Some(batch.vertices.len());
                        }
                    },
                );
                let key = format!("options.inactivityFpsLimit.{mode}.tooltip");
                assert!(lang::has(&key));
                let mut expected = HudBatch::scratch([480, 480]);
                ui::tooltip(
                    &mut expected,
                    &atlas,
                    &atlas.font.split(&tr(&key), 170.0),
                    cursor,
                );
                assert!(!expected.vertices.is_empty());
                assert_eq!(
                    foreground_end,
                    Some(actual.vertices.len() - expected.vertices.len()),
                    "foreground precedes the tooltip",
                );
                let tail = &actual.vertices[actual.vertices.len() - expected.vertices.len()..];
                assert_eq!(
                    bytemuck::cast_slice::<_, u8>(tail),
                    bytemuck::cast_slice::<_, u8>(&expected.vertices)
                );
            }
        });
    }

    #[test]
    fn classic_video_search_keeps_only_headings_with_matching_options() {
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let settings = Settings::default();
        let headers = |rows: Vec<Row>| {
            rows.into_iter()
                .filter_map(|row| match row {
                    Row::Header(key) => Some(key),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let all_headers = vec![
            "options.video.display.header",
            "options.video.quality.header",
            "options.video.preferences.header",
        ];
        assert_eq!(headers(ui.list_rows(&settings)), all_headers);
        for (opt, header) in [
            (Opt::Fullscreen, all_headers[0]),
            (Opt::RenderDistance, all_headers[1]),
            (Opt::Preset, all_headers[1]),
            (Opt::Autosave, all_headers[2]),
        ] {
            ui.settings_search
                .set_value(&lang::get(opt.caption()).to_uppercase());
            let rows = ui.list_rows(&settings);
            assert_eq!(headers(ui.list_rows(&settings)), vec![header]);
            assert!(rows.iter().any(|row| match row {
                Row::Big(found) => *found == opt,
                Row::Pair(a, b) => *a == opt || *b == Some(opt),
                _ => false,
            }));
        }
        ui.settings_search.set_value("no matching video setting");
        let rows = ui.list_rows(&settings);
        assert!(headers(ui.list_rows(&settings)).is_empty());
        assert!(rows.is_empty(), "{}", rows.len());
        ui.settings_search.set_value("");
        assert_eq!(headers(ui.list_rows(&settings)), all_headers);
    }

    #[test]
    fn classic_search_emits_each_matching_heading_once_in_section_order() {
        let mut ui = OptionsUi::default();
        ui.settings_search
            .set_value(&lang::get(Opt::Fullscreen.caption()));
        let rows = ui.filter_option_rows(vec![
            Row::Header("empty"),
            Row::Header("display"),
            Row::Pair(Opt::Fullscreen, Some(Opt::Fullscreen)),
            Row::Big(Opt::Fullscreen),
            Row::Header("quality"),
            Row::Big(Opt::Fullscreen),
            Row::Header("trailing empty"),
        ]);
        assert!(matches!(
            rows.as_slice(),
            [
                Row::Header("display"),
                Row::Pair(Opt::Fullscreen, Some(Opt::Fullscreen)),
                Row::Big(Opt::Fullscreen),
                Row::Header("quality"),
                Row::Big(Opt::Fullscreen),
            ]
        ));
    }

    #[test]
    fn classic_video_gui_scale_cycles_on_press_without_dragging() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let size = (480.0, 480.0);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        active: true,
                        act: Act::Cycle(Opt::GuiScale),
                        ..
                    }
                )
            })
            .expect("GUI Scale must be a cycle button in classic Video Settings");
        let (x, y) = (button.x + 1.0, button.y + 1.0);
        assert!(Opt::GuiScale.slider_position(&s).is_none());
        assert!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, true)
                .is_empty()
        );
        assert_eq!(s.gui_scale, 0);
        for expected in [1, 2, 0] {
            assert_eq!(
                ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
                vec![Event::ButtonClick, Event::Changed]
            );
            assert_eq!(s.gui_scale, expected);
            assert!(
                ui.click(&mut s, &atlas, x + 100.0, y, size, [854, 480], true, false)
                    .is_empty()
            );
            assert_eq!(s.gui_scale, expected);
            assert!(ui.release().is_empty());
        }
    }

    #[test]
    fn extras_from_horizon_settings_edit_shared_settings_and_return() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        let size = (480.0, 480.0);
        let click = |ui: &mut OptionsUi, s: &mut Settings, act: Act| {
            let (widgets, _, _, _) = ui.layout(s, size.0, size.1);
            let widget = widgets
                .iter()
                .find(
                    |w| matches!(&w.kind, WKind::Button { act: a, active: true, .. } if *a == act),
                )
                .unwrap();
            ui.click(
                s,
                &atlas,
                widget.x + 1.0,
                widget.y + 1.0,
                size,
                [960, 960],
                false,
                false,
            )
        };
        for page in [Page::Horizon, Page::Extras] {
            assert_eq!(
                click(&mut ui, &mut s, Act::Push(page)),
                vec![Event::ButtonClick]
            );
            assert_eq!(ui.page(), page);
        }
        assert_eq!(
            ui.extras.row_labels(&s).len(),
            // And the note about the Zoom mod over them.
            1 + crate::extras::rows().iter().filter(|r| r.is_ok()).count()
        );
        let press = |ui: &mut OptionsUi, s: &mut Settings, item: crate::extras::Item| {
            let at = ui.extras.point_at(s, size, ExtraRow::Item(item));
            ui.click(s, &atlas, at.0, at.1, size, [960, 960], false, false)
        };
        assert_eq!(
            press(&mut ui, &mut s, crate::extras::Item::Sort),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert!(s.extras.sort);
        assert_eq!(
            press(&mut ui, &mut s, crate::extras::Item::Pregen),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert!(s.extras.pregen);
        assert_eq!(
            press(&mut ui, &mut s, crate::extras::Item::SortKey),
            vec![Event::ButtonClick]
        );
        assert_eq!(ui.selected_key, Some(crate::extras::SORT_KEY));
        assert_eq!(
            ui.key(&mut s, &atlas, winit::keyboard::KeyCode::KeyC, None),
            vec![Event::Changed]
        );
        assert_eq!(s.extras.sort_key, "key.keyboard.c");
        assert_eq!(
            crate::extras::Extras::parse(&s.extras.serialize()),
            s.extras
        );
        assert_eq!(
            ui.key(&mut s, &atlas, winit::keyboard::KeyCode::Escape, None),
            vec![Event::Changed]
        );
        assert_eq!(ui.page(), Page::Horizon);
    }

    /// A Bindings row pressed waits for a controller button: the next click or key cancels the
    /// wait, Escape unbinds the action as on Key Binds, and none of them leaves the screen.
    #[test]
    fn a_controller_binding_waits_and_a_click_or_a_key_ends_the_wait() {
        use crate::controller_ui::Item;
        use winit::keyboard::KeyCode as K;
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::PadBinds);
        let size = (854.0, 480.0);
        ui.size = size;
        let jump = Item::Bind("key.jump");
        let (x, y) = ui.controller.point_at(&s, size, jump);
        let press = |ui: &mut OptionsUi, s: &mut Settings| {
            ui.click(s, &atlas, x, y, size, [1708, 960], false, false)
        };
        assert_eq!(press(&mut ui, &mut s), vec![Event::ButtonClick]);
        assert_eq!(ui.selected_pad_action, Some("key.jump"));
        assert!(press(&mut ui, &mut s).is_empty());
        assert_eq!(ui.selected_pad_action, None);
        press(&mut ui, &mut s);
        assert_eq!(ui.key(&mut s, &atlas, K::KeyQ, None), vec![Event::Changed]);
        assert_eq!(
            (ui.selected_pad_action, s.controller.is_default("key.jump")),
            (None, true)
        );
        press(&mut ui, &mut s);
        assert_eq!(
            ui.key(&mut s, &atlas, winit::keyboard::KeyCode::Escape, None),
            vec![Event::Changed]
        );
        assert_eq!(s.controller.binding("key.jump"), None);
        assert_eq!(ui.page(), Page::PadBinds);
    }

    /// Every way a pad or a wheel scrolls a page on the shell moves the same list: Replay Studio's
    /// took the wheel and missed `scroll_at`, so a stick couldn't scroll it.
    #[test]
    fn the_wheel_and_the_stick_scroll_a_page_on_the_shell_alike() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Extras);
        // Too short for the page.
        let short = (480.0, 180.0);
        ui.wheel(&mut s, short, (0.0, 0.0), [960, 360], -1.0);
        let one = ui.extras.scroll_amount();
        assert!(one > 0.0);
        ui.scroll_at(&s, short, (0.0, 0.0), -1.0);
        assert_eq!(ui.extras.scroll_amount(), 2.0 * one);
        ui.scroll_at(&s, short, (0.0, 0.0), 2.0);
        assert_eq!(ui.extras.scroll_amount(), 0.0);
    }

    #[test]
    fn classic_graphics_presets_set_the_distances() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let size = (480.0, 480.0);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let preset = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Slider {
                        opt: Opt::Preset,
                        ..
                    }
                )
            })
            .expect("the Graphics preset slider is in classic Video Settings");
        // Dragging the slider across its range (GraphicsPreset.apply on each change).
        let y = preset.y + 1.0;
        let mut seen = Vec::new();
        ui.click(
            &mut s,
            &atlas,
            preset.x + 1.0,
            y,
            size,
            [854, 480],
            false,
            false,
        );
        for step in 0..=20 {
            let x = preset.x + preset.w * step as f32 / 20.0;
            ui.click(&mut s, &atlas, x, y, size, [854, 480], true, false);
            seen.push((
                s.graphics_preset.clone(),
                s.render_distance,
                s.simulation_distance,
                s.cloud_range,
            ));
        }
        ui.release();
        for expected in [
            ("fast", 8, 6, 32),
            ("fancy", 16, 12, 64),
            ("fabulous", 32, 12, 128),
        ] {
            assert!(
                seen.iter()
                    .any(|(p, r, d, c)| (p.as_str(), *r, *d, *c) == expected),
                "{expected:?} in {seen:?}"
            );
        }
    }

    #[test]
    fn gui_scale_cycle_handles_reverse_and_out_of_range_saved_values() {
        for (framebuffer, force_unicode, max) in [
            ([854, 480], false, 2),
            ([1920, 1080], false, 4),
            ([1280, 720], true, 4),
            ([3840, 2160], false, 9),
            ([320, 240], false, 1),
        ] {
            let mut s = Settings {
                force_unicode,
                ..Settings::default()
            };
            for expected in (0..=max).rev() {
                Opt::GuiScale.cycle(&mut s, true, framebuffer);
                assert_eq!(s.gui_scale, expected);
            }
            for expected in (1..=max).chain([0]) {
                Opt::GuiScale.cycle(&mut s, false, framebuffer);
                assert_eq!(s.gui_scale, expected);
            }
            s.gui_scale = u32::MAX;
            Opt::GuiScale.cycle(&mut s, false, framebuffer);
            assert_eq!(s.gui_scale, 0);
            s.gui_scale = u32::MAX;
            Opt::GuiScale.cycle(&mut s, true, framebuffer);
            assert_eq!(s.gui_scale, max - 1);
        }
        let mut s = Settings {
            gui_scale: 4,
            ..Settings::default()
        };
        // A resized window supplies a new maximum on the next interaction.
        Opt::GuiScale.cycle(&mut s, true, [854, 480]);
        assert_eq!(s.gui_scale, 1);
    }

    #[test]
    fn classic_buttons_sound_but_disabled_and_nonprimary_clicks_are_silent() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Mouse);
        let size = (480.0, 320.0);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        active: true,
                        act: Act::Cycle(_),
                        ..
                    }
                )
            })
            .unwrap();
        let (x, y) = (button.x + 1.0, button.y + 1.0);
        assert!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, true)
                .is_empty()
        );
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert!(ui.release().is_empty());
        assert!(
            ui.click(&mut s, &atlas, 0.0, 0.0, size, [854, 480], false, false)
                .is_empty()
        );
        ui.show(Page::KeyBinds);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let disabled = widgets
            .iter()
            .find(|wd| matches!(wd.kind, WKind::Button { active: false, .. }))
            .unwrap();
        assert!(
            ui.click(
                &mut s,
                &atlas,
                disabled.x + 1.0,
                disabled.y + 1.0,
                size,
                [854, 480],
                false,
                false
            )
            .is_empty()
        );
    }

    #[test]
    fn classic_sliders_sound_once_on_release_including_unchanged_values() {
        let atlas = atlas();
        let size = (480.0, 320.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Sound);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let slider = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Slider {
                        opt: Opt::Volume(0),
                        ..
                    }
                )
            })
            .unwrap();
        let (x, y) = (slider.x + slider.w - 1.0, slider.y + 1.0);
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::SliderDrag]
        );
        assert_eq!(s.master_volume, 1.0);
        assert_eq!(ui.release(), vec![Event::ButtonClick, Event::Changed]);
        assert!(ui.release().is_empty());
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::SliderDrag]
        );
        for cx in [-100.0, 250.0, 1000.0] {
            assert_eq!(
                ui.click(&mut s, &atlas, cx, -100.0, size, [854, 480], true, false),
                vec![Event::SliderDrag, Event::Volume(0, s.master_volume)]
            );
        }
        assert_eq!(ui.release(), vec![Event::ButtonClick, Event::Changed]);
        assert!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], true, false)
                .is_empty()
        );
    }

    #[test]
    fn a_moved_volume_slider_reports_its_category_and_value() {
        let atlas = atlas();
        let size = (480.0, 320.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Sound);
        let hostile = SOUND_SOURCES.iter().position(|n| *n == "hostile").unwrap();
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let slider = widgets
            .iter()
            .find(|wd| matches!(wd.kind, WKind::Slider { opt: Opt::Volume(i), .. } if i == hostile))
            .unwrap();
        let y = slider.y + 1.0;
        let x = slider.x + 4.0 + (slider.w - 8.0) * 0.5;
        let events = ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        let volume = s.volumes[hostile];
        assert!((volume - 0.5).abs() < 1e-3, "{volume}");
        assert_eq!(
            events,
            vec![Event::SliderDrag, Event::Volume(hostile, volume)]
        );
        // OptionInstance.set: an unchanged value runs no callback.
        assert_eq!(
            ui.click(&mut s, &atlas, x, -50.0, size, [854, 480], true, false),
            vec![Event::SliderDrag]
        );
    }

    #[test]
    fn classic_sliders_follow_the_pointer_and_snap_on_release() {
        let atlas = atlas();
        let size = (480.0, 320.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Sound);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let slider = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Slider {
                        opt: Opt::Volume(0),
                        ..
                    }
                )
            })
            .unwrap();
        let (x, y) = (slider.x + 4.0 + (slider.w - 8.0) * 0.3, slider.y + 1.0);
        ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        let raw = ui::slider_value(slider.x, slider.w, x);
        // Held: the handle stays under the pointer whatever the stepped value.
        assert_eq!(ui.slider_shown(Opt::Volume(0), 0.25), raw);
        assert_eq!(ui.slider_shown(Opt::Volume(1), 0.25), 0.25);
        ui.click(
            &mut s,
            &atlas,
            x + 10.0,
            -50.0,
            size,
            [854, 480],
            true,
            false,
        );
        let raw = ui::slider_value(slider.x, slider.w, x + 10.0);
        assert_eq!(ui.slider_shown(Opt::Volume(0), 0.25), raw);
        ui.release();
        assert_eq!(ui.slider_shown(Opt::Volume(0), 0.25), 0.25);
        // Render distance applies late (applyValueImmediately = false) and
        // keeps its position until then, even once released.
        ui.slider_value = Some((Opt::RenderDistance, 0.51, Instant::now()));
        assert_eq!(ui.slider_shown(Opt::RenderDistance, 0.5), 0.51);
        ui.slider_value = Some((
            Opt::RenderDistance,
            0.51,
            Instant::now() - std::time::Duration::from_millis(600),
        ));
        assert_eq!(ui.slider_shown(Opt::RenderDistance, 0.5), 0.5);
    }

    #[test]
    fn classic_language_rows_and_text_fields_are_silent() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi {
            languages: languages(),
            ..Default::default()
        };
        ui.show(Page::Language);
        let size = (480.0, 320.0);
        let (widgets, top, bottom, _) = ui.layout(&s, size.0, size.1);
        let row = widgets
            .iter()
            .find(|wd| {
                matches!(wd.kind, WKind::LanguageRow { .. }) && wd.y >= top && wd.y + wd.h <= bottom
            })
            .unwrap();
        assert!(
            ui.click(
                &mut s,
                &atlas,
                row.x + 1.0,
                row.y + 1.0,
                size,
                [854, 480],
                false,
                false
            )
            .is_empty()
        );
        assert!(ui.release().is_empty());
        let search = ui.language_search.clone();
        assert!(
            ui.click(
                &mut s,
                &atlas,
                search.x + 1.0,
                search.y + 1.0,
                size,
                [854, 480],
                false,
                false
            )
            .is_empty()
        );
    }

    /// `LanguageSelectionList.Entry.keyPressed`: the selection key picks the
    /// row's language and finishes the screen in one press (`onDone`), so the
    /// page is gone after Enter and the language is already applied.
    #[test]
    fn the_selection_key_picks_a_language_and_finishes_the_page() {
        use winit::keyboard::KeyCode;
        let atlas = atlas();
        let rows = languages();
        let code = {
            let s = Settings::default();
            let mut ui = OptionsUi {
                languages: rows.clone(),
                ..Default::default()
            };
            ui.size = (480.0, 320.0);
            ui.show(Page::Language);
            let (widgets, ..) = ui.layout(&s, 480.0, 320.0);
            widgets
                .iter()
                .find_map(|wd| match &wd.kind {
                    WKind::LanguageRow { code, .. } => Some(code.clone()),
                    _ => None,
                })
                .expect("a language row")
        };
        for key in [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space] {
            let mut s = Settings::default();
            assert_ne!(s.language, code, "the row starts unchosen");
            let mut ui = OptionsUi {
                languages: rows.clone(),
                ..Default::default()
            };
            ui.size = (480.0, 320.0);
            ui.show(Page::Language);
            ui.focus = Some(FocusId::Lang(code.clone()));
            ui.focus_from_keyboard = true;
            let events = ui.key(&mut s, &atlas, key, None);
            assert_eq!(s.language, code, "{key:?} applies the row's language");
            assert!(events.contains(&Event::Language(code.clone())), "{key:?}");
            assert_eq!(ui.page(), Page::Main, "{key:?} finishes the language page");
        }
    }

    #[test]
    fn language_search_hint_does_not_overlap_the_focused_caret() {
        let atlas = atlas();
        let settings = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Language);
        let draw_hint = |ui: &mut OptionsUi| {
            let mut batch = HudBatch::scratch([960, 640]);
            ui.draw_test_frame(
                &settings,
                NONE,
                &mut batch,
                &atlas,
                (-1.0, -1.0),
                &mut |_, _| {},
            );
            let search = &ui.language_search;
            batch.vertices.iter().any(|v| {
                v.color == rgba(170, 170, 170, 255)
                    && v.pos[0] >= search.text_x()
                    && v.pos[0] < search.x + search.width
                    && v.pos[1] >= search.text_y()
                    && v.pos[1] < search.y + search.height
            })
        };
        ui.language_search.focused = false;
        assert!(draw_hint(&mut ui));
        ui.language_search.focused = true;
        assert!(!draw_hint(&mut ui));
        ui.language_search.focused = false;
        ui.language_search.set_value("english");
        assert!(!draw_hint(&mut ui));
        ui.language_search.set_value("");
        assert!(draw_hint(&mut ui));
    }

    fn languages() -> Vec<LanguageInfo> {
        (0..30)
            .map(|i| LanguageInfo {
                code: format!("language_{i}"),
                name: format!("Language {i}"),
                region: String::new(),
                bidirectional: false,
            })
            .collect()
    }

    #[test]
    fn classic_scroll_stops_at_both_limits_before_layout() {
        let s = Settings::default();
        let size = (480.0, 120.0);
        for page in [Page::KeyBinds, Page::Chat, Page::Sound, Page::Language] {
            let mut ui = OptionsUi {
                languages: languages(),
                ..Default::default()
            };
            ui.show(page);
            let (_, top, bottom, content) = ui.layout(&s, size.0, size.1);
            let max = content - (bottom - top);
            assert!(max > 4.5, "{page:?}");
            for _ in 0..3 {
                ui.scroll_at(&s, size, (240.0, 60.0), 1000.0);
                assert_eq!(ui.scroll, 0.0, "{page:?}");
            }
            for _ in 0..3 {
                ui.scroll_at(&s, size, (240.0, 60.0), -1000.0);
                assert_eq!(ui.scroll, max, "{page:?}");
            }
            ui.scroll_at(&s, size, (240.0, 60.0), 0.25);
            assert_eq!(ui.scroll, max - 4.5, "{page:?}");
            ui.scroll_at(&s, size, (240.0, 60.0), 1000.0);
            ui.scroll_at(&s, size, (240.0, 60.0), -0.25);
            assert_eq!(ui.scroll, 4.5, "{page:?}");
        }
    }

    #[test]
    fn partially_visible_keybind_rows_are_clipped_and_clickable() {
        let mut atlas = atlas();
        let button = crate::hud::Rect {
            u0: 0.25,
            v0: 0.25,
            u1: 0.5,
            v1: 0.5,
            w: 20,
            h: 20,
        };
        for name in ["button", "button_disabled", "button_highlighted"] {
            atlas
                .sprites
                .insert(format!("gui/sprites/widget/{name}"), button);
        }
        for above in [true, false] {
            let mut s = Settings::default();
            let mut ui = OptionsUi::default();
            ui.show(Page::KeyBinds);
            let mut batch = HudBatch::scratch([480, 240]);
            let size = (batch.width, batch.height);
            let (widgets, top, bottom, _) = ui.layout(&s, size.0, size.1);
            let row = widgets
                .iter()
                .filter(|w| {
                    matches!(
                        w.kind,
                        WKind::Button {
                            act: Act::Key(_),
                            ..
                        }
                    )
                })
                .nth(10)
                .unwrap();
            let WKind::Button {
                act: Act::Key(key), ..
            } = row.kind
            else {
                unreachable!()
            };
            let row_y = if above { top - 5.0 } else { bottom - 16.0 };
            ui.scroll = row.y - row_y;
            let (x, width, height) = (row.x, row.w, row.h);
            ui.draw_test_frame(&s, NONE, &mut batch, &atlas, (-1.0, -1.0), &mut |_, _| {});
            let vertices: Vec<_> = batch
                .vertices
                .iter()
                .filter(|v| {
                    (0.25..=0.5).contains(&v.uv[0])
                        && (0.25..=0.5).contains(&v.uv[1])
                        && v.pos[0] >= x
                        && v.pos[0] <= x + width
                        && v.pos[1] >= row_y
                        && v.pos[1] <= row_y + height
                })
                .collect();
            assert!(!vertices.is_empty());
            let lo = vertices
                .iter()
                .map(|v| v.pos[1])
                .fold(f32::INFINITY, f32::min);
            let hi = vertices
                .iter()
                .map(|v| v.pos[1])
                .fold(f32::NEG_INFINITY, f32::max);
            assert_eq!(lo, row_y.max(top));
            assert_eq!(hi, (row_y + height).min(bottom));
            let hidden_y = if above {
                row_y + 1.0
            } else {
                row_y + height - 1.0
            };
            assert!(
                ui.click(
                    &mut s,
                    &atlas,
                    x + 1.0,
                    hidden_y,
                    size,
                    [480, 240],
                    false,
                    false
                )
                .is_empty()
            );
            assert_eq!(ui.selected_key, None);
            assert_eq!(
                ui.click(
                    &mut s,
                    &atlas,
                    x + 1.0,
                    (lo + hi) / 2.0,
                    size,
                    [480, 240],
                    false,
                    false
                ),
                vec![Event::ButtonClick]
            );
            assert_eq!(ui.selected_key, Some(key));
        }
    }

    #[test]
    fn classic_scrollbar_drag_is_bounded_silent_and_stops_on_release() {
        let atlas = atlas();
        let size = (480.0, 160.0);
        for page in [Page::KeyBinds, Page::Language, Page::Chat] {
            let mut s = Settings::default();
            let mut ui = OptionsUi {
                languages: languages(),
                ..Default::default()
            };
            ui.show(page);
            let (_, top, bottom, content) = ui.layout(&s, size.0, size.1);
            let max = content - (bottom - top);
            assert!(max > 0.0, "{page:?}");
            let x = ui.scrollbar_x(size.0) + 2.0;
            let (_, thumb) = ui::scrollbar_thumb(top, bottom, content, ui.scroll).unwrap();
            let y = top + thumb / 2.0;
            assert!(
                ui.click(&mut s, &atlas, x, y, size, [960, 480], false, true)
                    .is_empty()
            );
            assert_eq!(ui.scrollbar_drag_y, None);
            assert!(
                ui.click(&mut s, &atlas, x, y, size, [960, 480], false, false)
                    .is_empty()
            );
            assert_eq!(ui.scrollbar_drag_y, Some(y));
            let delta = 5.0;
            assert!(
                ui.click(
                    &mut s,
                    &atlas,
                    x - 100.0,
                    y + delta,
                    size,
                    [960, 480],
                    true,
                    false
                )
                .is_empty()
            );
            assert!((ui.scroll - delta * max / (bottom - top - thumb)).abs() < 0.001);
            for (y, expected) in [(bottom + 100.0, max), (top - 100.0, 0.0)] {
                assert!(
                    ui.click(&mut s, &atlas, x, y, size, [960, 480], true, false)
                        .is_empty()
                );
                assert!((ui.scroll - expected).abs() < 0.001, "{page:?}");
            }
            assert!(ui.release().is_empty());
            assert_eq!(ui.scrollbar_drag_y, None);
            assert!(
                ui.click(
                    &mut s,
                    &atlas,
                    x,
                    bottom + 100.0,
                    size,
                    [960, 480],
                    true,
                    false
                )
                .is_empty()
            );
            assert_eq!(ui.scroll, 0.0);
            assert_eq!(s.keys, Settings::default().keys);
            ui.click(&mut s, &atlas, x, top + 1.0, size, [960, 480], false, false);
            assert!(ui.scrollbar_drag_y.is_some());
            ui.show(Page::Mouse);
            assert_eq!(ui.scrollbar_drag_y, None);
        }
    }

    #[test]
    fn extras_and_vanilla_bindings_accept_mouse_buttons() {
        use crate::extras::{Extras, SORT_KEY};
        use winit::event::MouseButton;
        for button in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
        ] {
            for name in [SORT_KEY, "key.jump"] {
                let mut ui = OptionsUi::default();
                let mut s = Settings::default();
                ui.selected_key = Some(name);
                assert_eq!(ui.bind_mouse(&mut s, button), vec![Event::Changed]);
                assert_eq!(ui.selected_key, None);
                let value = keybinds::mouse_name(button);
                match name {
                    SORT_KEY => assert_eq!(s.extras.sort_key, value),
                    _ => assert_eq!(s.keys.get(name), value),
                }
                assert_eq!(Extras::parse(&s.extras.serialize()), s.extras);
                if name != "key.jump" {
                    assert_eq!(s.keys, Settings::default().keys);
                }
                assert!(ui.bind_mouse(&mut s, button).is_empty());
            }
        }
    }

    #[test]
    fn horizon_extra_mouse_binding_consumes_the_click() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Extras);
        for (right, expected) in [(false, "key.mouse.left"), (true, "key.mouse.right")] {
            ui.selected_key = Some(crate::extras::SORT_KEY);
            assert_eq!(
                ui.click(
                    &mut s,
                    &atlas,
                    2.0,
                    2.0,
                    (480.0, 240.0),
                    [960, 480],
                    false,
                    right
                ),
                vec![Event::Changed]
            );
            assert_eq!(s.extras.sort_key, expected);
            assert_eq!(ui.selected_key, None);
            assert_eq!(ui.page(), Page::Extras);
        }
    }

    #[test]
    fn key_rebinding_takes_precedence_over_scrollbar_dragging() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        ui.selected_key = Some("key.jump");
        let x = ui.scrollbar_x(480.0) + 2.0;
        assert_eq!(
            ui.click(
                &mut s,
                &atlas,
                x,
                50.0,
                (480.0, 240.0),
                [960, 480],
                false,
                false
            ),
            vec![Event::Changed]
        );
        assert_eq!(s.keys.get("key.jump"), "key.mouse.left");
        assert_eq!(ui.scrollbar_drag_y, None);
        assert!(ui.release().is_empty());
    }

    /// The `Act::Key` rows of the Key Binds page, all of them on one tall screen.
    fn key_bind_rows(ui: &mut OptionsUi, s: &Settings) -> Vec<&'static str> {
        let (widgets, _, _, _) = ui.layout(s, 480.0, 8000.0);
        widgets
            .iter()
            .filter_map(|w| match &w.kind {
                WKind::Button {
                    act: Act::Key(name),
                    ..
                } => Some(*name),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn key_binds_list_the_emote_key_and_escape_unbinds_it() {
        // `key.emote` is Horizon's own (`HORIZON_MAPPINGS`, kept in horizon-extras.txt). #18361
        let atlas = atlas();
        let dir = std::env::temp_dir().join(format!(
            "horizon-key-binds-emote-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let options = dir.join("options.txt");
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        assert!(key_bind_rows(&mut ui, &s).contains(&"key.emote"));
        // Another key put on B warns on the emote row.
        s.keys.set("key.jump", "key.keyboard.b");
        let warned = |s: &Settings| {
            !key_conflicts(
                s,
                "",
                "key.emote",
                s.keys.get("key.emote"),
                0,
                crate::mod_list::KeyConflictContext::Universal,
                s.keys.is_default("key.emote"),
            )
            .is_empty()
        };
        assert!(warned(&s));
        s.keys.reset_all();
        assert!(!warned(&s));
        // Click the row, then Escape: "Not Bound".
        let (widgets, _, _, _) = ui.layout(&s, 480.0, 8000.0);
        let row = widgets
            .iter()
            .find(|w| {
                matches!(
                    w.kind,
                    WKind::Button {
                        act: Act::Key("key.emote"),
                        ..
                    }
                )
            })
            .unwrap();
        let (x, y) = (row.x + row.w / 2.0, row.y + row.h / 2.0);
        assert_eq!(
            ui.click(
                &mut s,
                &atlas,
                x,
                y,
                (480.0, 8000.0),
                [480, 8000],
                false,
                false
            ),
            vec![Event::ButtonClick]
        );
        assert_eq!(ui.selected_key, Some("key.emote"));
        assert_eq!(
            ui.key(&mut s, &atlas, winit::keyboard::KeyCode::Escape, None),
            vec![Event::Changed]
        );
        assert_eq!(s.keys.get("key.emote"), "key.keyboard.unknown");
        // Saved to horizon-extras.txt, options.txt stays vanilla's, and a restart keeps it.
        s.save(&options);
        let extras = std::fs::read_to_string(dir.join(crate::extras::FILE)).unwrap();
        assert!(
            extras.lines().any(|l| l == "emoteKey:key.keyboard.unknown"),
            "{extras}"
        );
        assert!(!std::fs::read_to_string(&options).unwrap().contains("emote"));
        assert_eq!(
            Settings::load(&options).keys.get("key.emote"),
            "key.keyboard.unknown"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_mapping_the_game_binds_has_a_key_binds_row() {
        let s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        let rows = key_bind_rows(&mut ui, &s);
        let (widgets, _, _, _) = ui.layout(&s, 480.0, 8000.0);
        for &(name, _, _) in keybinds::all_mappings() {
            assert_eq!(rows.iter().filter(|r| **r == name).count(), 1, "{name}");
            assert!(
                widgets.iter().any(|w| matches!(
                    w.kind,
                    WKind::Button {
                        act: Act::ResetKey(n),
                        ..
                    } if n == name
                )),
                "{name} has no Reset"
            );
            // Searching for its name finds it, and only rows that match.
            let query = lang::get(name);
            ui.settings_search.value = query.clone();
            let found = key_bind_rows(&mut ui, &s);
            assert!(found.contains(&name), "{name}");
            assert!(found.len() < rows.len(), "{name}");
            assert!(
                found
                    .iter()
                    .all(|r| lang::get(r).to_lowercase().contains(&query.to_lowercase())),
                "{name}: {found:?}"
            );
            ui.settings_search.value.clear();
        }
        assert_eq!(rows.len(), keybinds::all_mappings().count());
    }

    #[test]
    fn classic_pages_without_overflow_do_not_scroll() {
        let s = Settings::default();
        for page in [Page::Main, Page::Font, Page::Mouse] {
            let mut ui = OptionsUi::default();
            ui.show(page);
            for amount in [-1000.0, 1000.0, -0.25] {
                ui.scroll(&s, (480.0, 720.0), amount);
                assert_eq!(ui.scroll, 0.0, "{page:?}");
            }
        }
    }

    #[test]
    fn classic_resize_positions_rows_at_the_clamped_offset() {
        let s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::KeyBinds);
        ui.scroll(&s, (480.0, 120.0), -1000.0);
        assert!(ui.scroll > 0.0);
        let (widgets, _, _, _) = ui.layout(&s, 480.0, 4000.0);
        assert_eq!(ui.scroll, 0.0);
        let (expected, _, _, _) = ui.layout(&s, 480.0, 4000.0);
        assert_eq!(
            widgets.iter().map(|w| w.y).collect::<Vec<_>>(),
            expected.iter().map(|w| w.y).collect::<Vec<_>>()
        );
    }

    #[test]
    fn language_centering_and_filtering_use_bounded_row_positions() {
        let s = Settings {
            language: "language_29".into(),
            ..Default::default()
        };
        let mut ui = OptionsUi {
            languages: languages(),
            ..Default::default()
        };
        ui.show(Page::Language);
        let (widgets, top, bottom, content) = ui.layout(&s, 480.0, 240.0);
        assert_eq!(ui.scroll, content - (bottom - top));
        let (expected, _, _, _) = ui.layout(&s, 480.0, 240.0);
        assert_eq!(
            widgets.iter().map(|w| w.y).collect::<Vec<_>>(),
            expected.iter().map(|w| w.y).collect::<Vec<_>>()
        );
        ui.language_search.set_value("language_29");
        let (widgets, top, _, _) = ui.layout(&s, 480.0, 240.0);
        assert_eq!(ui.scroll, 0.0);
        assert_eq!(widgets.iter().find(|w| w.list).unwrap().y, top + 2.0);
    }

    #[test]
    fn title_shortcuts_initialize_pages_and_return_directly_to_the_title() {
        let mut ui = OptionsUi::default();
        let mut s = Settings::default();
        for page in [Page::Accessibility, Page::Language] {
            ui.language_choice = Some("de_de".into());
            ui.language_search.set_value("old query");
            ui.open_at(false, page);
            assert_eq!(ui.page(), page);
            assert!(!ui.in_world);
            if page == Page::Language {
                assert_eq!(ui.language_choice, None);
                assert!(ui.language_search.value.is_empty());
                assert!(ui.center_language);
            }
            assert!(ui.back(&mut s).contains(&Event::Close));
            assert_eq!(s.language, "en_us");
            ui.open(false);
            ui.show(page);
            assert!(!ui.back(&mut s).contains(&Event::Close));
            assert_eq!(ui.page(), Page::Main);
        }
        ui.open_at(false, Page::Language);
        ui.language_choice = Some("de_de".into());
        let events = ui.back(&mut s);
        assert!(events.contains(&Event::Language("de_de".into())));
        assert!(events.contains(&Event::Close));
        assert_eq!(s.language, "de_de");
    }

    /// An Extras or PvP & HUD label wider than half a row takes the whole row, so every label
    /// fits its button: "Keep channels for UI sounds: Off" did not.
    #[test]
    fn pvp_labels_fit_their_buttons() {
        // Vanilla's font: 6 px a glyph, a few narrower ones.
        let width = |t: &str| {
            t.chars()
                .map(|c| match c {
                    'i' | '\'' | ':' | '.' | ',' | '!' => 2.0,
                    'l' => 3.0,
                    ' ' | 't' | 'I' => 4.0,
                    'f' | 'k' => 5.0,
                    _ => 6.0,
                })
                .sum::<f32>()
        };
        let s = Settings::default();
        let mut ui = OptionsUi::default();
        {
            ui.stack = vec![Page::Main, Page::Pvp];
            ui.wide_extras = wide_extras(&s, width);
            let rows = ui.list_rows(&s);
            let buttons: Vec<&Widget> = rows
                .iter()
                .flat_map(|r| match r {
                    Row::Buttons(a, b) => std::iter::once(a).chain(b.as_ref()).collect(),
                    _ => Vec::new(),
                })
                .collect();
            for b in &buttons {
                let WKind::Button { label, .. } = &b.kind else {
                    continue;
                };
                let label = label.plain();
                assert!(width(&label) <= b.w - 4.0, "{label} on {}", b.w);
            }
            // Short ones keep vanilla's two to a row.
            assert!(buttons.iter().any(|b| b.w == 150.0));
        }
    }

    /// Every setting a player reaches, from the Options screen through every button that opens
    /// a page, is in one place, and every page has one way in. Vanilla's own repeats stay as
    /// vanilla has them; the graphics screen stands for Video Settings, so the vanilla video
    /// options it shows count as Video Settings' (Menu Background Blur is in both of
    /// vanilla's). Vanilla's Video Settings rows are all on the graphics screen.
    #[test]
    fn every_setting_and_page_is_reached_from_one_place() {
        use std::collections::{BTreeMap, BTreeSet};
        let mut s = Settings::default();
        // The Music page shows once its extra is on.
        s.extras.music_page = true;
        let mut ui = OptionsUi::default();
        let mut places: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut ways_in: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut put = |id: String, page: &str| {
            places.entry(id).or_default().insert(page.to_owned());
        };
        // The graphics screen, drawn by `graphics_ui`.
        let mut graphics_rows = BTreeSet::new();
        for (page, groups) in crate::graphics_ui::rows() {
            for row in groups.into_iter().flat_map(|(_, rows)| rows) {
                use crate::graphics_ui::{H, Item};
                let id = match row.item {
                    // Vanilla's Graphics API button sets the same setting.
                    Item::Horizon(H::GraphicsApi) => "graphics-api".to_owned(),
                    Item::Horizon(H::ShaderPacks) => {
                        ways_in
                            .entry(format!("{:?}", Page::ShaderPacks))
                            .or_default()
                            .insert(format!("Graphics/{page:?}"));
                        continue;
                    }
                    Item::Vanilla(o) => format!("{o:?}"),
                    Item::Horizon(h) => format!("graphics:{h:?}"),
                    Item::Extra(e) => format!("extra:{e:?}"),
                    // Benchmark actions and measurements are not settings.
                    Item::Benchmark(_) => continue,
                };
                graphics_rows.insert(id.clone());
                put(id, "Graphics");
            }
        }
        // Every page from the Options screen, through its buttons.
        let mut seen = BTreeSet::new();
        let mut todo = vec![Page::Main];
        while let Some(page) = todo.pop() {
            if !seen.insert(format!("{page:?}")) {
                continue;
            }
            ui.stack = vec![page];
            let (widgets, _, _, _) = ui.layout(&s, 427.0, 4000.0);
            let name = format!("{page:?}");
            for w in &widgets {
                let id = match &w.kind {
                    WKind::Slider { opt, .. } => format!("{opt:?}"),
                    WKind::Button { act, .. } => match act {
                        Act::Cycle(Opt::GraphicsBackend) => "graphics-api".to_owned(),
                        Act::Cycle(opt) => format!("{opt:?}"),
                        Act::Extra(e) => format!("extra:{e:?}"),
                        Act::PvpPreset => "pvp-preset".to_owned(),
                        Act::Push(to) => {
                            ways_in
                                .entry(format!("{to:?}"))
                                .or_default()
                                .insert(name.clone());
                            // The graphics screen's pages are one screen, listed above.
                            if OptionsUi::graphics_page(*to).is_none() {
                                todo.push(*to);
                            }
                            continue;
                        }
                        _ => continue,
                    },
                    _ => continue,
                };
                put(id, &name);
            }
        }
        // Vanilla's own: the same option on two of its screens.
        let vanilla_repeats: BTreeMap<&str, &[&str]> = [
            ("MenuBlur", &["Accessibility", "Graphics"][..]),
            ("FovEffects", &["Accessibility", "Graphics"][..]),
            ("ShowSubtitles", &["Accessibility", "Sound"][..]),
            ("Narrator", &["Accessibility", "Chat"][..]),
            ("ChatOpacity", &["Accessibility", "Chat"][..]),
            ("TextBackgroundOpacity", &["Accessibility", "Chat"][..]),
            ("ChatLineSpacing", &["Accessibility", "Chat"][..]),
        ]
        .into();
        for (id, pages) in &places {
            let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
            match vanilla_repeats.get(id.as_str()) {
                Some(expected) => assert_eq!(&pages, expected, "{id}"),
                None => assert_eq!(pages.len(), 1, "{id} is on {pages:?}"),
            }
        }
        // AccessibilityOptionsScreen links Controls, as vanilla's does.
        for (page, from) in &ways_in {
            let from: Vec<&str> = from.iter().map(String::as_str).collect();
            match page.as_str() {
                "Controls" => assert_eq!(from, ["Accessibility", "Main"]),
                _ => assert_eq!(from.len(), 1, "{page} opens from {from:?}"),
            }
        }
        assert_eq!(
            ways_in.get("ShaderPacks").map(|f| f.len()),
            Some(1),
            "{ways_in:?}"
        );
        assert!(
            !seen.contains("Video"),
            "vanilla's own layout has no way in"
        );
        // Every row of vanilla's Video Settings is on the graphics screen.
        ui.stack = vec![Page::Video];
        for row in ui.list_rows(&s) {
            let opts = match row {
                Row::Big(o) => vec![o],
                Row::Pair(a, b) => std::iter::once(a).chain(b).collect(),
                _ => Vec::new(),
            };
            for o in opts {
                let id = match o {
                    Opt::GraphicsBackend => "graphics-api".to_owned(),
                    o => format!("{o:?}"),
                };
                // macOS has one graphics API: the graphics screen leaves the row out.
                if id == "graphics-api" && cfg!(target_os = "macos") {
                    continue;
                }
                assert!(
                    graphics_rows.contains(&id),
                    "{id} is not on the graphics screen"
                );
            }
        }
    }

    #[test]
    fn horizon_settings_hang_off_options_and_reach_every_horizon_page() {
        let s = Settings::default();
        let mut ui = OptionsUi::default();
        let pushes = |ui: &mut OptionsUi| -> Vec<Page> {
            let (widgets, _, _, _) = ui.layout(&s, 427.0, 240.0);
            widgets
                .iter()
                .filter_map(|w| match &w.kind {
                    WKind::Button {
                        act: Act::Push(page),
                        active: true,
                        ..
                    } => Some(*page),
                    _ => None,
                })
                .collect()
        };
        // Vanilla's Options buttons, Horizon's two in the Telemetry and Credits slots, then
        // Credits & Attribution (WinScreen's credits).
        let main = pushes(&mut ui);
        assert_eq!(
            &main[main.len() - 3..],
            [Page::Horizon, Page::Mods, Page::Credits]
        );
        // Video Settings... is the graphics screen, as Sodium's.
        assert!(main.contains(&Page::Graphics) && !main.contains(&Page::Video));
        ui.push(Page::Horizon);
        assert_eq!(
            pushes(&mut ui),
            [
                Page::SplitSetup,
                Page::Studio,
                Page::Agent,
                Page::ModBrowser,
            ]
        );
        // No AI greys AI Agent... out and moves neither it nor the switch (#18635).
        let agent_and_switch = |ui: &mut OptionsUi, s: &Settings| {
            let (widgets, _, _, _) = ui.layout(s, 427.0, 240.0);
            widgets
                .into_iter()
                .filter_map(|w| match w.kind {
                    WKind::Button {
                        act: act @ (Act::Push(Page::Agent) | Act::Extra(crate::extras::Item::NoAi)),
                        active,
                        ..
                    } => Some((act, active, [w.x, w.y, w.w, w.h])),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut no_ai = Settings::default();
        no_ai.extras.no_ai = true;
        let off = agent_and_switch(&mut ui, &s);
        let on = agent_and_switch(&mut ui, &no_ai);
        let states = |buttons: &[(Act, bool, [f32; 4])]| -> Vec<(Act, bool)> {
            buttons
                .iter()
                .map(|(act, active, _)| (act.clone(), *active))
                .collect()
        };
        let agent = Act::Push(Page::Agent);
        let switch = Act::Extra(crate::extras::Item::NoAi);
        assert_eq!(
            states(&off),
            [(agent.clone(), true), (switch.clone(), true)]
        );
        assert_eq!(states(&on), [(agent, false), (switch, true)]);
        let places = |buttons: &[(Act, bool, [f32; 4])]| -> Vec<[f32; 4]> {
            buttons.iter().map(|b| b.2).collect()
        };
        assert_eq!(places(&on), places(&off));
        // The AI Agent page: the switch, Copy and the status the game sets.
        ui.push(Page::Agent);
        ui.agent_status = vec!["Waiting for an agent.".into()];
        let (widgets, _, _, _) = ui.layout(&s, 427.0, 240.0);
        let acts: Vec<&Act> = widgets
            .iter()
            .filter_map(|w| match &w.kind {
                WKind::Button { act, .. } => Some(act),
                _ => None,
            })
            .collect();
        assert!(acts.contains(&&Act::Extra(crate::extras::Item::AgentControl)));
        assert!(acts.contains(&&Act::CopyAgentDetails));
        ui.stack = vec![Page::Main, Page::Controls];
        assert!(pushes(&mut ui).contains(&Page::Controller));
    }

    #[test]
    fn sound_device_button_in_sound_page_and_cycles() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Sound);
        let rows = ui.list_rows(&s);
        assert!(
            rows.iter().any(|r| matches!(r, Row::Big(Opt::SoundDevice))),
            "Sound page should contain Row::Big(Opt::SoundDevice)"
        );
        assert_eq!(s.sound_device, "");
        let devices = crate::audio::output_devices();
        let count = 1 + devices.len();
        // Cycling forward 'count' times wraps around back to the initial selection ("")
        for _ in 0..count {
            Opt::SoundDevice.cycle(&mut s, false, [854, 480]);
        }
        assert_eq!(s.sound_device, "");
        // Cycling backward 'count' times also wraps around back to ""
        for _ in 0..count {
            Opt::SoundDevice.cycle(&mut s, true, [854, 480]);
        }
        assert_eq!(s.sound_device, "");
    }

    #[test]
    fn slider_keyboard_navigation_and_selection_toggle_parity() {
        use winit::keyboard::KeyCode;
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Main);
        s.fov = 70.0;

        // 1. Tab focuses the first interactive widget: FOV slider
        ui.key(&mut s, &atlas, KeyCode::Tab, None);
        assert_eq!(ui.focus, Some(FocusId::Slider(Opt::Fov)));
        assert!(
            ui.can_change_value,
            "Tab onto slider enables can_change_value (Vanilla behavior)"
        );

        // 2. Right Arrow steps FOV up to 71
        let events = ui.key(&mut s, &atlas, KeyCode::ArrowRight, None);
        assert_eq!(s.fov, 71.0);
        assert!(events.contains(&Event::Changed));

        // 3. Left Arrow steps FOV down back to 70, then 69
        ui.key(&mut s, &atlas, KeyCode::ArrowLeft, None);
        assert_eq!(s.fov, 70.0);
        ui.key(&mut s, &atlas, KeyCode::ArrowLeft, None);
        assert_eq!(s.fov, 69.0);

        // 4. Space / Enter toggles can_change_value to false
        ui.key(&mut s, &atlas, KeyCode::Space, None);
        assert!(
            !ui.can_change_value,
            "Space toggles can_change_value to false"
        );

        // 5. With can_change_value false, Left/Right arrow keys navigate focus instead of changing value!
        ui.key(&mut s, &atlas, KeyCode::ArrowRight, None);
        assert_eq!(
            s.fov, 69.0,
            "FOV must not change when can_change_value is false"
        );
        assert_ne!(
            ui.focus,
            Some(FocusId::Slider(Opt::Fov)),
            "Focus moved to next widget horizontally"
        );

        // 6. Navigate back to FOV slider with Left Arrow
        ui.key(&mut s, &atlas, KeyCode::ArrowLeft, None);
        assert_eq!(ui.focus, Some(FocusId::Slider(Opt::Fov)));
        assert!(
            !ui.can_change_value,
            "Arrow navigation onto slider keeps can_change_value false"
        );

        // 7. Space toggles can_change_value back to true
        ui.key(&mut s, &atlas, KeyCode::Enter, None);
        assert!(ui.can_change_value);
        ui.key(&mut s, &atlas, KeyCode::ArrowRight, None);
        assert_eq!(s.fov, 70.0);

        // 8. Escape closes the options page immediately, even while a slider
        // is focused for value changes.
        let events = ui.key(&mut s, &atlas, KeyCode::Escape, None);
        assert!(!ui.can_change_value);
        assert_eq!(
            ui.page(),
            Page::Main,
            "Escape must close the options page from value edit"
        );
        assert!(events.contains(&Event::Close));
    }

    #[test]
    fn escape_closes_options_with_search_focused() {
        use winit::keyboard::KeyCode;
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        ui.focus = Some(FocusId::Search);
        ui.settings_search.focused = true;

        let events = ui.key(&mut s, &atlas, KeyCode::Escape, None);
        assert!(events.contains(&Event::Changed));
        assert_eq!(ui.page(), Page::Main);
        assert_eq!(ui.focus, None);
        assert!(!ui.settings_search.focused);
    }

    #[test]
    fn slider_mouse_wheel_scrolls_list_parity() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Main);
        s.fov = 70.0;
        let size: (f32, f32) = (427.0, 240.0);
        let cx = (size.0 / 2.0_f32).floor();

        // Cursor over FOV slider (cx - 154.0, 29.0, 150.0, 20.0)
        let cursor = (cx - 100.0, 35.0);
        // In vanilla parity, mouse wheel over a slider does not change the slider value.
        ui.wheel(&mut s, size, cursor, [854, 480], 1.0);
        assert_eq!(s.fov, 70.0);

        // Sound page: Master Volume slider
        ui.show(Page::Sound);
        s.master_volume = 0.5;
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let master = widgets
            .iter()
            .find(|w| {
                matches!(
                    w.kind,
                    WKind::Slider {
                        opt: Opt::Volume(0),
                        ..
                    }
                )
            })
            .unwrap();
        let cursor = (master.x + 10.0, master.y + 10.0);
        let events = ui.wheel(&mut s, size, cursor, [854, 480], 1.0);
        assert_eq!(s.master_volume, 0.5);
        assert!(!events.iter().any(|e| matches!(e, Event::Volume(0, _))));
    }

    #[test]
    fn horizon_pages_slider_and_wheel_parity() {
        use winit::keyboard::KeyCode as K;
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();

        // 1. Extras page: with the wheel extra on, the wheel on the Sort switch cycles it
        s.extras.wheel_cycles_settings = true;
        ui.show(Page::Extras);
        let size = (480.0, 600.0);
        let cursor = ui
            .extras
            .point_at(&s, size, ExtraRow::Item(crate::extras::Item::Sort));
        assert!(!s.extras.sort);
        ui.wheel(&mut s, size, cursor, [854, 480], 1.0);
        assert!(s.extras.sort);
        ui.wheel(&mut s, size, cursor, [854, 480], 1.0);
        assert!(!s.extras.sort);

        // 2. Horizon Graphics page through OptionsUi:
        // Tab onto ChunkUpdates slider, ArrowRight adjusts value, Space toggles can_change_value
        ui.show(Page::Graphics);
        ui.graphics.show(crate::graphics_ui::Page::Performance);
        s.horizon.chunk_updates = 10;
        let chunk_updates = crate::graphics_ui::Item::Horizon(crate::graphics_ui::H::ChunkUpdates);
        ui.size = size;
        ui.framebuffer = [854, 480];

        // Tab into controls
        for _ in 0..80 {
            ui.key(&mut s, &atlas, K::Tab, None);
            if ui.graphics.focused_row() == Some(chunk_updates) {
                break;
            }
        }
        assert_eq!(ui.graphics.focused_row(), Some(chunk_updates));
        assert!(ui.graphics.changes_value());

        // Right arrow steps ChunkUpdates to 11
        let events = ui.key(&mut s, &atlas, K::ArrowRight, None);
        assert_eq!(s.horizon.chunk_updates, 11);
        assert!(events.contains(&Event::SliderDrag));

        // Space toggles can_change_value to false
        ui.key(&mut s, &atlas, K::Space, None);
        assert!(!ui.graphics.changes_value());

        // ArrowRight does not change ChunkUpdates when can_change_value is false
        ui.key(&mut s, &atlas, K::ArrowRight, None);
        assert_eq!(s.horizon.chunk_updates, 11);
    }

    /// Vanilla's wheel scrolls the list (`AbstractScrollArea.mouseScrolled`); with the
    /// extra on, a widget focused by the keyboard takes the step from anywhere on the
    /// screen. A click focuses its widget for the highlight, and honouring that focus made a
    /// clicked option toggle on every later wheel event while the list never scrolled.
    #[test]
    fn a_clicked_option_lets_the_wheel_scroll_the_list() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let framebuffer = [854, 480];
        let click_size = (427.0, 400.0);
        let (widgets, click_top, click_bottom, _) = ui.layout(&s, click_size.0, click_size.1);

        // A click leaves the widget focused for its highlight, not for the wheel.
        let wd = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        act: Act::Cycle(_),
                        ..
                    }
                ) && (!wd.list || (wd.y >= click_top && wd.y + wd.h <= click_bottom))
            })
            .expect("a visible cycle button");
        ui.click(
            &mut s,
            &atlas,
            wd.x + 5.0,
            wd.y + 5.0,
            click_size,
            framebuffer,
            false,
            false,
        );
        assert!(
            matches!(ui.focus, Some(FocusId::Cycle(_))),
            "the click focuses the cycle button it hit"
        );
        assert!(
            !ui.focus_from_keyboard,
            "a click does not leave keyboard focus"
        );

        // The wheel over the list's empty margin scrolls it at a size where the
        // page overflows, and the clicked cycle option stays put: no ButtonClick,
        // no Changed.
        let size = (427.0, 240.0);
        let (_, top, bottom, content) = ui.layout(&s, size.0, size.1);
        assert!(
            content > bottom - top,
            "the video page scrolls at this size"
        );
        let before = s.view_bobbing;
        let start = ui.scroll;
        let cursor = (2.0, (top + bottom) / 2.0);
        let events = ui.wheel(&mut s, size, cursor, framebuffer, -1.0);
        assert_eq!(s.view_bobbing, before, "the clicked option does not toggle");
        assert!(!events.contains(&Event::ButtonClick), "no click reaches it");
        assert!(!events.contains(&Event::Changed));
        assert!(ui.scroll > start, "the list scrolls down instead");

        // With the extra on, keyboard focus keeps the documented divergence: the
        // wheel steps it wherever the cursor is, even off the widget.
        s.extras.wheel_cycles_settings = true;
        ui.focus = Some(FocusId::Cycle(Opt::ViewBobbing));
        ui.focus_from_keyboard = true;
        let events = ui.wheel(&mut s, size, cursor, framebuffer, -1.0);
        assert_ne!(s.view_bobbing, before, "a keyboard-focused option cycles");
        assert!(events.contains(&Event::ButtonClick));
        assert!(events.contains(&Event::Changed));
    }

    #[test]
    fn the_wheel_scrolls_a_list_past_its_cycle_buttons_with_the_extra_off() {
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Video);
        let framebuffer = [854, 480];
        let size = (427.0, 240.0);
        let (widgets, top, bottom, content) = ui.layout(&s, size.0, size.1);
        assert!(
            content > bottom - top,
            "the video page scrolls at this size"
        );
        let (opt, over, list) = widgets
            .iter()
            .find_map(|wd| match wd.kind {
                WKind::Button {
                    act: Act::Cycle(opt),
                    ..
                } if wd.y >= top && wd.y + wd.h <= bottom => {
                    Some((opt, (wd.x + 5.0, wd.y + 5.0), wd.list))
                }
                _ => None,
            })
            .expect("a visible cycle button");

        assert!(list, "{opt:?} is a row of the video list");
        // The default, as in vanilla (#9633).
        assert!(!s.extras.wheel_cycles_settings);
        let before = format!("{s:?}");
        let start = ui.scroll;
        let events = ui.wheel(&mut s, size, over, framebuffer, -1.0);
        assert_eq!(format!("{s:?}"), before, "the hovered option stays put");
        assert!(!events.contains(&Event::Changed));
        assert!(
            ui.scroll > start,
            "the list scrolls under the cursor instead"
        );
        // Keyboard focus doesn't take the wheel either.
        ui.focus = Some(FocusId::Cycle(opt));
        ui.focus_from_keyboard = true;
        ui.wheel(&mut s, size, over, framebuffer, -1.0);
        assert_eq!(format!("{s:?}"), before);

        // On, the row under the cursor takes the step.
        s.extras.wheel_cycles_settings = true;
        let before = format!("{s:?}");
        let events = ui.wheel(&mut s, size, over, framebuffer, -1.0);
        assert_ne!(format!("{s:?}"), before, "{opt:?} cycles");
        assert!(events.contains(&Event::Changed));
    }

    #[test]
    fn options_step_slider_matches_set_slider_for_all_stepped_options() {
        let stepped_opts = [
            Opt::Fov,
            Opt::RenderDistance,
            Opt::SimulationDistance,
            Opt::MaxFps,
            Opt::CloudRange,
            Opt::EntityDistance,
            Opt::BiomeBlend,
            Opt::Preset,
            Opt::Mipmaps,
            Opt::WeatherRadius,
            Opt::ChunkFade,
            Opt::MenuBlur,
            Opt::NotificationDisplayTime,
            Opt::PadMoveDeadzone,
            Opt::PadLookDeadzone,
            Opt::PadTriggerThreshold,
            Opt::PadVibrationStrength,
            Opt::PadImpulseStrength,
            Opt::SprintWindow,
        ];
        for opt in stepped_opts {
            let steps = opt.slider_steps().expect("slider steps");
            for i in 0..steps {
                let pos = i as f32 / steps as f32;
                let mut s1 = Settings::default();
                let mut s2 = Settings::default();
                opt.set_slider(&mut s1, pos);

                opt.step_slider(&mut s1, true, 200.0);
                let next_pos = (i + 1) as f32 / steps as f32;
                opt.set_slider(&mut s2, next_pos);
                assert_eq!(
                    opt.slider_position(&s1),
                    opt.slider_position(&s2),
                    "{opt:?} forward from {i}"
                );
            }
            for i in 1..=steps {
                let pos = i as f32 / steps as f32;
                let mut s1 = Settings::default();
                let mut s2 = Settings::default();
                opt.set_slider(&mut s1, pos);

                opt.step_slider(&mut s1, false, 200.0);
                let prev_pos = (i - 1) as f32 / steps as f32;
                opt.set_slider(&mut s2, prev_pos);
                assert_eq!(
                    opt.slider_position(&s1),
                    opt.slider_position(&s2),
                    "{opt:?} backward from {i}"
                );
            }
        }
    }

    #[test]
    fn options_keyboard_space_enter_emits_button_click_for_cycle_and_default_buttons() {
        use winit::keyboard::KeyCode;
        let mut ui = OptionsUi::default();
        let mut s = Settings::default();
        let atlas = atlas();

        // 1. Focus a cycle button (e.g. Opt::ViewBobbing)
        ui.focus = Some(FocusId::Cycle(Opt::ViewBobbing));
        let events = ui.key(&mut s, &atlas, KeyCode::Space, None);
        assert!(
            events.contains(&Event::ButtonClick),
            "Space on FocusId::Cycle must emit Event::ButtonClick"
        );
        assert!(events.contains(&Event::Changed));

        let events = ui.key(&mut s, &atlas, KeyCode::Enter, None);
        assert!(
            events.contains(&Event::ButtonClick),
            "Enter on FocusId::Cycle must emit Event::ButtonClick"
        );
        assert!(events.contains(&Event::Changed));

        // 2. Focus a default/action button (e.g. Act::Done)
        ui.focus = Some(FocusId::Act(Act::Done));
        let events = ui.key(&mut s, &atlas, KeyCode::Space, None);
        assert!(
            events.contains(&Event::ButtonClick),
            "Space on FocusId::Act must emit Event::ButtonClick"
        );

        ui.focus = Some(FocusId::Act(Act::Done));
        let events = ui.key(&mut s, &atlas, KeyCode::Enter, None);
        assert!(
            events.contains(&Event::ButtonClick),
            "Enter on FocusId::Act must emit Event::ButtonClick"
        );
    }

    /// Browse Mods is on the Horizon settings page (the Mods footer has only Open Mods Folder
    /// and Back): clicking it lists the registry's mods and opens the browser.
    #[test]
    fn browse_mods_opens_the_registry_browser_from_the_horizon_page() {
        let atlas = atlas();
        let size = (960.0, 540.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Horizon);
        let (widgets, ..) = ui.layout(&s, size.0, size.1);
        let browse = widgets
            .into_iter()
            .find(|w| {
                matches!(&w.kind, WKind::Button { act, .. } if *act == Act::Push(Page::ModBrowser))
            })
            .expect("Browse Mods... on the Horizon page");
        let events = ui.click(
            &mut s,
            &atlas,
            browse.x + browse.w / 2.0,
            browse.y + browse.h / 2.0,
            size,
            [854, 480],
            false,
            false,
        );
        assert_eq!(events, vec![Event::ButtonClick, Event::BrowseMods]);
        assert_eq!(ui.page(), Page::ModBrowser);
    }

    #[test]
    fn the_music_page_button_follows_the_extra() {
        let atlas = atlas();
        let size = (960.0, 540.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Sound);
        let open = |ui: &mut OptionsUi, s: &Settings| {
            let (widgets, ..) = ui.layout(s, size.0, size.1);
            widgets.into_iter().find(
                |w| matches!(&w.kind, WKind::Button { act, .. } if *act == Act::Push(Page::Music)),
            )
        };
        // The extra is off by default: Music & Sounds is vanilla's page.
        assert!(open(&mut ui, &s).is_none());
        s.extras.music_page = true;
        assert!(open(&mut ui, &s).is_some(), "Music... once the extra is on");
        // It is the last row: scroll the list to its end before clicking it.
        ui.scroll(&s, size, -1000.0);
        let (widgets, ..) = ui.layout(&s, size.0, size.1);
        let open_button = widgets
            .into_iter()
            .find(
                |w| matches!(&w.kind, WKind::Button { act, .. } if *act == Act::Push(Page::Music)),
            )
            .expect("Music... on the Music & Sounds page");
        let events = ui.click(
            &mut s,
            &atlas,
            open_button.x + open_button.w / 2.0,
            open_button.y + open_button.h / 2.0,
            size,
            [854, 480],
            false,
            false,
        );
        assert_eq!(ui.page(), Page::Music);
        assert!(events.contains(&Event::ListMusicTracks));
    }

    #[test]
    fn the_music_page_plays_a_track_now_and_turns_tracks_off() {
        let atlas = atlas();
        let size = (960.0, 540.0);
        let mut s = Settings::default();
        let mut ui = OptionsUi {
            music_groups: vec![MusicGroup {
                label: "horizon.pages.music.overworld".into(),
                tracks: vec![
                    MusicTrack {
                        event: "minecraft:music.game".into(),
                        id: "minecraft:music/game/calm1".into(),
                    },
                    MusicTrack {
                        event: "minecraft:music.overworld.forest".into(),
                        id: "minecraft:music/game/bromeliad".into(),
                    },
                ],
            }],
            ..OptionsUi::default()
        };
        ui.show(Page::Music);
        let at = |ui: &mut OptionsUi, s: &Settings, want: &Act| {
            let (widgets, ..) = ui.layout(s, size.0, size.1);
            let w = widgets
                .into_iter()
                .find(|w| matches!(&w.kind, WKind::Button { act, .. } if act == want))
                .expect("button");
            (w.x + w.w / 2.0, w.y + w.h / 2.0)
        };
        // The left of a row plays that track now, from its own pool (a biome
        // pool's track plays from that pool).
        let calm1 = "minecraft:music/game/calm1";
        let (x, y) = at(
            &mut ui,
            &s,
            &Act::PlayMusicTrack("minecraft:music.game".into(), calm1.into()),
        );
        let events = ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        assert!(events.contains(&Event::PlayMusicTrack(
            "minecraft:music.game".into(),
            calm1.into()
        )));
        let bromeliad = "minecraft:music/game/bromeliad";
        let (x, y) = at(
            &mut ui,
            &s,
            &Act::PlayMusicTrack("minecraft:music.overworld.forest".into(), bromeliad.into()),
        );
        let events = ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        assert!(events.contains(&Event::PlayMusicTrack(
            "minecraft:music.overworld.forest".into(),
            bromeliad.into()
        )));
        // The right of a row turns it off, and the game saves that on `Changed`.
        let (x, y) = at(&mut ui, &s, &Act::MusicTrackOn(calm1.into(), true));
        let events = ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        assert!(events.contains(&Event::Changed));
        assert_eq!(s.extras.music_off, [calm1.to_owned()]);
        // And back on.
        let (x, y) = at(&mut ui, &s, &Act::MusicTrackOn(calm1.into(), false));
        let events = ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false);
        assert!(events.contains(&Event::Changed));
        assert!(s.extras.music_off.is_empty());
    }

    #[test]
    fn options_cycle_button_cycles_forward_and_shift_click_cycles_backward_with_wrapping() {
        let atlas = atlas();
        let mut s = Settings::default();
        let mut ui = OptionsUi::default();
        ui.show(Page::Chat);
        let size = (480.0, 480.0);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        active: true,
                        act: Act::Cycle(Opt::ChatVisibility),
                        ..
                    }
                )
            })
            .expect("ChatVisibility must be a cycle button");
        let (x, y) = (button.x + 1.0, button.y + 1.0);

        // Initial chat_visibility is 0
        assert_eq!(s.chat_visibility, 0);

        // 1. Feature without shift (normal click): cycles forward (+1)
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 1);

        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 2);

        // 3. Wrap-around forward (at max value, normal click wraps to min / 0)
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 0);

        // 4. Wrap-around backward (at min / 0, shift-click wraps to max)
        ui.shift = true;
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 2);

        // 2. Feature with shift: cycles backward (-1)
        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 1);

        assert_eq!(
            ui.click(&mut s, &atlas, x, y, size, [854, 480], false, false),
            vec![Event::ButtonClick, Event::Changed]
        );
        assert_eq!(s.chat_visibility, 0);
        ui.shift = false;

        // Also test Opt::Particles on Page::Video
        ui.show(Page::Video);
        let (widgets, _, _, _) = ui.layout(&s, size.0, size.1);
        let button = widgets
            .iter()
            .find(|wd| {
                matches!(
                    wd.kind,
                    WKind::Button {
                        active: true,
                        act: Act::Cycle(Opt::Particles),
                        ..
                    }
                )
            })
            .expect("Particles must be a cycle button");
        let (px, py) = (button.x + 1.0, button.y + 1.0);

        // Initial particles is 0
        assert_eq!(s.particles, 0);

        // Forward
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 1);
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 2);
        // Wrap forward
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 0);

        // Wrap backward with shift
        ui.shift = true;
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 2);
        // Backward with shift
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 1);
        ui.click(&mut s, &atlas, px, py, size, [854, 480], false, false);
        assert_eq!(s.particles, 0);
        ui.shift = false;
    }
}

fn preset_from_slider(v: f32) -> usize {
    let v = if v >= 1.0 { 0.99999 } else { v };
    ((v * 4.0).floor() as usize).min(3)
}
#[cfg(test)]
#[path = "options_ui_graphics_tests.rs"]
mod graphics_tests;
#[path = "options_ui_pages.rs"]
pub(crate) mod pages;
#[cfg(test)]
mod tests;
