use std::ffi::c_void;
use std::ptr::NonNull;

use gpui::{AnyWindowHandle, App, Global, Window};
use tokio::{runtime::Handle, sync::mpsc};

use crate::macos::{soletrando_tray_start, soletrando_tray_status, soletrando_tray_stop};

#[derive(Clone, Copy)]
pub(crate) enum Status {
    Ready = 0,
    Listening = 1,
    EngineOffline = 2,
}

type Sender = mpsc::UnboundedSender<bool>;

struct Tray {
    handle: NonNull<c_void>,
    _context: Box<Sender>,
}

impl Global for Tray {}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: This unique AppKit handle and its callback context belong to the main thread.
        unsafe { soletrando_tray_stop(self.handle.as_ptr()) };
    }
}

extern "C" fn receive_command(context: *mut c_void, quit: bool) {
    // SAFETY: Tray owns this context and removes the native item before freeing it.
    let sender = unsafe { &*context.cast::<Sender>() };
    let _ = sender.send(quit);
}

pub(crate) fn register(_runtime: &Handle, window: AnyWindowHandle, cx: &mut App) {
    let icon = include_bytes!("../../assets/soletrando-symbolic.png");
    let (sender, mut commands) = mpsc::unbounded_channel();
    let mut context = Box::new(sender);
    // SAFETY: AppKit copies the static icon bytes and only calls back while Tray owns context.
    let handle = unsafe {
        soletrando_tray_start(
            receive_command,
            (&raw mut *context).cast(),
            icon.as_ptr(),
            icon.len(),
        )
    };
    let Some(handle) = NonNull::new(handle) else {
        return;
    };
    cx.set_global(Tray {
        handle,
        _context: context,
    });
    cx.spawn(async move |cx| {
        while let Some(quit) = commands.recv().await {
            cx.update(|cx| {
                if quit {
                    cx.quit();
                } else {
                    cx.activate(true);
                    let _ = window.update(cx, |_, window, _| crate::macos::restore_window(window));
                }
            });
        }
    })
    .detach();
}

pub(crate) fn set_status(status: Status, cx: &App) {
    if let Some(tray) = cx.try_global::<Tray>() {
        // SAFETY: The AppKit item is alive and this runs on the GPUI main thread.
        unsafe { soletrando_tray_status(tray.handle.as_ptr(), status as u8) };
    }
}

pub(crate) fn minimize(window: &mut Window, cx: &mut App) -> bool {
    if cx.try_global::<Tray>().is_none() {
        return false;
    }
    window.minimize_window();
    true
}
