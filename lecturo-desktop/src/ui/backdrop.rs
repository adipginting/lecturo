//! Procedural antiquarian desk backdrop and paper grain.
//!
//! The backdrop is a static, layered composition: a deep espresso/oxblood/
//! forest base gradient, soft candle and bookcloth light pools painted with
//! blurred shadows, a vignette, and deterministic grain/fibre speckles drawn
//! through the low-level paint API. No bitmap assets are used. GPUI 0.3 has no
//! backdrop-filter, so the desktop commits to the Q22 material decision: content
//! surfaces are opaque vellum sheets with tooling and page-stack shadows, and
//! only the leather chrome (nav rail, top bars, status strip) and lamplit
//! dialogs float translucently over this desk.

use gpui::prelude::*;
use gpui::{
    canvas, div, fill, linear_color_stop, linear_gradient, point, px, rgba, size, Bounds,
    BoxShadow, Div,
};

use super::theme::{self, Look};

fn gradient_stop(color: u32, percentage: f32) -> gpui::LinearColorStop {
    linear_color_stop(rgba(color), percentage)
}

/// Packs an opaque palette colour with an alpha byte into an RGBA literal.
fn glow(color: u32, alpha: u8) -> u32 {
    ((color & 0x00FF_FFFF) << 8) | alpha as u32
}

/// A soft light pool rendered as a transparent ellipse with a blurred shadow.
/// `anchor` holds the optional left/right/top/bottom insets and `diameter` the
/// ellipse width and height.
fn light_pool(
    anchor: (Option<f32>, Option<f32>, Option<f32>, Option<f32>),
    diameter: (f32, f32),
    glow: u32,
    blur: f32,
) -> Div {
    let (left, right, top, bottom) = anchor;
    let (width, height) = diameter;
    let mut pool = div()
        .absolute()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .shadow(vec![
            BoxShadow::new(px(0.0), px(0.0), rgba(glow).into()).blur_radius(px(blur))
        ]);
    if let Some(left) = left {
        pool = pool.left(px(left));
    }
    if let Some(right) = right {
        pool = pool.right(px(right));
    }
    if let Some(top) = top {
        pool = pool.top(px(top));
    }
    if let Some(bottom) = bottom {
        pool = pool.bottom(px(bottom));
    }
    pool
}

/// Paints the static candlelit library desk behind the whole window.
pub fn render_backdrop(look: Look) -> Div {
    let root = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .bg(gpui::rgb(theme::BACKDROP_BASE));
    if !look.is_glass() {
        // Reduced transparency: a solid leather desk, no grain or gradients.
        return root.bg(gpui::rgb(theme::BACKDROP_SOLID));
    }

    root
        // Base direction: warm espresso upper-left into a deeper umber lower-right.
        // The desk stays warm; forest bookcloth is only a faint note at the edge.
        .bg(linear_gradient(
            150.0,
            linear_color_stop(gpui::rgb(0x002A_1A12), 0.0),
            linear_color_stop(gpui::rgb(0x0022_1610), 1.0),
        ))
        // Oxblood leather wash from the upper-right corner.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(linear_gradient(
                    30.0,
                    gradient_stop(glow(theme::OXBLOOD, 0x59), 0.0),
                    gradient_stop(glow(theme::OXBLOOD, 0x00), 1.0),
                )),
        )
        // Warm sheen along the top edge, like light catching a leather grain.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(linear_gradient(
                    180.0,
                    gradient_stop(glow(theme::CREAM, 0x1F), 0.0),
                    gradient_stop(glow(theme::CREAM, 0x00), 1.0),
                )),
        )
        // Candle / lamplight pool above and right of the content.
        .child(light_pool(
            (None, Some(60.0), Some(-270.0), None),
            (960.0, 600.0),
            0xD9A0_5266,
            190.0,
        ))
        // Oxblood pool on the left behind the rail and content edge.
        .child(light_pool(
            (Some(-220.0), None, Some(90.0), None),
            (720.0, 720.0),
            glow(theme::OXBLOOD, 0x99),
            210.0,
        ))
        // A small, low-alpha forest bookcloth note tucked into the lower-right
        // corner; it must never read as a green glow behind cards.
        .child(light_pool(
            (None, Some(-260.0), None, Some(-300.0)),
            (520.0, 520.0),
            glow(theme::FOREST, 0x33),
            220.0,
        ))
        // Russet leather pool in the lower-left corner.
        .child(light_pool(
            (Some(120.0), None, None, Some(-300.0)),
            (640.0, 560.0),
            glow(theme::RUSSET, 0x8C),
            200.0,
        ))
        // A low amber candle pool behind the centre so vellum panes glow from below.
        .child(light_pool(
            (Some(380.0), None, Some(240.0), None),
            (700.0, 420.0),
            0xD9A8_601F,
            150.0,
        ))
        // Vignette: an inset umber shadow that pulls the eye toward the lit centre.
        .child(div().absolute().top_0().left_0().size_full().shadow(vec![
                BoxShadow::new(px(0.0), px(0.0), rgba(0x0704_0299).into())
                    .blur_radius(px(190.0))
                    .spread_radius(px(40.0))
                    .inset(),
            ]))
        .child(grain_layer(
            1350,
            0x0704_021F,
            glow(theme::CREAM, 0x14),
            0x9E37_79B9_7F4A_7C15,
        ))
}

/// A deterministic xorshift helper for procedural speckles.
fn next_random(state: &mut u64) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    (x >> 16) as u32
}

/// Deterministic grain/fibre overlay. Used on the desk backdrop and (more
/// sparsely) on the solid reading sheet so paper has a little tooth without
/// shipping a bitmap texture.
pub fn grain_layer(count: usize, dark: u32, light: u32, seed: u64) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let width = bounds.size.width.as_f32();
            let height = bounds.size.height.as_f32();
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let mut state = seed;
            for _ in 0..count {
                let x = next_random(&mut state) % 10_000;
                let y = next_random(&mut state) % 10_000;
                let pick = next_random(&mut state) % 100;
                let (w, h, color) = if pick < 2 {
                    // Occasional short fibre or leather crease.
                    let length = 5.0 + (next_random(&mut state) % 12) as f32;
                    (length, 1.0, if pick == 0 { dark } else { light })
                } else {
                    let d = if pick < 58 { 1.0 } else { 1.5 };
                    (d, d, if pick.is_multiple_of(2) { light } else { dark })
                };
                let origin = point(
                    bounds.origin.x + px((x as f32 / 10_000.0) * width),
                    bounds.origin.y + px((y as f32 / 10_000.0) * height),
                );
                window.paint_quad(fill(Bounds::new(origin, size(px(w), px(h))), rgba(color)));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Subtle grain for the solid parchment reading sheet, painted over the sheet
/// at low alpha so sepia text stays crisp.
pub fn paper_grain() -> impl IntoElement {
    grain_layer(900, 0x2A1B_1212, 0xFFFB_EB24, 0x2545_F491_4F6C_DD1D)
}
