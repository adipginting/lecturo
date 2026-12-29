package com.adipginting.lecturo.reader

import com.adipginting.lecturo.ui.theme.DarkGlassColors
import com.adipginting.lecturo.ui.theme.LightGlassColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.readium.r2.navigator.preferences.FontFamily as ReadiumFontFamily
import org.readium.r2.navigator.preferences.Theme as ReadiumTheme

class ReadingAppearanceTest {

    @Test
    fun `system paper follows the phone and explicit paper wins`() {
        assertFalse(readingPalette(ReadingAppearance(ReadingPaper.System), systemDark = false).dark)
        assertTrue(readingPalette(ReadingAppearance(ReadingPaper.System), systemDark = true).dark)
        assertFalse(readingPalette(ReadingAppearance(ReadingPaper.Parchment), systemDark = true).dark)
        assertTrue(readingPalette(ReadingAppearance(ReadingPaper.DarkPaper), systemDark = false).dark)
    }

    @Test
    fun `parchment uses the antiquarian tokens and dark paper keeps contrast`() {
        val light = readingPalette(ReadingAppearance(ReadingPaper.Parchment), systemDark = false)
        assertEquals(LightGlassColors.parchment, light.paper)
        assertEquals(LightGlassColors.ink, light.ink)
        val dark = readingPalette(ReadingAppearance(ReadingPaper.DarkPaper), systemDark = false)
        assertEquals(DarkGlassColors.parchment, dark.paper)
        assertEquals(DarkGlassColors.ink, dark.ink)
        assertTrue(dark.selectionBackground != dark.selectionText)
    }

    @Test
    fun `font size steps clamp to the allowed range`() {
        assertEquals(1.1f, ReadingAppearance.stepped(1.0f, 1), 0.001f)
        assertEquals(0.9f, ReadingAppearance.stepped(1.0f, -1), 0.001f)
        assertEquals(ReadingAppearance.MAX_FONT_SIZE, ReadingAppearance.stepped(9f, 1), 0.001f)
        assertEquals(ReadingAppearance.MIN_FONT_SIZE, ReadingAppearance.stepped(0f, -1), 0.001f)
        assertEquals(0.8f, ReadingAppearance.stepped(0.8f, -1), 0.001f)
    }

    @Test
    fun `selection style script names both colours`() {
        val palette = readingPalette(ReadingAppearance(ReadingPaper.Parchment), systemDark = false)
        val script = palette.selectionStyleScript()
        assertTrue(script.contains("::selection"))
        assertTrue(script.contains("#"))
        assertTrue(script.contains("lecturo-selection-style"))
    }
}
