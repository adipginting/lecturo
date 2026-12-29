package com.adipginting.lecturo.library

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import com.adipginting.lecturo.domain.library.Document
import com.adipginting.lecturo.domain.library.DocumentFormat
import com.adipginting.lecturo.domain.library.Documents
import com.adipginting.lecturo.domain.shared.DocumentId
import com.adipginting.lecturo.domain.shared.uuidV7
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Copies a document from a content URI into app-private storage and
 * registers it in the library. Import = copy: the app owns its library.
 *
 * The name a file arrives under decides nothing: files are read for their
 * signature first, so a web page saved under an EPUB name is turned away here
 * rather than left in the library to fail when it is opened.
 */
class DocumentImporter(
    private val context: Context,
    private val repo: Documents,
) {
    suspend fun import(uri: Uri, onProgress: ((Float?) -> Unit)? = null): Document = withContext(Dispatchers.IO) {
        val displayName = queryDisplayName(uri) ?: "document"
        val total = querySize(uri)?.takeIf { it > 0 }
        val stream = context.contentResolver.openInputStream(uri)?.buffered()
            ?: throw IllegalArgumentException("Cannot open $displayName")
        val id = uuidV7()
        val dir = File(context.filesDir, "documents").apply { mkdirs() }

        val document = stream.use { input ->
            val header = BookFile.readHeader(input)
            val temp = File(dir, "$id.tmp")
            try {
                var copied = 0L
                var lastPercent = -1
                val buffer = ByteArray(64 * 1024)
                temp.outputStream().use { output ->
                    output.write(header)
                    uploaded@ while (true) {
                        currentCoroutineContext().ensureActive()
                        val read = input.read(buffer)
                        if (read < 0) break@uploaded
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
                onProgress?.invoke(1f)
                val format = BookFile.detect(temp)
                    ?: throw IllegalArgumentException(BookFile.describe(header, displayName))
                val fileName = "$id.$format"
                val target = File(dir, fileName)
                if (!temp.renameTo(target)) {
                    temp.copyTo(target, overwrite = true)
                    temp.delete()
                }
                Document(
                    id = DocumentId(id),
                    title = displayName.substringBeforeLast('.'),
                    fileName = fileName,
                    format = DocumentFormat.of(format),
                )
            } catch (failure: Exception) {
                temp.delete()
                throw failure
            }
        }
        repo.add(document)
        document
    }

    private fun queryDisplayName(uri: Uri): String? =
        context.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0 && cursor.moveToFirst()) cursor.getString(idx) else null
        }

    private fun querySize(uri: Uri): Long? =
        context.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
            if (idx >= 0 && cursor.moveToFirst() && !cursor.isNull(idx)) cursor.getLong(idx) else null
        }
}
