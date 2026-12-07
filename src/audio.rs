#[cfg(target_os = "windows")]
use crate::windows::WindowsAudioCapture;

use std::io::Cursor;
#[cfg(target_os = "linux")]
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use crate::macos::MicrophoneInput;
use anyhow::{Context, Result, bail};
#[cfg(target_os = "linux")]
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;
#[cfg(target_os = "linux")]
use tokio::{
    io::AsyncReadExt,
    process::{Child, ChildStdout, Command},
};

pub(crate) const RATE: u32 = 16_000;
const METER_INTERVAL: f32 = 0.020;
const METER_SAMPLES: usize = RATE as usize / 50;

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct VoiceHistory(pub(crate) [u8; 30]);

impl VoiceHistory {
    pub(crate) fn level_at(&self, seconds_ago: f32) -> f32 {
        let index = (seconds_ago / METER_INTERVAL).clamp(0., (self.0.len() - 1) as f32);
        let recent = index as usize;
        let older = (recent + 1).min(self.0.len() - 1);
        let level = f32::from(self.0[recent]);
        (level + (f32::from(self.0[older]) - level) * index.fract()) / 255.
    }

    pub(crate) fn has_signal(&self) -> bool {
        self.0.iter().any(|&level| level > 1)
    }
}

#[derive(Default)]
struct VoiceMeter {
    history: VoiceHistory,
    samples: usize,
    sum: f32,
    sum_squared: f32,
    smoothed: f32,
}

impl VoiceMeter {
    fn observe(&mut self, frame: &[u8]) -> u16 {
        let mut peak = 0;
        for &bytes in frame.as_chunks::<2>().0 {
            let sample = i16::from_le_bytes(bytes);
            peak = peak.max(sample.unsigned_abs());
            let normalized = f32::from(sample) / 32768.;
            self.sum += normalized;
            self.sum_squared += normalized * normalized;
            self.samples += 1;
            if self.samples == METER_SAMPLES {
                self.finish_interval();
            }
        }
        peak
    }

    fn finish_interval(&mut self) {
        // Match the design preview's RMS meter. Removing DC prevents an offset from looking like speech.
        let mean = self.sum / METER_SAMPLES as f32;
        let rms = (self.sum_squared / METER_SAMPLES as f32 - mean * mean)
            .max(0.)
            .sqrt();
        let db = 20. * rms.max(0.0001).log10();
        let target = ((db + 51.) / 33.).clamp(0., 1.).powf(1.15);
        let response = if target > self.smoothed { 0.025 } else { 0.095 };
        self.smoothed += (target - self.smoothed) * (1. - (-METER_INTERVAL / response).exp());
        self.history.0.rotate_right(1);
        self.history.0[0] = (255. * self.smoothed).round() as u8;
        self.samples = 0;
        self.sum = 0.;
        self.sum_squared = 0.;
    }
}

#[derive(Clone)]
pub(crate) struct Microphone {
    pub(crate) id: Option<String>,
    pub(crate) label: String,
}

#[cfg(target_os = "windows")]
pub(crate) async fn microphones() -> Result<Vec<Microphone>> {
    // For now, return empty list - WASAPI enumeration can be added later
    Ok(vec![Microphone {
        id: None,
        label: "System default".into(),
    }])
}

#[cfg(target_os = "macos")]
pub(crate) async fn microphones() -> Result<Vec<Microphone>> {
    tokio::task::spawn_blocking(crate::macos::microphones).await?
}

#[cfg(target_os = "linux")]
pub(crate) async fn microphones() -> Result<Vec<Microphone>> {
    let output = tokio::time::timeout(
        Duration::from_secs(5),
        Command::new("pw-dump").kill_on_drop(true).output(),
    )
    .await
    .context("PipeWire did not respond")?
    .context("PipeWire tools are required to list microphones")?;
    if !output.status.success() {
        bail!("Cannot connect to the PipeWire audio service");
    }
    let nodes: Vec<Value> =
        serde_json::from_slice(&output.stdout).context("Cannot read PipeWire devices")?;
    let mut choices = vec![Microphone {
        id: None,
        label: "System default".into(),
    }];
    for node in nodes {
        let properties = &node["info"]["props"];
        if properties["media.class"] != "Audio/Source" {
            continue;
        }
        if let Some(id) = properties["node.name"].as_str() {
            let label = properties["node.description"].as_str().unwrap_or(id);
            choices.push(Microphone {
                id: Some(id.into()),
                label: label.into(),
            });
        }
    }
    Ok(choices)
}

pub(crate) struct Audio(pub(crate) Vec<u8>);

impl Audio {
    pub(crate) fn wav(&self) -> Result<Vec<u8>> {
        let mut buffer = Cursor::new(Vec::with_capacity(self.0.len() + 44));
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut buffer, spec)?;
        for &sample in self.0.as_chunks::<2>().0 {
            writer.write_sample(i16::from_le_bytes(sample))?;
        }
        writer.finalize()?;
        Ok(buffer.into_inner())
    }

    pub(crate) fn seconds(&self) -> f32 {
        self.0.len() as f32 / (2 * RATE) as f32
    }

    pub(crate) fn has_voice_level(&self) -> bool {
        self.0
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|&&pair| i16::from_le_bytes(pair).unsigned_abs() > 100)
            .take((RATE / 10) as usize)
            .count()
            >= (RATE / 10) as usize
    }
}

#[cfg(target_os = "linux")]
struct MicrophoneInput {
    child: Child,
    stdout: ChildStdout,
}

#[cfg(target_os = "linux")]
impl MicrophoneInput {
    fn start(microphone: Option<&str>, limit: usize) -> Result<Self> {
        let mut command = crate::process::managed("pw-record");
        command
            .args([
                "--raw",
                "--rate",
                "16000",
                "--channels",
                "1",
                "--format",
                "s16",
                "--media-role",
                "Speech",
            ])
            .arg("--sample-count")
            .arg(limit.to_string());
        if let Some(target) = microphone {
            command.arg("--target").arg(target);
        }
        let mut child = command
            .arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context(
                "Cannot start microphone capture. Install the PipeWire tools for your desktop",
            )?;
        let stdout = child
            .stdout
            .take()
            .context("Microphone output is unavailable")?;
        Ok(Self { child, stdout })
    }

    async fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        Ok(self.stdout.read(buffer).await?)
    }

    async fn stop(mut self) -> Result<()> {
        if self.child.try_wait()?.is_none() {
            self.child.kill().await?;
        }
        Ok(())
    }
}

pub(crate) struct Capture {
    stop: Option<oneshot::Sender<()>>,
    result: JoinHandle<Result<Audio>>,
    level: Arc<AtomicU8>,
    voice: watch::Receiver<VoiceHistory>,
    start: Instant,
}

impl Capture {
    pub(crate) fn start(runtime: &Handle, microphone: Option<&str>, seconds: u32) -> Result<Self> {
        let _guard = runtime.enter();
        let limit = (RATE * seconds) as usize;
        let mut input = MicrophoneInput::start(microphone, limit)?;
        let (stop, mut stopped) = oneshot::channel();
        let level = Arc::new(AtomicU8::new(0));
        let meter = level.clone();
        let (voice_levels, voice) = watch::channel(VoiceHistory::default());
        let result = runtime.spawn(async move {
            let mut bytes = Vec::new();
            let mut chunk = [0_u8; 4096];
            let mut requested_stop = false;
            let mut voice_meter = VoiceMeter::default();
            while bytes.len() < limit * 2 {
                let count = tokio::select! {
                    read = input.read(&mut chunk) => read?,
                    _ = &mut stopped => { requested_stop = true; break; }
                    _ = tokio::time::sleep(Duration::from_secs(4)) => bail!("No audio arrived from the selected microphone"),
                };
                if count == 0 { break; }
                let from = bytes.len() & !1;
                let count = count.min(limit * 2 - bytes.len());
                bytes.extend_from_slice(&chunk[..count]);
                let frame = &bytes[from..bytes.len() & !1];
                let peak = voice_meter.observe(frame);
                voice_levels.send_replace(voice_meter.history);
                meter.store((peak / 550).min(22) as u8, Ordering::Relaxed);
            }
            input.stop().await?;
            if !requested_stop && bytes.is_empty() { bail!("The microphone did not return audio. Check its connection and permissions"); }
            bytes.truncate(bytes.len() & !1);
            Ok(Audio(bytes))
        });
        Ok(Self {
            stop: Some(stop),
            result,
            level,
            voice,
            start: Instant::now(),
        })
    }

    pub(crate) fn level(&self) -> u8 {
        self.level.load(Ordering::Relaxed)
    }

    pub(crate) fn voice_history(&self) -> VoiceHistory {
        *self.voice.borrow()
    }
    pub(crate) fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    pub(crate) fn is_active(&self) -> bool {
        self.stop.is_some() && !self.result.is_finished()
    }

    pub(crate) fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    pub(crate) async fn finish(mut self) -> Result<Audio> {
        self.request_stop();
        self.result.await.context("The microphone task stopped")?
    }
}

#[cfg(test)]
mod tests {
    use super::{METER_SAMPLES, VoiceMeter};

    #[test]
    fn waveform_responds_to_quiet_speech_and_settles_after_a_pause() {
        let mut meter = VoiceMeter::default();
        let quiet_audio = [300_i16, -300]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect::<Vec<_>>()
            .repeat(METER_SAMPLES / 2);
        for _ in 0..8 {
            assert_eq!(meter.observe(&quiet_audio), 300);
        }
        assert!(meter.history.level_at(0.) > 0.15);
        assert!(meter.history.level_at(0.44) < 0.01);
        let silence = [0; 2 * METER_SAMPLES];
        for _ in 0..60 {
            meter.observe(&silence);
        }
        assert!(!meter.history.has_signal());
    }
}
