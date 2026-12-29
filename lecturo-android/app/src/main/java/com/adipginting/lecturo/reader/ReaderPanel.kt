package com.adipginting.lecturo.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.adipginting.lecturo.chat.ChatBody
import com.adipginting.lecturo.chat.ChatDialogs
import com.adipginting.lecturo.chat.ChatMetaRow
import com.adipginting.lecturo.chat.ChatTitle
import com.adipginting.lecturo.chat.ChatViewModel
import com.adipginting.lecturo.chat.CompactAction
import com.adipginting.lecturo.chat.ContextCounterLabel
import com.adipginting.lecturo.chat.ConversationListBody
import com.adipginting.lecturo.chat.ConversationListViewModel
import com.adipginting.lecturo.chat.DraftChatBody
import com.adipginting.lecturo.chat.DraftChatViewModel
import com.adipginting.lecturo.chat.ProviderButton
import com.adipginting.lecturo.ui.theme.GlassDivider
import com.adipginting.lecturo.ui.theme.GlassShapes
import com.adipginting.lecturo.ui.theme.GlassTier
import com.adipginting.lecturo.ui.theme.LocalGlassColors
import com.adipginting.lecturo.ui.theme.LocalGlassOnChrome
import com.adipginting.lecturo.ui.theme.glassSurface

/**
 * The chat surface that rides over the page instead of replacing it. It is not a
 * second reader screen: it is the same conversation and the same composer, in a
 * sheet that leaves the book visible and scrollable above it.
 *
 * The sheet is deliberately not modal — a scrim over the page, which is what the
 * Saved list uses, would stop the page being read, which is the whole point of
 * the panel. Collapsing it puts it away; the reader's chat icon brings back the
 * draft or the document's active chat.
 */
@Composable
internal fun ReaderPanel(
    mode: PanelMode,
    onOpenChats: () -> Unit,
    onOpenConversation: (String) -> Unit,
    onCollapse: () -> Unit,
    onOpenSettings: (String) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    // How much of the page to leave showing: a composer and one excerpt need
    // little, a conversation that has been going for a while needs more — and a
    // draft whose context is a screenshot needs the room, or the picture pushes
    // the composer past the panel's bottom edge.
    val height = when (mode) {
        PanelMode.Hidden -> 0f
        is PanelMode.Draft -> 0.65f
        PanelMode.Chats -> 0.65f
        is PanelMode.Conversation -> 0.75f
    }
    // The keyboard and the navigation bar sit under the panel's content, not
    // over it: the composer rides above whichever is showing.
    Column(
        modifier = modifier
            .fillMaxWidth()
            .fillMaxHeight(height)
            .glassSurface(
                tier = GlassTier.Overlay,
                shape = GlassShapes.sheet,
                allowBlur = true,
            )
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)),
    ) {
        val palette = LocalGlassColors.current
        CompositionLocalProvider(
            LocalContentColor provides palette.ink,
            LocalGlassOnChrome provides false,
        ) {
            if (mode != PanelMode.Hidden) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clickable(
                            role = Role.Button,
                            onClickLabel = "Put the conversation panel away",
                            onClick = onCollapse,
                        )
                        .semantics { contentDescription = "Conversation panel handle" },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .width(38.dp)
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(palette.dragHandle),
                    )
                }
            }
            when (mode) {
                PanelMode.Hidden -> Unit

                PanelMode.Chats -> {
                    val vm: ConversationListViewModel = viewModel()
                    val conversations by vm.conversations.collectAsState()
                    PanelHeader(title = "Conversations", onCollapse = onCollapse)
                    ConversationListBody(
                        conversations = conversations,
                        emptyTitle = "No conversations yet",
                        emptyText = "Ask about an excerpt to start one.",
                        onOpenConversation = onOpenConversation,
                        onRename = { id, title -> vm.rename(id, title) },
                        onDelete = { vm.delete(it) },
                    )
                }

                is PanelMode.Draft -> {
                    val vm: DraftChatViewModel = viewModel(
                        key = "draft-${mode.id}",
                        factory = viewModelFactory {
                            initializer {
                                val app = this[ViewModelProvider.AndroidViewModelFactory.APPLICATION_KEY]!!
                                DraftChatViewModel(app, mode.id)
                            }
                        },
                    )
                    PanelHeader(
                        title = vm.draft?.docTitle ?: "New conversation",
                        onBack = onOpenChats,
                        onCollapse = onCollapse,
                    )
                    DraftChatBody(
                        vm = vm,
                        onSent = onOpenConversation,
                        onOpenSettings = onOpenSettings,
                    )
                }

                is PanelMode.Conversation -> {
                    val vm: ChatViewModel = viewModel(
                        key = "chat-${mode.id}",
                        factory = viewModelFactory {
                            initializer {
                                val app = this[ViewModelProvider.AndroidViewModelFactory.APPLICATION_KEY]!!
                                ChatViewModel(app, mode.id)
                            }
                        },
                    )
                    var showRename by remember { mutableStateOf(false) }
                    var showModelPicker by remember { mutableStateOf(false) }
                    ChatDialogs(
                        vm = vm,
                        showRename = showRename,
                        showModelPicker = showModelPicker,
                        onDismissRename = { showRename = false },
                        onDismissModelPicker = { showModelPicker = false },
                        onOpenSettings = onOpenSettings,
                    )
                    PanelHeader(
                        title = vm.title,
                        onBack = onOpenChats,
                        onCollapse = onCollapse,
                        onRename = { showRename = true },
                        subtitle = {
                            ChatMetaRow(
                                vm = vm,
                                onProviderClick = { showModelPicker = true },
                            )
                        },
                    )
                    ChatBody(vm = vm, onOpenSettings = onOpenSettings)
                }
            }
        }
    }
}

/**
 * What the panel shows above its content: where it came from, what it is, and
 * the way out — down, back to the list, or a rename.
 */
@Composable
private fun PanelHeader(
    title: String,
    onCollapse: () -> Unit,
    onBack: (() -> Unit)? = null,
    onRename: (() -> Unit)? = null,
    actions: @Composable () -> Unit = {},
    subtitle: (@Composable () -> Unit)? = null,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 8.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                IconButton(onClick = onBack) {
                    Icon(
                        Icons.AutoMirrored.Filled.ArrowBack,
                        contentDescription = "Back to conversations",
                    )
                }
            }
            if (onRename != null) {
                ChatTitle(
                    title = title,
                    onRename = onRename,
                    modifier = Modifier.weight(1f).padding(start = 8.dp),
                )
            } else {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(start = 8.dp),
                )
            }
            actions()
            IconButton(onClick = onCollapse) {
                Icon(Icons.Default.KeyboardArrowDown, contentDescription = "Put the panel away")
            }
        }
        subtitle?.let {
            Box(modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp)) { it() }
        }
        GlassDivider(modifier = Modifier.padding(horizontal = 12.dp))
    }
}
