package com.adipginting.lecturo.skills

import android.app.Application
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imeNestedScroll
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.domain.skills.Skill
import com.adipginting.lecturo.domain.skills.Skills
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.DeskSectionHeader
import com.adipginting.lecturo.ui.theme.GlassAlertDialog
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassPrimaryButton
import com.adipginting.lecturo.ui.theme.GlassScaffold
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTextField
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.Skills as SkillsIcon
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/**
 * The installed skills, and where more come from. Installing is the whole
 * surface for now: a skill runs against a document once its text can be read.
 */
class SkillsViewModel(app: Application) : AndroidViewModel(app) {
    private val skills: Skills = AppContainer.skills(app)

    val installed: StateFlow<List<Skill>> = skills.observeInstalled()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** Plain-language failure for the last install or uninstall; dismissible. */
    var error by mutableStateOf<String?>(null)
        private set
    var installing by mutableStateOf(false)
        private set
    var notice by mutableStateOf<String?>(null)
        private set

    init {
        viewModelScope.launch { runCatching { skills.ensureStarters() } }
    }

    /** Fetches a catalog and installs every manifest that is runnable. */
    fun install(catalogUrl: String) {
        val url = catalogUrl.trim()
        if (installing) return
        val problem = catalogUrlError(url)
        if (problem != null) {
            notice = null
            error = problem
            return
        }
        viewModelScope.launch {
            installing = true
            error = null
            notice = null
            try {
                val usable = SkillCatalog.fetch(url)
                    .mapNotNull { it.toSkill(url) }
                usable.forEach { skills.install(it) }
                notice = when (usable.size) {
                    0 -> "No skills in that catalog could be installed. " +
                        "Check that it lists skills with a template."
                    1 -> "Installed 1 skill."
                    else -> "Installed ${usable.size} skills."
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = catalogInstallErrorCopy(e)
            } finally {
                installing = false
            }
        }
    }

    fun uninstall(id: String) {
        viewModelScope.launch {
            try {
                skills.uninstall(id)
                error = null
                notice = "Skill uninstalled."
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                notice = null
                error = "Couldn't uninstall that skill. Try again."
            }
        }
    }

    fun dismissError() {
        error = null
    }

    fun dismissNotice() {
        notice = null
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SkillsScreen(onBack: () -> Unit, vm: SkillsViewModel = viewModel()) {
    val skills by vm.installed.collectAsState()
    var catalogUrl by rememberSaveable { mutableStateOf("") }
    var pendingUninstall by remember { mutableStateOf<Skill?>(null) }
    val palette = LocalGlassColors.current
    val urlProblem = if (catalogUrl.isBlank()) null else catalogUrlError(catalogUrl)

    BackHandler { onBack() }

    GlassScaffold(
        topBar = {
            GlassTopAppBar(
                title = { ChromeTitle("Skills") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .imePadding()
                .imeNestedScroll(),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = padding.calculateTopPadding() + 4.dp,
                bottom = padding.calculateBottomPadding() + 28.dp,
            ),
        ) {
            item { DeskSectionHeader("Install from a catalog") }
            item {
                GlassCard(
                    modifier = Modifier.fillMaxWidth(),
                    contentPadding = PaddingValues(16.dp),
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            "Install skills from a catalog URL. Installed skills can be applied " +
                                "to your documents.",
                            style = MaterialTheme.typography.bodySmall,
                            color = palette.inkMuted,
                        )
                        GlassTextField(
                            value = catalogUrl,
                            onValueChange = {
                                catalogUrl = it
                                if (vm.error != null) vm.dismissError()
                            },
                            label = "Catalog URL",
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        urlProblem?.let { problem ->
                            Text(
                                problem,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.error,
                                modifier = Modifier.padding(start = 4.dp),
                            )
                        }
                        GlassPrimaryButton(
                            onClick = { vm.install(catalogUrl) },
                            enabled = !vm.installing && catalogUrl.isNotBlank() && urlProblem == null,
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 48.dp),
                            shape = GlassShapes.button,
                        ) {
                            if (vm.installing) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(18.dp),
                                    strokeWidth = 2.dp,
                                    color = palette.onWax,
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                            }
                            Text(if (vm.installing) "Installing…" else "Install skills")
                        }
                        vm.error?.let { message ->
                            InlineStatus(
                                text = message,
                                isError = true,
                                onDismiss = vm::dismissError,
                                actionLabel = "Retry",
                                onAction = { vm.install(catalogUrl) },
                                actionEnabled = !vm.installing &&
                                    catalogUrl.isNotBlank() && urlProblem == null,
                            )
                        }
                        vm.notice?.let { message ->
                            InlineStatus(
                                text = message,
                                isError = false,
                                onDismiss = vm::dismissNotice,
                            )
                        }
                    }
                }
            }
            item { DeskSectionHeader("Installed") }
            if (skills.isEmpty()) {
                item {
                    Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                        GlassEmptyState(
                            icon = Icons.Filled.SkillsIcon,
                            title = "No skills installed",
                            message = "Add a catalog above to install skills for your documents.",
                            modifier = Modifier
                                .widthIn(max = 460.dp)
                                .fillMaxWidth(),
                        )
                    }
                }
            } else {
                items(skills, key = { it.id }) { skill ->
                    SkillRow(skill = skill, onUninstall = { pendingUninstall = skill })
                }
            }
        }
    }

    pendingUninstall?.let { skill ->
        GlassAlertDialog(
            onDismissRequest = { pendingUninstall = null },
            title = { Text("Uninstall skill?", style = MaterialTheme.typography.titleLarge) },
            text = {
                Text(
                    "“${skill.name}” will be removed from your installed skills. Insights " +
                        "already on your documents stay, and you can reinstall it from a " +
                        "catalog later.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                DestructiveTextButton(
                    text = "Uninstall skill",
                    onClick = {
                        pendingUninstall = null
                        vm.uninstall(skill.id)
                    },
                )
            },
            dismissButton = {
                TextButton(
                    onClick = { pendingUninstall = null },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Cancel") }
            },
        )
    }
}

@Composable
private fun SkillRow(skill: Skill, onUninstall: () -> Unit) {
    val palette = LocalGlassColors.current
    val meta = listOfNotNull(
        skill.author?.takeIf { it.isNotBlank() },
        skillScopeLabel(skill.scope),
        skill.version.takeIf { it.isNotBlank() }?.let { "v$it" },
    ).joinToString(" · ")
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        contentPadding = PaddingValues(0.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 72.dp)
                .padding(start = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .padding(vertical = 12.dp),
            ) {
                Text(
                    skill.name,
                    style = MaterialTheme.typography.titleMedium,
                    color = palette.ink,
                )
                if (skill.description.isNotBlank()) {
                    Text(
                        skill.description,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkMuted,
                    )
                }
                if (meta.isNotBlank()) {
                    Text(
                        meta,
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
            IconButton(onClick = onUninstall) {
                Icon(
                    imageVector = Icons.Default.Delete,
                    contentDescription = "Uninstall ${skill.name}",
                    tint = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

/** A plain-language inline status with a 48dp Dismiss and optional action. */
@Composable
private fun InlineStatus(
    text: String,
    isError: Boolean,
    onDismiss: () -> Unit,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
    actionEnabled: Boolean = true,
) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        GlassNotice(text = text, isError = isError)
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
