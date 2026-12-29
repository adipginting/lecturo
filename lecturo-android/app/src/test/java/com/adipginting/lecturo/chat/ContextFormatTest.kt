package com.adipginting.lecturo.chat

import org.junit.Assert.assertEquals
import org.junit.Test

class ContextFormatTest {

    @Test
    fun `budget is compact without a tilde`() {
        assertEquals("8k", compactTokenCount(8_000))
        assertEquals("32k", compactTokenCount(32_000))
        assertEquals("3.4k", compactTokenCount(3_400))
        assertEquals("800", compactTokenCount(800))
    }

    @Test
    fun `context label names the meter and its budget`() {
        assertEquals("Context ~8.0k / 8k", contextMeterLabel(8_000, 8_000))
        assertEquals("Context ~800 / 32k", contextMeterLabel(800, 32_000))
    }
}
