package com.adipginting.lecturo.ui.theme

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Scaffold
import androidx.compose.material3.ScaffoldDefaults
import androidx.compose.material3.Shapes
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogProperties
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlin.math.max
import kotlin.random.Random

// ---------------------------------------------------------------------------
// Glass recipes — pure, testable surface recipes that drive every tier.
// ---------------------------------------------------------------------------

/** The four surface tiers of Antiquarian Glass. */
enum class GlassTier {
    /** Tier 1: dark leather-glass chrome — top bars, tabs, floating actions. */
    Chrome,

    /** Tier 2: warm translucent vellum-glass — cards and panels. */
    Vellum,

    /** Tier 3: lamplit vellum — sheets, dialogs, menus. */
    Overlay,

    /** Tier 4: solid aged parchment — rows, bubbles, inputs, reading page. */
    Solid,
}

/**
 * Opacity/blur recipe for one tier. Base colours live in [GlassColors]; these
 * alphas are what the renderer applies, and what the unit tests pin.
 */
data class GlassRecipe(
    val fillTopAlpha: Float,
    val fillBottomAlpha: Float,
    val borderTopAlpha: Float,
    val borderBottomAlpha: Float,
    val highlightAlpha: Float,
    val blurRadiusDp: Int,
    val allowsBlur: Boolean,
    val opaque: Boolean,
)

/**
 * Surface recipe for [tier]. Reduced transparency (or Tier 4 solid content)
 * always yields an opaque fill with no blur.
 */
internal fun glassRecipe(
    dark: Boolean,
    reducedTransparency: Boolean,
    tier: GlassTier,
): GlassRecipe {
    if (tier == GlassTier.Solid) {
        return GlassRecipe(
            fillTopAlpha = 1f,
            fillBottomAlpha = 1f,
            borderTopAlpha = 0.45f,
            borderBottomAlpha = 0.28f,
            highlightAlpha = 0f,
            blurRadiusDp = 0,
            allowsBlur = false,
            opaque = true,
        )
    }
    if (reducedTransparency) {
        return GlassRecipe(
            fillTopAlpha = 1f,
            fillBottomAlpha = 1f,
            borderTopAlpha = 0.42f,
            borderBottomAlpha = 0.26f,
            highlightAlpha = 0f,
            blurRadiusDp = 0,
            allowsBlur = false,
            opaque = true,
        )
    }
    return when (tier) {
        GlassTier.Chrome -> if (dark) {
            GlassRecipe(0.84f, 0.74f, 0.50f, 0.26f, 0.10f, 24, true, false)
        } else {
            GlassRecipe(0.74f, 0.64f, 0.55f, 0.30f, 0.14f, 24, true, false)
        }

        GlassTier.Vellum -> if (dark) {
            GlassRecipe(0.90f, 0.84f, 0.45f, 0.26f, 0.16f, 18, true, false)
        } else {
            // Vellum stays at >= 0.80 so sepia-muted text keeps WCAG AA on the
            // darkest leather behind it (see GlassTokensTest).
            GlassRecipe(0.86f, 0.80f, 0.70f, 0.42f, 0.60f, 18, true, false)
        }

        GlassTier.Overlay -> if (dark) {
            GlassRecipe(0.95f, 0.92f, 0.55f, 0.34f, 0.18f, 28, true, false)
        } else {
            GlassRecipe(0.94f, 0.90f, 0.80f, 0.50f, 0.65f, 28, true, false)
        }

        GlassTier.Solid -> error("handled above")
    }
}

// ---------------------------------------------------------------------------
// Shapes & composition locals
// ---------------------------------------------------------------------------

object GlassShapes {
    val card = RoundedCornerShape(24.dp)
    val topBar = RoundedCornerShape(22.dp)
    val tabs = RoundedCornerShape(20.dp)
    val dialog = RoundedCornerShape(26.dp)
    val sheet = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    val input = RoundedCornerShape(14.dp)
    val chip = RoundedCornerShape(50)
    val button = RoundedCornerShape(14.dp)
    val emptyState = RoundedCornerShape(28.dp)
    val bubbleUser = RoundedCornerShape(
        topStart = 22.dp,
        topEnd = 22.dp,
        bottomStart = 22.dp,
        bottomEnd = 6.dp,
    )
    val bubbleAssistant = RoundedCornerShape(
        topStart = 22.dp,
        topEnd = 22.dp,
        bottomEnd = 22.dp,
        bottomStart = 6.dp,
    )

    val materialShapes = Shapes(
        extraSmall = RoundedCornerShape(8.dp),
        small = RoundedCornerShape(12.dp),
        medium = RoundedCornerShape(16.dp),
        large = RoundedCornerShape(22.dp),
        extraLarge = RoundedCornerShape(28.dp),
    )
}

val LocalGlassColors = staticCompositionLocalOf { LightGlassColors }

/** Persisted "Glass effects" preference; false renders solid surfaces. */
val LocalGlassEnabled = compositionLocalOf { true }

/** Haze state for the current screen, if its chrome may blur content. */
val LocalGlassHazeState = compositionLocalOf<HazeState?> { null }

/** True while drawing on dark leather chrome, so accents can switch to brass. */
val LocalGlassOnChrome = compositionLocalOf { false }

// ---------------------------------------------------------------------------
// Backdrop
// ---------------------------------------------------------------------------

/**
 * The static library-desk backdrop: espresso leather, oxblood/forest glows,
 * a pool of candle light, grain and a vignette. No animation. With glass
 * effects off it becomes a flat solid leather colour.
 */
@Composable
fun AmbientGlassBackground(modifier: Modifier = Modifier) {
    val palette = LocalGlassColors.current
    val glassOn = LocalGlassEnabled.current
    val grain = remember(palette.isDark) {
        val random = Random(if (palette.isDark) 29 else 11)
        List(300) { Offset(random.nextFloat(), random.nextFloat()) }
    }
    Canvas(modifier) {
        if (!glassOn) {
            drawRect(palette.deskSolid)
            return@Canvas
        }
        val w = size.width
        val h = size.height
        drawRect(
            brush = Brush.linearGradient(
                colors = palette.deskGradient,
                start = Offset(w * 0.10f, 0f),
                end = Offset(w * 0.90f, h),
            ),
        )
        fun glow(cx: Float, cy: Float, radius: Float, color: Color) {
            val center = Offset(w * cx, h * cy)
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(color, color.copy(alpha = 0f)),
                    center = center,
                    radius = radius,
                ),
                radius = radius,
                center = center,
            )
        }
        glow(0.02f, 0.02f, w * 1.10f, palette.deskGlowOxblood)
        glow(1.02f, 0.10f, w * 0.90f, palette.deskGlowCandle)
        glow(0.06f, 0.72f, w * 0.95f, palette.deskGlowForest)
        glow(0.94f, 0.94f, w * 0.85f, palette.deskGlowRusset)
        glow(0.50f, 0.36f, w * 0.72f, palette.deskGlowLight)

        // Vignette: the desk falls into shadow at the edges.
        drawRect(
            brush = Brush.radialGradient(
                colorStops = arrayOf(
                    0f to Color.Transparent,
                    0.55f to Color.Transparent,
                    1f to palette.deskVignette,
                ),
                center = Offset(w * 0.5f, h * 0.42f),
                radius = max(w, h) * 0.80f,
            ),
        )
        // Paper/leather grain.
        val points = grain.map { Offset(it.x * w, it.y * h) }
        drawPoints(
            points = points,
            pointMode = PointMode.Points,
            color = palette.deskGrain,
            strokeWidth = 1.2.dp.toPx(),
            cap = StrokeCap.Round,
        )
    }
}

// ---------------------------------------------------------------------------
// Surface modifiers
// ---------------------------------------------------------------------------

/**
 * Draws one of the four Antiquarian Glass tiers behind this composable.
 *
 * [allowBlur] opts a fixed piece of chrome/overlay into Haze backdrop blur;
 * scrolling rows, bubbles, inputs and reading surfaces never pass it. On
 * devices without a reliable RenderEffect Haze falls back to its scrim tint,
 * and our own translucent fill still carries the look.
 */
@Composable
fun Modifier.glassSurface(
    tier: GlassTier,
    shape: Shape,
    selected: Boolean = false,
    allowBlur: Boolean = false,
    showShadow: Boolean = true,
    enabled: Boolean = LocalGlassEnabled.current,
    hazeState: HazeState? = LocalGlassHazeState.current,
): Modifier {
    val palette = LocalGlassColors.current
    val recipe = glassRecipe(palette.isDark, reducedTransparency = !enabled, tier = tier)
    val isGlass = tier != GlassTier.Solid && enabled
    val useSelected = selected && tier != GlassTier.Chrome

    val fillTopBase = when (tier) {
        GlassTier.Chrome -> palette.chromeTop
        GlassTier.Vellum -> palette.vellumTop
        GlassTier.Overlay -> palette.overlayTop
        GlassTier.Solid -> palette.parchment
    }
    val fillBottomBase = when (tier) {
        GlassTier.Chrome -> palette.chromeBottom
        GlassTier.Vellum -> palette.vellumBottom
        GlassTier.Overlay -> palette.overlayBottom
        GlassTier.Solid -> palette.parchment
    }
    val solidFill = when (tier) {
        GlassTier.Chrome -> palette.chromeSolid
        GlassTier.Vellum -> palette.vellumSolid
        GlassTier.Overlay -> palette.overlaySolid
        GlassTier.Solid -> palette.parchment
    }
    val borderBase = when (tier) {
        GlassTier.Chrome -> palette.chromeBorder
        GlassTier.Vellum -> palette.vellumBorder
        GlassTier.Overlay -> palette.overlayBorder
        GlassTier.Solid -> palette.parchmentBorder
    }
    val highlightBase = when (tier) {
        GlassTier.Chrome -> palette.chromeHighlight
        GlassTier.Vellum -> palette.vellumHighlight
        GlassTier.Overlay -> palette.overlayHighlight
        GlassTier.Solid -> palette.parchmentHighlight
    }
    val shadowBase = when (tier) {
        GlassTier.Chrome -> palette.chromeShadow
        GlassTier.Vellum -> palette.vellumShadow
        GlassTier.Overlay -> palette.overlayShadow
        GlassTier.Solid -> palette.parchmentShadow
    }
    val elevation = when (tier) {
        GlassTier.Chrome -> 12.dp
        GlassTier.Vellum -> 10.dp
        GlassTier.Overlay -> 18.dp
        GlassTier.Solid -> 6.dp
    }
    val highlightAlpha = when {
        useSelected -> if (palette.isDark) 0.12f else 0.34f
        tier == GlassTier.Solid -> if (palette.isDark) 0.12f else 0.36f
        else -> recipe.highlightAlpha
    }

    val topColor = when {
        useSelected -> palette.selectedFill
        isGlass -> fillTopBase.copy(alpha = recipe.fillTopAlpha)
        else -> solidFill
    }
    val bottomColor = when {
        useSelected -> palette.selectedFill
        isGlass -> fillBottomBase.copy(alpha = recipe.fillBottomAlpha)
        else -> solidFill
    }
    val fillBrush: Brush = if (highlightAlpha > 0f) {
        Brush.linearGradient(
            colorStops = arrayOf(
                0f to highlightBase.copy(alpha = highlightAlpha),
                0.10f to topColor,
                1f to bottomColor,
            ),
        )
    } else {
        SolidColor(topColor)
    }

    val borderColor = if (useSelected) palette.selectedBorder else borderBase
    val borderTopAlpha = when {
        useSelected -> 0.86f
        !enabled -> 0.38f
        tier == GlassTier.Solid -> 0.45f
        else -> recipe.borderTopAlpha
    }
    val borderBottomAlpha = when {
        useSelected -> 0.56f
        !enabled -> 0.24f
        tier == GlassTier.Solid -> 0.28f
        else -> recipe.borderBottomAlpha
    }
    val borderBrush = Brush.verticalGradient(
        listOf(
            borderColor.copy(alpha = borderTopAlpha),
            borderColor.copy(alpha = borderBottomAlpha),
        ),
    )

    var modifier = this
    if (showShadow) {
        val shadow = shadowBase.copy(alpha = if (palette.isDark) 0.55f else 0.38f)
        modifier = modifier.shadow(
            elevation = elevation,
            shape = shape,
            clip = false,
            ambientColor = shadow,
            spotColor = shadow,
        )
    }
    modifier = modifier.clip(shape)
    if (isGlass && allowBlur && recipe.allowsBlur && hazeState != null) {
        val tintAlpha = when (tier) {
            GlassTier.Chrome -> if (palette.isDark) 0.12f else 0.10f
            GlassTier.Vellum -> 0.08f
            GlassTier.Overlay -> 0.10f
            GlassTier.Solid -> 0f
        }
        val fallbackAlpha = when (tier) {
            GlassTier.Chrome -> 0.60f
            GlassTier.Vellum -> 0.86f
            GlassTier.Overlay -> 0.88f
            GlassTier.Solid -> 0f
        }
        modifier = modifier.hazeEffect(
            state = hazeState,
            style = HazeStyle(
                backgroundColor = Color.Transparent,
                tint = HazeTint(fillBottomBase.copy(alpha = tintAlpha)),
                blurRadius = recipe.blurRadiusDp.dp,
                noiseFactor = 0.04f,
                fallbackTint = HazeTint(fillBottomBase.copy(alpha = fallbackAlpha)),
            ),
        )
    }
    return modifier
        .background(fillBrush, shape)
        .border(BorderStroke(1.dp, borderBrush), shape)
}

/**
 * Tier 4 solid parchment with the same top-left sheen and brass hairline as
 * the glass tiers, for reading surfaces, bubbles and context cards.
 */
@Composable
fun Modifier.parchmentSurface(
    shape: Shape,
    fillTop: Color = LocalGlassColors.current.parchment,
    fillBottom: Color = LocalGlassColors.current.parchment,
    borderColor: Color = LocalGlassColors.current.parchmentBorder,
    highlightColor: Color = LocalGlassColors.current.parchmentHighlight,
    elevation: Dp = 6.dp,
): Modifier {
    val palette = LocalGlassColors.current
    val sheen = if (palette.isDark) 0.10f else 0.55f
    val fill = Brush.linearGradient(
        colorStops = arrayOf(
            0f to highlightColor.copy(alpha = sheen),
            0.10f to fillTop,
            1f to fillBottom,
        ),
    )
    val border = Brush.verticalGradient(
        listOf(
            borderColor.copy(alpha = 0.55f),
            borderColor.copy(alpha = 0.30f),
        ),
    )
    val shadow = palette.parchmentShadow.copy(alpha = if (palette.isDark) 0.50f else 0.36f)
    return this
        .shadow(
            elevation = elevation,
            shape = shape,
            clip = false,
            ambientColor = shadow,
            spotColor = shadow,
        )
        .clip(shape)
        .background(fill, shape)
        .border(1.dp, border, shape)
}

/**
 * Wax-seal oxblood glass for the one primary action on a screen: FAB, send
 * button and primary buttons. Brass hairline + cream inner highlight.
 */
@Composable
fun Modifier.glassAccent(
    shape: Shape = CircleShape,
    showShadow: Boolean = true,
    allowBlur: Boolean = false,
    enabled: Boolean = LocalGlassEnabled.current,
    hazeState: HazeState? = LocalGlassHazeState.current,
): Modifier {
    val palette = LocalGlassColors.current
    var modifier = this
    if (showShadow) {
        val shadow = palette.waxShadow.copy(alpha = if (palette.isDark) 0.55f else 0.42f)
        modifier = modifier.shadow(
            elevation = 9.dp,
            shape = shape,
            clip = false,
            ambientColor = shadow,
            spotColor = shadow,
        )
    }
    modifier = modifier.clip(shape)
    if (enabled && allowBlur && hazeState != null) {
        modifier = modifier.hazeEffect(
            state = hazeState,
            style = HazeStyle(
                backgroundColor = Color.Transparent,
                tint = HazeTint(palette.waxBottom.copy(alpha = 0.14f)),
                blurRadius = 20.dp,
                noiseFactor = 0.04f,
                fallbackTint = HazeTint(palette.waxBottom.copy(alpha = 0.85f)),
            ),
        )
    }
    val fill: Brush = if (enabled) {
        Brush.linearGradient(
            colorStops = arrayOf(
                0f to palette.waxHighlight.copy(alpha = if (palette.isDark) 0.22f else 0.32f),
                0.15f to palette.waxTop,
                1f to palette.waxBottom,
            ),
        )
    } else {
        SolidColor(palette.waxSolid)
    }
    val borderBrush = Brush.verticalGradient(
        listOf(
            palette.waxBorder.copy(alpha = 0.85f),
            palette.brass.copy(alpha = 0.50f),
        ),
    )
    return modifier
        .background(fill, shape)
        .border(1.dp, borderBrush, shape)
}

// ---------------------------------------------------------------------------
// Cards, notices, buttons, inputs
// ---------------------------------------------------------------------------

/**
 * A glass or parchment card. Clickable cards clip their ripple to [shape] and
 * keep the whole surface as the touch target (Material's 48dp minimum applies
 * to the callers that make short rows, e.g. [GlassChip]).
 */
@Composable
fun GlassCard(
    modifier: Modifier = Modifier,
    tier: GlassTier = GlassTier.Vellum,
    shape: Shape = GlassShapes.card,
    selected: Boolean = false,
    onClick: (() -> Unit)? = null,
    onLongClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    contentPadding: PaddingValues = PaddingValues(16.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalGlassColors.current
    val interaction = when {
        onClick != null && onLongClick != null -> Modifier.combinedClickable(
            enabled = enabled,
            onClick = onClick,
            onLongClick = onLongClick,
        )

        onClick != null -> Modifier.clickable(enabled = enabled, onClick = onClick)
        else -> Modifier
    }
    val ink = if (tier == GlassTier.Chrome) palette.onDesk else palette.ink
    CompositionLocalProvider(
        LocalContentColor provides ink,
        LocalGlassOnChrome provides (tier == GlassTier.Chrome),
    ) {
        Column(
            modifier = modifier
                .glassSurface(
                    tier = tier,
                    shape = shape,
                    selected = selected,
                    allowBlur = false,
                )
                .then(interaction)
                .padding(contentPadding),
            content = content,
        )
    }
}

/** A solid parchment card with custom filling, for bubbles and excerpts. */
@Composable
fun GlassParchmentCard(
    modifier: Modifier = Modifier,
    shape: Shape = GlassShapes.card,
    fillTop: Color = LocalGlassColors.current.parchment,
    fillBottom: Color = LocalGlassColors.current.parchment,
    borderColor: Color = LocalGlassColors.current.parchmentBorder,
    contentPadding: PaddingValues = PaddingValues(16.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val palette = LocalGlassColors.current
    CompositionLocalProvider(LocalContentColor provides palette.ink) {
        Column(
            modifier = modifier
                .parchmentSurface(
                    shape = shape,
                    fillTop = fillTop,
                    fillBottom = fillBottom,
                    borderColor = borderColor,
                )
                .padding(contentPadding),
            content = content,
        )
    }
}

/**
 * A small solid parchment notice, legible on both desk and vellum. Failures
 * carry a plain sentence, optional hidden diagnostics, and the actions to
 * recover (dismiss, retry, configure).
 */
@Composable
fun GlassNotice(
    text: String,
    modifier: Modifier = Modifier,
    isError: Boolean = false,
    title: String? = null,
    details: String? = null,
    onDismiss: (() -> Unit)? = null,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
    secondaryActionLabel: String? = null,
    onSecondaryAction: (() -> Unit)? = null,
) {
    val palette = LocalGlassColors.current
    val error = MaterialTheme.colorScheme.error
    var showDetails by remember(details) { mutableStateOf(false) }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .parchmentSurface(
                shape = RoundedCornerShape(14.dp),
                fillTop = palette.parchmentLight,
                fillBottom = palette.parchmentLight,
                borderColor = if (isError) error.copy(alpha = 0.55f) else palette.parchmentBorder,
                elevation = 2.dp,
            )
            .padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(modifier = Modifier.weight(1f)) {
                title?.let {
                    Text(
                        text = it,
                        style = MaterialTheme.typography.titleSmall,
                        color = if (isError) error else palette.ink,
                    )
                }
                Text(
                    text = text,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (isError) error else palette.inkMuted,
                    modifier = if (title != null) Modifier.padding(top = 2.dp) else Modifier,
                )
            }
            if (onDismiss != null) {
                IconButton(onClick = onDismiss) {
                    Icon(
                        imageVector = Icons.Filled.Close,
                        contentDescription = "Dismiss",
                        tint = if (isError) error else palette.inkMuted,
                    )
                }
            }
        }
        if (details != null) {
            TextButton(onClick = { showDetails = !showDetails }) {
                Text(if (showDetails) "Hide details" else "Details")
            }
            if (showDetails) {
                Text(
                    text = details,
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                    modifier = Modifier.padding(start = 4.dp, end = 4.dp, bottom = 4.dp),
                )
            }
        }
        if (actionLabel != null && onAction != null ||
            secondaryActionLabel != null && onSecondaryAction != null
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = androidx.compose.foundation.layout.Arrangement.End,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (secondaryActionLabel != null && onSecondaryAction != null) {
                    TextButton(onClick = onSecondaryAction) { Text(secondaryActionLabel) }
                }
                if (actionLabel != null && onAction != null) {
                    TextButton(onClick = onAction) { Text(actionLabel) }
                }
            }
        }
    }
}

/** Button colors for transparent-container buttons drawn over [glassAccent]. */
@Composable
private fun waxButtonColors(): androidx.compose.material3.ButtonColors {
    val palette = LocalGlassColors.current
    return ButtonDefaults.buttonColors(
        containerColor = Color.Transparent,
        contentColor = palette.onWax,
        disabledContainerColor = Color.Transparent,
        disabledContentColor = palette.onWax,
    )
}

/** Wax-seal oxblood primary button: the single main action on a surface. */
@Composable
fun GlassPrimaryButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = GlassShapes.button,
    contentPadding: PaddingValues = PaddingValues(horizontal = 22.dp, vertical = 12.dp),
    content: @Composable RowScope.() -> Unit,
) {
    Button(
        onClick = onClick,
        modifier = modifier
            .alpha(if (enabled) 1f else 0.50f)
            .glassAccent(shape = shape, showShadow = enabled),
        enabled = enabled,
        shape = shape,
        colors = waxButtonColors(),
        contentPadding = contentPadding,
        content = content,
    )
}

/** Parchment secondary button for placement on the desk or over a page. */
@Composable
fun GlassTonalButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = GlassShapes.button,
    contentPadding: PaddingValues = PaddingValues(horizontal = 20.dp, vertical = 10.dp),
    content: @Composable RowScope.() -> Unit,
) {
    val palette = LocalGlassColors.current
    Button(
        onClick = onClick,
        modifier = modifier
            .alpha(if (enabled) 1f else 0.50f)
            .parchmentSurface(
                shape = shape,
                fillTop = palette.parchmentLight,
                fillBottom = palette.parchment,
                borderColor = palette.parchmentBorder,
            ),
        enabled = enabled,
        shape = shape,
        colors = ButtonDefaults.buttonColors(
            containerColor = Color.Transparent,
            contentColor = palette.ink,
            disabledContainerColor = Color.Transparent,
            disabledContentColor = palette.ink,
        ),
        contentPadding = contentPadding,
        content = content,
    )
}

/** Text button for use directly on the dark leather desk (brass label). */
@Composable
fun GlassDeskTextButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    val palette = LocalGlassColors.current
    TextButton(
        onClick = onClick,
        modifier = modifier,
        enabled = enabled,
        colors = ButtonDefaults.textButtonColors(
            contentColor = palette.onDeskAccent,
            disabledContentColor = palette.onDeskMuted.copy(alpha = 0.5f),
        ),
        content = content,
    )
}

/** The wax-seal floating action button. */
@Composable
fun GlassFab(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val palette = LocalGlassColors.current
    FloatingActionButton(
        onClick = onClick,
        modifier = modifier.glassAccent(shape = CircleShape, allowBlur = true),
        shape = CircleShape,
        containerColor = Color.Transparent,
        contentColor = palette.onWax,
        elevation = FloatingActionButtonDefaults.elevation(
            defaultElevation = 0.dp,
            pressedElevation = 0.dp,
            focusedElevation = 0.dp,
            hoveredElevation = 0.dp,
        ),
        content = content,
    )
}

/** Round wax-seal send button used by both composers. */
@Composable
fun GlassSendButton(
    onClick: () -> Unit,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val palette = LocalGlassColors.current
    FilledIconButton(
        onClick = onClick,
        modifier = modifier
            .alpha(if (enabled) 1f else 0.45f)
            .glassAccent(shape = CircleShape, showShadow = enabled),
        enabled = enabled,
        shape = CircleShape,
        colors = IconButtonDefaults.filledIconButtonColors(
            containerColor = Color.Transparent,
            contentColor = palette.onWax,
            disabledContainerColor = Color.Transparent,
            disabledContentColor = palette.onWax,
        ),
        content = content,
    )
}

/** A parchment prompt chip with a full 48dp touch target. */
@Composable
fun GlassChip(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val palette = LocalGlassColors.current
    Box(
        modifier = modifier
            .alpha(if (enabled) 1f else 0.50f)
            .heightIn(min = 48.dp)
            .glassSurface(
                tier = GlassTier.Solid,
                shape = GlassShapes.chip,
                allowBlur = false,
                showShadow = false,
            )
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelLarge,
            color = palette.ink,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Solid parchment text field: Tier 4, no glass or blur behind the text. */
@Composable
fun GlassTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    singleLine: Boolean = false,
    minLines: Int = 1,
    placeholder: String? = null,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
) {
    val palette = LocalGlassColors.current
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier,
        enabled = enabled,
        label = { Text(label) },
        placeholder = placeholder?.let { text -> { Text(text) } },
        singleLine = singleLine,
        minLines = minLines,
        visualTransformation = visualTransformation,
        keyboardOptions = keyboardOptions,
        shape = GlassShapes.input,
        colors = OutlinedTextFieldDefaults.colors(
            focusedTextColor = palette.ink,
            unfocusedTextColor = palette.ink,
            disabledTextColor = palette.inkMuted.copy(alpha = 0.6f),
            focusedContainerColor = palette.parchmentLight,
            unfocusedContainerColor = palette.parchmentLight,
            disabledContainerColor = palette.parchmentLight.copy(alpha = 0.65f),
            cursorColor = palette.inkAccent,
            focusedBorderColor = palette.fieldFocusedBorder,
            unfocusedBorderColor = palette.fieldBorder,
            disabledBorderColor = palette.parchmentBorder.copy(alpha = 0.25f),
            focusedLabelColor = palette.fieldFocusedBorder,
            unfocusedLabelColor = palette.inkMuted,
            disabledLabelColor = palette.inkMuted.copy(alpha = 0.5f),
            focusedPlaceholderColor = palette.inkMuted,
            unfocusedPlaceholderColor = palette.inkMuted,
            disabledPlaceholderColor = palette.inkMuted.copy(alpha = 0.5f),
        ),
    )
}

/** Parchment-and-wax switch. */
@Composable
fun GlassSwitch(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val palette = LocalGlassColors.current
    Switch(
        checked = checked,
        onCheckedChange = onCheckedChange,
        modifier = modifier,
        enabled = enabled,
        colors = SwitchDefaults.colors(
            checkedThumbColor = palette.onWax,
            checkedTrackColor = palette.waxSolid,
            checkedBorderColor = palette.brassLight.copy(alpha = 0.75f),
            uncheckedThumbColor = palette.switchThumb,
            uncheckedTrackColor = palette.switchTrack,
            uncheckedBorderColor = palette.switchBorder,
            disabledCheckedThumbColor = palette.onWax.copy(alpha = 0.6f),
            disabledCheckedTrackColor = palette.waxSolid.copy(alpha = 0.5f),
            disabledUncheckedThumbColor = palette.switchThumb.copy(alpha = 0.5f),
            disabledUncheckedTrackColor = palette.switchTrack.copy(alpha = 0.5f),
            disabledUncheckedBorderColor = palette.switchBorder.copy(alpha = 0.4f),
        ),
    )
}

/**
 * Lamplit-vellum dialog (Tier 3). Built on [BasicAlertDialog] so the glass
 * layer is the surface itself rather than a Material container behind it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GlassAlertDialog(
    onDismissRequest: () -> Unit,
    title: (@Composable () -> Unit)? = null,
    text: (@Composable () -> Unit)? = null,
    confirmButton: @Composable () -> Unit,
    dismissButton: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val palette = LocalGlassColors.current
    CompositionLocalProvider(LocalContentColor provides palette.ink) {
        BasicAlertDialog(
            onDismissRequest = onDismissRequest,
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 28.dp)
                    .imePadding(),
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    modifier = modifier
                        .widthIn(max = 520.dp)
                        .fillMaxWidth()
                        .glassSurface(
                            tier = GlassTier.Overlay,
                            shape = GlassShapes.dialog,
                            allowBlur = false,
                        )
                        .padding(24.dp),
                ) {
                    title?.let {
                        Box(modifier = Modifier.padding(bottom = 12.dp)) { it() }
                    }
                    text?.let {
                        Box { it() }
                    }
                    Spacer(modifier = Modifier.height(20.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = androidx.compose.foundation.layout.Arrangement.End,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        dismissButton?.invoke()
                        if (dismissButton != null) Spacer(modifier = Modifier.width(4.dp))
                        confirmButton()
                    }
                }
            }
        }
    }
}

/**
 * Shared empty/error state: a vellum card with a brass-ringed medallion.
 * [action] sits below the copy for buttons such as "Configure".
 */
@Composable
fun GlassEmptyState(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    message: String,
    modifier: Modifier = Modifier,
    action: (@Composable () -> Unit)? = null,
) {
    val palette = LocalGlassColors.current
    CompositionLocalProvider(LocalContentColor provides palette.ink) {
        Column(
            modifier = modifier
                .glassSurface(
                    tier = GlassTier.Vellum,
                    shape = GlassShapes.emptyState,
                    allowBlur = false,
                )
                .padding(horizontal = 24.dp, vertical = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                modifier = Modifier
                    .size(64.dp)
                    .clip(CircleShape)
                    .background(
                        Brush.linearGradient(
                            listOf(palette.parchmentLight, palette.agedParchment),
                        ),
                    )
                    .border(
                        width = 1.dp,
                        brush = Brush.verticalGradient(
                            listOf(
                                palette.brassLight.copy(alpha = 0.90f),
                                palette.brass.copy(alpha = 0.45f),
                            ),
                        ),
                        shape = CircleShape,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = palette.inkAccent,
                    modifier = Modifier.size(28.dp),
                )
            }
            Spacer(modifier = Modifier.height(16.dp))
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge,
                color = palette.ink,
                textAlign = TextAlign.Center,
            )
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkMuted,
                textAlign = TextAlign.Center,
            )
            if (action != null) {
                Spacer(modifier = Modifier.height(14.dp))
                action()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Chrome: top bars, brand, tabs, section headers, divider
// ---------------------------------------------------------------------------

/** Cream title text sized for a dark leather-glass top bar. */
@Composable
fun ChromeTitle(
    text: String,
    modifier: Modifier = Modifier,
    maxLines: Int = 1,
) {
    Text(
        text = text,
        modifier = modifier,
        style = MaterialTheme.typography.titleLarge,
        color = LocalGlassColors.current.onDesk,
        fontWeight = FontWeight.SemiBold,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

/** A small tooled-leather emblem with the library glyph, for the top bar. */
@Composable
fun BrandMark(modifier: Modifier = Modifier) {
    val palette = LocalGlassColors.current
    val shape = RoundedCornerShape(11.dp)
    Box(
        modifier = modifier
            .size(36.dp)
            .shadow(
                elevation = 5.dp,
                shape = shape,
                clip = false,
                ambientColor = palette.waxShadow.copy(alpha = 0.45f),
                spotColor = palette.waxShadow.copy(alpha = 0.45f),
            )
            .clip(shape)
            .background(
                Brush.linearGradient(
                    colorStops = arrayOf(
                        0f to palette.waxHighlight.copy(alpha = 0.32f),
                        0.18f to palette.waxTop,
                        1f to palette.waxBottom,
                    ),
                ),
            )
            .border(
                width = 1.dp,
                brush = Brush.verticalGradient(
                    listOf(
                        palette.brassLight.copy(alpha = 0.90f),
                        palette.brass.copy(alpha = 0.55f),
                    ),
                ),
                shape = shape,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = Icons.Filled.Library,
            contentDescription = null,
            tint = palette.onWax,
            modifier = Modifier.size(19.dp),
        )
    }
}

/**
 * Floating Tier 1 chrome bar. It handles status-bar insets itself and leaves
 * the area around the rounded bar transparent, so content scrolls under it and
 * Haze can blur what passes behind.
 */
@Composable
fun GlassTopAppBar(
    title: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    navigationIcon: (@Composable () -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    horizontalMargin: Dp = 12.dp,
    allowBlur: Boolean = true,
) {
    val palette = LocalGlassColors.current
    // A leather scrim covers the status-bar inset and the gaps around the
    // floating bar, so scrolling cards never show through under light status
    // icons.
    val scrim = Brush.verticalGradient(
        colorStops = arrayOf(
            0f to palette.chromeSolid.copy(alpha = 0.96f),
            0.86f to palette.chromeSolid.copy(alpha = 0.90f),
            1f to palette.chromeSolid.copy(alpha = 0.72f),
        ),
    )
    Box(
        modifier = modifier
            .fillMaxWidth()
            .background(scrim)
            .statusBarsPadding()
            .padding(
                start = horizontalMargin,
                end = horizontalMargin,
                top = 8.dp,
                bottom = 4.dp,
            ),
    ) {
        CompositionLocalProvider(
            LocalContentColor provides palette.onDesk,
            LocalGlassOnChrome provides true,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp)
                    .glassSurface(
                        tier = GlassTier.Chrome,
                        shape = GlassShapes.topBar,
                        allowBlur = allowBlur,
                    )
                    .padding(
                        start = if (navigationIcon != null) 4.dp else 18.dp,
                        end = 4.dp,
                    ),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                navigationIcon?.invoke()
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .padding(horizontal = 8.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    title()
                }
                actions()
            }
        }
    }
}

/**
 * An icon action with a long-press tooltip and a content description, for the
 * chrome's icon-only controls. [content] is normally an [Icon] whose
 * contentDescription names the action as well.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GlassTooltipButton(
    tooltip: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable () -> Unit,
) {
    val state = rememberTooltipState()
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(),
        tooltip = { PlainTooltip { Text(tooltip) } },
        state = state,
    ) {
        IconButton(onClick = onClick, modifier = modifier, enabled = enabled) {
            content()
        }
    }
}

/** A labelled, polite-live progress indicator for loading states. */
@Composable
fun GlassLoadingIndicator(
    label: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalGlassColors.current
    CircularProgressIndicator(
        modifier = modifier.semantics {
            contentDescription = label
            liveRegion = LiveRegionMode.Polite
        },
        color = palette.onDeskAccent,
        trackColor = palette.onDeskMuted.copy(alpha = 0.20f),
    )
}

/** Marks a loading/selection count as a polite live region. */
fun Modifier.liveStatus(): Modifier = semantics {
    liveRegion = LiveRegionMode.Polite
}

/**
 * Leather-glass segmented control (Tier 1) with a wax-seal selected pill.
 * Tabs are selectable (Role.Tab) and the group exposes selectableGroup().
 */
@Composable
fun GlassSegmentedTabs(
    tabs: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    allowBlur: Boolean = true,
) {
    val palette = LocalGlassColors.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .glassSurface(
                tier = GlassTier.Chrome,
                shape = GlassShapes.tabs,
                allowBlur = allowBlur,
            )
            .padding(4.dp)
            .selectableGroup(),
        horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(4.dp),
    ) {
        tabs.forEachIndexed { index, title ->
            val selected = index == selectedIndex
            val pillShape = RoundedCornerShape(16.dp)
            val base = Modifier
                .weight(1f)
                .height(48.dp)
                .clip(pillShape)
            val background = if (selected) {
                base.glassAccent(shape = pillShape, showShadow = false)
            } else {
                base
            }
            Box(
                modifier = background
                    .selectable(
                        selected = selected,
                        onClick = { onSelect(index) },
                        role = Role.Tab,
                    )
                    .padding(horizontal = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    color = if (selected) palette.onWax else palette.onDeskMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** A brass diamond, small-caps label and hairline for sections on the desk. */
@Composable
fun DeskSectionHeader(
    text: String,
    modifier: Modifier = Modifier,
) {
    val palette = LocalGlassColors.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .rotate(45f)
                .background(palette.onDeskAccent, RoundedCornerShape(1.dp)),
        )
        Spacer(modifier = Modifier.width(10.dp))
        Text(
            text = text.uppercase(),
            style = MaterialTheme.typography.labelLarge,
            color = palette.onDeskAccent,
            letterSpacing = 1.2.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(modifier = Modifier.width(10.dp))
        HorizontalDivider(
            modifier = Modifier.weight(1f),
            thickness = 1.dp,
            color = palette.deskHairline,
        )
    }
}

/** A brass hairline separator for use on vellum. */
@Composable
fun GlassDivider(modifier: Modifier = Modifier) {
    HorizontalDivider(
        modifier = modifier,
        thickness = 1.dp,
        color = LocalGlassColors.current.divider,
    )
}

// ---------------------------------------------------------------------------
// Screen frame
// ---------------------------------------------------------------------------

/**
 * The shared screen frame: a transparent Material [Scaffold] over the app's
 * desk backdrop, with the content wrapped as the Haze source so fixed chrome
 * (top bars, tabs, FABs) can blur what scrolls behind it. With glass effects
 * off the scaffold becomes a solid leather desk and no source is registered.
 */
@Composable
fun GlassScaffold(
    modifier: Modifier = Modifier,
    hazeState: HazeState = rememberHazeState(),
    topBar: @Composable () -> Unit = {},
    floatingActionButton: @Composable () -> Unit = {},
    contentWindowInsets: WindowInsets = ScaffoldDefaults.contentWindowInsets,
    content: @Composable (PaddingValues) -> Unit,
) {
    val palette = LocalGlassColors.current
    val glassOn = LocalGlassEnabled.current
    val scheme = MaterialTheme.colorScheme
    CompositionLocalProvider(LocalGlassHazeState provides hazeState) {
        Scaffold(
            modifier = modifier.fillMaxSize(),
            containerColor = if (glassOn) Color.Transparent else scheme.background,
            contentColor = if (glassOn) palette.onDesk else scheme.onBackground,
            contentWindowInsets = contentWindowInsets,
            topBar = topBar,
            floatingActionButton = floatingActionButton,
        ) { padding ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .then(if (glassOn) Modifier.hazeSource(hazeState) else Modifier),
            ) {
                content(padding)
            }
        }
    }
}
