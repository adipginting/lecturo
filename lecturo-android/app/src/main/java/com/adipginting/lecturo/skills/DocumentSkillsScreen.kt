package com.adipginting.lecturo.skills

import android.app.Application
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.adipginting.lecturo.AppContainer
import com.adipginting.lecturo.domain.library.DocumentFormat
import com.adipginting.lecturo.domain.shared.DocumentId
import com.adipginting.lecturo.domain.skills.Insight
import com.adipginting.lecturo.domain.skills.Skill
import com.adipginting.lecturo.domain.skills.Skills
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.DeskSectionHeader
import com.adipginting.lecturo.ui.theme.GlassCard
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassNotice
import com.adipginting.lecturo.ui.theme.GlassParchmentCard
import com.adipginting.lecturo.ui.theme.GlassPrimaryButton
import com.adipginting.lecturo.ui.theme.GlassScaffold
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassSwitch
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.Skills as SkillsIcon
import com.adipginting.lecturo.util.MarkdownText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/**
 * The skills a document has applied, run on demand, and what each run produced.
 * A run reads the document's own text, so only EPUBs can run for now.
 */
class DocumentSkillsViewModel(app: Application, private val docId: String) : AndroidViewModel(app) {
    private val skills: Skills = AppContainer.skills(app)
    private val runner = SkillRun(app)
    private val documents = AppContainer.documents(app)

    val installed: StateFlow<List<Skill>> = skills.observeInstalled()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    val applied: StateFlow<Set<String>> = skills.observeApplied(docId)
        .map { it.toSet() }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptySet())

    val insights: StateFlow<List<Insight>> = skills.observeRuns(docId)
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    /** Null until the document row has loaded. */
    var documentFormat by mutableStateOf<DocumentFormat?>(null)
        private set

    /** Runs read EPUB text only; the Run button explains this before it is tapped. */
    val canRun: Boolean get() = documentFormat == DocumentFormat.Epub

    /** The skill id currently running, if any. */
    var running by mutableStateOf<String?>(null)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    var failedSkill by mutableStateOf<Skill?>(null)
        private set

    init {
        viewModelScope.launch { runCatching { skills.ensureStarters() } }
        viewModelScope.launch {
            documentFormat = runCatching { documents.get(DocumentId(docId))?.format }.getOrNull()
        }
    }

    fun toggle(skill: Skill) {
        viewModelScope.launch {
            try {
                if (applied.value.contains(skill.id)) skills.unapply(docId, skill.id)
                else skills.apply(docId, skill.id)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = "Couldn't update that skill on this document. Try again."
            }
        }
    }

    fun run(skill: Skill) {
        if (running != null) return
        if (!canRun) {
            error = SKILL_NEEDS_SELECTABLE_TEXT
            failedSkill = null
            return
        }
        viewModelScope.launch {
            running = skill.id
            error = null
            failedSkill = null
            try {
                runner.run(docId, skill)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = skillRunErrorCopy(e)
                failedSkill = skill
            } finally {
                running = null
            }
        }
    }

    fun retry() {
        val skill = failedSkill ?: return
        run(skill)
    }

    fun dismissError() {
        error = null
        failedSkill = null
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DocumentSkillsScreen(
    docId: String,
    onBack: () -> Unit,
    onOpenSkills: (() -> Unit)? = null,
    vm: DocumentSkillsViewModel = viewModel(
        key = "skills-$docId",
        factory = viewModelFactory {
            initializer {
                val app = this[ViewModelProvider.AndroidViewModelFactory.APPLICATION_KEY]!!
                DocumentSkillsViewModel(app, docId)
            }
        },
    ),
) {
    var showManageSkills by rememberSaveable { mutableStateOf(false) }
    if (showManageSkills) {
        SkillsScreen(onBack = { showManageSkills = false })
        return
    }

    val skills by vm.installed.collectAsState()
    val applied by vm.applied.collectAsState()
    val insights by vm.insights.collectAsState()
    val canRun = vm.canRun
    val errorMessage = vm.error
    val canRetry = vm.failedSkill != null
    val openManageSkills = {
        if (onOpenSkills != null) onOpenSkills() else showManageSkills = true
    }

    GlassScaffold(
        topBar = {
            GlassTopAppBar(
                title = { ChromeTitle("Skills & insights") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = padding.calculateTopPadding() + 4.dp,
                bottom = padding.calculateBottomPadding() + 28.dp,
            ),
        ) {
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DeskSectionHeader("Apply skills", modifier = Modifier.weight(1f))
                    TextButton(
                        onClick = openManageSkills,
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text("Manage skills") }
                }
            }
            if (skills.isEmpty()) {
                item {
                    Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                        GlassEmptyState(
                            icon = Icons.Filled.SkillsIcon,
                            title = "No skills installed",
                            message = "Install a skills catalog to apply skills to this document.",
                            modifier = Modifier
                                .widthIn(max = 460.dp)
                                .fillMaxWidth(),
                            action = {
                                GlassPrimaryButton(
                                    onClick = openManageSkills,
                                    modifier = Modifier.heightIn(min = 48.dp),
                                    shape = GlassShapes.button,
                                ) { Text("Manage skills") }
                            },
                        )
                    }
                }
            } else {
                items(skills, key = { it.id }) { skill ->
                    SkillToggleRow(
                        skill = skill,
                        applied = applied.contains(skill.id),
                        running = vm.running == skill.id,
                        canRun = canRun,
                        onToggle = { vm.toggle(skill) },
                        onRun = { vm.run(skill) },
                    )
                }
            }
            errorMessage?.let { message ->
                item {
                    Column {
                        GlassNotice(
                            text = message,
                            isError = true,
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.End,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (canRetry) {
                                TextButton(
                                    onClick = { vm.retry() },
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) { Text("Retry") }
                            }
                            TextButton(
                                onClick = { vm.dismissError() },
                                modifier = Modifier.heightIn(min = 48.dp),
                            ) { Text("Dismiss") }
                        }
                    }
                }
            }
            item { DeskSectionHeader("Insights") }
            if (insights.isEmpty()) {
                item {
                    Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                        GlassEmptyState(
                            icon = Icons.Filled.SkillsIcon,
                            title = "No insights yet",
                            message = if (canRun) {
                                "Apply a skill, then run it on this document."
                            } else {
                                "Apply a skill. Running skills needs an EPUB with selectable text."
                            },
                            modifier = Modifier
                                .widthIn(max = 460.dp)
                                .fillMaxWidth(),
                        )
                    }
                }
            } else {
                items(insights, key = { it.id }) { insight -> InsightCard(insight) }
            }
        }
    }
}

@Composable
private fun SkillToggleRow(
    skill: Skill,
    applied: Boolean,
    running: Boolean,
    canRun: Boolean,
    onToggle: () -> Unit,
    onRun: () -> Unit,
) {
    val palette = LocalGlassColors.current
    GlassCard(
        modifier = Modifier.fillMaxWidth(),
        tier = GlassTier.Solid,
        shape = GlassShapes.card,
        contentPadding = PaddingValues(16.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .toggleable(
                        value = applied,
                        enabled = !running,
                        role = Role.Switch,
                        onValueChange = { onToggle() },
                    )
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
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
                }
                Spacer(modifier = Modifier.width(8.dp))
                GlassSwitch(checked = applied, onCheckedChange = null, enabled = !running)
            }
            if (applied) {
                GlassPrimaryButton(
                    onClick = onRun,
                    enabled = canRun && !running,
                    shape = GlassShapes.button,
                    modifier = Modifier.heightIn(min = 48.dp),
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                ) {
                    if (running) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                            color = palette.onWax,
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text("Running…")
                    } else {
                        Text("Run")
                    }
                }
                if (!canRun) {
                    Text(
                        "Running a skill needs an EPUB with selectable text. PDFs aren't " +
                            "supported yet.",
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted,
                    )
                }
            }
        }
    }
}

@Composable
private fun InsightCard(insight: Insight) {
    val palette = LocalGlassColors.current
    GlassParchmentCard(
        modifier = Modifier.fillMaxWidth(),
        shape = GlassShapes.card,
        fillTop = palette.summaryFill,
        fillBottom = palette.summaryFill,
        contentPadding = PaddingValues(16.dp),
    ) {
        Text(
            text = when (insight.status) {
                Insight.Status.Running -> "Running…"
                Insight.Status.Done -> "Done"
                Insight.Status.Failed -> "Failed"
            },
            style = MaterialTheme.typography.labelLarge,
            color = when (insight.status) {
                Insight.Status.Failed -> MaterialTheme.colorScheme.error
                else -> palette.auxInk
            },
        )
        insight.result?.let {
            MarkdownText(
                markdown = it,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
        insight.error?.let { raw ->
            Text(
                text = storedSkillErrorCopy(raw),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}
