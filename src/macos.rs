use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{self, NonNull};

use anyhow::{Context, Result, bail, ensure};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde::Deserialize;
use tokio::sync::mpsc;

use crate::audio::Microphone;
use crate::shortcut::ShortcutEvent;

unsafe extern "C" {
    fn soletrando_free_string(string: *mut c_char);
    fn soletrando_microphones() -> *mut c_char;
    fn soletrando_capture_start(
        device: *const c_char,
        callback: extern "C" fn(*mut c_void, *const u8, usize),
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> *mut c_void;
    fn soletrando_capture_stop(handle: *mut c_void);
    fn soletrando_microphone_authorization() -> isize;
    fn soletrando_request_microphone_access();
    fn soletrando_open_microphone_settings();
    fn soletrando_can_post_keys() -> bool;
    fn soletrando_request_key_access();
    fn soletrando_type_unicode(text: *const u16, length: usize) -> bool;
    fn soletrando_starts_at_login() -> bool;
    fn soletrando_set_login(enabled: bool, error: *mut *mut c_char) -> bool;
    fn soletrando_shortcut_start(
        callback: extern "C" fn(*mut c_void, bool),
        context: *mut c_void,
        label: *mut *const c_char,
        error: *mut *mut c_char,
    ) -> *mut c_void;
    fn soletrando_shortcut_configure(handle: *mut c_void, error: *mut *mut c_char)
    -> *const c_char;
    fn soletrando_shortcut_stop(handle: *mut c_void);
    fn soletrando_shortcut_set_toggle(handle: *mut c_void, toggle: bool);
    pub(super) fn soletrando_tray_start(
        callback: extern "C" fn(*mut c_void, bool),
        context: *mut c_void,
        icon: *const u8,
        icon_length: usize,
    ) -> *mut c_void;
    pub(super) fn soletrando_tray_status(handle: *mut c_void, status: u8);
    pub(super) fn soletrando_tray_stop(handle: *mut c_void);
    fn soletrando_show_indicator(view: *mut c_void);
    fn soletrando_restore_window(view: *mut c_void);
}

fn appkit_view(window: &gpui::Window) -> Option<NonNull<c_void>> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::AppKit(handle) => Some(handle.ns_view),
        _ => None,
    }
}

pub(crate) fn show_indicator(window: &gpui::Window) {
    if let Some(view) = appkit_view(window) {
        // SAFETY: The GPUI window owns its native view for this synchronous main-thread call.
        unsafe { soletrando_show_indicator(view.as_ptr()) };
    }
}

pub(crate) fn restore_window(window: &gpui::Window) {
    if let Some(view) = appkit_view(window) {
        // SAFETY: The GPUI window owns its native view for this synchronous main-thread call.
        unsafe { soletrando_restore_window(view.as_ptr()) };
    }
    window.activate_window();
}

// The bridge gives ownership of its malloc-allocated strings to Rust.
fn take_string(string: *mut c_char) -> Option<String> {
    if string.is_null() {
        return None;
    }
    // SAFETY: The bridge returns NUL-terminated UTF-8 and accepts it back exactly once.
    unsafe {
        let value = CStr::from_ptr(string).to_string_lossy().into_owned();
        soletrando_free_string(string);
        Some(value)
    }
}

pub(crate) fn microphones() -> Result<Vec<Microphone>> {
    #[derive(Deserialize)]
    struct Device {
        id: String,
        label: String,
    }

    // SAFETY: Enumeration takes no pointers and does not retain Rust data.
    let json =
        take_string(unsafe { soletrando_microphones() }).context("Cannot list microphones")?;
    let devices: Vec<Device> = serde_json::from_str(&json)?;
    Ok(std::iter::once(Microphone {
        id: None,
        label: "System default".into(),
    })
    .chain(devices.into_iter().map(|device| Microphone {
        id: Some(device.id),
        label: device.label,
    }))
    .collect())
}

struct AudioQueue {
    sender: mpsc::Sender<Vec<u8>>,
    overrun: std::sync::atomic::AtomicBool,
}

extern "C" fn receive_audio(context: *mut c_void, bytes: *const u8, count: usize) {
    if count == 0 {
        return;
    }
    // SAFETY: The capture owns this context and the bytes are valid for this callback.
    let queue = unsafe { &*context.cast::<AudioQueue>() };
    let bytes = unsafe { std::slice::from_raw_parts(bytes, count) };
    if let Err(mpsc::error::TrySendError::Full(_)) = queue.sender.try_send(bytes.to_vec()) {
        queue
            .overrun
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(crate) struct MicrophoneInput {
    handle: NonNull<c_void>,
    queue: Box<AudioQueue>,
    receiver: mpsc::Receiver<Vec<u8>>,
    current: Vec<u8>,
    offset: usize,
}

// SAFETY: AVFoundation uses serial native queues. Dropping this handle from any Rust thread
// stops the capture and drains callbacks before releasing the context.
unsafe impl Send for MicrophoneInput {}

impl MicrophoneInput {
    pub(crate) fn start(device: Option<&str>, _limit: usize) -> Result<Self> {
        let device = device.map(CString::new).transpose()?;
        let (sender, receiver) = mpsc::channel(64);
        let mut queue = Box::new(AudioQueue {
            sender,
            overrun: false.into(),
        });
        let mut error = ptr::null_mut();
        // SAFETY: The device ID is borrowed during the call. On success the callback context
        // stays allocated until the native stop function has drained the callback queue.
        let handle = unsafe {
            soletrando_capture_start(
                device.as_ref().map_or(ptr::null(), |id| id.as_ptr()),
                receive_audio,
                (&raw mut *queue).cast(),
                &mut error,
            )
        };
        let handle = NonNull::new(handle).with_context(|| {
            take_string(error).unwrap_or_else(|| "Cannot start microphone capture".into())
        })?;
        Ok(Self {
            handle,
            queue,
            receiver,
            current: Vec::new(),
            offset: 0,
        })
    }

    pub(crate) async fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        ensure!(
            !self
                .queue
                .overrun
                .load(std::sync::atomic::Ordering::Relaxed),
            "Microphone capture could not keep up. Try recording again"
        );
        if self.offset == self.current.len() {
            let Some(chunk) = self.receiver.recv().await else {
                return Ok(0);
            };
            self.current = chunk;
            self.offset = 0;
        }
        let count = buffer.len().min(self.current.len() - self.offset);
        buffer[..count].copy_from_slice(&self.current[self.offset..self.offset + count]);
        self.offset += count;
        Ok(count)
    }

    pub(crate) async fn stop(self) -> Result<()> {
        tokio::task::spawn_blocking(move || drop(self)).await?;
        Ok(())
    }
}

impl Drop for MicrophoneInput {
    fn drop(&mut self) {
        // SAFETY: This is the unique owning handle. `queue` outlives the call.
        unsafe { soletrando_capture_stop(self.handle.as_ptr()) };
    }
}

pub(crate) const KEY_ACCESS_HELP: &str = "Allow this copy of Soletrando in System Settings → Privacy & Security → Accessibility. If Soletrando is already listed and typing fails, remove the old entry and add the app you are running.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MicrophoneAccess {
    NotDetermined,
    Restricted,
    Denied,
    Granted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SetupPermissions {
    pub(crate) microphone: MicrophoneAccess,
    pub(crate) accessibility: bool,
}

impl SetupPermissions {
    pub(crate) fn current() -> Self {
        // SAFETY: These read-only system queries take no pointers.
        let (audio, accessibility) = unsafe {
            (
                soletrando_microphone_authorization(),
                soletrando_can_post_keys(),
            )
        };
        // AVAuthorizationStatus is an NSInteger. Unknown values must also block setup.
        let microphone = match audio {
            0 => MicrophoneAccess::NotDetermined,
            2 => MicrophoneAccess::Denied,
            3 => MicrophoneAccess::Granted,
            _ => MicrophoneAccess::Restricted,
        };
        Self {
            microphone,
            accessibility,
        }
    }

    pub(crate) fn microphone_allowed(self) -> bool {
        self.microphone == MicrophoneAccess::Granted
    }

    pub(crate) fn ready(self) -> bool {
        self.microphone_allowed() && self.accessibility
    }
}

pub(crate) fn request_microphone_access() {
    // SAFETY: AVFoundation owns the asynchronous request and its completion handler.
    unsafe { soletrando_request_microphone_access() };
}

pub(crate) fn open_microphone_settings() {
    // SAFETY: The UI invokes this pointer-free AppKit call on the main thread.
    unsafe { soletrando_open_microphone_settings() };
}

pub(crate) fn can_post_keys() -> bool {
    // SAFETY: CoreGraphics checks the current process without borrowing any data.
    unsafe { soletrando_can_post_keys() }
}

pub(crate) fn request_key_access() {
    // SAFETY: The button invokes the system permission request on the main thread.
    unsafe { soletrando_request_key_access() }
}

pub(crate) fn type_text(mut text: &str) -> Result<()> {
    ensure!(can_post_keys(), "{KEY_ACCESS_HELP}");
    while !text.is_empty() {
        // Quartz allows up to 20 UTF-16 units per keyboard event. Do not split a scalar value.
        let mut units = [0; 20];
        let mut used = 0;
        let mut consumed = 0;
        for character in text.chars() {
            if used + character.len_utf16() > units.len() {
                break;
            }
            used += character.encode_utf16(&mut units[used..]).len();
            consumed += character.len_utf8();
        }
        // SAFETY: The array contains `used` initialized UTF-16 units and lives through the call.
        ensure!(
            unsafe { soletrando_type_unicode(units.as_ptr(), used) },
            "macOS could not create keyboard events"
        );
        text = &text[consumed..];
    }
    Ok(())
}

pub(crate) fn starts_at_login() -> bool {
    // SAFETY: This call queries the app's own login-item status.
    unsafe { soletrando_starts_at_login() }
}

pub(crate) fn set_login(enabled: bool) -> Result<()> {
    let mut error = ptr::null_mut();
    // SAFETY: The error pointer is writable for this synchronous call.
    if unsafe { soletrando_set_login(enabled, &mut error) } {
        return Ok(());
    }
    bail!(
        "{}",
        take_string(error).unwrap_or_else(|| "Cannot update the login item".into())
    )
}

type ShortcutSender = mpsc::UnboundedSender<ShortcutEvent>;

extern "C" fn receive_shortcut(context: *mut c_void, pressed: bool) {
    // SAFETY: ShortcutRegistration keeps this context alive until the handler is removed.
    let sender = unsafe { &*context.cast::<ShortcutSender>() };
    let _ = sender.send(if pressed {
        ShortcutEvent::Pressed
    } else {
        ShortcutEvent::Released
    });
}

pub(crate) struct ShortcutRegistration {
    handle: NonNull<c_void>,
    _context: Box<ShortcutSender>,
}

impl ShortcutRegistration {
    pub(crate) fn start(sender: ShortcutSender) -> Result<Self> {
        let mut context = Box::new(sender);
        let mut label = ptr::null();
        let mut error = ptr::null_mut();
        // SAFETY: Registration is on the GPUI main thread. Drop removes the callback before
        // releasing its sender. The registration owns the label until reconfiguration or drop.
        let handle = unsafe {
            soletrando_shortcut_start(
                receive_shortcut,
                (&raw mut *context).cast(),
                &mut label,
                &mut error,
            )
        };
        let handle = NonNull::new(handle).with_context(|| {
            take_string(error).unwrap_or_else(|| "Cannot start keyboard shortcuts".into())
        })?;
        // SAFETY: Successful registration supplies a live NUL-terminated label.
        let label = unsafe { CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned();
        let _ = context.send(ShortcutEvent::Ready(label, true));
        Ok(Self {
            handle,
            _context: context,
        })
    }

    pub(crate) fn configure(&self) {
        let mut error = ptr::null_mut();
        // SAFETY: This registration is alive and the dialog runs on the GPUI main thread.
        let label = unsafe { soletrando_shortcut_configure(self.handle.as_ptr(), &mut error) };
        if let Some(error) = take_string(error) {
            let _ = self
                ._context
                .send(ShortcutEvent::ConfigurationFailed(error));
        } else if !label.is_null() {
            // SAFETY: The registration owns this NUL-terminated label while we copy it.
            let label = unsafe { CStr::from_ptr(label) }
                .to_string_lossy()
                .into_owned();
            let _ = self._context.send(ShortcutEvent::Ready(label, true));
        }
    }

    pub(crate) fn set_toggle(&self, toggle: bool) {
        // SAFETY: Mode changes and shortcut callbacks run on the GPUI main thread.
        unsafe { soletrando_shortcut_set_toggle(self.handle.as_ptr(), toggle) }
    }
}

impl Drop for ShortcutRegistration {
    fn drop(&mut self) {
        // SAFETY: This owns the registration and is dropped on the GPUI main thread.
        unsafe { soletrando_shortcut_stop(self.handle.as_ptr()) };
    }
}
