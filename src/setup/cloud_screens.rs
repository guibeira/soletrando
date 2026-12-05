use gpui::{Context, Div, FontWeight, IntoElement, div, prelude::*, px, rgb};

use super::cloud_flow::CloudStep;
use super::screens::{Screen, stack};
use super::{Setup, Step};
use crate::cloud::ComputerState;
use crate::engine::CloudAction;
use crate::ui::{Button, ButtonStyle, Icon, Notice, Progress, Status, icon, panel, theme};

impl Setup {
    pub(super) fn cloud_screen(&self, compact: bool, cx: &mut Context<Self>) -> Screen {
        let (title, description, body) = match self.cloud.step {
            CloudStep::RequestingCode => (
                "Sign in to iii Cloud",
                "Approve this desktop in your browser, then return to Soletrando.",
                progress("Requesting a sign-in code"),
            ),
            CloudStep::Approval => (
                "Sign in to iii Cloud",
                "Approve this desktop in your browser, then return to Soletrando.",
                self.cloud_approval(compact, cx),
            ),
            CloudStep::Expired => (
                "Your sign-in code expired",
                "Get a new code to approve this desktop in your browser.",
                stack().child(Notice {
                    title: "The previous code no longer works",
                    description: "After requesting a new code, open the browser again and approve this desktop.",
                }),
            ),
            CloudStep::SignInFailed => (
                "Could not sign in to iii Cloud",
                "Try again to request a new code.",
                stack(),
            ),
            CloudStep::Loading | CloudStep::Computers => (
                "Choose a Cloud Computer",
                "Select a running computer that you can access.",
                self.cloud_computers(cx),
            ),
            CloudStep::Checking => (
                "Checking Voice Worker",
                "Soletrando checks whether this computer is ready for dictation.",
                stack()
                    .child(self.cloud_computer("Connecting to the engine", "Checking", theme::MUTED))
                    .child(progress("Checking Voice Worker"))
                    .child(note("No audio has been sent.")),
            ),
            CloudStep::Missing => (
                "Voice Worker is not installed",
                "Your Cloud Computer is connected but does not have Voice Worker.",
                stack()
                    .child(self.cloud_computer("Connected to the iii engine", "Connected", theme::SUCCESS))
                    .child(Notice {
                        title: "Install Voice Worker on the Cloud Computer",
                        description: "Soletrando installs Voice Worker on the selected Cloud Computer, not on this desktop. The speech model is set up separately.",
                    }),
            ),
            CloudStep::Installing => (
                "Installing Voice Worker",
                "Soletrando is adding Voice Worker to the Cloud Computer and waiting for it to start.",
                stack()
                    .child(self.cloud_computer("Connected to the iii engine", "Connected", theme::SUCCESS))
                    .child(progress("Installing Voice Worker"))
                    .child(note("You can go back to the list. Installation may continue on the Cloud Computer. No audio has been sent.")),
            ),
            CloudStep::InstallFailed => (
                "Voice Worker installation failed",
                "Soletrando could not finish installing Voice Worker on this computer.",
                stack()
                    .child(self.cloud_computer("Connected to the iii engine", "Connected", theme::SUCCESS))
                    .child(Notice {
                        title: "Try again or install in iii Cloud",
                        description: "If you install Voice Worker in the dashboard, return here and check again.",
                    }),
            ),
            CloudStep::Unavailable => (
                "Installation is unavailable",
                "Soletrando can reach the Cloud Computer but cannot install Voice Worker there.",
                stack()
                    .child(self.cloud_computer("Connected to the iii engine", "Connected", theme::SUCCESS))
                    .child(Notice {
                        title: "Ask a computer admin",
                        description: "Ask someone who manages this computer to install or start Voice Worker, then check again.",
                    }),
            ),
            CloudStep::CheckFailed => (
                "Could not check Voice Worker",
                "Soletrando could not verify that this computer is ready for dictation.",
                stack().child(Notice {
                    title: "Check the computer in iii Cloud",
                    description: "Make sure it is running, you can open it, and Voice Worker is configured for Whisper.",
                }),
            ),
            CloudStep::Ready => {
                let (description, notice) = if self.preferences.is_some() {
                    let notice = if self.cloud_model_needs_download() {
                        "After you switch, choose a speech model for this Cloud Computer in Transcription settings."
                    } else {
                        "Your dictation is sent to the selected Cloud Computer after you confirm."
                    };
                    ("Confirm to switch engines. Your current connection stays selected until then.", notice)
                } else {
                    ("Your Cloud Computer is ready. Set up the microphone on this computer next.",
                    "Record on this computer. The Cloud Computer processes your dictation and stores the speech model.")
                };
                (
                    "Your cloud engine is connected",
                    description,
                    stack()
                        .child(self.cloud_computer("Connected to the iii engine", "Connected", theme::SUCCESS))
                        .child(computer_row(
                            Icon::Microphone, "Voice Worker", "Available on this computer", "Ready", theme::SUCCESS,
                        ))
                        .child(Notice { title: "Where your audio goes", description: notice })
                        .when(self.busy_cloud(), |body| body.child(progress("Preparing the connection"))),
                )
            }
        };
        Screen {
            step: Step::Engine,
            context: "SETUP / ENGINE / III CLOUD",
            title,
            description,
            content: body.into_any_element(),
        }
    }

    fn cloud_approval(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let Some(device) = &self.cloud.code else {
            return stack();
        };
        stack()
            .child(
                panel()
                    .flex_row()
                    .when(compact, |row| row.flex_col())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(theme::GAP))
                            .child(super::eyebrow("DEVICE CODE"))
                            .child(
                                div()
                                    .w_full()
                                    .py(px(12.))
                                    .bg(rgb(theme::FIELD))
                                    .rounded(px(8.))
                                    .text_center()
                                    .text_size(px(26.))
                                    .line_height(px(34.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(device.code.clone()),
                            )
                            .child(note("Enter this code if the browser asks."))
                            .child(
                                div().w(px(136.)).child(
                                    Button::new(
                                        "copy-cloud-code",
                                        "Copy code",
                                        ButtonStyle::Secondary,
                                    )
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.copy_device_code(cx)),
                                    ),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(theme::GAP))
                            .when(!compact, |column| {
                                column
                                    .border_l_1()
                                    .border_color(rgb(theme::BORDER))
                                    .pl(px(theme::INSET))
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Approve in your browser"),
                            )
                            .child(note("1. Open iii Cloud in your browser."))
                            .child(note("2. Sign in and approve this device."))
                            .child(note("3. Return to Soletrando.")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .child(Status::badge("Waiting for approval", theme::MUTED)),
            )
            .child(Notice {
                title: "No audio is sent during sign-in",
                description: "Your recordings stay on this device until you use dictation.",
            })
    }

    fn cloud_computers(&self, cx: &mut Context<Self>) -> Div {
        let loading = self.cloud.step == CloudStep::Loading;
        let mut body = stack();
        if !self.cloud.teams.is_empty() {
            body = body.child(
                panel()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(theme::GAP))
                    .child(note("Team"))
                    .children(self.cloud.teams.iter().map(|team| {
                        let id = team.id;
                        if self.cloud.team == Some(id) {
                            return div().child(Status::badge(team.name.clone(), theme::SECONDARY));
                        }
                        let mut choose = Button::new(
                            format!("cloud-team-{id}"),
                            team.name.clone(),
                            ButtonStyle::Secondary,
                        );
                        if !loading {
                            choose = choose.on_click(cx.listener(move |this, _, window, cx| {
                                this.choose_cloud_team(id, window, cx)
                            }));
                        }
                        div().min_w(px(144.)).child(choose)
                    })),
            );
        }
        if loading {
            return body.child(progress("Loading Cloud Computers"));
        }
        if self.error.is_some() {
            return body;
        }
        if self.cloud.computers.is_empty() {
            return body.child(
                panel().min_h(px(210.)).items_center().justify_center()
                    .child(tile(Icon::Cloud, theme::SECONDARY))
                    .child(div().text_size(px(theme::SUBTITLE)).font_weight(FontWeight::SEMIBOLD).child("No computers found"))
                    .child(div().text_center().child(note("Add a computer in iii Cloud. When it is running, return here and click Refresh."))),
            );
        }
        body.children(
            self.cloud
                .computers
                .iter()
                .enumerate()
                .map(|(index, computer)| {
                    let (detail, status, color, symbol) = match computer.state {
                        ComputerState::Running => (
                            "Select to check Voice Worker",
                            "Running",
                            theme::SUCCESS,
                            Icon::Computer,
                        ),
                        ComputerState::Stopped => (
                            "Start this computer in iii Cloud",
                            "Stopped",
                            theme::WARNING,
                            Icon::Computer,
                        ),
                        ComputerState::Restricted => (
                            "Ask your team for access",
                            "No access",
                            theme::MUTED,
                            Icon::Lock,
                        ),
                        ComputerState::NotReady => (
                            "Check this computer in iii Cloud",
                            "Not ready",
                            theme::MUTED,
                            Icon::Computer,
                        ),
                    };
                    let row = computer_row(symbol, computer.name.as_str(), detail, status, color);
                    if computer.state != ComputerState::Running {
                        return row.into_any_element();
                    }
                    let selected = computer.clone();
                    let click = cx.listener(move |this, _, window, cx| {
                        this.select_cloud_computer(selected.clone(), window, cx);
                    });
                    let accessible = gpui_kit::base::Button::new(("cloud-computer", index))
                        .accessibility_label(format!("Check Voice Worker on {}", computer.name))
                        .w_full()
                        .flex()
                        .cursor_pointer()
                        .rounded(px(theme::CARD_RADIUS))
                        .focus(|style| style.border_2().border_color(rgb(theme::MUTED)))
                        .on_click(click)
                        .child(row.bg(rgb(theme::SELECTED)));
                    accessible.into_any_element()
                }),
        )
        .child(note("Only running computers you can open are selectable."))
    }

    fn cloud_computer(&self, detail: &'static str, status: &'static str, color: u32) -> Div {
        let name = self
            .cloud
            .computer
            .as_ref()
            .map_or("Cloud Computer", |computer| computer.name.as_str());
        computer_row(Icon::Cloud, name, detail, status, color)
    }

    fn busy_cloud(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn cloud_footer(&self, footer: Div, cx: &mut Context<Self>) -> Div {
        use CloudStep as S;
        let back = match self.cloud.step {
            S::Checking => "Cancel",
            S::Installing => "Back to computers",
            S::Missing | S::Ready | S::InstallFailed | S::Unavailable | S::CheckFailed => {
                "Choose another computer"
            }
            _ => "Back",
        };
        let mut right = div()
            .flex()
            .items_center()
            .gap(px(theme::GAP * 2.))
            .flex_wrap();
        let primary = match self.cloud.step {
            S::Approval => self.cloud.code.as_ref().map(|code| {
                let browser = code.browser.clone();
                Button::new("open-cloud-browser", "Open browser", ButtonStyle::Primary)
                    .on_click(move |_, _, cx| cx.open_url(browser.as_str()))
            }),
            S::Expired | S::SignInFailed => Some(
                Button::new("new-cloud-code", "Get a new code", ButtonStyle::Primary).on_click(
                    cx.listener(|this, _, window, cx| this.request_cloud_code(window, cx)),
                ),
            ),
            S::Computers => {
                let dashboard = self.cloud_dashboard();
                right = right.child(
                    div().w(px(136.)).child(
                        Button::new("refresh-cloud-computers", "Refresh", ButtonStyle::Secondary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_cloud_computers(window, cx)
                            })),
                    ),
                );
                Some(
                    Button::new(
                        "add-cloud-computer",
                        "Add a computer  ↗",
                        ButtonStyle::Primary,
                    )
                    .on_click(move |_, _, cx| cx.open_url(&dashboard)),
                )
            }
            S::Missing | S::InstallFailed => {
                if self.cloud.step == S::InstallFailed {
                    right = right.child(
                        div().w(px(144.)).child(
                            Button::new(
                                "check-cloud-voice-after-install",
                                "Check again",
                                ButtonStyle::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.check_cloud_voice(CloudAction::Check, window, cx)
                                },
                            )),
                        ),
                    );
                }
                Some(
                    Button::new(
                        "install-cloud-voice",
                        if self.cloud.step == S::Missing {
                            "Install Voice Worker"
                        } else {
                            "Try again"
                        },
                        ButtonStyle::Primary,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.check_cloud_voice(CloudAction::Install, window, cx)
                    })),
                )
            }
            S::Installing => Some(Button::new(
                "installing-cloud-voice",
                "Installing…",
                ButtonStyle::Primary,
            )),
            S::Unavailable | S::CheckFailed => Some(
                Button::new("check-cloud-voice", "Check again", ButtonStyle::Primary).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.check_cloud_voice(CloudAction::Check, window, cx)
                    }),
                ),
            ),
            S::Ready => {
                let mut primary = Button::new(
                    "confirm-cloud-engine",
                    if self.preferences.is_some() {
                        "Use this engine"
                    } else {
                        "Continue to microphone"
                    },
                    ButtonStyle::Primary,
                );
                if !self.busy_cloud() {
                    primary = primary.on_click(
                        cx.listener(|this, _, window, cx| this.accept_cloud_engine(window, cx)),
                    );
                }
                Some(primary)
            }
            _ => None,
        };
        footer
            .flex_wrap()
            .justify_between()
            .child(
                div()
                    .w(px(if back.len() > 10 { 208. } else { 120. }))
                    .child(
                        Button::new("back-cloud-setup", back, ButtonStyle::Secondary).on_click(
                            cx.listener(|this, _, window, cx| this.cloud_back(window, cx)),
                        ),
                    ),
            )
            .child(right.children(primary.map(|button| div().w(px(236.)).child(button))))
    }
}

fn note(text: &'static str) -> Div {
    div()
        .text_size(px(theme::SMALL))
        .text_color(rgb(theme::SECONDARY))
        .child(text)
}

fn tile(symbol: Icon, color: u32) -> Div {
    div()
        .size(px(42.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(theme::RAISED))
        .rounded(px(theme::CONTROL_RADIUS))
        .child(icon(symbol, 24., color))
}

fn progress(label: &'static str) -> Div {
    panel().child(Progress {
        label,
        completed: 0,
        total: 0,
    })
}

fn computer_row(
    symbol: Icon,
    name: &str,
    detail: &'static str,
    status: &'static str,
    color: u32,
) -> Div {
    panel()
        .flex_row()
        .items_center()
        .gap(px(14.))
        .p(px(14.))
        .min_h(px(72.))
        .child(tile(symbol, color))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_owned()),
                )
                .child(note(detail)),
        )
        .child(Status::badge(status, color))
}
