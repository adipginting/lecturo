package com.adipginting.lecturo.library

import android.app.Application
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.domain.library.Document
import com.adipginting.lecturo.domain.library.Documents
import com.adipginting.lecturo.domain.library.Provenance
import com.adipginting.lecturo.domain.library.downloadsByRemoteItem
import com.adipginting.lecturo.sync.CalibreSource
import com.adipginting.lecturo.sync.RemoteItem
import com.adipginting.lecturo.sync.SyncSettings
import com.adipginting.lecturo.sync.ZoteroSource
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassDeskTextButton
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassLoadingIndicator
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.Library
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.UserError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.io.File

/** UI state of one remote-library tab. */
data class RemoteTabState(
    val loading: Boolean = false,
    val loaded: Boolean = false,
    val error: UserError? = null,
    val items: List<RemoteItem> = emptyList(),
    val canGoUp: Boolean = false,
)

/**
 * One remote item's download: present while in flight (progress may be null
 * when the server sends no length) or failed (error holds the retryable copy).
 */
data class RemoteDownloadState(
    val progress: Float? = null,
    val error: UserError? = null,
)

class SyncViewModel(app: Application) : AndroidViewModel(app) {
    private val settings = SyncSettings(app)
    private val store: Documents = AppContainer.documents(app)
    private val downloader = DocumentDownloader(app, store)

    /** The local document each downloaded remote item opens, newest first. */
    val downloaded = store.observeAll()
        .map { downloadsByRemoteItem(it) }
        .stateIn(viewModelScope, SharingStarted.Eagerly, emptyMap())

    val calibreUrl = settings.calibreUrl
        .stateIn(viewModelScope, SharingStarted.Eagerly, "")
    val zoteroUserId = settings.zoteroUserId
        .stateIn(viewModelScope, SharingStarted.Eagerly, "")
    val zoteroApiKey = settings.zoteroApiKey
        .stateIn(viewModelScope, SharingStarted.Eagerly, "")
    val zoteroApiBase = settings.zoteroApiBase
        .stateIn(viewModelScope, SharingStarted.Eagerly, "")

    var calibre by mutableStateOf(RemoteTabState())
        private set
    var zotero by mutableStateOf(RemoteTabState())
        private set

    /** Per-item download state, keyed by the remote item's provenance. */
    var downloadStates by mutableStateOf<Map<Provenance, RemoteDownloadState>>(emptyMap())
        private set
    private val downloadJobs = mutableMapOf<Provenance, Job>()

    /** OPDS browse stack: URLs visited from the root feed. */
    private val calibreStack = ArrayDeque<String>()

    private fun calibreSource() = CalibreSource(calibreUrl.value)

    private fun zoteroSource() = ZoteroSource(
        userId = zoteroUserId.value,
        apiKey = zoteroApiKey.value,
        apiBase = zoteroApiBase.value.ifBlank { "https://api.zotero.org" },
    )

    private fun keyOf(item: RemoteItem) = Provenance(item.source, item.id)

    fun refreshCalibre() = browseCalibre(calibreStack.lastOrNull())

    fun searchCalibre(query: String) = browseCalibre(null, query)

    fun openCalibre(item: RemoteItem, onOpenDocument: (String) -> Unit) {
        val children = item.childrenUrl
        if (children != null) {
            browseCalibre(children)
        } else {
            open(item, onOpenDocument)
        }
    }

    fun calibreUp() {
        if (calibreStack.isNotEmpty()) calibreStack.removeLast()
        browseCalibre(calibreStack.lastOrNull())
    }

    fun dismissCalibreError() {
        calibre = calibre.copy(error = null)
    }

    fun dismissZoteroError() {
        zotero = zotero.copy(error = null)
    }

    private fun browseCalibre(url: String?, query: String? = null) {
        val source = calibreSource()
        if (!source.isConfigured) return
        viewModelScope.launch {
            calibre = calibre.copy(loading = true, error = null)
            calibre = try {
                val items = if (query != null) source.search(query) else source.browse(url)
                if (query == null) {
                    if (url != null && calibreStack.lastOrNull() != url) calibreStack.addLast(url)
                }
                RemoteTabState(loaded = true, items = items, canGoUp = calibreStack.isNotEmpty())
            } catch (e: Exception) {
                calibre.copy(
                    loading = false,
                    loaded = true,
                    error = librarySyncFailure(e, "Calibre"),
                )
            }
        }
    }

    fun refreshZotero(query: String? = null) {
        val source = zoteroSource()
        if (!source.isConfigured) return
        viewModelScope.launch {
            zotero = zotero.copy(loading = true, error = null)
            zotero = try {
                val items = if (query != null) source.search(query) else source.browse()
                RemoteTabState(loaded = true, items = items)
            } catch (e: Exception) {
                zotero.copy(
                    loading = false,
                    loaded = true,
                    error = librarySyncFailure(e, "Zotero"),
                )
            }
        }
    }

    /**
     * Opens the local copy when there is one and its file is still there.
     * Otherwise the item is fetched once — a second tap while the first fetch
     * is in flight is ignored, each row has its own progress and cancel, and a
     * failed fetch leaves a retryable error on that row only. A row whose file
     * has gone is removed first, so a re-download replaces it rather than
     * doubling it.
     */
    fun open(item: RemoteItem, onOpenDocument: (String) -> Unit) {
        val key = keyOf(item)
        val local = downloaded.value[key]
        val file = local?.let {
            File(File(getApplication<Application>().filesDir, "documents"), it.fileName)
        }
        if (local != null && file?.exists() == true) {
            onOpenDocument(local.id.value)
            return
        }
        if (downloadJobs[key]?.isActive == true) return
        val url = item.downloadUrl
        if (url == null) {
            downloadStates = downloadStates + (key to RemoteDownloadState(
                error = missingRemoteFileFailure(item.source),
            ))
            return
        }
        downloadStates = downloadStates + (key to RemoteDownloadState())
        val job = viewModelScope.launch(start = CoroutineStart.LAZY) {
            try {
                if (local != null) store.remove(listOf(local.id))
                val id = downloader.download(
                    url = url,
                    headers = item.headers,
                    title = item.title,
                    source = item.source,
                    remoteId = item.id,
                    onProgress = { progress ->
                        viewModelScope.launch {
                            if (downloadJobs[key]?.isActive == true) {
                                downloadStates = downloadStates + (key to RemoteDownloadState(progress = progress))
                            }
                        }
                    },
                ).id.value
                downloadJobs.remove(key)
                downloadStates = downloadStates - key
                onOpenDocument(id)
            } catch (cancelled: CancellationException) {
                downloadJobs.remove(key)
                downloadStates = downloadStates - key
                throw cancelled
            } catch (e: Exception) {
                downloadJobs.remove(key)
                downloadStates = downloadStates + (key to RemoteDownloadState(
                    error = libraryDownloadFailure(e, url),
                ))
            }
        }
        downloadJobs[key] = job
        job.start()
    }

    fun cancelDownload(item: RemoteItem) {
        val key = keyOf(item)
        downloadJobs.remove(key)?.cancel()
        downloadStates = downloadStates - key
    }

    fun dismissDownloadError(item: RemoteItem) {
        val key = keyOf(item)
        if (downloadStates[key]?.error != null) {
            downloadStates = downloadStates - key
        }
    }
}

/** One remote library tab: config prompt, search + refresh row, item list. */
@Composable
fun RemoteTab(
    sourceName: String,
    configured: Boolean,
    state: RemoteTabState,
    downloaded: Map<Provenance, Document>,
    onRefresh: (query: String?) -> Unit,
    onOpen: (RemoteItem) -> Unit,
    onUp: (() -> Unit)?,
    onConfigure: () -> Unit,
    downloadStates: Map<Provenance, RemoteDownloadState> = emptyMap(),
    onCancelDownload: (RemoteItem) -> Unit = {},
    onDismissDownloadError: (RemoteItem) -> Unit = {},
    onDismissSyncError: () -> Unit = {},
    topInset: Dp = 0.dp,
    contentPadding: PaddingValues = PaddingValues(16.dp),
) {
    var query by remember { mutableStateOf("") }
    val palette = LocalGlassColors.current
    val retry: () -> Unit = { onRefresh(query.ifBlank { null }) }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = 8.dp, top = topInset, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (state.canGoUp && onUp != null) {
                IconButton(onClick = onUp) {
                    Icon(
                        Icons.AutoMirrored.Filled.ArrowBack,
                        contentDescription = "Up one catalog",
                        tint = palette.onDesk,
                    )
                }
            }
            GlassTextField(
                value = query,
                onValueChange = { query = it },
                label = "Search $sourceName",
                singleLine = true,
                modifier = Modifier.weight(1f).padding(vertical = 8.dp),
            )
            GlassDeskTextButton(
                onClick = retry,
                enabled = !state.loading,
            ) {
                Text(
                    when {
                        state.loading -> "Loading…"
                        query.isBlank() -> "Sync"
                        else -> "Search"
                    },
                )
            }
        }
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            val problem = state.error
            when {
                !configured -> GlassEmptyState(
                    icon = Icons.Filled.Library,
                    title = "$sourceName isn't configured yet",
                    message = "Add its server details in Settings to browse this library.",
                    action = { TextButton(onClick = onConfigure) { Text("Configure") } },
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth(),
                )

                state.loading && state.items.isEmpty() -> GlassLoadingIndicator(
                    label = "Loading $sourceName",
                    modifier = Modifier.align(Alignment.Center),
                )

                state.items.isNotEmpty() -> LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    contentPadding = contentPadding,
                ) {
                    items(state.items, key = { it.id + (it.childrenUrl ?: it.downloadUrl ?: "") }) { item ->
                        RemoteItemRow(
                            item = item,
                            downloaded = downloaded.containsKey(Provenance(item.source, item.id)),
                            download = downloadStates[Provenance(item.source, item.id)],
                            onClick = { onOpen(item) },
                            onCancel = { onCancelDownload(item) },
                            onDismissError = { onDismissDownloadError(item) },
                        )
                    }
                }

                problem != null -> GlassEmptyState(
                    icon = Icons.Filled.Library,
                    title = problem.title,
                    message = problem.message,
                    action = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (problem.retryable) {
                                TextButton(onClick = retry) { Text("Retry") }
                            }
                            if (problem.needsSetup) {
                                TextButton(onClick = onConfigure) { Text("Open settings") }
                            }
                        }
                    },
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth(),
                )

                else -> GlassEmptyState(
                    icon = Icons.Filled.Library,
                    title = "No items in this library yet",
                    message = "Tap Sync to fetch the catalog.",
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth(),
                )
            }
            if (problem != null && state.items.isNotEmpty()) {
                GlassNotice(
                    title = problem.title,
                    text = problem.message,
                    details = problem.details,
                    isError = true,
                    onDismiss = onDismissSyncError,
                    actionLabel = when {
                        problem.needsSetup -> "Open settings"
                        problem.retryable -> "Retry"
                        else -> null
                    },
                    onAction = when {
                        problem.needsSetup -> onConfigure
                        problem.retryable -> retry
                        else -> null
                    },
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 16.dp)
                        .padding(bottom = 16.dp),
                )
            }
        }
    }
}

@Composable
private fun RemoteItemRow(
    item: RemoteItem,
    downloaded: Boolean,
    download: RemoteDownloadState?,
    onClick: () -> Unit,
    onCancel: () -> Unit,
    onDismissError: () -> Unit,
) {
    val pending = download != null && download.error == null
    val problem = download?.error
    val progress = download?.progress
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        onClick = if (pending) null else onClick,
        contentPadding = PaddingValues(16.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CoverThumb(
                bitmap = remoteCoverBitmap(item.coverUrl),
                title = item.title,
                modifier = Modifier.padding(end = 14.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(item.title, style = MaterialTheme.typography.titleMedium)
                Text(
                    text = listOfNotNull(
                        item.author,
                        item.format?.uppercase(),
                        if (item.childrenUrl != null) "Catalog" else null,
                        if (pending) {
                            "Downloading" + (progress?.let { " ${(it * 100).toInt()}%" } ?: "…")
                        } else if (downloaded) {
                            "Downloaded"
                        } else null,
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (pending) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    val spinnerModifier = Modifier
                        .size(24.dp)
                        .semantics {
                            contentDescription = "Downloading ${item.title}"
                            liveRegion = LiveRegionMode.Polite
                        }
                    if (progress != null) {
                        CircularProgressIndicator(
                            progress = { progress.coerceIn(0f, 1f) },
                            modifier = spinnerModifier,
                            color = palette.inkAccent,
                            trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                            strokeWidth = 3.dp,
                        )
                    } else {
                        CircularProgressIndicator(
                            modifier = spinnerModifier,
                            color = palette.inkAccent,
                            trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                            strokeWidth = 3.dp,
                        )
                    }
                    TextButton(onClick = onCancel) { Text("Cancel") }
                }
            } else {
                Icon(
                    imageVector = when {
                        item.childrenUrl != null -> Icons.AutoMirrored.Filled.KeyboardArrowRight
                        downloaded -> Icons.Default.Check
                        else -> Icons.Default.KeyboardArrowDown
                    },
                    contentDescription = when {
                        item.childrenUrl != null -> "Open catalog"
                        downloaded -> "Downloaded"
                        else -> "Download"
                    },
                    tint = if (downloaded) MaterialTheme.colorScheme.primary else LocalContentColor.current,
                )
            }
        }
        if (pending) {
            val barModifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp)
                .semantics {
                    contentDescription = "Downloading ${item.title}" +
                        (progress?.let { " ${(it * 100).toInt()}%" } ?: "")
                    liveRegion = LiveRegionMode.Polite
                }
            if (progress != null) {
                LinearProgressIndicator(
                    progress = { progress.coerceIn(0f, 1f) },
                    modifier = barModifier,
                    color = palette.inkAccent,
                    trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                )
            } else {
                LinearProgressIndicator(
                    modifier = barModifier,
                    color = palette.inkAccent,
                    trackColor = palette.parchmentBorder.copy(alpha = 0.25f),
                )
            }
        }
        problem?.let {
            GlassNotice(
                title = it.title,
                text = it.message,
                details = it.details,
                isError = true,
                onDismiss = onDismissError,
                actionLabel = if (it.retryable) "Retry" else null,
                onAction = if (it.retryable) onClick else null,
                modifier = Modifier.padding(top = 10.dp),
            )
        }
    }
}
