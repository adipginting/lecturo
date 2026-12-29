package com.adipginting.lecturo.chat

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ProviderReadinessTest {

    @Test
    fun `deepseek without a key is not ready`() {
        val readiness = providerReadiness("deepseek", ProviderSettings())
        assertFalse(readiness.ready)
        assertEquals("not set up", readiness.shortStatus)
        assertTrue(readiness.message!!.contains("DeepSeek"))
    }

    @Test
    fun `a keyed provider is ready`() {
        val readiness = providerReadiness("openai", ProviderSettings(apiKey = "sk-test"))
        assertTrue(readiness.ready)
        assertEquals("ready", readiness.shortStatus)
    }

    @Test
    fun `lecturo cloud needs its relay address but no user key`() {
        val blank = providerReadiness(ChatSettings.LECTURO, ProviderSettings())
        assertFalse(blank.ready)
        assertTrue(blank.message!!.contains("relay"))
        val set = providerReadiness(
            ChatSettings.LECTURO,
            ProviderSettings(baseUrl = "http://10.0.2.2:8080"),
        )
        assertTrue(set.ready)
        val bad = providerReadiness(
            ChatSettings.LECTURO,
            ProviderSettings(baseUrl = "not a url"),
        )
        assertFalse(bad.ready)
        assertNotNull(bad.message)
    }

    @Test
    fun `copilot stays unavailable`() {
        val readiness = providerReadiness("copilot", ProviderSettings(apiKey = "anything"))
        assertFalse(readiness.ready)
        assertTrue(readiness.message!!.contains("Copilot"))
    }

    @Test
    fun `provider option labels include the effective model and reason`() {
        val option = providerOption("deepseek", ProviderSettings())
        assertEquals("DeepSeek · deepseek-chat", option.label)
        assertFalse(option.enabled)
        assertNotNull(option.reason)
        val keyed = providerOption("deepseek", ProviderSettings(apiKey = "sk"))
        assertTrue(keyed.enabled)
    }
}
