package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/* What a computer has for new work beside the projects of its list: where a new one goes there, the folders that are none yet, the repositories a person has on GitHub, what
 * stands at an address, and what another computer would not get of a project. All of it is only read. */

/** Where work can go on a computer. */
data class Places(
    val home: String,
    /** The folder new projects go into, and whether it is there already. */
    val usual: String,
    val usualThere: Boolean = true,
    /** Where new ones were put last, the newest first: never [usual]. */
    val last: List<String> = emptyList(),
    /** The folders of no project that work is offered in: those that are there. */
    val general: List<String> = emptyList(),
    val git: Boolean = true,
    /** The line that installs Git there; "" where none is known. */
    val gitInstall: String = "",
    /** Who is signed in to GitHub there, "" for nobody; none where the computer has no program that could tell. */
    val github: String? = null,
    /** What is no project yet: those an agent worked in come first, the newest first. */
    val folders: List<FoundFolder> = emptyList(),
) {
    /** Those of them in which an agent worked. */
    val worked get() = folders.filter { it.agents.isNotEmpty() }

    internal companion object {
        fun of(json: JSONObject) = Places(
            json.text("home").also { verify(it.wholeFolder()) }, json.text("usual").also { verify(it.wholeFolder()) }, json.opt("usualThere") != false,
            json.optJSONArray("last").folders().take(3), json.optJSONArray("general").folders().take(16), json.opt("git") != false, json.written("gitInstall"),
            (json.opt("github") as? String)?.take(100),
            json.optJSONArray("folders").objects().take(500).mapNotNull(FoundFolder::of).distinctBy { it.folder })
    }
}

/** A folder of a computer that is no project yet. */
data class FoundFolder(
    val folder: String,
    /** The repository it was cloned from, as `server/owner/name`; "" where it has none, and the others it knows. */
    val origin: String = "",
    val remotes: List<String> = emptyList(),
    val git: Boolean = origin.isNotEmpty(),
    /** The agents that worked in it, by the computer's names for them, and when the last did, in seconds since 1970; 0 where none did. */
    val agents: List<String> = emptyList(),
    val last: Long = 0,
) {
    val name get() = folder.substringAfterLast('/')

    internal companion object {
        fun of(json: JSONObject): FoundFolder? {
            val folder = (json.opt("folder") as? String)?.takeIf { it.wholeFolder() } ?: return null
            return FoundFolder(folder, json.origin("origin"), json.optJSONArray("remotes").origins(), json.opt("git") == true,
                json.optJSONArray("agents").strings().filter { it.safeLabel() }.take(8), (json.opt("last") as? Number)?.toLong()?.coerceAtLeast(0) ?: 0)
        }
    }
}

/** The repositories a person has on GitHub, as the program of theirs on a computer tells them. */
class OwnRepositories(
    /** Who is signed in there. */
    val login: String, val repositories: List<OwnRepository>) {
    internal companion object {
        fun of(json: JSONObject) = OwnRepositories(json.written("login"), json.getJSONArray("repositories").objects().take(2000).mapNotNull { row ->
            val name = (row.opt("name") as? String)?.takeIf { it.safeLabel(256) && it.count { c -> c == '/' } == 1 } ?: return@mapNotNull null
            OwnRepository(name, row.opt("private") == true, row.written("about"), row.written("pushed"))
        }.distinctBy { it.name.lowercase() })
    }
}

data class OwnRepository(
    /** `owner/name`. */
    val name: String,
    /** Only those can read it who were let in. */
    val closed: Boolean = false, val about: String = "",
    /** When something was pushed there last, as GitHub writes it. */
    val pushed: String = "",
) {
    val place get() = RepositoryPlace(RepositoryPlace.GITHUB, name.substringBefore('/'), name.substringAfter('/'))
}

/** What a computer found at an address, and where a clone of it would go there. */
data class Looked(
    val state: State,
    /** What the server said, in one line. */
    val why: String = "",
    val origin: String = "",
    /** The branch it stands on by itself, and the one the address is about; "" where that is not known. */
    val main: String = "",
    val branch: String = "",
    /** The pull request the address is about. */
    val pull: LookedPull? = null,
    /** What would let the computer read it. */
    val sign: Sign = Sign.None,
    val folder: String = "",
    /** The folder is in one of its owner, as another of its name stands in the usual place. */
    val byOwner: Boolean = false,
) {
    enum class State { Open, Refused, Missing, Silent, Empty, NoGit }
    enum class Sign { None, GitHub, Key }

    /** A plain no: nothing but that stops a clone, for a server that is slow or silent may still give it. */
    val closed get() = state == State.Refused || state == State.Missing

    /** The repository is there, and what its address is about is not in it, as [why] says. */
    val lacks get() = state == State.Open && branch.isEmpty() && pull == null && why.isNotEmpty()

    internal companion object {
        fun of(json: JSONObject) = Looked(
            when (json.text("state")) {
                "open" -> State.Open
                "refused" -> State.Refused
                "missing" -> State.Missing
                "empty" -> State.Empty
                "nogit" -> State.NoGit
                // What only a later version tells apart stops nothing.
                else -> State.Silent
            }, json.written("why"), json.origin("origin"), json.written("default"), json.written("branch"),
            (json.opt("pull") as? JSONObject)?.let { pull ->
                (pull.opt("number") as? Int)?.takeIf { it > 0 }?.let { LookedPull(it, pull.written("title"), pull.written("branch"), pull.written("from")) }
            },
            when (json.opt("signIn")) {
                "github" -> Sign.GitHub
                "key" -> Sign.Key
                else -> Sign.None
            }, json.folder("folder"), json.opt("byOwner") == true)
    }
}

data class LookedPull(val number: Int, val title: String = "", val branch: String = "",
    /** The repository its branch is in, `owner/name`. */
    val from: String = "")

/** What stands where a folder is to be made. */
data class Checked(
    val folder: String,
    val taken: Taken = Taken.No,
    /** The project that has it, by its id. */
    val project: String = "",
    /** The folders over it that would be made too, the first of them first. */
    val makes: List<String> = emptyList(),
    /** The person's programs can write there. */
    val writes: Boolean = true,
    /** The repository or the project around it, by its name. */
    val inside: String = "",
    /** A folder stands there that has nothing in it. */
    val empty: Boolean = false,
) {
    enum class Taken { No, Project, Folder, File }

    internal companion object {
        fun of(json: JSONObject) = Checked(json.text("folder").also { verify(it.wholeFolder()) },
            when (json.opt("taken")) {
                "project" -> Taken.Project
                "folder" -> Taken.Folder
                "file" -> Taken.File
                else -> Taken.No
            }, json.written("project"), json.optJSONArray("makes").folders(), json.opt("writes") != false, json.optJSONObject("inside")?.written("name").orEmpty(), json.opt("empty") == true)
    }
}

/** What another computer would not get of a project in its folder on this one. */
data class LeftBehind(
    /** Commits that were not pushed, and files that were changed since. */
    val commits: Int = 0,
    val changed: Int = 0,
    /** Files with secrets, which Git does not keep. */
    val secrets: List<SecretFile> = emptyList(),
) {
    val nothing get() = commits == 0 && changed == 0 && secrets.isEmpty()

    internal companion object {
        fun of(json: JSONObject) = LeftBehind(json.some("commits"), json.some("changed"), SecretFile.list(json.optJSONArray("private")))
        private fun JSONObject.some(field: String) = (opt(field) as? Int)?.coerceAtLeast(0) ?: 0
    }
}

/** A file with secrets, by its path in its project. */
data class SecretFile(val path: String, val size: Long = 0) {
    internal fun json() = JSONObject().put("path", path).put("size", size)

    internal companion object {
        fun list(rows: JSONArray?): List<SecretFile> = rows.objects().take(50).mapNotNull { row ->
            val path = (row.opt("path") as? String)?.takeIf { it.safeLabel(4096) && !it.startsWith('/') && ".." !in it.split('/') } ?: return@mapNotNull null
            SecretFile(path, (row.opt("size") as? Number)?.toLong()?.coerceAtLeast(0) ?: 0)
        }.distinctBy { it.path }
    }
}

suspend fun ProjectDirectory.places(): Places = call("places") { Places.of(this) }

/** All of the person's own on GitHub, for a word that is looked for on this phone. */
suspend fun ProjectDirectory.ownRepositories(): OwnRepositories = call("repositories", "--all") { OwnRepositories.of(this) }

/** What GitHub itself finds for [words]. */
suspend fun ProjectDirectory.repositoriesLike(words: String): OwnRepositories = call("repositories", "--find", words) { OwnRepositories.of(this) }

/** Asks the server of an [address] on the computer that would clone it, into [folder] where one was chosen. */
suspend fun ProjectDirectory.look(address: String, folder: String? = null): Looked = call(*listOfNotNull("look", address, folder).toTypedArray()) { Looked.of(this) }

suspend fun ProjectDirectory.check(folder: String): Checked = call("check", folder) { Checked.of(this) }

suspend fun ProjectDirectory.left(root: String): LeftBehind = call("left", root) { LeftBehind.of(this) }

/** One of the files with secrets that [left] told, whole. */
suspend fun ProjectDirectory.leftFile(root: String, path: String): ByteArray = call("left-file", root, path) {
    text("data").also { verify(it.length <= SECRET_MOST) }.fromBase64()
}

/** The most a file with secrets has as it travels: half a megabyte, written in letters. */
private const val SECRET_MOST = 720_000

/** Words as they were written, "" where there are none. */
internal fun JSONObject.written(field: String, most: Int = 2000): String = (opt(field) as? String)?.take(most).orEmpty()
internal fun JSONObject.folder(field: String): String = (opt(field) as? String)?.takeIf { it.wholeFolder() }.orEmpty()
/** A repository as `server/owner/name`; "" where there is none, or it is no such. */
internal fun JSONObject.origin(field: String): String = (opt(field) as? String)?.takeIf { it.safeLabel(1024) && RepositoryPlace.of(it) != null }.orEmpty()
internal fun JSONArray?.origins(): List<String> = strings().filter { it.safeLabel(1024) && RepositoryPlace.of(it) != null }.take(32)
internal fun JSONArray?.folders(): List<String> = strings().filter { it.wholeFolder() }.distinct()
