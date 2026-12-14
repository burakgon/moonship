package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Sidebar
import java.text.Normalizer

/** All matching happens on visible labels and cached metadata. An original
 * path or identifier always comes from the selected item, never this index. */
internal class ClientSearch(text: String) {
    private fun String.folded() = if (all { it.code < 128 }) lowercase() else
        Normalizer.normalize(this, Normalizer.Form.NFKC).fileFold()

    private val query = text.trim().folded()
    private val terms = query.split(WHITESPACE).filter(String::isNotEmpty)
    private val ids = terms.mapNotNull { term ->
        term.removePrefix("#").takeIf { value ->
            (term.startsWith("#") || terms.size == 1) && value.isNotEmpty() && value.all { it in '0'..'9' }
        }
    }
    val empty get() = terms.isEmpty()

    fun score(title: String, detail: String = ""): Int? {
        if (empty) return 0
        val name = title.folded()
        if (name == query) return 0
        if (name.startsWith(query)) return 1
        if (name.contains(query)) return 2
        val all = name + " " + detail.folded()
        return if (terms.all { all.contains(it) }) 3 else null
    }

    fun matches(profile: Profile, phase: Phase): Boolean {
        if (empty) return true
        // Exclude alternate routes, proxies, grants, credentials and raw
        // connection errors. Match whole status words, e.g. connected
        // should never select a disconnected computer.
        val label = listOf(profile.name, profile.endpoint.account, profile.mode.label).joinToString(" ").folded()
        val status = when (phase) {
            Phase.Idle -> "offline disconnected çevrimdışı bağlantı kesildi"
            Phase.Connecting -> "connecting bağlanıyor"
            Phase.Online -> "online connected bağlı çevrimiçi"
            Phase.Verifying -> "verify verifying kimlik doğrulanıyor"
            Phase.Recovering -> "reconnecting recovering yeniden bağlanıyor"
            Phase.Waiting -> "offline waiting çevrimdışı ağ bekleniyor"
            Phase.Stopped -> "offline stopped çevrimdışı durduruldu"
        }.folded().split(' ')
        return terms.all { it in label || it in status }
    }

    fun score(facts: Facts, computer: String, sidebar: Sidebar, online: Boolean): Int? {
        if (empty) return 0
        val id = facts.id.toString()
        if (ids.any { it != id }) return null
        val status = when {
            !online -> "offline disconnected çevrimdışı bağlantı kesildi"
            facts.exitStatus != null -> "exited stopped sonlandı durdu"
            facts.openAsyncQuestions > 0 || facts.status == "blocked" -> {
                val reason = when (facts.kind) {
                    "auth" -> "auth sign in login giriş kimlik"
                    "permission" -> "permission approval izin onay"
                    else -> "question reply soru yanıt cevap"
                }
                "blocked waiting attention dikkat yanıt bekliyor $reason"
            }
            facts.status == "working" -> "working running çalışıyor"
            facts.status == "done" -> "done finished completed bitti tamamlandı"
            facts.status == "error" -> "error failed attention hata başarısız"
            facts.status == "idle" -> "idle boşta"
            else -> facts.status
        }
        val folder = if ('/' in query) facts.folder else facts.folder.trimEnd('/').substringAfterLast('/')
        val info = buildString {
            append("$computer #$id $folder ${facts.app} ${facts.program} ${facts.message} $status")
            if (facts.id in sidebar.unseen) append(" unread okunmamış")
            if (facts.id in sidebar.pins) append(" pinned sabitlenmiş")
            if (facts.id in sidebar.parents) append(" helper yardımcı")
            if (facts.conversation) append(" agent chat ajan yazışma sohbet")
        }
        return score(facts.label, info)
    }

    companion object { private val WHITESPACE = Regex("\\s+") }
}

/** Sidebar already orders each parent before its descendants. A collapsed
 * branch can therefore be hidden in one pass even for nested helpers. */
internal fun Sidebar.visibleIds(collapsed: Set<Int>): List<Int> {
    if (collapsed.isEmpty()) return ordered
    val hidden = collapsed.toMutableSet()
    return ordered.filter { id ->
        if (parents[id] in hidden) {
            hidden.add(id)
            false
        } else true
    }
}
