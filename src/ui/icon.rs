use gpui::{Pixels, Point, canvas, prelude::*, px, rgb};

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Computer,
    Engine,
    Cloud,
    Lock,
    Info,
    Microphone,
    #[cfg(target_os = "macos")]
    Keyboard,
}

pub(crate) fn icon(icon: Icon, edge: f32, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let strokes: &[&[(f32, f32)]] = match icon {
                #[cfg(target_os = "macos")]
                Icon::Keyboard => &[
                    &[(2., 5.), (22., 5.), (22., 19.), (2., 19.), (2., 5.)],
                    &[(5., 9.), (7., 9.)],
                    &[(10., 9.), (12., 9.)],
                    &[(15., 9.), (18., 9.)],
                    &[(5., 12.), (7., 12.)],
                    &[(10., 12.), (12., 12.)],
                    &[(15., 12.), (18., 12.)],
                    &[(7., 15.), (17., 15.)],
                ],
                Icon::Microphone => &[
                    &[
                        (9.0, 3.0),
                        (15.0, 3.0),
                        (15.0, 12.0),
                        (12.0, 14.0),
                        (9.0, 12.0),
                        (9.0, 3.0),
                    ],
                    &[
                        (5.0, 10.0),
                        (5.0, 13.0),
                        (8.0, 17.0),
                        (16.0, 17.0),
                        (19.0, 13.0),
                        (19.0, 10.0),
                    ],
                    &[(12.0, 17.0), (12.0, 21.0)],
                ],
                Icon::Computer => &[
                    &[
                        (2.0, 3.5),
                        (22.0, 3.5),
                        (22.0, 16.5),
                        (2.0, 16.5),
                        (2.0, 3.5),
                    ],
                    &[(12.0, 16.5), (12.0, 21.0)],
                    &[(7.0, 21.0), (17.0, 21.0)],
                ],
                Icon::Engine => &[
                    &[
                        (3.0, 3.0),
                        (21.0, 3.0),
                        (21.0, 10.0),
                        (3.0, 10.0),
                        (3.0, 3.0),
                    ],
                    &[
                        (3.0, 14.0),
                        (21.0, 14.0),
                        (21.0, 21.0),
                        (3.0, 21.0),
                        (3.0, 14.0),
                    ],
                    &[(6.0, 6.5), (8.0, 6.5)],
                    &[(6.0, 17.5), (8.0, 17.5)],
                ],
                Icon::Cloud => &[&[
                    (6.0, 18.0),
                    (3.5, 17.0),
                    (2.5, 14.5),
                    (3.0, 12.0),
                    (5.5, 10.5),
                    (7.0, 7.0),
                    (10.5, 5.0),
                    (14.5, 5.5),
                    (17.5, 8.0),
                    (18.5, 10.5),
                    (21.0, 11.5),
                    (22.0, 14.0),
                    (21.0, 16.5),
                    (18.5, 18.0),
                    (6.0, 18.0),
                ]],
                Icon::Lock => &[
                    &[
                        (4.0, 10.0),
                        (20.0, 10.0),
                        (20.0, 22.0),
                        (4.0, 22.0),
                        (4.0, 10.0),
                    ],
                    &[
                        (8.0, 10.0),
                        (8.0, 5.0),
                        (11.0, 2.0),
                        (13.0, 2.0),
                        (16.0, 5.0),
                        (16.0, 10.0),
                    ],
                ],
                Icon::Info => &[
                    &[
                        (8.0, 2.0),
                        (16.0, 2.0),
                        (22.0, 8.0),
                        (22.0, 16.0),
                        (16.0, 22.0),
                        (8.0, 22.0),
                        (2.0, 16.0),
                        (2.0, 8.0),
                        (8.0, 2.0),
                    ],
                    &[(12.0, 10.0), (12.0, 17.0)],
                    &[(12.0, 6.5), (12.0, 7.5)],
                ],
            };
            let scale = edge / 24.0;
            let locate = |(x, y)| -> Point<Pixels> {
                bounds.origin + gpui::point(px(x * scale), px(y * scale))
            };
            let mut path = gpui::PathBuilder::stroke(px(1.7 * scale));
            for stroke in strokes {
                if let Some((first, rest)) = stroke.split_first() {
                    path.move_to(locate(*first));
                    for &point in rest {
                        path.line_to(locate(point));
                    }
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size(px(edge))
    .flex_shrink_0()
}
