use gpui::{Context, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};

use crate::audio::VoiceHistory;
use crate::ui::{FloatingIndicator, Progress, panel, theme};

pub(crate) struct Preview;

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let indicators = [
            (
                "Listening · quiet",
                FloatingIndicator::Listening {
                    history: VoiceHistory::default(),
                },
            ),
            (
                "Listening · speech",
                FloatingIndicator::Listening {
                    history: VoiceHistory([
                        91, 95, 110, 144, 180, 215, 240, 244, 224, 198, 175, 151, 129, 114, 96, 84,
                        72, 79, 81, 100, 112, 151, 172, 164, 146, 120, 99, 85, 72, 61,
                    ]),
                },
            ),
            ("Engine offline", FloatingIndicator::EngineOffline),
        ];

        div()
            .id("component-preview")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(theme::CANVAS))
            .text_color(rgb(theme::TEXT))
            .font_family(theme::body_font(cx))
            .text_size(px(theme::BODY))
            .line_height(px(22.0))
            .p(px(theme::DESKTOP_MARGIN))
            .child(
                div()
                    .w_full()
                    .max_w(px(768.0))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(px(theme::INSET))
                    .child(
                        div()
                            .text_size(px(theme::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Component preview"),
                    )
                    .child(
                        panel()
                            .child(Progress {
                                label: "Installing speech components",
                                completed: 3,
                                total: 5,
                            })
                            .child(Progress {
                                label: "Whisper Small · Multilingual",
                                completed: 302,
                                total: 488,
                            })
                            .child(Progress {
                                label: "Checking the speech service",
                                completed: 0,
                                total: 0,
                            }),
                    )
                    .child(
                        panel()
                            .items_start()
                            .child(
                                div()
                                    .text_size(px(theme::SUBTITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Floating indicator"),
                            )
                            .children(indicators.map(|(label, indicator)| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(theme::GAP))
                                    .child(indicator.frame(0.14))
                                    .child(label)
                            })),
                    ),
            )
    }
}
