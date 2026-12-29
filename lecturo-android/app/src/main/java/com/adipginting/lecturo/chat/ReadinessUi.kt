package com.adipginting.lecturo.chat

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.adipginting.lecturo.ui.theme.GlassDeskTextButton
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.LocalGlassColors

/**
 * The preflight notice above a composer or list: says why the selected
 * provider cannot answer, offers the Settings route, and — when Lecturo Cloud
 * is already reachable — a one-tap switch to it. Nothing is drawn when ready.
 */
@Composable
fun ProviderNotReadyNotice(
    readiness: ProviderReadiness?,
    cloudReady: Boolean,
    onConfigure: (String) -> Unit,
    onUseCloud: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val current = readiness ?: return
    if (current.ready) return
    val canSwitchToCloud = current.providerId != ChatSettings.LECTURO
    GlassNotice(
        title = "${current.providerName} isn't set up",
        text = current.message ?: "Choose a provider and add its details in Settings.",
        modifier = modifier,
        actionLabel = "Configure model",
        onAction = { onConfigure(current.providerId) },
        secondaryActionLabel = when {
            !canSwitchToCloud -> null
            cloudReady && onUseCloud != null -> "Use Lecturo Cloud"
            else -> "Set up Lecturo Cloud"
        },
        onSecondaryAction = when {
            !canSwitchToCloud -> null
            cloudReady && onUseCloud != null -> ({ onUseCloud() })
            else -> ({ onConfigure(ChatSettings.LECTURO) })
        },
    )
}

/** A compact "AI ready" row for the library desk, with the route to change it. */
@Composable
fun ProviderReadyRow(
    readiness: ProviderReadiness?,
    onConfigure: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val current = readiness ?: return
    if (!current.ready) return
    val palette = LocalGlassColors.current
    Row(
        modifier = modifier.fillMaxWidth().heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "AI ready · ${current.providerName}",
            style = MaterialTheme.typography.labelMedium,
            color = palette.onDeskMuted,
            modifier = Modifier.weight(1f),
        )
        GlassDeskTextButton(onClick = { onConfigure(current.providerId) }) {
            Text("Change model")
        }
    }
}
