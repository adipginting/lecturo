package com.adipginting.lecturo.chat

import android.app.Application
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.domain.chat.Conversation
import com.adipginting.lecturo.domain.chat.Conversations
import com.adipginting.lecturo.domain.chat.Excerpt
import com.adipginting.lecturo.domain.chat.Message
import com.adipginting.lecturo.domain.chat.Prompt
import com.adipginting.lecturo.domain.chat.Prompts
import com.adipginting.lecturo.domain.chat.systemPrompt
import com.adipginting.lecturo.domain.shared.ProviderId
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassChip
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassSendButton
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.UserError
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.io.File

class DraftChatViewModel(app: Application, private val draftId: String) : AndroidViewModel(app) {
    private val store: Conversations = AppContainer.conversations(app)
    private val promptsStore: Prompts = AppContainer.prompts(app)
    private val chatImages = ChatImages(File(app.filesDir, "chat_images"))
    private val settings = ChatSettings(app)

    /** The persisted draft being composed, loaded from the store. */
    var draft by mutableStateOf<DraftChatArgs?>(null)
        private set

    /** The draft's provider id, so the configure route opens its exact section. */
    var providerId by mutableStateOf(ChatSettings.DEFAULT_PROVIDER)
        private set

    var readiness by mutableStateOf<ProviderReadiness?>(null)
        private set
    var cloudReady by mutableStateOf(false)
        private set

    /**
     * The composer text lives in the view model rather than the composable, so
     * going to Settings to configure a model and coming back keeps the draft's
     * typed question.
     */
    var input by mutableStateOf("")
    var error by mutableStateOf<UserError?>(null)
        private set
    var failedText by mutableStateOf<String?>(null)
        private set

    init {
        viewModelScope.launch {
            val conversation: Conversation = store.get(draftId) ?: return@launch
            providerId = conversation.providerId
            draft = DraftChatArgs(
                text = conversation.contextText.orEmpty(),
                docTitle = conversation.docTitle,
                locator = conversation.docLocator,
                docId = conversation.docId.orEmpty(),
                imagePath = conversation.contextImagePath,
            )
            watchReadiness(conversation.providerId)
        }
        viewModelScope.launch {
            settings.readinessFlow(ChatSettings.LECTURO).collect { cloudReady = it.ready }
        }
    }

    private var readinessJob: Job? = null

    private fun watchReadiness(id: String) {
        readinessJob?.cancel()
        readinessJob = viewModelScope.launch {
            settings.readinessFlow(id).collect { readiness = it }
        }
    }

    /** Switches this draft to keyless Lecturo Cloud when its relay is configured. */
    fun useCloud() {
        if (!cloudReady) return
        providerId = ChatSettings.LECTURO
        watchReadiness(ChatSettings.LECTURO)
        viewModelScope.launch { store.setProvider(draftId, ProviderId(ChatSettings.LECTURO)) }
    }

    val prompts: StateFlow<List<Prompt>> = promptsStore.observeAll()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    var sending by mutableStateOf(false)
        private set
    var sentConversationId by mutableStateOf<String?>(null)
        private set

    /**
     * Sends the draft's first message. Nothing is stored and the composer is
     * not cleared until a reply lands; a failure leaves the text in place for
     * Retry/Edit and the draft stays in Drafts.
     */
    fun send(text: String = input) {
        if (draft == null) return
        val trimmed = text.trim()
        if (trimmed.isEmpty() || sending) return
        val currentReadiness = readiness
        if (currentReadiness != null && !currentReadiness.ready) {
            error = providerSetupError(currentReadiness)
            failedText = null
            return
        }
        viewModelScope.launch {
            sending = true
            ChatSending.begin()
            error = null
            failedText = null
            try {
                val conversationId = draftId
                val conversation: Conversation = store.get(conversationId)
                    ?: throw IllegalStateException("Conversation not found")
                val providerSettings = settings.settingsFor(conversation.providerId).first()
                val freshReadiness = providerReadiness(conversation.providerId, providerSettings)
                if (!freshReadiness.ready) {
                    error = providerSetupError(freshReadiness)
                    return@launch
                }
                val provider = settings.buildProviderFor(conversation.providerId)
                val pending = Message(role = Message.Role.User, text = trimmed)
                val history = apiMessages(
                    store.activeMessages(conversationId) + pending,
                    contextImageForSend(
                        chatImages,
                        conversation,
                        providerSettings.model
                            .ifBlank { ChatSettings.defaultModel(conversation.providerId) },
                        settings.visionOverrides.first(),
                    ),
                )
                val reply = provider.chat(systemPrompt(conversation, conversation.customPrompt), history)
                store.append(conversationId, pending)
                store.append(conversationId, Message(role = Message.Role.Assistant, text = reply.text))
                store.recordUsage(conversationId, reply.promptTokens, reply.completionTokens)
                store.send(conversationId, trimmed)
                sentConversationId = conversationId
                if (input.trim() == trimmed) input = ""
                failedText = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (e: Exception) {
                failedText = trimmed
                if (input.isBlank()) input = trimmed
                error = chatFailure(e, providerDisplayName(providerId))
            } finally {
                sending = false
                ChatSending.end()
            }
        }
    }

    /** Retries the failed first message with the current (possibly edited) text. */
    fun retry() {
        val text = input.takeIf { it.isNotBlank() } ?: failedText.orEmpty()
        if (text.isNotBlank()) send(text)
    }

    /** Puts the failed message back in the composer and clears the notice. */
    fun editFailed() {
        failedText?.let { input = it }
        error = null
    }

    fun dismissError() {
        error = null
        failedText = null
    }
}

/**
 * The composer for a draft, with no chrome of its own: the reader's panel frames
 * it. Sending is what turns a draft into a conversation, so [onSent] is where the
 * panel goes when that happens.
 */
@Composable
internal fun DraftChatBody(
    vm: DraftChatViewModel,
    onSent: (String) -> Unit,
    modifier: Modifier = Modifier,
    onOpenSettings: (String) -> Unit = {},
) {
    // Composed before the draft is read, so a send that clears the holder still
    // lets the host hear about the conversation it created.
    LaunchedEffect(vm.sentConversationId) {
        vm.sentConversationId?.let(onSent)
    }

    val draft = vm.draft ?: return
    var expanded by remember { mutableStateOf(false) }
    val prompts by vm.prompts.collectAsState()
    val ready = vm.readiness?.ready != false

    Column(modifier = modifier.fillMaxSize()) {
        // The banner scrolls with the conversation instead of standing above
        // the composer: a screenshot draft is tall enough that a fixed banner
        // would push the composer past the panel's edge, keyboard or no.
        LazyColumn(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item(key = "context") {
                ContextBanner(
                    draft = draft,
                    expanded = expanded,
                    onToggle = { expanded = !expanded },
                )
            }
            if (prompts.isNotEmpty()) {
                item(key = "prompts") {
                    LazyRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(prompts, key = { it.id }) { prompt ->
                            GlassChip(
                                text = prompt.title,
                                enabled = ready && !vm.sending,
                                onClick = {
                                    // Put the prompt in the composer and send it, so a
                                    // failure leaves it there to edit or retry.
                                    vm.input = appendPrompt(vm.input, prompt.body)
                                    vm.send()
                                },
                            )
                        }
                    }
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
                problem.needsSetup -> ({ onOpenSettings(vm.providerId) })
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
        ProviderNotReadyNotice(
            readiness = vm.readiness,
            cloudReady = vm.cloudReady,
            onConfigure = onOpenSettings,
            onUseCloud = vm::useCloud,
            modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 6.dp),
        )
        Row(
            modifier = Modifier.fillMaxWidth().padding(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassTextField(
                value = vm.input,
                onValueChange = { vm.input = it },
                label = "Ask about this excerpt",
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
                    enabled = vm.input.isNotBlank() && ready,
                ) {
                    val palette = LocalGlassColors.current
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

@Composable
private fun ContextBanner(
    draft: DraftChatArgs,
    expanded: Boolean,
    onToggle: () -> Unit,
) {
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        onClick = onToggle,
        contentPadding = PaddingValues(12.dp),
    ) {
        draft.imagePath?.let { path ->
            ChatImageView(
                path = path,
                contentDescription = "Screenshot to ask about",
                modifier = Modifier
                    .fillMaxWidth(0.6f)
                    .heightIn(max = 160.dp)
                    .clip(RoundedCornerShape(8.dp)),
            )
        }
        if (draft.text.isNotBlank()) {
            com.adipginting.lecturo.util.RichText(
                markdown = draft.text,
                style = MaterialTheme.typography.bodyMedium,
                maxLines = if (expanded) Int.MAX_VALUE else 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val pageLabel = draft.locator?.toIntOrNull()?.takeIf { it > 0 }?.let { "Page $it" }
        val meta = listOfNotNull(draft.docTitle, pageLabel).joinToString(" · ")
        if (meta.isNotEmpty()) {
            Text(
                text = meta,
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}

private fun appendPrompt(current: String, body: String): String =
    if (current.isBlank()) body else "$current\n$body"
