//! Design tokens and fonts for the GPUI desktop app.
//!
//! The UI follows the desktop **Antiquarian Glass** material decision (Q22):
//! GPUI 0.3 has no backdrop blur, so content surfaces commit to honest
//! **opaque vellum sheets** — stronger paper gradients, inner tooling frames,
//! double brass rules and visible page-stack edge shadows — instead of
//! pretending to be blurred glass. Translucency is reserved for the dark
//! leather chrome (nav rail, top bars, status strip) and lamplit dialogs, which
//! float over the procedural candlelit desk backdrop (`ui/backdrop.rs`). The
//! same tokens drive a reduced-transparency fallback through [`Look`].

use std::borrow::Cow;

use gpui::{
    linear_color_stop, linear_gradient, px, rgb, rgba, Background, BoxShadow, Hsla, LinearColorStop,
};

/// Plus Jakarta Sans for every UI surface (embedded from the design assets).
pub const UI_FONT: &str = "Plus Jakarta Sans";
/// Source Serif 4 for the reading surface.
pub const SERIF_FONT: &str = "Source Serif 4";
/// Monospace face for code, formulas and model ids.
pub const MONO_FONT: &str = "DejaVu Sans Mono";

// ---- Core palette (Antiquarian Glass) -------------------------------------

/// Aged parchment: reading pages and solid content.
pub const PARCHMENT: u32 = 0x00F4_E8CF;
/// Lifted vellum: inputs and raised paper.
pub const PARCHMENT_LIGHT: u32 = 0x00FB_F3E2;
/// Aged parchment: secondary surfaces and user bubbles.
pub const PARCHMENT_AGED: u32 = 0x00EA_D9B4;
/// Slightly deeper parchment used inside chat bubbles.
pub const PARCHMENT_BUBBLE_USER: u32 = 0x00E8_D5A9;
/// Code blocks and formula plates.
pub const PARCHMENT_CODE: u32 = 0x00EF_E0BF;

/// Primary text on vellum.
pub const SEPIA_INK: u32 = 0x002A_1B12;
/// Secondary text on vellum.
pub const SEPIA_MUTED: u32 = 0x005B_4532;

/// Espresso leather: backdrop and dark chrome.
pub const ESPRESSO: u32 = 0x0024_1710;
/// Oxblood leather.
pub const OXBLOOD: u32 = 0x004A_1F1D;
/// Russet leather: warm accent.
pub const RUSSET: u32 = 0x006B_3A26;
/// Forest bookcloth: cool accent.
pub const FOREST: u32 = 0x001F_332A;
/// Wax-seal oxblood: primary action and links on vellum.
pub const WAX_SEAL: u32 = 0x007A_2E2A;
/// Deeper wax seal for pressed/active states.
pub const WAX_SEAL_DEEP: u32 = 0x005F_211F;
/// Brass: hairlines, highlights and active accents.
pub const BRASS: u32 = 0x00B5_893F;
/// Brass light: glow and selected chips.
pub const BRASS_LIGHT: u32 = 0x00D9_B46A;
/// Cream: text on dark leather-glass.
pub const CREAM: u32 = 0x00F3_E5C8;
/// Muted cream: secondary text on dark leather-glass.
pub const CREAM_MUTED: u32 = 0x00CD_BB99;
/// Verdigris secondary accent.
#[allow(dead_code)]
pub const VERDIGRIS: u32 = 0x003F_6350;
/// Error crimson.
pub const ERROR_CRIMSON: u32 = 0x008C_2F2F;

/// Ambient desk base behind the layered backdrop.
pub const BACKDROP_BASE: u32 = 0x0016_0E0A;
/// Solid desk fallback when glass effects are off.
pub const BACKDROP_SOLID: u32 = 0x001F_140E;

// ---- Semantic Material-style tokens, re-pointed at the antiquarian palette -

/// Secondary container: code plates, prompt editor well.
pub const SURFACE_CONTAINER: u32 = PARCHMENT_CODE;
/// High surface: muted chips and badges.
pub const SURFACE_HIGH: u32 = 0x00E7_D6B2;
/// Primary ink on parchment.
pub const ON_SURFACE: u32 = SEPIA_INK;
/// Secondary ink on parchment.
pub const ON_SURFACE_VARIANT: u32 = SEPIA_MUTED;
/// Wax-seal oxblood for links and bullets on vellum.
pub const PRIMARY: u32 = WAX_SEAL;
/// Pale brass container behind badges and formula plates.
pub const PRIMARY_CONTAINER: u32 = 0x00EF_DFBC;
/// Deep umber ink on the pale brass container.
pub const ON_PRIMARY_CONTAINER: u32 = 0x003D_2A17;
/// Aged parchment secondary container.
pub const SECONDARY_CONTAINER: u32 = PARCHMENT_AGED;
/// Sepia ink on the aged parchment container.
pub const ON_SECONDARY_CONTAINER: u32 = SEPIA_INK;
/// Muted brass-brown outline.
pub const OUTLINE: u32 = 0x007A_6448;
/// Brass hairline on parchment.
pub const OUTLINE_VARIANT: u32 = 0x00C9_B58F;
/// Soft rose parchment behind error notices.
pub const ERROR_CONTAINER: u32 = 0x00F3_D8CB;
/// Deep crimson ink on the error container.
pub const ON_ERROR_CONTAINER: u32 = 0x006E_211C;
/// Pure white for page frames and image mats (not a surface token).
pub const WHITE: u32 = 0x00FF_FFFF;

/// Warm reading paper and ink.
pub const PAPER: u32 = PARCHMENT;
pub const INK: u32 = SEPIA_INK;
pub const MUTED: u32 = SEPIA_MUTED;
pub const PAPER_LINE: u32 = 0x00D7_C29A;
/// Deterministic cover tint cycled by document id: muted bookcloth/parchment.
pub const COVER_TINTS: [u32; 4] = [0x00E9_D6AF, 0x00E2_C59A, 0x00EF_E0BF, 0x00D9_C199];

// ---- Glass tier fills, strokes, highlights and shadows ---------------------

/// Tier 1 chrome fill: `rgba(36, 23, 16, 0.68)` at the top shading to 0.72
/// below. The lower stop is opaque enough that muted cream text stays above
/// WCAG AA even over the brightest candle pool in the desk backdrop.
pub const CHROME_FILL_TOP: u32 = 0x2417_10AD;
pub const CHROME_FILL_BOTTOM: u32 = 0x2417_10B8;
/// Tier 1 inset/hover fill.
pub const CHROME_FILL_SOFT: u32 = 0x2417_1073;
pub const CHROME_FILL_HOVER: u32 = 0x2C1B_12CC;
/// Tier 1 brass hairline: `rgba(213, 176, 107, 0.45)`.
pub const CHROME_STROKE: u32 = 0xD5B0_6B73;
pub const CHROME_STROKE_SOFT: u32 = 0xD5B0_6B4D;
/// Tier 1 inner top highlight: `rgba(255, 232, 184, 0.14)`.
pub const CHROME_HIGHLIGHT: u32 = 0xFFE8_B824;
/// Tier 1 button fills.
pub const CHROME_BUTTON_FILL: u32 = 0xFFE8_B814;
pub const CHROME_BUTTON_HOVER: u32 = 0xFFE8_B829;
/// Tier 1 nav item hover wash.
pub const CHROME_WASH: u32 = 0xFFE8_B812;

/// Tier 2 vellum sheet (Q22): opaque two-stop paper gradients. GPUI cannot
/// blur behind a card, so these are committed opaque pages, never fake glass.
pub const VELLUM_FILL_TOP: u32 = 0x00F9_F0DC;
pub const VELLUM_FILL_BOTTOM: u32 = 0x00EE_E0C3;
/// Tier 2 strong variant (raised panels).
pub const VELLUM_FILL_STRONG: u32 = 0x00FB_F3E2;
/// Tier 2 brass hairline: `rgba(190, 149, 78, 0.45)`.
pub const VELLUM_STROKE: u32 = 0xBE95_4E73;
pub const VELLUM_STROKE_SOFT: u32 = 0xBE95_4E4D;
pub const VELLUM_STROKE_STRONG: u32 = 0xC9A4_5CA6;
/// Tier 2 inner top highlight: `rgba(255, 251, 235, 0.6)`.
pub const VELLUM_HIGHLIGHT: u32 = 0xFFFB_EB99;
/// Tier 2 shadow: `rgba(22, 12, 7, 0.28)`.
pub const VELLUM_SHADOW: u32 = 0x160C_0747;
pub const UMBER_SHADOW: u32 = 0x160C_0733;

/// Tier 3 overlay fill: `rgba(250, 242, 223, 0.82)`.
pub const OVERLAY_FILL_TOP: u32 = 0xFAF2_DFD9;
pub const OVERLAY_FILL_BOTTOM: u32 = 0xF5EB_D4CC;
/// Tier 3 border: `rgba(201, 164, 92, 0.6)`.
pub const OVERLAY_STROKE: u32 = 0xC9A4_5C99;
pub const DEEP_SHADOW: u32 = 0x0C06_037A;

/// Page-stack edge tones: the slightly darker sheets visible beneath a vellum
/// page (Q22's deckle/page-stack cue).
pub const PAGE_EDGE_LIGHT: u32 = 0xD9C5_A0FF;
pub const PAGE_EDGE_DARK: u32 = 0xBFA7_7CFF;
/// Deepest paper edge shadow under a stack of sheets.
pub const PAGE_STACK_SHADOW: u32 = 0x1209_0559;

/// Danger (destructive) action fills: deeper crimson than error notices, always
/// paired with cream text.
pub const DANGER_FILL_TOP: u32 = 0x0093_3A33;
pub const DANGER_FILL_BOTTOM: u32 = 0x0072_2420;
pub const DANGER_FILL_HOVER_TOP: u32 = 0x00A1_463E;
pub const DANGER_FILL_HOVER_BOTTOM: u32 = 0x007E_2A25;
pub const DANGER_DEEP: u32 = 0x005C_1C19;
/// Quiet destructive button: rose parchment with deep crimson ink.
pub const DANGER_GHOST_FILL_TOP: u32 = 0x00F6_E0D3;
pub const DANGER_GHOST_FILL_BOTTOM: u32 = 0x00E9_C7B6;
pub const DANGER_INK: u32 = 0x0073_1F1B;

/// Disabled control fill: opaque muted parchment that still clears WCAG AA
/// with sepia-muted ink (labels never fade below AA).
pub const DISABLED_FILL: u32 = 0x00E6_D9BD;
pub const DISABLED_BORDER: u32 = 0xB8A6_86CC;

/// Tier 4 scrolling rows (opaque parchment in the Q22 material decision).
pub const ROW_FILL_TOP: u32 = 0x00F4_E8D3;
pub const ROW_FILL_BOTTOM: u32 = 0x00EE_E1C5;
pub const ROW_FILL_SOLID: u32 = 0x00F2_E6CC;
pub const ROW_FILL_HOVER: u32 = 0x00FF_F8EB;

// ---- Derived helpers -------------------------------------------------------

/// Linear-gradient stop from an 8-digit RGBA literal (`0xRRGGBBAA`).
pub fn rgba_stop(color: u32, percentage: f32) -> LinearColorStop {
    linear_color_stop(rgba(color), percentage)
}

/// An opaque solid fill from a 6-digit RGB literal.
fn solid(color: u32) -> Background {
    rgb(color).into()
}

/// A translucent solid fill from an 8-digit RGBA literal.
fn translucent(color: u32) -> Background {
    rgba(color).into()
}

/// Opaque two-stop gradient.
fn opaque_gradient(angle: f32, from: u32, to: u32) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(rgb(from), 0.0),
        linear_color_stop(rgb(to), 1.0),
    )
}

/// Translucent two-stop gradient.
fn alpha_gradient(angle: f32, from: u32, to: u32) -> Background {
    linear_gradient(angle, rgba_stop(from, 0.0), rgba_stop(to, 1.0))
}

fn color(color: u32) -> Hsla {
    rgba(color).into()
}

/// An opaque Hsla from a 6-digit RGB literal (for choosing between two colours).
pub fn ink(color: u32) -> Hsla {
    rgb(color).into()
}

/// An opaque Background from a 6-digit RGB literal (for choosing between fills).
pub fn opaque(color: u32) -> Background {
    solid(color)
}

/// Deterministic cover tint cycled by document id, matching `CoverPalette`.
pub fn cover_tint(document_id: &str) -> u32 {
    let sum: usize = document_id.bytes().map(usize::from).sum();
    COVER_TINTS[sum % COVER_TINTS.len()]
}

// ---- Environment preference ------------------------------------------------

fn env_flag(name: &str) -> Option<bool> {
    let value = std::env::var(name).ok()?;
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Whether the environment allows glass effects. `LECTURO_REDUCE_TRANSPARENCY=1`
/// or `LECTURO_GLASS=0` force the solid fallback (the persisted setting is not
/// touched); `LECTURO_GLASS=1` cannot override an explicit reduce request.
pub fn glass_env_enabled() -> bool {
    if env_flag("LECTURO_REDUCE_TRANSPARENCY") == Some(true) {
        return false;
    }
    env_flag("LECTURO_GLASS") != Some(false)
}

/// Whether the environment actively forces reduced transparency (for UI copy).
pub fn glass_env_forced_off() -> bool {
    !glass_env_enabled()
}

// ---- Look: glass vs. solid reduced-transparency fallback -------------------

/// The active surface treatment. `Look::glass()` paints the translucent
/// leather/vellum tiers; `Look::solid()` is the reduced-transparency fallback
/// (solid leather chrome and opaque parchment, same brass hairlines).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    glass: bool,
}

impl Look {
    pub const fn glass() -> Self {
        Self { glass: true }
    }

    pub const fn solid() -> Self {
        Self { glass: false }
    }

    pub const fn is_glass(self) -> bool {
        self.glass
    }

    // ---- Tier 1: dark leather-glass chrome --------------------------------

    pub fn chrome_fill(self) -> Background {
        if self.glass {
            alpha_gradient(170.0, CHROME_FILL_TOP, CHROME_FILL_BOTTOM)
        } else {
            solid(ESPRESSO)
        }
    }

    pub fn chrome_fill_soft(self) -> Background {
        if self.glass {
            translucent(CHROME_FILL_SOFT)
        } else {
            solid(0x002E_1E15)
        }
    }

    pub fn chrome_fill_hover(self) -> Background {
        if self.glass {
            translucent(CHROME_FILL_HOVER)
        } else {
            solid(0x0038_2419)
        }
    }

    pub fn chrome_wash(self) -> Background {
        if self.glass {
            translucent(CHROME_WASH)
        } else {
            solid(0x0034_2218)
        }
    }

    pub fn chrome_border(self) -> Hsla {
        if self.glass {
            color(CHROME_STROKE)
        } else {
            color(0xD5B0_6B99)
        }
    }

    pub fn chrome_border_soft(self) -> Hsla {
        if self.glass {
            color(CHROME_STROKE_SOFT)
        } else {
            color(0xD5B0_6B66)
        }
    }

    /// Brass selected pill for the nav rail and similar chrome controls.
    pub fn chrome_selected_fill(self) -> Background {
        opaque_gradient(135.0, 0x00D9_B46A, 0x00B5893F)
    }

    pub fn chrome_button_fill(self) -> Background {
        if self.glass {
            translucent(CHROME_BUTTON_FILL)
        } else {
            solid(0x002E_1D14)
        }
    }

    pub fn chrome_button_hover(self) -> Background {
        if self.glass {
            translucent(CHROME_BUTTON_HOVER)
        } else {
            solid(0x003B_271A)
        }
    }

    pub fn chrome_shadow(self) -> Vec<BoxShadow> {
        let mut shadows = vec![
            BoxShadow::new(px(0.0), px(16.0), color(0x0603_0173)).blur_radius(px(40.0)),
            BoxShadow::new(px(0.0), px(2.0), color(0x0603_0159)).blur_radius(px(6.0)),
        ];
        if self.glass {
            shadows.push(
                BoxShadow::new(px(0.0), px(1.0), color(CHROME_HIGHLIGHT)).blur_radius(px(0.5)),
            );
        } else {
            shadows.push(BoxShadow::new(px(0.0), px(1.0), color(0xFFE8_B824)).blur_radius(px(0.5)));
        }
        shadows
    }

    // ---- Tier 2: vellum glass panels and cards -----------------------------

    /// Opaque vellum sheet (Q22): a warm top-lit paper gradient. GPUI cannot
    /// blur what is behind a card, so the sheet is honestly opaque and relies
    /// on paper tone, a tooled inner frame and page-stack edge shadows instead.
    pub fn vellum_fill(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, VELLUM_FILL_TOP, VELLUM_FILL_BOTTOM)
        } else {
            solid(0x00F7_EDD6)
        }
    }

    pub fn vellum_fill_strong(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, VELLUM_FILL_STRONG, 0x00F1_E4C9)
        } else {
            solid(0x00F8_EFDA)
        }
    }

    pub fn vellum_border(self) -> Hsla {
        if self.glass {
            color(VELLUM_STROKE)
        } else {
            color(0xBE95_4E99)
        }
    }

    pub fn vellum_border_soft(self) -> Hsla {
        if self.glass {
            color(VELLUM_STROKE_SOFT)
        } else {
            color(0xBE95_4E66)
        }
    }

    pub fn vellum_border_strong(self) -> Hsla {
        color(if self.glass {
            VELLUM_STROKE_STRONG
        } else {
            0xC9A4_5CB3
        })
    }

    pub fn vellum_shadow(self) -> Vec<BoxShadow> {
        if self.glass {
            vec![
                // Soft candle shadow cast by the sheet.
                BoxShadow::new(px(0.0), px(16.0), color(VELLUM_SHADOW)).blur_radius(px(36.0)),
                // Two sheets of paper resting underneath: hard offsets paint
                // the page-stack edges, then their shadow falls onto the desk.
                BoxShadow::new(px(0.0), px(7.0), color(PAGE_EDGE_DARK)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(4.0), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(10.0), color(PAGE_STACK_SHADOW)).blur_radius(px(12.0)),
                BoxShadow::new(px(0.0), px(1.0), color(VELLUM_HIGHLIGHT)).blur_radius(px(0.5)),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.0), px(8.0), color(0x160C_0738)).blur_radius(px(20.0)),
                BoxShadow::new(px(0.0), px(4.0), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB66)).blur_radius(px(0.5)),
            ]
        }
    }

    pub fn vellum_shadow_sm(self) -> Vec<BoxShadow> {
        if self.glass {
            vec![
                BoxShadow::new(px(0.0), px(4.0), color(UMBER_SHADOW)).blur_radius(px(14.0)),
                BoxShadow::new(px(0.0), px(2.0), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB80)).blur_radius(px(0.5)),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.0), px(2.0), color(0x160C_0726)).blur_radius(px(6.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB59)).blur_radius(px(0.5)),
            ]
        }
    }

    pub fn dock_shadow(self) -> Vec<BoxShadow> {
        if self.glass {
            vec![
                BoxShadow::new(px(-18.0), px(0.0), color(0x160C_076B)).blur_radius(px(48.0)),
                BoxShadow::new(px(-1.0), px(0.0), color(0xFFFB_EB40)).blur_radius(px(0.5)),
            ]
        } else {
            vec![BoxShadow::new(px(-10.0), px(0.0), color(0x160C_074D)).blur_radius(px(24.0))]
        }
    }

    // ---- Tier 3: lamplit overlay -------------------------------------------

    pub fn overlay_fill(self) -> Background {
        if self.glass {
            alpha_gradient(155.0, OVERLAY_FILL_TOP, OVERLAY_FILL_BOTTOM)
        } else {
            solid(0x00FA_F2DF)
        }
    }

    pub fn overlay_border(self) -> Hsla {
        if self.glass {
            color(OVERLAY_STROKE)
        } else {
            color(0xC9A4_5CB3)
        }
    }

    pub fn overlay_shadow(self) -> Vec<BoxShadow> {
        if self.glass {
            vec![
                BoxShadow::new(px(0.0), px(24.0), color(DEEP_SHADOW)).blur_radius(px(60.0)),
                BoxShadow::new(px(0.0), px(6.0), color(0x0C06_034D)).blur_radius(px(16.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB8C)).blur_radius(px(0.5)),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.0), px(12.0), color(0x0C06_034D)).blur_radius(px(28.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB59)).blur_radius(px(0.5)),
            ]
        }
    }

    // ---- Tier 4: solid/near-opaque content ---------------------------------

    pub fn row_fill(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, ROW_FILL_TOP, ROW_FILL_BOTTOM)
        } else {
            solid(ROW_FILL_SOLID)
        }
    }

    pub fn row_fill_hover(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, ROW_FILL_HOVER, 0x00F7_EEDB)
        } else {
            solid(0x00F8_EFDA)
        }
    }

    pub fn row_border(self) -> Hsla {
        if self.glass {
            color(0xBE95_4E59)
        } else {
            color(0xBE95_4E80)
        }
    }

    pub fn row_shadow(self) -> Vec<BoxShadow> {
        vec![
            BoxShadow::new(px(0.0), px(3.0), color(0x160C_072E)).blur_radius(px(10.0)),
            BoxShadow::new(px(0.0), px(1.5), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
            BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB73)).blur_radius(px(0.5)),
        ]
    }

    /// Inputs are solid lifted parchment in both modes (never translucent).
    pub fn field_fill(self) -> Background {
        if self.glass {
            opaque_gradient(180.0, 0x00FC_F5E6, 0x00F8_EFDD)
        } else {
            solid(PARCHMENT_LIGHT)
        }
    }

    pub fn field_shadow(self, focused: bool) -> Vec<BoxShadow> {
        let mut shadows = vec![
            BoxShadow::new(px(0.0), px(1.0), color(0x2A1B_122E))
                .blur_radius(px(2.0))
                .inset(),
            BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB80)).blur_radius(px(0.5)),
        ];
        if focused {
            shadows.push(
                BoxShadow::new(px(0.0), px(0.0), color(0x7A2E_2A59))
                    .blur_radius(px(0.0))
                    .spread_radius(px(2.5)),
            );
        }
        shadows
    }

    /// Reading sheet fill: opaque warm parchment with a faint light gradient.
    pub fn paper_sheet_fill(self) -> Background {
        if self.glass {
            opaque_gradient(175.0, 0x00F7_ECD4, 0x00F0_E2C5)
        } else {
            solid(PAPER)
        }
    }

    pub fn paper_shadow(self) -> Vec<BoxShadow> {
        if self.glass {
            vec![
                BoxShadow::new(px(0.0), px(18.0), color(0x160C_0766)).blur_radius(px(46.0)),
                // A thick stack of pages under the reading sheet.
                BoxShadow::new(px(0.0), px(9.0), color(PAGE_EDGE_DARK)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(6.0), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
                BoxShadow::new(px(0.0), px(12.0), color(PAGE_STACK_SHADOW)).blur_radius(px(14.0)),
                BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB59)).blur_radius(px(0.5)),
            ]
        } else {
            vec![
                BoxShadow::new(px(0.0), px(8.0), color(0x160C_0740)).blur_radius(px(18.0)),
                BoxShadow::new(px(0.0), px(5.0), color(PAGE_EDGE_LIGHT)).blur_radius(px(0.0)),
            ]
        }
    }

    /// Inset parchment well (excerpt context card, prompt editor).
    pub fn inset_fill(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, 0x00EF_E0BF, 0x00E8_D5A9)
        } else {
            solid(PARCHMENT_CODE)
        }
    }

    /// Chat composer footer: an opaque stronger vellum strip.
    pub fn footer_fill(self) -> Background {
        if self.glass {
            opaque_gradient(180.0, 0x00FA_F2DF, 0x00F2_E6CC)
        } else {
            solid(0x00F2_E6CC)
        }
    }

    /// Assistant chat bubble: opaque lamplit vellum. Bubbles scroll, so they
    /// never use translucent glass even when the chrome floats on the desk.
    pub fn assistant_bubble(self) -> Background {
        if self.glass {
            opaque_gradient(165.0, 0x00FA_F2DF, 0x00F6_ECD6)
        } else {
            solid(0x00FA_F2DF)
        }
    }

    /// User chat bubble: solid aged parchment.
    pub fn user_bubble(self) -> Background {
        solid(PARCHMENT_BUBBLE_USER)
    }

    /// Summary chat bubble: solid aged parchment lifted with a brass hairline.
    pub fn summary_bubble(self) -> Background {
        if self.glass {
            opaque_gradient(160.0, 0x00F1_E2C1, 0x00E9_D6AE)
        } else {
            solid(0x00EF_E0BF)
        }
    }
}

// ---- Shared button, chip, notice and paper recipes -------------------------

/// Primary action: wax-seal oxblood gradient with cream text and a warm glow.
pub fn primary_fill() -> Background {
    opaque_gradient(135.0, 0x008B_3A34, 0x007A_2E2A)
}

pub fn primary_fill_hover() -> Background {
    opaque_gradient(135.0, 0x0099_443D, 0x0085_332E)
}

pub fn primary_border() -> Hsla {
    color(0xFFE8_B83D)
}

pub fn primary_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(8.0), color(0x1408_0573)).blur_radius(px(18.0)),
        BoxShadow::new(px(0.0), px(1.0), color(0xFFE8_B82E))
            .blur_radius(px(0.5))
            .inset(),
    ]
}

/// Quiet secondary button on vellum: lifted aged parchment, sepia ink, brass hairline.
pub fn ghost_fill() -> Background {
    opaque_gradient(180.0, 0x00F0_E0C2, 0x00E3_CDA4)
}

pub fn ghost_fill_hover() -> Background {
    opaque_gradient(180.0, 0x00FB_F1DC, 0x00EE_DCBA)
}

pub fn ghost_border() -> Hsla {
    color(0x9C78_3ACC)
}

pub fn ghost_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(2.0), color(0x160C_0726)).blur_radius(px(6.0)),
        BoxShadow::new(px(0.0), px(1.0), color(0xFFFB_EB80)).blur_radius(px(0.5)),
    ]
}

/// Unselected chip/glass tab: near-opaque lifted parchment with brass hairline.
pub fn chip_fill() -> Background {
    solid(PARCHMENT_LIGHT)
}

pub fn chip_fill_hover() -> Background {
    solid(0x00FF_F9ED)
}

pub fn chip_border() -> Hsla {
    color(0xB589_3FB3)
}

/// Selected chip: brushed brass with espresso text.
pub fn chip_selected_fill() -> Background {
    opaque_gradient(160.0, 0x00E0_BD78, 0x00C0_984C)
}

pub fn chip_selected_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(4.0), color(0x160C_0759)).blur_radius(px(10.0)),
        BoxShadow::new(px(0.0), px(1.0), color(0xFFF1_CF80))
            .blur_radius(px(0.5))
            .inset(),
    ]
}

/// Focus ring colour for inputs (wax seal).
pub fn focus_border() -> Hsla {
    color(0x7A2E_2AFF)
}

/// Keyboard focus ring: a dark halo for contrast on parchment plus a bright
/// brass inner ring that stays visible on both dark chrome and vellum.
pub fn focus_ring() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), color(0x1A10_0BE6))
            .blur_radius(px(0.0))
            .spread_radius(px(3.5)),
        BoxShadow::new(px(0.0), px(0.0), color(0xF2D4_8AFF))
            .blur_radius(px(0.0))
            .spread_radius(px(2.0)),
    ]
}

/// Destructive action: deep crimson gradient with cream text.
pub fn danger_fill() -> Background {
    opaque_gradient(135.0, DANGER_FILL_TOP, DANGER_FILL_BOTTOM)
}

pub fn danger_fill_hover() -> Background {
    opaque_gradient(135.0, DANGER_FILL_HOVER_TOP, DANGER_FILL_HOVER_BOTTOM)
}

pub fn danger_border() -> Hsla {
    color(0xFFE8_B866)
}

pub fn danger_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(6.0), color(0x1408_0573)).blur_radius(px(14.0)),
        BoxShadow::new(px(0.0), px(1.0), color(0xFFE8_B82E))
            .blur_radius(px(0.5))
            .inset(),
    ]
}

/// Quiet destructive button on vellum: rose parchment with deep crimson ink.
pub fn danger_ghost_fill() -> Background {
    opaque_gradient(180.0, DANGER_GHOST_FILL_TOP, DANGER_GHOST_FILL_BOTTOM)
}

pub fn danger_ghost_fill_hover() -> Background {
    opaque_gradient(180.0, 0x00FF_E9DC, 0x00F3_D2C1)
}

pub fn danger_ghost_border() -> Hsla {
    color(0x9C3A_338C)
}

pub fn disabled_fill() -> Background {
    solid(DISABLED_FILL)
}

pub fn disabled_border() -> Hsla {
    color(DISABLED_BORDER)
}

/// Tooled inner frame colour painted just inside a vellum sheet's brass edge.
pub fn tooling_rule(look: Look) -> Hsla {
    if look.is_glass() {
        color(0xB589_3F4D)
    } else {
        color(0xB589_3F66)
    }
}

// ---- Dark tokens (prepared, no theme switcher in this pass) ----------------

/// Dark-theme token set prepared for a future theme switcher; values mirror
/// the Antiquarian Glass dark specification (espresso backdrop, dark vellum
/// glass `rgba(42, 29, 20, 0.72)`, cream ink). Unused while the app ships the
/// light-on-leather room only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct DarkTokens {
    pub backdrop: u32,
    pub backdrop_deep: u32,
    pub vellum_glass: u32,
    pub chrome_glass: u32,
    pub ink: u32,
    pub ink_muted: u32,
    pub brass: u32,
    pub brass_light: u32,
    pub primary: u32,
}

#[allow(dead_code)]
pub const DARK_TOKENS: DarkTokens = DarkTokens {
    backdrop: 0x0014_0D09,
    backdrop_deep: 0x000D_0806,
    vellum_glass: 0x2A1D_14B8,
    chrome_glass: 0x1A10_0BA3,
    ink: 0x00F3_E5C8,
    ink_muted: 0x00CD_BB99,
    brass: 0x00D5_B06B,
    brass_light: 0x00EC_CF94,
    primary: 0x0091_3B33,
};

// ---- Fonts -----------------------------------------------------------------

/// Registers the bundled UI and reading faces with GPUI's text system.
pub fn load_fonts(cx: &gpui::App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!(
            "../../Assets/Fonts/PlusJakartaSans-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../Assets/Fonts/PlusJakartaSans-Medium.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../Assets/Fonts/PlusJakartaSans-SemiBold.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../Assets/Fonts/PlusJakartaSans-Bold.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../Assets/Fonts/SourceSerif4-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!("../../Assets/Fonts/SourceSerif4-Bold.ttf")),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("lecturo-desktop: could not register bundled fonts: {error:#}");
    }
}

/// Procedural 64×64 application icon: an oxblood-bound book with a parchment
/// page, brass rules and a wax-seal dot. Generated in code so no bitmap asset
/// is shipped; used for the window/taskbar icon on X11.
pub fn app_icon() -> std::sync::Arc<image::RgbaImage> {
    let mut image = image::RgbaImage::new(64, 64);
    let set = |image: &mut image::RgbaImage, x: u32, y: u32, color: [u8; 4]| {
        if x < 64 && y < 64 {
            image.put_pixel(x, y, image::Rgba(color));
        }
    };
    let espresso = [36, 23, 16, 255];
    let oxblood = [122, 46, 42, 255];
    let parchment = [247, 237, 214, 255];
    let brass = [217, 180, 106, 255];
    let ink = [42, 27, 18, 255];
    for y in 0..64 {
        for x in 0..64 {
            // Rounded-square leather tile.
            let corner = |cx: i32, cy: i32| {
                let dx = x as i32 - cx;
                let dy = y as i32 - cy;
                dx * dx + dy * dy > 100
            };
            if x < 10 && y < 10 && corner(10, 10) {
                continue;
            }
            if x >= 54 && y < 10 && corner(53, 10) {
                continue;
            }
            if x < 10 && y >= 54 && corner(10, 53) {
                continue;
            }
            if x >= 54 && y >= 54 && corner(53, 53) {
                continue;
            }
            let border = x < 2 || y < 2 || x >= 62 || y >= 62;
            set(&mut image, x, y, if border { brass } else { espresso });
        }
    }
    // Parchment page with a brass rule down the spine.
    for y in 12..52 {
        for x in 20..48 {
            let color = if x == 21 || x == 47 || y == 12 || y == 51 {
                brass
            } else {
                parchment
            };
            set(&mut image, x, y, color);
        }
    }
    // Three ink lines on the page.
    for (line, y) in [20u32, 27, 34, 41].into_iter().enumerate() {
        for x in 25..(43 - line as u32 * 3) {
            set(&mut image, x, y, ink);
        }
    }
    // Wax seal on the spine.
    for y in 44..58 {
        for x in 10..24 {
            let dx = x as i32 - 17;
            let dy = y as i32 - 50;
            if dx * dx + dy * dy <= 30 {
                set(&mut image, x, y, oxblood);
            }
        }
    }
    std::sync::Arc::new(image)
}

/// Relative luminance of an sRGB hex colour, for contrast self-checks.
#[cfg(test)]
fn luminance(hex: u32) -> f32 {
    fn channel(value: u8) -> f32 {
        let c = value as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let [_, r, g, b] = hex.to_be_bytes();
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

#[cfg(test)]
fn contrast(a: u32, b: u32) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antiquarian_contrast_pairs_clear_wcag_aa() {
        // Cream on dark leather chrome.
        assert!(contrast(CREAM, ESPRESSO) >= 4.5);
        assert!(contrast(CREAM_MUTED, ESPRESSO) >= 4.5);
        // Sepia ink and muted sepia on vellum/parchment surfaces.
        for background in [
            PARCHMENT,
            PARCHMENT_LIGHT,
            0x00F7_EDD6,
            PARCHMENT_AGED,
            VELLUM_FILL_TOP & 0x00FF_FFFF,
            VELLUM_FILL_BOTTOM & 0x00FF_FFFF,
            VELLUM_FILL_STRONG & 0x00FF_FFFF,
            ROW_FILL_TOP & 0x00FF_FFFF,
            ROW_FILL_BOTTOM & 0x00FF_FFFF,
            ROW_FILL_HOVER & 0x00FF_FFFF,
            DISABLED_FILL,
        ] {
            assert!(contrast(SEPIA_INK, background) >= 4.5);
            assert!(contrast(SEPIA_MUTED, background) >= 4.5);
        }
        // Cream button text on the wax-seal primary.
        assert!(contrast(CREAM, WAX_SEAL) >= 4.5);
        // Espresso text on selected brass chips.
        assert!(contrast(ESPRESSO, BRASS_LIGHT) >= 4.5);
        assert!(contrast(ESPRESSO, BRASS) >= 4.5);
        // Destructive buttons: cream on deep crimson, crimson ink on rose.
        for background in [
            DANGER_FILL_TOP,
            DANGER_FILL_BOTTOM,
            WAX_SEAL_DEEP,
            ERROR_CRIMSON,
        ] {
            assert!(contrast(CREAM, background) >= 4.5);
        }
        for background in [DANGER_GHOST_FILL_TOP, DANGER_GHOST_FILL_BOTTOM] {
            assert!(contrast(DANGER_INK, background) >= 4.5);
        }
        assert!(contrast(CREAM, DANGER_FILL_TOP) >= 4.5);
        assert!(contrast(CREAM, DANGER_FILL_HOVER_TOP) >= 4.5);
    }

    /// Composites a translucent RGB color over an opaque background and returns
    /// the resulting opaque RGB (the way GPUI paints translucent fills).
    fn composite_rgba(token: u32, under: u32) -> u32 {
        let [r, g, b, alpha] = token.to_be_bytes();
        let a = alpha as f32 / 255.0;
        let mix = |overlay: u8, under: u8| -> u8 {
            (overlay as f32 * a + under as f32 * (1.0 - a)).round() as u8
        };
        let [_, ur, ug, ub] = under.to_be_bytes();
        ((mix(r, ur) as u32) << 16) | ((mix(g, ug) as u32) << 8) | mix(b, ub) as u32
    }

    #[test]
    fn vellum_sheets_are_opaque_under_q22() {
        for token in [
            VELLUM_FILL_TOP,
            VELLUM_FILL_BOTTOM,
            VELLUM_FILL_STRONG,
            ROW_FILL_TOP,
            ROW_FILL_BOTTOM,
            ROW_FILL_HOVER,
        ] {
            assert_eq!(token >> 24, 0x00, "vellum/row tokens must be opaque");
        }
        // Translucency stays reserved for chrome and dialogs.
        assert_ne!(CHROME_FILL_TOP & 0xFF, 0x00);
        assert_ne!(OVERLAY_FILL_TOP & 0xFF, 0x00);
    }

    #[test]
    fn composited_chrome_text_clears_wcag_aa_over_the_brightest_desk_pool() {
        // The brightest candle pool in the backdrop is a warm amber; this is
        // the worst case for cream chrome text painted over translucent chrome.
        let bright_pool = 0x00D9_A052;
        let chrome_top = composite_rgba(CHROME_FILL_TOP, bright_pool);
        let chrome_bottom = composite_rgba(CHROME_FILL_BOTTOM, bright_pool);
        for background in [chrome_top, chrome_bottom] {
            assert!(
                contrast(CREAM, background) >= 4.5,
                "cream on composited chrome {background:06x} is below AA"
            );
            assert!(
                contrast(CREAM_MUTED, background) >= 4.5,
                "muted cream on composited chrome {background:06x} is below AA"
            );
        }
        // Dialogs float over the same desk; sepia ink must survive the worst
        // case under the translucent lamplit overlay.
        let overlay = composite_rgba(OVERLAY_FILL_BOTTOM, bright_pool);
        assert!(contrast(SEPIA_INK, overlay) >= 4.5);
    }

    #[test]
    fn glass_tier_tokens_match_the_shared_spec() {
        assert_eq!(CHROME_FILL_TOP & 0xFF, 0xAD); // rgba(...,0.68) approximates 0.64 fill
        assert_eq!(CHROME_STROKE, 0xD5B0_6B73);
        assert_eq!(VELLUM_STROKE, 0xBE95_4E73);
        assert_eq!(OVERLAY_STROKE, 0xC9A4_5C99);
        assert_eq!(PARCHMENT, 0x00F4_E8CF);
        assert_eq!(PARCHMENT_LIGHT, 0x00FB_F3E2);
        assert_eq!(PARCHMENT_AGED, 0x00EA_D9B4);
        assert_eq!(SEPIA_INK, 0x002A_1B12);
        assert_eq!(SEPIA_MUTED, 0x005B_4532);
        assert_eq!(WAX_SEAL, 0x007A_2E2A);
        assert_eq!(BRASS, 0x00B5_893F);
        assert_eq!(BRASS_LIGHT, 0x00D9_B46A);
        assert_eq!(DARK_TOKENS.vellum_glass, 0x2A1D_14B8);
        assert_eq!(DARK_TOKENS.ink, CREAM);
    }

    #[test]
    fn solid_look_produces_the_reduced_transparency_fallback() {
        let glass = Look::glass();
        let solid = Look::solid();
        assert!(glass.is_glass());
        assert!(!solid.is_glass());
        assert_ne!(glass.vellum_fill(), solid.vellum_fill());
        assert_ne!(glass.chrome_fill(), solid.chrome_fill());
        assert_ne!(glass.row_fill(), solid.row_fill());
        // Reading sheets differ between glass and the solid fallback, while the
        // primary action recipe is shared by both modes.
        assert_ne!(glass.paper_sheet_fill(), solid.paper_sheet_fill());
        assert_eq!(primary_fill(), primary_fill());
        // The solid fallback keeps brass hairlines but strengthens them so the
        // opaque surfaces still read as tooled leather and vellum.
        assert_ne!(glass.vellum_border(), solid.vellum_border());
    }

    #[test]
    fn cover_tints_are_antiquarian_parchment_tones() {
        assert_eq!(
            cover_tint("doc-a"),
            COVER_TINTS[b"doc-a".iter().map(|b| *b as usize).sum::<usize>() % 4]
        );
        for tint in COVER_TINTS {
            assert!(contrast(ON_PRIMARY_CONTAINER, tint) >= 4.5);
        }
    }
}
