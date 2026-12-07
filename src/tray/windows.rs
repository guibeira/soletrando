#![cfg(target_os = "windows")]
//! Windows system tray integration
//!
//! Provides system tray icon support for Windows

use anyhow::{Context, Result};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// System tray icon handler
pub struct WindowsTray {
    hwnd: HWND,
}

impl WindowsTray {
    /// Create system tray icon
    pub fn new() -> Result<Self> {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR::null(),
                PCWSTR("Soletrando"),
                WS_OVERLAPPED,
                0, 0, 0, 0,
                None, None, None, None,
            )?;

            Ok(Self { hwnd })
        }
    }

    /// Show tray icon
    pub fn show(&self) -> Result<()> {
        // TODO: Implement shell tray icon using Shell_NotifyIcon
        Ok(())
    }

    /// Hide tray icon
    pub fn hide(&self) {
        // TODO: Implement shell tray icon removal
    }
}

impl Drop for WindowsTray {
    fn drop(&mut self) {
        self.hide();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Check if app should start at login
pub fn starts_at_login() -> Result<bool> {
    // TODO: Implement registry check for HKCU\Software\Microsoft\Windows\CurrentVersion\Run
    Ok(false)
}

/// Set app to start at login
pub fn set_start_at_login(enabled: bool) -> Result<()> {
    // TODO: Implement registry modification for HKCU\Software\Microsoft\Windows\CurrentVersion\Run
    if enabled {
        // Add registry entry
    } else {
        // Remove registry entry
    }
    Ok(())
}
