//! Small reusable GPUI controls shared by the screens.
//!
//! The recipes follow the desktop Antiquarian Glass material decision (Q22):
//! dark translucent leather chrome, **opaque vellum sheets** with tooled inner
//! frames and page-stack edge shadows, lamplit translucent dialogs, and solid
//! aged-parchment controls with wax-seal primaries and brass hairlines.

use gpui::prelude::*;
use gpui::{
    div, px, rgb, rgba, BoxShadow, Div, FocusHandle, FontWeight, Role, SharedString, Stateful,
    StyleRefinement, Toggled,
};

use super::theme::{self, Look};

pub type Button = Stateful<Div>;

/// Wires a stateful control into keyboard focus: it becomes a tab stop, exposes
/// an accessible role/label, and draws a visible focus ring only for keyboard
/// navigation (GPUI's focus-visible behaviour).
pub trait FocusableControl: Sized {
    fn control_focus(
        self,
        handle: &FocusHandle,
        label: impl Into<SharedString>,
        role: Role,
    ) -> Self;
}

impl FocusableControl for Stateful<Div> {
    fn control_focus(
        self,
        handle: &FocusHandle,
        label: impl Into<SharedString>,
        role: Role,
    ) -> Self {
        self.track_focus(handle)
            .tab_stop(true)
            .role(role)
            .aria_label(label)
            .focus_visible(|style: StyleRefinement| {
                style
                    .border_color(theme::focus_border())
                    .shadow(theme::focus_ring())
            })
    }
}

// ---- Chrome (dark leather-glass) -------------------------------------------

/// A quiet button placed on dark chrome: translucent warm highlight, brass
/// hairline and cream text.
pub fn chrome_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    look: Look,
) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(look.chrome_button_fill())
        .border_1()
        .border_color(look.chrome_border())
        .text_color(rgb(theme::CREAM))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |style| {
            style
                .bg(look.chrome_button_hover())
                .border_color(rgb(theme::BRASS_LIGHT))
        })
        .child(label)
}

/// A Tier 1 chrome top bar: dark leather-glass with a brass bottom hairline.
pub fn top_bar(look: Look) -> Div {
    div()
        .w_full()
        .bg(look.chrome_fill())
        .border_b_1()
        .border_color(look.chrome_border())
        .shadow(look.chrome_shadow())
}

/// Screen title on dark chrome (24 / 600, cream).
pub fn chrome_title(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::CREAM))
        .child(text)
}

/// Small muted meta text on dark chrome (12 / 400, muted cream).
pub fn chrome_meta(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(12.0))
        .text_color(rgb(theme::CREAM_MUTED))
        .child(text)
}

/// Uppercase section label on dark chrome (10 / 600, brass light).
pub fn chrome_eyebrow(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::BRASS_LIGHT))
        .child(text)
}

// ---- Vellum buttons and chips ----------------------------------------------

/// A quiet secondary button on vellum: lifted aged parchment, sepia ink and a
/// brass hairline.
pub fn ghost_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(theme::ghost_fill())
        .border_1()
        .border_color(theme::ghost_border())
        .shadow(theme::ghost_shadow())
        .text_color(rgb(theme::ON_SURFACE))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(theme::ghost_fill_hover())
                .border_color(rgb(theme::BRASS_LIGHT))
        })
        .active(|style| style.opacity(0.86))
        .child(label)
}

/// The primary action button: wax-seal oxblood with cream text and a warm glow.
pub fn primary_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(theme::primary_fill())
        .border_1()
        .border_color(theme::primary_border())
        .shadow(theme::primary_shadow())
        .text_color(rgb(theme::CREAM))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(theme::primary_fill_hover()))
        .active(|style| style.bg(rgb(theme::WAX_SEAL_DEEP)))
        .child(label)
}

/// A clearly destructive action: deep crimson gradient with cream text.
pub fn danger_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(theme::danger_fill())
        .border_1()
        .border_color(theme::danger_border())
        .shadow(theme::danger_shadow())
        .text_color(rgb(theme::CREAM))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(theme::danger_fill_hover()))
        .active(|style| style.bg(rgb(theme::DANGER_DEEP)))
        .child(label)
}

/// A quiet destructive trigger (Delete/Discard/Uninstall/Clear): rose parchment
/// with crimson ink so it reads as destructive without competing with the
/// screen's primary action.
pub fn ghost_danger_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(theme::danger_ghost_fill())
        .border_1()
        .border_color(theme::danger_ghost_border())
        .shadow(theme::ghost_shadow())
        .text_color(rgb(theme::DANGER_INK))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(theme::danger_ghost_fill_hover())
                .border_color(rgb(theme::ERROR_CRIMSON))
        })
        .active(|style| style.opacity(0.88))
        .child(label)
}

/// An unavailable action. The fill/ink pair stays above WCAG AA (never faded
/// with opacity); callers pair it with a visible reason line.
pub fn disabled_button(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px_3()
        .py(px(6.0))
        .rounded(px(10.0))
        .bg(theme::disabled_fill())
        .border_1()
        .border_color(theme::disabled_border())
        .text_color(rgb(theme::SEPIA_MUTED))
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_not_allowed()
        .child(label)
}

/// A real boolean switch: a labelled track with a brass-on knob. Use instead of
/// a chip for on/off preferences; exposes the accessible Switch role and
/// checked state.
pub fn switch(id: impl Into<SharedString>, on: bool, look: Look) -> Button {
    let id: SharedString = id.into();
    let track = if on {
        theme::chip_selected_fill()
    } else {
        theme::opaque(0x00D8_C9AD)
    };
    let knob_offset = if on { 16.0 } else { 0.0 };
    div()
        .id(id)
        .role(Role::Switch)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .w(px(38.0))
        .h(px(22.0))
        .flex()
        .flex_row()
        .items_center()
        .px(px(3.0))
        .rounded_full()
        .bg(track)
        .border_1()
        .border_color(if on {
            theme::ink(theme::BRASS_LIGHT)
        } else {
            look.vellum_border_strong()
        })
        .cursor_pointer()
        .hover(move |style| style.border_color(rgb(theme::BRASS_LIGHT)))
        .child(
            div()
                .ml(px(knob_offset))
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .bg(if on {
                    theme::opaque(theme::ESPRESSO)
                } else {
                    theme::opaque(theme::PARCHMENT_LIGHT)
                })
                .border_1()
                .border_color(theme::ghost_border())
                .shadow(theme::ghost_shadow()),
        )
}

/// A compact chip for tabs/providers/prompts. Unselected chips are opaque
/// lifted parchment; the selected chip is brushed brass with espresso text.
pub fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, selected: bool) -> Button {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    div()
        .id(id)
        .px(px(11.0))
        .py(px(4.0))
        .rounded_full()
        .bg(if selected {
            theme::chip_selected_fill()
        } else {
            theme::chip_fill()
        })
        .border_1()
        .border_color(if selected {
            theme::ink(theme::BRASS_LIGHT)
        } else {
            theme::chip_border()
        })
        .when(selected, |this| this.shadow(theme::chip_selected_shadow()))
        .text_color(if selected {
            rgb(theme::ESPRESSO)
        } else {
            rgb(theme::ON_SURFACE_VARIANT)
        })
        .text_size(px(12.0))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .hover(move |style| {
            if selected {
                style.bg(theme::chip_selected_fill())
            } else {
                style
                    .bg(theme::chip_fill_hover())
                    .border_color(rgb(theme::BRASS))
            }
        })
        .active(|style| style.opacity(0.88))
        .child(label)
}

/// A small status/price badge: solid pastel parchment with a brass hairline.
pub fn badge(label: impl Into<SharedString>, bg: u32, fg: u32) -> Div {
    let label: SharedString = label.into();
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgba(0xB589_3F59))
        .text_color(rgb(fg))
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

// ---- Tier 2 vellum containers ----------------------------------------------

/// The inner tooled frame of a vellum sheet: a double brass rule inset from the
/// deckle edge, like blind-tooled leather and ruled paper.
pub fn tooling_frame(look: Look, radius: f32) -> Div {
    div()
        .absolute()
        .top(px(5.0))
        .left(px(5.0))
        .right(px(5.0))
        .bottom(px(5.0))
        .rounded(px((radius - 4.0).max(4.0)))
        .border_1()
        .border_color(theme::tooling_rule(look))
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(3.0))
                .right(px(3.0))
                .bottom(px(3.0))
                .rounded(px((radius - 8.0).max(2.0)))
                .border_1()
                .border_color(look.vellum_border_soft()),
        )
}

fn vellum_sheet(look: Look, radius: f32, strong: bool) -> Div {
    let fill = if strong {
        look.vellum_fill_strong()
    } else {
        look.vellum_fill()
    };
    div()
        .relative()
        .rounded(px(radius))
        .bg(fill)
        .border_1()
        .border_color(look.vellum_border())
        .shadow(look.vellum_shadow())
        .text_color(rgb(theme::ON_SURFACE))
}

/// An opaque vellum content sheet (Q22): warm paper gradient, brass hairline,
/// inner tooling frame and visible page-stack edge shadows.
pub fn card(look: Look) -> Div {
    vellum_sheet(look, 18.0, false)
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .child(tooling_frame(look, 18.0))
}

/// A raised vellum sheet used inside screens.
pub fn panel_card(look: Look) -> Div {
    vellum_sheet(look, 18.0, true)
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .child(tooling_frame(look, 18.0))
}

/// A near-opaque parchment row for scrolling lists (documents, chats, remote
/// items, skills). Rows never use translucent glass over the backdrop.
pub fn vellum_row(look: Look) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .rounded(px(14.0))
        .bg(look.row_fill())
        .border_1()
        .border_color(look.row_border())
        .shadow(look.row_shadow())
        .text_color(rgb(theme::ON_SURFACE))
}

/// An inset parchment well (excerpt context card, prompt editor).
pub fn inset_card(look: Look) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .rounded(px(14.0))
        .bg(look.inset_fill())
        .border_1()
        .border_color(look.vellum_border())
        .shadow(vec![
            BoxShadow::new(px(0.0), px(1.0), rgba(0x2A1B_122E).into())
                .blur_radius(px(3.0))
                .inset(),
            BoxShadow::new(px(0.0), px(1.0), rgba(0x160C_0726).into()).blur_radius(px(4.0)),
        ])
        .text_color(rgb(theme::ON_SURFACE))
}

/// A Tier 3 lamplit vellum overlay for dialogs, confirmation banners and
/// floating notices. Dialogs keep the warm translucency reserved for chrome.
pub fn overlay_card(look: Look) -> Div {
    vellum_sheet_dialog(look)
        .flex()
        .flex_col()
        .gap_2()
        .rounded(px(16.0))
        .bg(look.overlay_fill())
        .border_1()
        .border_color(look.overlay_border())
        .shadow(look.overlay_shadow())
        .child(tooling_frame(look, 16.0))
}

fn vellum_sheet_dialog(_look: Look) -> Div {
    div().relative()
}

/// Chat-panel composer footer strip: stronger vellum with a brass top hairline.
pub fn footer_strip(look: Look) -> Div {
    div()
        .w_full()
        .bg(look.footer_fill())
        .border_t_1()
        .border_color(look.vellum_border())
}

// ---- Typography ------------------------------------------------------------

/// Small uppercase section label on vellum (10 / 600, muted sepia).
pub fn eyebrow(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::ON_SURFACE_VARIANT))
        .child(text)
}

/// Small muted meta text on vellum (12 / 400, muted sepia).
pub fn meta(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(12.0))
        .text_color(rgb(theme::ON_SURFACE_VARIANT))
        .child(text)
}

// ---- Notices ---------------------------------------------------------------

/// Inline lamplit-vellum notice line. Errors use a rose parchment with crimson
/// ink and border so they stay legible on both the desk and vellum panels.
pub fn notice(text: &str, error: bool, look: Look) -> Div {
    let base = div()
        .w_full()
        .px_3()
        .py(px(8.0))
        .rounded(px(12.0))
        .border_1()
        .shadow(look.vellum_shadow_sm())
        .text_size(px(12.0));
    if error {
        base.bg(rgb(theme::ERROR_CONTAINER))
            .border_color(rgba(0x8C2F_2F99))
            .text_color(rgb(theme::ON_ERROR_CONTAINER))
            .child(text.to_owned())
    } else {
        base.bg(look.overlay_fill())
            .border_color(look.overlay_border())
            .text_color(rgb(theme::SEPIA_INK))
            .child(text.to_owned())
    }
}
