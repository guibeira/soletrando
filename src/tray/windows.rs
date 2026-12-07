use gpui::{AnyWindowHandle, App, Global, Window};
use tokio::{runtime::Handle, sync::mpsc};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Status {
    Ready,
    Listening,
    EngineOffline,
}

impl Status {
    fn tooltip(self) -> &'static str {
        match self {
            Self::Ready => "Soletrando",
            Self::Listening => "Soletrando — Listening",
            Self::EngineOffline => "Soletrando — Engine offline",
        }
    }
}

struct Tray {
    icon: TrayIcon,
    status: std::cell::Cell<Status>,
}
impl Global for Tray {}

pub(crate) fn register(_runtime: &Handle, handle: AnyWindowHandle, cx: &mut App) {
    if let Err(error) = install(handle, cx) {
        eprintln!("Cannot install the notification area icon: {error:#}");
    }
}

fn install(handle: AnyWindowHandle, cx: &mut App) -> anyhow::Result<()> {
    let pixels = image::load_from_memory_with_format(
        include_bytes!("../../assets/soletrando-symbolic.png"),
        image::ImageFormat::Png,
    )?
    .into_rgba8();
    let (width, height) = pixels.dimensions();
    let icon = Icon::from_rgba(pixels.into_raw(), width, height)?;
    let open = MenuItem::new("Open Soletrando", true, None);
    let quit = MenuItem::new("Quit Soletrando", true, None);
    let menu = Menu::with_items(&[&open, &quit])?;
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip(Status::Ready.tooltip())
        .build()?;
    let (send, mut receive) = mpsc::unbounded_channel();
    let (open, quit) = (open.id().clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == open || event.id == quit {
            let _ = send.send(event.id == quit);
        }
    }));
    cx.set_global(Tray {
        icon,
        status: std::cell::Cell::new(Status::Ready),
    });
    cx.spawn(async move |cx| {
        while let Some(quit) = receive.recv().await {
            cx.update(|cx| {
                if quit {
                    cx.quit();
                } else {
                    cx.activate(true);
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                }
            });
        }
    })
    .detach();
    Ok(())
}

pub(crate) fn set_status(status: Status, cx: &App) {
    if let Some(tray) = cx.try_global::<Tray>()
        && tray.status.get() != status
        && tray.icon.set_tooltip(Some(status.tooltip())).is_ok()
    {
        tray.status.set(status);
    }
}

pub(crate) fn minimize(window: &mut Window, cx: &mut App) -> bool {
    if cx.try_global::<Tray>().is_none() {
        return false;
    }
    window.minimize_window();
    true
}
