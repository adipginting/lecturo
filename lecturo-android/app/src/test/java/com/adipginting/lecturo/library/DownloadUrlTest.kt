package com.adipginting.lecturo.library

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadUrlTest {

    @Test
    fun `full http and https links normalize`() {
        assertEquals(
            "https://example.org/docs/book.pdf",
            normalizeDownloadUrl("  https://example.org/docs/book.pdf  "),
        )
        assertEquals(
            "http://192.168.1.10:8080/lib/doc.epub",
            normalizeDownloadUrl("http://192.168.1.10:8080/lib/doc.epub"),
        )
    }

    @Test
    fun `a bare host gets https`() {
        assertEquals(
            "https://example.org/doc.epub",
            normalizeDownloadUrl("example.org/doc.epub"),
        )
    }

    @Test
    fun `blank and non-http links are refused with a sentence`() {
        assertEquals("Enter a link to a PDF or EPUB.", downloadUrlProblem(""))
        assertNotNull(downloadUrlProblem("ftp://example.org/doc.pdf"))
        assertNull(normalizeDownloadUrl("ftp://example.org/doc.pdf"))
        assertNotNull(downloadUrlProblem("not a link at all"))
        assertNull(normalizeDownloadUrl("https://"))
        assertTrue(downloadUrlProblem("javascript:alert(1)") != null)
    }
}
