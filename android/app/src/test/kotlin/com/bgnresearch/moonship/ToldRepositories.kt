package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject

/** The examples of what a computer tells of several Git repositories: the window's, the iPhone's and its own tests read the same two files. */
internal object Examples {
    private val repositories = JSONObject(File("../../crates/moonship/tests/repositories/told.json").readText())
    private val turns = JSONObject(File("../../crates/moonship/tests/chat/several.json").readText())

    /** One of [part] ("lists", "changes", "works") by its [name]. */
    fun repositories(part: String, name: String) = JSONObject(repositories.getJSONObject(part).getJSONObject(name).toString())

    /** The rows of the folder without Git, which hold one repository each: web. */
    fun folderOfOne() = list(repositories("lists", "inside a folder").also { list ->
        for (whole in listOfNotNull(list, list.optJSONObject("workspaceCatalog"))) whole.getJSONArray("workspaces").let { rows ->
            for (at in 0 until rows.length()) rows.getJSONObject(at).getJSONArray("repositories").remove(0)
        }
    }).workspaces

    /** An item of a chat whose project has several, by its [name], as its program says it. */
    fun said(name: String) = JSONObject(turns.getJSONObject(name).toString())
    fun words(name: String): String = turns.getString(name)

    /** The workspaces of a list, as the app reads them. */
    fun list(answer: JSONObject) = runBlocking { checkNotNull(ProjectDirectory { Reply.Text(answer.toString()) }.list()) }
}

/** A computer whose project has several repositories, as [Examples] has it, and what a tick, a commit and a push make of them there. */
internal class ToldRepositories(scope: CoroutineScope, name: String, at: Int, more: List<String>, change: (List<Repository>) -> Unit) :
    ChangesComputer(scope, mutableMapOf(), WorkWords()) {

    class Repository(val id: String, val name: String, val branch: String, files: List<Pair<String, Boolean>>, var ahead: Int,
        /** The look at all of them, but for what is told apart from it. */
        val look: JSONObject) {
        /** Its changed files, and whether each is staged. */
        var files = files

        /** Its folder is not there. */
        var gone = look.optString("problem") == RepositoryWords.GONE

        /** Its folder is there, and Git's own in it is not. */
        var bare = look.optString("problem") == BARE
    }

    /** Which row of the list it is about, and what else is in it by the names [more]. */
    private val list = Examples.repositories("lists", name).also { list ->
        val row = list.getJSONArray("workspaces").getJSONObject(at).put("terminals", JSONArray(listOf(1)))
        for (other in others(more)) row.getJSONArray("repositories").put(JSONObject(other.toString()).put("source", other.getString("folder")))
    }
    public override var rows = Examples.list(list).workspaces
    private val own = rows[at]
    val several by lazy { Repositories(this, own.id, wordsOf("row")) }

    val repositories: List<Repository> = (Examples.repositories("changes", name).getJSONArray("repositories").let { all -> List(all.length(), all::getJSONObject) } + others(more)).map {
        val (count, staged) = it.optInt("files") to it.optInt("staged")
        Repository(it.getString("id"), it.getString("name"), it.optString("branch"), List(count) { at -> "src/$at.rs" to (at < staged) }, it.optInt("ahead"), it)
    }.also(change)

    /** Why the next commit or push of one is refused, by its name. */
    val refuses = HashMap<String, String>()

    /** Those whose next commit or push goes, and whose answer never comes. */
    val loses = HashSet<String>()

    /** Those whose push runs hooks. */
    val hooks = HashSet<String>()

    /** The questions that are not answered for now: "ship web", "commit web". */
    val holds = HashSet<String>()

    /** How often its list was read anew. */
    var lists = 0
        private set

    /** What was committed and pushed there, in its order: "commit web: Fix". */
    val did = ArrayList<String>()
    private val written = HashMap<String, WorkWords>()

    init {
        fun answer(word: String, say: (Repository, List<String>) -> String) {
            answers[word] = { words ->
                val one = repositories.firstOrNull { it.id == words[1] } ?: repositories.first().takeIf { words[1] == own.id }
                if (one == null) "This workspace is not on this computer. Refresh the list." else if ("$word ${one.name}" in holds) null else say(one, words)
            }
        }
        answer("ship") { one, words -> if (words.contains("--repositories")) light() else whole(one) }
        answer("stage") { one, words -> stage(one, words, true) }
        answer("unstage") { one, words -> stage(one, words, false) }
        answer("stage-all") { one, _ -> stage(one, one.files.map { it.first }, true) }
        answer("unstage-all") { one, _ -> stage(one, one.files.map { it.first }, false) }
        answer("commit", ::commit)
        answer("push", ::push)
        answer("pr", ::request)
    }

    override fun wordsOf(workspace: String) = written.getOrPut(workspace) { WorkWords() }
    override fun several(workspace: String) = several.takeIf { row(workspace)?.id == own.id }
    override fun list() {
        lists++
        rows = rows.map { row -> row.copy(repositories = row.repositories.map { one -> one.copy(missing = repositories.firstOrNull { it.id == one.id }?.gone == true) }) }
        several.listed()
    }

    operator fun get(name: String) = repositories.first { it.name == name }
    fun id(name: String) = get(name).id
    fun changes(name: String) = book(id(name))

    /** The name of the chosen one. */
    val chosen get() = several.name(several.chosen)

    /** Opens Changes on them, and waits until it stands. */
    suspend fun open() = several.also {
        it.arrive(this)
        until { it.shown }
    }

    /** Lets go what was held back. */
    fun answerAll() {
        holds.clear()
        release()
    }

    /** It is over: neither the book of [name] nor a step for several is at work, and the button takes a press. */
    suspend fun idle(name: String = chosen) = until { changes(name).step == null && several.round == null && several.takesPress }

    private fun light(): String {
        val all = repositories.map { one ->
            val look = JSONObject("""{"added":0,"removed":0,"complete":true,"behind":0,"conflicts":0,"paused":"","problem":""}""")
            for (key in one.look.keys()) look.put(key, one.look.get(key))
            if (one.gone || one.bare) JSONObject(look, arrayOf("id", "name", "at", "folder")).put("branch", "").put("problem", if (one.gone) RepositoryWords.GONE else BARE)
            else look.put("files", one.files.size).put("staged", one.files.count { it.second }).put("ahead", one.ahead)
        }
        return JSONObject().put("version", 1).put("workspace", own.id).put("repositories", JSONArray(all)).put("found", JSONArray()).toString()
    }

    private fun whole(one: Repository): String {
        if (one.gone) return "This workspace folder moved or is unavailable. Check the folder on this computer."
        if (one.bare) return JSONObject(told()).put("workspace", one.id).put("git", false).put("branch", "").put("head", "").put("base", "").put("target", "").put("repo", "")
            .put("why", "Open a Git checkout or initialize this folder with git init.").toString()
        val waits = one.look.optBoolean("allow")
        one.look.optString("problem").let { if (it.isNotEmpty() && !waits) return it }
        val conflicts = one.look.optInt("conflicts")
        val step = if (conflicts > 0) "resolve" else if (one.files.isNotEmpty()) "commit" else if (one.ahead > 0) "push" else "none"
        val ship = JSONObject(told()).put("workspace", one.id).put("branch", one.branch).put("target", one.branch).put("repo", "acme/" + one.name).put("step", step)
            .put("files", one.files.size).put("added", one.look.optInt("added")).put("removed", one.look.optInt("removed")).put("ahead", one.ahead)
            .put("behind", one.look.optInt("behind")).put("changes", JSONArray(one.files.mapIndexed { at, (path, staged) ->
                JSONObject(changed(path, staged, status = if (at < conflicts) "U" else "M"))
            }))
        if (waits) ship.put("programs", JSONObject("""{"allowed":false,"list":[{"key":"pre-commit","hook":true}]}"""))
        one.look.optString("why").takeIf { it.isNotEmpty() }?.let { ship.put("why", it) }
        one.look.optJSONObject("pull")?.let { ship.put("pr", JSONObject(it.toString()).put("title", "Fix").put("base", "main")) }
        one.look.optString("paused").takeIf { it.isNotEmpty() }?.let {
            val named = JSONArray(one.files.take(conflicts).map { file -> file.first })
            ship.put("paused", JSONObject().put("operation", it).put("onto", "main").put("branch", one.branch).put("conflicts", named).put("unresolved", named))
        }
        return ship.toString()
    }

    private fun stage(one: Repository, words: List<String>, staged: Boolean): String {
        one.files = one.files.map { (path, was) -> path to if (path in words) staged else was }
        return """{"version":1,"message":""}"""
    }

    private fun commit(one: Repository, words: List<String>): String {
        val staged = one.files.filter { it.second }.map { it.first }
        if (words.size < 4) return JSONObject().put("version", 1).put("key", KEY).put("branch", one.branch).put("head", "1").put("paths", JSONArray(staged))
            .put("unstaged", JSONArray(one.files.map { it.first } - staged.toSet())).put("message", "Change ${one.name}").put("hooks", false).put("signed", false).toString()
        refuses.remove(one.name)?.let { return it }
        val named = words.drop(5).ifEmpty { staged }
        one.files = one.files.filter { it.first !in named }
        one.ahead++
        did += "commit ${one.name}: ${words[3]}"
        if (loses.remove(one.name)) throw LinkException(Failure.Timeout)
        return """{"version":1,"message":"Committed."}"""
    }

    private fun push(one: Repository, words: List<String>): String {
        if (words.size < 3) return """{"version":1,"key":"$KEY","branch":"${one.branch}","head":"1","remote":"origin","target":"${one.branch}",
            "destination":"origin/${one.branch}","setUpstream":false,"hooks":${one.name in hooks},"signed":false}"""
        refuses.remove(one.name)?.let { return it }
        one.ahead = 0
        did += "push ${one.name}"
        return """{"version":1,"message":"Pushed."}"""
    }

    /** The form of a pull request with its proposed words, and one that is opened. */
    private fun request(one: Repository, words: List<String>): String {
        if (words.size < 3) return """{"version":1,"key":"$KEY","repo":"acme/${one.name}","branch":"${one.branch}","head":"1","target":"${one.branch}","base":"main",
            "title":"Change ${one.name}","body":"","draft":false}"""
        refuses.remove(one.name)?.let { return it }
        did += "open ${one.name}: ${words[4]}"
        val pull = JSONObject("""{"number":9,"state":"open","checks":"none","url":"https://github.com/acme/${one.name}/pull/9"}""")
        one.look.put("pull", pull)
        return JSONObject().put("version", 1).put("created", true).put("pr", JSONObject(pull.toString()).put("title", words[4]).put("base", "main")).toString()
    }

    private companion object {
        /** What it says of one without a repository. */
        const val BARE = "There is no Git repository in this folder."

        /** Others beside the first, on a branch where nothing waits. */
        fun others(names: List<String>) = names.mapIndexed { at, name ->
            JSONObject().put("id", "%032x".format(0xa0 + at)).put("name", name).put("at", "../$name").put("folder", "/home/dev/$name").put("branch", "main")
        }
    }
}

/** What a computer with the repositories of the example [name] does, in the row [at] of its list. */
internal fun withRepositories(name: String, at: Int, more: List<String> = emptyList(), change: (List<ToldRepositories.Repository>) -> Unit = {},
    test: suspend ToldRepositories.() -> Unit) = runBlocking<Unit> {
    val job = Job(coroutineContext[Job])
    try {
        ToldRepositories(CoroutineScope(coroutineContext + job), name, at, more, change).test()
    } finally {
        job.cancel()
    }
}
