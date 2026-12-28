//! Design tokens and fonts for the GPUI desktop app.
//!
//! The chrome follows the Material 3 tokens in `docs/design.md` (surface /
//! primary / secondaryContainer / outlineVariant), while the reading surface
//! uses a warm paper tone with dark ink so long reading stays comfortable.

use std::borrow::Cow;

/// Plus Jakarta Sans for every UI surface (embedded from the design assets).
pub const UI_FONT: &str = "Plus Jakarta Sans";
/// Source Serif 4 for the reading surface.
pub const SERIF_FONT: &str = "Source Serif 4";
/// Monospace face for code, formulas and model ids.
pub const MONO_FONT: &str = "DejaVu Sans Mono";

pub const SURFACE: u32 = 0x00FF_FBFE;
pub const SURFACE_LOW: u32 = 0x00F7_F2FA;
pub const SURFACE_CONTAINER: u32 = 0x00F3_EDF7;
pub const SURFACE_HIGH: u32 = 0x00EC_E6F0;
pub const ON_SURFACE: u32 = 0x001C_1B1F;
pub const ON_SURFACE_VARIANT: u32 = 0x0049_454F;
pub const PRIMARY: u32 = 0x0066_50A4;
pub const PRIMARY_CONTAINER: u32 = 0x00EA_DDFF;
pub const ON_PRIMARY_CONTAINER: u32 = 0x0021_005D;
pub const SECONDARY_CONTAINER: u32 = 0x00E8_DEF8;
pub const ON_SECONDARY_CONTAINER: u32 = 0x001D_192B;
pub const OUTLINE: u32 = 0x0079_747E;
pub const OUTLINE_VARIANT: u32 = 0x00CA_C4D0;
pub const ERROR_CONTAINER: u32 = 0x00FF_D8E4;
pub const ON_ERROR_CONTAINER: u32 = 0x0031_111D;
pub const WHITE: u32 = 0x00FF_FFFF;

/// Warm reading paper and ink, from the vertical slice / `docs/design.md`.
pub const PAPER: u32 = 0x00FC_F8F2;
pub const INK: u32 = 0x002B_2A28;
pub const MUTED: u32 = 0x0077_6F63;
pub const PAPER_LINE: u32 = 0x00E6_DFD3;
pub const COVER_TINTS: [u32; 4] = [0x00FF_D8E4, 0x00E8_DEF8, 0x00E6_E0E9, 0x00EA_DDFF];

/// Deterministic cover tint cycled by document id, matching `CoverPalette`.
pub fn cover_tint(document_id: &str) -> u32 {
    let sum: usize = document_id.bytes().map(usize::from).sum();
    COVER_TINTS[sum % COVER_TINTS.len()]
}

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
