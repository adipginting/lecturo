package com.adipginting.lecturo.ui.theme

import android.content.Context
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

private val Context.appearanceStore by preferencesDataStore(name = "appearance")

/**
 * Persisted look-and-feel preferences. Today this is only the glass layer
 * switch, but it gives appearance its own DataStore rather than tucking UI
 * state into chat or sync settings.
 */
class AppearanceSettings(private val context: Context) {

    /** Frosted leather/vellum surfaces on. Off means solid parchment/leather. */
    val glassEffects: Flow<Boolean> =
        context.appearanceStore.data.map { it[GLASS_KEY] ?: DEFAULT_GLASS_EFFECTS }

    suspend fun saveGlassEffects(enabled: Boolean) {
        context.appearanceStore.edit { it[GLASS_KEY] = enabled }
    }

    companion object {
        /** Fresh installs open with the glass layer on. */
        const val DEFAULT_GLASS_EFFECTS = true

        internal val GLASS_KEY = booleanPreferencesKey("glass_effects")
    }
}
