package com.adipginting.lecturo.spec

import com.adipginting.lecturo.chat.ALL_PROVIDER_IDS
import com.adipginting.lecturo.chat.AnthropicProvider
import com.adipginting.lecturo.chat.ChatSettings
import com.adipginting.lecturo.chat.CopilotProvider
import com.adipginting.lecturo.chat.ProviderSettings
import com.adipginting.lecturo.chat.defaultSupportsVision
import com.adipginting.lecturo.chat.providerDisplayName
import com.adipginting.lecturo.chat.supportsVision
import com.adipginting.lecturo.domain.skills.STARTER_SKILLS
import com.adipginting.lecturo.domain.skills.Skill
import com.adipginting.lecturo.library.BookFile
import com.adipginting.lecturo.skills.SkillManifest
import com.adipginting.lecturo.skills.toSkill
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Pins the Android app rules to the shared canonical fixtures. */
class SpecFixturesTest {

    private fun JsonObject.string(key: String): String =
        getValue(key).jsonPrimitive.content

    private fun JsonObject.stringOrNull(key: String): String? =
        getValue(key).jsonPrimitive.contentOrNull

    private fun JsonObject.boolean(key: String): Boolean =
        getValue(key).jsonPrimitive.boolean

    private fun hexToBytes(hex: String): ByteArray =
        hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

    private fun skillFrom(element: JsonObject): Skill = Skill(
        id = element.string("id"),
        name = element.string("name"),
        description = element.string("description"),
        author = element.stringOrNull("author"),
        version = element.string("version"),
        scope = element.string("scope"),
        trigger = element.string("trigger"),
        template = element.string("template"),
        price = element.stringOrNull("price"),
    )

    @Test
    fun `vision capability matches the shared fixture`() {
        val root = SpecFixtures.json("vision.json")
        for (element in root.getValue("cases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val provider = case.string("provider")
            val model = case.string("model")
            val expected = case.boolean("expected")
            val overrides = case.getValue("overrides").jsonObject
                .mapValues { it.value.jsonPrimitive.boolean }
            if (overrides.isEmpty()) {
                assertEquals("$name default", expected, defaultSupportsVision(provider, model))
            }
            assertEquals("$name override", expected, supportsVision(provider, model, overrides))
        }
    }

    @Test
    fun `provider catalogue matches the shared fixture`() {
        val root = SpecFixtures.json("providers.json")
        val rules = root.getValue("rules").jsonObject
        assertEquals(root.string("defaultProvider"), ChatSettings.DEFAULT_PROVIDER)
        assertEquals(rules.string("defaultProvider"), ChatSettings.DEFAULT_PROVIDER)

        val order = root.getValue("providerOrder").jsonArray.map { it.jsonPrimitive.content }
        assertEquals(order, ALL_PROVIDER_IDS)

        val providers = root.getValue("providers").jsonArray.map { it.jsonObject }
        assertEquals(order.toSet(), providers.map { it.string("id") }.toSet())

        for (provider in providers) {
            val id = provider.string("id")
            val label = provider.string("label")
            val defaultBaseUrl = provider.stringOrNull("defaultBaseUrl")
            val defaultModel = provider.string("defaultModel")
            val requiresKey = provider.boolean("requiresKey")
            val supported = provider.boolean("supported")
            val anthropic = provider.boolean("anthropic")

            assertEquals("$id label", label, providerDisplayName(id))
            assertEquals("$id defaultBaseUrl", defaultBaseUrl.orEmpty(), ChatSettings.defaultBaseUrl(id))
            assertEquals("$id defaultModel", defaultModel, ChatSettings.defaultModel(id))

            val apiKey = if (id == ChatSettings.LECTURO) "device-id" else ""
            val built = ChatSettings.buildProvider(
                id,
                ProviderSettings(baseUrl = "https://relay.example/v1", apiKey = apiKey),
            )
            assertEquals("$id supported", supported, built !is CopilotProvider)
            assertEquals("$id anthropic", anthropic, built is AnthropicProvider)
            if (supported) {
                assertEquals("$id requiresKey", requiresKey, !built.isConfigured)
            }
        }
    }

    @Test
    fun `skills match the shared fixture`() {
        val root = SpecFixtures.json("skills.json")
        val json = Json { ignoreUnknownKeys = true }

        for (element in root.getValue("manifestCases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val manifest = json.decodeFromString<SkillManifest>(
                case.getValue("input").toString(),
            )
            val expectedElement = case.getValue("expected")
            val expected = if (expectedElement is JsonNull) {
                null
            } else {
                skillFrom(expectedElement.jsonObject)
            }
            assertEquals("$name", expected, manifest.toSkill(null))
        }

        val starters = root.getValue("starterSkills").jsonArray
            .map { skillFrom(it.jsonObject) }
        assertEquals(starters, STARTER_SKILLS)
    }

    @Test
    fun `import sniffing headers match the shared fixture`() {
        val root = SpecFixtures.json("import-sniffing.json")
        for (element in root.getValue("headerCases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val bytes = hexToBytes(case.string("bytesHex"))
            assertEquals("$name sniff", case.stringOrNull("sniff"), BookFile.sniff(bytes))
            assertEquals("$name webPage", case.boolean("webPage"), BookFile.isWebPage(bytes))
        }
    }

    @Test
    fun `import sniffing files match the shared fixture`() {
        val root = SpecFixtures.json("import-sniffing.json")
        for (element in root.getValue("fileCases").jsonArray) {
            val case = element.jsonObject
            val path = case.string("path")
            assertTrue("missing fixture file $path", SpecFixtures.file(path).isFile)
            assertEquals(path, case.stringOrNull("format"), BookFile.detect(SpecFixtures.file(path)))
        }
    }
}
