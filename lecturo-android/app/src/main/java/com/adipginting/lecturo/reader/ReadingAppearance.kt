package com.adipginting.lecturo.reader

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import com.adipginting.lecturo.ui.theme.DarkGlassColors
import com.adipginting.lecturo.ui.theme.LightGlassColors
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.navigator.epub.EpubPreferences
import org.readium.r2.navigator.preferences.Color as ReadiumColor
import org.readium.r2.navigator.preferences.FontFamily as ReadiumFontFamily
import org.readium.r2.navigator.preferences.Theme as ReadiumTheme

/** The reading page's paper tone. System follows the phone's dark mode. */
enum class ReadingPaper { System, Parchment, DarkPaper }

/** Reading look chosen in the reader's appearance dialog. */
data class ReadingAppearance(
    val paper: ReadingPaper = ReadingPaper.System,
    val fontSize: Float = DEFAULT_FONT_SIZE,
) {
    companion object {
        const val DEFAULT_FONT_SIZE = 1.0f
        const val MIN_FONT_SIZE = 0.8f
        const val MAX_FONT_SIZE = 1.6f
        const val FONT_STEP = 0.1f

        fun stepped(fontSize: Float, direction: Int): Float =
            (fontSize + direction * FONT_STEP)
                .coerceIn(MIN_FONT_SIZE, MAX_FONT_SIZE)
                .let { kotlin.math.round(it * 10f) / 10f }
    }
}

/** Resolved colours for the page itself and the margins around it. */
data class ReadingPalette(
    val dark: Boolean,
    val paper: Color,
    val ink: Color,
    val surround: Color,
    val selectionBackground: Color,
    val selectionText: Color,
)

/** The concrete paper/ink pair for [appearance], given the system's dark mode. */
fun readingPalette(appearance: ReadingAppearance, systemDark: Boolean): ReadingPalette {
    val dark = when (appearance.paper) {
        ReadingPaper.System -> systemDark
        ReadingPaper.Parchment -> false
        ReadingPaper.DarkPaper -> true
    }
    return if (dark) {
        ReadingPalette(
            dark = true,
            paper = DarkGlassColors.parchment,
            ink = DarkGlassColors.ink,
            surround = DarkGlassColors.deskSolid,
            selectionBackground = Color(0xFF7A5A2E),
            selectionText = Color(0xFFF6EAD3),
        )
    } else {
        ReadingPalette(
            dark = false,
            paper = LightGlassColors.parchment,
            ink = LightGlassColors.ink,
            surround = LightGlassColors.agedParchment,
            selectionBackground = Color(0xFFD9B46A),
            selectionText = LightGlassColors.ink,
        )
    }
}

/**
 * Readium preferences for the Antiquarian page: parchment or dark paper,
 * sepia/cream text, a serif reading face, and the chosen text size. Publisher
 * styles stay on so the book's own structure is kept.
 */
@OptIn(ExperimentalReadiumApi::class)
fun ReadingAppearance.epubPreferences(palette: ReadingPalette): EpubPreferences = EpubPreferences(
    scroll = true,
    theme = if (palette.dark) ReadiumTheme.DARK else ReadiumTheme.SEPIA,
    backgroundColor = ReadiumColor(palette.paper.toArgb()),
    textColor = ReadiumColor(palette.ink.toArgb()),
    fontFamily = ReadiumFontFamily("Noto Serif"),
    fontSize = fontSize.toDouble(),
    // The Antiquarian palette and serif face are the page's identity; publisher
    // CSS is not allowed to paint a white rectangle over them.
    publisherStyles = false,
)

/** JS that tints the browser's text selection to the Antiquarian brass/ink. */
fun ReadingPalette.selectionStyleScript(): String {
    fun hex(color: Color): String = "#%06X".format(0xFFFFFF and color.toArgb())
    val bg = hex(selectionBackground)
    val fg = hex(selectionText)
    return "(function(){" +
        "var s=document.getElementById('lecturo-selection-style');" +
        "if(!s){s=document.createElement('style');s.id='lecturo-selection-style';" +
        "(document.head||document.documentElement).appendChild(s);}" +
        "s.textContent='::selection{background:$bg !important;color:$fg !important;}';" +
        "})()"
}

/** Persists the reading appearance independently of the glass theme switch. */
class ReadingAppearanceStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences("reading_appearance", Context.MODE_PRIVATE)

    var appearance by mutableStateOf(load())
        private set

    private fun load(): ReadingAppearance {
        val paper = prefs.getString("paper", null)?.let { name ->
            runCatching { ReadingPaper.valueOf(name) }.getOrNull()
        } ?: ReadingPaper.System
        val size = prefs.getFloat("font_size", ReadingAppearance.DEFAULT_FONT_SIZE)
            .coerceIn(ReadingAppearance.MIN_FONT_SIZE, ReadingAppearance.MAX_FONT_SIZE)
        return ReadingAppearance(paper = paper, fontSize = size)
    }

    fun setPaper(paper: ReadingPaper) {
        appearance = appearance.copy(paper = paper)
        prefs.edit().putString("paper", paper.name).apply()
    }

    fun setFontSize(fontSize: Float) {
        appearance = appearance.copy(
            fontSize = fontSize.coerceIn(
                ReadingAppearance.MIN_FONT_SIZE,
                ReadingAppearance.MAX_FONT_SIZE,
            ),
        )
        prefs.edit().putFloat("font_size", appearance.fontSize).apply()
    }
}
