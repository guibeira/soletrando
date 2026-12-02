mod audio;
mod component_preview;
mod engine;
#[cfg(target_os = "macos")]
mod macos;
mod process;
mod settings;
mod setup;
mod shortcut;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg_attr(target_os = "macos", path = "macos/tray.rs")]
mod tray;
mod typing;
mod ui;

extern crate gpui_kit as gpui;

const APP_ID: &str = "dev.soletrando.desktop";

use gpui::{
    AnyView, App, AppContext, Bounds, Context, FontWeight, IntoElement, Window, WindowBounds,
    WindowDecorations, WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_kit::component::TitleBar;
#[cfg(target_os = "linux")]
use gpui_kit::component::{
    IconName,
    button::{Button, ButtonRounded, ButtonVariants},
};

struct Desktop {
    title: &'static str,
    content: AnyView,
}

impl Render for Desktop {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let titlebar = TitleBar::new()
            .h(px(44.0))
            .bg(rgb(ui::theme::SURFACE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        div()
                            .size(px(24.))
                            .rounded(px(7.))
                            .bg(rgb(ui::theme::TEXT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon(ui::Icon::Microphone, 13., ui::theme::ON_PRIMARY)),
                    )
                    .child(self.title),
            );
        #[cfg(target_os = "linux")]
        let titlebar = matches!(
            _window.window_decorations(),
            gpui::Decorations::Client { .. }
        )
        .then(|| {
            titlebar
                .on_close_window(|_, window, cx| close_desktop_window(window, cx))
                .child(Self::missing_window_controls(_window, cx))
        });
        #[cfg(not(target_os = "linux"))]
        let titlebar = Some(titlebar);

        div()
            .id("desktop")
            .on_action(|_: &setup::CloseWindow, window, cx| close_desktop_window(window, cx))
            .size_full()
            .flex()
            .flex_col()
            .font_family(ui::theme::body_font(cx))
            .text_size(px(ui::theme::BODY))
            .text_color(rgb(ui::theme::TEXT))
            .children(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.content.clone()),
            )
    }
}

#[cfg(target_os = "linux")]
impl Desktop {
    fn missing_window_controls(window: &Window, cx: &App) -> impl IntoElement {
        use gpui::WindowButton;

        let layout = cx
            .button_layout()
            .unwrap_or_else(gpui::WindowButtonLayout::linux_default);
        let kit_renders =
            |button| layout.left.contains(&Some(button)) || layout.right.contains(&Some(button));
        let supported = window.window_controls();
        let (zoom_label, zoom_icon) = if window.is_maximized() {
            ("Restore", IconName::WindowRestore)
        } else {
            ("Maximize", IconName::WindowMaximize)
        };

        div()
            .flex()
            .h_full()
            .items_center()
            .when(
                supported.minimize && !kit_renders(WindowButton::Minimize),
                |row| {
                    row.child(
                        Self::window_button("Minimize", IconName::WindowMinimize)
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                },
            )
            .when(
                supported.maximize && !kit_renders(WindowButton::Maximize),
                |row| {
                    row.child(
                        Self::window_button(zoom_label, zoom_icon)
                            .on_click(|_, window, _| window.zoom_window()),
                    )
                },
            )
            .when(!kit_renders(WindowButton::Close), |row| {
                row.child(
                    Self::window_button("Close", IconName::WindowClose)
                        .on_click(|_, window, cx| close_desktop_window(window, cx)),
                )
            })
    }

    fn window_button(label: &'static str, icon: IconName) -> Button {
        Button::new(label)
            .ghost()
            .w(px(34.0))
            .h_full()
            .rounded(ButtonRounded::None)
            .icon(icon)
            .accessibility_label(label)
            .tooltip(label)
            .tab_stop(false)
    }
}

fn close_desktop_window(window: &mut Window, _cx: &mut App) {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if tray::minimize(window, _cx) {
        return;
    }
    window.remove_window();
}

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args_os().any(|arg| arg == "--recording-indicator") {
        setup::run_indicator_helper();
        return;
    }
    let preview = std::env::args_os().any(|arg| arg == "--preview-components");
    let paths = match settings::Paths::discover() {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("Cannot open Soletrando: {error:#}");
            return;
        }
    };
    #[cfg(target_os = "linux")]
    if !preview && let Err(error) = paths.ensure_desktop_entry() {
        eprintln!("Cannot register the Soletrando desktop entry: {error:#}");
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Cannot start Soletrando: {error:#}");
            return;
        }
    };
    let handle = runtime.handle().clone();
    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    #[cfg(target_os = "macos")]
    app.on_reopen(|cx| {
        if let Some(window) = cx
            .windows()
            .into_iter()
            .find(|window| window.downcast::<Desktop>().is_some())
        {
            let _ = window.update(cx, |_, window, _| macos::restore_window(window));
        }
    });
    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        ui::theme::init(cx);
        setup::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx
                .windows()
                .iter()
                .all(|window| window.downcast::<setup::Overlay>().is_some())
            {
                cx.quit();
            }
        })
        .detach();

        let title = if preview {
            "Soletrando · Component preview"
        } else {
            "Soletrando"
        };
        let bounds = Bounds::centered(None, size(px(1100.0), px(800.0)), cx);
        let mut titlebar = TitleBar::title_bar_options();
        titlebar.title = Some(title.into());
        let result = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.0), px(480.0))),
                titlebar: Some(titlebar),
                app_id: Some(APP_ID.into()),
                window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
                ..TitleBar::window_options()
            },
            cx,
            |window, cx| {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if !preview {
                    window.on_window_should_close(cx, |window, cx| !tray::minimize(window, cx));
                }
                let content = if preview {
                    cx.new(|_| component_preview::Preview).into()
                } else {
                    cx.new(|cx| setup::Setup::new(window, cx, handle.clone(), paths))
                        .into()
                };
                cx.new(|_cx| {
                    #[cfg(target_os = "linux")]
                    _cx.observe_button_layout_changed(window, |_, _, cx| cx.notify())
                        .detach();
                    Desktop { title, content }
                })
            },
        );
        match result {
            Ok((_window, _)) => {
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                if !preview {
                    tray::register(&handle, _window, cx);
                }
                cx.activate(true);
            }
            Err(error) => {
                eprintln!("Cannot open Soletrando: {error:#}");
                cx.quit();
            }
        }
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
}
