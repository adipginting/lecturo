package com.adipginting.lecturo.ui.theme

/**
 * A failure the user can act on: what happened, what to do about it, and the
 * raw provider/server text kept separate so it can hide behind "Details".
 */
data class UserError(
    val title: String,
    val message: String,
    val details: String? = null,
    val retryable: Boolean = true,
    /** True when the fix lives in Settings → Chat provider. */
    val needsSetup: Boolean = false,
)

private val HTTP_STATUS = Regex("""\bHTTP\s+(\d{3})\b""")

/** The status code in a provider/server failure, when its message carries one. */
fun httpStatusCodeIn(message: String?): Int? =
    message?.let { HTTP_STATUS.find(it)?.groupValues?.getOrNull(1)?.toIntOrNull() }

/** Raw diagnostic text, or null when it would say nothing new. */
internal fun Throwable.diagnostics(): String? =
    message?.trim()?.takeIf { it.isNotEmpty() } ?: javaClass.simpleName
