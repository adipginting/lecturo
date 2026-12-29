package com.adipginting.lecturo.library

import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipFile

/**
 * What a file actually holds, judged by its bytes. The name and the server's
 * content type are claims, and download gateways hand out web pages under book
 * names, so the first few bytes are the only evidence worth acting on.
 */
internal object BookFile {

    /** Enough of a file's start to tell a book from a web page. */
    const val HEADER_BYTES = 512

    private val PDF = "%PDF-".toByteArray()

    /** EPUB is a ZIP container: a local file, an empty archive, a spanned one. */
    private val ZIP_HEADERS = listOf(
        byteArrayOf(0x50, 0x4B, 0x03, 0x04),
        byteArrayOf(0x50, 0x4B, 0x05, 0x06),
        byteArrayOf(0x50, 0x4B, 0x07, 0x08),
    )

    private val EPUB_MIMETYPE = "application/epub+zip".toByteArray()

    /**
     * `"pdf"` for the PDF signature, `"zip"` for a ZIP container, or null when
     * [header] is neither. A header can prove a PDF or identify a ZIP, but only
     * the archive entries can confirm an EPUB; see [detect].
     */
    fun sniff(header: ByteArray): String? = when {
        header.beginsWith(PDF) -> "pdf"
        ZIP_HEADERS.any { header.beginsWith(it) } -> "zip"
        else -> null
    }

    /** Up to [HEADER_BYTES] from the start of [input]; short reads are normal. */
    fun readHeader(input: InputStream): ByteArray {
        val header = ByteArray(HEADER_BYTES)
        var filled = 0
        while (filled < header.size) {
            val read = input.read(header, filled, header.size - filled)
            if (read <= 0) break
            filled += read
        }
        return header.copyOf(filled)
    }

    /**
     * The book format [file] holds — `"pdf"` or `"epub"` — or null when it is
     * neither. A ZIP is an EPUB only when it carries an EPUB `mimetype` entry or
     * a `META-INF/container.xml` entry.
     */
    fun detect(file: File): String? {
        if (!file.exists()) return null
        val header = file.inputStream().use(::readHeader)
        return when (sniff(header)) {
            "pdf" -> "pdf"
            "zip" -> if (isEpub(file)) "epub" else null
            else -> null
        }
    }

    /** Why [file] cannot be read as a book, or null when its bytes prove one. */
    fun problem(file: File): String? {
        if (!file.exists()) return "The file for this document is missing from the library."
        val header = file.inputStream().use(::readHeader)
        return if (detect(file) == null) describe(header) else null
    }

    private fun isEpub(file: File): Boolean = try {
        ZipFile(file).use { zip ->
            var epub = false
            val entries = zip.entries()
            while (entries.hasMoreElements()) {
                val entry = entries.nextElement()
                if (entry.isDirectory) continue
                when (entry.name) {
                    "META-INF/container.xml" -> {
                        epub = true
                        break
                    }
                    "mimetype" -> if (entryStartsWith(zip, entry, EPUB_MIMETYPE)) {
                        epub = true
                        break
                    }
                }
            }
            epub
        }
    } catch (_: IOException) {
        false
    } catch (_: SecurityException) {
        false
    }

    private fun entryStartsWith(zip: ZipFile, entry: ZipEntry, prefix: ByteArray): Boolean {
        val actual = ByteArray(prefix.size)
        var filled = 0
        zip.getInputStream(entry).use { input ->
            while (filled < actual.size) {
                val read = input.read(actual, filled, actual.size - filled)
                if (read <= 0) break
                filled += read
            }
        }
        if (filled < prefix.size) return false
        return prefix.indices.all { actual[it] == prefix[it] }
    }

    /** True when [header] is markup — a download page far more often than a book. */
    fun isWebPage(header: ByteArray): Boolean {
        val start = String(header, Charsets.UTF_8)
            .trimStart('\uFEFF', ' ', '\n', '\r', '\t')
            .lowercase()
        return start.startsWith("<!doctype html") ||
            start.startsWith("<html") ||
            (start.startsWith("<?xml") && start.contains("<html"))
    }

    /**
     * Sentence to show for a payload that is not a book, naming [name] when
     * there is one worth showing.
     */
    fun describe(header: ByteArray, name: String? = null): String {
        val subject = if (name == null) "This file is" else "\"$name\" is"
        return if (isWebPage(header)) {
            "$subject a web page, not a document. Download the PDF or EPUB itself, then import it."
        } else {
            "$subject not a PDF or an EPUB."
        }
    }

    private fun ByteArray.beginsWith(prefix: ByteArray): Boolean {
        if (size < prefix.size) return false
        return prefix.indices.all { this[it] == prefix[it] }
    }
}
