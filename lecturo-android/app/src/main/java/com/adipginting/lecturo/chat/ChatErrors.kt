package com.adipginting.lecturo.chat

import com.adipginting.lecturo.ui.theme.UserError
import com.adipginting.lecturo.ui.theme.diagnostics
import com.adipginting.lecturo.ui.theme.httpStatusCodeIn
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

/**
 * Turns a provider/network failure into what the person can do next, keeping
 * the raw message only for the "Details" disclosure.
 */
fun chatFailure(error: Throwable, providerName: String): UserError {
    val raw = error.message.orEmpty()
    val lower = raw.lowercase()
    val status = httpStatusCodeIn(raw)
    val details = error.diagnostics()
    val setup = UserError(
        title = "$providerName isn't set up",
        message = when (providerName) {
            "Lecturo Cloud" -> "Add the Lecturo Cloud relay address in Settings, then try again."
            else -> "Add the API key for $providerName in Settings, then try again."
        },
        details = details,
        retryable = false,
        needsSetup = true,
    )
    if ("not configured" in lower) return setup
    return when {
        "does not support images" in lower || "vision" in lower && "model" in lower -> UserError(
            title = "This model can't read images",
            message = "Switch this conversation to a vision-capable model, or turn off the vision override in Settings.",
            details = details,
            retryable = false,
            needsSetup = true,
        )
        "screenshot is missing" in lower -> UserError(
            title = "Screenshot is missing",
            message = "The screenshot for this conversation is no longer in storage. Start a new conversation from the page.",
            details = details,
            retryable = false,
        )
        status == 401 || status == 403 -> UserError(
            title = "The API key was rejected",
            message = "Check the API key for $providerName in Settings, then try again.",
            details = details,
            retryable = false,
            needsSetup = true,
        )
        status == 429 -> UserError(
            title = "Rate limit reached",
            message = "Wait a moment and try again, or switch to another model.",
            details = details,
        )
        status == 404 -> UserError(
            title = "Model or address not found",
            message = "Check the model name and server address for $providerName in Settings.",
            details = details,
            retryable = false,
            needsSetup = true,
        )
        status == 400 -> UserError(
            title = "The provider refused the message",
            message = "Try a shorter message or another model. If it keeps happening, check the model name in Settings.",
            details = details,
        )
        status != null && status in 500..599 -> UserError(
            title = "$providerName is having trouble",
            message = "The provider reported a temporary problem. Try again in a moment.",
            details = details,
        )
        error is SocketTimeoutException || "timed out" in lower || "timeout" in lower -> UserError(
            title = "The provider took too long",
            message = "Try again, or compact the conversation if it has grown long.",
            details = details,
        )
        error is UnknownHostException || error is ConnectException ||
            (error is IOException && "HTTP" !in raw) -> UserError(
            title = "Couldn't reach $providerName",
            message = "Check your internet connection and the server address, then try again.",
            details = details,
        )
        "empty response" in lower -> UserError(
            title = "The provider sent an empty reply",
            message = "Try again. If it keeps happening, switch models or check the server address in Settings.",
            details = details,
        )
        "conversation not found" in lower -> UserError(
            title = "Conversation not found",
            message = "It may have been deleted. Go back to the conversation list and choose another.",
            details = details,
            retryable = false,
        )
        else -> UserError(
            title = "Message not sent",
            message = "Something went wrong while contacting $providerName. Try again, or check the provider settings if it keeps happening.",
            details = details,
        )
    }
}

/** The preflight refusal shown before a message is sent to an unconfigured provider. */
fun providerSetupError(readiness: ProviderReadiness): UserError = UserError(
    title = "${readiness.providerName} isn't set up",
    message = readiness.message
        ?: "Configure ${readiness.providerName} in Settings before sending a message.",
    retryable = false,
    needsSetup = true,
)
