package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ProjectDirectoryTest {
    private val listing = """
        {"version":1,"workspaces":[
          {"id":"one","project":"Işık","root":"/work/Işık","name":"main","folder":"/work/Işık",
           "branch":"main","stage":"doing","terminals":[7,14],"issue":""},
          {"id":"two","project":"Işık","root":"/work/Işık","name":"docs","folder":"/work/docs",
           "branch":"docs","stage":"review","terminals":[],"issue":"team/isik#42"},
          {"id":"three","project":"Işık","root":"/other/Işık","name":"Işık","folder":"/other/Işık",
           "branch":"","stage":"todo","terminals":[9],"issue":""}
        ],"bots":[],"agents":["orbit"]}
    """.trimIndent()

    @Test fun aSharedFolderStillHasTwoIndependentWorkspaces() = runBlocking {
        val response = listing.replace("/work/docs", "/work/Işık").replace("\"stage\":\"review\"",
            "\"shared\":true,\"deletable\":true")
            .replace("\"bots\":[]", "\"workspaceTasks\":true,\"taskAgents\":[\"claude\"],\"sharedWorkspaces\":true")
        val snapshot = ProjectDirectory { Reply.Text(response) }.list()!!
        assertTrue(snapshot.sharedWorkspaces && snapshot.workspaceTasks)
        assertEquals(listOf("claude"), snapshot.taskAgents)
        assertTrue(snapshot.workspaces[1].shared && snapshot.workspaces[1].deletable)
        assertEquals("one", snapshot.workspace(14)?.id)
    }

    /** Where workspaces share a folder a computer answers with each folder once, for the apps of before, and with the whole list inside that. */
    @Test fun whereWorkspacesShareAFolderTheWholeListInsideTheAnswerIsRead() = runBlocking {
        fun row(id: String, name: String, terminals: String, more: String = "") =
            """{"id":"$id","project":"Ay","root":"/Ay","name":"$name","folder":"/Ay","git":true,"branch":"main","stage":"doing","terminals":[$terminals],"issue":""$more}"""
        val whole = """{"version":1,"workspaces":[${row("a", "main", "3", ""","shared":true""")},${row("b", "東京", "7", ""","shared":true""")}],
            "bots":[],"agents":["claude"],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":["claude"],"chatAgents":["claude"],
            "profiles":[{"id":"claude@work","agent":"claude","title":"Claude Code · Work"}]}"""
        fun told(whole: String) = """{"version":1,"workspaces":[${row("a", "main", "3,7")}],"bots":[],"agents":["claude"],"workspaceCatalog":$whole}"""
        val list = ProjectDirectory { Reply.Text(told(whole)) }.list()!!
        assertEquals(listOf("main" to listOf(3), "東京" to listOf(7)), list.workspaces.map { it.name to it.terminals })
        assertTrue(list.sharedWorkspaces && list.workspaceTasks && list.workspaces.all { it.shared })
        assertEquals(listOf("claude"), list.chatAgents)
        assertEquals(listOf("claude@work"), list.profiles?.map { it.id })
        // One within that one is none that a computer writes.
        assertThrows(LinkException::class.java) { runBlocking { ProjectDirectory { Reply.Text(told(told(whole))) }.list() } }
        assertThrows(LinkException::class.java) { runBlocking { ProjectDirectory { Reply.Text(told("[]")) }.list() } }
        Unit
    }

    /** What is open in a project stands in one strip, on a branch or not: in the list its rows stand beside each other, and a press on one of them changed all the
     * tabs. Beside each other in one folder stand those with the same files, whatever each was begun as. */
    @Test fun theTabsOfAProjectStandInOneStrip() {
        fun row(id: String, folder: String, vararg terminals: Int, root: String = "/orbit", temp: Boolean = false) =
            WorkspaceInfo(id, root.drop(1), root, id, folder, "main", terminals.toList(), temp = temp)
        val listing = ProjectListing(listOf(row("main", "/orbit", 48), row("tests", "/orbit", 42, 45), row("bench", "/orbit", 43), row("apart", "/orbit-apart", 50, 51),
            row("notes", "/notes", 60, root = "/notes"), row("quick", "/tmp/quick", 70, root = "/tmp/quick", temp = true), row("", "/home", 80, 81, root = "/home")))
        // As they stand on the computer, and not as their rows come.
        val order = listOf(42, 50, 43, 60, 48, 45, 70, 81, 80, 51)
        val all = listOf(42, 50, 43, 48, 45, 51)
        for (terminal in all) assertEquals("$terminal", all, listing.strip(terminal, order))
        assertEquals("another project", listOf(60), listing.strip(60, order))
        assertEquals("a session without a project", listOf(70), listing.strip(70, order))
        assertEquals("a folder of no project", listOf(80, 81), listing.strip(81, order))
        assertNull(listing.strip(99, order))
        for (terminal in listOf(42, 43, 45, 48)) assertEquals("$terminal", listOf(42, 43, 48, 45), listing.folder(terminal, order))
        assertEquals("on a branch, in a folder of its own", listOf(50, 51), listing.folder(50, order))
        assertEquals(listOf(70), listing.folder(70, order))
        assertNull(listing.folder(99, order))
        // One that closed is there no more, though the rows still say so.
        assertEquals(listOf(43, 48, 50), listing.strip(43, listOf(43, 48, 50)))
        assertEquals(listOf(43, 48), listing.folder(43, listOf(43, 48, 50)))
    }

    /** What has a workspace's ports: the first that a Terminal's programs have; one of no Terminal, and what is no port, are left out. */
    @Test fun theFirstPortOfATerminalsProgramsIsTheOneOfItsServer() = runBlocking {
        val asked = mutableListOf<Request>()
        suspend fun told(answer: String) = ProjectDirectory { asked += it; Reply.Text(answer) }.servers("one")
        assertEquals(mapOf(7 to 21340, 12 to 21344), told("""{"version":1,"port":21340,"inUse":[
            {"port":21342,"program":"node","terminal":7},{"port":21340,"program":"node","terminal":7},{"port":21344,"terminal":12},
            {"port":21341,"program":"ruby"},{"port":0,"terminal":8},{"port":65536,"terminal":8},{"port":21343,"terminal":-1},{"terminal":9},"x"]}"""))
        assertEquals("A workspace without ports of its own", emptyMap<Int, Int>(), told("""{"version":1}"""))
        // Only read: it may be asked again on the next connection, and holds up no other way to the computer.
        assertEquals(listOf(false, false), asked.map { it.blocksRecovery })
    }

    @Test fun aComputerSaysThatItGivesItsWorkspacesPorts() = runBlocking {
        suspend fun list(more: String) = ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", "\"bots\":[]$more")) }.list()!!
        assertFalse(list("").ports)
        val giving = list(""","ports":true""")
        assertTrue(giving.ports && giving.with(workspaces = giving.workspaces.take(1)).ports)
    }

    /** New work in a project's own folder has a row there with the same folder: by that alone a tab opened from it came under the project's. */
    @Test fun aNewTabOpensInTheRowItWasAskedFromWhereTwoHaveOneFolder() {
        fun row(id: String, terminal: Int) = WorkspaceInfo(id, "orbit", "/w/orbit", id, "/w/orbit", "main", listOf(terminal), shared = true)
        val rows = listOf(row("orbit", 1), row("measure", 2))
        val words = listOf("chat:claude@work", "--model", "opus")
        fun asked(listing: ProjectListing, terminal: Int) = listing.opening(words, listing.workspace(terminal)!!).frame.toList()
        val listing = ProjectListing(rows, sharedWorkspaces = true, profiles = emptyList())
        assertEquals(Request.workspaceProgram("measure", words, "/w/orbit").frame.toList(), asked(listing, 2))
        assertEquals(Request.workspaceProgram("orbit", words, "/w/orbit").frame.toList(), asked(listing, 1))
        // The row by its id, then the words, the folder and no variables, as a tab asked for by its folder says them.
        val byFolder = Request.open(words, "/w/orbit").frame.toList()
        assertEquals(byFolder.drop(6), asked(listing, 2).drop(6 + 4 + "measure".length))
        // One of before keeps one row to a folder, or finds an agent outside its PATH only so; and what it lists by itself has no id.
        for (older in listOf(ProjectListing(rows, profiles = emptyList()), ProjectListing(rows, sharedWorkspaces = true),
            ProjectListing(listOf(row("", 2)), sharedWorkspaces = true, profiles = emptyList()))) assertEquals(byFolder, asked(older, 2))
    }

    /** CONTRACT §2, starting one: Chat only for what `chatAgents` names, nothing where the field is missing. */
    @Test fun aComputerNamesTheAgentsItCanHoldAChatWith() = runBlocking {
        val tasks = "\"workspaceTasks\":true,\"taskAgents\":[\"claude\",\"agy\"]"
        val chats = listing.replace("\"bots\":[]", "$tasks,\"chatAgents\":[\"claude\",\"antigravity\"]")
        assertEquals(listOf("claude", "antigravity"), ProjectDirectory { Reply.Text(chats) }.list()!!.chatAgents)
        assertEquals(emptyList<String>(), ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", tasks)) }.list()!!.chatAgents)
        assertEquals("chat:claude", AgentProgram.Claude.chat)
        assertEquals("chat:antigravity", AgentProgram.Antigravity.chat)
        assertThrows(LinkException::class.java) {
            runBlocking { ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", "$tasks,\"chatAgents\":[\"no way\"]")) }.list() }
        }
        Unit
    }

    /** 0.29: the colour and the mark a project chose stand on each of its rows; one this phone does not know is left unread. */
    @Test fun aProjectsChosenColourAndMarkAreReadAndOneUnknownLeavesItsOwn() = runBlocking {
        val chosen = listing
            .replace("\"stage\":\"doing\"", "\"color\":\"teal\",\"mark\":\"🚀\"")
            .replace("\"stage\":\"review\"", "\"color\":\"mauve\",\"mark\":\"ABC\"")
            .replace("\"stage\":\"todo\"", "\"color\":7,\"mark\":\"Or\"")
        val rows = ProjectDirectory { Reply.Text(chosen) }.list()!!.workspaces
        assertEquals(listOf(3, null, null), rows.map { it.color })
        assertEquals(listOf("🚀", "", "Or"), rows.map { it.mark })
        assertEquals(listOf("one", "two", "three"), rows.map { it.id })
    }

    /** What a person pinned or archived stands on the rows, for every device alike: a computer of before keeps none of it, and what is no yes, no or whole number
     * is none, and never the end of the list. */
    @Test fun whatIsPinnedOrArchivedAndWhenItWasAddedIsReadWhereItReads() = runBlocking {
        suspend fun told(text: String) = ProjectDirectory { Reply.Text(text) }.list()!!
        val plain = told(listing)
        assertTrue(!plain.shelves && plain.workspaces.none { it.pinned || it.archived || it.added != null || it.named || it.temp })
        val kept = listing.replace("\"bots\":[]", "\"begin\":1")
            .replace("\"stage\":\"doing\"", "\"pinned\":true,\"added\":3,\"named\":true")
            .replace("\"stage\":\"review\"", "\"archived\":true,\"pinned\":0,\"added\":-1,\"named\":\"yes\"")
            .replace("\"stage\":\"todo\"", "\"archived\":\"yes\",\"added\":\"soon\"")
        val list = told(kept)
        assertTrue(list.shelves && list.with(emptyList()).shelves)
        assertEquals(listOf(true, false, false), list.workspaces.map { it.pinned })
        assertEquals(listOf(false, true, false), list.workspaces.map { it.archived })
        assertEquals(listOf(3, -1, null), list.workspaces.map { it.added })
        assertEquals(listOf(true, false, false), list.workspaces.map { it.named })
        // One of before 0.50 says it by the order of its list, whose groups are none here.
        assertTrue(told(kept.replace("\"begin\":1", "\"projectOrder\":true,\"groups\":[{\"id\":\"5f\",\"name\":\"Work\",\"color\":\"blue\",\"projects\":[\"/work/Işık\"]}]")).shelves)
        assertFalse(told(kept.replace("\"begin\":1", "\"projectOrder\":1")).shelves)
    }

    /** Work without a project is told beside the list and is never in it; a computer of before has some of it too, and says less. */
    @Test fun workWithoutAProjectStandsBesideTheList() = runBlocking {
        val before = """{"id":"t1","project":"Downloads","root":"/home/guest/Downloads","name":"Downloads","folder":"/home/guest/Downloads","git":false,"branch":"","stage":"",
            "terminals":[21],"issue":"","temp":true}"""
        val now = """{"id":"t2","project":"Night","root":"/home/guest","name":"Night","folder":"/home/guest","git":false,"branch":"","stage":"","terminals":[22,23],"issue":"",
            "temp":true,"named":true,"general":true,"saved":true,"missing":true}"""
        suspend fun told(temps: String) = ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", "\"tempProjects\":true,\"temps\":$temps")) }.list()!!
        val list = told("[$before,$now]")
        assertEquals(listOf("one", "two", "three"), list.workspaces.map { it.id })
        assertEquals(listOf(listOf(true, false, false, false, false), listOf(true, true, true, true, true)), list.temps.map { listOf(it.temp, it.named, it.general, it.saved, it.missing) })
        assertEquals(listOf("Downloads" to listOf(21), "Night" to listOf(22, 23)), list.temps.map { it.name to it.terminals })
        // The folder of a Terminal there is known, and that it has no workspace.
        assertEquals(list.temps[0].copy(id = ""), list.workspace(21))
        assertNull(list.workspace(24))
        assertEquals(list.temps to true, list.with(workspaces = emptyList()).let { it.temps to it.tellsTemps })
        assertFalse(ProjectDirectory { Reply.Text(listing) }.list()!!.tellsTemps)
        // One that does not read, or has the id of a saved one, takes nothing else with it.
        assertEquals(listOf("t2"), told("""[7,${before.replace("t1", "one")},{"id":"t3"},$now]""").temps.map { it.id })
        for (none in listOf("{}", "null", "[]")) assertEquals(emptyList<WorkspaceInfo>() to 3, told(none).let { it.temps to it.workspaces.size })
    }

    /** A project whose repository is being brought is in no list yet: how it goes stands beside it, and how far it is where that is asked. */
    @Test fun aProjectOnItsWayIsToldBesideTheListAndSaysHowFarItIsWhereItIsAsked() = runBlocking {
        fun one(id: String, more: String) = """{"id":"$id","key":"${"0a".repeat(16)}","folder":"/work/gum","title":"gum","address":"github.com/charmbracelet/gum"$more}"""
        val told = listOf(one("c1", ""","state":"cloning","since":1766140440"""), one("c2", ""","terminal":7,"state":"trust","words":true"""), one("c3", ""","state":"stopping","terminal":0"""),
            one("c4", ""","state":"failed","why":"github.com did not answer.","detail":"fatal: unable to access","since":0"""), one("c5", ""","state":"unpacking""""),
            one("c6", ""","state":"failed","stopped":true"""), one("c1", ""), "7", """{"id":"c7","title":"gum"}""", one("c8", "").replace("\"gum\"", "\" \"")).joinToString(",")
        val list = ProjectDirectory { Reply.Text(listing.replace("\"bots\":[]", "\"coming\":[$told]")) }.list()!!
        assertEquals(3, list.workspaces.size)
        assertEquals(listOf("c1", "c2", "c3", "c4", "c5", "c6"), list.coming.map { it.id })
        assertEquals(listOf(Coming.State.Cloning, Coming.State.Trust, Coming.State.Stopping, Coming.State.Failed, Coming.State.Cloning, Coming.State.Failed), list.coming.map { it.state })
        assertEquals(listOf(null, 7, null, null, null, null), list.coming.map { it.terminal })
        assertEquals(listOf(1766140440L, null, null, null, null, null), list.coming.map { it.since })
        assertEquals(listOf("c6"), list.coming.filter { it.stopped }.map { it.id })
        assertEquals("github.com did not answer." to "fatal: unable to access", list.coming[3].let { it.why to it.detail })
        assertEquals(list.coming, list.with(workspaces = emptyList()).coming)
        assertEquals(emptyList<Coming>(), ProjectDirectory { Reply.Text(listing) }.list()!!.coming)
        val asked = mutableListOf<Request>()
        suspend fun now(answer: String) = ProjectDirectory { asked += it; Reply.Text("""{"version":1,$answer}""") }.coming("c1")
        assertEquals(ComingNow(Coming.State.Cloning, 43, ""), now(""""state":"cloning","percent":43"""))
        assertEquals(ComingNow(Coming.State.Cloning, null, "github.com"), now(""""state":"cloning","percent":140,"waits":"github.com""""))
        assertEquals(List(2) { Request.projects(arrayOf("coming", "c1")).frame.toList() }, asked.map { it.frame.toList() })
    }

    @Test fun aProjectIsPinnedAndArchivedAmongItsSettings() = runBlocking {
        val asked = mutableListOf<Request>()
        val client = ProjectDirectory { asked += it; Reply.Text("""{"version":1}""") }
        client.pin("/work/Işık", true)
        client.archive("/work/Işık", true)
        client.archive("/work/Işık", false)
        val words = listOf(listOf("pinned", "on"), listOf("archived", "on"), listOf("archived", "off"))
        assertEquals(words.map { Request.projects(arrayOf("settings", "/work/Işık", *it.toTypedArray())).frame.toList() }, asked.map { it.frame.toList() })
    }

    @Test fun anOldComputerCanSendRetiredValuesWithoutHidingAnyWorkspace() = runBlocking {
        val client = ProjectDirectory { Reply.Text(listing.replace("review", "archived").replace("team/isik#42", "old")) }
        assertEquals(listOf("one", "two", "three"), client.list()!!.workspaces.map { it.id })
    }

    @Test fun olderKeeperBehindACurrentBridgeReportsTheUpdateWithoutRetrying() = runBlocking {
        var attempts = 0
        val client = ProjectDirectory {
            attempts++
            throw LinkException(Failure.Remote, "Check the connection and update Moonship on this computer to use Projects.")
        }
        assertNull(client.list())
        assertEquals(1, attempts)
        assertEquals(Failure.Remote, (runCatching { client.open("one") }.exceptionOrNull() as LinkException).failure)
        assertEquals(2, attempts)
    }

    @Test fun projectsShareARootEvenWhenAWorkspaceIsClosedAndKeepSameNamedFoldersDistinct() = runBlocking {
        val client = ProjectDirectory {
            assertArrayEquals(byteArrayOf(13, 0, 0, 0, 56, 1, 0, 0, 0, 4, 0, 0, 0, 108, 105, 115, 116), it.frame)
            Reply.Text(listing)
        }
        val directory = checkNotNull(client.list())
        assertEquals(listOf("/work/Işık", "/other/Işık"), directory.projects.keys.toList())
        val docs = directory.projects.getValue("/work/Işık").last()
        assertTrue(docs.terminals.isEmpty())
        assertEquals("main", directory.workspace(14)?.branch)
        assertEquals("/other/Işık", directory.workspace(9)?.folder)
        assertNull(directory.workspace(8))
    }

    @Test fun malformedGitFlagsCannotTurnAPlainFolderIntoASourceForANewBranch() = runBlocking {
        val changed = listing.replace("\"branch\":\"\"", "\"branch\":\"\",\"git\":\"true\"")
        val error = runCatching { ProjectDirectory { Reply.Text(changed) }.list() }.exceptionOrNull() as? LinkException
        assertEquals(Failure.Invalid, error?.failure)
    }

    @Test fun detachedCheckoutsSupportNewBranchesWhileOlderComputersUseTheirBranchAndRoot() = runBlocking {
        val detached = listing.replace("\"branch\":\"\"", "\"branch\":\"\",\"git\":true")
        val current = checkNotNull(ProjectDirectory { Reply.Text(detached) }.list())
        assertTrue(current.workspace(9)!!.git)
        val old = checkNotNull(ProjectDirectory { Reply.Text(listing) }.list())
        assertTrue(old.workspace(7)!!.git)
        assertFalse(old.workspace(9)!!.git)
    }

    /** A project is looked at first, and what goes is asked for by the key of that answer; an older computer knows no look, and is asked for the folder alone. */
    @Test fun aProjectIsTakenOutByTheKeyOfWhatWasLookedAt() = runBlocking {
        val key = "9f".repeat(32)
        val asked = mutableListOf<List<String>>()
        fun words(request: Request) = with(Reader(request.frame)) {
            int()
            assertEquals(56, byte())
            List(int()) { string() }
        }
        var newer = true
        val client = ProjectDirectory {
            asked += words(it)
            when {
                !newer && asked.last().last() == "--look" -> throw LinkException(Failure.Remote, "Unknown Projects command.")
                asked.last().last() == "--look" ->
                    Reply.Text("""{"version":1,"key":"$key","root":"/orbit","workspaces":["o","f"],"terminals":[3,5,8],"settings":["variables"],"variables":3}""")
                else -> Reply.Text("""{"version":1,"removed":2,"closed":3}""")
            }
        }
        val listing = ProjectListing(listOf(WorkspaceInfo("o", "orbit", "/orbit", "main", "/orbit", "main", emptyList())))
        val told = client.removal("/orbit", listing)
        assertEquals(listOf(listOf("o", "f"), listOf(3, 5, 8), listOf("variables"), 3, false), listOf(told.rows, told.tabs, told.settings, told.variables, told.waits))
        client.remove(told)
        newer = false
        client.remove(client.removal("/orbit", listing).also { assertEquals(listOf("o"), it.rows) })
        assertEquals(listOf(listOf("remove", "/orbit", "--look"), listOf("remove", "/orbit", key), listOf("remove", "/orbit", "--look"), listOf("remove", "/orbit")), asked)
        // Its tabs are to be closed before it.
        val open = client.removal("/orbit", ProjectListing(listOf(WorkspaceInfo("o", "orbit", "/orbit", "main", "/orbit", "main", listOf(3)))))
        assertTrue(open.waits)
        assertThrows(LinkException::class.java) { runBlocking { client.remove(open) } }
        assertEquals(155_000L, Request.projects(arrayOf("remove", "/orbit", key)).timeout)
    }

    /** Who asks for a new branch is told what of the project's folder stays there: the computer counts it with the branches, one of before does not. */
    @Test fun withTheBranchesComesHowMuchIsNotCommitted() = runBlocking {
        val rows = """"bases":[{"key":"${"a".repeat(64)}","name":"main","detail":"Current branch","short":"1234567"}]"""
        suspend fun read(rest: String) = ProjectDirectory { Reply.Text("{\"version\":1,$rows$rest}") }.bases("a".repeat(16))
        assertEquals(3, read(",\"changed\":3").changed)
        assertEquals(0, read(",\"changed\":0").changed)
        for (nothing in listOf("", ",\"changed\":null", ",\"changed\":\"3\"", ",\"changed\":-1")) assertNull(nothing, read(nothing).changed)
        assertEquals(listOf("main"), read("").bases.map { it.name })
    }

    /** Those that were given one task know of each other by one word, and one alone is with nobody. */
    @Test fun whoWorksOnTheSameTaskIsTold() = runBlocking {
        val asked = mutableListOf<List<String>>()
        val told = listing.replace("\"issue\":\"\"", "\"issue\":\"\",\"abreast\":\"k1\"")
        val list = ProjectDirectory { Reply.Text(told) }.list()!!
        assertEquals(listOf("one", "three"), list.abreast(list.workspaces[0]).map { it.id })
        assertEquals(emptyList<WorkspaceInfo>(), list.abreast(list.workspaces[1]))
        assertEquals(emptyList<WorkspaceInfo>(), ProjectListing(list.workspaces.take(2)).abreast(list.workspaces[0]))
        val directory = ProjectDirectory { asked += it.frame.decodeToString().split('\u0000'); Reply.Text("""{"version":1,"workspaces":[{"id":"one","name":"a","files":2,"added":3,"removed":1},{"id":"three","name":"b"}],"others":["three"]}""") }
        assertEquals(listOf(AbreastOne("one", "a", AbreastOne.Changed(2, 3, 1)), AbreastOne("three", "b", null)), directory.abreast("one"))
        assertEquals(listOf("three"), directory.choose("one", AbreastChoice.Keep))
        assertTrue(asked.last().toString(), asked.last().toString().let { "abreast" in it && "keep" in it })
    }

    @Test fun aChatTellsWhatWasSaidLastAndHowItsTestsEnded() {
        assertEquals(ChatLast("Done.", "12 tests passed", true), ChatLast.of(org.json.JSONObject("""{"last":{"answer":" Done.","ran":"12 tests passed","well":true}}""")))
        assertEquals(ChatLast("", null, false), ChatLast.of(org.json.JSONObject("""{"last":{"answer":""}}""")))
        assertNull(ChatLast.of(org.json.JSONObject("""{"text":"x"}""")))
        val state = ChatState(org.json.JSONObject("""{"phase":"quiet","status":[{"id":"a","text":"indexing"},{"id":"b","text":" "}],"memory":{"bytes":9,"text":"Heavy."}}"""))
        assertEquals(listOf(ChatSays("a", "indexing")) to ChatWeight(9, "Heavy."), state.status to state.memory)
    }
}
