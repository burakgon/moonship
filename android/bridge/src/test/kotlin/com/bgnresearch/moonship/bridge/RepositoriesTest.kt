package com.bgnresearch.moonship.bridge

import java.io.File
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** What a computer tells of a project with several Git repositories, by the examples that its own tests hold it to. */
class RepositoriesTest {
    private val told = JSONObject(File("../../crates/moonship/tests/repositories/told.json").readText())
    private val greeting = Greeting("installation", "keeper")

    private fun told(part: String, name: String) = JSONObject(told.getJSONObject(part).getJSONObject(name).toString())

    private fun list(name: String, change: (JSONObject) -> Unit = {}): ProjectListing = runBlocking {
        ProjectDirectory { Reply.Text(told("lists", name).also(change).toString()) }.list()!!
    }

    private fun looks(name: String, workspace: String, change: (JSONObject) -> Unit = {}) = runBlocking {
        Shipping { Reply.Text(told("changes", name).also(change).toString()) }.looks(workspace)!!
    }

    @Test fun aRowNamesItsRepositoriesTheOneItsAgentsStartInFirst() {
        val list = list("beside")
        assertTrue(list.holdsRepositories)
        // Other rows or profiles take nothing of it away.
        assertTrue(list.with(list.workspaces.take(1)).holdsRepositories)
        val (project, work) = list.workspaces
        assertEquals(listOf("web" to "main", "server" to "develop"), project.repositories.map { it.name to it.branch })
        assertEquals(listOf(".", "../server"), project.repositories.map { it.at })
        // The first is the row's own folder, by the row's own id.
        assertEquals(listOf(project.id, work.id), list.workspaces.map { it.repositories[0].id })
        with(work.repositories[1]) {
            assertEquals("/home/dev/Moonship Workspaces/web-0000/fix/server" to "/home/dev/server", folder to source)
            assertFalse(missing)
        }
        // As the agents there name a file of each.
        assertEquals(listOf("src/a.rs", "../server/src/a.rs"), work.repositories.map { it.path("src/a.rs") })
    }

    @Test fun aRepositoryOfARowStandsAloneForWhatIsDoneInIt() {
        val work = list("beside").workspaces[1]
        assertSame(work, work.alone(work.repositories[0]))
        val server = work.alone(work.repositories[1])
        assertEquals(work.repositories[1].id, server.id)
        assertEquals(listOf(work.repositories[1].folder, "/home/dev/server", "ms/fix"), listOf(server.folder, server.root, server.branch))
        assertTrue(server.git && server.repositories.isEmpty())
        assertEquals(work.terminals to work.name, server.terminals to server.name)
        assertEquals(work.deletable, server.deletable)
        assertTrue(list("inside a folder").workspaces[0].let { it.alone(it.repositories[0]) }.git)
    }

    @Test fun aFolderWithoutGitHasNoRepositoryByItsOwnId() {
        for (row in list("inside a folder").workspaces) {
            assertFalse(row.git)
            assertEquals(listOf("api" to "api", "web" to "web"), row.repositories.map { it.name to it.at })
            assertTrue(row.repositories.none { it.id == row.id })
        }
    }

    @Test fun aRepositoryWhoseFolderIsGoneIsStillNamed() {
        val repositories = list("inside a repository").workspaces[0].repositories
        assertEquals(listOf("app" to false, "engine" to false, "site" to true), repositories.map { it.name to it.missing })
    }

    @Test fun aProjectOfOneRepositoryNamesNone() {
        with(list("one")) { assertTrue(holdsRepositories && workspaces.all { it.repositories.isEmpty() }) }
        with(list("an earlier version")) { assertTrue(!holdsRepositories && workspaces.single().repositories.isEmpty()) }
    }

    /** What cannot be read takes no row out of the list: it goes on as one of a project of one repository. */
    @Test fun aRowWhoseRepositoriesCannotBeReadIsStillThere() {
        val changes = listOf<(JSONArray) -> Unit>(
            { it.getJSONObject(1).put("id", it.getJSONObject(0).get("id")) }, { it.getJSONObject(1).put("folder", "server") },
            { it.getJSONObject(1).put("source", "") }, { it.getJSONObject(1).put("name", "") }, { it.getJSONObject(1).remove("at") },
            { it.getJSONObject(1).put("branch", 3) }, { it.getJSONObject(1).put("folder", "/a\u0000") }, { it.put(1, "server") },
            { rows -> repeat(64) { at -> rows.put(JSONObject(rows.getJSONObject(1).toString()).put("id", "%032x".format(at + 100))) } },
        )
        fun broken(change: (JSONArray) -> Unit) = list("beside") { all ->
            for (whole in listOfNotNull(all, all.optJSONObject("workspaceCatalog"))) change(whole.getJSONArray("workspaces").getJSONObject(1).getJSONArray("repositories"))
        }.workspaces
        for (change in changes) {
            val rows = broken(change)
            assertEquals(listOf(2, 0), rows.map { it.repositories.size })
            assertEquals("ms/fix", rows[1].name)
        }
        val rows = list("beside") { all ->
            for (whole in listOfNotNull(all, all.optJSONObject("workspaceCatalog"))) whole.getJSONArray("workspaces").getJSONObject(0).put("repositories", "web")
        }.workspaces
        assertEquals(listOf(0, 2), rows.map { it.repositories.size })
    }

    @Test fun oneLookTellsWhatWaitsInEach() {
        fun looks(name: String, row: Int): List<RepositoryLook> {
            val work = list(name).workspaces[row]
            val looks = looks(name, work.id)
            return work.repositories.map { looks.getValue(it.id) }
        }
        val beside = looks("beside", 1)
        assertEquals(listOf(listOf(3, 2, 0), listOf(0, 0, 1)), beside.map { listOf(it.files, it.staged, it.ahead) })
        with(beside[0]) { assertTrue(added == 42 && removed == 7 && complete && paused.isEmpty()) }
        assertEquals(listOf(12 to "passing", 8 to "failing"), beside.map { it.pull!!.number to it.pull.checks })
        assertEquals("https://github.com/acme/server/pull/8", beside[1].pull!!.url)
        val folder = looks("inside a folder", 1)
        assertEquals(listOf(2 to "merge", 0 to ""), folder.map { it.conflicts to it.paused })
        assertNull(folder[0].pull)
        val inside = looks("inside a repository", 0)
        assertEquals(listOf(true, false, true), inside.map { it.complete })
        assertEquals(2, inside[1].behind)
        assertEquals(listOf("", "", "Its folder is not there."), inside.map { it.problem })
        assertTrue(inside.none { it.waits })
    }

    @Test fun aLookIsOfTheRowItWasAskedForAndGoesPastWhatNobodyKnows() = runBlocking {
        val (project, work) = list("beside").workspaces
        // The answer for another row says nothing of this one.
        val other = runCatching { looks("beside", project.id) }.exceptionOrNull() as LinkException
        assertEquals(Failure.Invalid, other.failure)
        // One of its own programs that waits for a yes, a word nobody knows, a count that is none, and a request without a page.
        val odd = looks("beside", work.id) { all ->
            all.put("repositories", JSONArray().put(JSONObject().put("id", work.id).put("branch", "main").put("allow", true).put("paused", "sleep").put("files", -3)
                .put("pull", JSONObject().put("number", 3).put("state", "open"))).put(JSONObject().put("id", "")).put(7))
        }
        assertEquals(RepositoryLook("main", complete = false, waits = true), odd.getValue(work.id))
        assertEquals(1, odd.size)
        // One asks for it by the row's id, and a computer that knows no such look has none.
        val asked = mutableListOf<List<String>>()
        val older = Shipping { request ->
            val wire = Reader(request.frame.copyOfRange(4, request.frame.size))
            assertEquals(56, wire.byte())
            asked += List(wire.int()) { wire.string() }
            throw LinkException(Failure.Remote, "Unknown Projects command.")
        }
        assertNull(older.looks(work.id))
        assertEquals(listOf(listOf("ship", work.id, "--repositories")), asked)
    }

    @Test fun aRepositoryReadWholeSaysTheSameAsTheLook() = runBlocking {
        val seen = PullRequest(8, "", "https://github.com/acme/server/pull/8", "open", "none")
        fun look(more: String, before: String = "ms/fix") = runBlocking {
            val ship = Shipping {
                Reply.Text("""{"version":1,"workspace":"w1","git":true,"branch":"ms/fix","head":"0123456789","base":"main","files":2,"added":4,"removed":1,
                    "linesComplete":true,"ahead":1,"behind":3,"published":true,"remote":"origin","target":"ms/fix","repo":"acme/server","refresh":false,
                    "checked":false,"server":true,"pr":null,"next":"commit","reason":""$more}""".replace("\n", ""))
            }.status("w1")!!
            RepositoryLook.of(ship, RepositoryLook(before, pull = seen))
        }
        fun file(path: String, status: Char, staged: Boolean) = """{"path":"$path","from":"","status":"$status","staged":$staged,"unstaged":${!staged}}"""
        val plain = look(""","changes":[${file("a", 'M', true)},${file("b", 'M', false)}]""")
        // It asked no server: the pull request that was seen before stays, but not over another branch, nor where the server knows of none.
        assertEquals(RepositoryLook("ms/fix", 2, 1, 4, 1, true, 1, 3, pull = seen), plain)
        assertNull(look("", before = "main").pull)
        val asked = ShipStatus("w1", "ms/fix", "", "main", 0, 0, 0, true, 0, true, "", "", "", false, true, null, "none", "")
        assertNull(RepositoryLook.of(asked, RepositoryLook("ms/fix", pull = seen)).pull)
        val told = RepositoryLook.of(asked.copy(ahead = 2, remoteless = true, programs = OwnPrograms(false, true),
            pr = PullRequest(9, "Fix", "https://x.dev/9", "draft", "running"),
            paused = GitPaused("rebase", "main", "ms/fix", 0, 0, listOf("a", "b"), listOf("b"), emptyList(), emptyList())), RepositoryLook("ms/fix", pull = seen))
        assertEquals(0, told.ahead)
        assertTrue(told.waits && told.changed)
        assertEquals(1 to "rebase", told.conflicts to told.paused)
        assertEquals(9 to "draft", told.pull!!.number to told.pull.state)
        // A conflict that no operation waits for, as one that came back from the stash: Git has it staged, and it cannot be committed.
        val left = look(""","changes":[${file("a", 'U', true)},${file("b", 'M', true)}]""")
        assertEquals(Triple(1, 1, ""), Triple(left.conflicts, left.staged, left.paused))
    }

    @Test fun twoLooksSawTheSameWhereTheyCountTheSame() {
        val one = RepositoryLook("main", 2, 0, 4, 1, ahead = 1)
        assertTrue(one.changed && one.counts(one.copy()))
        // Lines that one of them did not count to the end say nothing, nor does a pull request.
        assertTrue(one.counts(one.copy(added = 3, complete = false)) && one.copy(complete = false).counts(one.copy(removed = 9)))
        assertTrue(one.counts(one.copy(pull = PullRequest(8, "", "https://x.dev/8", "open", "none"))))
        for (other in listOf(one.copy(added = 5), one.copy(branch = "dev"), one.copy(staged = 1), one.copy(files = 3), one.copy(ahead = 0),
            one.copy(behind = 1), one.copy(conflicts = 1), one.copy(paused = "merge"))) assertFalse(one.counts(other))
        assertFalse(RepositoryLook("main", ahead = 1).changed)
        assertTrue(RepositoryLook("main", paused = "merge").changed)
    }

    @Test fun theChangesAndTheFilesOfARepositoryAreAskedForByItsId() = runBlocking {
        val repository = list("beside").workspaces[1].repositories[1]
        val name = ByteArray(16).also { it[15] = 4 }
        val began = "ab".repeat(20)
        val seen = mutableListOf<Int>()
        val project = Project(repository.id, repository.folder) { request ->
            val wire = Reader(request.frame.copyOfRange(4, request.frame.size))
            val tag = wire.byte()
            assertEquals(0, wire.int())
            assertArrayEquals(name, wire.blob())
            seen += tag
            if (tag == 45) {
                assertArrayEquals(byteArrayOf(3), wire.blob())
                repeat(2) { assertEquals(20, wire.blob().size) }
                wire.finish()
                Reply.Project(Writer().apply { tag(1); string(repository.folder); string("ms/fix"); int(1); string("src/main.rs"); string(""); flag(false); int('M'.code) }.data())
            } else {
                assertEquals(0, wire.int())
                wire.finish()
                // Its folder as the computer names it, which may be another way to the same.
                Reply.Project(Writer().apply { byte(1); string("/private" + repository.folder); blob(ByteArray(32)); flag(true); int(1); string("src/main.rs") }.data())
            }
        }
        val changes = project.review.list(project.review.turn(began, began, "Turn 1", "turn"))
        assertEquals(listOf("src/main.rs"), changes.changes.map { it.path })
        assertEquals("/private" + repository.folder, project.documents(greeting).catalog().root)
        assertEquals(listOf(45, 47), seen)
        // The Terminals' own things have no such way: neither the commits of a folder nor its other workspaces.
        assertTrue(runCatching { project.commits(greeting) }.exceptionOrNull() is LinkException)
        assertTrue(runCatching { project.workspaces() }.exceptionOrNull() is LinkException)
        assertEquals(2, seen.size)
        for (id in listOf("", "3", "00".repeat(17), "0G".repeat(16), "0A".repeat(16)))
            assertTrue(runCatching { Project(id, "/work") { error(it.toString()) } }.exceptionOrNull() is LinkException)
    }

    @Test fun aRepositoryThatCannotBeReadSaysWhy() = runBlocking {
        val id = list("beside").workspaces[0].id
        for ((words, issue) in listOf("This file has no lines to show." to ProjectIssue.Unsupported,
            "This workspace or its folder is gone. Refresh Changes." to ProjectIssue.Gone))
            expectIssue(issue) { Project(id, "/home/dev/web") { Reply.Project(Writer().apply { tag(0); string(words) }.data()) }.review.list() }
        // The word for a folder that is gone is this phone's alone: the wire's numbers go on ending where they did.
        val refused = runCatching {
            Project(12, "/repo") { Reply.Project(Writer().apply { tag(0); int(ProjectIssue.Gone.ordinal) }.data()) }.workspaces()
        }.exceptionOrNull()
        assertTrue(refused is LinkException)
    }
}
