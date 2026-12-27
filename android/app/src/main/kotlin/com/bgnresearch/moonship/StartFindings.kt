package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Checked
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ComingNow
import com.bgnresearch.moonship.bridge.LeftBehind
import com.bgnresearch.moonship.bridge.Looked
import com.bgnresearch.moonship.bridge.OwnRepositories
import com.bgnresearch.moonship.bridge.OwnRepository
import com.bgnresearch.moonship.bridge.Places
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.check
import com.bgnresearch.moonship.bridge.coming
import com.bgnresearch.moonship.bridge.left
import com.bgnresearch.moonship.bridge.look
import com.bgnresearch.moonship.bridge.ownRepositories
import com.bgnresearch.moonship.bridge.places
import com.bgnresearch.moonship.bridge.repositoriesLike
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/** What the page of new work has asked the computers: where work can go there, what stands at an address or in a folder. It outlives the page, so that the next one opens with what
 * is known; each answer stands under its own question, however late it comes, and never under what is asked by then. */
@Stable
internal class StartFindings : StartAnswers {
    private val places = mutableStateMapOf<String, Places>()
    private val own = mutableStateMapOf<String, OwnRepositories>()
    private val like = mutableStateMapOf<Pair<String, String>, List<OwnRepository>>()
    private val looks = mutableStateMapOf<Pair<String, String>, Looked>()
    private val checks = mutableStateMapOf<Pair<String, String>, Checked>()
    private val behind = mutableStateMapOf<Pair<String, String>, LeftBehind>()
    private val far = mutableStateMapOf<Pair<String, String>, ComingNow>()

    /** Clones that were asked to stop, until their computer says that they did. */
    private val stops = mutableStateMapOf<Pair<String, String>, Unit>()

    /** False where that was asked already. */
    fun stop(computer: String, id: String): Boolean = stops.put(computer to id, Unit) == null
    fun stopped(computer: String, id: String) { stops.remove(computer to id) }
    override fun stops(computer: String, id: String) = (computer to id) in stops

    fun places(computer: String): Places? = places[computer]
    fun repositories(computer: String): OwnRepositories? = own[computer]
    override fun looked(computer: String, place: RepositoryPlace): Looked? = looks[computer to StartKey.of(place)]
    override fun checked(computer: String, folder: String): Checked? = checks[computer to folder]
    override fun left(computer: String, root: String): LeftBehind? = behind[computer to root]
    override fun found(computer: String, words: String): List<OwnRepository> = like[computer to words].orEmpty()
    override fun coming(computer: String, id: String): ComingNow? = far[computer to id]

    /** Asks for one thing, and keeps the answer where one comes: why there is none is said by what the page does without it. */
    private suspend fun <Q : Any, A : Any> ask(all: MutableMap<Q, A>, of: Q, read: suspend () -> A): A? = try {
        read().also { answer -> if (all[of] != answer) all[of] = answer }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        null
    }

    /** Where work can go on a computer, and the repositories of whoever is signed in there. */
    suspend fun offers(computer: String, api: ProjectDirectory) {
        val places = ask(places, computer) { api.places() } ?: return
        // What it could not do for want of Git, or of an account it has now, is asked anew.
        looks.entries.removeAll { (of, looked) -> of.first == computer && (places.git && looked.state == Looked.State.NoGit || !places.github.isNullOrEmpty() && looked.closed && looked.sign == Looked.Sign.GitHub) }
        if (places.github.isNullOrEmpty()) own.remove(computer) else ask(own, computer) { api.ownRepositories() }
    }

    private var seeks by mutableStateOf<Pair<String, String>?>(null)
    /** GitHub is being asked for [words]. */
    fun finds(computer: String, words: String) = seeks == computer to words

    /** What GitHub finds for [words], once they stand for a moment. */
    suspend fun find(computer: String, words: String, api: ProjectDirectory) {
        val of = computer to words
        if (words.length < 2 || of in like) return
        delay(TYPED)
        seeks = of
        try {
            ask(like, of) { api.repositoriesLike(words).repositories }
        } finally {
            if (seeks == of) seeks = null
        }
    }

    suspend fun look(computer: String, aim: StartAim.Repository, api: ProjectDirectory) { ask(looks, computer to StartKey.of(aim.place)) { api.look(aim.address, aim.put.parent) } }

    /** What was answered before is of no use: it is asked anew, and nothing stands in the way meanwhile. */
    fun again(computer: String, place: RepositoryPlace) { looks.remove(computer to StartKey.of(place)) }

    /** What stands in the way of a [folder], once its name stands for a moment. */
    suspend fun check(computer: String, folder: String, api: ProjectDirectory) {
        delay(TYPED)
        ask(checks, computer to folder) { api.check(folder) }
    }

    suspend fun left(computer: String, root: String, api: ProjectDirectory) { ask(behind, computer to root) { api.left(root) } }

    /** Follows a clone for as long as somebody looks at it. */
    suspend fun follow(computer: String, id: String, api: ProjectDirectory) {
        while (true) {
            ask(far, computer to id) { api.coming(id) }
            delay(1_000)
        }
    }

    /** What was made or taken away meanwhile: a folder's answers of before hold no more. */
    fun changed(computer: String) {
        checks.keys.removeAll { it.first == computer }
        behind.keys.removeAll { it.first == computer }
    }

    /** A computer is taken off this phone. */
    fun forget(computer: String) {
        places.remove(computer)
        own.remove(computer)
        for (all in listOf(like, looks, checks, behind, far)) all.keys.removeAll { it.first == computer }
    }

    private companion object {
        /** As long as who types pauses between two words. */
        const val TYPED = 300L
    }
}

/** Asks what [view] needs to be told, while the page is seen: of every computer that is reached where work can go there, for the list knows all of them; of the one chosen what
 * stands at an address or in a folder. */
@Composable
internal fun Findings(page: StartFront, view: StartView) {
    val fleet = page.fleet
    val finds = fleet.finds
    for (host in fleet.saved) key(host) {
        val link = host.connectionId.takeIf { host.interactive && host.projects.listing.begins }
        // What is in the list is not offered as a folder: that is read anew as the list gets another project.
        val projects = host.projects.listing.workspaces.mapTo(HashSet()) { it.root }
        LaunchedEffect(host, link, projects) { if (link != null) finds.offers(host.id, ProjectDirectory(host::request)) }
    }
    val host = view.there?.let { fleet.lookup(it.id) } ?: return
    val link = host.connectionId.takeIf { host.interactive && host.projects.listing.begins }
    val api = ProjectDirectory(host::request)
    val aim = view.aim as? StartAim.Repository
    val waits = aim != null && view.coming == null && view.looked == null
    LaunchedEffect(host, link, aim?.place, aim?.typed, aim?.put?.parent, waits) { if (link != null && aim != null && waits) finds.look(host.id, aim, api) }
    val folder = view.folder?.takeIf { view.aim is StartAim.New && view.own == null || aim != null && view.coming == null }
    LaunchedEffect(host, link, folder) { if (link != null && folder != null) finds.check(host.id, folder, api) }
    val from = aim?.from
    val other = from?.let { fleet.lookup(it.computer) }
    val beside = other?.let { it.connectionId.takeIf { _ -> it.interactive && it.projects.listing.begins } }
    LaunchedEffect(other, beside, from?.root) { if (beside != null && from != null && other != null) finds.left(other.id, from.root, ProjectDirectory(other::request)) }
    Following(finds, host, view.coming)
}

/** How far [coming] is, asked for as long as this is seen. */
@Composable
internal fun Following(finds: StartFindings, host: Computer, coming: Coming?) {
    val id = coming?.id?.takeIf { coming.state != Coming.State.Failed && host.interactive }
    LaunchedEffect(host, host.connectionId, id) { if (id != null) finds.follow(host.id, id, ProjectDirectory(host::request)) }
}
