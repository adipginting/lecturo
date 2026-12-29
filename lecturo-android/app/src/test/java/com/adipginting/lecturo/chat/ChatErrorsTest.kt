package com.adipginting.lecturo.chat

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.SocketTimeoutException
import java.net.UnknownHostException

class ChatErrorsTest {

    @Test
    fun `a rejected key names the fix and hides the diagnostic`() {
        val failure = chatFailure(
            IllegalArgumentException("HTTP 401 from DeepSeek: invalid_api_key"),
            "DeepSeek",
        )
        assertEquals("The API key was rejected", failure.title)
        assertTrue(failure.message.contains("Settings"))
        assertFalse(failure.message.contains("invalid_api_key"))
        assertEquals("HTTP 401 from DeepSeek: invalid_api_key", failure.details)
        assertTrue(failure.needsSetup)
        assertFalse(failure.retryable)
    }

    @Test
    fun `rate limits and server errors are retryable next steps`() {
        val limited = chatFailure(IllegalArgumentException("HTTP 429 rate limit"), "OpenAI")
        assertEquals("Rate limit reached", limited.title)
        assertTrue(limited.retryable)
        val outage = chatFailure(IllegalArgumentException("HTTP 503 busy"), "OpenAI")
        assertTrue(outage.retryable)
        assertTrue(outage.title.contains("trouble"))
    }

    @Test
    fun `network and timeout failures are plain sentences`() {
        val timeout = chatFailure(SocketTimeoutException("timeout"), "Anthropic Claude")
        assertTrue(timeout.retryable)
        assertTrue(timeout.message.contains("Try again"))
        val offline = chatFailure(UnknownHostException("api.deepseek.com"), "DeepSeek")
        assertEquals("Couldn't reach DeepSeek", offline.title)
    }

    @Test
    fun `vision refusals point at the model`() {
        val failure = chatFailure(
            IllegalStateException("gpt-4o-mini does not support images"),
            "OpenAI",
        )
        assertEquals("This model can't read images", failure.title)
        assertFalse(failure.retryable)
    }

    @Test
    fun `preflight setup error carries the provider readiness reason`() {
        val readiness = providerReadiness("deepseek", ProviderSettings())
        assertFalse(readiness.ready)
        val failure = providerSetupError(readiness)
        assertTrue(failure.needsSetup)
        assertFalse(failure.retryable)
        assertEquals(readiness.message, failure.message)
        assertNotNull(failure.message)
    }
}
