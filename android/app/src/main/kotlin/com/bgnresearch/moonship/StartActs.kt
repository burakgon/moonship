package com.bgnresearch.moonship

import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.locate
import com.bgnresearch.moonship.bridge.publish
import com.bgnresearch.moonship.bridge.relocate
import com.bgnresearch.moonship.bridge.secretsToPublish
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/* What a press on the page of new work does: on the button, which starts or leads to what is missing, and on a word beside the sentence. Each does its one thing and comes back to
 * the page. */

/** What is asked before something is done, or told where it takes more than the one sentence. */
internal sealed interface StartQuestion {
    /** What Git or a server said behind the page's own sentence, which stands over it. */
    data class Details(val sentence: String, val text: String) : StartQuestion
    /** A project that is nowhere else goes to GitHub: for whom to see is asked, and first whether that is meant where its commits hold [keys]. */
    data class Publish(val host: Computer, val aim: StartAim.Lost, val keys: List<String>) : StartQuestion
    /** Several folders hold the repository of a project whose own folder is gone. */
    data class Several(val host: Computer, val source: WorkspaceInfo, val folders: List<String>) : StartQuestion
    /** The folder that was chosen for it may be another repository. */
    data class Differs(val host: Computer, val source: WorkspaceInfo, val folder: String, val why: String) : StartQuestion
}

/** The hands of the page. [reach] connects a computer again, with whatever that one needs first. */
internal class StartHands(val fleet: Fleet, val page: StartFront, private val reach: (Computer) -> Unit) {
    private fun host(view: StartView) = view.there?.let { fleet.lookup(it.id) }

    /** The button, and Return in the words. While something is missing it leads there; where it cannot do what it says, what stands in the way is shown. */
    fun press(view: StartView) {
        if (page.sent != null || page.opening) return
        val step = view.step
        when {
            step != null -> step(step, view)
            view.ready -> page.does(view)
            // What its computer has to tell first comes by itself.
            view.waits -> {}
            // A chat begins with words, and they belong in the field.
            page.draft.empty -> page.call()
            else -> page.hint()
        }
    }

    private fun step(step: StartStep, view: StartView) {
        val host = host(view)
        when (page.step(step) ?: return) {
            StartStep.Connect -> host?.let(reach)
            StartStep.Update -> host?.let(fleet::openUpdates)
            StartStep.Choose -> list()
            StartStep.GoTo -> view.coming?.terminal?.let { terminal -> host?.let { fleet.show(it, terminal) } }
            StartStep.Find -> view.now.source?.let { source -> host?.let { find(it, source) } }
            StartStep.FindFolder -> folders(StartUse.Open)
            StartStep.InstallGit -> host?.let(::installGit)
            StartStep.SignIn -> host?.let(::signIn)
            StartStep.TryAgain -> (view.aim as? StartAim.Repository)?.let { aim -> host?.let { again(it, aim) } }
            StartStep.ChangeFolder -> if (view.aim is StartAim.Loose) folders(StartUse.Loose) else path()
            StartStep.Agent -> (page as? NewWork)?.agents = true
            StartStep.Terminal -> (page as? IntoProject)?.terminal()
            else -> {}
        }
    }

    /** One of the words beside the sentence, which [says] this. */
    fun act(act: StartAct, view: StartView, says: String = "") {
        val host = host(view)
        when (act) {
            StartAct.Stop -> (page as? NewWork)?.let { page -> view.coming?.let { coming -> host?.let { fleet.stop(page, coming, it) } } }
            StartAct.Details -> page.asks = StartQuestion.Details(says, view.detail)
            StartAct.Publish -> (view.aim as? StartAim.Lost)?.let(::asksToPublish)
            StartAct.AlreadyThere -> folders(StartUse.There)
            StartAct.InstallGit -> host?.let(::installGit)
            is StartAct.SwitchTo, is StartAct.CloneHere -> page.act(act)
        }
    }

    // What it leads to.

    fun list(within: StartIn = StartIn.All, find: String = "") = fleet.open(StartSheet(page, StartSheet.Place.List(within), find))
    fun folders(use: StartUse) { page.view.there?.let { fleet.open(StartSheet(page, StartSheet.Place.Folders(it.id, use))) } }
    fun path() = fleet.open(StartSheet(page, StartSheet.Place.Path))
    /** The folders of the computer; of which one, where there are several, is asked first. */
    fun openFolder(view: StartView) = if (view.world.many && !page.stays) list(StartIn.Which) else folders(StartUse.Open)

    /** Git, as that computer gets it, in a Terminal that stays: what it asks is answered there. */
    fun installGit(host: Computer) { fleet.finds.places(host.id)?.gitInstall?.ifEmpty { null }?.let { line(host, it) } }

    /** Its GitHub, by GitHub's own program. */
    fun signIn(host: Computer) = line(host, "gh auth login --hostname github.com")

    private fun line(host: Computer, words: String) {
        val opening = host.beginOpening() ?: return
        host.scope.launch {
            try {
                val shell = Request.open(listOf("/bin/sh", "-c", "$words; exec \"\${SHELL:-/bin/sh}\" -l"), fleet.finds.places(host.id)?.home.orEmpty())
                val id = (host.request(shell) as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
                withTimeoutOrNull(5_000) { snapshotFlow { id in host.sessions }.first { it } }
                if (fleet.panel === page || (fleet.panel as? StartSheet)?.page === page) fleet.show(host, id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                fleet.startRefused(fleet.saidOf(error))
            } finally {
                opening.finish()
            }
        }
    }

    /** What stands at the address is asked once more, and whether Git is there by now. */
    private fun again(host: Computer, aim: StartAim.Repository) {
        fleet.finds.again(host.id, aim.place)
        host.scope.launch { fleet.finds.offers(host.id, ProjectDirectory(host::request)) }
    }

    /** Asks [host] for something this page needs. What it answers counts as long as the page is on the same thing; why it did not do it is said there. */
    private fun ask(host: Computer, run: suspend (api: ProjectDirectory, stands: () -> Boolean) -> Unit) {
        if (page.opening) return
        val draft = page.draft
        val on = draft.key
        fun stands() = page.draft === draft && draft.key == on && page.sent == null
        page.opening = true
        draft.refused(null)
        host.scope.launch {
            try {
                run(ProjectDirectory(host::answerTo), ::stands)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val why = fleet.saidOf(error)
                if (stands()) draft.refused(why) else fleet.startRefused(why)
            } finally {
                page.opening = false
            }
        }
    }

    // A project whose folder is gone.

    /** Its computer looks for the folder that holds its repository now. Where there is none it is for the person to say. */
    private fun find(host: Computer, source: WorkspaceInfo) = ask(host) { api, stands ->
        val found = api.locate(source.root)
        val folder = found.found
        if (stands()) when {
            folder != null -> goesOn(api, host, source, folder, stands)
            found.copies.isNotEmpty() -> page.asks = StartQuestion.Several(host, source, found.copies)
            else -> folders(StartUse.Moved)
        }
    }

    fun moved(host: Computer, source: WorkspaceInfo, folder: String, anyway: Boolean = false) = ask(host) { api, stands -> goesOn(api, host, source, folder, stands, anyway) }

    private suspend fun goesOn(api: ProjectDirectory, host: Computer, source: WorkspaceInfo, folder: String, stands: () -> Boolean, anyway: Boolean = false) {
        val differs = api.relocate(source.root, folder, anyway)
        if (differs != null) {
            if (stands()) page.asks = StartQuestion.Differs(host, source, folder, fleet.inWords(visibleText(differs)))
            return
        }
        fleet.finds.changed(host.id)
        host.projects.refresh()
        val item = host.listed(folder) ?: throw LinkException(Failure.Timeout)
        if (stands()) page.pick(StartThing.Project(host.id, item.root))
    }

    // A project that is nowhere else.

    private fun asksToPublish(aim: StartAim.Lost) {
        val host = fleet.lookup(aim.from.computer) ?: return
        val item = host.projects.listing.primary(aim.from.root) ?: return
        ask(host) { api, stands ->
            val keys = api.secretsToPublish(item.id)
            if (stands()) page.asks = StartQuestion.Publish(host, aim, keys)
        }
    }

    /** It gets its repository, and the computer that is chosen clones it from there. */
    fun publish(asked: StartQuestion.Publish, open: Boolean) = ask(asked.host) { api, stands ->
        val address = api.publish(asked.aim.from.root, open)
        val place = RepositoryPlace.pasted(address) ?: RepositoryPlace.of(address) ?: throw LinkException(Failure.Invalid)
        asked.host.projects.refresh()
        if (stands()) page.pick(StartThing.Repository(StartAim.Repository(place, from = asked.aim.from), page.draft.computer))
    }
}

/** What the page asks before it goes on. */
@Composable
internal fun StartQuestions(hands: StartHands) {
    val page = hands.page
    val done = { page.asks = null }
    when (val asks = page.asks) {
        null -> {}
        is StartQuestion.Details -> AlertDialog(done, title = { NameText(asks.sentence, style = Type.title) },
            text = { NameText(visibleText(asks.text), Modifier.verticalScroll(rememberScrollState()), ink.muted) },
            confirmButton = { DialogAnswer(t(R.string.close), "start-details-close", onClick = done) }, modifier = Modifier.tagged("start-details"))
        is StartQuestion.Publish -> {
            val name = visibleText(asks.aim.name)
            val listed = asks.keys.take(5).map(::visibleText).let { if (asks.keys.size > 5) it + t(R.string.start_publish_more, asks.keys.size - 5) else it }
            AskBeside(t(R.string.start_publish_title, name), listOf(
                Answer(t(R.string.start_publish_private), "start-publish-private", danger = false) { hands.publish(asks, open = false) },
                Answer(t(R.string.start_publish_public), "start-publish-public", danger = false) { hands.publish(asks, open = true) },
            ), done, "start-publish", listOfNotNull(
                if (asks.keys.isEmpty()) null else t(R.string.start_publish_keys, appWords().listed(listed)), t(R.string.start_publish_about, name)))
        }
        is StartQuestion.Several -> {
            val further = t(R.string.start_another)
            AskBeside(t(R.string.start_several, visibleText(asks.source.project)), asks.folders.take(6).map { folder ->
                Answer(visibleText(abbreviate(folder)), "start-several-${folder.leaf}", danger = false) { hands.moved(asks.host, asks.source, folder) }
            } + Answer(further, "start-several-other", danger = false) { hands.folders(StartUse.Moved) }, done, "start-several")
        }
        is StartQuestion.Differs -> AskBeside(t(R.string.start_differs), listOf(
            Answer(t(R.string.start_differs_anyway), "start-differs-anyway") { hands.moved(asks.host, asks.source, asks.folder, anyway = true) },
        ), done, "start-differs", listOf(visibleText(abbreviate(asks.folder)), asks.why))
    }
}
