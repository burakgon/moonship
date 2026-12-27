package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a computer has for new work, a start that makes, clones or adds its project first, and a conversation without one that becomes one: each word as it is asked and as
 * its answer is read. */
class BeginningTest {
    private val asked = mutableListOf<Request>()
    private fun api(answer: String) = ProjectDirectory { asked += it; Reply.Text(answer) }

    /** The words of what was asked last. */
    private fun words(): List<String> {
        val frame = java.nio.ByteBuffer.wrap(asked.last().frame).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        frame.int
        assertEquals(56, frame.get().toInt())
        return List(frame.int) { ByteArray(frame.int).also(frame::get).decodeToString() }
    }

    private val key = "0123456789abcdef0123456789abcdef"

    @Test fun aComputerTellsWhereProjectsGoAndWhichFoldersAreNoneYet() = runBlocking {
        val places = api("""{"version":1,"home":"/Users/ada","usual":"/Users/ada/Developer","usualThere":false,"last":["/Users/ada/is","relative"],
            "general":["/Users/ada/Developer","/Users/ada/Downloads"],"git":false,"gitInstall":"xcode-select --install","github":"ada","later":1,"folders":[
            {"folder":"/Users/ada/Developer/notes","origin":"github.com/ada/notes","remotes":["github.com/orbit/notes","none"],"git":true,"agents":["claude"],"last":1735300000},
            {"folder":"not one"},{"folder":"/Users/ada/Developer/plain"},{"folder":"/Users/ada/Developer/notes"}]}""").places()
        assertEquals(listOf("places"), words())
        assertEquals("/Users/ada/Developer", places.usual)
        assertFalse(places.usualThere || places.git)
        assertEquals(listOf("/Users/ada/is"), places.last)
        assertEquals("ada", places.github)
        assertEquals(listOf("notes", "plain"), places.folders.map { it.name })
        assertEquals(listOf("github.com/orbit/notes"), places.folders[0].remotes)
        assertEquals(1735300000L, places.folders[0].last)
        assertFalse(places.folders[1].git)
        // Nobody is signed in, which is not the same as no program that could tell.
        assertEquals("", api("""{"version":1,"home":"/h","usual":"/h/p","github":""}""").places().github)
        assertNull(api("""{"version":1,"home":"/h","usual":"/h/p"}""").places().github)
        assertThrows(LinkException::class.java) { runBlocking { api("""{"version":1,"home":"h","usual":"/h/p"}""").places() } }
        // Only read: the way to the computer is not held up by it.
        assertTrue(asked.none { it.blocksRecovery })
    }

    @Test fun onesOwnRepositoriesAreToldWholeOrLookedFor() = runBlocking {
        val all = api("""{"version":1,"login":"ada","repositories":[{"name":"ada/orbit","private":true,"about":"A page","pushed":"2026-12-01T10:00:00Z"},
            {"name":"orbit"},{"name":"Ada/Orbit"},{"name":"notes/tools","private":false}]}""").ownRepositories()
        assertEquals(listOf("repositories", "--all"), words())
        assertEquals(listOf("ada/orbit", "notes/tools"), all.repositories.map { it.name })
        assertTrue(all.repositories[0].closed)
        assertEquals("github.com/notes/tools", all.repositories[1].place.origin)
        api("""{"version":1,"login":"","repositories":[]}""").repositoriesLike("orbit tools")
        assertEquals(listOf("repositories", "--find", "orbit tools"), words())
    }

    @Test fun anAddressIsLookedAtOnTheComputerThatWouldCloneIt() = runBlocking {
        val open = api("""{"version":1,"state":"open","why":"","origin":"github.com/charm/gum","server":"github.com","owner":"charm","name":"gum","shown":"https://github.com/charm/gum.git",
            "default":"main","branch":"fix/login","pull":{"number":812,"title":"Keep it","branch":"fix/login","from":"ada/gum"},"signIn":"","folder":"/h/p/gum","byOwner":false}""")
            .look("https://github.com/charm/gum/pull/812")
        assertEquals(listOf("look", "https://github.com/charm/gum/pull/812"), words())
        assertEquals(Looked.State.Open to "main", open.state to open.main)
        assertEquals(LookedPull(812, "Keep it", "fix/login", "ada/gum"), open.pull)
        val closed = api("""{"version":1,"state":"refused","why":"Permission denied","signIn":"github","folder":"/h/p/charm/gum","byOwner":true}""").look("git@github.com:charm/gum", "/h/p/charm/gum")
        assertEquals(listOf("look", "git@github.com:charm/gum", "/h/p/charm/gum"), words())
        assertTrue(closed.closed && closed.byOwner && closed.sign == Looked.Sign.GitHub)
        // Slow, silent, or told in a word of a later version: a clone may still go well.
        for (state in listOf("silent", "later")) assertFalse(state, api("""{"version":1,"state":"$state"}""").look("x").closed)
        assertEquals(Looked.State.Empty, api("""{"version":1,"state":"empty"}""").look("x").state)
    }

    @Test fun aPlaceForAFolderIsCheckedBeforeItIsMade() = runBlocking {
        val taken = api("""{"version":1,"folder":"/h/p/orbit","taken":"project","project":"one","makes":[],"writes":true,"empty":false}""").check("/h/p/orbit")
        assertEquals(listOf("check", "/h/p/orbit"), words())
        assertEquals(Checked("/h/p/orbit", Checked.Taken.Project, "one"), taken)
        val inside = api("""{"version":1,"folder":"/h/p/acme/new","taken":"","project":"","makes":["/h/p","/h/p/acme"],"writes":false,"inside":{"root":"/h/p/acme","name":"acme"},"empty":false}""").check("/h/p/acme/new")
        assertEquals(listOf("/h/p", "/h/p/acme"), inside.makes)
        assertEquals("acme" to false, inside.inside to inside.writes)
    }

    @Test fun whatStaysBehindIsToldAndAFileWithSecretsIsFetchedAlone() = runBlocking {
        val left = api("""{"version":1,"commits":2,"changed":5,"private":[{"path":".env","size":812},{"path":"../secret"},{"path":"/etc/x"},{"path":"web/.env"}]}""").left("/h/p/orbit")
        assertEquals(LeftBehind(2, 5, listOf(SecretFile(".env", 812), SecretFile("web/.env"))), left)
        assertTrue(api("""{"version":1,"commits":0,"changed":0}""").left("/h/p/orbit").nothing)
        assertArrayEquals("KEY=1\n".encodeToByteArray(), api("""{"version":1,"data":"${"KEY=1\n".encodeToByteArray().base64()}"}""").leftFile("/h/p/orbit", ".env"))
        assertEquals(listOf("left-file", "/h/p/orbit", ".env"), words())
        assertThrows(LinkException::class.java) { runBlocking { api("""{"version":1,"data":"${"A".repeat(720_004)}"}""").leftFile("/h/p/orbit", ".env") } }
        Unit
    }

    private val whole = BeginOrder(BeginOrder.Kind.Clone, "/h/p/gum", address = "https://github.com/charm/gum", branch = "fix/login", pull = 812, place = LastStart.Place.Branch,
        from = BeginOrder.From("This Mac", "/Users/ada/gum", listOf(SecretFile(".env", 812))),
        start = BeginOrder.First("chat:claude@work", "Bak \"şuna\"\nve düzelt", "opus", "high", false, "Bak", listOf("/tmp/a.png"), listOf(BeginOrder.Awaited("photo.jpg", "Pixel"))))

    @Test fun anOrderGoesWholeUnderItsKeyAndIsReadBackAsItWent() = runBlocking {
        val begun = api("""{"version":1,"key":"$key","id":"one","folder":"/h/p/gum","state":"coming","terminal":7,"git":true,"commit":true,"warning":""}""").begin(key, whole)
        val (word, used, order) = words()
        assertEquals("begin" to key, word to used)
        val json = JSONObject(order)
        assertEquals("clone", json.getString("kind"))
        assertEquals("branch", json.getString("place"))
        assertEquals(".env", json.getJSONObject("from").getJSONArray("private").getJSONObject(0).getString("path"))
        assertEquals("photo.jpg", json.getJSONObject("start").getJSONArray("awaits").getJSONObject(0).getString("name"))
        assertFalse(json.has("title") || json.getJSONObject("start").has("default"))
        assertEquals(whole, BeginOrder.of(json))
        assertEquals(Begun("one", "/h/p/gum", true, 7, true, true, ""), begun)
        // Only made: nothing starts, and what is not said is not in it.
        val made = BeginOrder(BeginOrder.Kind.New, "/h/p/hava-durumu", "Hava Durumu")
        val there = api("""{"version":1,"key":"$key","id":"two","folder":"/h/p/hava-durumu","state":"there","git":true,"commit":false,"warning":""}""").begin(key, made)
        assertEquals(setOf("kind", "folder", "title"), JSONObject(words()[2]).keys().asSequence().toSet())
        assertTrue(!there.coming && there.terminal == null && !there.commit)
        // Asked again with its key after a lost line: it holds up no new way to the computer.
        assertFalse(asked.last().blocksRecovery)
        // No key of its own, or more than a computer takes at once: it is not even asked.
        val before = asked.size
        for (bad in listOf("", key.dropLast(1), key.dropLast(1) + "x")) assertThrows(LinkException::class.java) { runBlocking { api("{}").begin(bad, made) } }
        assertThrows(LinkException::class.java) { runBlocking { api("{}").begin(key, whole.copy(start = whole.start!!.copy(words = "a".repeat(65 * 1024)))) } }
        assertEquals(before, asked.size)
        // More than any other word may have, and it goes.
        api("""{"version":1,"id":"one","folder":"/h/p/gum","state":"coming"}""").begin(key, whole.copy(start = whole.start!!.copy(words = "a".repeat(60 * 1024))))
        assertNull(BeginOrder.of(JSONObject("""{"kind":"later","folder":"/h"}""")))
        assertNull(BeginOrder.of(JSONObject("""{"kind":"new","folder":"h"}""")))
    }

    @Test fun aCloneIsFollowedStoppedAndPutAway() = runBlocking {
        val now = api("""{"version":1,"state":"cloning","percent":43,"waits":"","why":"","detail":"","order":${whole.json()},"said":["Bak","Sonra yaz"]}""").coming("one")
        assertEquals(listOf("coming", "one"), words())
        assertEquals(43 to whole, now.percent to now.order)
        assertEquals(listOf("Bak", "Sonra yaz"), now.said)
        val failed = api("""{"version":1,"state":"failed","waits":"github.com","why":"github.com did not answer.","detail":"fatal"}""").coming("one")
        assertEquals(Coming.State.Failed, failed.state)
        assertNull(failed.percent)
        assertFalse(failed.stopped)
        // Stopped by a person it says no reason, and what had reached the computer of its words' files is named.
        val stopped = api("""{"version":1,"state":"failed","stopped":true,"said":["Bak"],"attached":[{"name":"photo.jpg","path":"/h/.cache/photo.jpg","type":"image/jpeg","bytes":9},{"name":"lost"}]}""").coming("one")
        assertEquals(listOf(true, "", listOf("/h/.cache/photo.jpg")), listOf(stopped.stopped, stopped.why, stopped.files))
        assertFalse(api("""{"version":1}""").comingStop("one"))
        assertTrue(api("""{"version":1,"late":true}""").comingStop("one"))
        assertEquals(listOf("coming-stop", "one"), words())
        api("""{"version":1}""").comingDone("one")
        assertEquals(listOf("coming-done", "one"), words())
        api("""{"version":1}""").beginFile(key, "photo.jpg", "/tmp/photo.jpg")
        assertEquals(listOf("begin-file", key, "photo.jpg", "/tmp/photo.jpg"), words())
    }

    @Test fun workWithoutAProjectStartsInAFolder() = runBlocking {
        val started = api("""{"version":1,"terminal":9,"id":"x","warning":"Slow"}""").without("/h", "chat:claude", listOf("--model", "opus"), "Disk dolu")
        assertEquals(listOf("temp", "/h", "--agent", "chat:claude", "--model", "opus", "--task", "Disk dolu"), words())
        assertEquals(9 to "Slow", started.terminal to started.warning)
        api("""{"version":1,"terminal":9}""").without("/h/Downloads", null)
        assertEquals(listOf("temp", "/h/Downloads"), words())
        // Nothing tells it from another try: a lost line is not asked again by itself.
        assertTrue(asked.last().blocksRecovery)
    }

    @Test fun theListTellsWhatAConversationMadeAndThatOneCameIntoAProject() = runBlocking {
        val listed = api("""{"version":1,"begin":1,"turns":1,"agents":["claude"],"sharedWorkspaces":true,"tempProjects":true,"workspaces":[
            {"id":"a","project":"foto","root":"/h/p/foto","name":"foto","folder":"/h/p/foto","branch":"main","git":true,"terminals":[7],"moved":[{"terminal":7,"folder":"/h/p/foto","left":"rename.py","from":"/h/is","loose":["rename.py",7]},{"folder":"/h"}]}],
            "temps":[{"id":"t","project":"h","root":"/h","name":"h","folder":"/h","branch":"","git":false,"temp":true,"general":true,"terminals":[8],
            "made":[{"terminal":8,"folder":"/h/p/galeri","name":"galeri"},{"terminal":8,"folder":"/h/p/ek"},{"terminal":8,"folder":"ek"},{"folder":"/h/p/ek"}]}]}""").list()!!
        assertTrue(listed.begins && listed.turns)
        assertEquals(listOf(MovedThere(7, "/h/p/foto", "rename.py", listOf("rename.py"), "/h/is")), listed.workspaces.single().moved)
        assertEquals(listOf(MadeThere(8, "/h/p/galeri", "galeri"), MadeThere(8, "/h/p/ek", "ek")), listed.temps.single().made)
    }

    @Test fun aProjectIsFoundWhereItMovedAndPublishedWhereItWasNowhereElse() = runBlocking {
        assertEquals(Located("/h/is/orbit"), api("""{"version":1,"found":"/h/is/orbit","moved":true,"copies":[]}""").locate("/h/p/orbit"))
        assertEquals(listOf("locate", "/h/p/orbit"), words())
        assertEquals(Located(null, listOf("/h/a", "/h/b")), api("""{"version":1,"found":null,"moved":false,"copies":["/h/a","b","/h/b","/h/a"]}""").locate("/h/p/orbit"))
        // The list comes back once it is there, or what tells the two apart.
        assertNull(api("""{"version":1,"workspaces":[]}""").relocate("/h/p/orbit", "/h/is/orbit"))
        assertEquals(listOf("relocate", "/h/p/orbit", "/h/is/orbit"), words())
        assertEquals("Its first commit is another one.", api("""{"version":1,"differs":"Its first commit is another one."}""").relocate("/h/p/orbit", "/h/a", anyway = true))
        assertEquals(listOf("relocate", "/h/p/orbit", "/h/a", "--anyway"), words())
        assertEquals(listOf(".env", "keys/id_rsa"), api("""{"version":1,"secrets":[".env",3,"keys/id_rsa"]}""").secretsToPublish("one"))
        assertEquals("https://github.com/ada/orbit", api("""{"version":1,"github":"https://github.com/ada/orbit"}""").publish("/h/p/orbit", open = false))
        assertEquals(listOf("publish", "/h/p/orbit", "private"), words())
        api("""{"version":1,"github":"https://github.com/ada/orbit"}""").publish("/h/p/orbit", open = true)
        assertEquals("public", words().last())
        // As long as a push of all of it may take.
        assertEquals(80_000L, asked.last().timeout)
    }

    @Test fun aConversationWithoutAProjectTellsWhatItHasAndGoesWhereItIsTold() = runBlocking {
        val look = api("""{"version":1,"can":true,"waits":"","kind":"talk","agent":"Claude Code","now":"/h","own":[{"folder":"/h/p/foto","how":"made","git":false},{"folder":"/h/p/foto"},{"how":"made"},
            {"folder":"/h/p/galeri","how":"works","git":true},{"folder":"/h/p/ek","how":"works","goes":"whole"},{"folder":"/h/p/ek2","goes":"later"}],"project":{"id":"one","name":"foto","work":"two"},"loose":["rename.py"],"ends":["npm run dev"],"goes":"summary","prompt":"yarım"}""").turnLook(7)
        assertEquals(listOf("turn-look", "7"), words())
        assertEquals(listOf(TurnLook.Own("/h/p/foto"), TurnLook.Own("/h/p/galeri", works = true, git = true), TurnLook.Own("/h/p/ek", works = true, goes = TurnLook.Goes.Whole), TurnLook.Own("/h/p/ek2")), look.own)
        // In the folder it works in its agent is left alone, unless its computer says otherwise of that very one; everywhere else it is as the whole answer says.
        assertEquals(listOf(TurnLook.Goes.Summary, TurnLook.Goes.Stays, TurnLook.Goes.Whole, TurnLook.Goes.Summary, TurnLook.Goes.Stays, TurnLook.Goes.Summary),
            listOf("/h/p/foto", "/h/p/galeri", "/h/p/ek", "/h/p/ek2", "/h", "/h/p/new").map(look::goes))
        assertEquals(TurnLook.Its("one", "foto", "two"), look.project)
        assertEquals(TurnLook.Goes.Summary, look.goes)
        assertEquals("yarım", look.prompt)
        assertTrue(look.can && !look.shell)
        // One that says nothing of it takes all of the conversation along.
        assertEquals(TurnLook.Goes.Whole, api("""{"version":1,"can":true,"goes":"later"}""").turnLook(7).goes)
        val turned = api("""{"version":1,"state":"trust","terminal":7,"id":"one","with":[8,9,0]}""")
        assertEquals(Turned(true, 7, "one", listOf(8, 9)), turned.turn(7, key, TurnTo.Own("/h/p/foto")))
        assertEquals(listOf("turn", "7", key), words().dropLast(1))
        assertEquals("""{"to":"own","folder":"/h/p/foto"}""", ordered(words().last()))
        for ((to, told) in listOf(TurnTo.New("/h/p/yeni", "Yeni") to """{"to":"new","folder":"/h/p/yeni","title":"Yeni"}""", TurnTo.Project("one") to """{"to":"project","id":"one"}""",
            TurnTo.Project("one", "two") to """{"to":"project","id":"one","work":"two"}""", TurnTo.Branch("one") to """{"to":"branch","id":"one"}""")) {
            turned.turn(7, key, to)
            assertEquals(told, ordered(words().last()))
        }
        val without = "Git is not there, so it has none."
        assertEquals(Turned(false, 7, "one", warning = without), api("""{"version":1,"state":"there","terminal":7,"id":"one","warning":"$without"}""").turn(7, key, TurnTo.New("/h/p/yeni", "Yeni")))
        api("""{"version":1}""").turnUndo(7)
        assertEquals(listOf("turn-undo", "7"), words())
    }

    /** One line with its fields in the order the test writes them. */
    private fun ordered(text: String): String {
        val json = JSONObject(text)
        return listOf("to", "id", "folder", "title", "work").filter(json::has).joinToString(",", "{", "}") { "\"$it\":\"${json.getString(it)}\"" }
    }

    @Test fun theListTellsWhereAProjectIsFromAndWhatItsComputerCanDo() = runBlocking {
        val told = """{"version":1,"begin":1,"turns":1,"workspaces":[{"id":"one","project":"gum","root":"/h/p/gum","name":"gum","folder":"/h/p/gum","branch":"main","terminals":[],
            "origin":"github.com/ada/gum","remotes":["github.com/charm/gum","x"],"gone":true},
            {"id":"two","project":"plain","root":"/h/p/plain","name":"plain","folder":"/h/p/plain","branch":"","terminals":[],"origin":"nothing"}],"agents":[]}"""
        val list = api(told).list()!!
        assertTrue(list.begins && list.turns)
        assertTrue(list.with(workspaces = list.workspaces.take(1)).let { it.begins && it.turns })
        val (gum, plain) = list.workspaces
        assertEquals("github.com/ada/gum" to listOf("github.com/charm/gum"), gum.origin to gum.remotes)
        assertTrue(gum.gone && !plain.gone && plain.origin.isEmpty())
        val before = api("""{"version":1,"workspaces":[],"agents":[]}""").list()!!
        assertFalse(before.begins || before.turns)
    }
}
