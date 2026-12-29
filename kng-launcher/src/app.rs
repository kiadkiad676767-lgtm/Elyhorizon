use crate::i18n::{self, Key};
use crate::preferences::Preferences;
use gpui::{
    ClickEvent, Context, Div, InteractiveElement, PathPromptOptions, Render,
    StatefulInteractiveElement, Window, div, img, prelude::*, px, rgb,
};
use std::process::Command;

const GOLD: u32 = 0xe7bd68;
const DARK_PAGE: u32 = 0x101014;
const DARK_PANEL: u32 = 0x19191f;
const DARK_RAISED: u32 = 0x222228;
const LIGHT_PAGE: u32 = 0xf6f3eb;
const LIGHT_PANEL: u32 = 0xffffff;
const LIGHT_RAISED: u32 = 0xe9e3d7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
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

    fn ink(&self) -> u32 {
        if self.is_dark() { 0xf2eee6 } else { 0x24211c }
    }

    fn muted(&self) -> u32 {
        if self.is_dark() { 0xb0aaa0 } else { 0x6a6258 }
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

    fn launch_client(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.preferences.client_executable.as_ref() else {
            self.notice = Some(i18n::tr(Key::SelectExecutableFirst).to_owned());
            cx.notify();
            return;
        };
        match Command::new(path).spawn() {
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

    fn nav_item(&self, label: &'static str, selected: bool) -> Div {
        div()
            .h(px(42.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .rounded(px(6.0))
            .text_size(px(14.0))
            .text_color(rgb(if selected { self.ink() } else { self.muted() }))
            .when(selected, |this| this.bg(rgb(self.raised_background())))
            .child(label)
    }

    fn action_button(&self, label: &'static str, primary: bool, enabled: bool) -> Div {
        let (background, foreground) = if primary {
            (GOLD, 0x17130d)
        } else if enabled {
            (self.raised_background(), self.ink())
        } else {
            (self.raised_background(), self.muted())
        };
        div()
            .h(px(44.0))
            .px(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .bg(rgb(background))
            .text_color(rgb(foreground))
            .text_size(px(14.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .when(enabled, |this| this.cursor_pointer())
            .child(label)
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
            .w(px(180.0))
            .id("launch-client")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.launch_client(cx);
            }));

        div()
            .flex()
            .flex_col()
            .gap(px(28.0))
            .p(px(48.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(GOLD))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(i18n::tr(Key::HomeEyebrow)),
            )
            .child(
                div()
                    .text_size(px(38.0))
                    .text_color(rgb(self.ink()))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(i18n::tr(Key::HomeTitle)),
            )
            .child(
                div()
                    .max_w(px(620.0))
                    .text_size(px(15.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::HomeDescription)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .max_w(px(760.0))
                    .p(px(24.0))
                    .rounded(px(8.0))
                    .bg(rgb(self.panel_background()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(Key::ClientExecutable)),
                    )
                    .child(
                        div().text_size(px(15.0)).text_color(rgb(self.ink())).child(
                            path.unwrap_or_else(|| i18n::tr(Key::NoClientSelected).to_owned()),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .mt(px(12.0))
                            .child(
                                self.action_button(i18n::tr(Key::ChooseExecutable), false, true)
                                    .id("choose-client-play")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.choose_executable(cx);
                                    })),
                            )
                            .child(launch),
                    ),
            )
            .child(
                div()
                    .max_w(px(700.0))
                    .p(px(16.0))
                    .rounded(px(6.0))
                    .bg(rgb(self.panel_background()))
                    .text_size(px(12.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::LauncherOnlyNotice)),
            )
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let path = self.preferences.client_executable.as_ref().map_or_else(
            || i18n::tr(Key::NoClientSelected).to_owned(),
            |path| path.display().to_string(),
        );
        let appearance = if self.is_dark() {
            i18n::tr(Key::DarkAppearance)
        } else {
            i18n::tr(Key::LightAppearance)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(28.0))
            .p(px(48.0))
            .child(
                div()
                    .text_size(px(32.0))
                    .text_color(rgb(self.ink()))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(i18n::tr(Key::SettingsTitle)),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(rgb(self.muted()))
                    .child(i18n::tr(Key::SettingsDescription)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .max_w(px(760.0))
                    .p(px(24.0))
                    .rounded(px(8.0))
                    .bg(rgb(self.panel_background()))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(Key::ClientPath)),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(rgb(self.ink()))
                            .child(path),
                    )
                    .child(
                        self.action_button(i18n::tr(Key::ChooseExecutable), false, true)
                            .w(px(190.0))
                            .id("choose-client-settings")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.choose_executable(cx);
                            })),
                    )
                    .child(
                        div()
                            .mt(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(rgb(self.ink()))
                                    .child(i18n::tr(Key::Appearance)),
                            )
                            .child(
                                self.action_button(appearance, false, true)
                                    .id("appearance-toggle")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        let mut preferences = this.preferences.clone();
                                        preferences.dark_appearance = !preferences.dark_appearance;
                                        this.save_preferences(preferences);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for Launcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(24.0))
            .child(img("crest.png").size(px(36.0)))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(self.ink()))
                    .child(i18n::tr(Key::Brand)),
            );

        let play_nav = self
            .nav_item(i18n::tr(Key::Play), self.page == Page::Play)
            .id("play-nav")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Play;
                cx.notify();
            }));
        let settings_nav = self
            .nav_item(i18n::tr(Key::Settings), self.page == Page::Settings)
            .id("settings-nav")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.page = Page::Settings;
                cx.notify();
            }));

        let content = match self.page {
            Page::Play => self.play_page(cx),
            Page::Settings => self.settings_page(cx),
        };
        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .overflow_hidden()
            .bg(rgb(self.page_background()))
            .child(
                div()
                    .h(px(64.0))
                    .px(px(28.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(self.raised_background()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(self.muted()))
                            .child(i18n::tr(Key::Brand)),
                    )
                    .child(div().size(px(8.0)).rounded(px(4.0)).bg(rgb(GOLD))),
            )
            .child(content);
        if let Some(notice) = &self.notice {
            body = body.child(
                div()
                    .mx(px(28.0))
                    .mb(px(20.0))
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(rgb(self.panel_background()))
                    .text_size(px(12.0))
                    .text_color(rgb(self.muted()))
                    .child(notice.clone()),
            );
        }

        div()
            .size_full()
            .flex()
            .bg(rgb(self.page_background()))
            .child(
                div()
                    .w(px(228.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .bg(rgb(self.panel_background()))
                    .child(brand)
                    .child(div().px(px(12.0)).child(play_nav))
                    .child(div().px(px(12.0)).child(settings_nav))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_end()
                            .p(px(20.0))
                            .text_size(px(11.0))
                            .text_color(rgb(self.muted()))
                            .child("KING CLIENT"),
                    ),
            )
            .child(body)
    }
}
