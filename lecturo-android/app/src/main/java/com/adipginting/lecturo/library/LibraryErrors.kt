package com.adipginting.lecturo.library

import com.adipginting.lecturo.ui.theme.UserError
import com.adipginting.lecturo.ui.theme.diagnostics
import com.adipginting.lecturo.ui.theme.httpStatusCodeIn
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

/** A URL download that failed, with a next step rather than a stack of raw text. */
fun libraryDownloadFailure(error: Throwable, url: String): UserError {
    val raw = error.message.orEmpty()
    val lower = raw.lowercase()
    val status = httpStatusCodeIn(raw)
    val details = error.diagnostics()
    return when {
        "not a" in lower || "web page" in lower || "not a pdf" in lower -> UserError(
            title = "That link isn't a document",
            message = if ("web page" in lower) {
                "That link opens a web page, not a document. Download the PDF or EPUB itself, then import it."
            } else {
                "The download wasn't a PDF or EPUB. Check the link and try again."
            },
            details = details,
            retryable = false,
        )
        status == 404 -> UserError(
            title = "Document not found",
            message = "Nothing is hosted at that link. Check the address and try again.",
            details = details,
            retryable = false,
        )
        status == 401 || status == 403 -> UserError(
            title = "The server refused the download",
            message = "This link may need a sign-in. Try importing the downloaded file instead.",
            details = details,
            retryable = false,
        )
        status != null && status in 500..599 -> UserError(
            title = "The server is having trouble",
            message = "It couldn't send the document right now. Try again in a moment.",
            details = details,
        )
        error is SocketTimeoutException || "timed out" in lower -> UserError(
            title = "The download took too long",
            message = "Check your connection and try again.",
            details = details,
        )
        error is UnknownHostException || error is ConnectException || error is IOException -> UserError(
            title = "Couldn't reach that server",
            message = "Check your internet connection and the link, then try again.",
            details = details,
        )
        else -> UserError(
            title = "Download failed",
            message = "The document couldn't be downloaded. Check the link and try again, or import a local file.",
            details = details.let { if (it == null) null else "$it\n$url" },
        )
    }
}

/** A local storage import that failed. */
fun libraryImportFailure(error: Throwable): UserError {
    val raw = error.message.orEmpty()
    val lower = raw.lowercase()
    val details = error.diagnostics()
    return when {
        "not a" in lower || "web page" in lower -> UserError(
            title = "That file isn't a document",
            message = raw.ifBlank { "Choose a PDF or EPUB file." },
            details = details.takeIf { it != raw },
            retryable = false,
        )
        "cannot open" in lower || "permission" in lower -> UserError(
            title = "The file couldn't be opened",
            message = "Pick the file again from storage, or copy it into the device first.",
            details = details,
            retryable = false,
        )
        else -> UserError(
            title = "Import failed",
            message = "The document couldn't be copied into your library. Pick the file again, or check that there is free storage.",
            details = details,
        )
    }
}

/** A remote-library sync/browse/search failure. */
fun librarySyncFailure(error: Throwable, sourceName: String): UserError {
    val raw = error.message.orEmpty()
    val lower = raw.lowercase()
    val status = httpStatusCodeIn(raw)
    val details = error.diagnostics()
    return when {
        "no opds search" in lower -> UserError(
            title = "Search isn't available",
            message = "$sourceName doesn't offer catalog search. Browse its library instead.",
            details = details,
            retryable = false,
        )
        status == 401 || status == 403 -> UserError(
            title = "$sourceName refused access",
            message = "Check the $sourceName server address and credentials in Settings, then try again.",
            details = details,
            retryable = false,
            needsSetup = true,
        )
        status == 404 -> UserError(
            title = "$sourceName address not found",
            message = "Check the server address in Settings. The catalog may have moved.",
            details = details,
            retryable = false,
            needsSetup = true,
        )
        status != null && status in 500..599 -> UserError(
            title = "$sourceName is having trouble",
            message = "The server reported a temporary problem. Try again in a moment.",
            details = details,
        )
        error is SocketTimeoutException || "timed out" in lower -> UserError(
            title = "$sourceName took too long",
            message = "Check that the server is running and reachable, then try again.",
            details = details,
        )
        error is UnknownHostException || error is ConnectException || error is IOException -> UserError(
            title = "Couldn't reach $sourceName",
            message = "Check your connection and that the server is running, then try again.",
            details = details,
        )
        else -> UserError(
            title = "$sourceName sync failed",
            message = "The library couldn't be loaded. Try again, or check the server settings.",
            details = details,
        )
    }
}

/** A remote-item file that has no download link. */
fun missingRemoteFileFailure(sourceName: String): UserError = UserError(
    title = "No file for this item",
    message = "$sourceName listed this item without a downloadable file. Refresh the library and try again.",
    details = null,
    retryable = false,
)
