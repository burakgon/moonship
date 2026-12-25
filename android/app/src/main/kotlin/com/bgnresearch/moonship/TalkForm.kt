package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** How a Terminal's tab shows the conversation that goes on in it (0.19): as a chat, or the Terminal itself. Decided as
 * the tab comes into view, and by the person; it never turns by itself while someone looks at it. */
internal class TalkForm {
    /** Shown as a chat now. */
    var chat by mutableStateOf(false)
        private set

    /** As it was last shown, kept while the tab lives. */
    private var last: Boolean? = null
    val decided get() = last != null
    private var entered = false

    /** The tab comes into view: in the form it had, or the [usual] one; a Terminal without a conversation as itself. */
    fun enter(talks: Boolean, usual: Boolean) {
        entered = true
        chat = talks && (last ?: usual)
        if (talks) last = chat
    }

    /** The computer's list was read. The tab that [comes] into view with it is given its form, and so is the one the app came back to, which was in front before
     * anything was known of it. */
    fun listed(comes: Boolean, talks: Boolean, usual: Boolean) {
        if (comes || !entered) enter(talks, usual)
    }

    fun choose(asChat: Boolean) {
        chat = asChat
        last = asChat
    }

    /** The conversation ended: the Terminal is in view again. */
    fun end() { chat = false }
}
