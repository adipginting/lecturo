package com.adipginting.lecturo.settings

import com.adipginting.lecturo.chat.ProviderSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsDraftStateTest {

    @Test
    fun `drafts survive switching providers and later seeding`() {
        var state = ProviderDraftState()
        state = state.seed("openai", ProviderSettings(apiKey = "stored-openai", baseUrl = "https://api.openai.com/v1"))
        state = state.seed("deepseek", ProviderSettings(apiKey = "stored-deepseek"))
        state = state.edit("openai", state.draftFor("openai").copy(model = "gpt-4.1"))

        assertTrue(state.isDirty("openai"))
        assertFalse(state.isDirty("deepseek"))
        assertEquals("gpt-4.1", state.draftFor("openai").model)
        assertEquals("stored-deepseek", state.draftFor("deepseek").apiKey)

        // Another emission for a different provider leaves the openai draft alone.
        state = state.seed("deepseek", ProviderSettings(apiKey = "stored-deepseek"))
        assertEquals("gpt-4.1", state.draftFor("openai").model)
        assertTrue(state.isDirty("openai"))
        assertEquals(setOf("openai"), state.dirtyProviderIds())
    }

    @Test
    fun `a dirty draft is not overwritten by a persisted emission`() {
        var state = ProviderDraftState()
        state = state.seed("openai", ProviderSettings(apiKey = "old"))
        state = state.edit("openai", ProviderDraft(apiKey = "typed"))
        state = state.seed("openai", ProviderSettings(apiKey = "new-from-elsewhere"))

        assertEquals("typed", state.draftFor("openai").apiKey)
        assertTrue(state.isDirty("openai"))
        assertEquals("new-from-elsewhere", state.baselineFor("openai").apiKey)
    }

    @Test
    fun `clean drafts follow persisted updates`() {
        var state = ProviderDraftState().seed("openai", ProviderSettings(apiKey = "old"))
        state = state.seed("openai", ProviderSettings(apiKey = "new"))
        assertEquals("new", state.draftFor("openai").apiKey)
        assertFalse(state.isDirty("openai"))
    }

    @Test
    fun `saving normalizes and clears the dirty state`() {
        var state = ProviderDraftState().seed("openai", ProviderSettings())
        state = state.edit(
            "openai",
            ProviderDraft(apiKey = " key ", baseUrl = " https://example.com "),
        )
        assertTrue(state.isDirty("openai"))
        state = state.markSaved("openai")
        assertEquals(
            ProviderDraft(apiKey = "key", baseUrl = "https://example.com"),
            state.draftFor("openai"),
        )
        assertFalse(state.isDirty("openai"))
        assertEquals(emptySet<String>(), state.dirtyProviderIds())
    }

    @Test
    fun `discard restores the baseline and discardAll clears every provider`() {
        var state = ProviderDraftState().seed("openai", ProviderSettings(apiKey = "stored"))
        state = state.edit("openai", ProviderDraft(apiKey = "typed"))
        state = state.edit("kimi", ProviderDraft(apiKey = "kimi-typed"))
        assertEquals(setOf("openai", "kimi"), state.dirtyProviderIds())

        state = state.discard("kimi")
        assertFalse(state.isDirty("kimi"))
        assertTrue(state.draftFor("kimi").apiKey.isEmpty())
        assertTrue(state.isDirty("openai"))

        state = state.discardAll()
        assertEquals(emptySet<String>(), state.dirtyProviderIds())
        assertEquals("stored", state.draftFor("openai").apiKey)
    }

    @Test
    fun `whitespace only edits are not dirty`() {
        var state = ProviderDraftState().seed("openai", ProviderSettings(apiKey = "k"))
        state = state.edit("openai", state.draftFor("openai").copy(apiKey = "k   "))
        assertFalse(state.isDirty("openai"))
    }

    @Test
    fun `server state tracks edits seeding and clearing all config`() {
        val stored = ServerDraft(
            calibreUrl = "http://192.168.1.10:8080",
            zoteroUserId = "1",
            zoteroApiKey = "k",
        )
        var state = ServerDraftState().seed(stored)
        assertFalse(state.isDirty)
        assertFalse(state.clearsAllConfigured)

        state = state.edit(ServerDraft())
        assertTrue(state.isDirty)
        assertTrue(state.clearsAllConfigured)

        // An emission while dirty keeps the edit but updates the baseline.
        val seeded = state.seed(stored)
        assertTrue(seeded.isDirty)
        assertTrue(seeded.clearsAllConfigured)

        val saved = seeded.markSaved()
        assertFalse(saved.isDirty)
        assertEquals("", saved.baseline.calibreUrl)
        assertFalse(saved.clearsAllConfigured)
    }

    @Test
    fun `server state discards back to the persisted baseline`() {
        val baseline = ServerDraft(calibreUrl = "http://192.168.1.10:8080")
        val state = ServerDraftState()
            .seed(baseline)
            .edit(ServerDraft(calibreUrl = "not a url"))
            .discard()
        assertEquals(baseline, state.draft)
        assertFalse(state.isDirty)

        val dirty = ServerDraftState()
            .seed(baseline)
            .edit(ServerDraft(calibreUrl = "not a url"))
        assertTrue(dirty.isDirty)
        assertFalse(dirty.clearsAllConfigured)
    }
}
