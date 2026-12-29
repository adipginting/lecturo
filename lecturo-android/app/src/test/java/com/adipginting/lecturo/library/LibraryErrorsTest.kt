package com.adipginting.lecturo.library

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.UnknownHostException

class LibraryErrorsTest {

    @Test
    fun `a web page payload gets the actionable import hint`() {
        val failure = libraryDownloadFailure(
            IllegalArgumentException("The server answered with a web page"),
            "https://example.org/download",
        )
        assertEquals("That link isn't a document", failure.title)
        assertTrue(failure.message.contains("import", ignoreCase = true))
        assertTrue(failure.message.contains("not a document"))
        assertFalse(failure.message.contains("IllegalArgumentException"))
    }

    @Test
    fun `missing downloads say so and keep the URL in details`() {
        val failure = libraryDownloadFailure(
            IllegalArgumentException("HTTP 404 from https://example.org/missing.pdf"),
            "https://example.org/missing.pdf",
        )
        assertEquals("Document not found", failure.title)
        assertTrue(failure.details!!.contains("404"))
        assertFalse(failure.retryable)
    }

    @Test
    fun `unreachable remote libraries ask to check the server`() {
        val failure = librarySyncFailure(UnknownHostException("calibre.local"), "Calibre")
        assertEquals("Couldn't reach Calibre", failure.title)
        assertTrue(failure.message.contains("server"))
        assertNotNull(failure.details)
    }

    @Test
    fun `import failure keeps it plain and retryable`() {
        val failure = libraryImportFailure(IllegalStateException("No space left on device"))
        assertEquals("Import failed", failure.title)
        assertTrue(failure.retryable)
        assertTrue(failure.details!!.contains("No space"))
    }
}
