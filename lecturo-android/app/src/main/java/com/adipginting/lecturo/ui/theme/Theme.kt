package com.adipginting.lecturo.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalContext

/**
 * Lecturo's theme: Antiquarian Glass. Dark leather desk, parchment content and
 * brass hairlines. [glassEffects] is the persisted "Glass effects" preference;
 * when off, every surface falls back to opaque parchment or leather.
 */
@Composable
fun LecturoTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    // Dynamic colour is available on Android 12+, kept for API compatibility.
    // Off by default: the antiquarian palette is the app's identity.
    dynamicColor: Boolean = false,
    glassEffects: Boolean = true,
    content: @Composable () -> Unit,
) {
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            val context = LocalContext.current
            if (darkTheme) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        }

        darkTheme -> DarkColorScheme
        else -> LightColorScheme
    }
    val glassColors = if (darkTheme) DarkGlassColors else LightGlassColors

    CompositionLocalProvider(
        LocalGlassColors provides glassColors,
        LocalGlassEnabled provides glassEffects,
    ) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = Typography,
            shapes = GlassShapes.materialShapes,
            content = content,
        )
    }
}
