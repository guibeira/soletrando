use std::{io::ErrorKind, ptr, slice, thread, time::Duration};

use crate::audio::{Microphone, RATE};
use anyhow::{Context, Result, bail, ensure};
use tokio::sync::mpsc;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, STGM_READ, StructuredStorage::PropVariantToStringAlloc,
        },
    },
    core::{HSTRING, PWSTR},
};

fn with_devices<T>(f: impl FnOnce(IMMDeviceEnumerator) -> Result<T>) -> Result<T> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: Constructed only after successful initialization on this thread.
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: All COM interfaces are created, used and released within this thread's closure.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let _apartment = Apartment;
    let devices = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    f(devices)
}

// Both GetId and PropVariantToStringAlloc transfer a CoTaskMem-allocated string.
unsafe fn take_string(value: PWSTR) -> Result<String> {
    ensure!(!value.is_null(), "Windows returned an empty device string");
    // SAFETY: The caller transfers a valid, NUL-terminated string, freed once after copying.
    let text = unsafe { value.to_string() };
    unsafe { CoTaskMemFree(Some(value.0.cast())) };
    Ok(text?)
}

pub(crate) fn microphones() -> Result<Vec<Microphone>> {
    with_devices(|devices| {
        let mut choices = vec![Microphone {
            id: None,
            label: "System default".into(),
        }];
        // SAFETY: Devices and property values stay in the enumerating apartment.
        unsafe {
            let inputs = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            for index in 0..inputs.GetCount()? {
                let device = inputs.Item(index)?;
                let id = take_string(device.GetId()?)?;
                let label = device
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
                    .and_then(|value| PropVariantToStringAlloc(&value))
                    .ok()
                    .and_then(|value| take_string(value).ok())
                    .unwrap_or_else(|| id.clone());
                choices.push(Microphone {
                    id: Some(id),
                    label,
                });
            }
        }
        Ok(choices)
    })
}

pub(crate) struct MicrophoneInput {
    receiver: mpsc::Receiver<Result<Vec<u8>>>,
    worker: thread::JoinHandle<()>,
    packet: Vec<u8>,
    offset: usize,
}

impl MicrophoneInput {
    pub(crate) fn start(id: Option<&str>, limit: usize) -> Result<Self> {
        let id = id.map(str::to_owned);
        let (sender, receiver) = mpsc::channel(32);
        let worker = thread::Builder::new()
            .name("soletrando-wasapi".into())
            .spawn(move || {
                if let Err(err) = record(id.as_deref(), limit, &sender) {
                    let _ = sender.blocking_send(Err(err));
                }
            })?;
        Ok(Self {
            receiver,
            worker,
            packet: Vec::new(),
            offset: 0,
        })
    }

    pub(crate) async fn read(&mut self, dest: &mut [u8]) -> Result<usize> {
        if self.offset == self.packet.len() {
            let Some(packet) = self.receiver.recv().await else {
                return Ok(0);
            };
            self.packet = packet?;
            self.offset = 0;
        }
        let count = dest.len().min(self.packet.len() - self.offset);
        dest[..count].copy_from_slice(&self.packet[self.offset..self.offset + count]);
        self.offset += count;
        Ok(count)
    }

    pub(crate) async fn stop(mut self) -> Result<()> {
        self.receiver.close();
        tokio::task::spawn_blocking(move || {
            self.worker
                .join()
                .map_err(|_| std::io::Error::from(ErrorKind::Other))
        })
        .await??;
        Ok(())
    }
}

fn record(
    id: Option<&str>,
    mut remaining: usize,
    sender: &mpsc::Sender<Result<Vec<u8>>>,
) -> Result<()> {
    with_devices(|devices| {
        // SAFETY: The stream and all its interfaces are local to this dedicated thread. The
        // engine converts the mix format to the requested mono signed PCM16 sample format.
        let client: IAudioClient = unsafe {
            let device = match id {
                Some(id) => devices.GetDevice(&HSTRING::from(id)),
                None => devices.GetDefaultAudioEndpoint(eCapture, eMultimedia),
            }
            .context("The selected microphone is unavailable")?;
            device.Activate(CLSCTX_ALL, None)?
        };
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: 2 * RATE,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: The format is valid PCM, and WASAPI borrows it only during Initialize.
        let capture: IAudioCaptureClient = unsafe {
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 1_000_000, 0, &format, None)
                .context("Cannot open the microphone. Check microphone access for desktop apps in Windows Settings")?;
            let capture = client.GetService()?;
            client.Start()?;
            capture
        };
        while remaining != 0 && !sender.is_closed() {
            // SAFETY: GetBuffer and ReleaseBuffer run on the same thread; no pointer escapes
            // the packet lifetime. Silent packets may provide no backing data.
            let packet = unsafe {
                if capture.GetNextPacketSize()? == 0 {
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }
                let (mut data, mut frames, mut flags) = (ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = remaining.min(frames as usize);
                let bytes = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    Some(vec![0; samples * 2])
                } else if data.is_null() {
                    None
                } else {
                    Some(slice::from_raw_parts(data, samples * 2).to_vec())
                };
                capture.ReleaseBuffer(frames)?;
                if samples == 0 {
                    continue;
                }
                remaining -= samples;
                bytes.context("The microphone returned an invalid audio packet")?
            };
            match sender.try_send(Ok(packet)) {
                Ok(()) => (),
                Err(mpsc::error::TrySendError::Closed(_)) => break,
                Err(mpsc::error::TrySendError::Full(_)) => {
                    bail!("Microphone capture could not keep up. Try recording again")
                }
            }
        }
        // SAFETY: This is the same live stream started above; release also closes it on errors.
        unsafe { client.Stop()? };
        Ok(())
    })
}
