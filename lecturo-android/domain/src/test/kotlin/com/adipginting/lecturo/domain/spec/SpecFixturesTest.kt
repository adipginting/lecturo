package com.adipginting.lecturo.domain.spec

import com.adipginting.lecturo.domain.chat.ConversationTitle
import com.adipginting.lecturo.domain.chat.DEFAULT_CONTEXT_BUDGET
import com.adipginting.lecturo.domain.chat.Message
import com.adipginting.lecturo.domain.chat.contextBudget
import com.adipginting.lecturo.domain.chat.modelWindow
import com.adipginting.lecturo.domain.shared.uuidV7
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Pins the Android domain rules to the shared canonical fixtures. */
class SpecFixturesTest {

    private fun JsonObject.string(key: String): String =
        getValue(key).jsonPrimitive.content

    private fun JsonObject.stringOrNull(key: String): String? =
        getValue(key).jsonPrimitive.contentOrNull

    private fun hexToBytes(hex: String): ByteArray =
        hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

    @Test
    fun `context budget matches the shared fixture`() {
        val root = SpecFixtures.json("context-budget.json")
        val rules = root.getValue("rules").jsonObject
        assertEquals(rules.getValue("defaultBudget").jsonPrimitive.int, DEFAULT_CONTEXT_BUDGET)

        for (element in root.getValue("cases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val model = case.string("model")
            val override = case.getValue("override").jsonPrimitive.intOrNull
            val window = case.getValue("window").jsonPrimitive.intOrNull
            val budget = case.getValue("budget").jsonPrimitive.int
            assertEquals("$name window", window, modelWindow(model))
            assertEquals("$name budget", budget, contextBudget(model, override))
        }
    }

    @Test
    fun `conversation title matches the shared fixture`() {
        val root = SpecFixtures.json("conversation-title.json")
        val rules = root.getValue("rules").jsonObject
        assertEquals(rules.string("untitled"), ConversationTitle.UNTITLED)
        assertEquals(
            rules.getValue("maxLength").jsonPrimitive.int,
            ConversationTitle.MAX_LENGTH,
        )

        for (element in root.getValue("cases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val input = case.string("input")
            assertEquals("$name normalize", case.stringOrNull("normalize"), ConversationTitle.normalize(input))
            assertEquals("$name fromMessage", case.stringOrNull("fromMessage"), ConversationTitle.fromMessage(input))
        }
    }

    @Test
    fun `uuidv7 matches the shared fixture`() {
        val root = SpecFixtures.json("uuidv7.json")
        val pattern = Regex(root.string("validPattern"))

        for (element in root.getValue("generatorCases").jsonArray) {
            val case = element.jsonObject
            val name = case.string("name")
            val now = case.getValue("unixMillis").jsonPrimitive.long
            val random = hexToBytes(case.string("random10Hex"))
            val expected = case.string("expected")
            val actual = uuidV7(now = now, random10 = random)
            assertEquals(name, expected, actual)
            assertTrue("$name format: $actual", pattern.matches(actual))
        }
    }

    @Test
    fun `message roles match the shared fixture`() {
        val root = SpecFixtures.json("message-roles.json")
        val roles = root.getValue("roles").jsonArray.map { it.jsonPrimitive.content }
        assertEquals(roles, Message.Role.entries.map { it.name.lowercase() })

        val summary = root.getValue("compactSummary").jsonObject
        assertEquals("assistant", summary.string("role"))
        val summaryMessage = Message(
            role = Message.Role.Assistant,
            text = "",
            isSummary = summary.getValue("isSummary").jsonPrimitive.boolean,
            superseded = summary.getValue("superseded").jsonPrimitive.boolean,
        )
        assertTrue(summaryMessage.isSummary)
        assertTrue(summaryMessage.isActive)

        val superseded = root.getValue("supersededMessage").jsonObject
        val old = Message(
            role = Message.Role.User,
            text = "",
            superseded = superseded.getValue("superseded").jsonPrimitive.boolean,
        )
        assertFalse(old.isActive)
    }
}
