package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.*

/** Explicit review can only append to the selected, still-current agent
 * draft. A new question, shell, folder or connection can't inherit it. */
internal class VisualDestination private constructor(val target: Target) {
    val host = target.host
    private val source = target.session
    private val folder = source.facts.folder
    private val account = host.accountKey
    private val profile = host.profile
    private val draft = source.agent
    val label = host.profile.name + " · " + source.facts.label + " · #" + source.id
    val valid get() = target.valid && source === host.selectedSession && !source.ended && source.facts.exitStatus == null &&
        source.facts.folder == folder && host.accountKey == account && profile.sameTarget(host.profile) &&
        draft.editable && !draft.stale(null) && source.agent === draft

    fun compose(fleet: Fleet, text: String, attachment: FileReference? = null) {
        if (!valid || host !in fleet.saved || fleet.locked) throw LinkException(Failure.Conflict)
        val body = if (text.isEmpty()) draft.text else appendReview(draft.text, text)
        val next = attachment?.addTo(body) ?: body
        if (next.toByteArray().size > AgentMessage.MAX_BYTES || '\u0000' in next) throw LinkException(Failure.Overflow)
        draft.task = false
        draft.change(next)
        if (attachment != null) draft.references.add(attachment)
        fleet.composeFor(source)
    }

    companion object {
        fun on(host: Computer): VisualDestination? {
            val source = host.selectedSession ?: return null
            if (source.raw || source.ended || !host.profile.isBridge || !host.interactive) return null
            return VisualDestination(Target(source))
        }
    }
}
