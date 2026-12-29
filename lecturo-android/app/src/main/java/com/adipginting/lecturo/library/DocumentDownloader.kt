package com.adipginting.lecturo.library

import android.content.Context
import com.adipginting.lecturo.domain.library.Document
import com.adipginting.lecturo.domain.library.DocumentFormat
import com.adipginting.lecturo.domain.library.Documents
import com.adipginting.lecturo.domain.library.Provenance
import com.adipginting.lecturo.domain.shared.DocumentId
import com.adipginting.lecturo.domain.shared.uuidV7
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Downloads a document from a web URL into app-private storage and registers
 * it in the library — the app owns its library, same as SAF import.
 */
class DocumentDownloader(
    private val context: Context,
    private val repo: Documents,
) {
    private val fetch = BookFetch()

    suspend fun download(
        url: String,
        headers: Map<String, String> = emptyMap(),
        title: String? = null,
        source: String? = null,
        remoteId: String? = null,
        onProgress: ((Float?) -> Unit)? = null,
    ): Document = withContext(Dispatchers.IO) {
        fetch.fetch(url, headers).use { book ->
            currentCoroutineContext().ensureActive()
            val id = uuidV7()
            val fileName = "$id.${book.format}"
            val dir = File(context.filesDir, "documents").apply { mkdirs() }
            val target = File(dir, fileName)
            val total = book.body.contentLength().takeIf { it > 0 }
            try {
                var copied = 0L
                var lastPercent = -1
                val buffer = ByteArray(64 * 1024)
                book.body.byteStream().use { input ->
                    target.outputStream().use { output ->
                        while (true) {
                            currentCoroutineContext().ensureActive()
                            val read = input.read(buffer)
                            if (read < 0) break
                            output.write(buffer, 0, read)
                            copied += read
                            if (total != null) {
                                val percent = ((copied * 100) / total).toInt().coerceIn(0, 100)
                                if (percent != lastPercent && percent % 2 == 0) {
                                    lastPercent = percent
                                    onProgress?.invoke(percent / 100f)
                                }
                            }
                        }
                    }
                }
                onProgress?.invoke(1f)
            } catch (failure: Throwable) {
                target.delete()
                throw failure
            }
            val provenance = if (!source.isNullOrBlank() && !remoteId.isNullOrBlank()) {
                Provenance(source, remoteId)
            } else {
                null
            }
            val doc = Document(
                id = DocumentId(id),
                title = title ?: titleFor(book.url),
                fileName = fileName,
                format = DocumentFormat.of(book.format),
                provenance = provenance,
                remoteUrl = url,
            )
            repo.add(doc)
            doc
        }
    }

    companion object {
        internal fun titleFor(url: String): String =
            url.substringBefore('?').substringAfterLast('/')
                .substringBeforeLast('.')
                .ifBlank { "download" }
    }
}
