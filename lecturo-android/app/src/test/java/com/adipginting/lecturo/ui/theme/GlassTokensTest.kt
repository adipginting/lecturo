package com.adipginting.lecturo.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GlassTokensTest {

    @Test
    fun `fresh installs keep glass effects on`() {
        assertTrue(AppearanceSettings.DEFAULT_GLASS_EFFECTS)
        assertEquals("glass_effects", AppearanceSettings.GLASS_KEY.name)
    }

    @Test
    fun `reduced transparency turns every tier into an opaque no-blur surface`() {
        for (tier in GlassTier.values()) {
            for (dark in listOf(false, true)) {
                val recipe = glassRecipe(dark = dark, reducedTransparency = true, tier = tier)
                assertTrue("$tier/$dark top fill should be opaque", recipe.opaque)
                assertEquals(1f, recipe.fillTopAlpha)
                assertEquals(1f, recipe.fillBottomAlpha)
                assertEquals(0, recipe.blurRadiusDp)
                assertFalse("$tier/$dark must not blur", recipe.allowsBlur)
                assertEquals(0f, recipe.highlightAlpha)
            }
        }
    }

    @Test
    fun `solid content never blurs or goes translucent`() {
        for (dark in listOf(false, true)) {
            val recipe = glassRecipe(dark = dark, reducedTransparency = false, tier = GlassTier.Solid)
            assertTrue(recipe.opaque)
            assertEquals(1f, recipe.fillTopAlpha)
            assertFalse(recipe.allowsBlur)
            assertEquals(0, recipe.blurRadiusDp)
        }
    }

    @Test
    fun `glass tiers are translucent, gradient-filled and blur-capable`() {
        for (tier in listOf(GlassTier.Chrome, GlassTier.Vellum, GlassTier.Overlay)) {
            for (dark in listOf(false, true)) {
                val recipe = glassRecipe(dark = dark, reducedTransparency = false, tier = tier)
                assertFalse("$tier/$dark should be translucent", recipe.opaque)
                assertTrue(recipe.fillTopAlpha in 0.01f..0.99f)
                assertTrue(recipe.fillBottomAlpha in 0.01f..0.99f)
                assertTrue("$tier should grade top to bottom", recipe.fillTopAlpha >= recipe.fillBottomAlpha)
                assertTrue(recipe.allowsBlur)
                assertTrue(recipe.blurRadiusDp > 0)
            }
        }
    }

    @Test
    fun `blur radii follow the locked tier order`() {
        val chrome = glassRecipe(dark = false, reducedTransparency = false, tier = GlassTier.Chrome)
        val vellum = glassRecipe(dark = false, reducedTransparency = false, tier = GlassTier.Vellum)
        val overlay = glassRecipe(dark = false, reducedTransparency = false, tier = GlassTier.Overlay)
        assertEquals(24, chrome.blurRadiusDp)
        assertEquals(18, vellum.blurRadiusDp)
        assertEquals(28, overlay.blurRadiusDp)
        assertTrue(overlay.blurRadiusDp > chrome.blurRadiusDp)
        assertTrue(chrome.blurRadiusDp > vellum.blurRadiusDp)
    }

    @Test
    fun `light vellum stays opaque enough for sepia-muted text to pass AA`() {
        val vellum = glassRecipe(dark = false, reducedTransparency = false, tier = GlassTier.Vellum)
        // The muted sepia (#5B4532) reaches ~4.5:1 over the dark desk only once
        // vellum's bottom fill is at least ~0.78. Keep a small safety margin.
        assertTrue(vellum.fillBottomAlpha >= 0.80f)
        assertTrue(vellum.fillTopAlpha >= vellum.fillBottomAlpha)
        // Card opacity should not swallow the glass completely.
        assertTrue(vellum.fillTopAlpha < 0.92f)
    }

    @Test
    fun `dark chrome carries more body than light chrome`() {
        val light = glassRecipe(dark = false, reducedTransparency = false, tier = GlassTier.Chrome)
        val dark = glassRecipe(dark = true, reducedTransparency = false, tier = GlassTier.Chrome)
        assertTrue(dark.fillTopAlpha > light.fillTopAlpha)
        assertTrue(dark.fillBottomAlpha > light.fillBottomAlpha)
    }
}
