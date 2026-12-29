package com.adipginting.lecturo.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.adipginting.lecturo.ui.theme.GlassParchmentCard
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.LocalGlassColors

/**
 * The progress strip that sits above the library list while an import or
 * download runs: labelled, live-announced, optional determinate progress, and
 * a Cancel action. The list stays visible and usable underneath.
 */
@Composable
internal fun LibraryProgressCard(
    label: String,
    modifier: Modifier = Modifier,
    progress: Float? = null,
    onCancel: (() -> Unit)? = null,
) {
    val palette = LocalGlassColors.current
    val live = Modifier.semantics {
        contentDescription = label
        liveRegion = LiveRegionMode.Polite
    }
    GlassParchmentCard(
        modifier = modifier.fillMaxWidth().then(live),
        shape = GlassShapes.card,
        contentPadding = androidx.compose.foundation.layout.PaddingValues(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (progress != null) {
                CircularProgressIndicator(
                    progress = { progress.coerceIn(0f, 1f) },
                    modifier = Modifier.size(28.dp),
                    color = palette.inkAccent,
                    trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                    strokeWidth = 3.dp,
                )
            } else {
                CircularProgressIndicator(
                    modifier = Modifier.size(28.dp).semantics { contentDescription = "$label in progress" },
                    color = palette.inkAccent,
                    trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                    strokeWidth = 3.dp,
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.ink,
                )
                if (progress != null) {
                    LinearProgressIndicator(
                        progress = { progress.coerceIn(0f, 1f) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 4.dp)
                            .semantics {
                                contentDescription = "$label ${(progress * 100).toInt()}%"
                            },
                        color = palette.inkAccent,
                        trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                    )
                }
            }
            if (onCancel != null) {
                TextButton(onClick = onCancel) { Text("Cancel") }
            }
        }
    }
}
