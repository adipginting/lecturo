package com.adipginting.lecturo.settings

import java.net.SocketTimeoutException
import java.net.UnknownHostException

/**
 * Turns a model-list failure into a plain next step. Provider bodies and
 * exception messages stay out of the UI; only enough of the failure is read to
 * choose the right sentence.
 */
internal fun modelFetchErrorCopy(error: Throwable): String {
    if (error is UnknownHostException || error is SocketTimeoutException) {
        return if (error is SocketTimeoutException) {
            "The provider took too long to answer. Check your connection, then try again."
        } else {
            "Couldn't reach the provider. Check the address and your connection, then try again."
        }
    }
    val raw = error.message.orEmpty()
    val lower = raw.lowercase()
    val status = Regex("""\bHTTP\s+(\d{3})\b""").find(raw)?.groupValues?.get(1)?.toIntOrNull()
    return when {
        status == 401 || status == 403 ||
            lower.contains("unauthorized") || lower.contains("forbidden") ->
            "The provider didn't accept that API key. Check the key, then try again."
        status == 404 ->
            "That address has no model list. Check the base URL, then try again."
        status == 429 ->
            "The provider is rate-limiting requests. Wait a moment, then try again."
        status != null && status in 500..599 ->
            "The provider had a server problem. Try again in a moment."
        lower.contains("unable to resolve host") || lower.contains("failed to connect") ||
            lower.contains("connection refused") || lower.contains("timeout") ||
            lower.contains("timed out") || lower.contains("connect") ->
            "Couldn't reach the provider. Check the address and your connection, then try again."
        lower.contains("json") || lower.contains("serialization") ||
            lower.contains("expected start") || lower.contains("unexpected token") ->
            "That address didn't return a model list. Check the base URL, then try again."
        lower.contains("empty response") ->
            "The provider returned an empty model list. Try again."
        else ->
            "Couldn't fetch the model list. Check the address and key, then try again."
    }
}
