package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import com.bgnresearch.moonship.bridge.LeftBehind
import java.util.Locale

/* What the page of new work says and does, as values: one sentence, what one can do besides, and one next step. Which of them holds is [StartView]'s; here they are put into
 * words. */

/** The one sentence under what is chosen and where it is. [computer] is only named where there are several. */
internal sealed interface StartSentence {
    data object Connecting : StartSentence
    data object Off : StartSentence
    data class Older(val computer: String) : StartSentence

    // Of a project.
    data class NothingFound(val computer: String) : StartSentence
    data class Did(val note: StartNote) : StartSentence
    /** It is being cloned with a start of its own, which has to be the only one until its folder is there. */
    data class StillCloning(val name: String) : StartSentence
    data object Cloning : StartSentence
    data object Stopping : StartSentence
    data class Waiting(val server: String) : StartSentence
    data object Gone : StartSentence
    /** It is on its computer no more, or that computer is not on this phone any more. */
    data class Left(val project: String, val computer: String?) : StartSentence
    data object Nowhere : StartSentence
    data class NowhereAndOff(val computer: String, val name: String) : StartSentence
    data object NotAdded : StartSentence

    // Of a repository.
    data class Failed(val why: String) : StartSentence
    data class Unreadable(val computer: String, val whose: String) : StartSentence
    data class NoGit(val computer: String) : StartSentence
    data class Has(val computer: String?) : StartSentence
    data object FolderTaken : StartSentence
    data class Hollow(val whose: String) : StartSentence
    /** The branch or the pull request of its address is not in it, as its computer says: work goes on from the usual one. */
    data class Lacks(val why: String) : StartSentence
    data class Unpushed(val computer: String) : StartSentence
    data class Stays(val left: LeftBehind, val computer: String) : StartSentence
    data class From(val whose: String, val branch: String? = null, val pull: Int? = null) : StartSentence

    // Of a new project.
    data class New(val git: Boolean, val makes: String? = null, val inside: String? = null,
        /** What a conversation that becomes this project made in the folder it leaves, [from], and what stays there. */
        val stay: List<String> = emptyList(), val from: String = "") : StartSentence
    data object Unnamed : StartSentence
    data object Repository : StartSentence
    data object Address : StartSentence
    data class Taken(val computer: String?) : StartSentence
    data class Elsewhere(val computer: String) : StartSentence
    data class Unwritable(val folder: String) : StartSentence

    // Without a project.
    data object Loose : StartSentence
    /** The computer the folder was on is not on this phone any more. */
    data class LeftFolder(val name: String) : StartSentence
    data class IsProject(val name: String) : StartSentence

    // Of a conversation that becomes a project.
    data object GoesThere : StartSentence
    data object NotAddedAsItIs : StartSentence
    data object WorksThere : StartSentence
    data object MadeThere : StartSentence
    /** Its agent begins anew there, and these commands of it end; [before] is what there is to say besides. */
    data class Ends(val before: StartSentence, val ends: List<String>) : StartSentence
    /** What stands at its program's prompt would be lost. */
    data object Unsent : StartSentence
    /** It waits for something else first, in the phone's language already. */
    data class NotNow(val why: String) : StartSentence
}

/** What the page did last with the project it is on, said until something is started there. */
internal enum class StartNote { Made, MadePlain, MadeBare, Added, Cloned }

/** What a row of the list leads to, or a word beside the sentence. */
internal sealed interface StartThing {
    /** A project of a computer's list, by its folder. */
    data class Project(val computer: String, val root: String) : StartThing
    /** A folder of a computer that is no project yet. */
    data class Folder(val computer: String, val folder: String, val git: Boolean = false, val origin: String = "") : StartThing
    /** A repository, on its way to a computer where one is named. */
    data class Repository(val aim: StartAim.Repository, val computer: String? = null) : StartThing
}

/** What can be done beside the sentence. */
internal sealed interface StartAct {
    data object Stop : StartAct
    data object Details : StartAct
    data object Publish : StartAct
    data object AlreadyThere : StartAct
    data object InstallGit : StartAct
    /** Goes to what is there already: a project of the list, or a folder that is none yet. */
    data class SwitchTo(val there: StartThing) : StartAct
    /** Clones what another computer has to the one that is chosen, called [to]. */
    data class CloneHere(val from: StartThing, val to: String) : StartAct
}

/** What the button does while something is missing: it leads there. */
internal enum class StartStep(@StringRes val words: Int) {
    Connecting(R.string.start_step_connecting),
    Connect(R.string.start_step_connect),
    Update(R.string.start_step_update),
    Choose(R.string.start_step_choose),
    GoTo(R.string.start_step_go),
    Find(R.string.start_step_find),
    FindFolder(R.string.start_step_find_folder),
    InstallGit(R.string.start_install_git),
    SignIn(R.string.start_step_sign_in),
    TryAgain(R.string.start_step_again),
    SwitchTo(R.string.start_switch),
    ChangeFolder(R.string.start_step_change_folder),
    Name(R.string.start_step_name),
    Clone(R.string.start_step_clone),
    ChangeName(R.string.start_step_change_name),
    Agent(R.string.start_step_agent),
    /** Of a conversation that becomes a project: a folder of its own, or a new one. */
    Half(R.string.turn_step_folder),
    Terminal(R.string.chat_show_terminal)
}

/** What the button does once nothing is missing. */
internal enum class StartVerb(@StringRes val words: Int, val starts: Boolean) {
    Start(R.string.new_work_start, true),
    Create(R.string.start_create, false),
    CreateAndStart(R.string.start_create_start, true),
    Clone(R.string.start_clone, false),
    CloneAndStart(R.string.start_clone_start, true),
    Add(R.string.start_add, false),
    AddAndStart(R.string.start_add_start, true),
    Move(R.string.turn_move, false),
    Turn(R.string.turn_into, false)
}

/** All that is said at one moment. */
internal data class StartSays(
    val sentence: StartSentence? = null,
    val acts: List<StartAct> = emptyList(),
    val step: StartStep? = null,
    /** Something failed: only that is red. */
    val bad: Boolean = false,
    val percent: Int? = null,
    /** Where the step leads that goes to something else. */
    val to: StartThing? = null,
    /** It is about an address where a name should be: no folder is said beside it. */
    val address: Boolean = false,
)

/** The page's sentences as the phone says them. */
@Composable
internal fun startTells(): StartTells {
    val there = saidThere()
    return StartTells(appWords(), LocalConfiguration.current.locales[0]) { there?.sentences(it) ?: it }
}

/** The page's sentences in the phone's language; [there]: so what the computer itself says in one of them. */
internal class StartTells(private val words: Words, locale: Locale, private val there: (String) -> String = { it }) {
    private val turkish = locale.language == "tr"

    private fun say(@StringRes id: Int, vararg values: Any) = words(id, values)

    /** Where something is or comes from, by a name: with the ending that says so in the language that has one. */
    private fun on(name: String) = visibleText(name).let { BranchWords.on(it, turkish) }

    fun say(sentence: StartSentence): String = when (sentence) {
        StartSentence.Connecting -> say(R.string.start_connecting)
        StartSentence.Off -> say(R.string.start_off)
        is StartSentence.Older -> say(R.string.start_older, visibleText(sentence.computer))
        is StartSentence.NothingFound -> say(R.string.start_nothing_found, on(sentence.computer))
        is StartSentence.Did -> say(when (sentence.note) {
            StartNote.Made -> R.string.start_did_make
            StartNote.MadePlain -> R.string.start_did_make_plain
            StartNote.MadeBare -> R.string.start_did_make_bare
            StartNote.Added -> R.string.start_did_add
            StartNote.Cloned -> R.string.start_did_clone
        })
        is StartSentence.StillCloning -> say(R.string.start_still_cloning, visibleText(sentence.name))
        StartSentence.Cloning -> say(R.string.start_cloning)
        StartSentence.Stopping -> say(R.string.start_stopping)
        is StartSentence.Waiting -> say(R.string.start_waiting, visibleText(sentence.server))
        StartSentence.Gone -> say(R.string.start_gone)
        is StartSentence.Left -> sentence.computer?.let { say(R.string.new_work_project_gone, visibleText(sentence.project), it) } ?: say(R.string.new_work_computer_gone, visibleText(sentence.project))
        StartSentence.Nowhere -> say(R.string.start_nowhere)
        is StartSentence.NowhereAndOff -> say(R.string.start_nowhere_off, visibleText(sentence.computer), visibleText(sentence.name))
        StartSentence.NotAdded -> say(R.string.start_not_added)
        is StartSentence.Failed -> say(R.string.start_failed, there(visibleText(sentence.why)))
        is StartSentence.Unreadable -> say(R.string.start_unreadable, visibleText(sentence.computer), visibleText(sentence.whose))
        is StartSentence.NoGit -> say(R.string.start_no_git, on(sentence.computer))
        is StartSentence.Has -> sentence.computer?.let { say(R.string.start_has_on, on(it)) } ?: say(R.string.start_has)
        StartSentence.FolderTaken -> say(R.string.start_folder_taken)
        is StartSentence.Hollow -> say(R.string.start_hollow, from(sentence.whose))
        is StartSentence.Lacks -> there(visibleText(sentence.why))
        is StartSentence.Unpushed -> say(R.string.start_unpushed, visibleText(sentence.computer))
        is StartSentence.Stays -> stays(sentence.left, sentence.computer)
        is StartSentence.From -> sentence.pull?.let { say(R.string.start_from_pull, visibleText(sentence.whose), it) }
            ?: sentence.branch?.let { say(R.string.start_from_branch, visibleText(sentence.whose), visibleText(it)) } ?: from(sentence.whose)
        is StartSentence.New -> new(sentence)
        StartSentence.Unnamed -> say(R.string.start_unnamed)
        StartSentence.Repository -> say(R.string.start_repository)
        StartSentence.Address -> say(R.string.start_address)
        is StartSentence.Taken -> sentence.computer?.let { say(R.string.start_taken_on, on(it)) } ?: say(R.string.start_taken)
        is StartSentence.Elsewhere -> say(R.string.start_elsewhere, on(sentence.computer))
        is StartSentence.Unwritable -> say(R.string.start_unwritable, visibleText(abbreviate(sentence.folder)))
        StartSentence.Loose -> say(R.string.start_loose)
        is StartSentence.LeftFolder -> say(R.string.start_left_folder, visibleText(sentence.name))
        is StartSentence.IsProject -> say(R.string.start_is_project, visibleText(sentence.name))
        StartSentence.GoesThere -> say(R.string.turn_there)
        StartSentence.NotAddedAsItIs -> say(R.string.turn_not_added)
        StartSentence.WorksThere -> say(R.string.turn_works)
        StartSentence.MadeThere -> say(R.string.turn_made)
        is StartSentence.Ends -> say(sentence.before) + " " + sentence.ends.let { all ->
            val first = there(visibleText(all[0]))
            when {
                all.size > 1 -> say(R.string.turn_ends_some, first, all.size - 1)
                // "3 commands it started": the computer cannot name them.
                all[0].firstOrNull()?.isDigit() == true && all[0].endsWith(UNNAMED) -> say(R.string.turn_ends_many, first)
                else -> say(R.string.turn_ends_one, first)
            }
        }
        StartSentence.Unsent -> say(R.string.turn_unsent)
        is StartSentence.NotNow -> there(visibleText(sentence.why)).trimEnd('.').let { if (it.isEmpty()) say(R.string.turn_not_now) else "$it." }
    }

    /** "From charmbracelet/gum". */
    fun from(whose: String) = say(R.string.start_from, visibleText(whose))

    private fun new(of: StartSentence.New): String {
        val stays = of.stay.ifEmpty { null }?.let { files(it, visibleText(abbreviate(of.from)), R.string.turn_stays_one, R.string.turn_stays_some) }
        val made = if (stays == null) say(if (of.git) R.string.start_new else R.string.start_new_plain) else say(if (of.git) R.string.turn_new else R.string.turn_new_plain)
        val beside = of.inside?.let { say(R.string.start_new_inside, visibleText(it)) } ?: of.makes?.let { say(R.string.start_new_makes, visibleText(abbreviate(it))) }
        return listOfNotNull(made, beside, stays).joinToString(" ")
    }

    /** "2 commits, 5 changed files and .env stay on This Mac." */
    private fun stays(left: LeftBehind, computer: String): String {
        val secrets = left.secrets.map { visibleText(it.path) }
        val parts = buildList {
            if (left.commits > 0) add(say(R.plurals.start_left_commits, left.commits))
            if (left.changed > 0) add(say(R.plurals.start_left_changed, left.changed))
            if (secrets.size > 2) add(say(R.plurals.start_left_private, secrets.size)) else addAll(secrets)
        }
        val one = parts.size == 1 && left.commits + left.changed + secrets.size == 1
        return say(if (one) R.string.start_stays_one else R.string.start_stays_some, words.listed(parts), on(computer))
    }

    /** "rename_photos.py stayed in ~.", once the conversation of these files goes on elsewhere; none where nothing stayed. */
    fun stayed(names: List<String>, folder: String): String? =
        if (names.isEmpty() || folder.isEmpty()) null else files(names, visibleText(abbreviate(folder)), R.string.turn_stayed_one, R.string.turn_stayed_some)

    /** Files that stay somewhere, by their names or, from three on, by the first and how many more there are. */
    private fun files(names: List<String>, where: String, one: Int, some: Int): String {
        val told = if (names.size > 2) say(R.string.turn_files, visibleText(names[0]), names.size - 1) else words.listed(names.map(::visibleText))
        return say(if (names.size == 1) one else some, told, where)
    }

    fun say(act: StartAct): String = when (act) {
        StartAct.Stop -> say(R.string.start_stop)
        StartAct.Details -> say(R.string.start_details)
        StartAct.Publish -> say(R.string.start_publish)
        StartAct.AlreadyThere -> say(R.string.start_already_there)
        StartAct.InstallGit -> say(R.string.start_install_git)
        is StartAct.SwitchTo -> say(R.string.start_switch)
        is StartAct.CloneHere -> say(R.string.start_clone_here, to(act.to))
    }

    // Of the list.

    fun findThere(computer: String) = say(R.string.start_find_there, on(computer))
    /** Over one's repositories on GitHub, those that this computer does not have. */
    fun hub(computer: String) = say(R.string.start_group_hub, on(computer))
    /** Who was chosen is not there, and nobody starts in their place. */
    fun lacks(agent: String, computer: String) = say(R.string.start_lacks, agent, on(computer))
    /** Why a conversation that becomes a project is offered this computer's alone. */
    fun hereOnly(computer: String) = say(R.string.turn_here_only, visibleText(computer))
    fun onIt(computer: String) = say(R.string.start_group_there, on(computer))
    fun found(computer: String) = say(R.string.start_found, on(computer))
    fun anyFolder(computer: String) = say(R.string.start_begin_open, on(computer))
    /** Computers that could not be asked. */
    fun silent(computers: List<String>) = say(if (computers.size == 1) R.string.start_silent else R.string.start_silent_some, words.listed(computers.map(::visibleText)))

    fun say(side: StartSide): String = when (side) {
        StartSide.Cloning -> say(R.string.start_cloning)
        StartSide.Off -> say(R.string.not_connected)
        StartSide.Archived -> say(R.string.home_archived)
        is StartSide.Plain -> visibleText(side.words)
        StartSide.Public -> say(R.string.start_public)
        StartSide.Private -> say(R.string.start_private)
        is StartSide.Also -> if (side.more == 0) say(R.string.start_also_on, on(side.computer)) else say(R.plurals.start_also_on_more, side.more, on(side.computer))
    }

    /** What it means to go on with something on another computer. */
    fun say(means: StartMeans): String = when (means) {
        is StartMeans.There -> visibleText(abbreviate(means.folder)).let { if (means.fork.isEmpty()) it else say(R.string.start_on_fork, it, visibleText(means.fork)) }
        is StartMeans.Usual -> visibleText(abbreviate(means.folder))
        StartMeans.Clone -> say(R.string.start_on_clone)
        StartMeans.NotThereClone -> say(R.string.start_on_not_clone)
        StartMeans.NotThere -> say(R.string.start_on_not)
        StartMeans.Off -> say(R.string.not_connected)
    }

    /** Where something goes, by a computer's name. */
    private fun to(name: String) = BranchWords.to(visibleText(name), turkish)

    private companion object {
        const val UNNAMED = " commands it started"
    }
}
