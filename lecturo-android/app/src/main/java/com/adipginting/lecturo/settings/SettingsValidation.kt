package com.adipginting.lecturo.settings

import com.adipginting.lecturo.chat.ALL_PROVIDER_IDS
import com.adipginting.lecturo.chat.ChatSettings
import com.adipginting.lecturo.chat.ProviderSettings
import com.adipginting.lecturo.chat.providerDisplayName
import java.net.URI
import java.net.URISyntaxException

// ---------------------------------------------------------------------------
// Provider availability & section targets
// ---------------------------------------------------------------------------

/** Providers that cannot chat; kept out of every selectable list. */
internal val UNAVAILABLE_PROVIDER_IDS = setOf("copilot")

internal fun isProviderAvailable(providerId: String): Boolean =
    providerId in ALL_PROVIDER_IDS && providerId !in UNAVAILABLE_PROVIDER_IDS

internal enum class SettingsSection(val title: String) {
    Appearance("Common & Appearance"),
    Reading("Reading & AI"),
    Connections("Connections"),
    Prompts("Prompts & Skills"),
}

/** Stable LazyColumn item keys shared with the navigation callers. */
internal object SettingsItemKeys {
    const val SectionAppearance = "section_appearance"
    const val Appearance = "settings_appearance"
    const val SectionReading = "section_reading"
    const val Reading = "settings_reading"
    const val SectionConnections = "section_connections"
    const val Provider = "settings_provider"
    const val Servers = "settings_servers"
    const val SectionPrompts = "section_prompts"
    const val Skills = "settings_skills"
    const val Prompts = "settings_prompts"
}

internal data class SettingsTarget(
    val section: SettingsSection,
    val itemKey: String,
)

/**
 * Maps a deep-link section name to the accordion group and the LazyColumn item
 * to reveal. `provider` and `servers` both live under Connections; `skills`
 * and `prompts` under Prompts & Skills.
 */
internal fun settingsTarget(initialSection: String?): SettingsTarget? =
    when (initialSection?.trim()?.lowercase()) {
        "appearance", "common" ->
            SettingsTarget(SettingsSection.Appearance, SettingsItemKeys.Appearance)
        "reading", "ai" ->
            SettingsTarget(SettingsSection.Reading, SettingsItemKeys.Reading)
        "provider", "connections" ->
            SettingsTarget(SettingsSection.Connections, SettingsItemKeys.Provider)
        "servers" ->
            SettingsTarget(SettingsSection.Connections, SettingsItemKeys.Servers)
        "skills" ->
            SettingsTarget(SettingsSection.Prompts, SettingsItemKeys.Skills)
        "prompts" ->
            SettingsTarget(SettingsSection.Prompts, SettingsItemKeys.Prompts)
        else -> null
    }

/** Item keys in the order they are emitted for the currently open group. */
internal fun settingsItemKeys(openSection: SettingsSection?): List<String> = buildList {
    add(SettingsItemKeys.SectionAppearance)
    if (openSection == SettingsSection.Appearance) add(SettingsItemKeys.Appearance)
    add(SettingsItemKeys.SectionReading)
    if (openSection == SettingsSection.Reading) add(SettingsItemKeys.Reading)
    add(SettingsItemKeys.SectionConnections)
    if (openSection == SettingsSection.Connections) {
        add(SettingsItemKeys.Provider)
        add(SettingsItemKeys.Servers)
    }
    add(SettingsItemKeys.SectionPrompts)
    if (openSection == SettingsSection.Prompts) {
        add(SettingsItemKeys.Skills)
        add(SettingsItemKeys.Prompts)
    }
}

// ---------------------------------------------------------------------------
// URL & number validation
// ---------------------------------------------------------------------------

/**
 * Null when [value] is blank or a complete http(s) address with a host;
 * otherwise a plain sentence naming [what] and how to fix it.
 */
internal fun urlError(value: String, what: String = "Address"): String? {
    val trimmed = value.trim()
    if (trimmed.isEmpty()) return null
    val uri = try {
        URI(trimmed)
    } catch (e: URISyntaxException) {
        return "$what must be a full http:// or https:// address."
    }
    val scheme = uri.scheme?.lowercase()
    if (scheme != "http" && scheme != "https") {
        return "$what must start with http:// or https://."
    }
    if (uri.host.isNullOrBlank()) {
        return "$what must be a full http:// or https:// address."
    }
    return null
}

internal const val MIN_COMPACTION_THRESHOLD = 1_000
internal const val MAX_COMPACTION_THRESHOLD = 1_000_000

private fun Int.grouped(): String =
    toString().reversed().chunked(3).joinToString(",").reversed()

/** A whole-token count inside the accepted range, or null. */
internal fun parseCompactionThreshold(text: String): Int? =
    text.trim().toIntOrNull()?.takeIf { it in MIN_COMPACTION_THRESHOLD..MAX_COMPACTION_THRESHOLD }

internal fun compactionThresholdError(text: String): String? {
    val trimmed = text.trim()
    if (trimmed.isEmpty()) return "Enter a token limit."
    val number = trimmed.toIntOrNull()
        ?: return "Use a whole number of tokens, for example 8000."
    return when {
        number < MIN_COMPACTION_THRESHOLD ->
            "Use at least ${MIN_COMPACTION_THRESHOLD.grouped()} tokens."
        number > MAX_COMPACTION_THRESHOLD ->
            "Use at most ${MAX_COMPACTION_THRESHOLD.grouped()} tokens."
        else -> null
    }
}

// ---------------------------------------------------------------------------
// Provider drafts & validation
// ---------------------------------------------------------------------------

internal data class ProviderDraft(
    val baseUrl: String = "",
    val apiKey: String = "",
    val model: String = "",
) {
    fun normalized(): ProviderDraft = copy(
        baseUrl = baseUrl.trim(),
        apiKey = apiKey.trim(),
        model = model.trim(),
    )

    fun toSettings(): ProviderSettings = ProviderSettings(
        baseUrl = baseUrl.trim(),
        apiKey = apiKey.trim(),
        model = model.trim(),
    )

    companion object {
        fun from(settings: ProviderSettings): ProviderDraft = ProviderDraft(
            baseUrl = settings.baseUrl,
            apiKey = settings.apiKey,
            model = settings.model,
        )
    }
}

internal data class ProviderFieldErrors(
    val baseUrl: String? = null,
    val apiKey: String? = null,
) {
    val isValid: Boolean get() = baseUrl == null && apiKey == null
}

/**
 * The fields a provider cannot work without. API keys are required for every
 * hosted provider; Lecturo Cloud needs its relay address instead and accepts an
 * empty key because the install's device id is used. Base URLs that are left
 * empty fall back to the provider default, but a typed address must be valid.
 */
internal fun validateProvider(providerId: String, draft: ProviderDraft): ProviderFieldErrors {
    if (!isProviderAvailable(providerId)) {
        return ProviderFieldErrors(baseUrl = "GitHub Copilot isn't available. Choose another provider.")
    }
    val base = draft.baseUrl.trim()
    val key = draft.apiKey.trim()
    val urlProblem = urlError(
        base,
        if (providerId == ChatSettings.LECTURO) "Relay address" else "Base URL",
    )
    return if (providerId == ChatSettings.LECTURO) {
        ProviderFieldErrors(
            baseUrl = if (base.isEmpty()) "Add the relay address for Lecturo Cloud." else urlProblem,
        )
    } else {
        ProviderFieldErrors(
            baseUrl = urlProblem,
            apiKey = if (key.isEmpty()) {
                "Add your ${providerDisplayName(providerId)} API key."
            } else {
                null
            },
        )
    }
}

/**
 * Per-provider edit buffers. A draft stays alive while another provider is
 * selected, and only a clean buffer follows a newly persisted value; a dirty
 * one is never overwritten by a settings flow emission.
 */
internal data class ProviderDraftState(
    val drafts: Map<String, ProviderDraft> = emptyMap(),
    val baselines: Map<String, ProviderDraft> = emptyMap(),
) {
    fun baselineFor(providerId: String): ProviderDraft =
        baselines[providerId] ?: ProviderDraft()

    fun draftFor(providerId: String): ProviderDraft =
        drafts[providerId] ?: baselineFor(providerId)

    fun isDirty(providerId: String): Boolean =
        draftFor(providerId).normalized() != baselineFor(providerId).normalized()

    fun dirtyProviderIds(): Set<String> =
        (drafts.keys + baselines.keys)
            .filterTo(linkedSetOf()) { isDirty(it) }

    fun seed(providerId: String, stored: ProviderSettings): ProviderDraftState {
        val storedDraft = ProviderDraft.from(stored)
        val nextDraft = if (isDirty(providerId)) draftFor(providerId) else storedDraft
        return copy(
            drafts = drafts + (providerId to nextDraft),
            baselines = baselines + (providerId to storedDraft),
        )
    }

    fun edit(providerId: String, next: ProviderDraft): ProviderDraftState =
        copy(drafts = drafts + (providerId to next))

    fun markSaved(
        providerId: String,
        saved: ProviderDraft = draftFor(providerId),
    ): ProviderDraftState {
        val clean = saved.normalized()
        return copy(
            drafts = drafts + (providerId to clean),
            baselines = baselines + (providerId to clean),
        )
    }

    fun discard(providerId: String): ProviderDraftState =
        copy(drafts = drafts + (providerId to baselineFor(providerId)))

    fun discardAll(): ProviderDraftState = copy(drafts = baselines)
}

// ---------------------------------------------------------------------------
// Server drafts & validation
// ---------------------------------------------------------------------------

internal data class ServerDraft(
    val calibreUrl: String = "",
    val zoteroUserId: String = "",
    val zoteroApiKey: String = "",
    val zoteroApiBase: String = "",
) {
    fun normalized(): ServerDraft = ServerDraft(
        calibreUrl = calibreUrl.trim(),
        zoteroUserId = zoteroUserId.trim(),
        zoteroApiKey = zoteroApiKey.trim(),
        zoteroApiBase = zoteroApiBase.trim(),
    )

    val isBlank: Boolean get() = normalized() == ServerDraft()
}

internal data class ServerFieldErrors(
    val calibreUrl: String? = null,
    val zoteroUserId: String? = null,
    val zoteroApiKey: String? = null,
    val zoteroApiBase: String? = null,
) {
    val isValid: Boolean
        get() = calibreUrl == null && zoteroUserId == null &&
            zoteroApiKey == null && zoteroApiBase == null
}

internal fun validateServers(draft: ServerDraft): ServerFieldErrors {
    val clean = draft.normalized()
    val userId = clean.zoteroUserId
    val apiKey = clean.zoteroApiKey
    return ServerFieldErrors(
        calibreUrl = urlError(clean.calibreUrl, "Calibre URL"),
        zoteroUserId = if (apiKey.isNotEmpty() && userId.isEmpty()) {
            "Add your Zotero user ID, or clear the API key."
        } else {
            null
        },
        zoteroApiKey = if (userId.isNotEmpty() && apiKey.isEmpty()) {
            "Add your Zotero API key, or clear the user ID."
        } else {
            null
        },
        zoteroApiBase = urlError(clean.zoteroApiBase, "Zotero API base"),
    )
}

internal data class ServerDraftState(
    val draft: ServerDraft = ServerDraft(),
    val baseline: ServerDraft = ServerDraft(),
) {
    val isDirty: Boolean get() = draft.normalized() != baseline.normalized()

    /** True when saving would wipe every previously configured server at once. */
    val clearsAllConfigured: Boolean
        get() = draft.isBlank && !baseline.isBlank

    fun seed(stored: ServerDraft): ServerDraftState {
        val nextDraft = if (isDirty) draft else stored
        return copy(draft = nextDraft, baseline = stored)
    }

    fun edit(next: ServerDraft): ServerDraftState = copy(draft = next)

    fun markSaved(): ServerDraftState {
        val clean = draft.normalized()
        return copy(draft = clean, baseline = clean)
    }

    fun discard(): ServerDraftState = copy(draft = baseline)
}

internal data class SettingsNotice(
    val text: String,
    val isError: Boolean = false,
)
