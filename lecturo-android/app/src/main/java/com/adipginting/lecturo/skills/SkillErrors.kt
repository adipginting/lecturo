package com.adipginting.lecturo.skills

import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.URI
import java.net.URISyntaxException
import java.net.UnknownHostException

internal const val SKILL_NEEDS_SELECTABLE_TEXT =
    "This document needs an EPUB with selectable text to run skills."
internal const val SKILL_PROVIDER_NOT_SET_UP =
    "The selected provider isn't set up. Add its details in Settings, then run again."
internal const val SKILL_DOCUMENT_GONE =
    "This document is no longer in your library. Go back and open it again."

private const val CONNECTION_COPY =
    "Couldn't reach the provider. Check your connection, then try again."
private const val TIMEOUT_COPY =
    "The provider took too long to answer. Check your connection, then try again."
private const val REQUEST_COPY =
    "The provider couldn't complete the request. Check your settings and connection, then try again."
private const val GENERIC_COPY =
    "The skill couldn't finish. Check your provider settings, then try again."
private const val AUTH_COPY =
    "The provider didn't accept the API key. Check it in Settings, then run again."
private const val RATE_LIMIT_COPY =
    "The provider is rate-limiting requests. Wait a moment, then try again."

private val PLAIN_SKILL_ERRORS = setOf(
    SKILL_NEEDS_SELECTABLE_TEXT,
    SKILL_PROVIDER_NOT_SET_UP,
    SKILL_DOCUMENT_GONE,
    CONNECTION_COPY,
    TIMEOUT_COPY,
    REQUEST_COPY,
    GENERIC_COPY,
    AUTH_COPY,
    RATE_LIMIT_COPY,
)

/** A run failure that already carries its user-facing sentence. */
internal class SkillRunException(
    val userMessage: String,
    cause: Throwable? = null,
) : Exception(userMessage, cause)

/** Null when [raw] is a full http(s) catalog URL, otherwise a plain sentence. */
internal fun catalogUrlError(raw: String): String? {
    val value = raw.trim()
    if (value.isEmpty()) return "Enter a catalog address."
    val uri = try {
        URI(value)
    } catch (e: URISyntaxException) {
        return "Enter a full address starting with http:// or https://."
    }
    val scheme = uri.scheme?.lowercase()
    if ((scheme != "http" && scheme != "https") || uri.host.isNullOrBlank()) {
        return "Enter a full address starting with http:// or https://."
    }
    return null
}

/** Plain next step for a catalog install failure; no bodies or exception text. */
internal fun catalogInstallErrorCopy(error: Throwable): String = when (error) {
    is CatalogFetchException.Refused ->
        "The catalog server refused the request. Check the address, then try again."
    is CatalogFetchException.Invalid ->
        "That address didn't return a skills catalog. Check the URL, then try again."
    is CatalogFetchException.Unreachable ->
        "Couldn't reach the catalog. Check the address and your connection, then try again."
    is SocketTimeoutException ->
        "The catalog took too long to answer. Check your connection, then try again."
    else ->
        "Couldn't install the skills from that catalog. Try again."
}

/** Plain next step for anything thrown while running a skill. */
internal fun skillRunErrorCopy(error: Throwable): String = when (error) {
    is SkillRunException -> error.userMessage
    is SocketTimeoutException -> TIMEOUT_COPY
    is UnknownHostException, is ConnectException, is IOException -> CONNECTION_COPY
    else -> storedSkillErrorCopy(error.message)
}

/**
 * A plain sentence for an error already stored on an insight. New rows already
 * hold plain copy; old rows may hold provider bodies or exception text, which
 * is replaced rather than shown.
 */
internal fun storedSkillErrorCopy(raw: String?): String {
    val text = raw?.trim().orEmpty()
    if (text.isEmpty()) return GENERIC_COPY
    if (text in PLAIN_SKILL_ERRORS) return text
    val lower = text.lowercase()
    return when {
        "selectable text" in lower || "no text" in lower -> SKILL_NEEDS_SELECTABLE_TEXT
        "not configured" in lower -> SKILL_PROVIDER_NOT_SET_UP
        "document not found" in lower || "no longer in your library" in lower -> SKILL_DOCUMENT_GONE
        "401" in lower || "403" in lower || ("invalid" in lower && "key" in lower) -> AUTH_COPY
        "429" in lower -> RATE_LIMIT_COPY
        "timeout" in lower || "timed out" in lower -> TIMEOUT_COPY
        "unable to resolve host" in lower || "failed to connect" in lower ||
            "connection" in lower || "ssl" in lower || "connect" in lower -> CONNECTION_COPY
        "http" in lower || "response" in lower || "exception" in lower ||
            "json" in lower || "serialization" in lower || "eof" in lower ||
            "socket" in lower || "{" in text || "}" in text || "body" in lower -> REQUEST_COPY
        text.length > 180 -> GENERIC_COPY
        else -> text
    }
}

/** Plain labels for stored scope ids, or null for an unknown scope. */
internal fun skillScopeLabel(scope: String): String? = when (scope) {
    "book" -> "Whole document"
    "message" -> "Selected passage"
    "conversation" -> "Conversation"
    else -> null
}
