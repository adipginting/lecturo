package com.adipginting.lecturo.settings

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.SocketTimeoutException
import java.net.UnknownHostException

class SettingsErrorsTest {

    @Test
    fun `model fetch errors hide http bodies and exception text`() {
        val failures = listOf(
            RuntimeException("HTTP 401: {\"error\":\"bad key sk-123\"}"),
            RuntimeException("HTTP 500: <html>secret</html>"),
            RuntimeException("HTTP 429: slow down"),
            RuntimeException("HTTP 404: nope"),
            RuntimeException("HTTP 400: weird body"),
            UnknownHostException("api.example.com"),
            SocketTimeoutException("timeout"),
            RuntimeException("Unexpected JSON token at offset 0"),
            RuntimeException("Empty response"),
            IllegalStateException("something internal broke"),
        )
        for (error in failures) {
            val copy = modelFetchErrorCopy(error)
            assertFalse(copy.contains("HTTP"))
            assertFalse(copy.contains("{"))
            assertFalse(copy.contains("secret"))
            assertFalse(copy.contains("sk-123"))
            assertFalse(copy.contains("something internal"))
            assertTrue("copy should be a sentence: $copy", copy.endsWith("."))
            assertTrue("copy should be actionable: $copy", copy.length > 20)
        }
    }

    @Test
    fun `model fetch errors pick a matching next step`() {
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 401: bad")).contains("API key"))
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 403: nope")).contains("API key"))
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 404: x")).contains("base URL"))
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 429: x")).contains("rate-limit"))
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 503: x")).contains("server problem"))
        assertTrue(modelFetchErrorCopy(RuntimeException("HTTP 400: x")).contains("Couldn't fetch"))
        assertTrue(modelFetchErrorCopy(UnknownHostException("x")).contains("Couldn't reach"))
        assertTrue(modelFetchErrorCopy(SocketTimeoutException()).contains("took too long"))
        assertTrue(modelFetchErrorCopy(RuntimeException("Unexpected JSON token")).contains("model list"))
        assertTrue(modelFetchErrorCopy(RuntimeException("Empty response")).contains("empty"))
    }
}
