package com.adipginting.lecturo.chat

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.domain.chat.DEFAULT_CONTEXT_BUDGET
import com.adipginting.lecturo.domain.chat.Conversation
import com.adipginting.lecturo.domain.chat.Conversations
import com.adipginting.lecturo.domain.chat.ConversationTitle
import com.adipginting.lecturo.domain.chat.Excerpt
import com.adipginting.lecturo.domain.chat.Message
import com.adipginting.lecturo.domain.chat.Prompt
import com.adipginting.lecturo.domain.chat.Prompts
import com.adipginting.lecturo.domain.shared.ProviderId
import com.adipginting.lecturo.reader.ReaderViewModel
import com.adipginting.lecturo.util.MarkdownText
import com.adipginting.lecturo.util.RichText
import com.adipginting.lecturo.domain.chat.contextBudget
import com.adipginting.lecturo.domain.chat.systemPrompt
import com.adipginting.lecturo.ui.theme.Chats
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.GlassAlertDialog
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassChip
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassFab
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassParchmentCard
import com.adipginting.lecturo.ui.theme.GlassPrimaryButton
import com.adipginting.lecturo.ui.theme.GlassScaffold
import com.adipginting.lecturo.ui.theme.GlassSegmentedTabs
import com.adipginting.lecturo.ui.theme.GlassSendButton
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.GlassTonalButton
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.GlassTooltipButton
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.LocalGlassOnChrome
import com.adipginting.lecturo.ui.theme.UserError
import com.adipginting.lecturo.ui.theme.glassSurface
import com.adipginting.lecturo.util.contextTokens
import com.adipginting.lecturo.util.excerptMetadata
import com.adipginting.lecturo.util.formatTokenCount
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import java.io.File
import java.text.DateFormat
import java.util.Date

class ConversationListViewModel(app: Application) : AndroidViewModel(app) {
    private val store: Conversations = AppContainer.conversations(app)
    private val promptsStore: Prompts = AppContainer.prompts(app)
    private val settings = ChatSettings(app)

    val conversations: StateFlow<List<Conversation>> = store.observeSent()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** Conversations whose first message has not been sent. */
    val drafts: StateFlow<List<Conversation>> = store.observeDrafts()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    val prompts: StateFlow<List<Prompt>> = promptsStore.observeAll()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())
    val selectedProvider = settings.selectedProvider
        .stateIn(viewModelScope, SharingStarted.Eagerly, ChatSettings.DEFAULT_PROVIDER)

    @OptIn(ExperimentalCoroutinesApi::class)
    val selectedReadiness: StateFlow<ProviderReadiness?> = settings.selectedProvider
        .flatMapLatest { settings.readinessFlow(it) }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    val cloudReadiness: StateFlow<ProviderReadiness?> = settings.readinessFlow(ChatSettings.LECTURO)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    var createError by mutableStateOf<UserError?>(null)
        private set

    fun create(promptId: String?, onCreated: (String) -> Unit) {
        viewModelScope.launch {
            createError = null
            val providerId = selectedProvider.value
            val readiness = providerReadiness(providerId, settings.settingsFor(providerId).first())
            if (!readiness.ready) {
                createError = providerSetupError(readiness)
                return@launch
            }
            onCreated(store.create(ProviderId(providerId), Excerpt(), promptId = promptId))
        }
    }

    /** Makes keyless Lecturo Cloud the provider for the next new conversation. */
    fun useCloud() {
        viewModelScope.launch { settings.saveSelected(ChatSettings.LECTURO) }
    }

    fun delete(id: String) {
        viewModelScope.launch { store.delete(id) }
    }

    fun rename(id: String, title: String) {
        viewModelScope.launch { store.rename(id, title) }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConversationListScreen(
    onBack: () -> Unit,
    onOpenConversation: (String) -> Unit,
    onOpenSettings: (String) -> Unit = {},
    vm: ConversationListViewModel = viewModel(),
) {
    val conversations by vm.conversations.collectAsState()
    val drafts by vm.drafts.collectAsState()
    val providerId by vm.selectedProvider.collectAsState()
    val readiness by vm.selectedReadiness.collectAsState()
    val cloudReady by vm.cloudReadiness.collectAsState()
    var showNewDialog by remember { mutableStateOf(false) }
    var tab by rememberSaveable { mutableStateOf(0) }
    val palette = LocalGlassColors.current

    GlassScaffold(
        topBar = {
            Column {
                GlassTopAppBar(
                    title = { ChromeTitle("Conversations") },
                    navigationIcon = {
                        GlassTooltipButton(tooltip = "Back", onClick = onBack) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                        }
                    },
                )
                GlassSegmentedTabs(
                    tabs = listOf("Drafts", "Conversations"),
                    selectedIndex = tab,
                    onSelect = { tab = it },
                    modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
                )
            }
        },
        floatingActionButton = {
            GlassFab(onClick = { showNewDialog = true }) {
                Icon(
                    Icons.Default.Add,
                    contentDescription = "New conversation",
                    tint = palette.onWax,
                )
            }
        },
    ) { padding ->
        ConversationListBody(
            conversations = if (tab == 0) drafts else conversations,
            emptyTitle = if (tab == 0) "No drafts yet" else "No conversations yet",
            emptyText = if (tab == 0) {
                "Select a passage and ask AI to start one."
            } else {
                "Send a draft to start one."
            },
            onOpenConversation = onOpenConversation,
            onRename = { id, title -> vm.rename(id, title) },
            onDelete = { vm.delete(it) },
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                top = padding.calculateTopPadding() + 8.dp,
                end = 16.dp,
                bottom = padding.calculateBottomPadding() + 88.dp,
            ),
        )
    }

    if (showNewDialog) {
        val prompts by vm.prompts.collectAsState()
        NewConversationDialog(
            providerName = providerDisplayName(providerId),
            readiness = readiness,
            cloudReady = cloudReady?.ready == true,
            prompts = prompts,
            error = vm.createError,
            onDismiss = { showNewDialog = false },
            onConfigure = { configuredId ->
                showNewDialog = false
                onOpenSettings(configuredId)
            },
            onUseCloud = vm::useCloud,
            onCreate = { promptId ->
                vm.create(promptId) { id ->
                    showNewDialog = false
                    onOpenConversation(id)
                }
            },
        )
    }
}

/**
 * The conversations themselves — rows, and the renaming and deleting they offer —
 * with no chrome: the full screen and the reader's panel each frame it, and each
 * decides what to do with a tap.
 */
@Composable
internal fun ConversationListBody(
    conversations: List<Conversation>,
    emptyTitle: String = "Nothing here yet",
    emptyText: String,
    onOpenConversation: (String) -> Unit,
    onRename: (String, String) -> Unit,
    onDelete: (String) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(16.dp),
) {
    var pendingDelete by remember { mutableStateOf<Conversation?>(null) }
    var pendingRename by remember { mutableStateOf<Conversation?>(null) }

    Box(modifier = modifier.fillMaxSize()) {
        if (conversations.isEmpty()) {
            GlassEmptyState(
                icon = Icons.Filled.Chats,
                title = emptyTitle,
                message = emptyText,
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
                items(conversations, key = { it.id }) { conversation ->
                    ConversationRow(
                        conversation = conversation,
                        onClick = { onOpenConversation(conversation.id) },
                        onRename = { pendingRename = conversation },
                        onDelete = { pendingDelete = conversation },
                    )
                }
            }
        }
    }

    pendingRename?.let { conversation ->
        RenameDialog(
            current = conversation.title,
            onDismiss = { pendingRename = null },
            onRename = { title -> onRename(conversation.id, title) },
        )
    }

    pendingDelete?.let { conversation ->
        GlassAlertDialog(
            onDismissRequest = { pendingDelete = null },
            title = {
                Text(
                    "Delete \"${conversation.title}\"?",
                    style = MaterialTheme.typography.titleLarge,
                )
            },
            text = {
                Text(
                    "This deletes the conversation and its whole message history.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onDelete(conversation.id)
                        pendingDelete = null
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
private fun ConversationRow(
    conversation: Conversation,
    onClick: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
) {
    val excerpt = conversation.contextText
    var expanded by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        onClick = onClick,
        contentPadding = PaddingValues(16.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Top,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    conversation.title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (excerpt != null || conversation.contextImagePath != null) {
                    Row(
                        modifier = Modifier.padding(top = 4.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        conversation.contextImagePath?.let { path ->
                            ChatImageView(
                                path = path,
                                maxPx = 128,
                                contentDescription = "Screenshot context",
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(RoundedCornerShape(4.dp)),
                            )
                            Spacer(modifier = Modifier.width(8.dp))
                        }
                        if (excerpt != null) {
                            MarkdownText(
                                markdown = excerpt,
                                style = MaterialTheme.typography.bodyMedium,
                                maxLines = if (expanded) Int.MAX_VALUE else 3,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier
                                    .weight(1f)
                                    .clickable(
                                        role = Role.Button,
                                        onClickLabel = if (expanded) "Show less" else "Show more",
                                    ) { expanded = !expanded }
                                    .semantics {
                                        if (excerpt.length > 120) {
                                            contentDescription = if (expanded) {
                                                "Excerpt shown in full. Tap to collapse."
                                            } else {
                                                "Excerpt preview. Tap to show more."
                                            }
                                        }
                                    },
                            )
                        }
                    }
                    Text(
                        text = excerptMetadata(
                            title = conversation.docTitle,
                            locator = conversation.docLocator,
                            timestamp = conversation.createdAt,
                        ),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
                Text(
                    text = providerDisplayName(conversation.providerId) + " · " +
                        DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT)
                            .format(Date(conversation.updatedAt)),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
            Box {
                IconButton(onClick = { menuOpen = true }) {
                    Icon(
                        Icons.Default.MoreVert,
                        contentDescription = "More conversation actions",
                    )
                }
                DropdownMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false },
                    modifier = Modifier.glassSurface(
                        tier = GlassTier.Overlay,
                        shape = RoundedCornerShape(16.dp),
                        allowBlur = false,
                    ),
                    shape = RoundedCornerShape(16.dp),
                    containerColor = Color.Transparent,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                ) {
                    DropdownMenuItem(
                        text = { Text("Rename conversation", color = palette.ink) },
                        onClick = {
                            menuOpen = false
                            onRename()
                        },
                    )
                    DropdownMenuItem(
                        text = { Text("Delete conversation", color = palette.ink) },
                        onClick = {
                            menuOpen = false
                            onDelete()
                        },
                    )
                }
            }
        }
    }
}

/**
 * Renaming a conversation, from either the list or the open chat: one field,
 * starting from the name it has now. An empty name cannot be saved, so the
 * choice is to change it or leave it.
 */
@Composable
private fun RenameDialog(
    current: String,
    onDismiss: () -> Unit,
    onRename: (String) -> Unit,
) {
    var name by remember { mutableStateOf(current) }
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Rename conversation", style = MaterialTheme.typography.titleLarge) },
        text = {
            GlassTextField(
                value = name,
                onValueChange = { name = it.take(ConversationTitle.MAX_LENGTH) },
                label = "Title",
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onRename(name)
                    onDismiss()
                },
                enabled = ConversationTitle.normalize(name) != null,
            ) { Text("Save") }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text("Cancel") }
        },
    )
}

/**
 * A prompt chosen here is locked for the whole conversation. The list is
 * height-capped, searchable when long, and every row has a full 48dp target.
 */
@Composable
private fun NewConversationDialog(
    providerName: String,
    readiness: ProviderReadiness?,
    cloudReady: Boolean,
    prompts: List<Prompt>,
    error: UserError?,
    onDismiss: () -> Unit,
    onConfigure: (String) -> Unit,
    onUseCloud: () -> Unit,
    onCreate: (String?) -> Unit,
) {
    var chosen by remember { mutableStateOf<String?>(null) }
    var search by remember { mutableStateOf("") }
    val filtered = remember(prompts, search) {
        if (search.isBlank()) prompts
        else prompts.filter {
            it.title.contains(search, ignoreCase = true) || it.body.contains(search, ignoreCase = true)
        }
    }
    val ready = readiness?.ready == true
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text("New conversation", style = MaterialTheme.typography.titleLarge)
                Text(
                    "with $providerName",
                    style = MaterialTheme.typography.bodySmall,
                    color = LocalGlassColors.current.inkMuted,
                )
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ProviderNotReadyNotice(
                    readiness = readiness,
                    cloudReady = cloudReady,
                    onConfigure = onConfigure,
                    onUseCloud = onUseCloud,
                )
                Text(
                    text = if (prompts.isEmpty()) "Starting prompt" else "Starting prompt · ${prompts.size}",
                    style = MaterialTheme.typography.labelLarge,
                )
                if (prompts.size > 4) {
                    GlassTextField(
                        value = search,
                        onValueChange = { search = it },
                        label = "Search prompts",
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 252.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    item(key = "none") {
                        PromptChoiceRow(
                            label = "None",
                            selected = chosen == null,
                            onClick = { chosen = null },
                        )
                    }
                    items(filtered, key = { it.id }) { prompt ->
                        PromptChoiceRow(
                            label = prompt.title,
                            selected = chosen == prompt.id,
                            onClick = { chosen = prompt.id },
                        )
                    }
                }
                if (filtered.isEmpty()) {
                    Text(
                        if (prompts.isEmpty()) {
                            "No prompts yet — add them in Settings."
                        } else {
                            "No prompts match \"$search\"."
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                error?.let { problem ->
                    GlassNotice(
                        title = problem.title,
                        text = problem.message,
                        details = problem.details,
                        isError = true,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onCreate(chosen) }, enabled = ready) { Text("Start") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun PromptChoiceRow(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .selectable(
                selected = selected,
                role = Role.RadioButton,
                onClick = onClick,
            ),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = null)
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = LocalGlassColors.current.ink,
            modifier = Modifier.weight(1f).padding(start = 4.dp),
        )
    }
}

private val PROVIDER_IDS =
    listOf("openai", "kimi", "openrouter", "deepseek", "anthropic", ChatSettings.LECTURO)

class ChatViewModel(
    app: Application,
    private val conversationId: String,
) : AndroidViewModel(app) {
    private val store: Conversations = AppContainer.conversations(app)
    private val promptsStore: Prompts = AppContainer.prompts(app)
    private val chatImages = ChatImages(File(app.filesDir, "chat_images"))
    private val settings = ChatSettings(app)

    val messages: StateFlow<List<Message>> = store.observeMessages(conversationId)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    val conversation: StateFlow<Conversation?> = store.observe(conversationId)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    val compactionThreshold = settings.compactionThreshold
        .stateIn(
            viewModelScope,
            SharingStarted.Eagerly,
            ChatSettings.DEFAULT_COMPACTION_THRESHOLD,
        )

    /** The saved prompts, offered as chips above the composer. */
    val prompts: StateFlow<List<Prompt>> = promptsStore.observeAll()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    var title by mutableStateOf("")
        private set
    var providerName by mutableStateOf("")
        private set
    var contextExcerpt by mutableStateOf<String?>(null)
        private set
    var contextMeta by mutableStateOf<String?>(null)
        private set

    /** The frozen screenshot a conversation was fired from, as a file path. */
    var contextImage by mutableStateOf<String?>(null)
        private set
    var providerOptions by mutableStateOf<List<ProviderOption>>(emptyList())
        private set
    var selectedProviderId by mutableStateOf("")
        private set
    var readiness by mutableStateOf<ProviderReadiness?>(null)
        private set
    var cloudReady by mutableStateOf(false)
        private set
    var contextBudgetTokens by mutableStateOf(DEFAULT_CONTEXT_BUDGET)
        private set
    var sending by mutableStateOf(false)
        private set
    var error by mutableStateOf<UserError?>(null)
        private set
    /** The message that failed, so Retry/Edit can bring it back. */
    var failedText by mutableStateOf<String?>(null)
        private set

    /** A one-off outcome for compaction ("Nothing to compact yet", ...). */
    var notice by mutableStateOf<String?>(null)
        private set
    var compacting by mutableStateOf(false)
        private set

    /** The composer text, kept here so the top bar's counter can count it. */
    var draftInput by mutableStateOf("")

    /** Length of the system prompt, for the counter's fallback estimate. */
    var systemChars by mutableStateOf(0)
        private set

    private enum class RetryTarget { Send, Compact }
    private var errorTarget: RetryTarget? = null
    private var readinessJob: Job? = null
    private var budgetJob: Job? = null

    init {
        viewModelScope.launch {
            val conversation = store.get(conversationId)
            title = conversation?.title ?: "Conversation"
            providerName = conversation?.let { providerDisplayName(it.providerId) }
                ?: providerDisplayName(ChatSettings.DEFAULT_PROVIDER)
            selectedProviderId = conversation?.providerId ?: ChatSettings.DEFAULT_PROVIDER
            contextExcerpt = conversation?.contextText
            contextMeta = conversation?.let {
                excerptMetadata(it.docTitle, it.docLocator, it.createdAt)
            }
            contextImage = conversation?.contextImagePath
            systemChars = conversation?.let { systemPrompt(it, promptBody(it)).length } ?: 0
            watchProvider(selectedProviderId)
        }
        viewModelScope.launch {
            settings.providerOptionsFlow(PROVIDER_IDS).collect { providerOptions = it }
        }
        viewModelScope.launch {
            settings.readinessFlow(ChatSettings.LECTURO).collect { cloudReady = it.ready }
        }
    }

    private fun watchProvider(providerId: String) {
        readinessJob?.cancel()
        readinessJob = viewModelScope.launch {
            settings.readinessFlow(providerId).collect { readiness = it }
        }
        budgetJob?.cancel()
        budgetJob = viewModelScope.launch {
            combine(settings.settingsFor(providerId), settings.compactionThreshold) { stored, threshold ->
                val model = stored.model.ifBlank { ChatSettings.defaultModel(providerId) }
                contextBudget(model, threshold.takeIf { it != ChatSettings.DEFAULT_COMPACTION_THRESHOLD })
            }.collect { contextBudgetTokens = it }
        }
    }

    /**
     * Switches this conversation to another provider, mid-thread. The messages
     * and the frozen excerpt stay as they are; the next reply comes from the
     * new model.
     */
    fun changeProvider(providerId: String) {
        if (providerId == selectedProviderId) return
        selectedProviderId = providerId
        providerName = providerDisplayName(providerId)
        watchProvider(providerId)
        viewModelScope.launch { store.setProvider(conversationId, ProviderId(providerId)) }
    }

    /** Switches this conversation to keyless Lecturo Cloud when its relay is configured. */
    fun useCloud() {
        if (cloudReady) changeProvider(ChatSettings.LECTURO)
    }

    /** Renames this conversation, showing the new name before it is stored. */
    fun rename(title: String) {
        val name = ConversationTitle.normalize(title) ?: return
        this.title = name
        viewModelScope.launch { store.rename(conversationId, name) }
    }

    /**
     * Sends the composer's text. The text stays in the composer until a reply
     * lands; a failure puts the message back for Retry or Edit instead of
     * leaving an orphan user turn behind. The user turn is stored only
     * together with the reply, so trying again never duplicates it.
     */
    fun send(text: String = draftInput) {
        val trimmed = text.trim()
        if (trimmed.isEmpty() || sending) return
        val currentReadiness = readiness
        if (currentReadiness != null && !currentReadiness.ready) {
            error = providerSetupError(currentReadiness)
            errorTarget = null
            failedText = null
            return
        }
        viewModelScope.launch {
            sending = true
            ChatSending.begin()
            error = null
            notice = null
            failedText = null
            errorTarget = null
            try {
                // The turn may not fit: compact before it rather than refuse it.
                maybeAutoCompact(trimmed)
                val conversation = store.get(conversationId)
                    ?: throw IllegalStateException("Conversation not found")
                val providerSettings = settings.settingsFor(conversation.providerId).first()
                val freshReadiness = providerReadiness(conversation.providerId, providerSettings)
                if (!freshReadiness.ready) {
                    error = providerSetupError(freshReadiness)
                    return@launch
                }
                val provider = settings.buildProviderFor(conversation.providerId)
                val model = providerSettings.model
                    .ifBlank { ChatSettings.defaultModel(conversation.providerId) }
                val contextImage = contextImageForSend(
                    chatImages,
                    conversation,
                    model,
                    settings.visionOverrides.first(),
                )
                val pending = Message(role = Message.Role.User, text = trimmed)
                val history = apiMessages(
                    store.activeMessages(conversationId) + pending,
                    contextImage,
                )
                val reply = provider.chat(systemPrompt(conversation, promptBody(conversation)), history)
                store.append(conversationId, pending)
                store.append(conversationId, Message(role = Message.Role.Assistant, text = reply.text))
                store.recordUsage(conversationId, reply.promptTokens, reply.completionTokens)
                // Only a reply turns a draft into a conversation: a send that
                // never answered leaves the excerpt waiting in Drafts.
                store.send(conversationId, trimmed)
                title = store.get(conversationId)?.title ?: title
                if (draftInput.trim() == trimmed) draftInput = ""
                failedText = null
                errorTarget = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (e: Exception) {
                failedText = trimmed
                errorTarget = RetryTarget.Send
                if (draftInput.isBlank()) draftInput = trimmed
                error = chatFailure(e, providerDisplayName(selectedProviderId))
            } finally {
                sending = false
                ChatSending.end()
            }
        }
    }

    /** Retries the failed send (with the edited text when there is one), or the failed compaction. */
    fun retry() {
        when (errorTarget) {
            RetryTarget.Send -> {
                val text = draftInput.takeIf { it.isNotBlank() } ?: failedText.orEmpty()
                if (text.isNotBlank()) send(text)
            }
            RetryTarget.Compact -> compact()
            null -> Unit
        }
    }

    /** Puts the failed message back in the composer and clears the notice. */
    fun editFailed() {
        failedText?.let { draftInput = it }
        error = null
        errorTarget = null
    }

    fun dismissError() {
        error = null
        errorTarget = null
        failedText = null
    }

    fun dismissNotice() {
        notice = null
    }

    /**
     * One call to the conversation's current provider to summarize the active
     * messages, then an atomic swap: they are superseded and the summary is
     * inserted. A failed call changes nothing.
     */
    fun compact() {
        if (sending || compacting) return
        viewModelScope.launch {
            compacting = true
            error = null
            notice = null
            try {
                val conversation = store.get(conversationId)
                    ?: throw IllegalStateException("Conversation not found")
                if (store.activeMessages(conversationId).isEmpty()) {
                    notice = "Nothing to compact yet"
                    return@launch
                }
                val providerSettings = settings.settingsFor(conversation.providerId).first()
                val freshReadiness = providerReadiness(conversation.providerId, providerSettings)
                if (!freshReadiness.ready) {
                    error = providerSetupError(freshReadiness)
                    errorTarget = null
                    return@launch
                }
                if (compactNow()) notice = "Conversation compacted"
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (e: Exception) {
                failedText = null
                errorTarget = RetryTarget.Compact
                error = chatFailure(e, providerDisplayName(selectedProviderId))
            } finally {
                compacting = false
            }
        }
    }

    /**
     * Compacts when the next turn would cross the model's budget. A failed
     * compaction is not allowed to cost the user their message, so it is
     * swallowed; the send carries on with what context there is.
     */
    private suspend fun maybeAutoCompact(pending: String) {
        val conversation = store.get(conversationId) ?: return
        val providerSettings = settings.settingsFor(conversation.providerId).first()
        val model = providerSettings.model
            .ifBlank { ChatSettings.defaultModel(conversation.providerId) }
        val override = settings.compactionThreshold.first()
            .takeIf { it != ChatSettings.DEFAULT_COMPACTION_THRESHOLD }
        val estimate = contextTokens(
            lastPromptTokens = conversation.lastPromptTokens,
            lastCallAt = conversation.lastCallAt,
            systemChars = systemPrompt(conversation, promptBody(conversation)).length,
            activeMessages = store.activeMessages(conversationId),
            draftChars = pending.length,
        )
        if (estimate <= contextBudget(model, override)) return
        runCatching { compactNow() }
            .onSuccess { if (it) notice = "Conversation compacted" }
    }

    /** The compaction call itself; false when there is nothing to compact. */
    private suspend fun compactNow(): Boolean {
        val conversation = store.get(conversationId) ?: return false
        val active = store.activeMessages(conversationId)
        if (active.isEmpty()) return false
        val provider = settings.buildProviderFor(conversation.providerId)
        if (!provider.isConfigured) return false
        val reply = provider.chat(COMPACTION_SYSTEM_PROMPT, apiMessages(active))
        store.compact(conversationId, reply.text)
        return true
    }

    /** The prompt locked at conversation start, if any. */
    private suspend fun promptBody(conversation: Conversation): String? =
        conversation.promptId?.let { promptsStore.get(it)?.body } ?: conversation.customPrompt
}

/**
 * The frozen screenshot a conversation sends, or a refusal: a conversation with
 * a frozen screenshot can only go to a vision-capable model.
 */
internal suspend fun contextImageForSend(
    chatImages: ChatImages,
    conversation: Conversation,
    model: String,
    overrides: Map<String, Boolean>,
) = conversation.contextImagePath?.let { path ->
    if (!supportsVision(conversation.providerId, model, overrides)) {
        throw IllegalStateException(
            "$model does not support images — switch the conversation to a " +
                "vision-capable model or override it in Settings",
        )
    }
    chatImages.load(path)
        ?: throw IllegalStateException("This conversation's screenshot is missing from storage")
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatScreen(
    conversationId: String,
    onBack: () -> Unit,
    onOpenSettings: (String) -> Unit = {},
    vm: ChatViewModel = viewModel(
        key = "chat-$conversationId",
        factory = viewModelFactory {
            initializer {
                val app = this[ViewModelProvider.AndroidViewModelFactory.APPLICATION_KEY]!!
                ChatViewModel(app, conversationId)
            }
        },
    ),
) {
    var showModelPicker by remember { mutableStateOf(false) }
    var showRename by remember { mutableStateOf(false) }
    ChatDialogs(
        vm = vm,
        showRename = showRename,
        showModelPicker = showModelPicker,
        onDismissRename = { showRename = false },
        onDismissModelPicker = { showModelPicker = false },
        onOpenSettings = onOpenSettings,
    )

    GlassScaffold(
        topBar = {
            Column {
                GlassTopAppBar(
                    title = { ChatTitle(title = vm.title, onRename = { showRename = true }) },
                    navigationIcon = {
                        GlassTooltipButton(tooltip = "Back", onClick = onBack) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                        }
                    },
                )
                androidx.compose.runtime.CompositionLocalProvider(
                    LocalGlassOnChrome provides true,
                ) {
                    ChatMetaRow(
                        vm = vm,
                        onProviderClick = { showModelPicker = true },
                        modifier = Modifier.padding(horizontal = 20.dp),
                    )
                }
            }
        },
    ) { padding ->
        ChatBody(
            vm = vm,
            onOpenSettings = onOpenSettings,
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = padding.calculateBottomPadding())
                .imePadding(),
            contentPadding = PaddingValues(
                start = 16.dp,
                top = padding.calculateTopPadding() + 8.dp,
                end = 16.dp,
                bottom = 16.dp,
            ),
        )
    }
}

/** A conversation's name, tappable to change it. */
@Composable
internal fun ChatTitle(title: String, onRename: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = modifier
            .heightIn(min = 48.dp)
            .clickable(
                role = Role.Button,
                onClickLabel = "Rename conversation",
                onClick = onRename,
            ),
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        Icon(
            imageVector = Icons.Default.Edit,
            contentDescription = null,
            modifier = Modifier.padding(start = 8.dp).size(16.dp),
        )
    }
}

/** The button naming the model that answers this conversation. */
@Composable
internal fun ProviderButton(vm: ChatViewModel, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val palette = LocalGlassColors.current
    val onChrome = LocalGlassOnChrome.current
    TextButton(
        onClick = onClick,
        modifier = modifier,
        colors = ButtonDefaults.textButtonColors(
            contentColor = if (onChrome) palette.onDeskAccent else palette.inkAccent,
        ),
    ) {
        Text(
            vm.providerName,
            style = MaterialTheme.typography.labelMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * Provider, context meter and Compact in one header strip. [onOpenSettings] is
 * the route for an unconfigured provider when the notice above asks for it.
 */
@Composable
internal fun ChatMetaRow(
    vm: ChatViewModel,
    onProviderClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ProviderButton(
            vm = vm,
            onClick = onProviderClick,
            modifier = Modifier.weight(1f),
        )
        ContextCounterLabel(vm)
        CompactAction(vm)
    }
}

private data class ContextMeter(val tokens: Int, val budget: Int, val over: Boolean)

@Composable
private fun rememberContextMeter(vm: ChatViewModel): ContextMeter {
    val conversation by vm.conversation.collectAsState()
    val messages by vm.messages.collectAsState()
    val tokens = contextTokens(
        lastPromptTokens = conversation?.lastPromptTokens,
        lastCallAt = conversation?.lastCallAt,
        systemChars = vm.systemChars,
        activeMessages = messages.filter { !it.superseded },
        draftChars = vm.draftInput.length,
    )
    val budget = vm.contextBudgetTokens
    return ContextMeter(tokens = tokens, budget = budget, over = tokens > budget)
}

/**
 * Labelled context usage: what the next message carries against the budget
 * where compaction takes over. Past the budget it turns red.
 */
@Composable
internal fun ContextCounterLabel(vm: ChatViewModel, modifier: Modifier = Modifier) {
    val palette = LocalGlassColors.current
    val onChrome = LocalGlassOnChrome.current
    val meter = rememberContextMeter(vm)
    Text(
        text = contextMeterLabel(meter.tokens, meter.budget),
        style = MaterialTheme.typography.labelSmall,
        color = when {
            meter.over -> if (onChrome) palette.onDeskError else MaterialTheme.colorScheme.error
            onChrome -> palette.onDeskMuted
            else -> MaterialTheme.colorScheme.onSurfaceVariant
        },
        modifier = modifier
            .padding(start = 8.dp)
            .semantics {
                stateDescription = if (meter.over) {
                    "Over the context budget; compaction recommended"
                } else {
                    "Within the context budget"
                }
            },
    )
}

/** Visible only once the context is past its budget; the label says what it does. */
@Composable
internal fun CompactAction(vm: ChatViewModel) {
    val meter = rememberContextMeter(vm)
    if (!meter.over) return
    val enabled = !vm.sending && !vm.compacting
    TextButton(
        onClick = { vm.compact() },
        enabled = enabled,
        colors = ButtonDefaults.textButtonColors(contentColor = LocalContentColor.current),
    ) {
        Text(
            text = if (vm.compacting) "Compacting…" else "Compact",
            style = MaterialTheme.typography.labelMedium,
            maxLines = 1,
        )
    }
}

/** The rename and model pickers, for whichever chrome is hosting a conversation. */
@Composable
internal fun ChatDialogs(
    vm: ChatViewModel,
    showRename: Boolean,
    showModelPicker: Boolean,
    onDismissRename: () -> Unit,
    onDismissModelPicker: () -> Unit,
    onOpenSettings: (String) -> Unit = {},
) {
    if (showRename) {
        RenameDialog(
            current = vm.title,
            onDismiss = onDismissRename,
            onRename = { vm.rename(it) },
        )
    }

    if (showModelPicker) {
        com.adipginting.lecturo.reader.ModelPickerDialog(
            options = vm.providerOptions,
            selectedId = vm.selectedProviderId,
            title = "Model for this conversation",
            description = "Applies to the next reply in this conversation. Other conversations keep their own model.",
            onDismiss = onDismissModelPicker,
            onSelect = {
                vm.changeProvider(it)
                onDismissModelPicker()
            },
            onConfigure = { providerId ->
                onDismissModelPicker()
                onOpenSettings(providerId)
            },
        )
    }
}

/**
 * A conversation's history and composer, with no chrome of its own: the full
 * screen and the reader's panel each put their own around it.
 */
@Composable
internal fun ChatBody(
    vm: ChatViewModel,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(16.dp),
    onOpenSettings: (String) -> Unit = {},
) {
    val palette = LocalGlassColors.current
    val messages by vm.messages.collectAsState()
    val listState = rememberLazyListState()
    val excerpt = vm.contextExcerpt
    val contextImage = vm.contextImage
    val hasContext = excerpt != null || contextImage != null
    val active = messages.filter { !it.superseded }
    val superseded = messages.filter { it.superseded }
    val empty = active.isEmpty() && superseded.isEmpty()
    val ready = vm.readiness?.ready != false
    var showSuperseded by remember { mutableStateOf(false) }
    val itemCount = (if (hasContext) 1 else 0) +
        (if (superseded.isNotEmpty()) 1 else 0) +
        (if (showSuperseded) superseded.size else 0) +
        active.size

    LaunchedEffect(itemCount) {
        if (itemCount > 0) listState.animateScrollToItem(itemCount - 1)
    }

    Column(modifier = modifier.fillMaxSize()) {
        if (empty && !hasContext) {
            Box(
                modifier = Modifier.weight(1f).fillMaxWidth(),
                contentAlignment = Alignment.Center,
            ) {
                EmptyConversationState(
                    vm = vm,
                    onOpenSettings = onOpenSettings,
                    modifier = Modifier
                        .padding(horizontal = 24.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth(),
                )
            }
        } else {
            LazyColumn(
                state = listState,
                modifier = Modifier.weight(1f).fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                contentPadding = contentPadding,
            ) {
                if (hasContext) {
                    item(key = "context") {
                        ContextItem(
                            excerpt = excerpt,
                            imagePath = contextImage,
                            meta = vm.contextMeta,
                        )
                    }
                }
                if (superseded.isNotEmpty()) {
                    item(key = "compacted") {
                        CompactedRow(
                            count = superseded.size,
                            expanded = showSuperseded,
                            onToggle = { showSuperseded = !showSuperseded },
                        )
                    }
                    if (showSuperseded) {
                        items(superseded, key = { it.id }) { message ->
                            Box(modifier = Modifier.alpha(0.5f)) {
                                MessageBubble(message)
                            }
                        }
                    }
                }
                if (empty) {
                    item(key = "empty") {
                        EmptyConversationState(
                            vm = vm,
                            onOpenSettings = onOpenSettings,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
                items(active, key = { it.id }) { message ->
                    if (message.isSummary) SummaryItem(message.text) else MessageBubble(message)
                }
            }
        }
        vm.error?.let { problem ->
            val actionLabel = when {
                problem.needsSetup -> "Configure model"
                problem.retryable -> "Retry"
                else -> null
            }
            val action: (() -> Unit)? = when {
                problem.needsSetup -> ({ onOpenSettings(vm.selectedProviderId) })
                problem.retryable -> ({ vm.retry() })
                else -> null
            }
            val showEdit = !problem.needsSetup && vm.failedText != null
            GlassNotice(
                title = problem.title,
                text = problem.message,
                details = problem.details,
                isError = true,
                onDismiss = vm::dismissError,
                actionLabel = actionLabel,
                onAction = action,
                secondaryActionLabel = if (showEdit) "Edit" else null,
                onSecondaryAction = if (showEdit) vm::editFailed else null,
                modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 6.dp),
            )
        }
        vm.notice?.let {
            GlassNotice(
                text = it,
                onDismiss = vm::dismissNotice,
                modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 6.dp),
            )
        }
        ProviderNotReadyNotice(
            readiness = vm.readiness,
            cloudReady = vm.cloudReady,
            onConfigure = onOpenSettings,
            onUseCloud = vm::useCloud,
            modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 6.dp),
        )
        val promptChips by vm.prompts.collectAsState()
        if (promptChips.isNotEmpty()) {
            androidx.compose.foundation.lazy.LazyRow(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                promptChips.forEach { prompt ->
                    item(key = prompt.id) {
                        GlassChip(
                            text = prompt.title,
                            enabled = ready && !vm.sending,
                            onClick = {
                                val message = if (vm.draftInput.isBlank()) {
                                    prompt.body
                                } else {
                                    vm.draftInput + "\n" + prompt.body
                                }
                                // Put the message in the composer and send it, so a
                                // failure leaves it there to edit or retry.
                                vm.draftInput = message
                                vm.send()
                            },
                        )
                    }
                }
            }
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassTextField(
                value = vm.draftInput,
                onValueChange = { vm.draftInput = it },
                label = if (hasContext) "Ask about this excerpt" else "Ask a question",
                modifier = Modifier.weight(1f),
                enabled = !vm.sending,
            )
            if (vm.sending) {
                CircularProgressIndicator(
                    modifier = Modifier
                        .padding(12.dp)
                        .semantics {
                            contentDescription = "Sending message"
                            liveRegion = LiveRegionMode.Polite
                        },
                )
            } else {
                GlassSendButton(
                    onClick = { vm.send() },
                    enabled = vm.draftInput.isNotBlank() && ready,
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.Send,
                        contentDescription = "Send",
                        tint = palette.onWax,
                    )
                }
            }
        }
    }
}

private const val SUGGESTED_FIRST_MESSAGE =
    "Summarize the key ideas and what I should pay attention to."

/** The zero-message conversation: a suggestion, and the route to configure a model. */
@Composable
private fun EmptyConversationState(
    vm: ChatViewModel,
    onOpenSettings: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val readiness = vm.readiness
    val ready = readiness?.ready != false
    GlassEmptyState(
        icon = Icons.Filled.Chats,
        title = if (ready) "Start the conversation" else "Choose a model to start",
        message = if (ready) {
            "Ask a question below, or start with a suggested one. The reply will appear here."
        } else {
            readiness?.message ?: "Configure a provider in Settings before asking."
        },
        action = {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (!ready) {
                    GlassPrimaryButton(
                        onClick = {
                            onOpenSettings(readiness?.providerId ?: ChatSettings.DEFAULT_PROVIDER)
                        },
                    ) { Text("Configure model") }
                }
                GlassTonalButton(
                    onClick = { vm.draftInput = SUGGESTED_FIRST_MESSAGE },
                ) { Text("Suggest a question") }
            }
        },
        modifier = modifier,
    )
}

/** Where compacted-away messages hide; tap to see them, greyed out. */
@Composable
private fun CompactedRow(count: Int, expanded: Boolean, onToggle: () -> Unit) {
    val palette = LocalGlassColors.current
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(GlassShapes.chip)
            .clickable(onClick = onToggle),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier
                .glassSurface(
                    tier = GlassTier.Chrome,
                    shape = GlassShapes.chip,
                    allowBlur = false,
                )
                .padding(horizontal = 14.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = if (expanded) {
                    "Hide compacted messages ($count)"
                } else {
                    "Earlier messages compacted ($count)"
                },
                style = MaterialTheme.typography.labelSmall,
                color = palette.onDeskMuted,
            )
        }
    }
}

/** A compaction summary in the normal flow: secondary styling, labelled. */
@Composable
private fun SummaryItem(text: String) {
    val palette = LocalGlassColors.current
    GlassParchmentCard(
        modifier = Modifier.fillMaxWidth(),
        shape = GlassShapes.card,
        fillTop = palette.summaryFill,
        fillBottom = palette.summaryFill,
        contentPadding = PaddingValues(12.dp),
    ) {
        Text(
            text = "Summary",
            style = MaterialTheme.typography.labelMedium,
            color = palette.auxInk,
        )
        RichText(
            markdown = text,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(top = 4.dp),
        )
    }
}

/**
 * The excerpt a conversation was fired from, shown as the first item in its
 * history. Tapping expands the three-line clamp; a screenshot has no clamp to
 * expand but shares the card.
 */
@Composable
private fun ContextItem(excerpt: String?, imagePath: String?, meta: String?) {
    val palette = LocalGlassColors.current
    GlassParchmentCard(
        modifier = Modifier.fillMaxWidth(),
        shape = GlassShapes.card,
        fillTop = palette.agedParchment,
        fillBottom = palette.agedParchment,
        contentPadding = PaddingValues(12.dp),
    ) {
        Text(
            text = if (excerpt != null) "Original excerpt" else "Screenshot",
            style = MaterialTheme.typography.labelMedium,
            color = palette.inkAccent,
        )
        imagePath?.let { path ->
            ChatImageView(
                path = path,
                contentDescription = "Screenshot context",
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 220.dp)
                    .padding(top = 4.dp),
            )
        }
        if (excerpt != null) {
            // The conversation window shows the excerpt whole: clamping it
            // hides the passage the answer is about.
            RichText(
                markdown = excerpt,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
        if (meta != null) {
            Text(
                text = meta,
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}

@Composable
private fun MessageBubble(message: Message) {
    val isUser = message.role == Message.Role.User
    val palette = LocalGlassColors.current
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = if (isUser) Arrangement.End else Arrangement.Start,
    ) {
        GlassParchmentCard(
            modifier = Modifier.fillMaxWidth(0.85f),
            shape = if (isUser) GlassShapes.bubbleUser else GlassShapes.bubbleAssistant,
            fillTop = if (isUser) palette.userBubbleTop else palette.assistantBubbleTop,
            fillBottom = if (isUser) palette.userBubbleBottom else palette.assistantBubbleBottom,
            contentPadding = PaddingValues(12.dp),
        ) {
            message.imagePath?.let { path ->
                ChatImageView(
                    path = path,
                    contentDescription = "Attached image",
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 220.dp),
                )
            }
            if (message.text.isNotBlank()) {
                RichText(
                    markdown = message.text,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = if (message.imagePath != null) {
                        Modifier.padding(top = 8.dp)
                    } else {
                        Modifier
                    },
                )
            }
        }
    }
}
