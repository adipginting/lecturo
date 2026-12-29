package com.adipginting.lecturo.skills

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException

/** The shape a marketplace catalog serves: `{"skills": [ … ]}`. */
@Serializable
internal data class SkillCatalogBody(val skills: List<SkillManifest> = emptyList())

/** Why a catalog couldn't be read; the screen turns each into plain copy. */
internal sealed class CatalogFetchException(
    message: String? = null,
    cause: Throwable? = null,
) : Exception(message, cause) {
    class Unreachable(cause: Throwable) : CatalogFetchException(cause = cause)
    class Refused(val status: Int) : CatalogFetchException()
    class Invalid : CatalogFetchException()
}

/**
 * Reads a skills catalog. The catalog is a URL the user configures, exactly as
 * the remote libraries are: no Lecturo account, no background refresh.
 */
internal object SkillCatalog {
    private val client = OkHttpClient()
    private val json = Json { ignoreUnknownKeys = true }

    suspend fun fetch(catalogUrl: String): List<SkillManifest> = withContext(Dispatchers.IO) {
        val request = try {
            Request.Builder().url(catalogUrl).build()
        } catch (e: IllegalArgumentException) {
            throw CatalogFetchException.Invalid()
        }
        val response = try {
            client.newCall(request).execute()
        } catch (e: IOException) {
            throw CatalogFetchException.Unreachable(e)
        }
        response.use {
            if (!it.isSuccessful) throw CatalogFetchException.Refused(it.code)
            val body = (
                try {
                    it.body?.string()
                } catch (e: IOException) {
                    throw CatalogFetchException.Unreachable(e)
                }
                ) ?: throw CatalogFetchException.Invalid()
            try {
                json.decodeFromString<SkillCatalogBody>(body).skills
            } catch (e: SerializationException) {
                throw CatalogFetchException.Invalid()
            } catch (e: IllegalArgumentException) {
                throw CatalogFetchException.Invalid()
            }
        }
    }
}
