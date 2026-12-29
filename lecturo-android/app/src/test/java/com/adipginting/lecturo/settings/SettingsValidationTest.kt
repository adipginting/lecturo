package com.adipginting.lecturo.settings

import com.adipginting.lecturo.chat.ALL_PROVIDER_IDS
import com.adipginting.lecturo.chat.ChatSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsValidationTest {

    @Test
    fun `copilot is never selectable`() {
        assertFalse(isProviderAvailable("copilot"))
        assertFalse("copilot" in ALL_PROVIDER_IDS.filter(::isProviderAvailable))
        assertTrue(isProviderAvailable("deepseek"))
        assertTrue(isProviderAvailable("lecturo"))
        assertFalse(isProviderAvailable("not-a-provider"))
    }

    @Test
    fun `hosted providers need an api key`() {
        for (id in listOf("openai", "kimi", "openrouter", "deepseek", "anthropic")) {
            val missing = validateProvider(id, ProviderDraft())
            assertNotNull("$id should require a key", missing.apiKey)
            assertFalse(missing.isValid)
            assertTrue(
                "$id should save with a key and defaults",
                validateProvider(id, ProviderDraft(apiKey = "sk-test")).isValid,
            )
        }
    }

    @Test
    fun `optional base url falls back to the provider default`() {
        assertTrue(validateProvider("openai", ProviderDraft(apiKey = "k")).isValid)
        assertTrue(
            validateProvider(
                "openai",
                ProviderDraft(apiKey = "k", baseUrl = "https://example.com/v1"),
            ).isValid,
        )
    }

    @Test
    fun `a typed base url must be a full http address`() {
        assertNotNull(
            validateProvider("openai", ProviderDraft(apiKey = "k", baseUrl = "api.example.com")).baseUrl,
        )
        assertNotNull(
            validateProvider("openai", ProviderDraft(apiKey = "k", baseUrl = "ftp://example.com")).baseUrl,
        )
        assertNull(
            validateProvider(
                "openai",
                ProviderDraft(apiKey = "k", baseUrl = "http://192.168.1.2:11434/v1"),
            ).baseUrl,
        )
    }

    @Test
    fun `lecturo cloud needs its relay address but not an api key`() {
        val missing = validateProvider(ChatSettings.LECTURO, ProviderDraft())
        assertNotNull(missing.baseUrl)
        assertNull(missing.apiKey)
        assertTrue(
            validateProvider(
                ChatSettings.LECTURO,
                ProviderDraft(baseUrl = "https://relay.example.org"),
            ).isValid,
        )
        assertNotNull(
            validateProvider(
                ChatSettings.LECTURO,
                ProviderDraft(baseUrl = "relay.example.org"),
            ).baseUrl,
        )
        assertTrue(
            validateProvider(
                ChatSettings.LECTURO,
                ProviderDraft(baseUrl = "http://192.168.1.4:8787", apiKey = "custom"),
            ).isValid,
        )
    }

    @Test
    fun `servers accept empty config or paired zotero credentials`() {
        assertTrue(validateServers(ServerDraft()).isValid)
        val userOnly = validateServers(ServerDraft(zoteroUserId = "123"))
        assertNotNull(userOnly.zoteroApiKey)
        assertNull(userOnly.zoteroUserId)
        val keyOnly = validateServers(ServerDraft(zoteroApiKey = "secret"))
        assertNotNull(keyOnly.zoteroUserId)
        assertTrue(
            validateServers(ServerDraft(zoteroUserId = "123", zoteroApiKey = "secret")).isValid,
        )
    }

    @Test
    fun `server urls are validated when present`() {
        assertNotNull(validateServers(ServerDraft(calibreUrl = "192.168.1.10:8080")).calibreUrl)
        assertNotNull(validateServers(ServerDraft(zoteroApiBase = "not a url")).zoteroApiBase)
        assertTrue(
            validateServers(
                ServerDraft(
                    calibreUrl = "http://192.168.1.10:8080",
                    zoteroUserId = "1",
                    zoteroApiKey = "k",
                    zoteroApiBase = "https://api.zotero.org",
                ),
            ).isValid,
        )
    }

    @Test
    fun `compaction threshold is a bounded whole number`() {
        assertEquals(8000, parseCompactionThreshold("8000"))
        assertEquals(1000, parseCompactionThreshold(" 1000 "))
        assertEquals(1_000_000, parseCompactionThreshold("1000000"))
        assertNull(parseCompactionThreshold("999"))
        assertNull(parseCompactionThreshold("1000001"))
        assertNull(parseCompactionThreshold("abc"))
        assertNull(parseCompactionThreshold(""))

        assertNull(compactionThresholdError("8000"))
        assertTrue(compactionThresholdError("").orEmpty().contains("Enter"))
        assertTrue(compactionThresholdError("abc").orEmpty().contains("whole number"))
        assertTrue(compactionThresholdError("500").orEmpty().contains("1,000"))
        assertTrue(compactionThresholdError("2000000").orEmpty().contains("1,000,000"))
    }

    @Test
    fun `section names map to the accordion group and its lazy item`() {
        assertEquals(SettingsTarget(SettingsSection.Connections, SettingsItemKeys.Provider), settingsTarget("provider"))
        assertEquals(SettingsTarget(SettingsSection.Connections, SettingsItemKeys.Servers), settingsTarget("servers"))
        assertEquals(SettingsTarget(SettingsSection.Prompts, SettingsItemKeys.Skills), settingsTarget("skills"))
        assertEquals(SettingsTarget(SettingsSection.Prompts, SettingsItemKeys.Prompts), settingsTarget("prompts"))
        assertEquals(SettingsTarget(SettingsSection.Reading, SettingsItemKeys.Reading), settingsTarget("ai"))
        assertEquals(SettingsTarget(SettingsSection.Appearance, SettingsItemKeys.Appearance), settingsTarget("common"))
        assertNull(settingsTarget("nonsense"))
        assertNull(settingsTarget(null))
    }

    @Test
    fun `lazy item keys expand only the open section and keep targets present`() {
        val connections = settingsItemKeys(SettingsSection.Connections)
        assertTrue(SettingsItemKeys.Provider in connections)
        assertTrue(SettingsItemKeys.Servers in connections)
        assertTrue(connections.indexOf(SettingsItemKeys.Provider) < connections.indexOf(SettingsItemKeys.Servers))
        assertFalse(SettingsItemKeys.Provider in settingsItemKeys(SettingsSection.Appearance))
        assertTrue(SettingsItemKeys.Appearance in settingsItemKeys(SettingsSection.Appearance))
        assertTrue(SettingsItemKeys.Skills in settingsItemKeys(SettingsSection.Prompts))
        assertTrue(SettingsItemKeys.Prompts in settingsItemKeys(SettingsSection.Prompts))
        assertTrue(SettingsItemKeys.Prompts !in settingsItemKeys(null))
        assertTrue(SettingsItemKeys.SectionConnections in settingsItemKeys(null))
    }

    @Test
    fun `url helper allows blank and requires scheme and host`() {
        assertNull(urlError(""))
        assertNull(urlError("   "))
        assertNull(urlError("https://api.example.com/v1"))
        assertNotNull(urlError("api.example.com"))
        assertNotNull(urlError("ftp://example.com"))
        assertNotNull(urlError("https://"))
    }
}
