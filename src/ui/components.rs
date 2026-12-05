use gpui::{
    App, ClickEvent, Div, ElementId, FontWeight, IntoElement, SharedString, Window, div,
    prelude::*, px, rgb,
};

use super::{Icon, icon, theme};

#[derive(Clone, Copy)]
pub(crate) enum ButtonStyle {
    Primary,
    Secondary,
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct Button {
    id: ElementId,
    label: SharedString,
    style: ButtonStyle,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub(crate) fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        style: ButtonStyle,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            style,
            on_click: None,
        }
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (background, foreground, border, hover) = match (self.style, self.on_click.is_some()) {
            (_, false) => (theme::RAISED, theme::MUTED, theme::BORDER, theme::RAISED),
            (ButtonStyle::Primary, true) => (theme::TEXT, theme::ON_PRIMARY, theme::TEXT, 0xdddddd),
            (ButtonStyle::Secondary, true) => {
                (theme::RAISED, theme::TEXT, theme::BORDER, theme::SELECTED)
            }
        };
        let button = gpui_kit::base::Button::new(self.id)
            .accessibility_label(self.label.clone())
            .disabled(self.on_click.is_none())
            .w_full()
            .h(px(theme::CONTROL_HEIGHT))
            .flex_shrink_0()
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::CONTROL_RADIUS))
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(background))
            .text_color(rgb(foreground))
            .text_size(px(theme::BODY))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.label);

        let button = match self.on_click {
            Some(handler) => button
                .cursor_pointer()
                .hover(move |style| style.bg(rgb(hover)))
                .focus(|style| style.border_2().border_color(rgb(theme::MUTED)))
                .on_click(handler),
            None => button,
        };
        div().w_full().flex().child(button.flex_1())
    }
}

pub(crate) fn panel() -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .p(px(theme::INSET))
        .gap(px(theme::GAP * 2.0))
        .bg(rgb(theme::SURFACE))
        .border_1()
        .border_color(rgb(theme::BORDER))
        .rounded(px(theme::CARD_RADIUS))
}

#[derive(IntoElement)]
pub(crate) struct Status(pub(crate) &'static str);

impl RenderOnce for Status {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        Self::badge(self.0, theme::MUTED)
    }
}

impl Status {
    pub(crate) fn badge(label: impl Into<SharedString>, color: u32) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(theme::GAP))
            .flex_shrink_0()
            .h(px(28.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .bg(rgb(theme::RAISED))
            .text_size(px(theme::SMALL))
            .text_color(rgb(color))
            .child(div().size(px(6.0)).rounded_full().bg(rgb(color)))
            .child(label.into())
    }
}

#[derive(IntoElement)]
pub(crate) struct ChoiceCard {
    pub(crate) icon: Icon,
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
    pub(crate) detail: &'static str,
    pub(crate) status: Option<Status>,
    pub(crate) featured: bool,
    pub(crate) min_height: f32,
    pub(crate) action: Button,
}

impl RenderOnce for ChoiceCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        panel()
            .relative()
            .min_h(px(self.min_height))
            .pb(px(theme::INSET + theme::CONTROL_HEIGHT + theme::GAP * 2.0))
            .when(self.featured, |card| card.bg(rgb(theme::SELECTED)))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(theme::GAP))
                    .child(
                        div()
                            .size(px(theme::CONTROL_HEIGHT))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(theme::CONTROL_RADIUS))
                            .bg(rgb(theme::RAISED))
                            .child(icon(self.icon, 24.0, theme::TEXT)),
                    )
                    .children(self.status),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::GAP))
                    .child(
                        div()
                            .text_size(px(theme::SUBTITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .text_color(rgb(theme::SECONDARY))
                            .child(self.description),
                    ),
            )
            .when(!self.detail.is_empty(), |card| {
                card.child(div().text_color(rgb(theme::SECONDARY)).child(self.detail))
            })
            .child(
                div()
                    .absolute()
                    .left(px(theme::INSET))
                    .right(px(theme::INSET))
                    .bottom(px(theme::INSET))
                    .child(self.action),
            )
    }
}

#[derive(IntoElement)]
pub(crate) struct Notice {
    pub(crate) title: &'static str,
    pub(crate) description: &'static str,
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        panel()
            .flex_shrink_0()
            .flex_row()
            .items_start()
            .px(px(16.0))
            .py(px(14.0))
            .child(icon(Icon::Info, 20.0, theme::SECONDARY))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_color(rgb(theme::SECONDARY))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(self.title))
                    .child(div().text_size(px(theme::SMALL)).child(self.description)),
            )
    }
}
