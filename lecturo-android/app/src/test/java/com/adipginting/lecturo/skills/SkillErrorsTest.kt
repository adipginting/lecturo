package com.adipginting.lecturo.skills

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

class SkillErrorsTest {

    @Test
    fun `catalog failures become plain next steps without status codes or bodies`() {
        val refused = catalogInstallErrorCopy(CatalogFetchException.Refused(500))
        assertTrue(refused.contains("refused"))
        assertFalse(refused.contains("500"))
        assertFalse(refused.contains("HTTP"))

        assertTrue(catalogInstallErrorCopy(CatalogFetchException.Invalid()).contains("skills catalog"))
        assertTrue(
            catalogInstallErrorCopy(CatalogFetchException.Unreachable(IOException("connect")))
                .contains("Couldn't reach"),
        )
        val fallback = catalogInstallErrorCopy(IOException("HTTP body secrets"))
        assertTrue(fallback.contains("Couldn't install"))
        assertFalse(fallback.contains("secrets"))
        assertTrue(catalogInstallErrorCopy(SocketTimeoutException()).contains("took too long"))
    }

    @Test
    fun `catalog url validation accepts only full http and https addresses`() {
        assertNull(catalogUrlError("https://example.com/skills.json"))
        assertNull(catalogUrlError("http://192.168.1.2:8080/catalog.json"))
        assertNotNull(catalogUrlError("catalog.json"))
        assertNotNull(catalogUrlError("ftp://example.com/skills.json"))
        assertNotNull(catalogUrlError(""))
        assertTrue(catalogUrlError("nope").orEmpty().contains("http:// or https://"))
    }

    @Test
    fun `skill run failures keep plain copy and hide provider bodies`() {
        assertEquals(
            SKILL_NEEDS_SELECTABLE_TEXT,
            skillRunErrorCopy(SkillRunException(SKILL_NEEDS_SELECTABLE_TEXT)),
        )
        assertTrue(skillRunErrorCopy(UnknownHostException("x")).contains("Couldn't reach the provider"))
        assertTrue(skillRunErrorCopy(SocketTimeoutException()).contains("took too long"))

        val auth = skillRunErrorCopy(
            RuntimeException("HTTP 401 from OpenAI: {\"error\":{\"message\":\"bad key sk-secret\"}}"),
        )
        assertTrue(auth.contains("API key"))
        assertFalse(auth.contains("HTTP"))
        assertFalse(auth.contains("sk-secret"))
        assertFalse(auth.contains("{"))

        val serverBody = skillRunErrorCopy(
            RuntimeException("HTTP 500 from DeepSeek: <html>oops</html>"),
        )
        assertTrue(serverBody.contains("couldn't complete the request"))
        assertFalse(serverBody.contains("oops"))
        assertFalse(serverBody.contains("HTTP"))
    }

    @Test
    fun `stored legacy errors are replaced with plain copy`() {
        assertEquals(
            SKILL_NEEDS_SELECTABLE_TEXT,
            storedSkillErrorCopy("This book has no text to read yet"),
        )
        assertTrue(storedSkillErrorCopy("Document not found").contains("no longer in your library"))
        assertTrue(
            storedSkillErrorCopy("OpenAI is not configured — add its API key in Settings")
                .contains("isn't set up"),
        )
        val raw = storedSkillErrorCopy("HTTP 500 from DeepSeek: <html>oops</html>")
        assertTrue(raw.contains("couldn't complete the request"))
        assertFalse(raw.contains("oops"))
        assertFalse(raw.contains("HTTP"))
        assertEquals(
            "The skill couldn't finish. Check your provider settings, then try again.",
            storedSkillErrorCopy(null),
        )
        assertEquals(
            "The skill couldn't finish. Check your provider settings, then try again.",
            storedSkillErrorCopy("x".repeat(200)),
        )
        val alreadyPlain =
            "The provider took too long to answer. Check your connection, then try again."
        assertEquals(alreadyPlain, storedSkillErrorCopy(alreadyPlain))
    }

    @Test
    fun `scope labels settle on document vocabulary`() {
        assertEquals("Whole document", skillScopeLabel("book"))
        assertEquals("Selected passage", skillScopeLabel("message"))
        assertEquals("Conversation", skillScopeLabel("conversation"))
        assertNull(skillScopeLabel("unknown"))
    }
}
