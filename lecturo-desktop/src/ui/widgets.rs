//! Small reusable GPUI controls shared by the screens.

use gpui::prelude::*;
use gpui::{div, px, rgb, Div, FontWeight, SharedString, Stateful};

use super::theme::*;

pub type Button = Stateful<Div>;

/// A quiet secondary button (surfaceContainer, ink text).
pub fn ghost_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded_md()
        .bg(rgb(SURFACE_CONTAINER))
        .text_color(rgb(ON_SURFACE))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(rgb(SURFACE_HIGH)))
        .child(label)
}

/// The primary action button (primary fill, white text).
pub fn primary_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded_md()
        .bg(rgb(PRIMARY))
        .text_color(rgb(WHITE))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x0056_438C)))
        .child(label)
}

/// A compact chip for tabs/providers/prompts.
pub fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, selected: bool) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .rounded_full()
        .bg(if selected {
            rgb(PRIMARY)
        } else {
            rgb(SURFACE_CONTAINER)
        })
        .text_color(if selected {
            rgb(WHITE)
        } else {
            rgb(ON_SURFACE_VARIANT)
        })
        .text_size(px(12.0))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .hover(|style| {
            if selected {
                style.bg(rgb(PRIMARY))
            } else {
                style.bg(rgb(SURFACE_HIGH))
            }
        })
        .child(label)
}

/// A small status/price badge.
pub fn badge(label: impl Into<SharedString>, bg: u32, fg: u32) -> Div {
    let label: SharedString = label.into();
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

/// A white content card with the outline hairline.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(px(16.0))
        .bg(rgb(SURFACE_CONTAINER))
        .border_1()
        .border_color(rgb(OUTLINE_VARIANT))
}

/// A raised white panel used inside screens.
pub fn panel_card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(16.0))
        .bg(rgb(WHITE))
        .border_1()
        .border_color(rgb(OUTLINE_VARIANT))
}

/// Section title (20 / 600).
pub fn screen_title(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ON_SURFACE))
        .child(text)
}

/// Small muted meta text (12 / 400).
pub fn meta(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(12.0))
        .text_color(rgb(ON_SURFACE_VARIANT))
        .child(text)
}

/// Inline notice line. Errors use the error container.
pub fn notice(text: &str, error: bool) -> Div {
    let base = div()
        .w_full()
        .px_3()
        .py(px(6.0))
        .rounded_md()
        .text_size(px(12.0));
    if error {
        base.bg(rgb(ERROR_CONTAINER))
            .text_color(rgb(ON_ERROR_CONTAINER))
            .child(text.to_owned())
    } else {
        base.bg(rgb(SURFACE_CONTAINER))
            .text_color(rgb(ON_SURFACE_VARIANT))
            .child(text.to_owned())
    }
}
