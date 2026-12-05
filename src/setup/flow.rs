use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use gpui::{ClipboardItem, Context, Window};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::{Page, SettingsSection, Setup};
use crate::audio::{self, Capture, Microphone};
use crate::cloud::Session;
use crate::engine::{
    Catalog, CloudAction, CloudProbe, Doctor, ProgressUpdate, Voice, endpoint,
    saved_endpoint_fields,
};
use crate::settings::{EnginePreference, Preferences, ShortcutMode, default_recording_limit};
use crate::shortcut::{self, ShortcutEvent};
use crate::ui::FloatingIndicator;

type Updates = watch::Sender<ProgressUpdate>;

pub(super) enum ConnectionPurpose {
    Onboard,
    CloudOnboard,
    Restore,
    Change,
}

pub(super) enum Outcome {
    Connected(
        Arc<Voice>,
        Catalog,
        Doctor,
        Vec<Microphone>,
        ConnectionPurpose,
    ),
    LocalEngineStopped(anyhow::Error),
    Microphones(Vec<Microphone>),
    MicrophoneTested,
    Language(String, Option<Catalog>, Option<Doctor>),
    ModelReady(Doctor, Option<Catalog>),
    Dictated(String, Doctor, Option<Result<()>>),
    Cloud(super::cloud_flow::CloudEvent),
}

struct Job(JoinHandle<Result<Outcome>>);

impl Drop for Job {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Setup {
    pub(super) fn run<F, Work>(
        &mut self,
        label: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
        work: Work,
    ) where
        F: Future<Output = Result<Outcome>> + Send + 'static,
        Work: FnOnce(Updates) -> F + Send + 'static,
    {
        if self.job.is_some() {
            return;
        }
        self.error = None;
        let progress = ProgressUpdate {
            label,
            completed: 0,
            total: 0,
        };
        let (send, mut receive) = watch::channel(progress);
        self.progress = Some(progress);
        let mut job = Job(self.runtime.spawn(async move { work(send).await }));
        self.job = Some(cx.spawn_in(window, async move |view, cx| {
            let mut progress_open = true;
            loop {
                tokio::select! {
                    biased;
                    result = &mut job.0 => {
                        let result = result.context("The background task stopped").and_then(|result| result);
                        let _ = view.update_in(cx, |this, window, cx| this.completed(result, window, cx));
                        break;
                    }
                    progress = receive.changed(), if progress_open => {
                        progress_open = progress.is_ok();
                        if progress_open {
                            let update = *receive.borrow_and_update();
                            if view.update_in(cx, |this, _, cx| { this.progress = Some(update); cx.notify(); }).is_err() { break; }
                        }
                    }
                }
            }
        }));
        cx.notify();
    }

    fn completed(&mut self, result: Result<Outcome>, window: &mut Window, cx: &mut Context<Self>) {
        self.job = None;
        self.progress = None;
        let was_connecting = std::mem::take(&mut self.connecting);
        let was_dictating = std::mem::take(&mut self.dictating);
        match result {
            Ok(Outcome::Connected(engine, catalog, doctor, microphones, purpose)) => {
                let local = engine.is_local();
                let needs_model = !doctor.stt.installed;
                let model = doctor.stt.model.clone();
                if matches!(purpose, ConnectionPurpose::Change)
                    && let Err(error) = self.save_preferences(|saved| {
                        saved.engine = engine.preference();
                        saved.model.clone_from(&model);
                    })
                {
                    if matches!(self.page, Page::Cloud) {
                        self.cloud_failed(error, window, cx);
                    } else {
                        self.error = Some(format!("{error:#}"));
                    }
                    cx.notify();
                    return;
                }
                self.model = model;
                self.model_choice = None;
                self.engine = Some(engine.clone());
                self.watch_engine(engine, window, cx);
                self.catalog = Some(catalog);
                self.doctor = Some(doctor);
                self.microphones = microphones;
                match purpose {
                    ConnectionPurpose::Onboard if !local => self.open(Page::Confirm, window, cx),
                    ConnectionPurpose::Onboard | ConnectionPurpose::CloudOnboard => {
                        self.open(Page::Microphone, window, cx);
                    }
                    ConnectionPurpose::Change => {
                        if needs_model {
                            self.settings_section = SettingsSection::Transcription;
                        }
                        self.open(Page::Settings, window, cx);
                    }
                    ConnectionPurpose::Restore => {}
                }
            }
            Ok(Outcome::Cloud(event)) => self.cloud_completed(event, window, cx),
            Ok(Outcome::LocalEngineStopped(error)) => {
                self.engine_watch = None;
                self.engine = None;
                self.catalog = None;
                self.doctor = None;
                self.connection_error = Some(format!("The local engine stopped. {error:#}"));
            }
            Ok(Outcome::Microphones(devices)) => self.microphones = devices,
            Ok(Outcome::MicrophoneTested) => self.microphone_tested = true,
            Ok(Outcome::Language(language, catalog, doctor)) => {
                self.detected = Some(language);
                if let Some(catalog) = catalog {
                    self.catalog = Some(catalog);
                }
                if let Some(doctor) = doctor {
                    self.doctor = Some(doctor);
                }
            }
            Ok(Outcome::ModelReady(doctor, catalog)) => {
                self.model.clone_from(&doctor.stt.model);
                self.model_choice = None;
                self.doctor = Some(doctor);
                if let Some(catalog) = catalog {
                    self.catalog = Some(catalog);
                }
                if matches!(self.page, Page::Settings) {
                    let model = self.model.clone();
                    if let Err(error) = self.save_preferences(|saved| saved.model = model) {
                        self.error = Some(format!("{error:#}"));
                    }
                } else {
                    self.transcript.clear();
                    self.open(Page::Dictation, window, cx);
                }
            }
            Ok(Outcome::Dictated(text, doctor, insertion)) => {
                if insertion.is_some()
                    && matches!(self.page, Page::Settings)
                    && self
                        .preferences
                        .as_ref()
                        .is_some_and(|saved| saved.history_enabled)
                {
                    self.history.insert(0, text.clone());
                    self.history.truncate(200);
                    if let Err(error) = self.paths.save_history(&self.history) {
                        self.error = Some(format!("{error:#}"));
                    }
                }
                self.transcript = text;
                self.doctor = Some(doctor);
                if let Some(Err(error)) = insertion {
                    eprintln!("Dictation text insertion failed. {error:#}");
                    self.error = Some(format!("Cannot insert text. {error}"));
                }
            }
            Err(error) => {
                if was_dictating && !self.engine_online() {
                    self.show_engine_offline(window, cx);
                } else if was_connecting && matches!(self.page, Page::Settings) {
                    self.connection_error = Some(format!("{error:#}"));
                } else if matches!(self.page, Page::Cloud) {
                    self.cloud_failed(error, window, cx);
                } else {
                    self.error = Some(format!("{error:#}"));
                }
            }
        }
        self.update_tray(cx);
        cx.notify();
    }

    pub(super) fn engine_online(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.is_connected())
    }

    fn watch_engine(&mut self, engine: Arc<Voice>, window: &Window, cx: &mut Context<Self>) {
        let timer = cx.background_executor().clone();
        let mut online = engine.is_connected();
        self.engine_watch = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                // Read the SDK's existing connection state without a health RPC.
                timer.timer(Duration::from_millis(750)).await;
                let connected = engine.is_connected();
                if connected == online {
                    continue;
                }
                online = connected;
                if view
                    .update_in(cx, |this, window, cx| {
                        if !online && this.dictating {
                            this.capture = None;
                            this.capture_task = None;
                            this.job = None;
                            this.progress = None;
                            this.dictating = false;
                            this.show_engine_offline(window, cx);
                        }
                        this.update_tray(cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn update_tray(&self, cx: &gpui::App) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use crate::tray::{self, Status};
            let status = if self.preferences.is_some() && !self.engine_online() {
                Status::EngineOffline
            } else if self.capture.as_ref().is_some_and(Capture::is_active) {
                Status::Listening
            } else {
                Status::Ready
            };
            tray::set_status(status, cx);
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = cx;
    }

    fn show_engine_offline(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.error = Some("Engine offline. Check the engine connection.".into());
        self.show_overlay(FloatingIndicator::EngineOffline, window, cx);
        if self.overlay_is_visible() {
            self.dismiss_overlay_soon(window, cx);
        }
        cx.notify();
    }

    pub(super) fn restore_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() || self.capture.is_some() {
            return;
        }
        let Some(saved) = self.preferences.clone() else {
            return;
        };
        self.connection_error = None;
        if let Some(engine) = self
            .engine
            .as_ref()
            .filter(|engine| engine.is_local())
            .cloned()
        {
            self.connecting = true;
            self.run("Checking local engine", window, cx, move |_| async move {
                Ok(match connected(engine, ConnectionPurpose::Restore).await {
                    Ok(outcome) => outcome,
                    Err(error) => Outcome::LocalEngineStopped(error),
                })
            });
            return;
        }
        match saved.engine {
            EnginePreference::Local => {
                self.start_local(Some(saved.model), ConnectionPurpose::Restore, window, cx);
            }
            EnginePreference::Remote { address } => {
                match saved_endpoint_fields(&address)
                    .and_then(|(host, port)| endpoint(&host, &port.to_string()))
                {
                    Ok(url) => self.start_remote(url, ConnectionPurpose::Restore, window, cx),
                    Err(error) => {
                        self.connection_error = Some(format!("{error:#}"));
                        self.update_tray(cx);
                        cx.notify();
                    }
                }
            }
            EnginePreference::Cloud { address, name } => {
                let file = self.paths.cloud_session();
                self.connecting = true;
                self.run("Checking iii Cloud engine", window, cx, move |_| async move {
                    let session = Session::load(&file)
                        .await?
                        .context("Open Change engine → iii Cloud to sign in again")?;
                    let result = Voice::cloud(name, &address, &session, CloudAction::Check).await?;
                    let CloudProbe::Ready(ready) = result else {
                        anyhow::bail!("Voice Worker is not ready on this computer. Open Change engine → iii Cloud to check it");
                    };
                    Ok(cloud_connected(*ready, ConnectionPurpose::Restore).await)
                });
            }
        }
    }

    pub(super) fn connect_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let purpose = if self.preferences.is_some() {
            ConnectionPurpose::Change
        } else {
            ConnectionPurpose::Onboard
        };
        self.start_local(None, purpose, window, cx);
    }

    fn start_local(
        &mut self,
        model: Option<String>,
        purpose: ConnectionPurpose,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || self.capture.is_some() {
            return;
        }
        let paths = self.paths.clone();
        self.connection_error = None;
        self.connecting = true;
        self.run(
            "Preparing local installation",
            window,
            cx,
            move |updates| async move {
                connected(
                    Arc::new(Voice::local(paths, model.as_deref(), updates).await?),
                    purpose,
                )
                .await
            },
        );
    }

    pub(super) fn connect_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Remote(form) = &self.page else {
            return;
        };
        let purpose = if self.preferences.is_some() {
            ConnectionPurpose::Change
        } else {
            ConnectionPurpose::Onboard
        };
        let url = match endpoint(&form.address.read(cx).value(), &form.port.read(cx).value()) {
            Ok(url) => url,
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                cx.notify();
                return;
            }
        };
        self.start_remote(url, purpose, window, cx);
    }

    fn start_remote(
        &mut self,
        url: url::Url,
        purpose: ConnectionPurpose,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || self.capture.is_some() {
            return;
        }
        self.connection_error = None;
        self.connecting = true;
        self.run("Connecting to engine", window, cx, move |_| async move {
            connected(Arc::new(Voice::remote(url).await?), purpose).await
        });
    }

    pub(super) fn refresh_microphones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run("Finding microphones", window, cx, |_| async {
            Ok(Outcome::Microphones(audio::microphones().await?))
        });
    }

    pub(super) fn change_microphone(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.capture.is_some() || self.job.is_some() {
            return;
        }
        match self.save_preferences(|saved| saved.microphone.clone_from(&id)) {
            Ok(()) => {
                self.microphone = id;
                self.microphone_tested = false;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
        cx.notify();
    }

    pub(super) fn save_speech_language(&mut self, language: String, cx: &mut Context<Self>) {
        if self.capture.is_some() || self.job.is_some() {
            return;
        }
        let language = language.trim().to_ascii_lowercase();
        if language != "auto"
            && !self
                .catalog
                .as_ref()
                .is_some_and(|catalog| catalog.whisper_languages.contains(&language))
        {
            self.error =
                Some("Enter a language code supported by Whisper, such as en, pt, or es.".into());
        } else {
            match self.save_preferences(|saved| saved.language.clone_from(&language)) {
                Ok(()) => {
                    self.language = language;
                    self.model_choice = None;
                    self.error = None;
                }
                Err(error) => self.error = Some(format!("{error:#}")),
            }
        }
        cx.notify();
    }

    pub(super) fn use_language(
        &mut self,
        language: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = language.trim().to_ascii_lowercase();
        if !self
            .catalog
            .as_ref()
            .is_some_and(|catalog| catalog.whisper_languages.contains(&language))
        {
            self.error =
                Some("Enter a language code supported by Whisper, such as en, pt, or es.".into());
            cx.notify();
            return;
        }
        self.language = language;
        self.model_choice = None;
        self.open(Page::Model, window, cx);
    }

    pub(super) fn prepare_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(engine), Some(model)) = (self.engine.clone(), self.model_choice.clone()) else {
            return;
        };
        let language = self.language.clone();
        self.run(
            "Preparing speech model",
            window,
            cx,
            move |updates| async move {
                let doctor = engine.prepare(&model, &language, updates).await?;
                Ok(Outcome::ModelReady(doctor, engine.catalog().await.ok()))
            },
        );
    }

    pub(super) fn toggle_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.record(false, window, cx);
    }

    fn record(&mut self, insert_text: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        let dictating = insert_text
            || matches!(self.page, Page::Dictation)
            || matches!(self.page, Page::Settings)
                && self.settings_section == SettingsSection::Shortcut;
        if dictating && self.capture.is_none() && !self.engine_online() {
            self.update_tray(cx);
            self.show_engine_offline(window, cx);
            return;
        }
        if let Some(capture) = self.capture.take() {
            self.finish_capture(capture, self.capture_global, window, cx);
            return;
        }
        let limit = match self.page {
            Page::Microphone => 3,
            Page::Settings
                if self.settings_section == SettingsSection::Microphone && !insert_text =>
            {
                3
            }
            Page::Language => 6,
            Page::Dictation => default_recording_limit(),
            Page::Settings if self.engine.is_some() => self
                .preferences
                .as_ref()
                .map_or_else(default_recording_limit, |saved| {
                    saved.recording_limit.clamp(15, 120)
                }),
            _ => return,
        };
        self.error = None;
        if matches!(self.page, Page::Language) {
            self.detected = None;
            self.show_language_field = false;
        }
        self.copied = false;
        self.overlay_timer = None;
        self.close_overlay(cx);
        self.capture_global = insert_text;
        self.meter.fill(0);
        let capture = match Capture::start(&self.runtime, self.microphone.as_deref(), limit) {
            Ok(capture) => capture,
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                cx.notify();
                return;
            }
        };
        self.capture = Some(capture);
        self.dictating = dictating;
        self.update_tray(cx);
        if dictating {
            self.show_overlay(
                FloatingIndicator::Listening {
                    history: Default::default(),
                },
                window,
                cx,
            );
        }

        let meter_interval = Duration::from_millis(90);
        let capture_interval = if dictating {
            Duration::from_millis(33)
        } else {
            meter_interval
        };
        let timer = cx.background_executor().clone();
        self.capture_task = Some(cx.spawn_in(window, async move |view, cx| {
            let mut last_meter = Instant::now();
            loop {
                timer.timer(capture_interval).await;
                let active = view.update_in(cx, |this, window, cx| {
                    let Some(capture) = &mut this.capture else {
                        return false;
                    };
                    if !capture.is_active()
                        || capture.elapsed() >= Duration::from_secs(u64::from(limit) + 2)
                    {
                        if insert_text {
                            // Keep the bounded recording until the shortcut explicitly stops dictation.
                            capture.request_stop();
                            this.close_overlay(cx);
                            this.update_tray(cx);
                            cx.notify();
                        } else if let Some(capture) = this.capture.take() {
                            this.finish_capture(capture, insert_text, window, cx);
                        }
                        return false;
                    }
                    if last_meter.elapsed() >= meter_interval {
                        this.meter.rotate_left(1);
                        this.meter[11] = capture.level();
                        last_meter = Instant::now();
                        cx.notify();
                    }
                    if dictating {
                        let history = capture.voice_history();
                        this.show_overlay(FloatingIndicator::Listening { history }, window, cx);
                    }
                    true
                });
                if !active.unwrap_or(false) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn finish_capture(
        &mut self,
        capture: Capture,
        insert_text: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overlay(cx);
        self.update_tray(cx);
        if self.dictating && !self.engine_online() {
            self.dictating = false;
            self.show_engine_offline(window, cx);
            return;
        }
        let mic_test = matches!(self.page, Page::Microphone)
            || matches!(self.page, Page::Settings)
                && self.settings_section == SettingsSection::Microphone
                && !insert_text;
        if mic_test {
            self.run("Checking microphone level", window, cx, move |_| async move {
                let sample = capture.finish().await?;
                ensure!(sample.has_voice_level(), "No speech was heard. Choose another input or speak closer to the microphone");
                Ok(Outcome::MicrophoneTested)
            });
            return;
        }
        match self.page {
            Page::Language => {
                let Some(engine) = self.engine.clone() else {
                    return;
                };
                self.run(
                    "Setting up the voice test on your engine",
                    window,
                    cx,
                    move |_| async move {
                        // Voice installs Tiny if necessary without changing its active dictation model.
                        let language = engine.detect(capture.finish().await?).await?;
                        let (catalog, doctor) = tokio::join!(engine.catalog(), engine.doctor());
                        Ok(Outcome::Language(language, catalog.ok(), doctor.ok()))
                    },
                );
            }
            Page::Dictation | Page::Settings => {
                let Some(engine) = self.engine.clone() else {
                    return;
                };
                let language = self.language.clone();
                let capitalize = self
                    .preferences
                    .as_ref()
                    .is_some_and(|saved| saved.capitalize_text);
                let leading_space = self
                    .preferences
                    .as_ref()
                    .is_some_and(|saved| saved.leading_space);
                self.run("Transcribing", window, cx, move |_| async move {
                    let (text, doctor) = engine
                        .transcribe(capture.finish().await?, &language)
                        .await?;
                    let mut text = text.trim().to_owned();
                    if capitalize && let Some(first) = text.chars().next() {
                        text.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
                    }
                    let insertion = if insert_text {
                        let formatted;
                        let text_to_insert = if leading_space {
                            formatted = format!(" {text}");
                            &formatted
                        } else {
                            &text
                        };
                        Some(crate::typing::insert(text_to_insert).await)
                    } else {
                        None
                    };
                    Ok(Outcome::Dictated(text, doctor, insertion))
                });
            }
            _ => {}
        }
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        if !self.transcript.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.transcript.clone()));
            self.copied = true;
            cx.notify();
        }
    }

    pub(super) fn finish_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = &self.engine else {
            return;
        };
        let preferences = Preferences {
            engine: engine.preference(),
            microphone: self.microphone.clone(),
            language: self.language.clone(),
            model: self.model.clone(),
            shortcut_mode: self.shortcut_mode(),
            shortcut_enabled: false,
            recording_limit: default_recording_limit(),
            show_indicator: true,
            history_enabled: false,
            capitalize_text: false,
            leading_space: false,
        };
        if let Err(error) = self.paths.save(&preferences) {
            self.error = Some(format!("{error:#}"));
            cx.notify();
        } else {
            self.preferences = Some(preferences);
            self.open(Page::Settings, window, cx);
            if let Err(error) = self.paths.autostart(self.autostart) {
                self.autostart = self.paths.starts_at_login();
                self.error = Some(format!("{error:#}"));
                cx.notify();
            }
        }
    }

    pub(super) fn enable_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcut_task.is_some() {
            return;
        }
        self.error = None;
        let (mut events, configure) = shortcut::enable(
            &self.runtime,
            self.shortcut_mode.subscribe(),
            #[cfg(target_os = "macos")]
            cx,
        );
        self.shortcut_task = Some(cx.spawn_in(window, async move |view, cx| {
            while let Some(event) = events.recv().await {
                let result = view.update_in(cx, |this, window, cx| {
                    match event {
                        ShortcutEvent::Ready(label, editable) => {
                            this.shortcut = Some(label);
                            this.configure_shortcut = editable.then(|| configure.clone());
                            if let Err(error) =
                                this.save_preferences(|saved| saved.shortcut_enabled = true)
                            {
                                this.error = Some(format!("{error:#}"));
                            }
                        }
                        ShortcutEvent::Pressed
                            if matches!(this.page, Page::Settings)
                                && (this.shortcut_mode() == ShortcutMode::Toggle
                                    || this.capture.is_none()) =>
                        {
                            this.record(true, window, cx)
                        }
                        ShortcutEvent::Released
                            if this.shortcut_mode() == ShortcutMode::Hold
                                && this.capture_global
                                && this.capture.is_some() =>
                        {
                            this.record(true, window, cx)
                        }
                        ShortcutEvent::Pressed | ShortcutEvent::Released => {}
                        ShortcutEvent::ConfigurationFailed(error) => {
                            this.error = Some(format!("Cannot change the shortcut. {error}"))
                        }
                        ShortcutEvent::Unavailable(error) => {
                            this.error = Some(format!("Global shortcut unavailable. {error}"))
                        }
                    }
                    cx.notify();
                });
                if result.is_err() {
                    return;
                }
            }
            let _ = view.update_in(cx, |this, _, cx| {
                this.shortcut_task = None;
                this.shortcut = None;
                this.configure_shortcut = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn shortcut_mode(&self) -> ShortcutMode {
        *self.shortcut_mode.borrow()
    }

    pub(super) fn set_shortcut_mode(&mut self, mode: ShortcutMode, cx: &mut Context<Self>) {
        if self.capture.is_some() || self.job.is_some() {
            return;
        }
        let updated = self.save_preferences(|preferences| preferences.shortcut_mode = mode);
        match updated {
            Ok(()) => {
                self.shortcut_mode.send_replace(mode);
            }
            Err(error) => self.error = Some(format!("Cannot save shortcut mode. {error:#}")),
        }
        cx.notify();
    }

    pub(super) fn save_preferences(&mut self, update: impl FnOnce(&mut Preferences)) -> Result<()> {
        if let Some(saved) = self.preferences.as_mut() {
            let mut updated = saved.clone();
            update(&mut updated);
            self.paths.save(&updated)?;
            *saved = updated;
        }
        Ok(())
    }

    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Cloud) {
            self.cloud_back(window, cx);
            return;
        }
        if self.job.take().is_some() {
            self.progress = None;
            self.connecting = false;
            self.dictating = false;
            self.close_overlay(cx);
            cx.notify();
            return;
        }
        if self.capture.take().is_some() {
            self.capture_task = None;
            self.dictating = false;
            self.update_tray(cx);
            self.close_overlay(cx);
            cx.notify();
            return;
        }
        let previous = match self.page {
            Page::Engine if self.preferences.is_some() => Page::Settings,
            Page::Engine | Page::Settings | Page::Cloud => return,
            Page::Microphone
                if self
                    .engine
                    .as_ref()
                    .is_some_and(|engine| engine.is_direct_remote()) =>
            {
                Page::Confirm
            }
            Page::Local | Page::Remote(_) | Page::Confirm | Page::Microphone => Page::Engine,
            #[cfg(target_os = "macos")]
            Page::Accessibility => Page::Microphone,
            #[cfg(target_os = "macos")]
            Page::Language => Page::Accessibility,
            #[cfg(not(target_os = "macos"))]
            Page::Language => Page::Microphone,
            Page::Model => Page::Language,
            Page::Dictation => Page::Model,
        };
        if matches!(previous, Page::Engine) && self.preferences.is_none() {
            self.engine_watch = None;
            self.engine = None;
            self.doctor = None;
            self.catalog = None;
            self.microphone_tested = false;
            self.detected = None;
        }
        self.open(previous, window, cx);
    }
}

pub(super) async fn cloud_connected(
    ready: crate::engine::VerifiedVoice,
    purpose: ConnectionPurpose,
) -> Outcome {
    Outcome::Connected(
        Arc::new(ready.engine),
        ready.catalog,
        ready.doctor,
        audio::microphones().await.unwrap_or_default(),
        purpose,
    )
}

async fn connected(engine: Arc<Voice>, purpose: ConnectionPurpose) -> Result<Outcome> {
    let doctor = engine.doctor().await?;
    let catalog = engine.catalog().await?;
    let microphones = audio::microphones().await.unwrap_or_default();
    Ok(Outcome::Connected(
        engine,
        catalog,
        doctor,
        microphones,
        purpose,
    ))
}
