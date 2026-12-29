package com.adipginting.lecturo.reader

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.BottomSheetScaffold
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberBottomSheetScaffoldState
import androidx.compose.material3.rememberStandardBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.adipginting.lecturo.chat.ChatSending
import com.adipginting.lecturo.chat.ProviderOption
import com.adipginting.lecturo.chat.providerDisplayName
import com.adipginting.lecturo.domain.reading.ReaderChatTarget
import com.adipginting.lecturo.domain.reading.readerChatTarget
import com.adipginting.lecturo.ui.theme.Chats
import com.adipginting.lecturo.ui.theme.ChromeTitle
import com.adipginting.lecturo.ui.theme.GlassAlertDialog
import com.adipginting.lecturo.ui.theme.GlassEmptyState
import com.adipginting.lecturo.ui.theme.GlassLoadingIndicator
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTonalButton
import com.adipginting.lecturo.ui.theme.GlassTopAppBar
import com.adipginting.lecturo.ui.theme.GlassTooltipButton
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.LocalGlassEnabled
import com.adipginting.lecturo.ui.theme.glassSurface
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ReaderScreen(
    docId: String,
    onBack: () -> Unit,
    onOpenSkills: () -> Unit = {},
    onOpenSettings: (String) -> Unit = {},
) {
    val vm: ReaderViewModel = viewModel(
        key = "reader-$docId",
        factory = viewModelFactory {
            initializer {
                val app = this[ViewModelProvider.AndroidViewModelFactory.APPLICATION_KEY]!!
                ReaderViewModel(app, docId)
            }
        },
    )
    val state = vm.uiState
    val activeChat by vm.activeChat.collectAsState()
    val draftChat by vm.draftChat.collectAsState()
    val context = LocalContext.current
    val appearanceStore = remember(context) { ReadingAppearanceStore(context) }
    val appearance = appearanceStore.appearance
    var showModelPicker by remember { mutableStateOf(false) }
    var showToc by remember { mutableStateOf(false) }
    var showOverflow by remember { mutableStateOf(false) }
    var showAppearance by remember { mutableStateOf(false) }
    var visionBlocked by remember { mutableStateOf(false) }
    var epubHandle by remember { mutableStateOf<EpubReaderHandle?>(null) }
    val panel = rememberSaveable(
        saver = Saver(
            save = { it.snapshot() },
            restore = { ReaderPanelState(ReaderPanelState.restore(it)) },
        ),
    ) { ReaderPanelState() }
    var capturing by remember { mutableStateOf(false) }
    var captureOrigin by remember { mutableStateOf(IntOffset.Zero) }
    var captureSize by remember { mutableStateOf(IntSize.Zero) }
    var selectionActive by remember { mutableStateOf(false) }
    var clearSelection by remember { mutableStateOf<(() -> Unit)?>(null) }
    val palette = LocalGlassColors.current
    val glassEnabled = LocalGlassEnabled.current

    // A selected passage is the innermost thing back can dismiss: it goes before
    // the panel, before crop mode, and long before leaving the document.
    BackHandler(enabled = selectionActive) {
        clearSelection?.invoke()
        selectionActive = false
    }
    // The sheet is not modal, so it does not take the back gesture with it.
    BackHandler(enabled = panel.isOpen) { panel.collapse() }
    // Cropping is a mode of its own; back leaves it without a file written.
    BackHandler(enabled = capturing) { capturing = false }

    // The standard sheet state, with Hidden kept as an anchor: the peek height
    // is zero, so both collapsed anchors — Hidden and the zero-height partial —
    // mean "put away". The state's default skips Hidden — a standard sheet
    // normally cannot be dismissed that way — and `hide()` throws on a state
    // that skips it.
    val scaffoldState = rememberBottomSheetScaffoldState(
        bottomSheetState = rememberStandardBottomSheetState(
            initialValue = SheetValue.Hidden,
            skipHiddenState = false,
        ),
    )
    var movingByUs by remember { mutableStateOf(false) }
    LaunchedEffect(panel.isOpen) {
        movingByUs = true
        if (panel.isOpen) {
            scaffoldState.bottomSheetState.expand()
        } else {
            scaffoldState.bottomSheetState.hide()
        }
        movingByUs = false
    }
    // A sheet that settled somewhere other than where we sent it was dragged,
    // and a drag to either zero-height anchor is the panel being put away.
    LaunchedEffect(
        scaffoldState.bottomSheetState.currentValue,
        scaffoldState.bottomSheetState.targetValue,
    ) {
        val sheet = scaffoldState.bottomSheetState
        if (movingByUs || sheet.currentValue != sheet.targetValue) return@LaunchedEffect
        when {
            panel.isOpen && sheet.currentValue != SheetValue.Expanded -> panel.collapse()
            !panel.isOpen && sheet.currentValue == SheetValue.Expanded -> panel.openChats()
        }
    }

    /** Makes a draft from an excerpt and shows its composer, still over the page. */
    fun askAbout(text: String) {
        vm.createDraft(text = text) { id -> panel.openDraft(id) }
    }

    /** Opens crop mode, or explains why the selected model cannot take a picture. */
    fun startScreenshotCapture() {
        if (!vm.visionSupported) {
            visionBlocked = true
            return
        }
        capturing = true
    }

    /**
     * Copies the confirmed rectangle out of the window and opens a draft with
     * it. PixelCopy rather than `View.draw`: the page is the platform's own
     * rendering surface and only the compositor has its pixels.
     */
    fun confirmCapture(rect: CropRect) {
        capturing = false
        val window = (context as? Activity)?.window ?: return
        val left = (captureOrigin.x + rect.left.roundToInt())
            .coerceIn(captureOrigin.x, captureOrigin.x + captureSize.width)
        val top = (captureOrigin.y + rect.top.roundToInt())
            .coerceIn(captureOrigin.y, captureOrigin.y + captureSize.height)
        val right = (captureOrigin.x + rect.right.roundToInt())
            .coerceIn(captureOrigin.x, captureOrigin.x + captureSize.width)
        val bottom = (captureOrigin.y + rect.bottom.roundToInt())
            .coerceIn(captureOrigin.y, captureOrigin.y + captureSize.height)
        if (right - left <= 0 || bottom - top <= 0) return
        val bitmap = Bitmap.createBitmap(right - left, bottom - top, Bitmap.Config.ARGB_8888)
        PixelCopy.request(
            window,
            Rect(left, top, right, bottom),
            bitmap,
            { result ->
                if (result != PixelCopy.SUCCESS) {
                    Toast.makeText(context, "Couldn't capture the page", Toast.LENGTH_SHORT)
                        .show()
                    return@request
                }
                vm.saveScreenshot(bitmap) { path ->
                    if (path == null) {
                        Toast.makeText(context, "Couldn't save the screenshot", Toast.LENGTH_SHORT)
                            .show()
                    } else {
                        // A screenshot is a draft too: its own new conversation.
                        vm.createDraft(text = "", imagePath = path) { id -> panel.openDraft(id) }
                    }
                }
            },
            Handler(Looper.getMainLooper()),
        )
    }

    BottomSheetScaffold(
        // The keyboard lifts the whole sheet, so the composer rides above it
        // instead of being squeezed out of a sheet whose content cannot shrink.
        modifier = Modifier.imePadding(),
        scaffoldState = scaffoldState,
        sheetPeekHeight = 0.dp,
        containerColor = if (glassEnabled) Color.Transparent else MaterialTheme.colorScheme.background,
        contentColor = if (glassEnabled) palette.onDesk else MaterialTheme.colorScheme.onBackground,
        sheetContainerColor = Color.Transparent,
        sheetContentColor = palette.ink,
        sheetTonalElevation = 0.dp,
        sheetShadowElevation = 0.dp,
        sheetShape = GlassShapes.sheet,
        sheetDragHandle = {},
        topBar = {
            GlassTopAppBar(
                horizontalMargin = 8.dp,
                title = { ChromeTitle(state.title, maxLines = 1) },
                navigationIcon = {
                    GlassTooltipButton(tooltip = "Back", onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
                actions = {
                    // One primary chat action; everything else is in the
                    // labelled overflow so the document title keeps its width.
                    val chatTarget = readerChatTarget(
                        draftId = draftChat?.id,
                        activeConversationId = activeChat?.id,
                    )
                    GlassTooltipButton(
                        tooltip = "Conversation about this document",
                        onClick = {
                            when (chatTarget) {
                                ReaderChatTarget.Chats -> panel.openChats()
                                is ReaderChatTarget.Draft -> panel.openDraft(chatTarget.id)
                                is ReaderChatTarget.Conversation ->
                                    panel.openConversation(chatTarget.id)
                            }
                        },
                    ) {
                        // A reply that is still on its way says so even with the
                        // panel put away: the icon's slot becomes the progress.
                        if (ChatSending.any && !panel.isOpen) {
                            CircularProgressIndicator(
                                modifier = Modifier
                                    .size(20.dp)
                                    .semantics { contentDescription = "Answer on its way" },
                                strokeWidth = 2.dp,
                                color = palette.onDeskAccent,
                                trackColor = palette.onDeskMuted.copy(alpha = 0.20f),
                            )
                        } else {
                            Icon(
                                Icons.Default.Chats,
                                contentDescription = "Conversation about this document",
                                tint = if (chatTarget == ReaderChatTarget.Chats) {
                                    androidx.compose.material3.LocalContentColor.current
                                } else {
                                    palette.onDeskAccent
                                },
                            )
                        }
                    }
                    Box {
                        GlassTooltipButton(
                            tooltip = "More reading actions",
                            onClick = { showOverflow = true },
                        ) {
                            Icon(
                                Icons.Default.MoreVert,
                                contentDescription = "More reading actions",
                                tint = if (vm.selectedReadiness?.ready == false) {
                                    palette.onDeskError
                                } else {
                                    androidx.compose.material3.LocalContentColor.current
                                },
                            )
                        }
                        DropdownMenu(
                            expanded = showOverflow,
                            onDismissRequest = { showOverflow = false },
                            modifier = Modifier.glassSurface(
                                tier = com.adipginting.lecturo.ui.theme.GlassTier.Overlay,
                                shape = RoundedCornerShape(16.dp),
                                allowBlur = false,
                            ),
                            shape = RoundedCornerShape(16.dp),
                            containerColor = Color.Transparent,
                            tonalElevation = 0.dp,
                            shadowElevation = 0.dp,
                        ) {
                            DropdownMenuItem(
                                text = { Text("All conversations", color = palette.ink) },
                                onClick = {
                                    showOverflow = false
                                    panel.openChats()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Skills and insights", color = palette.ink) },
                                onClick = {
                                    showOverflow = false
                                    onOpenSkills()
                                },
                            )
                            DropdownMenuItem(
                                text = {
                                    Column {
                                        Text("Screenshot a passage", color = palette.ink)
                                        if (!vm.visionSupported) {
                                            Text(
                                                "Needs a vision-capable model",
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.error,
                                            )
                                        }
                                    }
                                },
                                onClick = {
                                    showOverflow = false
                                    startScreenshotCapture()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Reading appearance", color = palette.ink) },
                                onClick = {
                                    showOverflow = false
                                    showAppearance = true
                                },
                            )
                            DropdownMenuItem(
                                text = {
                                    val readiness = vm.selectedReadiness
                                    Column {
                                        Text(
                                            "Default model for new conversations",
                                            color = palette.ink,
                                        )
                                        Text(
                                            (readiness?.providerName
                                                ?: providerDisplayName(vm.selectedProviderId)) +
                                                " · " + (readiness?.shortStatus ?: "check Settings"),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = if (readiness?.ready == false) {
                                                MaterialTheme.colorScheme.error
                                            } else {
                                                palette.inkMuted
                                            },
                                        )
                                    }
                                },
                                onClick = {
                                    showOverflow = false
                                    showModelPicker = true
                                },
                            )
                        }
                    }
                },
            )
        },
        sheetContent = {
            ReaderPanel(
                mode = panel.mode,
                onOpenChats = { panel.openChats() },
                onOpenConversation = { id -> panel.openConversation(id) },
                onCollapse = { panel.collapse() },
                onOpenSettings = onOpenSettings,
            )
        },
    ) { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding)) {
            Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                when {
                    state.loading -> GlassLoadingIndicator(
                        label = "Opening document",
                        modifier = Modifier.align(Alignment.Center),
                    )

                    state.error != null -> GlassEmptyState(
                        icon = Icons.Filled.Warning,
                        title = "Couldn't open this document",
                        message = state.error.orEmpty(),
                        action = {
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                GlassTonalButton(onClick = { vm.retry() }) { Text("Retry") }
                                GlassTonalButton(onClick = onBack) { Text("Back") }
                            }
                        },
                        modifier = Modifier
                            .align(Alignment.Center)
                            .padding(horizontal = 24.dp)
                            .widthIn(max = 460.dp)
                            .fillMaxWidth(),
                    )

                    state.pdfFile != null -> PdfReaderView(
                        file = state.pdfFile,
                        initialPage = state.pdfInitialPage,
                        appearance = appearance,
                        onPageChanged = { page -> vm.saveLocator(page.toString()) },
                        onAskAi = { text -> askAbout(text) },
                        onSelectionActive = { selectionActive = it },
                        onReady = { clearSelection = it::clearSelection },
                        modifier = Modifier.fillMaxSize(),
                    )

                    state.epubFile != null -> EpubReaderView(
                        file = state.epubFile,
                        initialLocatorJson = state.epubInitialLocator,
                        appearance = appearance,
                        onLocatorChanged = { json -> vm.saveLocator(json) },
                        onAskAi = { text -> askAbout(text) },
                        onNavigatorReady = {
                            epubHandle = it
                            clearSelection = it::clearSelection
                        },
                        onSelectionActive = { selectionActive = it },
                        modifier = Modifier.fillMaxSize(),
                    )
                }
                // Crop mode covers the page, not the chrome: what the rectangle
                // frames is what the screenshot gets.
                if (capturing) {
                    CaptureOverlay(
                        onBounds = { origin, size ->
                            captureOrigin = origin
                            captureSize = size
                        },
                        onConfirm = { confirmCapture(it) },
                        onCancel = { capturing = false },
                    )
                }
            }

            // Chapter stepping sits under the page rather than over it, and only
            // while nothing is covering it: the panel takes this strip's place
            // when it is open.
            val handle = epubHandle
            val chapterBar = !panel.isOpen &&
                state.format == "epub" &&
                handle != null &&
                handle.toc.isNotEmpty()
            if (chapterBar) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(
                        8.dp,
                        Alignment.CenterHorizontally,
                    ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GlassTonalButton(onClick = { handle?.prev() }) { Text("Previous") }
                    GlassTonalButton(onClick = { showToc = true }) { Text("Contents") }
                    GlassTonalButton(onClick = { handle?.next() }) { Text("Next") }
                }
            }
        }
    }

    if (showModelPicker) {
        ModelPickerDialog(
            options = vm.providerOptions,
            selectedId = vm.selectedProviderId,
            onDismiss = { showModelPicker = false },
            onSelect = {
                vm.selectProvider(it)
                showModelPicker = false
            },
            onConfigure = { providerId ->
                showModelPicker = false
                onOpenSettings(providerId)
            },
        )
    }

    if (showAppearance) {
        ReadingAppearanceDialog(
            appearance = appearance,
            isPdf = state.format == "pdf",
            onPaper = appearanceStore::setPaper,
            onFontSize = appearanceStore::setFontSize,
            onDismiss = { showAppearance = false },
        )
    }

    if (visionBlocked) {
        GlassAlertDialog(
            onDismissRequest = { visionBlocked = false },
            title = { Text("Screenshot needs a vision model", style = MaterialTheme.typography.titleLarge) },
            text = {
                Text(
                    "The default model can't read images. Choose a vision-capable model, or turn on the vision override for it in Settings.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        visionBlocked = false
                        onOpenSettings(vm.selectedProviderId)
                    },
                ) { Text("Configure model") }
            },
            dismissButton = {
                TextButton(onClick = { visionBlocked = false }) { Text("Close") }
            },
        )
    }

    if (showToc) {
        GlassAlertDialog(
            onDismissRequest = { showToc = false },
            title = { Text("Contents", style = MaterialTheme.typography.titleLarge) },
            text = {
                LazyColumn(
                    modifier = Modifier.heightIn(max = 360.dp),
                ) {
                    epubHandle?.toc.orEmpty().forEach { entry ->
                        item {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 48.dp)
                                    .clickable(
                                        role = Role.Button,
                                        onClickLabel = "Go to chapter",
                                    ) {
                                        epubHandle?.goTo(entry.href)
                                        showToc = false
                                    }
                                    .padding(
                                        start = (16 + entry.depth * 12).dp,
                                        end = 8.dp,
                                        top = 8.dp,
                                        bottom = 8.dp,
                                    ),
                                contentAlignment = Alignment.CenterStart,
                            ) {
                                Text(
                                    text = entry.label,
                                    color = palette.ink,
                                    style = MaterialTheme.typography.bodyMedium,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showToc = false }) { Text("Close") }
            },
        )
    }
}

@Composable
private fun ReadingAppearanceDialog(
    appearance: ReadingAppearance,
    isPdf: Boolean,
    onPaper: (ReadingPaper) -> Unit,
    onFontSize: (Float) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = LocalGlassColors.current
    val canChangeFont = !isPdf
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Reading appearance", style = MaterialTheme.typography.titleLarge) },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                Text("Paper", style = MaterialTheme.typography.labelLarge)
                ReadingPaper.entries.forEach { paper ->
                    val label = when (paper) {
                        ReadingPaper.System -> "Match system"
                        ReadingPaper.Parchment -> "Parchment"
                        ReadingPaper.DarkPaper -> "Dark paper"
                    }
                    PromptRadioRow(
                        label = label,
                        selected = appearance.paper == paper,
                        onClick = { onPaper(paper) },
                    )
                }
                Spacer(modifier = Modifier.height(8.dp))
                Text("Text size", style = MaterialTheme.typography.labelLarge)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(
                        onClick = {
                            onFontSize(ReadingAppearance.stepped(appearance.fontSize, -1))
                        },
                        enabled = canChangeFont &&
                            appearance.fontSize > ReadingAppearance.MIN_FONT_SIZE,
                    ) { Text("Smaller") }
                    Text(
                        text = "${(appearance.fontSize * 100).roundToInt()}%",
                        style = MaterialTheme.typography.labelLarge,
                        color = if (canChangeFont) palette.ink else palette.inkMuted,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.weight(1f),
                    )
                    TextButton(
                        onClick = {
                            onFontSize(ReadingAppearance.stepped(appearance.fontSize, 1))
                        },
                        enabled = canChangeFont &&
                            appearance.fontSize < ReadingAppearance.MAX_FONT_SIZE,
                    ) { Text("Larger") }
                }
                if (isPdf) {
                    Text(
                        text = "PDF pages keep the scan's own colours. Paper changes the margins around them; text size applies to EPUB.",
                        style = MaterialTheme.typography.bodySmall,
                        color = palette.inkMuted,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Done") }
        },
    )
}

@Composable
private fun PromptRadioRow(
    label: String,
    selected: Boolean,
    enabled: Boolean = true,
    supporting: String? = null,
    onClick: () -> Unit,
) {
    val palette = LocalGlassColors.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(enabled = enabled, role = Role.RadioButton, onClick = onClick)
            .padding(vertical = 4.dp),
    ) {
        RadioButton(
            selected = selected,
            onClick = null,
            enabled = enabled,
        )
        Column(modifier = Modifier.weight(1f).padding(start = 4.dp)) {
            Text(
                label,
                style = MaterialTheme.typography.bodyMedium,
                color = if (enabled) palette.ink else palette.inkMuted,
            )
            if (supporting != null) {
                Text(
                    text = supporting,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (enabled) palette.inkMuted else palette.inkMuted.copy(alpha = 0.8f),
                )
            }
        }
    }
}

/**
 * Global model chooser shown from the reader's top bar. Selecting a provider
 * here sets [com.adipginting.lecturo.chat.ChatSettings]' global selection, which
 * new conversations (from "Ask AI" or the conversation list) are created with.
 * The conversation-scoped chooser passes its own [title] and [description].
 */
@Composable
internal fun ModelPickerDialog(
    options: List<ProviderOption>,
    selectedId: String,
    onDismiss: () -> Unit,
    onSelect: (String) -> Unit,
    title: String = "Default model for new conversations",
    description: String = "Applies to drafts and new conversations. Existing conversations keep their model.",
    onConfigure: ((String) -> Unit)? = null,
) {
    val palette = LocalGlassColors.current
    GlassAlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Column {
                Text(title, style = MaterialTheme.typography.titleLarge)
                Text(
                    description,
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.inkMuted,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
        },
        text = {
            LazyColumn(modifier = Modifier.widthIn(min = 260.dp).heightIn(max = 320.dp)) {
                items(options, key = { it.id }) { option ->
                    PromptRadioRow(
                        label = if (option.enabled) {
                            option.label
                        } else {
                            option.label + " — not set up"
                        },
                        selected = selectedId == option.id,
                        enabled = option.enabled,
                        supporting = if (option.enabled) null else option.reason,
                    ) { onSelect(option.id) }
                }
            }
        },
        confirmButton = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (onConfigure != null) {
                    TextButton(onClick = { onConfigure(selectedId) }) { Text("Configure") }
                }
                TextButton(onClick = onDismiss) { Text("Close") }
            }
        },
    )
}
