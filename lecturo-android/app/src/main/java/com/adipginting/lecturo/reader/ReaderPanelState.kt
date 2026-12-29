package com.adipginting.lecturo.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What the reader's panel is showing, if anything. */
sealed interface PanelMode {
    /** Put away. The document's chat icon brings back the draft or the active chat. */
    data object Hidden : PanelMode

    /** The list of conversations. */
    data object Chats : PanelMode

    /** Composing the first message about an excerpt. */
    data class Draft(val id: String) : PanelMode

    /** An open conversation. */
    data class Conversation(val id: String) : PanelMode
}

/**
 * The panel's state of mind: what it shows while it is open. It remembers
 * nothing once put away — the way back is the document's chat icon, which
 * derives its target from the draft holder and the active conversation, the
 * same sources the panel opened from.
 */
class ReaderPanelState(initialMode: PanelMode = PanelMode.Hidden) {

    var mode by mutableStateOf<PanelMode>(initialMode)
        private set

    val isOpen: Boolean get() = mode != PanelMode.Hidden

    fun openChats() = show(PanelMode.Chats)

    fun openDraft(id: String) = show(PanelMode.Draft(id))

    fun openConversation(id: String) = show(PanelMode.Conversation(id))

    /** Puts the panel away. What was showing is not kept here. */
    fun collapse() = show(PanelMode.Hidden)

    private fun show(next: PanelMode) {
        mode = next
    }

    /** A saveable form of the current mode, for returning from Settings or death. */
    fun snapshot(): String = when (val current = mode) {
        PanelMode.Hidden -> "hidden"
        PanelMode.Chats -> "chats"
        is PanelMode.Draft -> "draft:${current.id}"
        is PanelMode.Conversation -> "conversation:${current.id}"
    }

    companion object {
        fun restore(raw: String?): PanelMode = when {
            raw == null || raw == "hidden" -> PanelMode.Hidden
            raw == "chats" -> PanelMode.Chats
            raw.startsWith("draft:") -> PanelMode.Draft(raw.removePrefix("draft:"))
            raw.startsWith("conversation:") ->
                PanelMode.Conversation(raw.removePrefix("conversation:"))
            else -> PanelMode.Hidden
        }
    }
}
