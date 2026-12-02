use std::time::Duration;

use gpui::{Context, Div, Window, div, prelude::*, px, rgb};

use super::{
    Page, Setup,
    screens::{labeled, stack},
};
use crate::macos::{self, MicrophoneAccess, SetupPermissions};
use crate::ui::{Button, ButtonStyle, Icon, Status, icon, panel, theme};

impl SetupPermissions {
    pub(super) fn required_before(self, page: &Page) -> Option<Page> {
        match page {
            Page::Accessibility | Page::Language | Page::Model | Page::Dictation
                if !self.microphone_allowed() =>
            {
                Some(Page::Microphone)
            }
            Page::Language | Page::Model | Page::Dictation if !self.accessibility => {
                Some(Page::Accessibility)
            }
            _ => None,
        }
    }
}

impl Setup {
    pub(super) fn update_permissions(&mut self) -> bool {
        let access = SetupPermissions::current();
        if access == self.permissions {
            return false;
        }
        if !access.microphone_allowed() {
            self.microphone_tested = false;
        }
        self.permissions = access;
        true
    }

    pub(super) fn watch_permission_step(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !matches!(self.page, Page::Microphone | Page::Accessibility) {
            self.permission_watch = None;
            return;
        }
        if matches!(self.page, Page::Microphone)
            && self.permissions.microphone == MicrophoneAccess::NotDetermined
        {
            macos::request_microphone_access();
        }
        if self.permission_watch.is_some() {
            return;
        }
        let timer = cx.background_executor().clone();
        self.permission_watch = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                timer.timer(Duration::from_millis(500)).await;
                if view
                    .update_in(cx, |this, window, cx| {
                        if this.update_permissions() {
                            if let Some(required) = this.permissions.required_before(&this.page) {
                                this.open(required, window, cx);
                            } else {
                                cx.notify();
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    pub(super) fn accessibility_screen(&self, cx: &mut Context<Self>) -> Div {
        let allowed = self.permissions.accessibility;
        stack().child(permission_card(
            Icon::Keyboard,
            if allowed { "Accessibility access allowed" } else { "Accessibility access required" },
            if allowed { "Soletrando can insert text in other apps once setup is complete." }
            else { "macOS requires this permission to insert text in other apps." },
            if allowed { "Allowed" } else { "Required" },
            allowed,
        )).when(!allowed, |content| content.child(
            panel()
                .child(labeled("Enable Soletrando in System Settings",
                    "In Privacy & Security → Accessibility, turn on the switch next to Soletrando."))
                .child(div().w(px(202.)).child(
                    Button::new("open-accessibility-settings", "Open System Settings", ButtonStyle::Primary)
                        .on_click(cx.listener(|_, _, _, _| macos::request_key_access())),
                ))
                .child(div().border_t_1().border_color(rgb(theme::BORDER)).pt(px(16.))
                    .text_size(px(theme::SMALL)).text_color(rgb(theme::SECONDARY))
                    .child("Return here after granting access. Soletrando checks automatically."))
        ))
    }

    pub(super) fn microphone_permission_card(&self, cx: &mut Context<Self>) -> Div {
        let access = self.permissions.microphone;
        let (title, detail, status) = match access {
            MicrophoneAccess::Granted => (
                "Microphone access allowed",
                "Soletrando listens only when you start a recording.",
                "Allowed",
            ),
            MicrophoneAccess::NotDetermined => (
                "Allow microphone access",
                "Choose Allow in the macOS microphone prompt to test your input.",
                "Required",
            ),
            MicrophoneAccess::Denied => (
                "Microphone access required",
                "In Privacy & Security → Microphone, turn on Soletrando to test your input.",
                "Required",
            ),
            MicrophoneAccess::Restricted => (
                "Microphone access restricted",
                "Your Mac restricts microphone access. Contact your administrator to enable it.",
                "Restricted",
            ),
        };
        stack()
            .child(permission_card(
                Icon::Microphone,
                title,
                detail,
                status,
                access == MicrophoneAccess::Granted,
            ))
            .when(access == MicrophoneAccess::Denied, |content| {
                content.child(
                    div().w(px(202.)).child(
                        Button::new(
                            "open-microphone-settings",
                            "Open System Settings",
                            ButtonStyle::Primary,
                        )
                        .on_click(cx.listener(|_, _, _, _| macos::open_microphone_settings())),
                    ),
                )
            })
    }
}

fn permission_card(
    symbol: Icon,
    title: &'static str,
    detail: &'static str,
    status: &'static str,
    allowed: bool,
) -> Div {
    panel()
        .flex_row()
        .items_center()
        .child(icon(symbol, 28., theme::SECONDARY))
        .child(div().min_w_0().flex_1().child(labeled(title, detail)))
        .child(Status::badge(
            status,
            if allowed {
                theme::SUCCESS
            } else {
                theme::MUTED
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microphone_grant_enables_continue_before_audio_test_or_accessibility() {
        let access = SetupPermissions {
            microphone: MicrophoneAccess::Granted,
            accessibility: false,
        };
        assert!(access.microphone_allowed());
        assert!(access.required_before(&Page::Accessibility).is_none());
        assert!(!access.ready());
    }

    #[test]
    fn both_engine_routes_require_local_permissions_before_language_and_completion() {
        for mic in [
            MicrophoneAccess::NotDetermined,
            MicrophoneAccess::Denied,
            MicrophoneAccess::Restricted,
            MicrophoneAccess::Granted,
        ] {
            for accessibility in [false, true] {
                let access = SetupPermissions {
                    microphone: mic,
                    accessibility,
                };
                for page in [
                    Page::Engine,
                    Page::Local,
                    Page::Confirm,
                    Page::Microphone,
                    Page::Settings,
                ] {
                    assert!(access.required_before(&page).is_none());
                }
                assert_eq!(
                    matches!(
                        access.required_before(&Page::Accessibility),
                        Some(Page::Microphone)
                    ),
                    mic != MicrophoneAccess::Granted
                );
                for destination in [Page::Language, Page::Model, Page::Dictation] {
                    let missing = access.required_before(&destination);
                    if mic != MicrophoneAccess::Granted {
                        assert!(matches!(missing, Some(Page::Microphone)));
                    } else if !accessibility {
                        assert!(matches!(missing, Some(Page::Accessibility)));
                    } else {
                        assert!(missing.is_none());
                    }
                }
                assert_eq!(
                    access.ready(),
                    mic == MicrophoneAccess::Granted && accessibility
                );
            }
        }
    }
}
