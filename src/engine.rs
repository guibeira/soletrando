use std::collections::HashMap;
#[cfg(unix)]
use std::fs::{self, File, OpenOptions};
#[cfg(unix)]
use std::io::{Read, Write};
use std::net::Ipv6Addr;
#[cfg(unix)]
use std::net::{Ipv4Addr, TcpListener};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
#[cfg(unix)]
use flate2::read::GzDecoder;
use iii_sdk::iii::WorkerMetadata;
use iii_sdk::runtime::IIIConnectionState;
use iii_sdk::{CallRequest, IIIClient, InitOptions, WorkerIdentityMode, register_worker};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
#[cfg(unix)]
use sha2::{Digest, Sha256};
#[cfg(unix)]
use tokio::process::{Child, Command};
use tokio::runtime::Handle;
use tokio::sync::watch;
use url::Url;

use crate::audio::Audio;
use crate::cloud::{Session, engine_url};
#[cfg(unix)]
use crate::settings::atomic_write;
use crate::settings::{EnginePreference, Paths};

#[cfg(target_os = "linux")]
const III: Package = Package {
    name: "iii",
    directory: "iii-0.27.0",
    url: "https://github.com/iii-hq/iii/releases/download/iii/v0.27.0/iii-x86_64-unknown-linux-gnu.tar.gz",
    sha256: "ce46e213165aab051b019da444a22ffad4b4e7f2a26c3d992bf6f62a4b6f37dd",
};
#[cfg(target_os = "linux")]
const VOICE: Package = Package {
    name: "voice",
    directory: "voice-0.3.0",
    url: "https://github.com/iii-hq/workers/releases/download/build-voice-c901b06d65bc827b7e1fc87a6a41f4c4a15b52d3/voice-x86_64-unknown-linux-gnu.tar.gz",
    sha256: "c16e089cc0ab808d31f23774d7be5c016b47d880bebf0d509ce8d1f906d1c42a",
};

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const III: Package = Package {
    name: "iii",
    directory: "iii-0.27.0",
    url: "https://github.com/iii-hq/iii/releases/download/iii/v0.27.0/iii-aarch64-apple-darwin.tar.gz",
    sha256: "9aeea6578f11e4ea9a9f895520334e2905c5b1b3ac5d002ce87354c8874c37df",
};
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const III: Package = Package {
    name: "iii",
    directory: "iii-0.27.0",
    url: "https://github.com/iii-hq/iii/releases/download/iii/v0.27.0/iii-x86_64-apple-darwin.tar.gz",
    sha256: "2a3acfe53228e68b10b9a53570168735be03785c42fdac4f3e97958cc5b9830f",
};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const VOICE: Package = Package {
    name: "voice",
    directory: "voice-0.3.0",
    url: "https://github.com/iii-hq/workers/releases/download/build-voice-c901b06d65bc827b7e1fc87a6a41f4c4a15b52d3/voice-aarch64-apple-darwin.tar.gz",
    sha256: "7bcad88ad355be71d20f2fecf45e34e111f8482fbbe6220a6c75d6b11c3b571d",
};
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const VOICE: Package = Package {
    name: "voice",
    directory: "voice-0.3.0",
    url: "https://github.com/iii-hq/workers/releases/download/build-voice-c901b06d65bc827b7e1fc87a6a41f4c4a15b52d3/voice-x86_64-apple-darwin.tar.gz",
    sha256: "4630dd4e59e176e2bd45ee1ad74913358908f6e3f5994e92624408e9f8f83277",
};
#[cfg(unix)]
const BINARY_LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Default)]
pub(crate) struct ProgressUpdate {
    pub(crate) label: &'static str,
    pub(crate) completed: u64,
    pub(crate) total: u64,
}

fn progress(
    updates: &watch::Sender<ProgressUpdate>,
    label: &'static str,
    completed: u64,
    total: u64,
) {
    updates.send_replace(ProgressUpdate {
        label,
        completed,
        total,
    });
}

#[cfg(unix)]
struct Package {
    name: &'static str,
    directory: &'static str,
    url: &'static str,
    sha256: &'static str,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Model {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) size_bytes: u64,
    pub(crate) installed: bool,
    kind: String,
    languages: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Catalog {
    pub(crate) models: Vec<Model>,
    pub(crate) whisper_languages: Vec<String>,
}

const SUGGESTED_MODELS: [&str; 3] = ["whisper-base", "whisper-tiny", "whisper-small"];

impl Model {
    fn suggestion_rank(&self) -> usize {
        SUGGESTED_MODELS
            .iter()
            .position(|&id| id == self.id)
            .unwrap_or(SUGGESTED_MODELS.len())
    }

    fn supports(&self, language: &str, whisper_languages: &[String]) -> bool {
        let multilingual = self.languages.iter().any(|code| code == "multilingual");
        if language == "auto" {
            return multilingual;
        }
        let primary = language.split('-').next().unwrap_or(language);
        multilingual && whisper_languages.iter().any(|code| code == primary)
            || self.languages.iter().any(|code| {
                code.split('-')
                    .next()
                    .is_some_and(|code| code.eq_ignore_ascii_case(primary))
            })
    }

    pub(crate) fn recommendation(&self) -> &'static str {
        match self.id.as_str() {
            "whisper-base" => "Recommended · Balance of speed and accuracy",
            "whisper-tiny" => "Fastest · Smallest download",
            "whisper-small" => "More accurate · Needs more resources",
            _ if self.installed => "Already on your engine",
            _ => "Compatible speech model",
        }
    }
}

impl Catalog {
    pub(crate) fn recommendations(&self, language: &str) -> Vec<&Model> {
        let mut supported: Vec<_> = self
            .models
            .iter()
            .filter(|model| model.supports(language, &self.whisper_languages))
            .collect();
        let suggested =
            |model: &&Model| model.installed || model.suggestion_rank() < SUGGESTED_MODELS.len();
        if supported.iter().any(suggested) {
            supported.retain(suggested);
        }
        supported.sort_by_key(|model| (model.suggestion_rank(), model.size_bytes));
        supported
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct Doctor {
    pub(crate) stt: SpeechStatus,
}

#[derive(Clone, Deserialize)]
pub(crate) struct SpeechStatus {
    pub(crate) model: String,
    pub(crate) backend: String,
    pub(crate) installed: bool,
    pub(crate) whisper_device: Option<String>,
    pub(crate) problem: Option<String>,
}

#[derive(Deserialize)]
struct Detection {
    language: String,
}

#[derive(Deserialize)]
struct Transcript {
    text: String,
    backend: String,
    model: String,
}

#[derive(Deserialize)]
struct Download {
    id: String,
    installed: bool,
}

#[cfg(unix)]
struct LocalServices {
    _voice: Child,
    _iii: Child,
    _lock: File,
}

#[cfg(windows)]
struct LocalServices;

pub(crate) struct Voice {
    client: IIIClient,
    runtime: Handle,
    preference: EnginePreference,
    endpoint: Url,
    _services: Option<LocalServices>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloudAction {
    Check,
    Install,
}

pub(crate) enum CloudProbe {
    Ready(Box<VerifiedVoice>),
    Missing,
    Unavailable,
}

pub(crate) struct VerifiedVoice {
    pub(crate) engine: Voice,
    pub(crate) catalog: Catalog,
    pub(crate) doctor: Doctor,
}

impl Voice {
    fn new(
        address: &Url,
        preference: EnginePreference,
        services: Option<LocalServices>,
        authorization: String,
    ) -> Self {
        let options = InitOptions {
            identity: WorkerIdentityMode::Explicit,
            metadata: Some(WorkerMetadata {
                name: format!("soletrando-{}", uuid::Uuid::new_v4()),
                ..Default::default()
            }),
            // An explicit empty value keeps the SDK from inheriting a desktop CLI token.
            headers: Some(HashMap::from([("Authorization".into(), authorization)])),
            ..InitOptions::default()
        };
        Self {
            client: register_worker(address.as_str(), options),
            runtime: Handle::current(),
            preference,
            endpoint: address.clone(),
            _services: services,
        }
    }

    pub(crate) fn preference(&self) -> EnginePreference {
        self.preference.clone()
    }

    pub(crate) fn is_local(&self) -> bool {
        matches!(self.preference, EnginePreference::Local)
    }

    pub(crate) fn is_direct_remote(&self) -> bool {
        matches!(self.preference, EnginePreference::Remote { .. })
    }

    pub(crate) fn is_connected(&self) -> bool {
        self.client.get_connection_state() == IIIConnectionState::Connected
    }

    pub(crate) fn destination(&self) -> String {
        match &self.preference {
            EnginePreference::Local => "This computer".into(),
            EnginePreference::Remote { address, .. } => address.clone(),
            EnginePreference::Cloud { name, .. } => name.clone(),
        }
    }

    pub(crate) fn address(&self) -> &str {
        self.endpoint.as_str()
    }

    pub(crate) async fn remote(url: Url) -> Result<Self> {
        let engine = Self::new(
            &url,
            EnginePreference::Remote {
                address: url.to_string(),
            },
            None,
            String::new(),
        );
        let status = engine.doctor().await.context(
            "Cannot reach Voice on this engine. Check the address, port, and server permissions",
        )?;
        ensure!(
            status.stt.backend == "whisper_cpp",
            "Select the embedded Whisper backend on the remote Voice Worker before connecting"
        );
        engine
            .catalog()
            .await
            .context("This engine needs Voice 0.3.0 or newer")?;
        Ok(engine)
    }

    pub(crate) async fn cloud(
        name: String,
        address: &str,
        session: &Session,
        action: CloudAction,
    ) -> Result<CloudProbe> {
        // Never attach the Cloud credential to a manually configured host.
        let endpoint = engine_url(address)?;
        let token = session.token()?;
        let engine = Self::new(
            &endpoint,
            EnginePreference::Cloud {
                name,
                address: endpoint.to_string(),
            },
            None,
            format!("Bearer {token}"),
        );
        engine.client.wait_until_registered(Duration::from_secs(10)).await
            .map_err(|_| anyhow!("Cannot reach the Cloud Computer. Make sure it is running and that you can open it."))?;
        match engine.doctor().await {
            Ok(doctor) => return engine.verified_cloud_voice(doctor).await,
            Err(error) if remote_code(&error, "function_not_found") => {}
            Err(error) => return Err(error),
        }
        match provision_cloud_voice(&engine, action).await? {
            Provision::Missing => return Ok(CloudProbe::Missing),
            Provision::Unavailable => return Ok(CloudProbe::Unavailable),
            Provision::Installed => {}
        }
        let doctor = engine
            .doctor()
            .await
            .context("Voice Worker did not respond after installation")?;
        engine.verified_cloud_voice(doctor).await
    }

    async fn verified_cloud_voice(self, doctor: Doctor) -> Result<CloudProbe> {
        ensure!(
            doctor.stt.backend == "whisper_cpp"
                && !doctor.stt.model.is_empty()
                && (!doctor.stt.installed || doctor.stt.problem.is_none()),
            "Select a ready embedded Whisper model on this computer, then check again"
        );
        let catalog = self
            .catalog()
            .await
            .context("This engine needs a compatible Voice Worker")?;
        Ok(CloudProbe::Ready(Box::new(VerifiedVoice {
            engine: self,
            catalog,
            doctor,
        })))
    }

    #[cfg(windows)]
    pub(crate) async fn local(
        _: Paths,
        _: Option<&str>,
        _: watch::Sender<ProgressUpdate>,
    ) -> Result<Self> {
        bail!(
            "The pinned Voice Worker has no Windows release. Connect to another engine or use iii Cloud"
        )
    }

    #[cfg(unix)]
    pub(crate) async fn local(
        paths: Paths,
        model: Option<&str>,
        updates: watch::Sender<ProgressUpdate>,
    ) -> Result<Self> {
        ensure!(
            cfg!(any(
                target_os = "macos",
                all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    target_env = "gnu"
                )
            )),
            "Local installation requires macOS or Linux x86-64 with glibc"
        );
        if cfg!(target_arch = "x86_64") {
            #[cfg(target_arch = "x86_64")]
            ensure!(
                std::is_x86_feature_detected!("avx2")
                    && std::is_x86_feature_detected!("fma")
                    && std::is_x86_feature_detected!("f16c")
                    && std::is_x86_feature_detected!("bmi2")
                    && std::is_x86_feature_detected!("sse4.2"),
                "This CPU cannot run the packaged Whisper Worker. Connect to another engine"
            );
        }
        fs::create_dir_all(&paths.data)?;
        fs::set_permissions(&paths.data, fs::Permissions::from_mode(0o700))?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.data.join("runtime.lock"))?;
        lock.try_lock()
            .context("Soletrando is already running the local engine in another window")?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        let iii = install(&http, &paths, &III, "Downloading iii engine", &updates).await?;
        let voice = install(&http, &paths, &VOICE, "Downloading Voice Worker", &updates).await?;

        progress(&updates, "Starting iii and Voice", 0, 0);
        let config = paths.data.join("engine.yaml");
        let address = if config.exists() {
            let saved: Value = serde_json::from_slice(&fs::read(&config)?)?;
            let address = std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, read_port(&saved)?));
            ensure!(
                tokio::net::TcpStream::connect(address).await.is_err(),
                "The Soletrando engine port is already in use"
            );
            address
        } else {
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?
        };
        atomic_write(
            &config,
            &serde_json::to_vec(&json!({
                "workers": [{ "name": "iii-worker-manager", "config": { "host": "127.0.0.1", "port": address.port() } }]
            }))?,
        )?;
        let seed = paths.data.join("voice.yaml");
        atomic_write(
            &seed,
            &serde_json::to_vec(
                &json!({"stt": {"backend":"whisper_cpp", "whisper_cpp": {"command":"", "model": model.filter(|model| !model.is_empty()).unwrap_or("whisper-base"), "language":"auto"}} }),
            )?,
        )?;
        let mut engine = service(&iii, &paths.data, "iii.log")?
            .args(["--config", "engine.yaml", "--no-update-check"])
            .spawn()
            .context("Cannot start iii")?;
        for attempt in 0..60 {
            ensure!(
                engine.try_wait()?.is_none(),
                "iii exited during startup. See iii.log in the Soletrando data directory"
            );
            if tokio::net::TcpStream::connect(address).await.is_ok() {
                break;
            }
            ensure!(
                attempt != 59,
                "iii did not start. See iii.log in the Soletrando data directory"
            );
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let url = Url::parse(&format!("ws://{address}"))?;
        let worker = service(&voice, &paths.data, "voice.log")?
            .env("III_CONFIG_NAME", "voice")
            .args(["--url", url.as_str(), "--config", "voice.yaml"])
            .spawn()
            .context("Cannot start Voice")?;
        let mut client = Self::new(
            &url,
            EnginePreference::Local,
            Some(LocalServices {
                _voice: worker,
                _iii: engine,
                _lock: lock,
            }),
            String::new(),
        );
        for attempt in 0..30 {
            if client.doctor().await.is_ok() {
                progress(&updates, "Voice is ready", 1, 1);
                return Ok(client);
            }
            if let Some(services) = client._services.as_mut() {
                ensure!(
                    services._voice.try_wait()?.is_none(),
                    "Voice exited during startup. See voice.log in the Soletrando data directory"
                );
            }
            if attempt < 29 {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
        bail!("Voice did not respond. See voice.log in the Soletrando data directory")
    }

    async fn call<T: DeserializeOwned>(
        &self,
        id: &str,
        payload: Value,
        timeout_ms: u64,
    ) -> Result<T> {
        let request = CallRequest {
            timeout_ms: Some(timeout_ms),
            ..CallRequest::new(id, payload)
        };
        let response = self
            .client
            .call(request)
            .await
            .with_context(|| format!("{id} failed"))?;
        serde_json::from_value(response)
            .with_context(|| format!("{id} returned an unexpected response"))
    }

    pub(crate) async fn doctor(&self) -> Result<Doctor> {
        self.call("voice::doctor", json!({}), 2_000).await
    }

    pub(crate) async fn catalog(&self) -> Result<Catalog> {
        whisper_catalog(self).await
    }

    pub(crate) async fn detect(&self, audio: Audio) -> Result<String> {
        ensure!(
            (2.0..=10.0).contains(&audio.seconds()),
            "Record a sentence of at least two seconds"
        );
        ensure!(
            audio.has_voice_level(),
            "The recording is too quiet. Move closer to the microphone and try again"
        );
        let response: Detection = self
            .call(
                "voice::setup::detect_language",
                json!({"pcm16_base64": STANDARD.encode(audio.0)}),
                360_000,
            )
            .await?;
        Ok(response.language)
    }

    pub(crate) async fn prepare(
        &self,
        model: &str,
        language: &str,
        updates: watch::Sender<ProgressUpdate>,
    ) -> Result<Doctor> {
        prepare_model(self, model, language, self.is_local(), &updates).await
    }

    pub(crate) async fn transcribe(
        &self,
        audio: Audio,
        language: &str,
    ) -> Result<(String, Doctor)> {
        ensure!(
            audio.seconds() >= 0.35 && audio.has_voice_level(),
            "No speech was detected. Try a longer recording"
        );
        let active = self.doctor().await?;
        ensure!(
            active.stt.backend == "whisper_cpp" && active.stt.installed,
            "Select an installed Whisper model on the engine"
        );
        let response: Transcript = self
            .call(
                "voice::transcribe",
                json!({"audio_base64":STANDARD.encode(audio.wav()?), "language":language}),
                150_000,
            )
            .await?;
        ensure!(
            response.backend == "whisper_cpp" && response.model == active.stt.model,
            "The engine changed its speech configuration. Try again"
        );
        ensure!(
            !response.text.trim().is_empty(),
            "Voice did not recognize speech. Try again"
        );
        let doctor = self.doctor().await.unwrap_or(active);
        Ok((response.text, doctor))
    }
}

fn remote_code(error: &anyhow::Error, code: &str) -> bool {
    error
        .downcast_ref::<iii_sdk::Error>()
        .and_then(iii_sdk::Error::code)
        .is_some_and(|actual| code.eq_ignore_ascii_case(actual))
}

fn compose_unavailable(error: &anyhow::Error) -> bool {
    [
        "function_not_found",
        "FORBIDDEN",
        "UNAUTHORIZED",
        "NO_COMPOSE_FILE",
    ]
    .iter()
    .any(|code| remote_code(error, code))
}

#[derive(Debug, Eq, PartialEq)]
enum Provision {
    Missing,
    Unavailable,
    Installed,
}

trait VoiceRpc {
    fn invoke(
        &self,
        id: &str,
        payload: Value,
        timeout_ms: u64,
    ) -> impl std::future::Future<Output = Result<Value>> + Send;
}

impl VoiceRpc for Voice {
    async fn invoke(&self, id: &str, payload: Value, timeout_ms: u64) -> Result<Value> {
        self.call(id, payload, timeout_ms).await
    }
}

async fn whisper_catalog(rpc: &impl VoiceRpc) -> Result<Catalog> {
    let mut catalog: Catalog =
        serde_json::from_value(rpc.invoke("voice::models::list", json!({}), 8_000).await?)
            .context("Voice returned an invalid speech model catalog")?;
    catalog.models.retain(|model| model.kind == "whisper_ggml");
    Ok(catalog)
}

async fn speech_status(rpc: &impl VoiceRpc) -> Result<Doctor> {
    serde_json::from_value(rpc.invoke("voice::doctor", json!({}), 2_000).await?)
        .context("Voice returned an invalid speech status")
}

async fn prepare_model(
    rpc: &impl VoiceRpc,
    model: &str,
    language: &str,
    local: bool,
    updates: &watch::Sender<ProgressUpdate>,
) -> Result<Doctor> {
    let current = speech_status(rpc).await?;
    ensure!(
        current.stt.backend == "whisper_cpp",
        "Select the embedded Whisper backend on the engine first"
    );
    let catalog = whisper_catalog(rpc).await?;
    let candidate = catalog.models.iter().find(|entry| entry.id == model);
    let switching = current.stt.model != model;
    if !switching
        && current.stt.installed
        && candidate.is_none_or(|entry| entry.supports(language, &catalog.whisper_languages))
    {
        if let Some(problem) = &current.stt.problem {
            bail!("{problem}");
        }
        return Ok(current);
    }
    let candidate = candidate
        .filter(|entry| entry.supports(language, &catalog.whisper_languages))
        .context("This model is not available for the selected language")?;
    let config_id = if switching && local {
        // The local launcher supplies this identity to the worker.
        Some("voice".to_owned())
    } else if switching {
        let identity = rpc
            .invoke("voice::configuration-id", json!({}), 5_000)
            .await
            .map_err(|_| {
                anyhow!("This engine did not allow Soletrando to resolve the Voice configuration")
            })?;
        Some(
            identity["id"]
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .context("Voice did not identify its settings on this engine")?
                .to_owned(),
        )
    } else {
        None
    };
    if !candidate.installed || !switching {
        progress(updates, "Downloading model on the selected engine", 0, 0);
        let result = rpc
            .invoke("voice::models::download", json!({"id":model}), 1_200_000)
            .await
            .context("The engine must allow model downloads")?;
        let download: Download =
            serde_json::from_value(result).context("Voice returned an invalid download status")?;
        ensure!(
            download.id == model && download.installed,
            "The engine did not finish installing this model"
        );
    }
    if let Some(id) = config_id.as_deref() {
        progress(updates, "Activating the selected speech model", 0, 0);
        let fresh = speech_status(rpc).await?;
        ensure!(
            fresh.stt.backend == "whisper_cpp"
                && (fresh.stt.model == current.stt.model || fresh.stt.model == model),
            "The engine changed its active model. Reconnect and try again"
        );
        if fresh.stt.model != model {
            set_whisper_model(rpc, id, model).await?;
        }
    }
    progress(updates, "Checking the active model", 0, 0);
    for _ in 0..25 {
        let status = speech_status(rpc).await?;
        if status.stt.backend == "whisper_cpp" && status.stt.model == model && status.stt.installed
        {
            if let Some(problem) = &status.stt.problem {
                bail!("{problem}");
            }
            progress(updates, "Model ready", 1, 1);
            return Ok(status);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    bail!("Voice did not activate the selected model. Check the engine settings")
}

async fn set_whisper_model(rpc: &impl VoiceRpc, id: &str, model: &str) -> Result<()> {
    let mut response = rpc
        .invoke("configuration::get", json!({"id":id, "raw":true}), 8_000)
        .await
        .map_err(|_| anyhow!("The engine did not allow Soletrando to read the Voice settings"))?;
    // Keep unresolved references and all other settings from the same entry.
    let mut value = response
        .get_mut("value")
        .map(Value::take)
        .context("Voice did not return its settings")?;
    let stt = value
        .get_mut("stt")
        .and_then(Value::as_object_mut)
        .context("Voice did not return its speech settings")?;
    let whisper = stt.entry("whisper_cpp").or_insert_with(|| json!({}));
    let whisper = whisper
        .as_object_mut()
        .context("Voice did not return its Whisper settings")?;
    whisper.insert("model".into(), json!(model));
    rpc.invoke("configuration::set", json!({"id":id,"value":value}), 8_000)
        .await
        .map_err(|_| {
            anyhow!("The engine did not allow Soletrando to save the selected Voice model")
        })?;
    Ok(())
}

async fn install_target(rpc: &impl VoiceRpc) -> Result<Option<String>> {
    let result = async {
        let registry = rpc
            .invoke(
                "engine::functions::list",
                json!({"prefix":"compose::add"}),
                10_000,
            )
            .await?;
        if !has_compose_add(&registry) {
            return Ok(None);
        }
        let status = rpc.invoke("compose::status", json!({}), 10_000).await?;
        Ok(voice_install_target(&status).map(str::to_owned))
    }
    .await;
    match result {
        Err(error) if compose_unavailable(&error) => Ok(None),
        other => other,
    }
}

async fn provision_cloud_voice(rpc: &impl VoiceRpc, action: CloudAction) -> Result<Provision> {
    let Some(file) = install_target(rpc).await? else {
        return Ok(Provision::Unavailable);
    };
    if action == CloudAction::Check {
        return Ok(Provision::Missing);
    }
    let operation = uuid::Uuid::new_v4().to_string();
    let accepted = match rpc
        .invoke(
            "compose::add",
            voice_install_request(&file, &operation),
            30_000,
        )
        .await
    {
        Ok(value) => value,
        Err(error) if compose_unavailable(&error) => return Ok(Provision::Unavailable),
        Err(error) => return Err(error),
    };
    ensure!(
        accepted["operation_id"] == operation && accepted["status"] == "accepted",
        "Could not confirm the installation. Check the computer before trying again"
    );
    tokio::time::timeout(Duration::from_secs(600), async {
        loop {
            let update = rpc
                .invoke(
                    "compose::operation",
                    json!({"operation_id":operation}),
                    10_000,
                )
                .await?;
            match update["status"].as_str() {
                Some("succeeded") => return Ok(Provision::Installed),
                Some("failed" | "cancelled") => {
                    bail!("The computer did not finish installing Voice Worker")
                }
                Some("running") => tokio::time::sleep(Duration::from_secs(2)).await,
                _ => bail!(
                    "Could not check installation progress. Check the computer before trying again"
                ),
            }
        }
    })
    .await
    .context(
        "Installation is taking longer than expected. Check the computer before trying again",
    )?
}

fn has_compose_add(registry: &Value) -> bool {
    registry["functions"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|item| item["function_id"] == "compose::add")
    })
}

fn voice_install_target(status: &Value) -> Option<&str> {
    let file = status["file"]
        .as_str()
        .filter(|file| !file.trim().is_empty())?;
    let containers = status["containers"].as_array()?;
    // A stopped worker may not publish voice::doctor. Leave its config intact.
    containers
        .iter()
        .all(|item| {
            item["container"]
                .as_str()
                .is_some_and(|name| name != "voice")
                && item["worker"] != "voice"
        })
        .then_some(file)
}

fn voice_install_request(file: &str, operation: &str) -> Value {
    json!({
        "file":file,
        "operation_id":operation,
        "workers":[{"worker":"voice","config_override":{"stt":{
            "backend":"whisper_cpp",
            "whisper_cpp":{"device":"cpu"}
        }}}]
    })
}

impl Drop for Voice {
    fn drop(&mut self) {
        let client = self.client.clone();
        self.runtime
            .spawn(async move { client.shutdown_async().await });
    }
}

#[cfg(unix)]
fn read_port(config: &Value) -> Result<u16> {
    config["workers"][0]["config"]["port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)
        .context("Missing or invalid saved engine port")
}

pub(crate) fn endpoint(address: &str, port: &str) -> Result<Url> {
    let address = address.trim();
    ensure!(!address.is_empty(), "Enter the engine address");
    let port = port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .context("Enter a port number from 1 to 65535")?;
    let input = if address.contains("://") {
        address.to_owned()
    } else if address.parse::<Ipv6Addr>().is_ok() {
        format!("ws://[{address}]")
    } else {
        format!("ws://{address}")
    };
    let mut url = Url::parse(&input).context("Enter the IP address or hostname of the engine")?;
    let scheme = match url.scheme() {
        "https" | "wss" => "wss",
        "http" | "ws" => "ws",
        _ => bail!("Use a WebSocket engine address"),
    };
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "The engine address cannot contain credentials, a query, or a fragment"
    );
    ensure!(url.has_host(), "Enter the engine address");
    ensure!(url.port().is_none(), "Enter the port in the Port field");
    url.set_scheme(scheme)
        .map_err(|_| anyhow!("Cannot parse the engine scheme"))?;
    url.set_port(Some(port))
        .map_err(|_| anyhow!("Cannot set the engine port"))?;
    Ok(url)
}

pub(crate) fn saved_endpoint_fields(address: &str) -> Result<(String, u16)> {
    let mut url = Url::parse(address).context("Invalid saved engine address")?;
    let port = url
        .port_or_known_default()
        .context("The saved engine address has no port")?;
    url.set_port(None)
        .map_err(|_| anyhow!("Invalid saved engine address"))?;
    let host = url
        .host_str()
        .context("The saved engine address has no host")?;
    let address = if url.scheme() == "ws" && url.path() == "/" {
        host.to_owned()
    } else {
        url.to_string()
    };
    Ok((address, port))
}

#[cfg(unix)]
fn service(binary: &Path, directory: &Path, log: &str) -> Result<Command> {
    let mut command = crate::process::managed(binary);
    let log = File::create(directory.join(log))?;
    command
        .current_dir(directory)
        .env_remove("III_TOKEN")
        .env_remove("III_NAMESPACE")
        .env_remove("III_PROJECT_DIR")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    Ok(command)
}

#[cfg(unix)]
async fn install(
    http: &reqwest::Client,
    paths: &Paths,
    package: &Package,
    label: &'static str,
    updates: &watch::Sender<ProgressUpdate>,
) -> Result<PathBuf> {
    let target = paths
        .data
        .join("bin")
        .join(package.directory)
        .join(package.name);
    if target.is_file() {
        return Ok(target);
    }
    let mut response = http
        .get(package.url)
        .send()
        .await?
        .error_for_status()
        .with_context(|| format!("Cannot download {}", package.name))?;
    let total = response.content_length().unwrap_or(0);
    ensure!(total <= BINARY_LIMIT, "The release archive is too large");
    let mut bytes = Vec::new();
    let mut hasher = Sha256::new();
    progress(updates, label, 0, total);
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() as u64 + chunk.len() as u64 <= BINARY_LIMIT,
            "The release archive is too large"
        );
        hasher.update(&chunk);
        bytes.extend_from_slice(&chunk);
        progress(updates, label, bytes.len() as u64, total);
    }
    ensure!(
        format!("{:x}", hasher.finalize()) == package.sha256,
        "The {} archive failed checksum verification",
        package.name
    );
    let name = package.name;
    let output = target.clone();
    tokio::task::spawn_blocking(move || unpack_binary(&bytes, name, &output)).await??;
    Ok(target)
}

#[cfg(unix)]
fn unpack_binary(bytes: &[u8], name: &str, binary: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(bytes));
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.path()?.file_name().and_then(|file| file.to_str()) != Some(name) {
            continue;
        }
        ensure!(
            entry.header().entry_type().is_file() && entry.size() <= BINARY_LIMIT,
            "Invalid binary in the release archive"
        );
        let parent = binary.parent().context("Missing binary directory")?;
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        std::io::copy(&mut entry.take(BINARY_LIMIT + 1), &mut file)?;
        file.flush()?;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
        file.as_file().sync_all()?;
        file.persist(binary)?;
        return Ok(());
    }
    bail!("The release does not contain the {name} binary")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeCompose {
        can_add: bool,
        voice_exists: bool,
        final_status: &'static str,
        calls: std::sync::Mutex<Vec<String>>,
        operation: std::sync::Mutex<Option<String>>,
    }

    impl FakeCompose {
        fn new(can_add: bool, voice_exists: bool, final_status: &'static str) -> Self {
            Self {
                can_add,
                voice_exists,
                final_status,
                calls: std::sync::Mutex::default(),
                operation: std::sync::Mutex::default(),
            }
        }
    }

    impl VoiceRpc for FakeCompose {
        async fn invoke(&self, id: &str, payload: Value, _timeout_ms: u64) -> Result<Value> {
            self.calls.lock().unwrap().push(id.into());
            Ok(match id {
                "engine::functions::list" => {
                    assert_eq!(payload["prefix"], "compose::add");
                    if self.can_add {
                        json!({"functions":[{"function_id":"compose::add"}]})
                    } else {
                        json!({"functions":[]})
                    }
                }
                "compose::status" => {
                    let containers = if self.voice_exists {
                        json!([{"container":"voice","state":"stopped"}])
                    } else {
                        json!([{"container":"state","state":"ready"}])
                    };
                    json!({"file":"/workspace/worker-compose.yaml","containers":containers})
                }
                "compose::add" => {
                    assert_eq!(payload["file"], "/workspace/worker-compose.yaml");
                    assert_eq!(payload["workers"].as_array().unwrap().len(), 1);
                    let spec = &payload["workers"][0];
                    assert_eq!(spec["worker"], "voice");
                    assert_eq!(
                        spec["config_override"]["stt"],
                        json!({
                            "backend":"whisper_cpp","whisper_cpp":{"device":"cpu"}
                        })
                    );
                    let operation = payload["operation_id"].as_str().unwrap();
                    uuid::Uuid::parse_str(operation)?;
                    *self.operation.lock().unwrap() = Some(operation.into());
                    json!({"operation_id":operation,"status":"accepted"})
                }
                "compose::operation" => {
                    assert_eq!(
                        payload["operation_id"].as_str(),
                        self.operation.lock().unwrap().as_deref()
                    );
                    json!({"status":self.final_status})
                }
                _ => bail!("unexpected Compose function: {id}"),
            })
        }
    }

    #[tokio::test]
    async fn checking_voice_never_adds_a_worker() -> Result<()> {
        let rpc = FakeCompose::new(true, false, "succeeded");
        assert_eq!(
            provision_cloud_voice(&rpc, CloudAction::Check).await?,
            Provision::Missing
        );
        assert_eq!(
            *rpc.calls.lock().unwrap(),
            ["engine::functions::list", "compose::status"]
        );
        Ok(())
    }

    #[tokio::test]
    async fn installing_voice_waits_for_the_requested_operation() -> Result<()> {
        let rpc = FakeCompose::new(true, false, "succeeded");
        assert_eq!(
            provision_cloud_voice(&rpc, CloudAction::Install).await?,
            Provision::Installed
        );
        assert_eq!(
            *rpc.calls.lock().unwrap(),
            [
                "engine::functions::list",
                "compose::status",
                "compose::add",
                "compose::operation"
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn existing_voice_and_missing_permissions_stop_installation() -> Result<()> {
        for rpc in [
            FakeCompose::new(true, true, "succeeded"),
            FakeCompose::new(false, false, "succeeded"),
        ] {
            assert_eq!(
                provision_cloud_voice(&rpc, CloudAction::Install).await?,
                Provision::Unavailable
            );
            assert!(
                !rpc.calls
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|call| call == "compose::add")
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn an_accepted_but_failed_install_is_not_reported_as_installed() {
        let rpc = FakeCompose::new(true, false, "failed");
        assert!(
            provision_cloud_voice(&rpc, CloudAction::Install)
                .await
                .is_err()
        );
    }

    #[test]
    fn engine_address_and_port_accept_direct_connections() {
        assert_eq!(
            endpoint("192.168.1.3", "49134").unwrap().as_str(),
            "ws://192.168.1.3:49134/"
        );
        assert_eq!(
            endpoint("fd7a:115c:a1e0::1", "49134").unwrap().as_str(),
            "ws://[fd7a:115c:a1e0::1]:49134/"
        );
        assert_eq!(
            endpoint("zora", "49134").unwrap().as_str(),
            "ws://zora:49134/"
        );
    }

    #[test]
    fn engine_address_rejects_credentials_and_invalid_ports() {
        assert!(endpoint("wss://user:secret@engine.example", "443").is_err());
        assert!(endpoint("", "49134").is_err());
        assert!(endpoint("zora:49134", "49134").is_err());
        for port in ["", "0", "65536", "abc"] {
            assert!(endpoint("zora", port).is_err());
        }
    }

    #[test]
    fn saved_addresses_restore_both_fields_and_keep_tls_routes() {
        for address in [
            "ws://192.168.1.3:49134/",
            "wss://engine.example/ws",
            "ws://[::1]:49134/",
        ] {
            let (host, port) = saved_endpoint_fields(address).unwrap();
            assert_eq!(
                endpoint(&host, &port.to_string()).unwrap().as_str(),
                address
            );
        }
    }

    fn model(id: &str, languages: &[&str], installed: bool) -> Model {
        Model {
            id: id.into(),
            name: id.into(),
            size_bytes: 100,
            installed,
            kind: "whisper_ggml".into(),
            languages: languages.iter().map(|code| (*code).into()).collect(),
        }
    }

    #[test]
    fn recommendations_use_engine_languages_and_favor_light_models() {
        let catalog = Catalog {
            models: vec![
                model("whisper-tiny", &["multilingual"], true),
                model("whisper-medium", &["multilingual"], false),
                model("whisper-base", &["multilingual"], false),
                model("english-only", &["en"], true),
            ],
            whisper_languages: vec!["en".into(), "pt".into()],
        };
        let ids = |language| {
            catalog
                .recommendations(language)
                .into_iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("pt"), ["whisper-base", "whisper-tiny"]);
        assert_eq!(
            ids("en-US"),
            ["whisper-base", "whisper-tiny", "english-only"]
        );
        assert!(ids("da").is_empty());
    }

    struct ModelEngine {
        calls: std::sync::Mutex<Vec<String>>,
        config: std::sync::Mutex<Value>,
        downloaded: std::sync::atomic::AtomicBool,
        deny_write: bool,
    }

    impl ModelEngine {
        fn new(deny_write: bool) -> Self {
            Self {
                calls: std::sync::Mutex::default(),
                config: std::sync::Mutex::new(json!({
                    "stt":{"backend":"whisper_cpp", "whisper_cpp":{"model":"whisper-tiny", "device":"cpu"}},
                    "models_dir":"${MODELS_DIR}"
                })),
                downloaded: std::sync::atomic::AtomicBool::new(false),
                deny_write,
            }
        }
    }

    impl VoiceRpc for ModelEngine {
        async fn invoke(&self, function: &str, payload: Value, _: u64) -> Result<Value> {
            use std::sync::atomic::Ordering::Relaxed;

            self.calls.lock().unwrap().push(function.to_owned());
            let mut config = self.config.lock().unwrap();
            let downloaded = self.downloaded.load(Relaxed);
            let reply = match function {
                "voice::doctor" => json!({"stt":{"backend":"whisper_cpp", "installed":true,
                    "model":config["stt"]["whisper_cpp"]["model"]}}),
                "voice::models::list" => json!({"whisper_languages":["pt", "en"], "models":[
                    {"id":"whisper-base", "name":"Whisper Base", "size_bytes":148_000_000,
                     "kind":"whisper_ggml", "languages":["multilingual"], "installed":downloaded},
                    {"id":"whisper-tiny", "name":"Whisper Tiny", "size_bytes":78_000_000,
                     "kind":"whisper_ggml", "languages":["multilingual"], "installed":true}
                ]}),
                "voice::configuration-id" => json!({"id":"project-voice"}),
                "voice::models::download" => {
                    assert_eq!(payload, json!({"id":"whisper-base"}));
                    self.downloaded.store(true, Relaxed);
                    json!({"id":"whisper-base","installed":true})
                }
                "configuration::get" => {
                    assert_eq!(payload, json!({"id":"project-voice","raw":true}));
                    json!({"value":*config})
                }
                "configuration::set" => {
                    ensure!(!self.deny_write, "forbidden");
                    assert!(downloaded);
                    assert_eq!(payload["id"], "project-voice");
                    assert_eq!(payload["value"]["models_dir"], "${MODELS_DIR}");
                    assert_eq!(payload["value"]["stt"]["whisper_cpp"]["device"], "cpu");
                    *config = payload["value"].clone();
                    json!({})
                }
                _ => bail!("unexpected Voice call {function}"),
            };
            Ok(reply)
        }
    }

    #[tokio::test]
    async fn switching_remote_model_preserves_unrelated_settings() -> Result<()> {
        let rpc = ModelEngine::new(false);
        let (progress, _) = watch::channel(ProgressUpdate::default());
        let doctor = prepare_model(&rpc, "whisper-base", "pt", false, &progress).await?;
        assert_eq!(doctor.stt.model, "whisper-base");
        assert!(doctor.stt.installed);
        Ok(())
    }

    #[tokio::test]
    async fn keeping_ready_model_requires_no_writes() -> Result<()> {
        let rpc = ModelEngine::new(true);
        let (progress, _) = watch::channel(ProgressUpdate::default());
        prepare_model(&rpc, "whisper-tiny", "pt", false, &progress).await?;
        assert_eq!(
            *rpc.calls.lock().unwrap(),
            ["voice::doctor", "voice::models::list"]
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_denied_switch_does_not_claim_the_model_is_active() -> Result<()> {
        let rpc = ModelEngine::new(true);
        let (progress, _) = watch::channel(ProgressUpdate::default());
        assert!(
            prepare_model(&rpc, "whisper-base", "pt", false, &progress)
                .await
                .is_err()
        );
        assert_eq!(speech_status(&rpc).await?.stt.model, "whisper-tiny");
        Ok(())
    }

    #[tokio::test]
    #[cfg(unix)]
    #[ignore = "downloads the release binaries and model; set SOLETRANDO_TEST_WAV to a 16 kHz mono PCM16 speech fixture"]
    async fn published_voice_installs_and_transcribes_through_iii() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let paths = Paths::isolated(directory.path());
        let wav = std::env::var_os("SOLETRANDO_TEST_WAV").context("Set SOLETRANDO_TEST_WAV")?;
        let mut audio = hound::WavReader::open(wav)?;
        assert_eq!(
            (
                audio.spec().sample_rate,
                audio.spec().channels,
                audio.spec().bits_per_sample
            ),
            (16_000, 1, 16)
        );
        let samples: Vec<_> = audio
            .samples::<i16>()
            .take(144_000)
            .collect::<std::result::Result<_, _>>()?;
        let bytes: Vec<_> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
        let (sender, _) = watch::channel(ProgressUpdate::default());
        let voice = Voice::local(paths.clone(), None, sender.clone()).await?;
        assert!(
            voice
                .catalog()
                .await?
                .models
                .iter()
                .any(|model| model.id == "whisper-tiny")
        );
        let before = voice.doctor().await?;
        let detected = voice.detect(Audio(bytes.clone())).await?;
        let catalog = voice.catalog().await?;
        // Speech detection is probabilistic. The onboarding lets the user correct the result.
        assert!(catalog.whisper_languages.contains(&detected));
        assert_eq!(voice.doctor().await?.stt.model, before.stt.model);
        assert!(
            catalog
                .models
                .iter()
                .any(|model| model.id == "whisper-tiny" && model.installed)
        );
        let config: Value = serde_json::from_slice(&fs::read(paths.data.join("engine.yaml"))?)?;
        let port = read_port(&config)?;
        let remote = Voice::remote(endpoint("127.0.0.1", &port.to_string())?).await?;
        remote.prepare("whisper-tiny", "pt", sender).await?;
        let (text, _) = voice.transcribe(Audio(bytes.clone()), "pt").await?;
        assert!(!text.is_empty());
        let (remote_text, remote_status) = remote.transcribe(Audio(bytes), "pt").await?;
        assert!(!remote_text.is_empty());
        assert_eq!(remote_status.stt.model, "whisper-tiny");
        eprintln!(
            "Local and remote dictation succeeded with the published binaries; compute device: {:?}",
            remote_status.stt.whisper_device
        );
        Ok(())
    }
}
