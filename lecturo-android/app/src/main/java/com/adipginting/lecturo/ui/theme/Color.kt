package com.adipginting.lecturo.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/*
 * Antiquarian Glass — an old-book palette of leather, parchment and brass.
 *
 * The Material scheme in this file describes *content*: parchment surfaces with
 * sepia ink. The desk itself (background/onBackground) is dark leather with
 * cream lettering, which is why onBackground and onSurface are deliberately
 * different colours. The extra glass tokens below drive the four surface tiers:
 *
 *   Tier 1 Chrome  — dark leather-glass: top bars, tabs, floating actions
 *   Tier 2 Vellum  — translucent parchment-glass: cards and panels
 *   Tier 3 Overlay — lamplit vellum: sheets, dialogs, menus
 *   Tier 4 Solid   — aged parchment: rows, bubbles, inputs, reading page
 *
 * Base colours are opaque; fill/border/highlight opacity comes from
 * [glassRecipe] so the reduced-transparency fallback is one shared switch.
 */

// --- Core palette -----------------------------------------------------------
val Parchment = Color(0xFFF4E8CF)
val ParchmentLight = Color(0xFFFBF3E2)
val AgedParchment = Color(0xFFEAD9B4)
val SepiaInk = Color(0xFF2A1B12)
val SepiaMuted = Color(0xFF5B4532)
val EspressoLeather = Color(0xFF241710)
val OxbloodLeather = Color(0xFF4A1F1D)
val RussetLeather = Color(0xFF6B3A26)
val ForestBookcloth = Color(0xFF1F332A)
val WaxSealOxblood = Color(0xFF7A2E2A)
val Brass = Color(0xFFB5893F)
val BrassLight = Color(0xFFD9B46A)
val Cream = Color(0xFFF3E5C8)
val Verdigris = Color(0xFF3F6350)
val ErrorCrimson = Color(0xFF8C2F2F)

// --- Material colour schemes ------------------------------------------------
internal val LightColorScheme = lightColorScheme(
    primary = WaxSealOxblood,
    onPrimary = Color(0xFFFFF3DC),
    primaryContainer = Color(0xFFF0D3C4),
    onPrimaryContainer = Color(0xFF3E1210),
    inversePrimary = Color(0xFFE6B4A6),
    secondary = Verdigris,
    onSecondary = Color(0xFFF8F3E4),
    secondaryContainer = Color(0xFFCADCCB),
    onSecondaryContainer = Color(0xFF102A1C),
    tertiary = Brass,
    onTertiary = Color(0xFF2A1B08),
    tertiaryContainer = Color(0xFFF0DFB8),
    onTertiaryContainer = Color(0xFF3B2A0B),
    background = Color(0xFF1E130D),
    onBackground = Cream,
    surface = Parchment,
    onSurface = SepiaInk,
    surfaceVariant = AgedParchment,
    onSurfaceVariant = SepiaMuted,
    surfaceTint = WaxSealOxblood,
    inverseSurface = SepiaInk,
    inverseOnSurface = Cream,
    error = ErrorCrimson,
    onError = Color(0xFFFFF4F0),
    errorContainer = Color(0xFFF6D5CF),
    onErrorContainer = Color(0xFF4A0F0F),
    outline = Color(0xFF8A6B46),
    outlineVariant = Color(0xFFC9B58E),
    scrim = Color(0xFF120A06),
    surfaceBright = ParchmentLight,
    surfaceDim = Color(0xFFE3D0A8),
    surfaceContainerLowest = ParchmentLight,
    surfaceContainerLow = Color(0xFFF7EDD6),
    surfaceContainer = Color(0xFFF1E3C6),
    surfaceContainerHigh = AgedParchment,
    surfaceContainerHighest = Color(0xFFE2CFA6),
)

internal val DarkColorScheme = darkColorScheme(
    primary = BrassLight,
    onPrimary = Color(0xFF2A1B08),
    primaryContainer = Color(0xFF5A2A25),
    onPrimaryContainer = Color(0xFFF6D8CC),
    inversePrimary = BrassLight,
    secondary = Color(0xFF9CC6AE),
    onSecondary = Color(0xFF0F2A1D),
    secondaryContainer = Color(0xFF2F4A3A),
    onSecondaryContainer = Color(0xFFD3EBDD),
    tertiary = Color(0xFFE6C17A),
    onTertiary = Color(0xFF2A1B08),
    tertiaryContainer = Color(0xFF4A3516),
    onTertiaryContainer = Color(0xFFF5DCA8),
    background = Color(0xFF0F0B08),
    onBackground = Cream,
    surface = Color(0xFF2A1D14),
    onSurface = Color(0xFFF6EAD3),
    surfaceVariant = Color(0xFF3E2C1E),
    onSurfaceVariant = Color(0xFFD3BEA3),
    surfaceTint = BrassLight,
    inverseSurface = Color(0xFFF0E2C6),
    inverseOnSurface = SepiaInk,
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF7A1F1F),
    onErrorContainer = Color(0xFFFFDAD6),
    outline = Color(0xFFA48B6C),
    outlineVariant = Color(0xFF4D3B2C),
    scrim = Color(0xFF000000),
    surfaceBright = Color(0xFF3E2C1E),
    surfaceDim = Color(0xFF1B120C),
    surfaceContainerLowest = Color(0xFF1A110B),
    surfaceContainerLow = Color(0xFF241811),
    surfaceContainer = Color(0xFF2A1D14),
    surfaceContainerHigh = Color(0xFF34251A),
    surfaceContainerHighest = Color(0xFF3F2E21),
)

/**
 * Aged-leather cover swatches for documents with no extractable cover. The
 * title picks one deterministically, so a book keeps the same binding.
 */
private val CoverBindings = listOf(
    Color(0xFF7A2E2A) to Color(0xFF4A1F1D), // oxblood
    Color(0xFF3F6350) to Color(0xFF1F332A), // forest
    Color(0xFF6B3A26) to Color(0xFF44241A), // russet
    Color(0xFFB5893F) to Color(0xFF7E5C24), // brass cloth
)
private val CoverInks = listOf(
    Color(0xFFF3E5C8),
    Color(0xFFF3E5C8),
    Color(0xFFF3E5C8),
    Color(0xFF2A1B12),
)

/** Every colour the antiquarian glass layer draws with, per light/dark theme. */
@Immutable
data class GlassColors(
    val isDark: Boolean,

    // Desk backdrop
    val deskGradient: List<Color>,
    val deskGlowOxblood: Color,
    val deskGlowCandle: Color,
    val deskGlowForest: Color,
    val deskGlowRusset: Color,
    val deskGlowLight: Color,
    val deskVignette: Color,
    val deskGrain: Color,
    val deskSolid: Color,
    val deskScrim: Color,

    // Writing on the desk and on chrome
    val onDesk: Color,
    val onDeskMuted: Color,
    val onDeskAccent: Color,
    val onDeskError: Color,
    val deskHairline: Color,

    // Tier 1 — dark leather-glass chrome
    val chromeTop: Color,
    val chromeBottom: Color,
    val chromeSolid: Color,
    val chromeBorder: Color,
    val chromeHighlight: Color,
    val chromeShadow: Color,

    // Tier 2 — vellum glass
    val vellumTop: Color,
    val vellumBottom: Color,
    val vellumSolid: Color,
    val vellumBorder: Color,
    val vellumHighlight: Color,
    val vellumShadow: Color,

    // Tier 3 — lamplit vellum overlay
    val overlayTop: Color,
    val overlayBottom: Color,
    val overlaySolid: Color,
    val overlayBorder: Color,
    val overlayHighlight: Color,
    val overlayShadow: Color,

    // Tier 4 — solid aged parchment
    val parchment: Color,
    val parchmentLight: Color,
    val agedParchment: Color,
    val codeSurface: Color,
    val summaryFill: Color,
    val parchmentBorder: Color,
    val parchmentHighlight: Color,
    val parchmentShadow: Color,
    val ink: Color,
    val inkMuted: Color,
    val inkAccent: Color,
    val auxInk: Color,

    // Wax-seal primary action
    val waxTop: Color,
    val waxBottom: Color,
    val waxSolid: Color,
    val waxHighlight: Color,
    val waxBorder: Color,
    val waxShadow: Color,
    val onWax: Color,
    val brass: Color,
    val brassLight: Color,

    // Selection and controls
    val selectedFill: Color,
    val selectedBorder: Color,
    val fieldBorder: Color,
    val fieldFocusedBorder: Color,
    val switchTrack: Color,
    val switchBorder: Color,
    val switchThumb: Color,

    // Bubbles, chips, misc
    val chipFill: Color,
    val chipBorder: Color,
    val userBubbleTop: Color,
    val userBubbleBottom: Color,
    val assistantBubbleTop: Color,
    val assistantBubbleBottom: Color,
    val divider: Color,
    val imagePlaceholder: Color,
    val dragHandle: Color,
    val coverTints: List<Pair<Color, Color>>,
    val coverInks: List<Color>,
)

/** Light theme: the primary antiquarian look. */
val LightGlassColors = GlassColors(
    isDark = false,
    deskGradient = listOf(Color(0xFF2E1B12), Color(0xFF23160F), Color(0xFF180F0A)),
    deskGlowOxblood = OxbloodLeather.copy(alpha = 0.58f),
    deskGlowCandle = Color(0xFFD69A54).copy(alpha = 0.30f),
    deskGlowForest = ForestBookcloth.copy(alpha = 0.55f),
    deskGlowRusset = RussetLeather.copy(alpha = 0.48f),
    deskGlowLight = Color(0xFFF3D9A4).copy(alpha = 0.15f),
    deskVignette = Color(0xFF0B0705).copy(alpha = 0.68f),
    deskGrain = Cream.copy(alpha = 0.038f),
    deskSolid = Color(0xFF1D130D),
    deskScrim = Color(0xFF0F0906).copy(alpha = 0.66f),

    onDesk = Cream,
    onDeskMuted = Color(0xFFD8C4A2),
    onDeskAccent = BrassLight,
    onDeskError = Color(0xFFF2A7A0),
    deskHairline = Brass.copy(alpha = 0.30f),

    chromeTop = Color(0xFF3A2417),
    chromeBottom = Color(0xFF241710),
    chromeSolid = Color(0xFF1C120C),
    chromeBorder = Color(0xFFD5B06B),
    chromeHighlight = Color(0xFFFFE8B8),
    chromeShadow = Color(0xFF0B0604),

    vellumTop = ParchmentLight,
    vellumBottom = Parchment,
    vellumSolid = Color(0xFFF4E8CF),
    vellumBorder = Brass,
    vellumHighlight = Color(0xFFFFFBEB),
    vellumShadow = Color(0xFF160C07),

    overlayTop = Color(0xFFFAF2DF),
    overlayBottom = Color(0xFFF3E7CE),
    overlaySolid = Color(0xFFFAF2DF),
    overlayBorder = Color(0xFFC9A45C),
    overlayHighlight = Color(0xFFFFF8E8),
    overlayShadow = Color(0xFF120A06),

    parchment = Parchment,
    parchmentLight = ParchmentLight,
    agedParchment = AgedParchment,
    codeSurface = Color(0xFFEFE0BF),
    summaryFill = Color(0xFFF1E5CB),
    parchmentBorder = Brass,
    parchmentHighlight = Color(0xFFFFF8E8),
    parchmentShadow = Color(0xFF160C07),
    ink = SepiaInk,
    inkMuted = SepiaMuted,
    inkAccent = WaxSealOxblood,
    auxInk = Color(0xFF315240),

    waxTop = Color(0xFF8E3A33),
    waxBottom = Color(0xFF6A2521),
    waxSolid = WaxSealOxblood,
    waxHighlight = Color(0xFFFFE8C4),
    waxBorder = BrassLight,
    waxShadow = Color(0xFF2A0C0A),
    onWax = Color(0xFFFFF3DC),
    brass = Brass,
    brassLight = BrassLight,

    selectedFill = AgedParchment,
    selectedBorder = WaxSealOxblood,
    fieldBorder = Brass.copy(alpha = 0.55f),
    fieldFocusedBorder = WaxSealOxblood,
    switchTrack = Color(0xFFD9C6A0),
    switchBorder = Color(0xFF9A7C52),
    switchThumb = ParchmentLight,

    chipFill = AgedParchment,
    chipBorder = Brass.copy(alpha = 0.50f),
    userBubbleTop = Color(0xFFE8D5A9),
    userBubbleBottom = Color(0xFFDFC898),
    assistantBubbleTop = Color(0xFFFBF3E2),
    assistantBubbleBottom = Color(0xFFF6EBD4),
    divider = Brass.copy(alpha = 0.30f),
    imagePlaceholder = AgedParchment,
    dragHandle = Brass.copy(alpha = 0.70f),
    coverTints = CoverBindings,
    coverInks = CoverInks,
)

/**
 * Dark theme tokens: charcoal/espresso desk and dark vellum glass, cream ink.
 * Prepared as tokens; selected only when the system is in dark mode.
 */
val DarkGlassColors = GlassColors(
    isDark = true,
    deskGradient = listOf(Color(0xFF120D09), Color(0xFF0F0B08), Color(0xFF0A0705)),
    deskGlowOxblood = Color(0xFF5A2421).copy(alpha = 0.50f),
    deskGlowCandle = Color(0xFFB57E3E).copy(alpha = 0.20f),
    deskGlowForest = Color(0xFF16362B).copy(alpha = 0.45f),
    deskGlowRusset = Color(0xFF4A2A1C).copy(alpha = 0.45f),
    deskGlowLight = Color(0xFFE5C58C).copy(alpha = 0.08f),
    deskVignette = Color(0xFF030201).copy(alpha = 0.78f),
    deskGrain = Cream.copy(alpha = 0.030f),
    deskSolid = Color(0xFF0D0907),
    deskScrim = Color(0xFF050302).copy(alpha = 0.72f),

    onDesk = Color(0xFFF3E5C8),
    onDeskMuted = Color(0xFFCDB99F),
    onDeskAccent = Color(0xFFD9B46A),
    onDeskError = Color(0xFFFFB4A8),
    deskHairline = Brass.copy(alpha = 0.26f),

    chromeTop = Color(0xFF3A281B),
    chromeBottom = Color(0xFF21150E),
    chromeSolid = Color(0xFF150F0A),
    chromeBorder = Color(0xFFD5B06B),
    chromeHighlight = Color(0xFFFFE8B8),
    chromeShadow = Color(0xFF000000),

    vellumTop = Color(0xFF3A2A1E),
    vellumBottom = Color(0xFF2A1D14),
    vellumSolid = Color(0xFF2A1D14),
    vellumBorder = Color(0xFFD5B06B),
    vellumHighlight = Color(0xFFFFE8B8),
    vellumShadow = Color(0xFF000000),

    overlayTop = Color(0xFF3F2C1E),
    overlayBottom = Color(0xFF2C1F15),
    overlaySolid = Color(0xFF33241A),
    overlayBorder = Color(0xFFD5B06B),
    overlayHighlight = Color(0xFFFFE8B8),
    overlayShadow = Color(0xFF000000),

    parchment = Color(0xFF2A1D14),
    parchmentLight = Color(0xFF33241A),
    agedParchment = Color(0xFF3E2C1E),
    codeSurface = Color(0xFF241811),
    summaryFill = Color(0xFF33251A),
    parchmentBorder = Brass,
    parchmentHighlight = Color(0xFFFFE8B8),
    parchmentShadow = Color(0x00000000),
    ink = Color(0xFFF6EAD3),
    inkMuted = Color(0xFFD3BEA3),
    inkAccent = Color(0xFFE6BD7B),
    auxInk = Color(0xFF9FC7AE),

    waxTop = Color(0xFF964038),
    waxBottom = Color(0xFF722B27),
    waxSolid = WaxSealOxblood,
    waxHighlight = Color(0xFFFFE8C4),
    waxBorder = Color(0xFFE0BE79),
    waxShadow = Color(0xFF000000),
    onWax = Color(0xFFFFF3DC),
    brass = Brass,
    brassLight = BrassLight,

    selectedFill = Color(0xFF3E2C1E),
    selectedBorder = Color(0xFFD9B46A),
    fieldBorder = Brass.copy(alpha = 0.45f),
    fieldFocusedBorder = BrassLight,
    switchTrack = Color(0xFF3E2C1E),
    switchBorder = Color(0xFFA9854F),
    switchThumb = Color(0xFFEAD9B4),

    chipFill = Color(0xFF3E2C1E),
    chipBorder = Brass.copy(alpha = 0.45f),
    userBubbleTop = Color(0xFF3F2D1E),
    userBubbleBottom = Color(0xFF352519),
    assistantBubbleTop = Color(0xFF3A2A1E),
    assistantBubbleBottom = Color(0xFF2E2117),
    divider = Brass.copy(alpha = 0.24f),
    imagePlaceholder = Color(0xFF3A2A1E),
    dragHandle = BrassLight.copy(alpha = 0.65f),
    coverTints = CoverBindings,
    coverInks = CoverInks,
)
