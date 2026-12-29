package com.adipginting.lecturo.library

import android.app.Application
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.chat.ChatSettings
import com.adipginting.lecturo.chat.ProviderNotReadyNotice
import com.adipginting.lecturo.chat.ProviderReadiness
import com.adipginting.lecturo.chat.ProviderReadyRow
import com.adipginting.lecturo.domain.library.Document
import com.adipginting.lecturo.domain.library.DocumentFormat
import com.adipginting.lecturo.domain.library.Documents
import com.adipginting.lecturo.ui.theme.BrandMark
import com.adipginting.lecturo.ui.theme.Chats
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.Download
import com.adipginting.lecturo.ui.theme.GlassAlertDialog
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassFab
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassScaffold
import com.adipginting.lecturo.ui.theme.GlassSegmentedTabs
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.GlassTooltipButton
import com.adipginting.lecturo.ui.theme.Library
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.UserError
import com.adipginting.lecturo.ui.theme.liveStatus
import dev.chrisbanes.haze.rememberHazeState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class LibraryViewModel(app: Application) : AndroidViewModel(app) {
    private val store: Documents = AppContainer.documents(app)
    private val importer = DocumentImporter(app, store)
    private val downloader = DocumentDownloader(app, store)
    private val chatSettings = ChatSettings(app)

    val docs: StateFlow<List<Document>> = store.observeAll()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** The selected default provider's readiness, live across Settings changes. */
    @OptIn(ExperimentalCoroutinesApi::class)
    val selectedReadiness: StateFlow<ProviderReadiness?> = chatSettings.selectedProvider
        .flatMapLatest { chatSettings.readinessFlow(it) }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    /** Whether keyless Lecturo Cloud is already reachable (relay address saved). */
    val cloudReadiness: StateFlow<ProviderReadiness?> = chatSettings.readinessFlow(ChatSettings.LECTURO)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    /** Label and progress of the import/download currently running, if any. */
    data class Operation(val label: String, val progress: Float? = null)

    private enum class Kind { Import, Download }

    var activeOperation by mutableStateOf<Operation?>(null)
        private set
    var error by mutableStateOf<UserError?>(null)
        private set

    private var operationJob: Job? = null
    private var retryAction: (() -> Unit)? = null
    val canRetry: Boolean get() = retryAction != null

    fun import(uri: Uri, onDone: (String) -> Unit) {
        retryAction = { import(uri, onDone) }
        run("Importing document…", Kind.Import, onDone, failure = { libraryImportFailure(it) }) { progress ->
            importer.import(uri, onProgress = progress).id.value
        }
    }

    fun download(rawUrl: String, onDone: (String) -> Unit) {
        val url = normalizeDownloadUrl(rawUrl)
        if (url == null) {
            retryAction = null
            error = UserError(
                title = "That link can't be used",
                message = downloadUrlProblem(rawUrl) ?: "Paste the full link to a PDF or EPUB.",
                retryable = false,
            )
            return
        }
        retryAction = { download(url, onDone) }
        run("Downloading document…", Kind.Download, onDone, failure = { libraryDownloadFailure(it, url) }) { progress ->
            downloader.download(url, onProgress = progress).id.value
        }
    }

    private fun run(
        label: String,
        kind: Kind,
        onDone: (String) -> Unit,
        failure: (Exception) -> UserError,
        block: suspend ((Float?) -> Unit) -> String,
    ) {
        if (operationJob?.isActive == true) return
        error = null
        activeOperation = Operation(label)
        operationJob = viewModelScope.launch {
            try {
                val id = block { progress ->
                    viewModelScope.launch {
                        if (activeOperation != null) {
                            activeOperation = activeOperation?.copy(progress = progress)
                        }
                    }
                }
                activeOperation = null
                operationJob = null
                onDone(id)
            } catch (cancelled: CancellationException) {
                activeOperation = null
                operationJob = null
                throw cancelled
            } catch (e: Exception) {
                activeOperation = null
                operationJob = null
                error = failure(e)
            }
        }
    }

    fun cancelOperation() {
        operationJob?.cancel()
        operationJob = null
        activeOperation = null
    }

    fun retry() {
        val retry = retryAction ?: return
        error = null
        retry()
    }

    fun dismissError() {
        error = null
    }

    fun remove(docs: List<Document>) {
        viewModelScope.launch { store.remove(docs.map { it.id }) }
    }

    /** Makes keyless Lecturo Cloud the default for new conversations. */
    fun useCloud() {
        viewModelScope.launch { chatSettings.saveSelected(ChatSettings.LECTURO) }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(
    onOpenDocument: (String) -> Unit,
    onOpenChats: () -> Unit = {},
    onOpenSettings: () -> Unit = {},
    onConfigureModel: (String) -> Unit = { onOpenSettings() },
    sharedUrl: String? = null,
    onSharedUrlConsumed: () -> Unit = {},
    vm: LibraryViewModel = viewModel(),
    syncVm: SyncViewModel = viewModel(),
) {
    var selectedTab by rememberSaveable { mutableStateOf(0) }
    var showDownloadDialog by remember { mutableStateOf(false) }
    var selected by remember { mutableStateOf(setOf<String>()) }
    var pendingDelete by remember { mutableStateOf<List<Document>?>(null) }
    val docs by vm.docs.collectAsState()
    val selectedReadiness by vm.selectedReadiness.collectAsState()
    val cloudReadiness by vm.cloudReadiness.collectAsState()
    val activeOperation = vm.activeOperation
    val palette = LocalGlassColors.current
    val hazeState = rememberHazeState()

    // A shared link goes straight into the download flow, now validated and
    // reported in the list's progress/error strip instead of a blank screen.
    LaunchedEffect(sharedUrl) {
        if (sharedUrl != null) {
            onSharedUrlConsumed()
            vm.download(sharedUrl, onDone = onOpenDocument)
        }
    }

    val picker = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.OpenDocument(),
    ) { uri: Uri? ->
        if (uri != null) vm.import(uri, onDone = onOpenDocument)
    }

    // Back steps out of multi-select first, then out of a Calibre sub-catalog,
    // before it ever leaves the library.
    BackHandler(enabled = selected.isNotEmpty()) { selected = emptySet() }
    BackHandler(enabled = selectedTab == 1 && syncVm.calibre.canGoUp) { syncVm.calibreUp() }

    GlassScaffold(
        hazeState = hazeState,
        topBar = {
            Column {
                if (selected.isNotEmpty()) {
                    GlassTopAppBar(
                        title = {
                            ChromeTitle(
                                "${selected.size} selected",
                                modifier = Modifier.liveStatus(),
                            )
                        },
                        navigationIcon = {
                            GlassTooltipButton(
                                tooltip = "Clear selection",
                                onClick = { selected = emptySet() },
                            ) {
                                Icon(Icons.Default.Close, contentDescription = "Clear selection")
                            }
                        },
                        actions = {
                            GlassTooltipButton(
                                tooltip = "Delete selected",
                                onClick = {
                                    pendingDelete = docs.filter { it.id.value in selected }
                                },
                            ) {
                                Icon(Icons.Default.Delete, contentDescription = "Delete selected")
                            }
                        },
                    )
                } else {
                    GlassTopAppBar(
                        title = { ChromeTitle("Lecturo") },
                        navigationIcon = { BrandMark(modifier = Modifier.padding(start = 2.dp)) },
                        actions = {
                            if (selectedTab == 0) {
                                GlassTooltipButton(
                                    tooltip = "Download from URL",
                                    onClick = { showDownloadDialog = true },
                                    enabled = activeOperation == null,
                                ) {
                                    Icon(
                                        Icons.Default.Download,
                                        contentDescription = "Download from URL",
                                    )
                                }
                            }
                            GlassTooltipButton(
                                tooltip = "Conversations and drafts",
                                onClick = onOpenChats,
                            ) {
                                Icon(
                                    Icons.Default.Chats,
                                    contentDescription = "Conversations and drafts",
                                )
                            }
                            GlassTooltipButton(tooltip = "Settings", onClick = onOpenSettings) {
                                Icon(Icons.Default.Settings, contentDescription = "Settings")
                            }
                        },
                    )
                }
                GlassSegmentedTabs(
                    tabs = listOf("Local", "Calibre", "Zotero"),
                    selectedIndex = selectedTab,
                    onSelect = {
                        selectedTab = it
                        selected = emptySet()
                    },
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
                )
            }
        },
        floatingActionButton = {
            if (selectedTab == 0 && activeOperation == null) {
                GlassFab(
                    onClick = {
                        picker.launch(arrayOf("application/pdf", "application/epub+zip"))
                    },
                ) {
                    Icon(
                        Icons.Default.Add,
                        contentDescription = "Import document",
                        tint = palette.onWax,
                    )
                }
            }
        },
    ) { padding ->
        val topInset = padding.calculateTopPadding()
        val bottomInset = padding.calculateBottomPadding()
        when (selectedTab) {
            0 -> Column(
                modifier = Modifier.fillMaxSize().padding(top = topInset),
            ) {
                selectedReadiness?.let { readiness ->
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 16.dp, end = 16.dp, top = 8.dp),
                    ) {
                        if (readiness.ready) {
                            ProviderReadyRow(
                                readiness = readiness,
                                onConfigure = onConfigureModel,
                            )
                        } else {
                            ProviderNotReadyNotice(
                                readiness = readiness,
                                cloudReady = cloudReadiness?.ready == true,
                                onConfigure = onConfigureModel,
                                onUseCloud = { vm.useCloud() },
                            )
                        }
                    }
                }
                LocalTab(
                    vm = vm,
                    onOpenDocument = onOpenDocument,
                    selected = selected,
                    onToggleSelect = { id ->
                        selected = if (id in selected) selected - id else selected + id
                    },
                    onDelete = { doc -> pendingDelete = listOf(doc) },
                    contentPadding = PaddingValues(
                        start = 16.dp,
                        top = 8.dp,
                        end = 16.dp,
                        bottom = bottomInset + 88.dp,
                    ),
                )
            }

            1 -> {
                val calibreUrl by syncVm.calibreUrl.collectAsState()
                val downloaded by syncVm.downloaded.collectAsState()
                RemoteTab(
                    sourceName = "Calibre",
                    configured = calibreUrl.isNotBlank(),
                    state = syncVm.calibre,
                    downloaded = downloaded,
                    downloadStates = syncVm.downloadStates,
                    onRefresh = { query ->
                        if (query == null) syncVm.refreshCalibre()
                        else syncVm.searchCalibre(query)
                    },
                    onOpen = { item -> syncVm.openCalibre(item, onOpenDocument) },
                    onUp = { syncVm.calibreUp() },
                    onConfigure = onOpenSettings,
                    onCancelDownload = syncVm::cancelDownload,
                    onDismissDownloadError = syncVm::dismissDownloadError,
                    onDismissSyncError = syncVm::dismissCalibreError,
                    topInset = topInset + 8.dp,
                    contentPadding = PaddingValues(
                        start = 16.dp,
                        top = 8.dp,
                        end = 16.dp,
                        bottom = bottomInset + 24.dp,
                    ),
                )
            }

            else -> {
                val userId by syncVm.zoteroUserId.collectAsState()
                val apiKey by syncVm.zoteroApiKey.collectAsState()
                val downloaded by syncVm.downloaded.collectAsState()
                RemoteTab(
                    sourceName = "Zotero",
                    configured = userId.isNotBlank() && apiKey.isNotBlank(),
                    state = syncVm.zotero,
                    downloaded = downloaded,
                    downloadStates = syncVm.downloadStates,
                    onRefresh = { query -> syncVm.refreshZotero(query) },
                    onOpen = { item -> syncVm.open(item, onOpenDocument) },
                    onUp = null,
                    onConfigure = onOpenSettings,
                    onCancelDownload = syncVm::cancelDownload,
                    onDismissDownloadError = syncVm::dismissDownloadError,
                    onDismissSyncError = syncVm::dismissZoteroError,
                    topInset = topInset + 8.dp,
                    contentPadding = PaddingValues(
                        start = 16.dp,
                        top = 8.dp,
                        end = 16.dp,
                        bottom = bottomInset + 24.dp,
                    ),
                )
            }
        }
    }

    if (showDownloadDialog) {
        DownloadDialog(
            onDismiss = { showDownloadDialog = false },
            onDownload = { url ->
                showDownloadDialog = false
                vm.download(url, onDone = onOpenDocument)
            },
        )
    }

    pendingDelete?.let { targets ->
        GlassAlertDialog(
            onDismissRequest = { pendingDelete = null },
            title = {
                Text(
                    text = if (targets.size == 1) "Delete \"${targets.first().title}\"?"
                    else "Delete ${targets.size} documents?",
                    style = MaterialTheme.typography.titleLarge,
                )
            },
            text = {
                Text(
                    "This removes the local copy from this device. Calibre/Zotero libraries are not affected.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        vm.remove(targets)
                        pendingDelete = null
                        selected = emptySet()
                    },
                ) { Text("Delete") }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) { Text("Cancel") }
            },
        )
    }
}

@Composable
private fun LocalTab(
    vm: LibraryViewModel,
    onOpenDocument: (String) -> Unit,
    selected: Set<String>,
    onToggleSelect: (String) -> Unit,
    onDelete: (Document) -> Unit,
    contentPadding: PaddingValues,
) {
    val docs by vm.docs.collectAsState()
    val active = vm.activeOperation
    val error = vm.error
    Column(modifier = Modifier.fillMaxSize()) {
        active?.let { operation ->
            LibraryProgressCard(
                label = operation.label + (operation.progress?.let { " ${(it * 100).toInt()}%" } ?: ""),
                progress = operation.progress,
                onCancel = vm::cancelOperation,
                modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 4.dp),
            )
        }
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            if (docs.isEmpty()) {
                GlassEmptyState(
                    icon = Icons.Filled.Library,
                    title = "Your library is empty",
                    message = "Import a PDF or EPUB with +, or download one from a link.",
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth(),
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    contentPadding = contentPadding,
                ) {
                    items(docs, key = { it.id.value }) { doc ->
                        DocumentRow(
                            doc = doc,
                            isSelected = doc.id.value in selected,
                            selectionMode = selected.isNotEmpty(),
                            onClick = {
                                if (selected.isEmpty()) {
                                    onOpenDocument(doc.id.value)
                                } else {
                                    onToggleSelect(doc.id.value)
                                }
                            },
                            onLongClick = { onToggleSelect(doc.id.value) },
                            onDelete = { onDelete(doc) },
                        )
                    }
                }
            }
            error?.let { problem ->
                GlassNotice(
                    title = problem.title,
                    text = problem.message,
                    details = problem.details,
                    isError = true,
                    onDismiss = vm::dismissError,
                    actionLabel = if (problem.retryable && vm.canRetry) "Retry" else null,
                    onAction = if (problem.retryable && vm.canRetry) vm::retry else null,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 16.dp)
                        .padding(bottom = contentPadding.calculateBottomPadding()),
                )
            }
        }
    }
}

@Composable
private fun DocumentRow(
    doc: Document,
    isSelected: Boolean,
    selectionMode: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    onDelete: () -> Unit,
) {
    val palette = LocalGlassColors.current
    val state = if (selectionMode) {
        Modifier.semantics {
            selected = isSelected
            stateDescription = if (isSelected) "Selected" else "Not selected"
        }
    } else {
        Modifier
    }
    GlassCard(
        modifier = Modifier.fillMaxWidth().then(state),
        tier = GlassTier.Solid,
        shape = com.adipginting.lecturo.ui.theme.GlassShapes.card,
        selected = isSelected,
        onClick = onClick,
        onLongClick = onLongClick,
        contentPadding = PaddingValues(16.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CoverThumb(
                bitmap = localCoverBitmap(doc),
                title = doc.title,
                modifier = Modifier.padding(end = 14.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(doc.title, style = MaterialTheme.typography.titleMedium)
                Text(
                    text = listOfNotNull(
                        doc.format.key.uppercase(),
                        doc.lastLocator?.stored?.let { raw ->
                            when {
                                doc.format == DocumentFormat.Pdf -> "page $raw"
                                // EPUB locators are Readium JSON; show the chapter.
                                raw.startsWith("{") -> runCatching {
                                    org.json.JSONObject(raw).optString("title")
                                }.getOrNull()?.takeIf { it.isNotBlank() }
                                else -> raw
                            }
                        },
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (isSelected) {
                Icon(
                    Icons.Default.Check,
                    contentDescription = "Selected",
                    tint = MaterialTheme.colorScheme.primary,
                )
            } else if (!selectionMode) {
                androidx.compose.material3.IconButton(onClick = onDelete) {
                    Icon(
                        Icons.Default.Delete,
                        contentDescription = "Delete ${doc.title}",
                        tint = palette.inkMuted,
                    )
                }
            }
        }
    }
}

@Composable
private fun DownloadDialog(onDismiss: () -> Unit, onDownload: (String) -> Unit) {
    var url by remember { mutableStateOf("") }
    val problem = downloadUrlProblem(url)
    val normalized = normalizeDownloadUrl(url)
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text("Download document", style = MaterialTheme.typography.titleLarge)
        },
        text = {
            Column {
                GlassTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = "PDF or EPUB link",
                    placeholder = "https://example.org/document.pdf",
                    singleLine = true,
                    keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                        keyboardType = KeyboardType.Uri,
                        imeAction = ImeAction.Go,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (url.isNotBlank() && problem != null) {
                    Text(
                        text = problem,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                        modifier = Modifier.padding(top = 6.dp),
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { normalized?.let(onDownload) },
                enabled = normalized != null,
            ) { Text("Download") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        },
    )
}
