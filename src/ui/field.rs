use gpui::{App, Entity, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_kit::component::input::{Input, InputState};

use super::theme;

#[derive(IntoElement)]
pub(crate) struct Field {
    pub(crate) label: &'static str,
    pub(crate) hint: &'static str,
    pub(crate) input: Entity<InputState>,
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let input = Input::new(&self.input)
            .w_full()
            .px(px(16.0))
            .text_size(px(theme::BODY));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(theme::GAP))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(self.label))
            .child(Styled::h(input, px(theme::CONTROL_HEIGHT)))
            .child(
                div()
                    .text_color(rgb(theme::SECONDARY))
                    .text_size(px(theme::SMALL))
                    .child(self.hint),
            )
    }
}
