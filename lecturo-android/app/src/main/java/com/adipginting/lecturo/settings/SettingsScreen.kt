package com.adipginting.lecturo.settings

import android.app.Application
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imeNestedScroll
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.chat.ALL_PROVIDER_IDS
import com.adipginting.lecturo.chat.ChatSettings
import com.adipginting.lecturo.chat.ModelCatalog
import com.adipginting.lecturo.chat.ProviderSettings
import com.adipginting.lecturo.chat.defaultSupportsVision
import com.adipginting.lecturo.chat.providerDisplayName
import com.adipginting.lecturo.chat.supportsVision
import com.adipginting.lecturo.chat.visionOverrideKey
import com.adipginting.lecturo.domain.chat.Prompt
import com.adipginting.lecturo.domain.chat.Prompts
import com.adipginting.lecturo.sync.SyncSettings
import com.adipginting.lecturo.ui.theme.AppearanceSettings
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.GlassAlertDialog
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassDivider
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassPrimaryButton
import com.adipginting.lecturo.ui.theme.GlassScaffold
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassSwitch
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.GlassTonalButton
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class SettingsViewModel(app: Application) : AndroidViewModel(app) {
    private val chatSettings = ChatSettings(app)
    private val syncSettings = SyncSettings(app)
    private val promptsStore: Prompts = AppContainer.prompts(app)
    private val appearanceSettings = AppearanceSettings(app)

    val selectedProvider = chatSettings.selectedProvider
        .stateIn(viewModelScope, SharingStarted.Eagerly, ChatSettings.DEFAULT_PROVIDER)

    val compactionThreshold = chatSettings.compactionThreshold
        .stateIn(
            viewModelScope,
            SharingStarted.Eagerly,
            ChatSettings.DEFAULT_COMPACTION_THRESHOLD,
        )

    /** The persisted "Glass effects" preference; also drives the app theme. */
    val glassEffects = appearanceSettings.glassEffects
        .stateIn(
            viewModelScope,
            SharingStarted.Eagerly,
            AppearanceSettings.DEFAULT_GLASS_EFFECTS,
        )

    val visionOverrides = chatSettings.visionOverrides
        .stateIn(viewModelScope, SharingStarted.Eagerly, emptyMap())

    val mathRendering = chatSettings.mathRendering
        .stateIn(viewModelScope, SharingStarted.Eagerly, true)

    val prompts: StateFlow<List<Prompt>> = promptsStore.observeAll()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** Per-provider edit buffers; switching providers keeps every draft alive. */
    internal var providerState by mutableStateOf(ProviderDraftState())
        private set

    /** Server edit buffer plus the last persisted server settings. */
    internal var serverState by mutableStateOf(ServerDraftState())
        private set

    internal var providerNotice by mutableStateOf<SettingsNotice?>(null)
        private set
    internal var serverNotice by mutableStateOf<SettingsNotice?>(null)
        private set
    internal var promptsNotice by mutableStateOf<SettingsNotice?>(null)
        private set

    /** Model ids fetched from the provider's /models endpoint; null = not fetched. */
    var availableModels by mutableStateOf<List<String>?>(null)
        private set
    var modelsLoading by mutableStateOf(false)
        private set
    var modelsError by mutableStateOf<String?>(null)
        private set

    init {
        ALL_PROVIDER_IDS.forEach { id ->
            viewModelScope.launch {
                chatSettings.settingsFor(id).collect { stored ->
                    providerState = providerState.seed(id, stored)
                }
            }
        }
        viewModelScope.launch {
            combine(
                syncSettings.calibreUrl,
                syncSettings.zoteroUserId,
                syncSettings.zoteroApiKey,
                syncSettings.zoteroApiBase,
            ) { calibre, user, key, base ->
                ServerDraft(
                    calibreUrl = calibre,
                    zoteroUserId = user,
                    zoteroApiKey = key,
                    zoteroApiBase = base,
                )
            }.collect { stored ->
                serverState = serverState.seed(stored)
            }
        }
    }

    /** True when leaving would lose an unapplied provider or server edit. */
    val hasUnsavedChanges: Boolean
        get() = providerState.dirtyProviderIds().isNotEmpty() || serverState.isDirty

    fun saveGlassEffects(enabled: Boolean) {
        viewModelScope.launch { appearanceSettings.saveGlassEffects(enabled) }
    }

    fun saveMathRendering(enabled: Boolean) {
        viewModelScope.launch { chatSettings.saveMathRendering(enabled) }
    }

    /** Sets — or with null clears — the vision override for one model. */
    fun setVisionOverride(providerId: String, model: String, supported: Boolean?) {
        viewModelScope.launch {
            chatSettings.saveVisionOverride(providerId, model, supported)
        }
    }

    fun selectProvider(id: String) {
        if (!isProviderAvailable(id)) return
        availableModels = null
        modelsError = null
        providerNotice = null
        viewModelScope.launch { chatSettings.saveSelected(id) }
    }

    internal fun editProviderDraft(providerId: String, next: ProviderDraft) {
        providerState = providerState.edit(providerId, next)
        providerNotice = null
    }

    fun discardProviderDraft(providerId: String) {
        providerState = providerState.discard(providerId)
        providerNotice = null
        availableModels = null
        modelsError = null
    }

    fun saveProvider() {
        val id = selectedProvider.value
        if (!isProviderAvailable(id)) return
        val clean = providerState.draftFor(id).normalized()
        if (!validateProvider(id, clean).isValid) return
        viewModelScope.launch {
            try {
                chatSettings.saveProvider(id, clean.toSettings())
                providerState = providerState.markSaved(id, clean)
                providerNotice = SettingsNotice("${providerDisplayName(id)} settings applied.")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                providerNotice = SettingsNotice(
                    "Couldn't apply those provider settings. Try again.",
                    isError = true,
                )
            }
        }
    }

    fun dismissProviderNotice() {
        providerNotice = null
    }

    internal fun editServerDraft(next: ServerDraft) {
        serverState = serverState.edit(next)
        serverNotice = null
    }

    fun discardServerDraft() {
        serverState = serverState.discard()
        serverNotice = null
    }

    fun saveServers() {
        val clean = serverState.draft.normalized()
        if (!validateServers(clean).isValid) return
        val cleared = clean.isBlank && !serverState.baseline.isBlank
        viewModelScope.launch {
            try {
                syncSettings.saveCalibreUrl(clean.calibreUrl)
                syncSettings.saveZotero(clean.zoteroUserId, clean.zoteroApiKey, clean.zoteroApiBase)
                serverState = serverState.markSaved()
                serverNotice = SettingsNotice(
                    if (cleared) "Server settings cleared." else "Server settings applied.",
                )
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                serverNotice = SettingsNotice(
                    "Couldn't apply those server settings. Try again.",
                    isError = true,
                )
            }
        }
    }

    fun dismissServerNotice() {
        serverNotice = null
    }

    fun discardAllDrafts() {
        providerState = providerState.discardAll()
        serverState = serverState.discard()
        providerNotice = null
        serverNotice = null
        promptsNotice = null
        availableModels = null
        modelsError = null
    }

    fun saveCompactionThreshold(tokens: Int) {
        if (tokens !in MIN_COMPACTION_THRESHOLD..MAX_COMPACTION_THRESHOLD) return
        viewModelScope.launch { chatSettings.saveCompactionThreshold(tokens) }
    }

    /** Uses the values currently in the draft fields, applied or not. */
    fun fetchModels(providerId: String, baseUrl: String, apiKey: String) {
        if (!isProviderAvailable(providerId) || modelsLoading) return
        viewModelScope.launch {
            modelsLoading = true
            modelsError = null
            try {
                // The relay authenticates devices, not keys; listing its
                // models takes this install's id when none was typed.
                val key = if (providerId == ChatSettings.LECTURO && apiKey.isBlank()) {
                    chatSettings.deviceId()
                } else {
                    apiKey.trim()
                }
                val models = ModelCatalog.fetch(
                    providerId,
                    ProviderSettings(baseUrl = baseUrl.trim(), apiKey = key),
                )
                if (selectedProvider.value == providerId) availableModels = models
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (selectedProvider.value == providerId) {
                    modelsError = modelFetchErrorCopy(e)
                }
            } finally {
                modelsLoading = false
            }
        }
    }

    fun dismissModelsError() {
        modelsError = null
    }

    val maxSavedPrompts = 12

    fun savePrompt(id: String?, title: String, body: String) {
        viewModelScope.launch {
            if (id == null && prompts.value.size >= maxSavedPrompts) {
                showPromptLimitNotice()
                return@launch
            }
            val prompt = Prompt.of(id = id ?: "", title = title, body = body)
            if (prompt == null) {
                promptsNotice = SettingsNotice(
                    "A prompt needs both a title and prompt text.",
                    isError = true,
                )
                return@launch
            }
            try {
                promptsStore.save(prompt)
                promptsNotice = SettingsNotice(if (id == null) "Prompt added." else "Prompt updated.")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                promptsNotice = SettingsNotice("Couldn't save that prompt. Try again.", isError = true)
            }
        }
    }

    fun showPromptLimitNotice() {
        promptsNotice = SettingsNotice(
            "You can keep up to $maxSavedPrompts prompts. Delete one to add another.",
            isError = true,
        )
    }

    fun deletePrompt(id: String) {
        viewModelScope.launch {
            try {
                promptsStore.delete(id)
                promptsNotice = SettingsNotice("Prompt deleted.")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                promptsNotice = SettingsNotice("Couldn't delete that prompt. Try again.", isError = true)
            }
        }
    }

    fun dismissPromptsNotice() {
        promptsNotice = null
    }
}

private enum class LeaveTarget { Back, Skills }

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(
    onBack: () -> Unit,
    onOpenSkills: () -> Unit = {},
    initialSection: String? = null,
    initialProviderId: String? = null,
    vm: SettingsViewModel = viewModel(),
) {
    val selectedProvider by vm.selectedProvider.collectAsState()
    val prompts by vm.prompts.collectAsState()
    val glassEffects by vm.glassEffects.collectAsState()
    val providerState = vm.providerState
    val serverState = vm.serverState
    val listState = rememberLazyListState()

    var openSectionName by rememberSaveable {
        mutableStateOf<String?>(SettingsSection.Appearance.name)
    }
    val openSection = openSectionName?.let { name ->
        SettingsSection.entries.firstOrNull { it.name == name }
    }
    var pendingScrollKey by rememberSaveable { mutableStateOf<String?>(null) }

    var editingPrompt by remember { mutableStateOf<Prompt?>(null) }
    var showPromptDialog by remember { mutableStateOf(false) }
    var pendingDeletePrompt by remember { mutableStateOf<Prompt?>(null) }
    var pendingLeave by remember { mutableStateOf<LeaveTarget?>(null) }

    val targetProvider = initialProviderId?.trim()?.lowercase()
    LaunchedEffect(initialSection, initialProviderId) {
        val target = settingsTarget(initialSection)
            ?: if (targetProvider != null && isProviderAvailable(targetProvider)) {
                SettingsTarget(SettingsSection.Connections, SettingsItemKeys.Provider)
            } else {
                null
            }
        if (target != null) {
            openSectionName = target.section.name
            pendingScrollKey = target.itemKey
        }
        if (targetProvider != null && isProviderAvailable(targetProvider) &&
            vm.selectedProvider.value != targetProvider
        ) {
            vm.selectProvider(targetProvider)
        }
    }
    LaunchedEffect(openSection, pendingScrollKey) {
        val key = pendingScrollKey ?: return@LaunchedEffect
        // Let the newly opened group compose before jumping to its item.
        withFrameNanos { }
        val index = settingsItemKeys(openSection).indexOf(key)
        if (index >= 0) listState.scrollToItem(index)
        pendingScrollKey = null
    }

    fun requestLeave(target: LeaveTarget) {
        if (vm.hasUnsavedChanges) {
            pendingLeave = target
        } else {
            when (target) {
                LeaveTarget.Back -> onBack()
                LeaveTarget.Skills -> onOpenSkills()
            }
        }
    }
    BackHandler { requestLeave(LeaveTarget.Back) }

    GlassScaffold(
        topBar = {
            GlassTopAppBar(
                title = { ChromeTitle("Settings") },
                navigationIcon = {
                    IconButton(onClick = { requestLeave(LeaveTarget.Back) }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .imePadding()
                .imeNestedScroll(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = padding.calculateTopPadding() + 4.dp,
                bottom = padding.calculateBottomPadding() + 28.dp,
            ),
        ) {
            item(key = SettingsItemKeys.SectionAppearance) {
                SettingsSectionHeader(
                    section = SettingsSection.Appearance,
                    summary = if (glassEffects) {
                        "Glass effects are on: translucent vellum and blur."
                    } else {
                        "Glass effects are off: solid leather and parchment."
                    },
                    expanded = openSection == SettingsSection.Appearance,
                    onClick = {
                        openSectionName = if (openSection == SettingsSection.Appearance) {
                            null
                        } else {
                            SettingsSection.Appearance.name
                        }
                    },
                )
            }
            if (openSection == SettingsSection.Appearance) {
                item(key = SettingsItemKeys.Appearance) { AppearanceCard(vm) }
            }

            item(key = SettingsItemKeys.SectionReading) {
                SettingsSectionHeader(
                    section = SettingsSection.Reading,
                    summary = "Formula typesetting and when long conversations compact.",
                    expanded = openSection == SettingsSection.Reading,
                    onClick = {
                        openSectionName = if (openSection == SettingsSection.Reading) {
                            null
                        } else {
                            SettingsSection.Reading.name
                        }
                    },
                )
            }
            if (openSection == SettingsSection.Reading) {
                item(key = SettingsItemKeys.Reading) { ReadingCard(vm) }
            }

            item(key = SettingsItemKeys.SectionConnections) {
                val providerDirty = providerState.dirtyProviderIds().isNotEmpty()
                val summary = buildString {
                    append("Chat provider: ")
                    append(
                        if (isProviderAvailable(selectedProvider)) {
                            providerDisplayName(selectedProvider)
                        } else {
                            "choose one"
                        },
                    )
                    append(" · Calibre & Zotero")
                    if (providerDirty || serverState.isDirty) append(" · Unapplied changes")
                }
                SettingsSectionHeader(
                    section = SettingsSection.Connections,
                    summary = summary,
                    expanded = openSection == SettingsSection.Connections,
                    alert = providerDirty || serverState.isDirty,
                    onClick = {
                        openSectionName = if (openSection == SettingsSection.Connections) {
                            null
                        } else {
                            SettingsSection.Connections.name
                        }
                    },
                )
            }
            if (openSection == SettingsSection.Connections) {
                item(key = SettingsItemKeys.Provider) {
                    ProviderCard(
                        vm = vm,
                        selectedProvider = selectedProvider,
                        providerState = providerState,
                    )
                }
                item(key = SettingsItemKeys.Servers) {
                    ServerCard(vm = vm, state = serverState)
                }
            }

            item(key = SettingsItemKeys.SectionPrompts) {
                SettingsSectionHeader(
                    section = SettingsSection.Prompts,
                    summary = if (prompts.isEmpty()) {
                        "No prompts yet · Manage skills"
                    } else {
                        "${prompts.size} prompt${if (prompts.size == 1) "" else "s"} · Manage skills"
                    },
                    expanded = openSection == SettingsSection.Prompts,
                    onClick = {
                        openSectionName = if (openSection == SettingsSection.Prompts) {
                            null
                        } else {
                            SettingsSection.Prompts.name
                        }
                    },
                )
            }
            if (openSection == SettingsSection.Prompts) {
                item(key = SettingsItemKeys.Skills) {
                    SkillsCard(onOpenSkills = { requestLeave(LeaveTarget.Skills) })
                }
                item(key = SettingsItemKeys.Prompts) {
                    PromptsCard(
                        vm = vm,
                        prompts = prompts,
                        onAdd = {
                            if (prompts.size >= vm.maxSavedPrompts) {
                                vm.showPromptLimitNotice()
                            } else {
                                editingPrompt = null
                                showPromptDialog = true
                            }
                        },
                        onEdit = { prompt ->
                            editingPrompt = prompt
                            showPromptDialog = true
                        },
                        onDelete = { prompt -> pendingDeletePrompt = prompt },
                    )
                }
            }
        }
    }

    if (showPromptDialog) {
        PromptDialog(
            existing = editingPrompt,
            onDismiss = { showPromptDialog = false },
            onSave = { id, title, body ->
                showPromptDialog = false
                vm.savePrompt(id, title, body)
            },
        )
    }

    pendingDeletePrompt?.let { prompt ->
        GlassAlertDialog(
            onDismissRequest = { pendingDeletePrompt = null },
            title = { Text("Delete prompt?", style = MaterialTheme.typography.titleLarge) },
            text = {
                Text(
                    "“${prompt.title}” will be removed from your prompts. Conversations " +
                        "already started keep the prompt they began with.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                DestructiveTextButton(
                    text = "Delete prompt",
                    onClick = {
                        pendingDeletePrompt = null
                        vm.deletePrompt(prompt.id)
                    },
                )
            },
            dismissButton = {
                TextButton(
                    onClick = { pendingDeletePrompt = null },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Cancel") }
            },
        )
    }

    pendingLeave?.let { target ->
        GlassAlertDialog(
            onDismissRequest = { pendingLeave = null },
            title = { Text("Discard changes?", style = MaterialTheme.typography.titleLarge) },
            text = {
                Text(
                    "Your provider or server edits haven't been applied yet. Leaving now " +
                        "discards them.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                DestructiveTextButton(
                    text = "Discard & leave",
                    onClick = {
                        pendingLeave = null
                        vm.discardAllDrafts()
                        when (target) {
                            LeaveTarget.Back -> onBack()
                            LeaveTarget.Skills -> onOpenSkills()
                        }
                    },
                )
            },
            dismissButton = {
                TextButton(
                    onClick = { pendingLeave = null },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Keep editing") }
            },
        )
    }
}

@Composable
private fun SettingsSectionHeader(
    section: SettingsSection,
    summary: String,
    expanded: Boolean,
    onClick: () -> Unit,
    alert: Boolean = false,
) {
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = if (expanded) GlassTier.Vellum else GlassTier.Solid,
        shape = GlassShapes.card,
        onClick = onClick,
        contentPadding = PaddingValues(0.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 60.dp)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    section.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = palette.ink,
                )
                Text(
                    summary,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (alert) MaterialTheme.colorScheme.error else palette.inkMuted,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
            Spacer(modifier = Modifier.width(8.dp))
            Icon(
                imageVector = if (expanded) {
                    Icons.Default.KeyboardArrowUp
                } else {
                    Icons.Default.KeyboardArrowDown
                },
                contentDescription = if (expanded) {
                    "Collapse ${section.title}"
                } else {
                    "Expand ${section.title}"
                },
                tint = palette.inkAccent,
            )
        }
    }
}

/** The persisted glass layer switch: the one appearance control in this pass. */
@Composable
private fun AppearanceCard(vm: SettingsViewModel) {
    val enabled by vm.glassEffects.collectAsState()
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(16.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(12.dp))
                .toggleable(
                    value = enabled,
                    role = Role.Switch,
                    onValueChange = { vm.saveGlassEffects(it) },
                )
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    "Glass effects",
                    style = MaterialTheme.typography.titleMedium,
                    color = palette.ink,
                )
                Text(
                    "Glass effects — On: translucent vellum and blur. " +
                        "Off: solid leather/parchment.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
            Spacer(modifier = Modifier.width(12.dp))
            GlassSwitch(checked = enabled, onCheckedChange = null)
        }
    }
}

/** Formula typesetting and the compaction threshold, grouped as Reading & AI. */
@Composable
private fun ReadingCard(vm: SettingsViewModel) {
    val enabled by vm.mathRendering.collectAsState()
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .toggleable(
                        value = enabled,
                        role = Role.Switch,
                        onValueChange = { vm.saveMathRendering(it) },
                    )
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "Typeset formulas",
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.ink,
                    )
                    Text(
                        "Render LaTeX in conversations; off shows the raw source.",
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
                Spacer(modifier = Modifier.width(12.dp))
                GlassSwitch(checked = enabled, onCheckedChange = null)
            }
            GlassDivider()
            ThresholdField(vm)
        }
    }
}

@Composable
private fun ThresholdField(vm: SettingsViewModel) {
    val threshold by vm.compactionThreshold.collectAsState()
    val palette = LocalGlassColors.current
    var text by remember { mutableStateOf(threshold.toString()) }
    var focused by remember { mutableStateOf(false) }
    val error = compactionThresholdError(text)
    val parsed = parseCompactionThreshold(text)

    LaunchedEffect(threshold) {
        if (!focused && text.trim().toIntOrNull() != threshold) {
            text = threshold.toString()
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(
            "Compaction",
            style = MaterialTheme.typography.titleSmall,
            color = palette.ink,
        )
        GlassTextField(
            value = text,
            onValueChange = { text = it },
            label = "Compact conversations above (tokens)",
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier
                .fillMaxWidth()
                .onFocusChanged { state ->
                    if (focused && !state.isFocused) {
                        val value = parseCompactionThreshold(text)
                        if (value != null && value != threshold) {
                            vm.saveCompactionThreshold(value)
                        }
                    }
                    focused = state.isFocused
                },
        )
        if (error != null) {
            FieldError(error)
        } else {
            Text(
                "When a conversation reaches this many tokens, the next message folds older " +
                    "turns into a summary. Default 8000.",
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            GlassTonalButton(
                onClick = {
                    val value = parseCompactionThreshold(text)
                    if (value != null) {
                        vm.saveCompactionThreshold(value)
                        text = value.toString()
                    }
                },
                enabled = parsed != null && parsed != threshold,
                modifier = Modifier.heightIn(min = 48.dp),
                shape = GlassShapes.button,
            ) { Text("Apply limit") }
        }
    }
}

@Composable
private fun ProviderCard(
    vm: SettingsViewModel,
    selectedProvider: String,
    providerState: ProviderDraftState,
) {
    val palette = LocalGlassColors.current
    val draft = providerState.draftFor(selectedProvider)
    val available = isProviderAvailable(selectedProvider)
    val dirty = providerState.isDirty(selectedProvider)
    val otherDirty = (providerState.dirtyProviderIds() - selectedProvider).isNotEmpty()
    val errors = validateProvider(selectedProvider, draft)
    val isCloud = selectedProvider == ChatSettings.LECTURO
    val dirtyIds = providerState.dirtyProviderIds()

    var showProviderPicker by rememberSaveable { mutableStateOf(false) }
    var showErrors by rememberSaveable(selectedProvider) { mutableStateOf(false) }
    var showAdvanced by rememberSaveable(selectedProvider) { mutableStateOf(false) }
    var showModelPicker by rememberSaveable(selectedProvider) { mutableStateOf(false) }

    fun edit(transform: (ProviderDraft) -> ProviderDraft) {
        vm.editProviderDraft(selectedProvider, transform(draft))
    }

    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(
                "Chat provider",
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink,
            )

            GlassCard(
                modifier = Modifier.fillMaxWidth(),
                tier = GlassTier.Solid,
                shape = GlassShapes.input,
                onClick = { showProviderPicker = true },
                contentPadding = PaddingValues(0.dp),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            if (available) {
                                providerDisplayName(selectedProvider)
                            } else {
                                "${providerDisplayName(selectedProvider)} — not available"
                            },
                            style = MaterialTheme.typography.titleSmall,
                            color = palette.ink,
                        )
                        if (dirty) {
                            Text(
                                "Unapplied changes",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.error,
                            )
                        }
                    }
                    Text(
                        "Change",
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.inkAccent,
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Icon(
                        imageVector = Icons.Default.KeyboardArrowDown,
                        contentDescription = null,
                        tint = palette.inkAccent,
                    )
                }
            }

            if (!available) {
                GlassNotice(
                    text = "GitHub Copilot isn't available. Choose another provider to use chat.",
                    isError = true,
                )
                GlassTonalButton(
                    onClick = { showProviderPicker = true },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp),
                    shape = GlassShapes.button,
                ) { Text("Choose a provider") }
            } else {
                if (isCloud) {
                    ProviderBaseUrlField(
                        isCloud = true,
                        draft = draft,
                        errors = errors,
                        showErrors = showErrors,
                    ) { value ->
                        edit { it.copy(baseUrl = value) }
                    }
                    ProviderApiKeyField(
                        providerId = selectedProvider,
                        value = draft.apiKey,
                        error = errors.apiKey,
                        showError = showErrors,
                    ) { value -> edit { it.copy(apiKey = value) } }
                } else {
                    ProviderApiKeyField(
                        providerId = selectedProvider,
                        value = draft.apiKey,
                        error = errors.apiKey,
                        showError = showErrors,
                    ) { value -> edit { it.copy(apiKey = value) } }
                }

                AdvancedToggle(
                    expanded = showAdvanced,
                    summary = if (isCloud) {
                        "Model, image support, fetch models"
                    } else {
                        "Base URL, model, image support, fetch models"
                    },
                    onClick = { showAdvanced = !showAdvanced },
                )
                if (showAdvanced) {
                    if (!isCloud) {
                        ProviderBaseUrlField(
                            isCloud = false,
                            draft = draft,
                            errors = errors,
                            showErrors = showErrors,
                        ) { value ->
                            edit { it.copy(baseUrl = value) }
                        }
                    }
                    GlassTextField(
                        value = draft.model,
                        onValueChange = { value -> edit { it.copy(model = value) } },
                        label = if (isCloud) "Model (the relay decides)" else "Model (optional)",
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    VisionToggle(
                        vm = vm,
                        providerId = selectedProvider,
                        model = draft.model,
                    )
                    ModelFetchRow(
                        vm = vm,
                        providerId = selectedProvider,
                        draft = draft,
                        onChooseModels = { showModelPicker = true },
                    )
                }

                if (otherDirty) {
                    Text(
                        "Other providers have unapplied changes. Switch providers to review them.",
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted,
                    )
                }

                if (dirty) {
                    Text(
                        "Unapplied changes",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    GlassPrimaryButton(
                        onClick = {
                            showErrors = true
                            if (errors.isValid) {
                                vm.saveProvider()
                            } else if (!isCloud && errors.baseUrl != null) {
                                // The address lives in the collapsed group; reveal
                                // the field the validation is pointing at.
                                showAdvanced = true
                            }
                        },
                        enabled = dirty,
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp),
                        shape = GlassShapes.button,
                    ) { Text("Save provider") }
                    GlassTonalButton(
                        onClick = {
                            showErrors = false
                            vm.discardProviderDraft(selectedProvider)
                        },
                        enabled = dirty,
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp),
                        shape = GlassShapes.button,
                    ) { Text("Discard") }
                }
                vm.providerNotice?.let { notice ->
                    InlineStatus(
                        notice = notice,
                        onDismiss = vm::dismissProviderNotice,
                    )
                }
            }
        }
    }

    if (showProviderPicker) {
        ProviderPickerDialog(
            selectedProvider = selectedProvider,
            dirtyProviderIds = dirtyIds,
            onDismiss = { showProviderPicker = false },
            onSelect = { id ->
                showProviderPicker = false
                if (id != selectedProvider) {
                    showErrors = false
                    vm.selectProvider(id)
                }
            },
        )
    }

    if (showModelPicker) {
        ModelPickerDialog(
            models = vm.availableModels.orEmpty(),
            onDismiss = { showModelPicker = false },
            onSelect = { modelId ->
                edit { current -> current.copy(model = modelId) }
                showModelPicker = false
            },
        )
    }
}

@Composable
private fun ProviderBaseUrlField(
    isCloud: Boolean,
    draft: ProviderDraft,
    errors: ProviderFieldErrors,
    showErrors: Boolean,
    onChange: (String) -> Unit,
) {
    GlassTextField(
        value = draft.baseUrl,
        onValueChange = onChange,
        label = if (isCloud) "Relay address" else "Base URL (optional)",
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
        modifier = Modifier.fillMaxWidth(),
    )
    val error = errors.baseUrl
    if (error != null && (showErrors || draft.baseUrl.isNotBlank())) {
        FieldError(error)
    }
}

@Composable
private fun ProviderApiKeyField(
    providerId: String,
    value: String,
    error: String?,
    showError: Boolean,
    onChange: (String) -> Unit,
) {
    val isCloud = providerId == ChatSettings.LECTURO
    GlassTextField(
        value = value,
        onValueChange = onChange,
        label = if (isCloud) {
            "API key (optional — this device's id is used)"
        } else {
            "API key"
        },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
        modifier = Modifier.fillMaxWidth(),
    )
    if (error != null && showError) FieldError(error)
}

@Composable
private fun AdvancedToggle(
    expanded: Boolean,
    summary: String,
    onClick: () -> Unit,
) {
    val palette = LocalGlassColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                "Advanced settings",
                style = MaterialTheme.typography.titleSmall,
                color = palette.ink,
            )
            Text(
                summary,
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
            )
        }
        Spacer(modifier = Modifier.width(8.dp))
        Icon(
            imageVector = if (expanded) {
                Icons.Default.KeyboardArrowUp
            } else {
                Icons.Default.KeyboardArrowDown
            },
            contentDescription = if (expanded) {
                "Collapse advanced settings"
            } else {
                "Expand advanced settings"
            },
            tint = palette.inkAccent,
        )
    }
}

@Composable
private fun ModelFetchRow(
    vm: SettingsViewModel,
    providerId: String,
    draft: ProviderDraft,
    onChooseModels: () -> Unit,
) {
    val palette = LocalGlassColors.current
    val isCloud = providerId == ChatSettings.LECTURO
    val hasFetchTarget = if (isCloud) {
        draft.baseUrl.isNotBlank() && urlError(draft.baseUrl, "Relay address") == null
    } else {
        draft.apiKey.isNotBlank()
    }
    val canFetch = hasFetchTarget && !vm.modelsLoading
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(
                onClick = { vm.fetchModels(providerId, draft.baseUrl, draft.apiKey) },
                enabled = canFetch,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text(if (vm.modelsLoading) "Fetching models…" else "Fetch model list") }
            vm.availableModels?.let { models ->
                if (models.isNotEmpty()) {
                    TextButton(
                        onClick = onChooseModels,
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text("Choose (${models.size})") }
                }
            }
        }
        if (vm.availableModels?.isEmpty() == true && vm.modelsError == null) {
            Text(
                "The provider listed no models. Type a model name above.",
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
            )
        }
        vm.modelsError?.let { message ->
            InlineStatus(
                notice = SettingsNotice(message, isError = true),
                onDismiss = vm::dismissModelsError,
                actionLabel = "Retry",
                onAction = { vm.fetchModels(providerId, draft.baseUrl, draft.apiKey) },
                actionEnabled = canFetch,
            )
        }
    }
}

/**
 * The image-input override for the selected provider and the model typed in
 * its field. The switch always shows the resolved verdict; the caption says
 * what the built-in default is, and an active override can be reset to it.
 */
@Composable
private fun VisionToggle(
    vm: SettingsViewModel,
    providerId: String,
    model: String,
) {
    val overrides by vm.visionOverrides.collectAsState()
    val palette = LocalGlassColors.current
    val modelId = model.trim().ifBlank { ChatSettings.defaultModel(providerId) }
    if (providerId == "copilot" || modelId.isBlank()) return
    val override = overrides[visionOverrideKey(providerId, modelId)]
    val resolved = supportsVision(providerId, modelId, overrides)
    val default = defaultSupportsVision(providerId, modelId)

    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(12.dp))
                .toggleable(
                    value = resolved,
                    role = Role.Switch,
                    onValueChange = { vm.setVisionOverride(providerId, modelId, it) },
                )
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    "Image support for $modelId",
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.ink,
                )
                Text(
                    "Default: ${if (default) "supported" else "not supported"}" +
                        if (override != null) {
                            " · Your override: ${if (resolved) "on" else "off"}"
                        } else {
                            ""
                        },
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                )
            }
            Spacer(modifier = Modifier.width(12.dp))
            GlassSwitch(checked = resolved, onCheckedChange = null)
        }
        if (override != null) {
            TextButton(
                onClick = { vm.setVisionOverride(providerId, modelId, null) },
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Reset to default (${if (default) "on" else "off"})") }
        }
    }
}

/** Filterable list of a provider's model catalog; tap one to fill the field. */
@Composable
private fun ModelPickerDialog(
    models: List<String>,
    onDismiss: () -> Unit,
    onSelect: (String) -> Unit,
) {
    val palette = LocalGlassColors.current
    var filter by remember { mutableStateOf("") }
    val shown = remember(models, filter) {
        if (filter.isBlank()) models
        else models.filter { it.contains(filter.trim(), ignoreCase = true) }
    }
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Select model", style = MaterialTheme.typography.titleLarge) },
        text = {
            Column {
                GlassTextField(
                    value = filter,
                    onValueChange = { filter = it },
                    label = "Filter",
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                LazyColumn(
                    modifier = Modifier
                        .padding(top = 8.dp)
                        .heightIn(max = 320.dp),
                ) {
                    items(shown, key = { it }) { id ->
                        Text(
                            text = id,
                            color = palette.ink,
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .clickable { onSelect(id) }
                                .padding(horizontal = 8.dp, vertical = 12.dp),
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Cancel") }
        },
    )
}

@Composable
private fun ProviderPickerDialog(
    selectedProvider: String,
    dirtyProviderIds: Set<String>,
    onDismiss: () -> Unit,
    onSelect: (String) -> Unit,
) {
    val palette = LocalGlassColors.current
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Choose chat provider", style = MaterialTheme.typography.titleLarge) },
        text = {
            LazyColumn(modifier = Modifier.heightIn(max = 360.dp)) {
                items(ALL_PROVIDER_IDS, key = { it }) { id ->
                    val available = isProviderAvailable(id)
                    val selected = selectedProvider == id && available
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 56.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .selectable(
                                selected = selected,
                                enabled = available,
                                role = Role.RadioButton,
                                onClick = { onSelect(id) },
                            )
                            .padding(vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected = selected,
                            onClick = null,
                            enabled = available,
                            colors = RadioButtonDefaults.colors(
                                selectedColor = palette.inkAccent,
                                unselectedColor = palette.inkMuted,
                            ),
                        )
                        Column(
                            modifier = Modifier
                                .weight(1f)
                                .padding(start = 8.dp),
                        ) {
                            Text(
                                providerDisplayName(id),
                                style = MaterialTheme.typography.bodyLarge,
                                color = if (available) palette.ink else palette.inkMuted,
                            )
                            when {
                                !available -> Text(
                                    "Not available — no public chat API.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = palette.inkMuted,
                                )
                                id in dirtyProviderIds -> Text(
                                    "Unapplied changes",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Cancel") }
        },
    )
}

@Composable
private fun ServerCard(
    vm: SettingsViewModel,
    state: ServerDraftState,
) {
    val palette = LocalGlassColors.current
    val draft = state.draft
    val errors = validateServers(draft)
    val dirty = state.isDirty
    var showErrors by rememberSaveable { mutableStateOf(false) }
    var showClearConfirm by remember { mutableStateOf(false) }

    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                "Calibre & Zotero",
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink,
            )
            Text(
                "Connect remote libraries to browse and download documents.",
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
            )
            GlassTextField(
                value = draft.calibreUrl,
                onValueChange = { vm.editServerDraft(draft.copy(calibreUrl = it)) },
                label = "Calibre Content Server URL",
                placeholder = "http://192.168.1.10:8080",
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                modifier = Modifier.fillMaxWidth(),
            )
            errors.calibreUrl
                ?.takeIf { showErrors || draft.calibreUrl.isNotBlank() }
                ?.let { FieldError(it) }
            GlassTextField(
                value = draft.zoteroUserId,
                onValueChange = { vm.editServerDraft(draft.copy(zoteroUserId = it)) },
                label = "Zotero user ID",
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            errors.zoteroUserId
                ?.takeIf { showErrors }
                ?.let { FieldError(it) }
            GlassTextField(
                value = draft.zoteroApiKey,
                onValueChange = { vm.editServerDraft(draft.copy(zoteroApiKey = it)) },
                label = "Zotero API key",
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.fillMaxWidth(),
            )
            errors.zoteroApiKey
                ?.takeIf { showErrors }
                ?.let { FieldError(it) }
            GlassTextField(
                value = draft.zoteroApiBase,
                onValueChange = { vm.editServerDraft(draft.copy(zoteroApiBase = it)) },
                label = "Zotero API base (optional)",
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                modifier = Modifier.fillMaxWidth(),
            )
            errors.zoteroApiBase
                ?.takeIf { showErrors || draft.zoteroApiBase.isNotBlank() }
                ?.let { FieldError(it) }

            if (dirty) {
                Text(
                    "Unapplied changes",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.error,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GlassPrimaryButton(
                    onClick = {
                        showErrors = true
                        if (errors.isValid) {
                            if (state.clearsAllConfigured) {
                                showClearConfirm = true
                            } else {
                                vm.saveServers()
                            }
                        }
                    },
                    enabled = dirty,
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp),
                    shape = GlassShapes.button,
                ) { Text("Save servers") }
                GlassTonalButton(
                    onClick = {
                        showErrors = false
                        vm.discardServerDraft()
                    },
                    enabled = dirty,
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp),
                    shape = GlassShapes.button,
                ) { Text("Discard") }
            }
            vm.serverNotice?.let { notice ->
                InlineStatus(
                    notice = notice,
                    onDismiss = vm::dismissServerNotice,
                )
            }
        }
    }

    if (showClearConfirm) {
        GlassAlertDialog(
            onDismissRequest = { showClearConfirm = false },
            title = { Text("Clear server settings?", style = MaterialTheme.typography.titleLarge) },
            text = {
                Text(
                    "This removes your Calibre address and Zotero credentials from this device. " +
                        "Remote libraries stop working until you add them again.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                DestructiveTextButton(
                    text = "Clear settings",
                    onClick = {
                        showClearConfirm = false
                        vm.saveServers()
                    },
                )
            },
            dismissButton = {
                TextButton(
                    onClick = { showClearConfirm = false },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Cancel") }
            },
        )
    }
}

@Composable
private fun SkillsCard(onOpenSkills: () -> Unit) {
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                "Skills",
                style = MaterialTheme.typography.titleMedium,
                color = palette.ink,
            )
            Text(
                "Install skills from a catalog and apply them to your documents. " +
                    "Run results appear as insights on the document.",
                style = MaterialTheme.typography.bodySmall,
                color = palette.inkMuted,
            )
            GlassTonalButton(
                onClick = onOpenSkills,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp),
                shape = GlassShapes.button,
            ) { Text("Manage skills") }
        }
    }
}

@Composable
private fun PromptsCard(
    vm: SettingsViewModel,
    prompts: List<Prompt>,
    onAdd: () -> Unit,
    onEdit: (Prompt) -> Unit,
    onDelete: (Prompt) -> Unit,
) {
    val palette = LocalGlassColors.current
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        GlassCard(
            modifier = Modifier.fillMaxWidth(),
            contentPadding = PaddingValues(16.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "Prompts",
                            style = MaterialTheme.typography.titleMedium,
                            color = palette.ink,
                        )
                        Text(
                            "A prompt can be sent as the system prompt of a conversation and " +
                                "appears as a composer chip. Up to ${vm.maxSavedPrompts} prompts.",
                            style = MaterialTheme.typography.bodySmall,
                            color = palette.inkMuted,
                        )
                    }
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        "${prompts.size}/${vm.maxSavedPrompts}",
                        style = MaterialTheme.typography.labelMedium,
                        color = palette.inkMuted,
                    )
                }
                GlassTonalButton(
                    onClick = onAdd,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp),
                    shape = GlassShapes.button,
                ) {
                    Icon(
                        imageVector = Icons.Default.Add,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Add prompt")
                }
                vm.promptsNotice?.let { notice ->
                    InlineStatus(
                        notice = notice,
                        onDismiss = vm::dismissPromptsNotice,
                    )
                }
            }
        }
        if (prompts.isEmpty()) {
            GlassCard(
                modifier = Modifier.fillMaxWidth(),
                contentPadding = PaddingValues(16.dp),
            ) {
                Text(
                    "No prompts yet. A prompt becomes the system prompt of a conversation.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                )
            }
        } else {
            prompts.forEach { prompt ->
                PromptRow(
                    prompt = prompt,
                    onEdit = { onEdit(prompt) },
                    onDelete = { onDelete(prompt) },
                )
            }
        }
    }
}

@Composable
private fun PromptRow(
    prompt: Prompt,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        contentPadding = PaddingValues(0.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 64.dp)
                .padding(start = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .padding(vertical = 10.dp),
            ) {
                Text(
                    prompt.title,
                    style = MaterialTheme.typography.titleSmall,
                    color = palette.ink,
                )
                Text(
                    prompt.body.take(80),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(onClick = onEdit) {
                Icon(
                    imageVector = Icons.Default.Edit,
                    contentDescription = "Edit ${prompt.title}",
                    tint = palette.inkMuted,
                )
            }
            IconButton(onClick = onDelete) {
                Icon(
                    imageVector = Icons.Default.Delete,
                    contentDescription = "Delete ${prompt.title}",
                    tint = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun PromptDialog(
    existing: Prompt?,
    onDismiss: () -> Unit,
    onSave: (String?, String, String) -> Unit,
) {
    var title by remember { mutableStateOf(existing?.title ?: "") }
    var body by remember { mutableStateOf(existing?.body ?: "") }
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                if (existing == null) "New prompt" else "Edit prompt",
                style = MaterialTheme.typography.titleLarge,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                GlassTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = "Title",
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                GlassTextField(
                    value = body,
                    onValueChange = { body = it },
                    label = "Prompt text",
                    minLines = 4,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (title.isBlank() || body.isBlank()) {
                    Text(
                        "Add both a title and prompt text to save this prompt.",
                        style = MaterialTheme.typography.bodySmall,
                        color = LocalGlassColors.current.inkMuted,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onSave(existing?.id, title, body) },
                enabled = title.isNotBlank() && body.isNotBlank(),
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Save prompt") }
        },
        dismissButton = {
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Cancel") }
        },
    )
}

/** A plain-language inline status with a 48dp Dismiss and optional action. */
@Composable
private fun InlineStatus(
    notice: SettingsNotice,
    onDismiss: () -> Unit,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
    actionEnabled: Boolean = true,
) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        GlassNotice(text = notice.text, isError = notice.isError)
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (actionLabel != null && onAction != null) {
                TextButton(
                    onClick = onAction,
                    enabled = actionEnabled,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text(actionLabel) }
            }
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Dismiss") }
        }
    }
}

@Composable
private fun FieldError(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.error,
        modifier = Modifier.padding(start = 4.dp),
    )
}

/** A destructive dialog action: error-coloured and still a full 48dp target. */
@Composable
private fun DestructiveTextButton(
    text: String,
    onClick: () -> Unit,
    enabled: Boolean = true,
) {
    TextButton(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.heightIn(min = 48.dp),
        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
    ) { Text(text) }
}
