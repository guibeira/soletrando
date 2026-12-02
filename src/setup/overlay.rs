use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, IntoElement, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, prelude::*, px,
};

use super::Setup;
use crate::ui::{FloatingIndicator, INDICATOR_SIZE};

pub(crate) struct Overlay {
    indicator: FloatingIndicator,
    started: Instant,
}

pub(super) enum Backend {
    Native(WindowHandle<Overlay>),
    #[cfg(target_os = "linux")]
    XWayland(tokio::sync::watch::Sender<Option<FloatingIndicator>>),
    Unavailable,
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let elapsed = if self.indicator.shows_motion() && !cx.reduce_motion() {
            window.request_animation_frame();
            self.started.elapsed().as_secs_f32()
        } else {
            0.
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(self.indicator.frame(elapsed))
    }
}

impl Setup {
    pub(super) fn show_overlay(
        &mut self,
        indicator: FloatingIndicator,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .preferences
            .as_ref()
            .is_some_and(|saved| !saved.show_indicator)
        {
            if self.overlay_is_visible() {
                self.close_overlay(cx);
            }
            return;
        }
        match &self.overlay {
            Some(Backend::Native(handle)) if update_window(*handle, indicator, cx) => return,
            #[cfg(target_os = "linux")]
            Some(Backend::XWayland(updates))
                if !updates.is_closed() && *updates.borrow() == Some(indicator) =>
            {
                return;
            }
            #[cfg(target_os = "linux")]
            Some(Backend::XWayland(updates)) if updates.send(Some(indicator)).is_ok() => {
                return;
            }
            Some(Backend::Unavailable) => return,
            _ => {}
        }
        let mut bounds = Bounds::centered(None, INDICATOR_SIZE, cx);
        bounds.origin.y = window
            .display(cx)
            .map_or(px(32.0), |display| display.bounds().origin.y + px(32.0));
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var_os("WAYLAND_SOCKET").is_some()
        {
            use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};

            let kind = WindowKind::LayerShell(LayerShellOptions {
                namespace: "soletrando-dictation".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP,
                margin: Some((px(32.), px(0.), px(0.), px(0.))),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            });
            self.overlay = Some(match open_window(indicator, bounds, kind, cx) {
                Ok(handle) => Backend::Native(handle),
                // GNOME lacks layer-shell. An unmanaged XWayland popup can
                // appear above the editor without being given keyboard focus.
                Err(_) => start_indicator_helper(&self.runtime, indicator),
            });
            return;
        }
        self.overlay = Some(
            open_window(indicator, bounds, WindowKind::PopUp, cx)
                .map_or(Backend::Unavailable, Backend::Native),
        );
    }

    pub(super) fn close_overlay(&mut self, cx: &mut Context<Self>) {
        match self.overlay.take() {
            Some(Backend::Native(handle)) => {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
            #[cfg(target_os = "linux")]
            Some(Backend::XWayland(updates)) if updates.send(None).is_ok() => {
                self.overlay = Some(Backend::XWayland(updates));
            }
            _ => {}
        }
    }

    pub(super) fn overlay_is_visible(&self) -> bool {
        match &self.overlay {
            Some(Backend::Native(_)) => true,
            #[cfg(target_os = "linux")]
            Some(Backend::XWayland(updates)) => !updates.is_closed() && updates.borrow().is_some(),
            _ => false,
        }
    }

    pub(super) fn dismiss_overlay_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        let timer = cx.background_executor().clone();
        self.overlay_timer = Some(cx.spawn_in(window, async move |view, cx| {
            timer.timer(Duration::from_millis(1500)).await;
            let _ = view.update_in(cx, |view, _, cx| view.close_overlay(cx));
        }));
    }
}

fn update_window(handle: WindowHandle<Overlay>, state: FloatingIndicator, cx: &mut App) -> bool {
    handle
        .update(cx, |view, _, cx| {
            if view.indicator != state {
                view.indicator = state;
                cx.notify();
            }
        })
        .is_ok()
}

fn open_window(
    state: FloatingIndicator,
    bounds: Bounds<gpui::Pixels>,
    kind: WindowKind,
    cx: &mut App,
) -> anyhow::Result<WindowHandle<Overlay>> {
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind,
            focus: false,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            app_id: Some(crate::APP_ID.into()),
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        |_window, cx| {
            #[cfg(target_os = "macos")]
            crate::macos::show_indicator(_window);
            cx.new(|_| Overlay {
                indicator: state,
                started: Instant::now(),
            })
        },
    )
}

#[cfg(target_os = "linux")]
fn start_indicator_helper(runtime: &tokio::runtime::Handle, state: FloatingIndicator) -> Backend {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;
    use tokio::sync::watch;

    if std::env::var_os("DISPLAY").is_none() {
        return Backend::Unavailable;
    }
    let Ok(executable) = std::env::current_exe() else {
        return Backend::Unavailable;
    };
    let (updates, mut receiver) = watch::channel(Some(state));
    runtime.spawn(async move {
        let result = async {
            let mut child = crate::process::managed(executable)
                .arg("--recording-indicator")
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("WAYLAND_SOCKET")
                .stdin(Stdio::piped())
                .spawn()?;
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| anyhow::anyhow!("Cannot open indicator input"))?;
            loop {
                let (mut frame, hidden) = {
                    let state = receiver.borrow_and_update();
                    (serde_json::to_vec(&*state)?, state.is_none())
                };
                frame.push(b'\n');
                stdin.write_all(&frame).await?;
                let changed = tokio::select! {
                    changed = receiver.changed() => changed.is_ok(),
                    _ = tokio::time::sleep(Duration::from_secs(15)), if hidden => false,
                    status = child.wait() => {
                        let status = status?;
                        anyhow::ensure!(hidden && status.success(), "Indicator process exited with {status}");
                        return Ok(());
                    }
                };
                if !changed {
                    break;
                }
            }
            drop(stdin);
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            Ok::<(), anyhow::Error>(())
        }
        .await;
        if let Err(error) = result {
            eprintln!("Cannot show the XWayland recording indicator. {error:#}");
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    Backend::XWayland(updates)
}

#[cfg(target_os = "linux")]
pub(crate) fn run_indicator_helper() {
    use std::io::BufRead;
    use tokio::sync::watch;

    let (updates, mut receiver) = watch::channel(None);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(state) = serde_json::from_str::<Option<FloatingIndicator>>(&line)
                && updates.send(state).is_err()
            {
                break;
            }
        }
    });
    gpui_kit::platform::linux(gpui::WindowingModes::X11)
        // Hiding the popup closes its only window. The next dictation can reuse this process.
        .with_quit_mode(gpui::QuitMode::Explicit)
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            cx.spawn(async move |cx| {
                let mut overlay = None;
                while receiver.changed().await.is_ok() {
                    let state = *receiver.borrow_and_update();
                    cx.update(|cx| match state {
                        Some(state) => {
                            if let Some(handle) = overlay
                                && update_window(handle, state, cx)
                            {
                                return;
                            }
                            let mut bounds = Bounds::centered(None, INDICATOR_SIZE, cx);
                            bounds.origin.y = px(32.0);
                            match open_window(state, bounds, WindowKind::PopUp, cx) {
                                Ok(handle) => overlay = Some(handle),
                                Err(error) => {
                                    eprintln!("Cannot open the recording indicator. {error:#}");
                                    cx.quit();
                                }
                            }
                        }
                        None => {
                            if let Some(handle) = overlay.take() {
                                let _ = handle.update(cx, |_, window, _| window.remove_window());
                            }
                        }
                    });
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}
