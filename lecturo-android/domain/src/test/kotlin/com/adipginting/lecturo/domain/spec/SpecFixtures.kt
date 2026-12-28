package com.adipginting.lecturo.domain.spec

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import java.io.File

/** Loads the shared canonical fixtures from `spec/fixtures` at the repo root. */
internal object SpecFixtures {
    private val root: File = findRoot()

    fun file(path: String): File = File(root, path)

    fun json(path: String): JsonObject =
        Json.parseToJsonElement(file(path).readText()).jsonObject

    private fun findRoot(): File {
        var dir: File? = File(System.getProperty("user.dir") ?: ".").absoluteFile
        while (dir != null) {
            val candidate = File(dir, "spec/fixtures")
            if (candidate.isDirectory) return candidate
            dir = dir.parentFile
        }
        error("spec/fixtures not found above ${System.getProperty("user.dir")}")
    }
}
