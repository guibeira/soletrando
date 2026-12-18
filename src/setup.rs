mod cloud_flow;
mod cloud_screens;
mod desktop_settings;
mod flow;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod network_sharing;
mod overlay;
#[cfg(target_os = "macos")]
mod permissions;
mod screens;

pub(crate) use overlay::Overlay;
#[cfg(target_os = "linux")]
pub(crate) use overlay::run_indicator_helper;

use std::sync::Arc;

use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, FontWeight, KeyBinding, SharedString, Task,
    Window, div, prelude::*, px, rgb,
};
use gpui_kit::{
    actions,
    component::input::{InputEvent, InputState},
};
use tokio::runtime::Handle;

use crate::audio::{Capture, Microphone};
use crate::engine::{Catalog, Doctor, ProgressUpdate, Voice, saved_endpoint_fields};
use crate::settings::{EnginePreference, Paths, Preferences, ShortcutMode};
use crate::ui::{Button, ButtonStyle, ChoiceCard, Field, Icon, Notice, Status, icon, panel, theme};
use desktop_settings::SettingsSection;

actions!(
    setup,
    [NextControl, PreviousControl, GoBack, Dictate, CloseWindow]
);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, Some("Setup")),
        KeyBinding::new("shift-tab", PreviousControl, Some("Setup")),
        KeyBinding::new("escape", GoBack, Some("Setup")),
        KeyBinding::new("ctrl-shift-space", Dictate, Some("Setup")),
        KeyBinding::new("ctrl-w", CloseWindow, Some("Setup")),
    ]);
}

enum Page {
    Engine,
    Local,
    Remote(RemoteForm),
    Cloud,
    Confirm,
    Microphone,
    #[cfg(target_os = "macos")]
    Accessibility,
    Language,
    Model,
    Dictation,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Engine,
    Microphone,
    #[cfg(target_os = "macos")]
    Accessibility,
    Language,
    Model,
    Dictation,
}

struct RemoteForm {
    address: Entity<InputState>,
    port: Entity<InputState>,
}

impl RemoteForm {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            address: cx.new(|cx| InputState::new(window, cx).placeholder("192.168.1.10")),
            port: cx.new(|cx| InputState::new(window, cx).default_value("49134")),
        }
    }

    fn render(&self) -> Div {
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(theme::INSET))
            .child(
                panel()
                    .flex_row()
                    .gap(px(theme::GAP * 2.0))
                    .child(div().min_w_0().flex_1().child(Field {
                        label: "Address",
                        hint: "IP address or hostname.",
                        input: self.address.clone(),
                    }))
                    .child(div().w(px(160.0)).flex_shrink_0().child(Field {
                        label: "Port",
                        hint: "Default is 49134.",
                        input: self.port.clone(),
                    })),
            )
            .child(Notice {
                title: "Your audio goes to the connected computer",
                description: "Keep that computer on and connected while you dictate.",
            })
    }
}

pub(crate) struct Setup {
    page: Page,
    focus: FocusHandle,
    font: SharedString,
    runtime: Handle,
    paths: Paths,
    engine: Option<Arc<Voice>>,
    engine_watch: Option<Task<()>>,
    doctor: Option<Doctor>,
    catalog: Option<Catalog>,
    microphones: Vec<Microphone>,
    microphone: Option<String>,
    microphone_tested: bool,
    #[cfg(target_os = "macos")]
    permissions: crate::macos::SetupPermissions,
    #[cfg(target_os = "macos")]
    permission_watch: Option<Task<()>>,
    detected: Option<String>,
    manual_language: Entity<InputState>,
    show_language_field: bool,
    language: String,
    model: String,
    model_choice: Option<String>,
    capture: Option<Capture>,
    meter: [u8; 12],
    capture_task: Option<Task<()>>,
    error: Option<String>,
    job: Option<Task<()>>,
    progress: Option<ProgressUpdate>,
    transcript: String,
    copied: bool,
    autostart: bool,
    shortcut_task: Option<Task<()>>,
    shortcut: Option<String>,
    configure_shortcut: Option<tokio::sync::mpsc::UnboundedSender<()>>,
    shortcut_mode: tokio::sync::watch::Sender<ShortcutMode>,
    overlay: Option<overlay::Backend>,
    overlay_timer: Option<Task<()>>,
    capture_global: bool,
    dictating: bool,
    preferences: Option<Preferences>,
    settings_section: SettingsSection,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    network_sharing: Option<network_sharing::Scan>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    network_sharing_task: Option<Task<()>>,
    cloud: cloud_flow::CloudFlow,
    shortcut_test: Entity<InputState>,
    connecting: bool,
    connection_error: Option<String>,
    history: Vec<String>,
    history_search: Entity<InputState>,
    confirm_clear_history: bool,
}

impl Setup {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        runtime: Handle,
        paths: Paths,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let (preferences, error) = match paths.load() {
            Ok(value) => (value, None),
            Err(error) => (None, Some(format!("{error:#}"))),
        };
        let manual_language =
            cx.new(|cx| InputState::new(window, cx).placeholder("For example: en, pt, or es"));
        let shortcut_mode = preferences
            .as_ref()
            .map_or(ShortcutMode::default(), |saved| saved.shortcut_mode);
        let (shortcut_mode, _) = tokio::sync::watch::channel(shortcut_mode);
        let page = if preferences.is_some() {
            Page::Settings
        } else {
            Page::Engine
        };
        let microphone = preferences
            .as_ref()
            .and_then(|saved| saved.microphone.clone());
        let language = preferences
            .as_ref()
            .map_or_else(String::new, |saved| saved.language.clone());
        let model = preferences
            .as_ref()
            .map_or_else(String::new, |saved| saved.model.clone());
        let (history, error) = match paths.load_history() {
            Ok(history) => (history, error),
            Err(history_error) => (
                Vec::new(),
                error.or_else(|| Some(format!("{history_error:#}"))),
            ),
        };
        let history_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search dictations"));
        let shortcut_test = cx
            .new(|cx| InputState::new(window, cx).placeholder("Click here and use your shortcut"));
        cx.subscribe(&history_search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        cx.defer_in(window, |this, window, cx| {
            if this
                .preferences
                .as_ref()
                .is_some_and(|saved| saved.shortcut_enabled)
            {
                this.enable_shortcut(window, cx);
            }
            this.restore_engine(window, cx);
        });
        Self {
            page,
            focus,
            font: theme::body_font(cx),
            runtime,
            autostart: paths.starts_at_login(),
            paths,
            engine: None,
            engine_watch: None,
            doctor: None,
            catalog: None,
            microphones: Vec::new(),
            microphone,
            microphone_tested: false,
            #[cfg(target_os = "macos")]
            permissions: crate::macos::SetupPermissions::current(),
            #[cfg(target_os = "macos")]
            permission_watch: None,
            detected: None,
            manual_language,
            show_language_field: false,
            language,
            model,
            model_choice: None,
            capture: None,
            meter: [0; 12],
            capture_task: None,
            error,
            job: None,
            progress: None,
            transcript: String::new(),
            copied: false,
            shortcut_task: None,
            shortcut: None,
            configure_shortcut: None,
            shortcut_mode,
            overlay: None,
            overlay_timer: None,
            capture_global: false,
            dictating: false,
            preferences,
            settings_section: SettingsSection::Shortcut,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            network_sharing: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            network_sharing_task: None,
            cloud: cloud_flow::CloudFlow::default(),
            shortcut_test,
            connecting: false,
            connection_error: None,
            history,
            history_search,
            confirm_clear_history: false,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn sync_network_sharing(&mut self, cx: &mut Context<Self>) {
        let origin = if matches!(self.page, Page::Settings)
            && self.settings_section == SettingsSection::General
        {
            self.preferences
                .as_ref()
                .and_then(|saved| desktop_settings::local_sharing_origin(&saved.engine))
        } else {
            None
        };
        if self.network_sharing.as_ref().map(|scan| &scan.origin) == origin.as_ref() {
            return;
        }
        self.network_sharing_task = None;
        self.network_sharing = origin.clone().map(|origin| network_sharing::Scan {
            origin,
            results: None,
        });
        if let Some(origin) = origin {
            let job = self.runtime.spawn(network_sharing::discover(origin));
            self.network_sharing_task = Some(cx.spawn(async move |view, cx| {
                let results = job.await.unwrap_or_default();
                let _ = view.update(cx, |this, cx| {
                    if let Some(scan) = &mut this.network_sharing {
                        scan.results = Some(results);
                        cx.notify();
                    }
                });
            }));
        }
    }

    fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        let page = {
            self.update_permissions();
            self.permissions.required_before(&page).unwrap_or(page)
        };
        self.page = page;
        #[cfg(target_os = "macos")]
        self.watch_permission_step(window, cx);
        self.error = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn engine_choices(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let min_height = if compact { 236.0 } else { 284.0 };
        let local_in_use = self.preferences.is_some()
            && self.engine.as_ref().is_some_and(|engine| engine.is_local());
        let mut local_action = Button::new(
            "setup-locally",
            if local_in_use {
                "Current engine"
            } else {
                "Set up locally"
            },
            ButtonStyle::Primary,
        );
        if !local_in_use {
            local_action = local_action
                .on_click(cx.listener(|this, _, window, cx| this.open(Page::Local, window, cx)));
        }
        let local = ChoiceCard {
            icon: Icon::Computer,
            title: "Set up locally",
            description: "Install the iii engine and Voice Worker on this computer.",
            detail: "",
            status: None,
            featured: true,
            min_height,
            action: local_action,
        };
        let remote = ChoiceCard {
            icon: Icon::Engine,
            title: "Address and port",
            description: "Connect to an iii engine on another computer.",
            detail: "",
            status: None,
            featured: false,
            min_height,
            action: Button::new("connect-engine", "Enter address", ButtonStyle::Secondary)
                .on_click(cx.listener(|this, _, window, cx| {
                    let form = RemoteForm::new(window, cx);
                    if let Some(EnginePreference::Remote { address }) =
                        this.preferences.as_ref().map(|saved| &saved.engine)
                        && let Ok((host, port)) = saved_endpoint_fields(address)
                    {
                        form.address
                            .update(cx, |input, cx| input.set_value(host, window, cx));
                        form.port.update(cx, |input, cx| {
                            input.set_value(port.to_string(), window, cx)
                        });
                    }
                    this.open(Page::Remote(form), window, cx);
                })),
        };
        let cloud = ChoiceCard {
            icon: Icon::Cloud,
            title: "iii Cloud",
            description: "Sign in and choose a Cloud Computer to process your voice.",
            detail: "",
            status: None,
            featured: false,
            min_height,
            action: Button::new("use-cloud", "Use iii Cloud", ButtonStyle::Secondary)
                .on_click(cx.listener(|this, _, window, cx| this.open_cloud(window, cx))),
        };

        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .gap(px(theme::GAP * 2.0))
                    .when(compact, |row| row.flex_col())
                    .child(div().flex().items_stretch().flex_1().min_w_0().child(local))
                    .child(
                        div()
                            .flex()
                            .items_stretch()
                            .flex_1()
                            .min_w_0()
                            .child(remote),
                    )
                    .child(div().flex().items_stretch().flex_1().min_w_0().child(cloud)),
            )
            .child(Notice {
                title: "One engine, all your devices",
                description: "Use the same engine from Soletrando on your other devices.",
            })
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let footer = div()
            .flex()
            .items_center()
            .gap(px(theme::GAP * 2.0))
            .flex_shrink_0()
            .min_h(px(72.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(rgb(theme::BORDER));
        if matches!(self.page, Page::Cloud) {
            return self.cloud_footer(footer, cx);
        }
        if matches!(self.page, Page::Engine) && self.job.is_none() {
            if self.preferences.is_some() {
                return footer.child(
                    div().w(px(120.)).child(
                        Button::new("back", "Back", ButtonStyle::Secondary)
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    ),
                );
            }
            return footer.justify_center().child(
                div()
                    .text_size(px(theme::SMALL))
                    .text_color(rgb(theme::MUTED))
                    .child("You can change engines in Settings."),
            );
        }
        let working = self.job.is_some() || self.capture.is_some();
        let (label, enabled) = self.primary();
        let mut primary = Button::new("next", label, ButtonStyle::Primary);
        if enabled && !working {
            primary = primary.on_click(cx.listener(|this, _, window, cx| this.advance(window, cx)));
        }

        footer
            .justify_between()
            .child(div().w(px(120.0)).children(
                (working || !matches!(self.page, Page::Settings)).then(|| {
                    Button::new(
                        "back",
                        if working { "Cancel" } else { "Back" },
                        ButtonStyle::Secondary,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
                }),
            ))
            .child(div().w(px(236.0)).child(primary))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let show_sidebar = viewport.width >= px(1000.0) && viewport.height >= px(580.0);
        let stack_choices = viewport.width < px(760.0);
        let engine_page = matches!(self.page, Page::Engine);
        let settings = matches!(self.page, Page::Settings);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.sync_network_sharing(cx);

        div()
            .id("setup")
            .key_context("Setup")
            .track_focus(&self.focus)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.back(window, cx)))
            .on_action(cx.listener(|this, _: &Dictate, window, cx| {
                if this.shortcut.is_none()
                    && (matches!(this.page, Page::Dictation)
                        || matches!(this.page, Page::Settings)
                            && this.settings_section == SettingsSection::Shortcut)
                {
                    this.toggle_capture(window, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::CANVAS))
            .text_color(rgb(theme::TEXT))
            .font_family(self.font.clone())
            .text_size(px(theme::BODY))
            .line_height(px(22.0))
            .child(if settings {
                self.desktop_settings(viewport.width >= px(920.), cx)
                    .into_any_element()
            } else {
                let screen = self.screen(stack_choices, cx);
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(show_sidebar, |row| {
                        row.child(sidebar(screen.step, viewport.height < px(720.)))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .px(px(theme::DESKTOP_MARGIN))
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(768.0))
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .id(screen.title)
                                            .role(gpui::Role::Group)
                                            .aria_label(screen.title)
                                            .flex_1()
                                            .min_h_0()
                                            .flex()
                                            .flex_col()
                                            .overflow_y_scroll()
                                            .pt(px(32.0))
                                            .pb(px(theme::INSET))
                                            .child(heading(
                                                screen.context,
                                                screen.title,
                                                screen.description,
                                                engine_page && !stack_choices,
                                                self.engine
                                                    .as_ref()
                                                    .filter(|engine| {
                                                        cfg!(target_os = "macos")
                                                            && !engine.is_local()
                                                            && screen.step != Step::Engine
                                                    })
                                                    .map(|engine| engine.destination()),
                                            ))
                                            .child(self.content(screen.content)),
                                    )
                                    .child(self.footer(cx)),
                            ),
                    )
                    .into_any_element()
            })
    }
}

fn heading(
    context: &'static str,
    title: &'static str,
    description: &'static str,
    spacious: bool,
    remote: Option<String>,
) -> Div {
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .pb(px(if spacious { 56.0 } else { 28.0 }))
        .gap(px(theme::GAP))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(theme::GAP))
                .child(eyebrow(context))
                .children(
                    remote.map(|address| Status::badge(format!("Engine: {address}"), theme::MUTED)),
                ),
        )
        .child(
            div()
                .text_size(px(theme::TITLE))
                .line_height(px(40.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().text_color(rgb(theme::SECONDARY)).child(description))
}

fn eyebrow(label: &'static str) -> Div {
    div()
        .text_size(px(theme::EYEBROW))
        .text_color(rgb(theme::MUTED))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

fn sidebar(step: Step, compact: bool) -> Div {
    div()
        .w(px(252.0))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .p(px(theme::INSET))
        .pt(px(32.0))
        .gap(px(if compact { 10.0 } else { 18.0 }))
        .bg(rgb(theme::SURFACE))
        .child(eyebrow("GET STARTED"))
        .child(
            div()
                .text_size(px(theme::TITLE))
                .line_height(px(36.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().child("Your voice."))
                .child(div().child("On every screen.")),
        )
        .child(steps(step, compact))
        .child(div().flex_1())
        .child(icon(Icon::Lock, 20.0, theme::MUTED))
        .child(
            div()
                .text_size(px(theme::SMALL))
                .text_color(rgb(theme::MUTED))
                .child("Choose where your audio is processed."),
        )
}

fn steps(step: Step, compact: bool) -> Div {
    let labels = [
        (Step::Engine, "Engine"),
        (Step::Microphone, "Microphone"),
        #[cfg(target_os = "macos")]
        (Step::Accessibility, "Accessibility"),
        (Step::Language, "Voice and language"),
        (Step::Model, "Model"),
        (Step::Dictation, "First dictation"),
    ];
    div()
        .mt(px(if compact { 8.0 } else { 32.0 }))
        .flex()
        .flex_col()
        .gap(px(if compact { 12.0 } else { 28.0 }))
        .children(
            labels
                .into_iter()
                .enumerate()
                .map(|(index, (item, label))| {
                    let (background, number, text) = if item == step {
                        (theme::TEXT, theme::ON_PRIMARY, theme::TEXT)
                    } else if item < step {
                        (theme::RAISED, theme::SUCCESS, theme::MUTED)
                    } else {
                        (theme::RAISED, theme::MUTED, theme::MUTED)
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .text_color(rgb(text))
                        .child(
                            div()
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(rgb(background))
                                .text_color(rgb(number))
                                .text_size(px(theme::SMALL))
                                .child(if item < step {
                                    "✓".into()
                                } else {
                                    (index + 1).to_string()
                                }),
                        )
                        .child(label)
                }),
        )
}
