use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px, rgb};
use gpui_kit::component::{input::Input, switch::Switch};

use super::screens::{labeled, language_name, stack};
use super::{Page, Setup};
use crate::settings::{EnginePreference, Preferences, ShortcutMode, default_recording_limit};
use crate::ui::{Button, ButtonStyle, Field, Progress, panel, theme};

fn local_only_host(host: url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(name) => {
            let name = name.trim_end_matches('.');
            name == "localhost" || name.ends_with(".localhost")
        }
        url::Host::Ipv4(ip) => ip.is_loopback() || ip.is_unspecified(),
        url::Host::Ipv6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
        }
    }
}

fn sharing_endpoint(address: &str) -> Option<url::Url> {
    let url = url::Url::parse(address).ok()?;
    if !matches!(url.scheme(), "ws" | "wss")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
        || url.port_or_known_default()? == 0
        || !url.has_host()
    {
        return None;
    }
    Some(url)
}

fn shared_engine_payload(address: &str) -> Option<String> {
    let url = sharing_endpoint(address)?;
    (!local_only_host(url.host()?)).then(|| format!("soletrando:engine:v1:{url}"))
}

#[cfg(target_os = "linux")]
pub(super) fn local_sharing_origin(preference: &EnginePreference) -> Option<url::Url> {
    let EnginePreference::Remote { address } = preference else {
        return None;
    };
    let url = sharing_endpoint(address)?;
    local_only_host(url.host()?).then_some(url)
}

const LOCAL_SHARING_HELP: &str =
    "This address works only on this computer. Choose an engine your phone can reach to share it.";

fn engine_sharing_code(
    preference: Option<&EnginePreference>,
) -> Result<qrcode::QrCode, &'static str> {
    let address = match preference {
        Some(EnginePreference::Remote { address }) => address,
        Some(EnginePreference::Local) => return Err(LOCAL_SHARING_HELP),
        Some(EnginePreference::Cloud { .. }) => {
            return Err("On Android, sign in to iii Cloud and choose the same computer.");
        }
        None => return Err("Choose an engine your phone can reach to share it."),
    };
    let payload = shared_engine_payload(address).ok_or_else(|| {
        if url::Url::parse(address).is_ok_and(|url| url.host().is_some_and(local_only_host)) {
            LOCAL_SHARING_HELP
        } else {
            "This address cannot be shared by QR. Choose an engine your phone can reach."
        }
    })?;
    qrcode::QrCode::new(payload.as_bytes()).map_err(|_| "This address is too long to share by QR.")
}

fn sharing_heading() -> Div {
    div().min_w_0().flex().flex_col().gap(px(12.)).child(
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .child("Share engine"),
    )
}

fn qr_image(code: qrcode::QrCode, max_size: f32) -> gpui::Img {
    let size = ((code.width() + 8) as f32 * 4.).min(max_size);
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .module_dimensions(4, 4)
        .build();
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Svg, svg.into_bytes());
    gpui::img(std::sync::Arc::new(image))
        .size(px(size))
        .flex_shrink_0()
}

fn engine_sharing_panel(preference: Option<&EnginePreference>) -> Div {
    let section = sharing_heading();
    match engine_sharing_code(preference) {
        Ok(code) => {
            section.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div().flex_1().min_w(px(112.)).child(labeled(
                            "Scan QR code",
                            "Open Soletrando on Android to scan. Review the address, then check the connection.",
                        )),
                    )
                    .child(qr_image(code, 168.)),
            )
        }
        Err(reason) => section.child(labeled("QR unavailable", reason)),
    }
}

#[cfg(target_os = "linux")]
fn network_sharing_panel(scan: &super::network_sharing::Scan) -> Div {
    let section = sharing_heading();
    let Some(results) = &scan.results else {
        return section.child(
            div()
                .text_color(rgb(theme::SECONDARY))
                .child("Checking local network and Tailscale…"),
        );
    };
    if results.is_empty() {
        return section.child(labeled(
            "QR unavailable",
            "The engine did not respond on a local network or Tailscale address. You can still use it on this computer.",
        ));
    }
    section
        .child(
            div()
                .text_color(rgb(theme::SECONDARY))
                .child("Scan in Soletrando on Android using the network your phone is on."),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .children(results.iter().filter_map(network_tile)),
        )
}

#[cfg(target_os = "linux")]
fn network_tile(address: &super::network_sharing::Address) -> Option<Div> {
    use super::network_sharing::Network;

    let (name, hint) = match address.network {
        Network::Lan => ("Local network", "Same network required"),
        Network::Tailscale => ("Tailscale", "Tailscale access required"),
    };
    let host = address.endpoint.host_str()?;
    let port = address.endpoint.port_or_known_default()?;
    let payload = shared_engine_payload(address.endpoint.as_str())?;
    let code = qrcode::QrCode::new(payload.as_bytes()).ok()?;
    Some(
        div()
            .w(px(146.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .p(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::RAISED))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
            .child(
                div()
                    .text_size(px(theme::SMALL))
                    .text_color(rgb(theme::SECONDARY))
                    .child(format!("{host}:{port}")),
            )
            .child(qr_image(code, 123.))
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(theme::SECONDARY))
                    .child(hint),
            ),
    )
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum SettingsSection {
    General,
    Shortcut,
    Microphone,
    Transcription,
    TextInput,
    History,
    About,
}

impl SettingsSection {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Shortcut,
        Self::Microphone,
        Self::Transcription,
        Self::TextInput,
        Self::History,
        Self::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Shortcut => "Shortcut",
            Self::Microphone => "Microphone",
            Self::Transcription => "Transcription",
            Self::TextInput => "Text input",
            Self::History => "History",
            Self::About => "About",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::General => "Manage how Soletrando starts and where it processes your voice.",
            Self::Shortcut => "Choose how to start and stop dictation.",
            Self::Microphone => "Choose a microphone and check its input level.",
            Self::Transcription => "Manage the speech language and recognition model.",
            Self::TextInput => "Choose how dictated text appears in the focused app.",
            Self::History => "Find or delete dictations saved on this computer.",
            Self::About => "View the installed version and speech backend.",
        }
    }
}

impl Setup {
    pub(super) fn desktop_settings(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let section = self.settings_section;
        let body = match section {
            SettingsSection::General => self.general_settings(wide, cx),
            SettingsSection::Shortcut => self.shortcut_settings(cx),
            SettingsSection::Microphone => self.microphone_settings(cx),
            SettingsSection::Transcription => self.transcription_settings(cx),
            SettingsSection::TextInput => self.text_input_settings(cx),
            SettingsSection::History => self.history_settings(cx),
            SettingsSection::About => self.about_settings(),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.settings_navigation(cx))
            .child(
                div().min_w_0().min_h_0().flex_1().flex().flex_col().child(
                    div()
                        .id(section.title())
                        .overflow_y_scroll()
                        .flex_1()
                        .min_h_0()
                        .px(px(32.))
                        .py(px(28.))
                        .child(
                            stack()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .text_size(px(24.))
                                                .line_height(px(30.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(section.title()),
                                        )
                                        .child(
                                            div()
                                                .text_color(rgb(theme::SECONDARY))
                                                .child(section.description()),
                                        ),
                                )
                                .children(self.error.as_ref().map(|error| {
                                    panel().text_color(rgb(theme::WARNING)).child(error.clone())
                                }))
                                .children(
                                    self.progress
                                        .filter(|_| {
                                            !self.connecting || section == SettingsSection::General
                                        })
                                        .map(|progress| {
                                            panel().child(Progress {
                                                label: progress.label,
                                                completed: progress.completed,
                                                total: progress.total,
                                            })
                                        }),
                                )
                                .child(body),
                        ),
                ),
            )
    }

    fn busy(&self) -> bool {
        self.capture.is_some() || self.job.is_some()
    }

    fn settings_navigation(&self, cx: &mut Context<Self>) -> Div {
        let online = self.engine_online();
        let ready = self
            .doctor
            .as_ref()
            .is_some_and(|doctor| doctor.stt.installed && doctor.stt.problem.is_none());
        let (title, color) = if let Some(capture) = &self.capture {
            if capture.is_active() {
                ("Listening", theme::RECORDING)
            } else {
                ("Recording stopped", theme::MUTED)
            }
        } else if self
            .progress
            .is_some_and(|progress| progress.label == "Transcribing")
        {
            ("Transcribing", theme::MUTED)
        } else if self.connecting {
            ("Connecting to engine", theme::MUTED)
        } else if !online {
            ("Engine offline", theme::WARNING)
        } else if ready && self.shortcut.is_some() {
            ("Ready to dictate", theme::SUCCESS)
        } else if ready {
            ("Shortcut not set", theme::MUTED)
        } else {
            ("Model needs attention", theme::WARNING)
        };
        let detail = if self.connecting {
            "Restoring connection"
        } else if !online {
            "Reconnect in General"
        } else if self
            .capture
            .as_ref()
            .is_some_and(|capture| !capture.is_active())
        {
            match self.shortcut_mode() {
                ShortcutMode::Hold => "Release the shortcut to transcribe",
                ShortcutMode::Toggle => "Press the shortcut again to transcribe",
            }
        } else {
            self.shortcut
                .as_deref()
                .unwrap_or(if self.shortcut_task.is_some() {
                    "Waiting for desktop…"
                } else {
                    "Open Shortcut to configure"
                })
        };
        div()
            .w(px(225.))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::SURFACE))
            .px(px(12.))
            .py(px(16.))
            .child(
                div()
                    .id("settings-navigation")
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                panel()
                                    .p(px(12.))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(
                                        div()
                                            .size(px(8.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(rgb(color)),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .line_height(px(18.))
                                            .child(labeled(title, detail.to_owned())),
                                    ),
                            )
                            .child(
                                div()
                                    .mt(px(12.))
                                    .px(px(10.))
                                    .text_size(px(theme::SMALL))
                                    .text_color(rgb(theme::MUTED))
                                    .child("SETTINGS"),
                            )
                            .children(SettingsSection::ALL.map(|section| {
                                let active = self.settings_section == section;
                                div()
                                    .id(section.title())
                                    .h(px(36.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(8.))
                                    .text_color(rgb(if active {
                                        theme::TEXT
                                    } else {
                                        theme::SECONDARY
                                    }))
                                    .when(active, |row| row.bg(rgb(theme::SELECTED)))
                                    .when(!active && self.capture.is_none(), |row| {
                                        row.tab_index(0)
                                            .cursor_pointer()
                                            .hover(|row| row.bg(rgb(theme::RAISED)))
                                            .focus(|row| {
                                                row.border_1().border_color(rgb(theme::MUTED))
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if this.capture.is_none() {
                                                    this.settings_section = section;
                                                    this.confirm_clear_history = false;
                                                    this.error = None;
                                                    if section == SettingsSection::Microphone
                                                        && this.microphones.is_empty()
                                                    {
                                                        this.refresh_microphones(window, cx);
                                                    }
                                                    cx.notify();
                                                }
                                            }))
                                    })
                                    .child(section.title())
                            })),
                    ),
            )
    }

    fn general_settings(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let preference = self.preferences.as_ref().map(|saved| &saved.engine);
        let target = match preference {
            Some(EnginePreference::Local) => "This computer",
            Some(EnginePreference::Remote { address }) => address,
            Some(EnginePreference::Cloud { name, .. }) => name,
            None => "No saved engine",
        };
        let mut engine = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(theme::GAP * 2.))
            .child(labeled("Speech engine", target.to_owned()))
            .children(
                self.connection_error
                    .as_ref()
                    .map(|error| div().text_color(rgb(theme::WARNING)).child(error.clone())),
            )
            .when(self.engine.is_some(), |section| {
                section.child(labeled(
                    "Active model",
                    self.doctor
                        .as_ref()
                        .map_or("Unknown", |doctor| &doctor.stt.model)
                        .to_owned(),
                ))
            });
        if !self.busy() {
            engine = engine.child(
                div().flex().gap(px(8.)).flex_wrap().children(
                    [
                        Button::new("reconnect", "Reconnect", ButtonStyle::Secondary).on_click(
                            cx.listener(|this, _, window, cx| this.restore_engine(window, cx)),
                        ),
                        Button::new("edit-engine", "Change engine", ButtonStyle::Secondary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open(Page::Engine, window, cx)
                            })),
                    ]
                    .map(|button| div().w(px(144.)).child(button)),
                ),
            );
        }
        let sharing = engine_sharing_panel(preference);
        #[cfg(target_os = "linux")]
        let sharing = self
            .network_sharing
            .as_ref()
            .map_or(sharing, network_sharing_panel);
        let sharing = sharing
            .border_color(rgb(theme::BORDER))
            .when(wide, |section| {
                section.flex_1().border_l_1().pl(px(theme::INSET))
            })
            .when(!wide, |section| {
                section.border_t_1().pt(px(theme::GAP * 2.))
            });
        let engine = panel()
            .when(wide, |card| card.flex_row())
            .child(engine.when(wide, |section| section.flex_1()))
            .child(sharing);
        stack().child(engine).child(self.autostart_panel(cx)).child(
            panel()
                .child(labeled(
                    "Floating indicator",
                    "Follows your voice as you dictate.",
                ))
                .child(self.setting_switch(
                    "indicator",
                    "Show indicator",
                    "Show while listening or when a dictation attempt fails to reach the engine.",
                    |saved| saved.show_indicator,
                    |saved, enabled| saved.show_indicator = enabled,
                    cx,
                )),
        )
    }

    fn shortcut_settings(&self, cx: &mut Context<Self>) -> Div {
        let mut enable = Button::new(
            "enable-global-shortcut",
            if self.shortcut_task.is_some() {
                "Waiting for desktop…"
            } else {
                "Enable global shortcut"
            },
            ButtonStyle::Primary,
        );
        if self.shortcut_task.is_none() && !self.busy() {
            enable = enable
                .on_click(cx.listener(|this, _, window, cx| this.enable_shortcut(window, cx)));
        }
        stack()
            .child(
                panel()
                    .child(labeled(
                        "Microphone shortcut",
                        "Focus a text field in another app, then use your shortcut to dictate.",
                    ))
                    .child(if let Some(shortcut) = &self.shortcut {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(rgb(theme::BORDER))
                                    .bg(rgb(theme::RAISED))
                                    .px(px(12.))
                                    .py(px(6.))
                                    .child(shortcut.clone()),
                            )
                            .when(!self.busy() && self.configure_shortcut.is_some(), |row| {
                                row.child(
                                    div().w(px(184.)).child(
                                        Button::new(
                                            "change-shortcut",
                                            "Change shortcut",
                                            ButtonStyle::Secondary,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                if let Some(configure) = &this.configure_shortcut
                                                    && configure.send(()).is_err()
                                                {
                                                    this.error = Some(
                                                        "The desktop shortcut session closed."
                                                            .into(),
                                                    );
                                                    cx.notify();
                                                }
                                            }),
                                        ),
                                    ),
                                )
                            })
                    } else {
                        div().w(px(224.)).child(enable)
                    })
                    .when(self.preferences.is_some(), |card| {
                        card.when(
                            self.job.is_none() && (self.capture.is_none() || !self.capture_global),
                            |card| card.child(self.capture_button("Test", "Stop test", cx)),
                        )
                        .child(Field {
                            label: "Test field",
                            hint: "Use your global shortcut to type in this field.",
                            input: self.shortcut_test.clone(),
                        })
                    })
                    .children(self.recording("Speak to test dictation")),
            )
            .child(
                panel()
                    .child(labeled(
                        "Activation mode",
                        "Choose what happens when you use the shortcut.",
                    ))
                    .children(
                        [
                            (
                                "hold-to-talk",
                                "Hold to talk",
                                "Hold the shortcut while speaking. Release it to stop.",
                                ShortcutMode::Hold,
                            ),
                            (
                                "press-to-toggle",
                                "Press to toggle",
                                "Press once to start listening. Press again to stop.",
                                ShortcutMode::Toggle,
                            ),
                        ]
                        .map(|(id, title, detail, mode)| {
                            let selected = self.shortcut_mode() == mode;
                            let mut select = Button::new(
                                id,
                                if selected { "Selected" } else { "Select" },
                                if selected {
                                    ButtonStyle::Primary
                                } else {
                                    ButtonStyle::Secondary
                                },
                            );
                            if !selected && !self.busy() {
                                select = select.on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_shortcut_mode(mode, cx)
                                }));
                            }
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(rgb(theme::BORDER))
                                .when(selected, |row| row.bg(rgb(theme::SELECTED)))
                                .p(px(14.))
                                .child(labeled(title, detail))
                                .child(div().w(px(106.)).flex_shrink_0().child(select))
                        }),
                    ),
            )
            .child(
                panel()
                    .child(labeled(
                        "Behavior",
                        "Set the maximum recording time. Press Esc here to discard pending audio.",
                    ))
                    .child(div().flex().gap(px(8.)).children(
                        [(30, "30 seconds"), (60, "1 minute"), (120, "2 minutes")].map(
                            |(limit, label)| {
                                let selected = self
                                    .preferences
                                    .as_ref()
                                    .map_or_else(default_recording_limit, |saved| {
                                        saved.recording_limit
                                    })
                                    == limit;
                                let mut button = Button::new(
                                    SharedString::from(label),
                                    label,
                                    if selected {
                                        ButtonStyle::Primary
                                    } else {
                                        ButtonStyle::Secondary
                                    },
                                );
                                if !self.busy() {
                                    button = button.on_click(cx.listener(move |this, _, _, cx| {
                                        this.update_settings(
                                            |saved| saved.recording_limit = limit,
                                            cx,
                                        )
                                    }));
                                }
                                div().flex_1().child(button)
                            },
                        ),
                    )),
            )
            .when(!self.transcript.is_empty(), |body| {
                body.child(panel().child(labeled("Last transcription", self.transcript.clone())))
            })
    }

    fn microphone_settings(&self, cx: &mut Context<Self>) -> Div {
        stack()
            .child(
                panel()
                    .child(labeled(
                        "Input device",
                        "Soletrando records from this device.",
                    ))
                    .children(self.microphones.iter().map(|mic| {
                        let id = mic.id.clone();
                        let style = if id == self.microphone {
                            ButtonStyle::Primary
                        } else {
                            ButtonStyle::Secondary
                        };
                        let mut choice = Button::new(
                            SharedString::from(format!(
                                "desktop-mic-{}",
                                id.as_deref().unwrap_or("default")
                            )),
                            mic.label.clone(),
                            style,
                        );
                        if !self.busy() {
                            choice = choice.on_click(cx.listener(move |this, _, _, cx| {
                                this.change_microphone(id.clone(), cx)
                            }));
                        }
                        choice
                    }))
                    .when(!self.busy(), |card| {
                        card.child(
                            div().w(px(180.)).child(
                                Button::new(
                                    "refresh-devices",
                                    "Refresh devices",
                                    ButtonStyle::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.refresh_microphones(window, cx),
                                )),
                            ),
                        )
                    }),
            )
            .child(
                panel()
                    .child(labeled(
                        "Input level",
                        "Speak normally to test the microphone.",
                    ))
                    .children(self.recording("Speak to check the input level"))
                    .when(self.microphone_tested, |card| {
                        card.child(
                            div()
                                .text_color(rgb(theme::SUCCESS))
                                .child("Good input level"),
                        )
                    })
                    .when(self.job.is_none(), |card| {
                        card.child(self.capture_button("Test microphone", "Stop test", cx))
                    }),
            )
    }

    fn transcription_settings(&self, cx: &mut Context<Self>) -> Div {
        let language = if self.language == "auto" {
            "Automatic".into()
        } else {
            language_name(&self.language)
        };
        let mut speech = panel().child(labeled("Speech language", language));
        if !self.busy() {
            speech = speech
                .child(Field {
                    label: "Language code",
                    hint: "For example, en for English or pt for Portuguese.",
                    input: self.manual_language.clone(),
                })
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .flex_wrap()
                        .child(
                            div().w(px(166.)).child(
                                Button::new("save-language", "Save language", ButtonStyle::Primary)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let language =
                                            this.manual_language.read(cx).value().to_string();
                                        this.save_speech_language(language, cx);
                                    })),
                            ),
                        )
                        .child(
                            div().w(px(194.)).child(
                                Button::new(
                                    "auto-language",
                                    "Detect automatically",
                                    ButtonStyle::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| this.save_speech_language("auto".into(), cx),
                                )),
                            ),
                        ),
                );
        }
        let model = self
            .doctor
            .as_ref()
            .map_or(self.model.as_str(), |doctor| doctor.stt.model.as_str());
        stack()
            .child(
                panel()
                    .child(labeled("Recognition model", model.to_owned()))
                    .children(
                        self.doctor
                            .as_ref()
                            .and_then(|doctor| doctor.stt.whisper_device.clone())
                            .map(|device| labeled("Processing device", device)),
                    )
                    .when(
                        self.doctor
                            .as_ref()
                            .is_some_and(|doctor| !doctor.stt.installed),
                        |card| {
                            card.child(
                                "Choose a speech model below before dictating on this engine.",
                            )
                        },
                    ),
            )
            .child(speech)
            .when(self.engine.is_some(), |body| {
                body.child(self.models(cx)).when(
                    !self.busy() && self.model_choice.is_some(),
                    |this| {
                        this.child(
                            div().w(px(180.)).child(
                                Button::new(
                                    "apply-model",
                                    "Use selected model",
                                    ButtonStyle::Primary,
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.prepare_model(window, cx)
                                    }),
                                ),
                            ),
                        )
                    },
                )
            })
    }

    fn text_input_settings(&self, cx: &mut Context<Self>) -> Div {
        let settings = stack().child(panel().child(labeled(
            "How text is inserted",
            "Soletrando types into the focused text field and leaves your clipboard intact.",
        )));
        #[cfg(target_os = "macos")]
        let settings = {
            let allowed = crate::macos::can_post_keys();
            let detail = if allowed {
                "Access granted. Soletrando can type in the focused app."
            } else {
                crate::macos::KEY_ACCESS_HELP
            };
            let access = panel()
                .child(labeled("Accessibility", detail))
                .when(!allowed, |card| {
                    let grant = Button::new(
                        "accessibility-permission",
                        "Grant access",
                        ButtonStyle::Secondary,
                    );
                    card.child(grant.on_click(cx.listener(|_, _, _, cx| {
                        crate::macos::request_key_access();
                        cx.notify();
                    })))
                });
            settings.child(access)
        };
        settings.child(
            panel()
                .child(labeled(
                    "Formatting",
                    "Adjust the text before it is inserted.",
                ))
                .child(self.setting_switch(
                    "capitalize-text",
                    "Capitalize first letter",
                    "Start the transcription with a capital letter.",
                    |saved| saved.capitalize_text,
                    |saved, enabled| saved.capitalize_text = enabled,
                    cx,
                ))
                .child(self.setting_switch(
                    "leading-space",
                    "Space before text",
                    "Add a space before inserting the transcription.",
                    |saved| saved.leading_space,
                    |saved, enabled| saved.leading_space = enabled,
                    cx,
                )),
        )
    }

    fn history_settings(&self, cx: &mut Context<Self>) -> Div {
        let query = self.history_search.read(cx).value().to_lowercase();
        let mut entries = self
            .history
            .iter()
            .filter(|text| text.to_lowercase().contains(&query))
            .peekable();
        let empty = entries.peek().is_none();
        stack()
            .child(panel().child(self.setting_switch(
                "history-enabled",
                "Keep dictation history",
                "Save future dictations on this computer.",
                |saved| saved.history_enabled,
                |saved, enabled| saved.history_enabled = enabled,
                cx,
            )))
            .child(
                panel()
                    .child(Input::new(&self.history_search))
                    .when(!self.history.is_empty(), |card| {
                        let label = if self.confirm_clear_history {
                            "Confirm clear all"
                        } else {
                            "Clear all"
                        };
                        card.child(div().w(px(160.)).child(
                            Button::new("clear-history", label, ButtonStyle::Secondary).on_click(
                                cx.listener(|this, _, _, cx| {
                                    if this.confirm_clear_history {
                                        match this.paths.save_history(&[]) {
                                            Ok(()) => {
                                                this.history.clear();
                                                this.error = None;
                                            }
                                            Err(error) => this.error = Some(format!("{error:#}")),
                                        }
                                    }
                                    this.confirm_clear_history = !this.confirm_clear_history;
                                    cx.notify();
                                }),
                            ),
                        ))
                    })
                    .when(empty, |card| {
                        card.child(if self.history.is_empty() {
                            "No saved dictations yet."
                        } else {
                            "No matching dictations."
                        })
                    }),
            )
            .children(entries.map(|text| panel().child(text.clone())))
    }

    fn about_settings(&self) -> Div {
        stack().child(
            panel()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(crate::brand::mark(36.))
                        .child(labeled(
                            "Soletrando",
                            concat!("Version ", env!("CARGO_PKG_VERSION")),
                        )),
                )
                .child(labeled("Speech backend", "Voice Worker · whisper.cpp"))
                .child(labeled("Desktop platform", std::env::consts::OS)),
        )
    }

    fn setting_switch(
        &self,
        id: &'static str,
        label: &'static str,
        detail: &'static str,
        value: fn(&Preferences) -> bool,
        update: fn(&mut Preferences, bool),
        cx: &mut Context<Self>,
    ) -> Div {
        let switch = Switch::new(id)
            .accessibility_label(label)
            .checked(self.preferences.as_ref().is_some_and(value))
            .on_click(cx.listener(move |this, checked, _, cx| {
                this.update_settings(|saved| update(saved, *checked), cx)
            }));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(labeled(label, detail))
            .child(switch)
    }

    fn update_settings(&mut self, update: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        self.error = self
            .save_preferences(update)
            .err()
            .map(|error| format!("{error:#}"));
        if self.overlay_is_visible()
            && self
                .preferences
                .as_ref()
                .is_some_and(|saved| !saved.show_indicator)
        {
            self.overlay_timer = None;
            self.close_overlay(cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod qr_tests {
    use super::{EnginePreference, LOCAL_SHARING_HELP, engine_sharing_code, shared_engine_payload};

    #[test]
    fn general_shows_local_help_instead_of_a_code() {
        for engine in [
            EnginePreference::Local,
            EnginePreference::Remote {
                address: "ws://localhost:49190/".into(),
            },
        ] {
            assert_eq!(
                engine_sharing_code(Some(&engine)).err(),
                Some(LOCAL_SHARING_HELP)
            );
        }
        let remote = EnginePreference::Remote {
            address: "wss://voice.example/".into(),
        };
        assert!(engine_sharing_code(Some(&remote)).is_ok());
    }

    #[test]
    fn shares_only_plain_remote_endpoints() {
        assert_eq!(
            shared_engine_payload("ws://192.168.1.5:49134/").as_deref(),
            Some("soletrando:engine:v1:ws://192.168.1.5:49134/")
        );
        assert_eq!(
            shared_engine_payload("wss://voice.example:443/").as_deref(),
            Some("soletrando:engine:v1:wss://voice.example/")
        );
        for endpoint in [
            "ws://127.0.0.1:49134/",
            "ws://localhost./",
            "ws://[::1]/",
            "ws://[::ffff:127.0.0.1]/",
            "ws://0.0.0.0/",
            "ws://voice.example:0/",
            "ws://user:secret@voice.example/",
            "ws://voice.example/?token=abc",
            "ws://voice.example/path",
        ] {
            assert_eq!(shared_engine_payload(endpoint), None, "{endpoint}");
        }
    }
}
