//! Native Windows desktop services.

pub(crate) mod audio;
use crate::shortcut::ShortcutEvent;
use anyhow::{Context, Result, ensure};
use std::{slice, thread, time::Duration};
use tokio::sync::mpsc::UnboundedSender;
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
                UnregisterHotKey, VK_SPACE,
            },
            WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY},
        },
    },
    core::PCWSTR,
};

pub(crate) fn listen(sender: UnboundedSender<ShortcutEvent>) -> Result<()> {
    const ID: i32 = 1;
    // SAFETY: No window or callbacks: registration and the message queue belong to this thread.
    unsafe {
        RegisterHotKey(
            None,
            ID,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_SPACE.0.into(),
        )
    }
    .context("Ctrl+Shift+Space is already in use or unavailable")?;
    struct Registration;
    impl Drop for Registration {
        fn drop(&mut self) {
            // SAFETY: Dropped on the thread that registered ID.
            let _ = unsafe { UnregisterHotKey(None, ID) };
        }
    }
    let _registration = Registration;
    let _ = sender.send(ShortcutEvent::Ready("Ctrl+Shift+Space".into(), false));
    let mut down = false;
    while !sender.is_closed() {
        let mut msg = MSG::default();
        // SAFETY: msg is writable and we only consume hotkey messages on our private thread.
        while unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
            if msg.wParam.0 == ID as usize {
                // MOD_NOREPEAT means a second message represents a new press, even if both
                // edges fell between polls. Preserve their order for rapid toggle taps.
                if down {
                    let _ = sender.send(ShortcutEvent::Released);
                }
                let _ = sender.send(ShortcutEvent::Pressed);
                down = true;
            }
        }
        // SAFETY: Only check release of the registered Space key, and only after WM_HOTKEY.
        if down && unsafe { GetAsyncKeyState(VK_SPACE.0.into()) } >= 0 {
            let _ = sender.send(ShortcutEvent::Released);
            down = false;
        }
        thread::sleep(Duration::from_millis(if down { 8 } else { 35 }));
    }
    Ok(())
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Soletrando";

pub(crate) fn starts_at_login() -> bool {
    windows_registry::CURRENT_USER
        .open(RUN)
        .and_then(|k| k.get_string(NAME))
        .is_ok()
}

pub(crate) fn set_login(enable: bool) -> Result<()> {
    let key = windows_registry::CURRENT_USER.create(RUN)?;
    if enable {
        let exe = std::env::current_exe()?;
        let path = exe
            .to_str()
            .context("The executable path is not valid Unicode")?;
        key.set_string(NAME, format!("\"{path}\""))?;
    } else if let Err(error) = key.remove_value(NAME)
        && error.code() != ERROR_FILE_NOT_FOUND.to_hresult()
    {
        return Err(error.into());
    }
    Ok(())
}

/// Protect or restore a session with the current user's DPAPI key (never machine-wide).
pub(crate) fn session_bytes(bytes: &[u8], protect: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: DPAPI only reads input, initializes output on success, and allocates its
    // buffer with LocalAlloc. Copy before freeing; never expose the token in error text.
    unsafe {
        if protect {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }?;
        ensure!(
            !output.pbData.is_null(),
            "Windows did not return session data"
        );
        let result = slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}
