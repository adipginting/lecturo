package com.adipginting.lecturo.reader

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.adipginting.lecturo.ui.theme.GlassPrimaryButton
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.glassSurface
import kotlin.math.roundToInt

/**
 * The screenshot crop overlay: the page dims, a rectangle with grab handles
 * stands over it, and confirming hands the rectangle's area back in overlay
 * pixels. Where those pixels live on screen is the caller's problem — it
 * reports its own window bounds through [onBounds] for exactly that.
 */
@Composable
internal fun CaptureOverlay(
    onBounds: (IntOffset, IntSize) -> Unit,
    onConfirm: (CropRect) -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var area by remember { mutableStateOf(IntSize.Zero) }
    var crop by remember(area) {
        mutableStateOf(initialCropRect(area.width.toFloat(), area.height.toFloat()))
    }
    val density = LocalDensity.current
    val slop = with(density) { 24.dp.toPx() }
    val minSize = with(density) { 48.dp.toPx() }
    val borderWidth = with(density) { 2.dp.toPx() }
    val knobRadius = with(density) { 6.dp.toPx() }
    val palette = LocalGlassColors.current

    Box(
        modifier = modifier
            .fillMaxSize()
            .onSizeChanged { area = it }
            .onGloballyPositioned {
                val origin = it.positionInWindow()
                onBounds(
                    IntOffset(origin.x.roundToInt(), origin.y.roundToInt()),
                    it.size,
                )
            },
    ) {
        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .semantics {
                    contentDescription =
                        "Screenshot crop frame. Drag the handles to resize it, or use the full-width presets below."
                    stateDescription = if (area.width > 0 && area.height > 0) {
                        "Crop from ${((crop.left / area.width) * 100).roundToInt()}% to " +
                            "${((crop.right / area.width) * 100).roundToInt()}% across, " +
                            "${((crop.top / area.height) * 100).roundToInt()}% to " +
                            "${((crop.bottom / area.height) * 100).roundToInt()}% down"
                    } else {
                        "Crop frame"
                    }
                }
                .pointerInput(area) {
                    var handle: CropHandle? = null
                    detectDragGestures(
                        onDragStart = { pos -> handle = cropHandleAt(crop, pos.x, pos.y, slop) },
                        onDragEnd = { handle = null },
                        onDragCancel = { handle = null },
                    ) { change, drag ->
                        change.consume()
                        val grabbed = handle ?: return@detectDragGestures
                        crop = dragCropRect(
                            rect = crop,
                            handle = grabbed,
                            dx = drag.x,
                            dy = drag.y,
                            bounds = CropRect(0f, 0f, size.width.toFloat(), size.height.toFloat()),
                            minSize = minSize,
                        )
                    }
                },
        ) {
            val scrim = palette.deskScrim
            drawRect(scrim, size = Size(size.width, crop.top))
            drawRect(
                scrim,
                topLeft = Offset(0f, crop.bottom),
                size = Size(size.width, size.height - crop.bottom),
            )
            drawRect(
                scrim,
                topLeft = Offset(0f, crop.top),
                size = Size(crop.left, crop.height),
            )
            drawRect(
                scrim,
                topLeft = Offset(crop.right, crop.top),
                size = Size(size.width - crop.right, crop.height),
            )
            drawRect(
                color = palette.onDesk,
                topLeft = Offset(crop.left, crop.top),
                size = Size(crop.width, crop.height),
                style = Stroke(width = borderWidth),
            )
            val midX = (crop.left + crop.right) / 2f
            val midY = (crop.top + crop.bottom) / 2f
            listOf(
                Offset(crop.left, crop.top),
                Offset(crop.right, crop.top),
                Offset(crop.left, crop.bottom),
                Offset(crop.right, crop.bottom),
                Offset(midX, crop.top),
                Offset(midX, crop.bottom),
                Offset(crop.left, midY),
                Offset(crop.right, midY),
            ).forEach {
                drawCircle(palette.onDesk.copy(alpha = 0.24f), radius = knobRadius * 1.7f, center = it)
                drawCircle(palette.brassLight, radius = knobRadius, center = it)
                drawCircle(
                    color = palette.parchmentLight.copy(alpha = 0.80f),
                    radius = knobRadius * 0.35f,
                    center = Offset(it.x - knobRadius * 0.28f, it.y - knobRadius * 0.28f),
                )
            }
        }
        Column(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .safeDrawingPadding()
                .padding(16.dp)
                .glassSurface(
                    tier = GlassTier.Chrome,
                    shape = GlassShapes.tabs,
                    allowBlur = false,
                )
                .padding(horizontal = 14.dp, vertical = 8.dp),
        ) {
            CompositionLocalProvider(LocalContentColor provides palette.onDesk) {
                Text(
                    text = "Drag the handles to frame a passage. Pages keep their own colours.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.onDesk,
                )
            }
        }
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .safeDrawingPadding()
                .padding(16.dp)
                .glassSurface(
                    tier = GlassTier.Chrome,
                    shape = GlassShapes.tabs,
                    allowBlur = false,
                )
                .padding(horizontal = 8.dp, vertical = 6.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            CompositionLocalProvider(LocalContentColor provides palette.onDesk) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val width = area.width.toFloat()
                    val height = area.height.toFloat()
                    TextButton(
                        onClick = { crop = CropRect(0f, 0f, width, height) },
                        enabled = width > 0f && height > 0f,
                        colors = ButtonDefaults.textButtonColors(contentColor = palette.onDesk),
                    ) { Text("Full page") }
                    TextButton(
                        onClick = { crop = CropRect(0f, 0f, width, height / 2f) },
                        enabled = width > 0f && height > 0f,
                        colors = ButtonDefaults.textButtonColors(contentColor = palette.onDesk),
                    ) { Text("Upper half") }
                    TextButton(
                        onClick = { crop = CropRect(0f, height / 2f, width, height) },
                        enabled = width > 0f && height > 0f,
                        colors = ButtonDefaults.textButtonColors(contentColor = palette.onDesk),
                    ) { Text("Lower half") }
                }
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(
                        onClick = onCancel,
                        colors = ButtonDefaults.textButtonColors(contentColor = palette.onDesk),
                    ) { Text("Cancel") }
                    GlassPrimaryButton(onClick = { onConfirm(crop) }) { Text("Capture") }
                }
            }
        }
    }
}
