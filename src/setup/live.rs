use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::audio::{Audio, RATE};
use crate::engine::{Doctor, Voice};
use crate::typing;

const BYTES_PER_SECOND: usize = RATE as usize * 2;
const PAUSE: usize = BYTES_PER_SECOND * 55 / 100;
const MAX_PHRASE: usize = BYTES_PER_SECOND * 4;

type Transcript = (String, Doctor, Result<()>);

pub(super) struct LiveDictation(JoinHandle<Result<Transcript>>);

impl LiveDictation {
    pub(super) fn start(
        runtime: &Handle,
        audio: mpsc::UnboundedReceiver<Audio>,
        engine: Arc<Voice>,
        language: String,
        capitalize: bool,
        leading_space: bool,
    ) -> Self {
        Self(runtime.spawn(dictate(audio, engine, language, capitalize, leading_space)))
    }

    pub(super) async fn finish(mut self) -> Result<Transcript> {
        (&mut self.0).await.context("Live dictation stopped")?
    }
}

impl Drop for LiveDictation {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Default)]
struct Phrase {
    audio: Vec<u8>,
    silence: usize,
}

impl Phrase {
    fn push(&mut self, frame: Audio) -> Option<Audio> {
        let samples = frame.0.as_chunks::<2>().0;
        let voiced = samples
            .iter()
            .filter(|&&sample| i16::from_le_bytes(sample).unsigned_abs() > 160)
            .take(samples.len().div_ceil(16))
            .count()
            >= samples.len().div_ceil(16);
        if voiced {
            self.silence = 0;
        } else if self.audio.is_empty() {
            return None;
        } else {
            self.silence += frame.0.len();
        }
        self.audio.extend(frame.0);
        if self.silence >= PAUSE || self.audio.len() >= MAX_PHRASE {
            return self.finish();
        }
        None
    }

    fn finish(&mut self) -> Option<Audio> {
        self.silence = 0;
        let audio = Audio(std::mem::take(&mut self.audio));
        (audio.seconds() >= 0.35 && audio.has_voice_level()).then_some(audio)
    }
}

async fn dictate(
    mut incoming: mpsc::UnboundedReceiver<Audio>,
    engine: Arc<Voice>,
    language: String,
    capitalize: bool,
    leading_space: bool,
) -> Result<Transcript> {
    let mut phrase = Phrase::default();
    let mut transcript = String::new();
    let mut doctor = None;
    let mut recognition_error = None;
    let mut insertion = Ok(());
    loop {
        let final_frame = match incoming.recv().await {
            Some(frame) => {
                let Some(audio) = phrase.push(frame) else {
                    continue;
                };
                (audio, false)
            }
            None => {
                let Some(audio) = phrase.finish() else {
                    break;
                };
                (audio, true)
            }
        };
        let (audio, complete) = final_frame;
        match engine.transcribe(audio, &language).await {
            Ok((text, status)) => {
                let mut text = text.trim().to_owned();
                let first_phrase = transcript.is_empty();
                if first_phrase
                    && capitalize
                    && let Some(first) = text.chars().next()
                {
                    let uppercase = first.to_uppercase().to_string();
                    text.replace_range(..first.len_utf8(), &uppercase);
                }
                if insertion.is_ok() {
                    let fragment = if !first_phrase || leading_space {
                        format!(" {text}")
                    } else {
                        text.clone()
                    };
                    insertion = typing::insert(&fragment).await;
                }
                if !first_phrase {
                    transcript.push(' ');
                }
                transcript.push_str(&text);
                doctor = Some(status);
            }
            Err(error) => recognition_error = Some(error),
        }
        if complete {
            break;
        }
    }
    let Some(doctor) = doctor else {
        if let Some(error) = recognition_error {
            return Err(error);
        }
        anyhow::bail!("No speech was detected. Try a longer recording");
    };
    ensure!(!transcript.is_empty(), "Voice did not recognize speech");
    Ok((transcript, doctor, insertion))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_finishes_an_utterance_before_the_recording_ends() {
        let mut phrase = Phrase::default();
        for _ in 0..10 {
            assert!(phrase.push(Audio(vec![0; 3200])).is_none());
        }
        for _ in 0..5 {
            assert!(phrase.push(Audio([0, 8].repeat(1600))).is_none());
        }
        for _ in 0..5 {
            assert!(phrase.push(Audio(vec![0; 3200])).is_none());
        }
        assert!(phrase.push(Audio(vec![0; 3200])).is_some());
        assert!(phrase.finish().is_none());
    }
}
