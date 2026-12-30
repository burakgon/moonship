package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.BrowserAgents
import com.bgnresearch.moonship.bridge.BrowserBook
import com.bgnresearch.moonship.bridge.BrowserProfile
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** The profiles of a computer's browser as this phone knows them (ADR-0088): what the computer told last, which stands while it is away. What their pages keep here, as sign-ins, never
 * leaves the phone that it was made on ([PageStore]). */
internal class PageProfiles(private val host: Computer) {
    /** None of a computer that told none yet, or whose Moonship is of before them. */
    var list by mutableStateOf<BrowserProfiles?>(null)
        private set
    /** Why what was changed last did not go through, in its words. */
    var refusal by mutableStateOf<Say?>(null)
    private var told: String? = null
    /** Counts the answers to a change: a list that was asked for before one is older than that. */
    private var changes = 0
    /** Counts what went of what is kept here, which no page is told otherwise. */
    private var cleared by mutableIntStateOf(0)
    private val book = BrowserBook(host::request)

    /** Reads what the computer told last, and its list each time it is there: they are changed on the computer and on other phones, too. */
    fun watch() {
        host.scope.launch {
            val text = try { host.app.vault.read(name(host.id)) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { null }
            if (told == null && text != null) BrowserProfiles.of(text)?.let {
                told = text
                list = it
            }
        }
        host.scope.launch { snapshotFlow { host.interactive to host.connectionId }.collect { (here, _) -> if (here) read() } }
    }

    suspend fun read() {
        if (!host.profile.isBridge || !host.interactive) return
        val before = changes
        try {
            val answer = book.list()
            if (changes == before) take(answer)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            // Its Moonship knows of none, as one that was put back to an earlier one.
            if ((error as? LinkException)?.failure == Failure.Remote) forget()
        }
    }

    /** Changes something of them there. The answer is the list as it is then, which [done] gets; where that did not go through [refusal] tells why. */
    fun change(done: (BrowserProfiles) -> Unit = {}, what: suspend BrowserBook.() -> BrowserBook.Told) {
        refusal = null
        host.scope.launch {
            try {
                val answer = book.what()
                changes++
                take(answer)
                done(answer.list)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                refusal = Say.theirs(host.wordsOf(error))
                // Another list may be there by now than the one it was asked by.
                read()
            }
        }
    }

    /** What the pages of profiles that are gone kept here goes with them. */
    private fun take(answer: BrowserBook.Told) {
        val gone = (PageStore.kept(host.app, host.id) + list?.profiles.orEmpty().map { it.id }).filter { answer.list[it] == null }
        // An open menu is not drawn anew where nothing changed.
        val next = answer.list.copy(made = "")
        if (list != next) list = next
        if (told != answer.text) {
            told = answer.text
            host.app.keep(name(host.id), host.id) { answer.text }
        }
        for (profile in gone) clear(profile)
    }

    private fun forget() {
        list = null
        told = null
    }

    /** Whether pages of it may have left something on this phone. */
    fun keeps(profile: String): Boolean {
        cleared
        return PageStore.keeps(host.app, host.id, profile)
    }

    /** Its pages are closed, and what they kept on this phone goes. */
    fun clear(profile: String) {
        PageStore.clear(host.app, host.id, profile)
        cleared++
    }

    fun agents(id: String, may: BrowserAgents) = change { agents(id, may) }

    companion object {
        /** By what the vault knows it. */
        fun name(computer: String) = "browser-$computer"
    }
}

/** The folder of the project in front; none for work in none. */
internal val Computer.pageProject: String? get() = selected?.let(projects.listing::workspace)?.takeIf { it.id.isNotEmpty() && !it.temp }?.root

/** The profile that a new page opens in where nobody chose one. */
internal val Computer.pageProfile: String get() = pageProfiles.list?.opening(pageProject) ?: BrowserProfiles.STANDARD

/** How profiles and what is set of them are called. */
internal object PageProfileWords {
    /** The two that are always there are called in the phone's language. */
    fun name(profile: BrowserProfile, words: Words): String = when (profile.id) {
        BrowserProfiles.STANDARD -> words(R.string.web_profile_default, emptyArray())
        BrowserProfiles.SECRET -> words(R.string.web_profile_private, emptyArray())
        else -> visibleText(profile.name)
    }

    /** Through which [computer] a page comes, and in which profile where that is not Default. */
    fun way(computer: String, profile: BrowserProfile?, words: Words): String =
        if (profile == null || profile.id == BrowserProfiles.STANDARD) words(R.string.net_through, arrayOf(computer))
        else "${name(profile, words)} · $computer"

    /** Which agents may use it, by the names of their accounts, given as the computer knows them and as they are called. */
    fun agents(agents: BrowserAgents, accounts: List<Pair<String, String>>, words: Words): String {
        val (may, not) = accounts.partition { agents.has(it.first) }
        return when {
            may.isEmpty() -> words(R.string.web_profile_no_agent, emptyArray())
            !agents.later -> words.listed(may.map { it.second })
            not.isEmpty() -> words(R.string.web_profile_every, emptyArray())
            else -> words(R.string.web_profile_every_but, arrayOf(words.listed(not.map { it.second })))
        }
    }

    /** Whether what was written can be a name. */
    fun takes(name: String) = name.isNotBlank() && name.codePointCount(0, name.length) <= BrowserProfiles.LONGEST
}
