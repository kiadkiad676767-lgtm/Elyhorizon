use crate::i18n::{self, Key};
use crate::preferences::{ModSetting, Preferences};
use gpui::{
    ClickEvent, Context, Div, InteractiveElement, PathPromptOptions, Render,
    StatefulInteractiveElement, Window, div, img, prelude::*, px, rgb,
};
use std::process::Command;

const GOLD: u32 = 0xc8a568;
const DARK_PAGE: u32 = 0x11151a;
const DARK_PANEL: u32 = 0x191e24;
const DARK_RAISED: u32 = 0x20262d;
const DARK_BORDER: u32 = 0x303741;
const LIGHT_PAGE: u32 = 0xf6f3eb;
const LIGHT_PANEL: u32 = 0xffffff;
const LIGHT_RAISED: u32 = 0xe9e3d7;
const LIGHT_BORDER: u32 = 0xd8d0c3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    Mods,
    Settings,
}

pub struct Launcher {
    page: Page,
    preferences: Preferences,
    notice: Option<String>,
}

impl Launcher {
    pub fn new(initial: Result<Preferences, String>) -> Self {
        let (preferences, notice) = match initial {
            Ok(preferences) => (preferences, None),
            Err(error) => (Preferences::default(), Some(error)),
        };
        Self {
            page: Page::Play,
            preferences,
            notice,
        }
    }

    fn is_dark(&self) -> bool {
        self.preferences.dark_appearance
    }

    fn page_background(&self) -> u32 {
        if self.is_dark() {
            DARK_PAGE
        } else {
            LIGHT_PAGE
        }
    }

    fn panel_background(&self) -> u32 {
        if self.is_dark() {
            DARK_PANEL
        } else {
            LIGHT_PANEL
        }
    }

    fn raised_background(&self) -> u32 {
        if self.is_dark() {
            DARK_RAISED
        } else {
            LIGHT_RAISED
        }
    }

    fn border_color(&self) -> u32 {
        if self.is_dark() {
            DARK_BORDER
        } else {
            LIGHT_BORDER
        }
    }

    fn ink(&self) -> u32 {
        if self.is_dark() { 0xeef0f2 } else { 0x24211c }
    }

    fn muted(&self) -> u32 {
        if self.is_dark() { 0x929ca8 } else { 0x6a6258 }
    }

    fn save_preferences(&mut self, preferences: Preferences) {
        match preferences.save() {
            Ok(()) => {
                self.preferences = preferences;
                self.notice = None;
            }
            Err(error) => {
                self.notice = Some(i18n::trf(Key::SettingsSaveFailed, &[("error", &error)]));
            }
        }
    }

    fn choose_executable(&mut self, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(i18n::tr(Key::ChooseExecutable).into()),
        });

        cx.spawn(async move |this, cx| match selection.await {
            Ok(Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let _ = this.update(cx, move |this, cx| {
                    if !path.is_file() {
                        this.notice = Some(i18n::trf(
                            Key::InvalidExecutable,
                            &[("path", &path.display().to_string())],
                        ));
                    } else {
                        let mut preferences = this.preferences.clone();
                        preferences.client_executable = Some(path.clone());
                        this.save_preferences(preferences);
                        if this.notice.is_none() {
                            this.notice = Some(i18n::trf(
                                Key::SelectedPath,
                                &[("path", &path.display().to_string())],
                            ));
                        }
                    }
                    cx.notify();
                });
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => {
                let message = i18n::trf(Key::PickerFailed, &[("error", &error.to_string())]);
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(message);
                    cx.notify();
                });
            }
            Err(error) => {
                let message = i18n::trf(Key::PickerFailed, &[("error", &error.to_string())]);
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(message);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn choose_game_directory(&mut self, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(i18n::tr(Key::ChooseGameDirectory).into()),
        });

        cx.spawn(async move |this, cx| match selection.await {
            Ok(Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let _ = this.update(cx, move |this, cx| {
                    if !path.is_dir() {
                        this.notice = Some(i18n::trf(
                            Key::InvalidGameDirectory,
                            &[("path", &path.display().to_string())],
                        ));
                    } else {
                        let mut preferences = this.preferences.clone();
                        preferences.game_directory = Some(path.clone());
                        this.save_preferences(preferences);
                        if this.notice.is_none() {
                            this.notice = Some(i18n::trf(
                                Key::SelectedGameDirectory,
                                &[("path", &path.display().to_string())],
                            ));
                        }
                    }
                    cx.notify();
                });
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => {
                let message = i18n::trf(
                    Key::GameDirectoryPickerFailed,
                    &[("error", &error.to_string())],
                );
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(message);
                    cx.notify();
                });
            }
            Err(error) => {
                let message = i18n::trf(
                    Key::GameDirectoryPickerFailed,
                    &[("error", &error.to_string())],
                );
                let _ = this.update(cx, |this, cx| {
                    this.notice = Some(message);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn launch_client(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.preferences.client_executable.clone() else {
            self.notice = Some(i18n::tr(Key::SelectExecutableFirst).to_owned());
            cx.notify();
            return;
        };
        if !path.is_file() {
            self.notice = Some(i18n::trf(
                Key::InvalidExecutable,
                &[("path", &path.display().to_string())],
            ));
            cx.notify();
            return;
        }

        let mut command = Command::new(&path);
        if let Some(directory) = self.preferences.game_directory.as_ref() {
            if !directory.is_dir() {
                self.notice = Some(i18n::trf(
                    Key::InvalidGameDirectory,
                    &[("path", &directory.display().to_string())],
                ));
                cx.notify();
                return;
            }
            command.current_dir(directory);
        }

        match command.spawn() {
            Ok(_) => self.notice = Some(i18n::tr(Key::ClientStarted).to_owned()),
            Err(error) => {
                self.notice = Some(i18n::trf(
                    Key::LaunchFailed,
                    &[("error", &error.to_string())],
                ));
            }
        }
        cx.notify();
    }

    fn change_ram(&mut self, increase: bool, cx: &mut Context<Self>) {
        let mut preferences = self.preferences.clone();
        preferences.ram_gb = if increase {
            preferences.ram_gb.saturating_add(1).min(32)
        } else {
            preferences.ram_gb.saturating_sub(1).max(2)
        };
        self.save_preferences(preferences);
        cx.notify();
    }

    fn nav_item(&self, icon: &'static str, label: &'static str, selected: bool) -> Div {
        div()
            .w(px(62.0))
            .h(px(58.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .rounded(px(8.0))
            .text_size(px(9.0))
            .text_color(rgb(if selected { GOLD } else { self.muted() }))
            .when(selected, |this| {
                this.bg(rgb(self.raised_background()))
                    .border_1()
                    .border_color(rgb(self.border_color()))
            })
            .child(img(icon).size(px(19.0)))
            .child(label)
    }

    fn action_button(&self, label: &'static str, primary: bool, enabled: bool) -> Div {
        let (background, foreground) = if primary && enabled {
            (GOLD, 0x17130d)
        } else if enabled {
            (self.raised_background(), self.ink())
        } else {
            (self.raised_background(), self.muted())
        };
        div()
            .h(px(40.0))
            .px(px(15.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.0))
            .border_1()
            .border_color(rgb(if primary { GOLD } else { self.border_color() }))
            .bg(rgb(background))
            .text_color(rgb(foreground))
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .when(enabled, |this| this.cursor_pointer())
            .child(label)
    }

    fn feature_card(&self, image: &'static str, title: Key, detail: Key) -> Div {
        div()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(self.border_color()))
            .bg(rgb(self.panel_background()))
            .child(
                img(image)
                    .w_full()
                    .h(px(78.0))
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(9.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(self.ink()))
                            .child(i18n::tr(title)),
                    )
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(detail)),
                    ),
            )
    }

    fn play_page(&self, cx: &mut Context<Self>) -> Div {
        let path = self
            .preferences
            .client_executable
            .as_ref()
            .map(|path| path.display().to_string());
        let can_launch = self
            .preferences
            .client_executable
            .as_ref()
            .is_some_and(|path| path.is_file());

        let launch = self
            .action_button(i18n::tr(Key::LaunchClient), true, can_launch)
            .w(px(164.0))
            .id("launch-client")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.launch_client(cx);
            }));
        let choose_executable = self
            .action_button(i18n::tr(Key::ChooseExecutable), false, true)
            .id("choose-client-play")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.choose_executable(cx);
            }));

        let mods_card = self
            .feature_card(
                "feature-mountains.jpg",
                Key::FeatureMods,
                Key::FeatureModsDetail,
            )
            .id("mods-feature")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Mods;
                cx.notify();
            }));
        let settings_card = self
            .feature_card(
                "feature-river.jpg",
                Key::FeatureSettings,
                Key::FeatureSettingsDetail,
            )
            .id("settings-feature")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Settings;
                cx.notify();
            }));
        let performance_card = self.feature_card(
            "feature-cabin.jpg",
            Key::FeaturePerformance,
            Key::FeaturePerformanceDetail,
        );

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(20.0))
            .child(
                div()
                    .h(px(250.0))
                    .relative()
                    .overflow_hidden()
                    .rounded(px(9.0))
                    .border_1()
                    .border_color(rgb(self.border_color()))
                    .child(
                        img("home-world.jpg")
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(gpui::ObjectFit::Cover),
                    )
                    .child(div().absolute().inset_0().bg(rgb(0x080b10)).opacity(0.58))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .p(px(24.0))
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(0xd7bd8b))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(i18n::tr(Key::HomeEyebrow)),
                            )
                            .child(
                                div()
                                    .mt(px(12.0))
                                    .max_w(px(500.0))
                                    .text_size(px(28.0))
                                    .text_color(rgb(0xf4f3ef))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(i18n::tr(Key::HomeTitle)),
                            )
                            .child(
                                div()
                                    .mt(px(8.0))
                                    .max_w(px(430.0))
                                    .text_size(px(12.0))
                                    .text_color(rgb(0xd4d9df))
                                    .child(i18n::tr(Key::HomeDescription)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(9.0))
                                    .mt(px(18.0))
                                    .child(launch)
                                    .child(choose_executable),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rgb(self.border_color()))
                            .bg(rgb(self.panel_background()))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::ClientExecutable)),
                            )
                            .child(div().text_size(px(12.0)).text_color(rgb(self.ink())).child(
                                path.unwrap_or_else(|| i18n::tr(Key::NoClientSelected).to_owned()),
                            )),
                    )
                    .child(
                        div()
                            .w(px(230.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rgb(self.border_color()))
                            .bg(rgb(self.panel_background()))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::GameDirectory)),
                            )
                            .child(div().text_size(px(11.0)).text_color(rgb(self.ink())).child(
                                self.preferences.game_directory.as_ref().map_or_else(
                                    || i18n::tr(Key::NoGameDirectory).to_owned(),
                                    |path| path.display().to_string(),
                                ),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(mods_card)
                    .child(settings_card)
                    .child(performance_card),
            )
            .child(
                div()
                    .p(px(11.0))
                    .rounded(px(6.0))
                    .bg(rgb(self.panel_background()))
                    .text_size(px(10.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::LauncherOnlyNotice)),
            )
    }

    fn mod_card(
        &self,
        setting: ModSetting,
        label: Key,
        detail: Key,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let enabled = self.preferences.mod_enabled(setting);
        div()
            .h(px(61.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(13.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(self.border_color()))
            .bg(rgb(self.panel_background()))
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .flex_1()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(self.ink()))
                            .child(i18n::tr(label)),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(detail)),
                    ),
            )
            .child(
                div()
                    .w(px(34.0))
                    .h(px(19.0))
                    .flex()
                    .items_center()
                    .px(px(3.0))
                    .rounded(px(10.0))
                    .bg(rgb(if enabled { GOLD } else { 0x3a424c }))
                    .child(
                        div()
                            .size(px(13.0))
                            .rounded(px(7.0))
                            .bg(rgb(if enabled { 0xfff4db } else { 0xb5bcc5 }))
                            .when(enabled, |this| this.ml(px(15.0))),
                    ),
            )
            .id(id)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let mut preferences = this.preferences.clone();
                let enabled = !preferences.mod_enabled(setting);
                preferences.set_mod_enabled(setting, enabled);
                this.save_preferences(preferences);
                cx.notify();
            }))
    }

    fn mods_page(&self, cx: &mut Context<Self>) -> Div {
        let left = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(self.mod_card(
                ModSetting::Keystrokes,
                Key::ModKeystrokes,
                Key::ModKeystrokesDetail,
                "mod-keystrokes",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Cps,
                Key::ModCps,
                Key::ModCpsDetail,
                "mod-cps",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Armor,
                Key::ModArmor,
                Key::ModArmorDetail,
                "mod-armor",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Potions,
                Key::ModPotions,
                Key::ModPotionsDetail,
                "mod-potions",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Crosshair,
                Key::ModCrosshair,
                Key::ModCrosshairDetail,
                "mod-crosshair",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Fps,
                Key::ModFps,
                Key::ModFpsDetail,
                "mod-fps",
                cx,
            ));
        let right = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(self.mod_card(
                ModSetting::Coordinates,
                Key::ModCoordinates,
                Key::ModCoordinatesDetail,
                "mod-coordinates",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Ping,
                Key::ModPing,
                Key::ModPingDetail,
                "mod-ping",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Speed,
                Key::ModSpeed,
                Key::ModSpeedDetail,
                "mod-speed",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Stopwatch,
                Key::ModStopwatch,
                Key::ModStopwatchDetail,
                "mod-stopwatch",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::Combo,
                Key::ModCombo,
                Key::ModComboDetail,
                "mod-combo",
                cx,
            ))
            .child(self.mod_card(
                ModSetting::AttackIndicator,
                Key::ModAttackIndicator,
                Key::ModAttackIndicatorDetail,
                "mod-attack-indicator",
                cx,
            ));

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .text_color(rgb(self.ink()))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(i18n::tr(Key::ModPageTitle)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(Key::ModPageDescription)),
                    ),
            )
            .child(div().flex().gap(px(10.0)).child(left).child(right))
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .p(px(13.0))
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(rgb(self.border_color()))
                    .bg(rgb(self.raised_background()))
                    .text_size(px(10.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::ModPreferencesNote)),
            )
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let executable_path = self.preferences.client_executable.as_ref().map_or_else(
            || i18n::tr(Key::NoClientSelected).to_owned(),
            |path| path.display().to_string(),
        );
        let game_directory = self.preferences.game_directory.as_ref().map_or_else(
            || i18n::tr(Key::NoGameDirectory).to_owned(),
            |path| path.display().to_string(),
        );
        let appearance = if self.is_dark() {
            i18n::tr(Key::DarkAppearance)
        } else {
            i18n::tr(Key::LightAppearance)
        };
        let ram = self.preferences.ram_gb.to_string();
        let decrease_ram = self
            .action_button("−", false, self.preferences.ram_gb > 2)
            .w(px(42.0))
            .id("decrease-ram")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change_ram(false, cx);
            }));
        let increase_ram = self
            .action_button("+", false, self.preferences.ram_gb < 32)
            .w(px(42.0))
            .id("increase-ram")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change_ram(true, cx);
            }));
        let choose_executable = self
            .action_button(i18n::tr(Key::ChooseExecutable), false, true)
            .id("choose-client-settings")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.choose_executable(cx);
            }));
        let choose_directory = self
            .action_button(i18n::tr(Key::ChooseGameDirectory), false, true)
            .id("choose-game-directory")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.choose_game_directory(cx);
            }));
        let toggle_appearance = self
            .action_button(appearance, false, true)
            .id("appearance-toggle")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let mut preferences = this.preferences.clone();
                preferences.dark_appearance = !preferences.dark_appearance;
                this.save_preferences(preferences);
                cx.notify();
            }));

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .text_color(rgb(self.ink()))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(i18n::tr(Key::SettingsTitle)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(Key::SettingsDescription)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(9.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rgb(self.border_color()))
                            .bg(rgb(self.panel_background()))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::ClientPath)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(self.ink()))
                                    .child(executable_path),
                            )
                            .child(choose_executable)
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::SettingsClientDetail)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(9.0))
                            .p(px(14.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rgb(self.border_color()))
                            .bg(rgb(self.panel_background()))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::GameDirectory)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(self.ink()))
                                    .child(game_directory),
                            )
                            .child(choose_directory)
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::WorkingDirectoryDetail)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .p(px(14.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rgb(self.border_color()))
                    .bg(rgb(self.panel_background()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(self.ink()))
                                    .child(i18n::tr(Key::RamTitle)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::RamDescription)),
                            )
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::RamRangeNote)),
                            ),
                    )
                    .child(decrease_ram)
                    .child(
                        div()
                            .w(px(58.0))
                            .text_size(px(15.0))
                            .text_color(rgb(GOLD))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_center()
                            .child(i18n::trf(Key::RamValue, &[("value", &ram)])),
                    )
                    .child(increase_ram),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .p(px(14.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(rgb(self.border_color()))
                    .bg(rgb(self.panel_background()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(self.ink()))
                                    .child(i18n::tr(Key::Appearance)),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(self.muted()))
                                    .child(i18n::tr(Key::SettingsAppearanceDetail)),
                            ),
                    )
                    .child(toggle_appearance),
            )
            .child(
                div()
                    .p(px(12.0))
                    .rounded(px(7.0))
                    .bg(rgb(self.raised_background()))
                    .text_size(px(10.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::RamRuntimeNote)),
            )
    }
}

impl Render for Launcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let play_nav = self
            .nav_item("nav-home.svg", i18n::tr(Key::Play), self.page == Page::Play)
            .id("play-nav")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Play;
                cx.notify();
            }));
        let mods_nav = self
            .nav_item("nav-mods.svg", i18n::tr(Key::Mods), self.page == Page::Mods)
            .id("mods-nav")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Mods;
                cx.notify();
            }));
        let settings_nav = self
            .nav_item(
                "nav-settings.svg",
                i18n::tr(Key::Settings),
                self.page == Page::Settings,
            )
            .id("settings-nav")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Settings;
                cx.notify();
            }));
        let content = match self.page {
            Page::Play => self.play_page(cx),
            Page::Mods => self.mods_page(cx),
            Page::Settings => self.settings_page(cx),
        };
        let page_title = match self.page {
            Page::Play => i18n::tr(Key::Play),
            Page::Mods => i18n::tr(Key::Mods),
            Page::Settings => i18n::tr(Key::Settings),
        };
        let status = self
            .notice
            .clone()
            .unwrap_or_else(|| i18n::tr(Key::Ready).to_owned());

        div()
            .size_full()
            .flex()
            .bg(rgb(self.page_background()))
            .child(
                div()
                    .w(px(78.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(7.0))
                    .py(px(14.0))
                    .bg(rgb(self.panel_background()))
                    .border_r_1()
                    .border_color(rgb(self.border_color()))
                    .child(play_nav)
                    .child(mods_nav)
                    .child(settings_nav)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_end()
                            .text_size(px(8.0))
                            .text_color(rgb(self.muted()))
                            .child(env!("CARGO_PKG_VERSION")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        div()
                            .h(px(64.0))
                            .px(px(18.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .border_b_1()
                            .border_color(rgb(self.border_color()))
                            .bg(rgb(self.panel_background()))
                            .child(img("king-mark.svg").size(px(32.0)))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(rgb(self.ink()))
                                            .child(i18n::tr(Key::Brand)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(8.0))
                                            .text_color(rgb(self.muted()))
                                            .child(i18n::tr(Key::BrandSubtitle)),
                                    ),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(self.ink()))
                                    .child(page_title),
                            ),
                    )
                    .child(div().flex_1().overflow_hidden().child(content))
                    .child(
                        div()
                            .h(px(28.0))
                            .px(px(14.0))
                            .flex()
                            .items_center()
                            .border_t_1()
                            .border_color(rgb(self.border_color()))
                            .text_size(px(9.0))
                            .text_color(rgb(self.muted()))
                            .child(status),
                    ),
            )
    }
}
