use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};

use super::{Page, Setup, Step};
use crate::ui::{
    Button, ButtonStyle, Field, Notice, Progress, RecordingIndicator, Status, panel, theme,
};

pub(super) struct Screen {
    pub(super) step: Step,
    pub(super) context: &'static str,
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub(super) content: AnyElement,
}

impl Setup {
    pub(super) fn screen(&self, compact: bool, cx: &mut Context<Self>) -> Screen {
        let (step, context, title, description, content) = match &self.page {
            Page::Engine => (
                Step::Engine,
                "SETUP / ENGINE",
                "Where should we process your voice?",
                "Set up this computer, connect by address and port, or sign in to iii Cloud.",
                self.engine_choices(compact, cx).into_any_element(),
            ),
            Page::Local => (
                Step::Engine,
                "SETUP / ENGINE",
                "Let's set up this computer",
                "Review the components. You will choose a speech model later.",
                self.local_setup(cx).into_any_element(),
            ),
            Page::Remote(form) => (
                Step::Engine,
                "SETUP / ENGINE",
                "Connect your other computer",
                "Enter the address and port of an iii engine running Voice.",
                form.render().into_any_element(),
            ),
            Page::Cloud => return self.cloud_screen(compact, cx),
            Page::Confirm => (
                Step::Engine,
                "SETUP / ENGINE",
                "Is this your computer?",
                "Check the computer details before you use its speech service.",
                self.engine_details().into_any_element(),
            ),
            Page::Microphone => (
                Step::Microphone,
                "SETUP / MICROPHONE",
                "Let's check your microphone",
                "Use the microphone on this device, including when you connect to a remote engine.",
                self.microphone_screen(cx).into_any_element(),
            ),
            #[cfg(target_os = "macos")]
            Page::Accessibility => (
                Step::Accessibility,
                "SETUP / ACCESSIBILITY",
                "Allow text input",
                "Give Soletrando permission to type your dictation into the active text field.",
                self.accessibility_screen(cx).into_any_element(),
            ),
            Page::Language => (
                Step::Language,
                "SETUP / VOICE AND LANGUAGE",
                "Speak in your own words",
                "Record a short sample in your language, then confirm the result.",
                self.language_screen(cx).into_any_element(),
            ),
            Page::Model => (
                Step::Model,
                "SETUP / MODEL",
                "Choose your speech model",
                "Choose a recommended model for your language. The selected engine stores the model and processes your audio.",
                self.models(cx).into_any_element(),
            ),
            Page::Dictation => (
                Step::Dictation,
                "SETUP / FIRST DICTATION",
                "You are ready. Start speaking.",
                "Try a short dictation and check the text before you finish.",
                self.dictation(cx).into_any_element(),
            ),
            Page::Settings => unreachable!("Settings uses its own layout"),
        };
        Screen {
            step,
            context,
            title,
            description,
            content,
        }
    }

    pub(super) fn content(&self, content: AnyElement) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(theme::INSET))
            .children(
                self.error
                    .as_ref()
                    .map(|error| panel().text_color(rgb(theme::WARNING)).child(error.clone())),
            )
            .child(
                match self.progress.filter(|_| !matches!(self.page, Page::Cloud)) {
                    Some(progress) => panel()
                        .child(Progress {
                            label: progress.label,
                            completed: progress.completed,
                            total: progress.total,
                        })
                        .when(matches!(self.page, Page::Language), |this| {
                            this.child(labeled(
                                "Detecting your speech language",
                                "If needed, Voice downloads Whisper Tiny on your engine for this test. This does not select it for dictation.",
                            ))
                        })
                        .when(progress.label == "Transcribing", |this| {
                            this.items_start().child(RecordingIndicator::Transcribing)
                        })
                        .into_any_element(),
                    None => content,
                },
            )
    }

    pub(super) fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Settings) {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.update_permissions();
            if let Some(required) = self.permissions.required_before(&self.page) {
                self.open(required, window, cx);
                return;
            }
        }
        if !self.primary().1 || self.job.is_some() || self.capture.is_some() {
            cx.notify();
            return;
        }
        match self.page {
            Page::Engine | Page::Cloud => {}
            Page::Local => self.connect_local(window, cx),
            Page::Remote(_) => self.connect_remote(window, cx),
            Page::Confirm => self.open(Page::Microphone, window, cx),
            #[cfg(target_os = "macos")]
            Page::Microphone => self.open(Page::Accessibility, window, cx),
            #[cfg(target_os = "macos")]
            Page::Accessibility => self.open(Page::Language, window, cx),
            #[cfg(not(target_os = "macos"))]
            Page::Microphone => self.open(Page::Language, window, cx),
            Page::Language => {
                let language = if self.show_language_field {
                    self.manual_language.read(cx).value().to_string()
                } else {
                    self.detected.clone().unwrap_or_default()
                };
                self.use_language(language, window, cx);
            }
            Page::Model => self.prepare_model(window, cx),
            Page::Dictation => self.finish_setup(window, cx),
            Page::Settings => {}
        }
    }

    pub(super) fn primary(&self) -> (&'static str, bool) {
        match self.page {
            Page::Engine | Page::Cloud => ("Continue", false),
            Page::Local => ("Install and continue", true),
            Page::Remote(_) => ("Check connection", true),
            Page::Confirm => ("Use this engine", true),
            #[cfg(target_os = "macos")]
            Page::Microphone => ("Continue", self.permissions.microphone_allowed()),
            #[cfg(target_os = "macos")]
            Page::Accessibility => ("Continue", self.permissions.ready()),
            #[cfg(not(target_os = "macos"))]
            Page::Microphone => ("Continue", self.microphone_tested),
            Page::Language => (
                "Confirm language",
                self.detected.is_some() || self.show_language_field,
            ),
            Page::Model => ("Use selected model", self.model_choice.is_some()),
            Page::Dictation => ("Finish setup", !self.transcript.is_empty()),
            Page::Settings => unreachable!("Settings does not have a setup footer"),
        }
    }

    fn local_setup(&self, cx: &mut Context<Self>) -> Div {
        stack()
            .child(
                panel().children(
                    [
                        ("iii engine", "Runs the speech service on this computer."),
                        ("Voice Worker", "Runs Whisper and manages speech models."),
                        (
                            "Speech model",
                            "Take a voice test before choosing your dictation model.",
                        ),
                    ]
                    .map(|(title, detail)| labeled(title, detail)),
                ),
            )
            .child(self.autostart_panel(cx))
    }

    pub(super) fn autostart_panel(&self, cx: &mut Context<Self>) -> Div {
        panel()
            .child(labeled(
                "Start when I sign in",
                "Starts Soletrando, then opens the saved engine connection.",
            ))
            .child(
                div().w(px(160.0)).child(
                    Button::new(
                        "autostart",
                        if self.autostart { "On" } else { "Off" },
                        ButtonStyle::Secondary,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let enabled = !this.autostart;
                        if matches!(this.page, Page::Settings)
                            && let Err(error) = this.paths.autostart(enabled)
                        {
                            this.error = Some(format!("{error:#}"));
                        } else {
                            this.autostart = enabled;
                            this.error = None;
                        }
                        cx.notify();
                    })),
                ),
            )
    }

    pub(super) fn engine_details(&self) -> Div {
        let model = self
            .doctor
            .as_ref()
            .map(|doctor| doctor.stt.model.as_str())
            .unwrap_or("Unknown");
        let destination = self
            .engine
            .as_ref()
            .map_or_else(|| "No engine".into(), |engine| engine.destination());
        panel()
            .child(labeled("Speech engine", destination))
            .children(
                self.engine
                    .as_ref()
                    .filter(|engine| engine.is_local())
                    .map(|engine| labeled("Local address", engine.address().to_owned())),
            )
            .child(labeled("Active model", model.to_owned()))
            .children(
                self.doctor
                    .as_ref()
                    .and_then(|doctor| doctor.stt.whisper_device.clone())
                    .map(|device| labeled("Compute device", device)),
            )
    }

    fn microphone_screen(&self, cx: &mut Context<Self>) -> Div {
        let content = stack();
        #[cfg(target_os = "macos")]
        let content = {
            let content = content.child(self.microphone_permission_card(cx));
            if !self.permissions.microphone_allowed() {
                return content;
            }
            content
        };
        let devices = self.microphones.iter().map(|microphone| {
            let id = microphone.id.clone();
            let label = microphone.label.clone();
            let selected = self.microphone == microphone.id;
            Button::new(
                gpui::SharedString::from(format!(
                    "microphone-{}",
                    id.as_deref().unwrap_or("default")
                )),
                label,
                if selected {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Secondary
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.capture.is_some() {
                    return;
                }
                this.microphone.clone_from(&id);
                this.microphone_tested = false;
                this.error = None;
                cx.notify();
            }))
        });
        content
            .child(
                panel()
                    .child(labeled(
                        "Input microphone",
                        if cfg!(target_os = "macos") {
                            "You can test your input or continue with this microphone."
                        } else {
                            "Choose an input. Read a sentence when the test starts."
                        },
                    ))
                    .children(devices)
                    .when(self.microphones.is_empty(), |this| {
                        this.child(labeled(
                            "System default",
                            "Refresh the list to select a specific device.",
                        ))
                    })
                    .child(
                        div().w(px(208.0)).child(
                            Button::new(
                                "refresh-mics",
                                "Refresh microphones",
                                ButtonStyle::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if this.capture.is_none() {
                                        this.refresh_microphones(window, cx);
                                    }
                                },
                            )),
                        ),
                    ),
            )
            .child(
                panel()
                    .items_start()
                    .children(self.microphone_tested.then_some(Status("Good input level")))
                    .children(self.recording("Stop microphone test"))
                    .child(self.capture_button("Test microphone", "Stop test", cx)),
            )
    }

    fn language_screen(&self, cx: &mut Context<Self>) -> Div {
        stack()
            .child(
                panel()
                    .items_start()
                    .child(labeled(
                        "Record a sample",
                        "Speak naturally for six seconds in the language you want to dictate.",
                    ))
                    .children(self.recording("Detecting language from this sample"))
                    .child(self.capture_button("Record a sample", "Stop recording", cx)),
            )
            .child(
                panel()
                    .child(labeled(
                        "Detected language",
                        self.detected.as_deref().map_or_else(
                            || "Record a sample to detect your language.".into(),
                            language_name,
                        ),
                    ))
                    .when(self.show_language_field, |this| {
                        this.child(Field {
                            label: "Language code",
                            hint: "Use an ISO language code, for example pt for Portuguese.",
                            input: self.manual_language.clone(),
                        })
                    })
                    .when(
                        !self.show_language_field
                            && (self.detected.is_some() || self.error.is_some()),
                        |this| {
                            this.child(
                                div().w(px(228.0)).child(
                                    Button::new(
                                        "choose-language",
                                        "Choose another language",
                                        ButtonStyle::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.show_language_field = true;
                                            cx.notify();
                                        },
                                    )),
                                ),
                            )
                        },
                    ),
            )
    }

    pub(super) fn models(&self, cx: &mut Context<Self>) -> Div {
        let Some((engine, catalog)) = self.engine.as_ref().zip(self.catalog.as_ref()) else {
            return panel().child("Connect to an engine to see its speech models.");
        };
        let choices = catalog.recommendations(&self.language);
        let custom = self.doctor.as_ref().filter(|doctor| {
            doctor.stt.installed
                && doctor.stt.problem.is_none()
                && !catalog
                    .models
                    .iter()
                    .any(|model| model.id == doctor.stt.model)
        });
        stack()
            .child(panel()
                .child(labeled("Speech language", language_name(&self.language)))
                .child(labeled("Engine", engine.destination()))
                .when(!engine.is_local(), |panel| panel.child(Notice {
                    title: "This change applies to the connected engine",
                    description: "Choosing a new active model also changes what other clients on this engine use. The engine must allow model changes.",
                })))
            .when(choices.is_empty() && custom.is_none(), |stack| {
                stack.child(panel().child("No compatible speech models were found for this language."))
            })
            .children(choices.into_iter().map(|model| {
                let active = self.doctor.as_ref().is_some_and(|doctor| doctor.stt.model == model.id && doctor.stt.installed);
                let state = if active { "Current on engine" } else if model.installed { "Installed on engine" } else { "Download to engine" };
                self.model_option(
                    &model.id,
                    &model.name,
                    format!("{} MB · {state}\n{}", model.size_bytes.div_ceil(1_000_000), model.recommendation()),
                    cx,
                )
            }))
            .children(custom.map(|doctor| self.model_option(&doctor.stt.model, "Current custom model",
                "Installed and managed on this engine".to_owned(), cx)))
    }

    fn model_option(&self, id: &str, title: &str, detail: String, cx: &mut Context<Self>) -> Div {
        let id = id.to_owned();
        let selected = self.model_choice.as_deref() == Some(&id);
        let mut button = Button::new(
            format!("model-{id}"),
            if selected { "Selected" } else { "Select" },
            if selected {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Secondary
            },
        );
        if self.job.is_none() && self.capture.is_none() && !selected {
            button = button.on_click(cx.listener(move |this, _, _, cx| {
                this.model_choice = Some(id.clone());
                this.error = None;
                cx.notify();
            }));
        }
        panel()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .child(labeled(title.to_owned(), detail))
            .child(div().w(px(116.)).child(button))
    }

    pub(super) fn dictation(&self, cx: &mut Context<Self>) -> Div {
        let subtitle = if self.transcript.is_empty() {
            "Your text will appear here.".into()
        } else {
            self.transcript.clone()
        };
        stack()
            .child(
                panel()
                    .items_start()
                    .child(labeled("Speech language", language_name(&self.language)))
                    .children(self.recording("Use the shortcut or button to stop"))
                    .child(self.capture_button("Start recording", "Stop recording", cx)),
            )
            .child(panel().child(labeled("Transcription", subtitle)).when(
                !self.transcript.is_empty(),
                |this| {
                    this.child(
                        div().w(px(164.0)).child(
                            Button::new(
                                "copy-text",
                                if self.copied { "Copied" } else { "Copy text" },
                                ButtonStyle::Secondary,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                        ),
                    )
                },
            ))
    }

    pub(super) fn recording(&self, hint: &'static str) -> Option<RecordingIndicator> {
        self.capture
            .as_ref()
            .filter(|capture| capture.is_active())
            .map(|capture| RecordingIndicator::Listening {
                elapsed: capture.elapsed(),
                levels: self.meter,
                hint: hint.into(),
            })
    }

    pub(super) fn capture_button(
        &self,
        start: &'static str,
        stop: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        div().w(px(204.0)).child(
            Button::new(
                "record-recording",
                if self.capture.is_some() { stop } else { start },
                ButtonStyle::Primary,
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_capture(window, cx))),
        )
    }
}

pub(super) fn stack() -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(theme::INSET))
}

pub(super) fn labeled(
    title: impl Into<gpui::SharedString>,
    detail: impl Into<gpui::SharedString>,
) -> Div {
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .child(div().text_color(rgb(theme::SECONDARY)).child(detail.into()))
}

pub(super) fn language_name(language: &str) -> String {
    match language {
        "auto" => "Automatic",
        "en" => "English",
        "pt" => "Portuguese",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "ja" => "Japanese",
        "zh" => "Chinese",
        "ko" => "Korean",
        "ar" => "Arabic",
        "el" => "Greek",
        "la" => "Latin",
        _ => language,
    }
    .into()
}
