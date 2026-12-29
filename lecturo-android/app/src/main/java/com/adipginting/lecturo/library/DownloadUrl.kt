package com.adipginting.lecturo.library

import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * Checks a download link before the app tries to use it. Returns a plain
 * sentence when the text cannot be a document link, or null when it can.
 */
fun downloadUrlProblem(raw: String): String? {
    val text = raw.trim()
    if (text.isEmpty()) return "Enter a link to a PDF or EPUB."
    val candidate = if ("://" in text) text else "https://$text"
    val parsed = candidate.toHttpUrlOrNull()
        ?: return "That doesn't look like a web address. Paste the full link to the document."
    if (parsed.scheme != "http" && parsed.scheme != "https") {
        return "Use an http:// or https:// link."
    }
    if (parsed.host.isBlank()) {
        return "That link has no server address. Paste the full link to the document."
    }
    return null
}

/**
 * The link to actually fetch: trimmed, and given https:// when the person pasted
 * a bare address. Null when [downloadUrlProblem] explains why it cannot be used.
 */
fun normalizeDownloadUrl(raw: String): String? {
    if (downloadUrlProblem(raw) != null) return null
    val text = raw.trim()
    val candidate = if ("://" in text) text else "https://$text"
    return candidate.toHttpUrlOrNull()?.toString()
}
