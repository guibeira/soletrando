use std::time::Duration;

use gpui::{App, Div, FontWeight, IntoElement, Window, div, prelude::*, px, relative, rgb};

use super::{Icon, icon, theme};

#[derive(IntoElement)]
pub(crate) struct Progress {
    pub(crate) label: &'static str,
    pub(crate) completed: u64,
    pub(crate) total: u64,
}

impl Progress {
    fn fraction(&self) -> Option<f32> {
        (self.total != 0).then(|| self.completed.min(self.total) as f32 / self.total as f32)
    }
}

impl RenderOnce for Progress {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let progress = self.fraction();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(theme::GAP))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap(px(theme::GAP * 2.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.label))
                    .child(
                        div()
                            .text_color(rgb(theme::SECONDARY))
                            .child(progress.map_or_else(
                                || "Preparing".to_owned(),
                                |value| format!("{:.0}%", value * 100.0),
                            )),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .overflow_hidden()
                    .rounded_full()
                    .bg(rgb(theme::SELECTED))
                    .when_some(progress, |track, value| {
                        track.child(
                            div()
                                .h_full()
                                .w(relative(value))
                                .rounded_full()
                                .bg(rgb(theme::TEXT)),
                        )
                    }),
            )
    }
}

#[derive(IntoElement)]
pub(crate) enum RecordingIndicator {
    Listening {
        elapsed: Duration,
        levels: [u8; 12],
        hint: String,
    },
    Transcribing,
}

fn symbol(shape: Icon, color: u32) -> Div {
    div()
        .size(px(26.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgb(color))
        .child(icon(shape, 14.0, theme::ON_PRIMARY))
}

impl RenderOnce for RecordingIndicator {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let pill = div()
            .flex()
            .items_center()
            .gap(px(theme::GAP))
            .flex_shrink_0()
            .min_h(px(46.0))
            .px(px(10.0))
            .rounded_full()
            .bg(rgb(theme::RAISED))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .text_color(rgb(theme::TEXT))
            .text_size(px(theme::SMALL));

        match self {
            Self::Listening {
                elapsed,
                levels,
                hint,
            } => {
                let seconds = elapsed.as_secs();
                pill.child(symbol(Icon::Microphone, theme::RECORDING))
                    .child("Listening")
                    .child(waveform(levels))
                    .child(div().text_color(rgb(theme::SECONDARY)).child(format!(
                        "{}:{:02}",
                        seconds / 60,
                        seconds % 60
                    )))
                    .child(div().h(px(18.0)).w(px(1.0)).bg(rgb(theme::BORDER)))
                    .child(div().text_color(rgb(theme::SECONDARY)).child(hint))
            }
            Self::Transcribing => pill
                .child(symbol(Icon::Engine, theme::TEXT))
                .child("Transcribing…"),
        }
    }
}

fn waveform(levels: [u8; 12]) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(22.0))
        .gap(px(3.0))
        .children(levels.map(|level| {
            div()
                .w(px(3.0))
                .h(px(f32::from(level.clamp(3, 22))))
                .rounded_full()
                .bg(rgb(theme::TEXT))
        }))
}

#[cfg(test)]
mod tests {
    use super::Progress;

    #[test]
    fn unknown_total_has_no_fraction() {
        assert_eq!(
            Progress {
                label: "Download",
                completed: 12,
                total: 0
            }
            .fraction(),
            None
        );
    }

    #[test]
    fn reported_progress_cannot_exceed_the_track() {
        assert_eq!(
            Progress {
                label: "Download",
                completed: u64::MAX,
                total: 100
            }
            .fraction(),
            Some(1.0)
        );
    }
}
