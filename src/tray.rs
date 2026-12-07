#[cfg(target_os = "windows")]
mod windows;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use gpui::{AnyWindowHandle, App, Global, Window};
use ksni::{Icon, MenuItem, OfflineReason, ToolTip, Tray, TrayMethods, menu::StandardItem};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use resvg::{tiny_skia, usvg};
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::{Backend, ObjectId},
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry, wl_surface::WlSurface},
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

use crate::ui::theme;

enum Command {
    Open(Option<String>),
    Quit,
}

struct TrayState {
    available: Option<Arc<AtomicBool>>,
    status: watch::Sender<Status>,
}

impl Global for TrayState {}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Ready,
    Listening,
    EngineOffline,
}

struct SoletrandoTray {
    commands: mpsc::Sender<Command>,
    available: Arc<AtomicBool>,
    status: Status,
}

impl SoletrandoTray {
    fn open(&self) {
        let _ = self
            .commands
            .try_send(Command::Open(ksni::current_xdg_activation_token()));
    }
}

impl Tray for SoletrandoTray {
    fn id(&self) -> String {
        crate::APP_ID.into()
    }

    fn title(&self) -> String {
        "Soletrando".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let color = match self.status {
            Status::Ready => theme::TEXT,
            Status::Listening => theme::SUCCESS,
            Status::EngineOffline => theme::WARNING,
        };
        let svg = include_str!("../assets/soletrando-symbolic.svg")
            .replace("currentColor", &format!("#{color:06x}"));
        let Ok(tree) = usvg::Tree::from_str(&svg, &usvg::Options::default()) else {
            return Vec::new();
        };
        [18, 36]
            .into_iter()
            .filter_map(|size| {
                let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
                let scale = size as f32 / tree.size().width();
                resvg::render(
                    &tree,
                    tiny_skia::Transform::from_scale(scale, scale),
                    &mut pixmap.as_mut(),
                );
                Some(Icon {
                    width: size as i32,
                    height: size as i32,
                    data: pixmap
                        .pixels()
                        .iter()
                        .flat_map(|pixel| {
                            let rgba = pixel.demultiply();
                            [rgba.alpha(), rgba.red(), rgba.green(), rgba.blue()]
                        })
                        .collect(),
                })
            })
            .collect()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.title(),
            description: match self.status {
                Status::Ready => "Voice dictation",
                Status::Listening => "Listening",
                Status::EngineOffline => "Engine offline",
            }
            .into(),
            ..ToolTip::default()
        }
    }

    fn activate(&mut self, _: i32, _: i32) {
        self.open();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Open Soletrando".into(),
                activate: Box::new(|tray: &mut Self| tray.open()),
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit Soletrando".into(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.commands.try_send(Command::Quit);
                }),
                ..StandardItem::default()
            }
            .into(),
        ]
    }

    fn watcher_online(&self) {
        self.available.store(true, Ordering::Relaxed);
    }

    fn watcher_offline(&self, _: OfflineReason) -> bool {
        self.available.store(false, Ordering::Relaxed);
        true
    }
}

pub(crate) fn register(runtime: &Handle, window: AnyWindowHandle, cx: &mut App) {
    let (commands, mut incoming) = mpsc::channel(16);
    let (status, mut states) = watch::channel(Status::Ready);
    cx.set_global(TrayState {
        available: None,
        status,
    });
    let available = Arc::new(AtomicBool::new(true));
    let tray = SoletrandoTray {
        commands,
        available: available.clone(),
        status: Status::Ready,
    };
    let registration = runtime.spawn(async move { tray.assume_sni_available(true).spawn().await });

    cx.spawn(async move |cx| {
        let tray = match registration.await {
            Ok(Ok(tray)) => tray,
            Ok(Err(error)) => {
                eprintln!("Cannot register the Soletrando tray icon: {error}");
                return;
            }
            Err(error) => {
                eprintln!("Cannot start the Soletrando tray task: {error}");
                return;
            }
        };
        cx.update(|cx| cx.global_mut::<TrayState>().available = Some(available));
        loop {
            let command = tokio::select! {
                change = states.changed() => {
                    if change.is_err() {
                        break;
                    }
                    let status = *states.borrow_and_update();
                    if tray.update(|tray| tray.status = status).await.is_none() {
                        break;
                    }
                    continue;
                }
                command = incoming.recv() => command,
            };
            let Some(command) = command else { break };
            match command {
                Command::Open(token) => cx.update(|cx| {
                    let _ = window.update(cx, |_, window, _| present(window, token));
                }),
                Command::Quit => cx.update(|cx| {
                    if window
                        .update(cx, |_, window, _| window.remove_window())
                        .is_err()
                    {
                        cx.quit();
                    }
                }),
            }
        }
    })
    .detach();
}

pub(crate) fn set_status(status: Status, cx: &App) {
    if let Some(tray) = cx.try_global::<TrayState>() {
        tray.status.send_if_modified(|state| {
            if *state == status {
                return false;
            }
            *state = status;
            true
        });
    }
}

pub(crate) fn minimize(window: &Window, cx: &App) -> bool {
    if !window.window_controls().minimize
        || !cx
            .try_global::<TrayState>()
            .and_then(|state| state.available.as_ref())
            .is_some_and(|available| available.load(Ordering::Relaxed))
    {
        return false;
    }
    window.minimize_window();
    true
}

fn present(window: &Window, token: Option<String>) {
    if let Some(token) = token
        && activate_wayland(window, token).is_ok()
    {
        return;
    }
    window.activate_window();
}

struct Activation;

delegate_noop!(Activation: ignore XdgActivationV1);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Activation {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn activate_wayland(window: &Window, token: String) -> Result<()> {
    let display_handle = window.display_handle()?;
    let window_handle = HasWindowHandle::window_handle(window)?;
    let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
        (display_handle.as_raw(), window_handle.as_raw())
    else {
        bail!("The window does not use Wayland");
    };

    // SAFETY: GPUI owns both live objects on the UI thread. The borrowed backend
    // and surface are used only while this window is borrowed and never disconnect it.
    let (connection, surface_id) = unsafe {
        (
            Connection::from_backend(Backend::from_foreign_display(
                display.display.as_ptr().cast(),
            )),
            ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast())?,
        )
    };
    let surface = WlSurface::from_id(&connection, surface_id)?;
    let (globals, queue) = registry_queue_init::<Activation>(&connection)?;
    let activation = globals.bind::<XdgActivationV1, _, _>(&queue.handle(), 1..=1, ());
    globals.destroy();
    let activation = activation.context("Wayland window activation is unavailable")?;
    activation.activate(token, &surface);
    activation.destroy();
    connection.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_symbol_keeps_its_shape_and_changes_color_with_status() {
        let (commands, _) = mpsc::channel(1);
        let mut tray = SoletrandoTray {
            commands,
            available: Arc::default(),
            status: Status::Ready,
        };
        for (status, color) in [
            (Status::Ready, theme::TEXT),
            (Status::Listening, theme::SUCCESS),
            (Status::EngineOffline, theme::WARNING),
        ] {
            tray.status = status;
            let icons = tray.icon_pixmap();
            assert_eq!(icons.len(), 2);
            let icon = &icons[1];
            assert_eq!((icon.width, icon.height), (36, 36));
            let [_, red, green, blue] = color.to_be_bytes();
            let pixel = |x: usize, y: usize| &icon.data[(y * 36 + x) * 4..][..4];
            assert_eq!(pixel(10, 15), [255, red, green, blue]);
            assert_eq!(pixel(18, 15)[0], 0);
        }
    }
}
