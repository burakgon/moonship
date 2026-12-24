package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONArray
import org.json.JSONObject

/* New work in a project with several repositories: each that is ticked gets the branch, from a starting point of its own. Their computer says which can, and where
 * each starts; a person changes both on the sheet that one more press on "New Branch" opens. A project with one repository has none of this. */

/** What a person chose of them for what is written, kept with it. The repositories go by their ids in the project. */
internal data class StartTicks(
    /** Those that get the branch. None until a tick was turned by hand: they are as the computer has them until then. */
    val on: Set<String>? = null,
    /** The branch it starts from in those one was chosen for, by its name there. */
    val from: Map<String, String> = emptyMap(),
) {
    fun json(): JSONObject = JSONObject().putOpt("on", on?.let { JSONArray(it.sorted()) }).put("from", JSONObject(from))

    companion object {
        fun of(json: JSONObject): StartTicks {
            val from = json.optJSONObject("from")
            return StartTicks(json.optJSONArray("on")?.let { all -> (0 until all.length()).mapNotNullTo(HashSet()) { all.opt(it) as? String } },
                from?.keys()?.asSequence()?.mapNotNull { id -> (from.opt(id) as? String)?.let { id to it } }?.toMap().orEmpty())
        }

        /** Each goes on from the branch that the work [item] has there. The project's own goes on from it too where the work was made before there were others. Null where
         * the project has one. */
        fun of(item: WorkspaceInfo, listing: ProjectListing): StartTicks? {
            val all = listing.primary(item.root)?.takeIf { it.hasSeveral }?.repositories ?: return null
            val has = if (item.repositories.isEmpty()) mapOf(item.root to item.branch) else item.repositories.associate { it.source to it.branch }
            return StartTicks(from = all.mapNotNull { one -> has[one.source]?.let { one.id to it.ifEmpty { HEAD } } }.toMap())
        }
    }
}

/** What a branch is called where none is checked out, but a commit. */
internal const val HEAD = "HEAD"

/** The repositories of a project as new work would get a branch in them now, by what their computer [told] and what a person chose. [source] is the row its page is of,
 * and [project] that of the project's own folder. */
internal class StartSeveral private constructor(private val told: StartBranches, source: WorkspaceInfo, project: WorkspaceInfo?, private val chosen: StartTicks) {
    class One(
        val id: String,
        /** What its branches are asked for by: its id in the work that the page is of, where that has it. */
        val asks: String,
        val name: String,
        /** The same as a row and a sentence of the card say it. */
        val short: String,
        /** The project's own, in which its agents start. */
        val own: Boolean,
        val ticked: Boolean,
        /** Why no branch can start there, in the computer's words. */
        val why: String,
        /** What it starts from where nothing is chosen, and what is checked out where the page is of. */
        val usual: BranchBase?, val here: BranchBase?,
        /** The branch chosen for it, by its name. */
        val chosen: String?,
        /** The way to it in the new work from where its agent starts; "" where its computer does not say. */
        val at: String,
    ) {
        private val base get() = if (chosen == HEAD) here else usual
        /** It starts from a commit no branch is at. */
        val commit get() = (chosen ?: usual?.name) == HEAD
        /** What it starts from, as a person knows it: a branch by its name, the default one by its own wherever its newest commit is, and a commit by the start of its number. */
        val from: String get() = if (commit) base?.short.orEmpty().take(7) else chosen ?: usual?.name?.removePrefix("origin/").orEmpty()
        fun starts(base: BranchBase) = base.name == (chosen ?: usual?.name)

        /** Its files as they are on that branch, each by the way [at] to it. */
        fun files(at: String): StartFiles? {
            val name = chosen ?: usual?.name ?: return null
            val base = listOfNotNull(usual, here).firstOrNull { it.name == name }
            return StartFiles(asks, at, base?.key, name.takeIf { base == null })
        }
    }

    /** Why the tick of one stays as it is. */
    enum class Fixed {
        /** Every new branch is made in the project's own. */
        Own,
        /** It is made in one at least. */
        Last,
        /** None can start there. */
        Never
    }

    val ones: List<One>

    init {
        val all = told.repositories.mapIndexed { at, one ->
            val known = project?.repositories?.let { rows -> rows.firstOrNull { it.id == one.id } ?: rows.firstOrNull { it.name == one.name } }
            val there = source.repositories.let { rows -> rows.firstOrNull { known != null && it.source == known.source } ?: rows.firstOrNull { it.name == one.name } }
            val own = at == 0 && (project ?: source).git
            One(one.id, (if (there == null && own && source.repositories.isEmpty()) source.id else there?.id) ?: one.id, one.name, RepositoryWords.short(one.name, told.repositories.map { it.name }), own,
                one.why.isEmpty() && (own || chosen.on?.contains(one.id) ?: one.ticked), one.why, one.from, one.here, chosen.from[one.id], one.at)
        }
        // Somewhere it has to be.
        val first = if (all.none { it.ticked }) all.firstOrNull { it.why.isEmpty() } else null
        ones = all.map { if (it === first) One(it.id, it.asks, it.name, it.short, it.own, true, it.why, it.usual, it.here, it.chosen, it.at) else it }
    }

    val taking get() = ones.filter { it.ticked }
    /** Nothing is committed where a branch has to start: in the project's own, or in any of them where its folder is in no Git. */
    val stuck get() = ones.firstOrNull { it.own }?.why?.isNotEmpty() ?: ones.all { it.why.isNotEmpty() }
    /** The project's own, where it is the one that keeps the others from starting. */
    val lacks: String? get() = ones.firstOrNull { it.own && it.why.isNotEmpty() }?.short
    val loose get() = told.loose
    val large get() = told.large
    /** The branches that came along are of this one. */
    val first: One? get() = told.repositories.firstOrNull { it.ticked }?.let { one -> ones.firstOrNull { it.id == one.id } } ?: ones.firstOrNull()

    /** What "@" names files of in the new work: of the project's own, or of what goes along from the folder [source] where that is in no Git, and then of the others that
     * get the branch. */
    fun files(source: String): List<StartFiles>? {
        val own = ones.firstOrNull { it.own }
        val first = if (own == null) StartFiles(source) else own.files("") ?: return null
        return listOf(first) + taking.filter { it !== own && it.at.isNotEmpty() }.mapNotNull { it.files(it.at) }
    }

    fun fixed(one: One): Fixed? = when {
        one.why.isNotEmpty() -> Fixed.Never
        one.own -> Fixed.Own
        one.ticked && taking.size == 1 -> Fixed.Last
        else -> null
    }

    /** What is chosen once the tick of [one] was turned. */
    fun turned(one: One): StartTicks {
        val on = taking.mapTo(HashSet()) { it.id }
        if (fixed(one) == null && !on.remove(one.id)) on.add(one.id)
        return chosen.copy(on = on)
    }

    /** The same once [one] is to start from [base]. */
    fun starting(one: One, base: BranchBase) =
        chosen.copy(from = if (base.name == one.usual?.name) chosen.from - one.id else chosen.from + (one.id to base.name))

    /** What is asked for, as it is written down with the words. [named]: the next new branch is made in the same ones. */
    fun asked(named: Boolean) = StartTicks(if (named) taking.mapTo(HashSet()) { it.id } else chosen.on, chosen.from)

    companion object {
        /** Null where one is told, or none. [place]: a branch that was chosen while the project had one is what the first of them starts from. */
        fun of(told: StartBranches, source: WorkspaceInfo, project: WorkspaceInfo?, ticks: StartTicks?, place: StartPlace?): StartSeveral? {
            val first = told.repositories.takeIf { it.size > 1 }?.first() ?: return null
            val chosen = ticks ?: StartTicks()
            val before = (place as? StartPlace.From)?.name?.takeIf { first.id !in chosen.from }
            return StartSeveral(told, source, project, if (before == null) chosen else chosen.copy(from = chosen.from + (first.id to before)))
        }
    }
}
