#![cfg(target_os = "windows")]
//! Windows platform integration for Soletrando
//!
//! This module provides Windows-specific implementations for:
//! - Audio capture using WASAPI
//! - Text insertion using SendInput API
//! - Global shortcuts using RegisterHotKey

use anyhow::{Context, Result, bail};
use tokio::sync::mpsc;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, TRUE, WPARAM};
use windows::Win32::Media::Audio::*
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// Audio capture configuration
pub const SAMPLE_RATE: u32 = 16000;
pub const CHANNELS: u32 = 1;
pub const BITS_PER_SAMPLE: u32 = 16;

/// Global shortcut IDs
const SHORTCUT_ID: i32 = 1;
const MODIFIER_KEYS: MODIFIERKEYS = MODIFIERKEYS {
    flags: MODIFIER_KEYSTATE::CONTROL | MODIFIER_KEYSTATE::SHIFT,
};
const VIRTUAL_KEY: VIRTUAL_KEY = VK_SPACE;

/// Initialize COM for audio capture
fn init_com() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .context("Failed to initialize COM")?;
    }
    Ok(())
}

/// Cleanup COM
fn uninit_com() {
    unsafe {
        CoUninitialize();
    }
}

/// Audio capture using WASAPI
pub struct WindowsAudioCapture {
    capture_client: Option<IAudioCaptureClient>,
    render_client: Option<IAudioClient>,
    sender: mpsc::UnboundedSender<Vec<u8>>,
}

impl WindowsAudioCapture {
    /// Start audio capture from the default microphone
    pub fn start(sender: mpsc::UnboundedSender<Vec<u8>>) -> Result<Self> {
        init_com()?;

        unsafe {
            // Initialize the audio client
            let mut activate: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = activate
                .GetDefaultAudioEndpoint(EDataFlow::eCapture, ERole::eMultimedia)?;

            let mut audio_client: IAudioClient = device.Activate::<IAudioClient>()?;

            // Initialize audio client in shared mode
            let format = WAVEFORMATEX {
                wFormatTag: WAVEFORMATEXTENSIBLE,
                nChannels: CHANNELS as u16,
                nSamplesPerSec: SAMPLE_RATE,
                nAvgBytesPerSec: SAMPLE_RATE * (BITS_PER_SAMPLE / 8) * CHANNELS as u32,
                nBlockAlign: (BITS_PER_SAMPLE / 8) * CHANNELS as u16,
                wBitsPerSample: BITS_PER_SAMPLE as u16,
                cbSize: 0,
                ..Default::default()
            };

            audio_client.Initialize(
                AUDCLNT_SHAREMODE::AUDCLNT_SHAREMODE_SHARED,
                0,
                std::time::Duration::from_millis(100),
                std::time::Duration::from_millis(100),
                &format,
                None,
            )?;

            let capture_client = audio_client.GetService::<IAudioCaptureClient>()?;

            Ok(Self {
                capture_client: Some(capture_client),
                render_client: Some(audio_client),
                sender,
            })
        }
    }

    /// Capture audio samples
    pub fn capture(&mut self) -> Result<()> {
        let Some(capture_client) = &self.capture_client else {
            bail!("Capture client not initialized");
        };

        unsafe {
            let mut frames = 0u32;
            let mut packet = std::ptr::null_mut();

            capture_client.GetNextBufferSize(&mut frames)?.ok();
            capture_client.GetBuffer(&mut packet, &mut frames, None, None)?;

            if !packet.is_null() && frames > 0 {
                let bytes = std::slice::from_raw_parts(packet.cast::<u8>(), (frames * 2) as usize);
                let _ = self.sender.send(bytes.to_vec());

                capture_client.ReleaseBuffer(frames)?;
            }
        }

        Ok(())
    }

    /// Stop audio capture
    pub fn stop(&mut self) {
        if let Some(client) = &self.render_client {
            unsafe {
                let _ = client.Stop();
            }
        }
        self.capture_client = None;
        self.render_client = None;
        uninit_com();
    }
}

/// Text insertion using SendInput API
pub fn insert_text(text: &str) -> Result<()> {
    unsafe {
        let mut inputs = Vec::new();

        for c in text.encode_utf16() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(c as u16),
                        wScan: 0,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });

            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(c as u16),
                        wScan: 0,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }

        let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if sent as usize != inputs.len() {
            bail!("Failed to send all input events");
        }
    }

    Ok(())
}

/// Global shortcut handler
pub struct ShortcutHandler {
    hwnd: HWND,
}

impl ShortcutHandler {
    /// Register global shortcut Ctrl+Shift+Space
    pub fn register() -> Result<Self> {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR::null(),
                PCWSTR::null(),
                WS_OVERLAPPED,
                0, 0, 0, 0,
                None, None, None, None,
            )?;

            if !RegisterHotKey(
                hwnd,
                SHORTCUT_ID,
                MODIFIER_KEYS.flags,
                VIRTUAL_KEY.0 as u32,
            ).as_bool() {
                bail!("Failed to register global shortcut");
            }

            Ok(Self { hwnd })
        }
    }

    /// Wait for shortcut press
    pub fn wait_for_press(&self) -> Result<()> {
        unsafe {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == SHORTCUT_ID {
                    return Ok(());
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    /// Unregister global shortcut
    pub fn unregister(&self) {
        unsafe {
            let _ = UnregisterHotKey(self.hwnd, SHORTCUT_ID);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl Drop for ShortcutHandler {
    fn drop(&mut self) {
        self.unregister();
    }
}
