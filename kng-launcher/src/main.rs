mod app;
mod assets;
mod i18n;
mod preferences;

use gpui::{
    App as GpuiApp, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};

fn main() {
    let initial_preferences = preferences::Preferences::load();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut GpuiApp| {
            let bounds = Bounds::centered(None, size(px(1120.0), px(720.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(860.0), px(560.0))),
                    titlebar: Some(TitlebarOptions {
                        title: Some(i18n::tr(i18n::Key::Brand).into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    app_id: Some("king-client-launcher".into()),
                    ..Default::default()
                },
                move |_, cx| cx.new(|_| app::Launcher::new(initial_preferences)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
