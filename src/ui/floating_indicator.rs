use std::f32::consts::{PI, TAU};

use gpui::{
    BorderStyle, Bounds, IntoElement, PathBuilder, Pixels, Point, Size, Window, canvas, point,
    prelude::*, px, quad, rgb, rgba, size,
};

use crate::audio::VoiceHistory;

pub(crate) const INDICATOR_SIZE: Size<Pixels> = size(px(132.), px(38.));

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum FloatingIndicator {
    Listening { history: VoiceHistory },
    EngineOffline,
}

impl FloatingIndicator {
    pub(crate) fn shows_motion(self) -> bool {
        matches!(self, Self::Listening { history } if history.has_signal())
    }

    pub(crate) fn frame(self, elapsed: f32) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| paint(self, window, bounds, elapsed),
        )
        .w(INDICATOR_SIZE.width)
        .h(INDICATOR_SIZE.height)
        .flex_shrink_0()
    }
}

fn paint(state: FloatingIndicator, window: &mut Window, bounds: Bounds<Pixels>, elapsed: f32) {
    let (face, rim) = match state {
        FloatingIndicator::Listening { .. } => (0x101514, 0x2e4238),
        FloatingIndicator::EngineOffline => (0x1a1112, 0x402629),
    };
    window.paint_quad(quad(
        bounds,
        px(19.),
        rgb(face),
        px(1.),
        rgb(rim),
        BorderStyle::Solid,
    ));

    if let FloatingIndicator::Listening { history } = state {
        for ribbon in RIBBONS {
            ribbon.paint(window, bounds.origin, &history, elapsed);
        }
    } else {
        let start = bounds.origin + point(px(10.), px(19.5));
        let mut trace = PathBuilder::stroke(px(1.));
        trace.move_to(start);
        trace.line_to(start + point(px(112.), px(0.)));
        if let Ok(path) = trace.build() {
            window.paint_path(path, rgba(0xd58185f2));
        }
    }
}

struct Ribbon {
    phase: f32,
    delay: f32,
    color: u32,
}

// Contours are ordered back to front to match the Penpot component.
const RIBBONS: [Ribbon; 3] = [
    Ribbon {
        phase: -1.15,
        delay: 0.085,
        color: 0x397d659e,
    },
    Ribbon {
        phase: 0.75,
        delay: 0.02,
        color: 0x77b6978c,
    },
    Ribbon {
        phase: 0.,
        delay: 0.,
        color: 0xc0e9d2f0,
    },
];

const POINTS: usize = 33;

impl Ribbon {
    fn paint(
        &self,
        window: &mut Window,
        origin: Point<Pixels>,
        history: &VoiceHistory,
        elapsed: f32,
    ) {
        let mut upper = [origin; POINTS];
        let mut lower = [origin; POINTS];
        let recent = history.level_at(self.delay);
        for index in 0..POINTS {
            let fraction = index as f32 / (POINTS - 1) as f32;
            let age = 0.48 * (1. - fraction) + self.delay;
            let energy = (0.36 * recent + 0.64 * history.level_at(age)).powf(0.76);
            let edge = (PI * fraction).sin().max(0.).powf(0.86);
            let phase = TAU * (2.12 * fraction - 1.65 * elapsed) + self.phase;
            let center = 19.
                + (edge * energy * (8.3 * phase.sin() + 2.8 * (1.67 * phase - 0.78).sin()))
                    .clamp(-13., 13.);
            let depth = edge * (0.38 + 4.45 * energy) * (1. + 0.22 * (phase + self.phase).cos());
            let x = 10. + 112. * fraction;
            upper[index] += point(px(x), px(center - depth));
            lower[POINTS - 1 - index] += point(px(x), px(center + depth));
        }

        let mut path = PathBuilder::fill();
        path.move_to(upper[0]);
        append_curve(&mut path, &upper);
        path.line_to(lower[0]);
        append_curve(&mut path, &lower);
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgba(self.color));
        }
    }
}

fn append_curve(path: &mut PathBuilder, points: &[Point<Pixels>; POINTS]) {
    for index in 0..POINTS - 1 {
        let previous = points[index.saturating_sub(1)];
        let start = points[index];
        let end = points[index + 1];
        let following = points[(index + 2).min(POINTS - 1)];
        let start_tangent = end - previous;
        let end_tangent = following - start;
        path.cubic_bezier_to(
            end,
            start + point(start_tangent.x / 6., start_tangent.y / 6.),
            end - point(end_tangent.x / 6., end_tangent.y / 6.),
        );
    }
}
