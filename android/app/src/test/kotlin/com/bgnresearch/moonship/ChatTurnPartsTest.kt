package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.ProjectRepository
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What a turn did in the Git repositories of its project, and what becomes of the files of each as a message is gone back to before. */
class ChatTurnPartsTest {
    private val folder = "/home/dev/web"
    /** Two messages, each with its turn: to the second one no checkpoint was kept in server. */
    private val chat = items(JSONObject("""{"id":"i1","kind":"user","at":1,"text":"Add a health check","state":"sent"}"""), Examples.said("turn"),
        JSONObject("""{"id":"i3","kind":"user","at":3,"text":"And one for the pages","state":"sent"}"""), Examples.said("unkept"), Examples.said("unkeptNote"))
    private val first = chat.first()
    private val second = chat[2]

    private fun items(vararg said: JSONObject): List<ChatItem> {
        val line = ChatLine(1, "test", "Ada's phone")
        var receive: (ByteArray) -> Unit = {}
        line.connect { _, got, _ ->
            receive = got
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() {}
            }
        }
        receive((JSONObject().put("n", 1).put("set", JSONArray(said.toList())).toString() + "\n").toByteArray())
        return line.items
    }

    private fun turn(name: String) = items(Examples.said(name)).single()
    private fun turnOf(json: String) = items(JSONObject(json)).single()

    /** The words of the button under an answer. */
    private fun button(turn: ChatItem, named: Boolean = true) = AppWords.says(RepositoryWords.files(turn.changed, named))

    @Test fun theFilesOfAllAreCountedTogether() {
        val turn = turn("turn")
        assertEquals(listOf("web", "server", "docs"), turn.parts.map { it.name })
        assertEquals(ChatTurnChange(6, 51, 9, listOf("web", "server")), turn.changed)
        // One with no file changed is not named.
        assertEquals("6 files in web and server" to "web ve server: 6 dosya", button(turn))
        assertEquals("6 files in 2 repositories" to "2 depoda 6 dosya", button(turn, named = false))
        // While it runs nothing is counted yet.
        assertEquals(ChatTurnChange(), turn("running").changed)
        val one = turn("unkept")
        assertEquals(ChatTurnChange(1, 2, 0, listOf("web")), one.changed)
        assertEquals("1 file in web" to "web: 1 dosya", button(one))
        assertEquals("1 file" to "1 dosya", button(one, named = false))
        // The only repository in a folder without Git says which it is, and is not named.
        val alone = turnOf("""{"id":"t","kind":"turn","files":4,"add":2,"del":1,"checkpoint":{"id":"3","name":"web","folder":"/w/web"}}""")
        assertEquals("web" to ChatTurnChange(4, 2, 1), alone.parts.single().name to alone.changed)
        assertEquals("4 files" to "4 dosya", button(alone))
    }

    /** One file goes by its name; where its computer does not tell which, by what was edited. */
    @Test fun oneFileIsNamed() {
        fun button(turn: ChatItem, file: String?, named: Boolean = true) = AppWords.says(RepositoryWords.files(turn.changed, named, file))
        val alone = turnOf("""{"id":"t","kind":"turn","files":1,"add":12,"del":4,"checkpoint":{"file":"src/app/render.rs"}}""")
        assertEquals("render.rs" to "render.rs", button(alone, alone.onlyFile))
        val other = turnOf("""{"id":"t","kind":"turn","files":0,"checkpoint":{"name":"web","others":[{"name":"server","files":1,"add":2,"del":1,"file":"main.rs"}]}}""")
        assertEquals("main.rs in server" to "server: main.rs", button(other, other.onlyFile))
        assertEquals("main.rs" to "main.rs", button(other, other.onlyFile, named = false))
        fun edit(id: String, what: String, state: String = "done") = JSONObject("""{"id":"$id","kind":"step","verb":"edit","what":"$what","state":"$state"}""")
        assertEquals("a.rs", onlyFile(items(edit("1", "a.rs"), edit("2", "a.rs"), edit("3", "b.rs", "failed"))))
        assertNull(onlyFile(items(edit("1", "a.rs"), edit("2", "b.rs"))))
    }

    /** Three have no room for their names: how many there are stands there. */
    @Test fun threeAreCounted() {
        val whole = turnOf("""{"id":"t","kind":"turn","files":2,"add":1,"del":0,"checkpoint":{"id":"1","name":"web","folder":"/w/web","others":[
            {"id":"2","name":"server","folder":"/w/server","files":4,"add":2,"del":1},{"id":"3","name":"docs","folder":"/w/docs","files":3,"add":0,"del":4}]}}""")
        assertEquals("9 files in 3 repositories" to "3 depoda 9 dosya", button(whole))
        // The second alone changed: it is named, and the sum is its own.
        val second = turnOf("""{"id":"t","kind":"turn","files":0,"checkpoint":{"name":"web","others":[{"name":"server","files":4,"add":2,"del":1}]}}""")
        assertEquals("4 files in server" to "server: 4 dosya", button(second))
        assertEquals(ChatTurnChange(4, 2, 1, listOf("server")), second.changed)
        // Two that would read the same where their names are cut do not under an answer either.
        val long = turnOf("""{"id":"t","kind":"turn","files":1,"checkpoint":{"name":"customer-notifications-service","others":[{"name":"customer-payments-service","files":4}]}}""")
        assertEquals("5 files in customer-not…rvice and customer-pay…rvice" to "customer-not…rvice ve customer-pay…rvice: 5 dosya", button(long))
        // A project of one says its files as it did.
        val plain = turnOf("""{"id":"t","kind":"turn","files":4,"add":2,"del":1}""")
        assertEquals("4 files" to "4 dosya", button(plain))
        assertEquals(ChatTurnChange(4, 2, 1), plain.changed)
    }

    @Test fun goingBackNamesWhereTheFilesGoAndWhyTheyStay() {
        fun stay(item: ChatItem) = filesStay(chat, item, folder, git = true) { false }
        // Back to the first message: every one of them was kept then.
        assertEquals(listOf("web" to null, "server" to null, "docs" to null), chat.filesBack(first, folder).map { it.name to it.stays })
        assertNull(stay(first))
        assertEquals("The files can go back too, in web, server and docs." to "web, server ve docs depolarındaki dosyalar da geri alınabilir.",
            AppWords.says(whereFilesGoBack(chat.filesBack(first, folder))))
        // Back to the second: server could not be kept as its turn began.
        assertEquals(listOf("server"), chat.filesBack(second, folder).filter { it.stays != null }.map { it.name })
        assertNull(stay(second))
        assertEquals("The files can go back too, in web and docs. Those in server stay as they are: Git could not keep the files." to
            "web ve docs depolarındaki dosyalar da geri alınabilir. server deposundakiler olduğu gibi kalıyor: Git dosyaları tutamadı.",
            AppWords.says(whereFilesGoBack(chat.filesBack(second, folder))))
        // Where they go back in none it is said why, and with one repository nothing is named.
        val none = items(JSONObject("""{"id":"m","kind":"user","at":1}"""),
            JSONObject("""{"id":"t","kind":"turn","at":2,"checkpoint":{"name":"web","folder":"$folder","why":"the disk was full.","others":[{"name":"server","folder":"/home/dev/server","why":"the disk was full."}]}}"""))
        assertEquals(Stays(R.string.repository_rewind_why, "the disk was full.", "web"), filesStay(none, none.first(), folder, git = true) { false })
        assertEquals("The files cannot be taken back in web: it is gone." to "web deposundaki dosyalar geri alınamaz: it is gone.",
            AppWords.says(Say.of(R.string.repository_rewind_why, "web", "it is gone.")))
        assertNull(whereFilesGoBack(none.filesBack(none.first(), folder)))
        val plain = items(JSONObject("""{"id":"m","kind":"user","at":1}"""), JSONObject("""{"id":"t","kind":"turn","at":2,"checkpoint":{"before":"a1"}}"""))
        assertNull(whereFilesGoBack(plain.filesBack(plain.first(), folder)))
        assertEquals(1, plain.filesBack(plain.first(), folder).size)
    }

    /** In the repository the chat works in a person's own changes go back too; in those beside it, where others work as well, only what the conversation
     * changed. */
    @Test fun itIsSaidInWhichAPersonsOwnChangesGoBack() {
        fun says(item: ChatItem, here: String = folder) = AppWords.says(whatGoesBack(chat.filesBack(item, here)))
        val ignored = " Files Git ignores stay as they are." to " Git’in yok saydığı dosyalar olduğu gibi kalır."
        fun said(english: String, turkish: String) = "Take the Files Back Too $english." + ignored.first to "Dosyaları da Geri Al, $turkish." + ignored.second
        assertEquals(said("also undoes what changed in web since then, yours included, and in server and docs what this conversation changed",
            "web deposunda o zamandan beri değişenleri sizinkiler dahil, server ve docs depolarında ise bu konuşmanın değiştirdiklerini geri alır"), says(first))
        // The files of server stay: the sentence before says so.
        assertEquals(said("also undoes what changed in web since then, yours included, and in docs what this conversation changed",
            "web deposunda o zamandan beri değişenleri sizinkiler dahil, docs deposunda ise bu konuşmanın değiştirdiklerini geri alır"), says(second))
        // It works above them all, in none of them.
        assertEquals(said("undoes what this conversation changed in web, server and docs",
            "bu konuşmanın web, server ve docs depolarında değiştirdiklerini geri alır"), says(first, "/home/dev"))
        fun back(json: String) = items(JSONObject("""{"id":"m","kind":"user","at":1}"""), JSONObject("""{"id":"t","kind":"turn","at":2,"checkpoint":$json}""")).let { it.filesBack(it.first(), folder) }
        val alone = back("""{"name":"web","folder":"$folder","before":"a1","others":[{"name":"server","folder":"/home/dev/server","why":"another agent worked in it at the same time."}]}""")
        assertEquals(said("also undoes what changed in web since then, yours included",
            "web deposunda o zamandan beri değişenleri sizinkiler dahil geri alır"), AppWords.says(whatGoesBack(alone)))
        assertEquals("The files can go back too, in web. Those in server stay as they are: another agent worked in it at the same time." to
            "web deposundaki dosyalar da geri alınabilir. server deposundakiler olduğu gibi kalıyor: aynı anda orada başka bir ajan çalıştı.", AppWords.says(whereFilesGoBack(alone)))
        val beside = back("""{"name":"web","folder":"$folder","why":"it is gone.","others":[{"name":"server","folder":"/home/dev/server","before":"b2"}]}""")
        assertEquals(said("undoes what this conversation changed in server", "bu konuşmanın server deposunda değiştirdiklerini geri alır"), AppWords.says(whatGoesBack(beside)))
        // With one repository every word stays as it was.
        assertNull(whatGoesBack(back("""{"before":"a1"}""")))
    }

    /** The project had one repository as the first of the turns began, and another since: that one is the chat's own all along. */
    @Test fun aTurnFromBeforeTheProjectHadAnotherIsOfTheFirst() {
        val grown = items(JSONObject("""{"id":"m","kind":"user","at":1}"""), JSONObject("""{"id":"t","kind":"turn","at":2,"checkpoint":{"before":"a1"}}"""),
            JSONObject("""{"id":"n","kind":"user","at":3}"""), JSONObject(Examples.said("turn").put("id", "u").put("at", 4).toString()))
        assertEquals(listOf("web", "server", "docs"), grown.filesBack(grown.first(), "$folder/pages").map { it.name })
        assertEquals(folder, grown.filesBack(grown.first(), "$folder/pages").first().folder)
    }

    /** Another chat at work in one that goes back holds the files up, and that one is named; at work where they stay, or in a folder of its own, it does not. */
    @Test fun anotherChatInOneOfThemHoldsTheFilesUp() {
        fun stays(item: ChatItem, other: String) = filesStay(chat, item, folder, git = true) { overlap(other, it) }
        assertEquals(Stays(R.string.repository_back_later, name = "server"), stays(first, "/home/dev/server"))
        assertEquals("Another chat works in server now: the files can be taken back once it stops." to
            "Şu an server deposunda başka bir sohbet çalışıyor: o durunca dosyalar geri alınabilir.", AppWords.says(Say.of(R.string.repository_back_later, "server")))
        assertNull(stays(second, "/home/dev/server"))
        assertNull(stays(first, "/home/dev/serverless"))
        // With one repository it is the folder, as ever.
        val plain = items(JSONObject("""{"id":"m","kind":"user","at":1}"""), JSONObject("""{"id":"t","kind":"turn","at":2,"checkpoint":{"before":"a1"}}"""))
        assertEquals(Stays(R.string.rewind_another_works), filesStay(plain, plain.first(), folder, git = true) { overlap(folder, it) })
    }

    /** A press on the button opens what the turn changed in each of them, by the trees that were kept there. */
    @Test fun whatATurnChangedIsLookedAtInEach() {
        val rows = listOf("web", "server", "docs").mapIndexed { at, name -> ProjectRepository("${at + 1}".padStart(32, '0'), name, if (at == 0) "." else "../$name", "/home/dev/$name", "/home/dev/$name", "main") }
        val parts = checkNotNull(turnParts(turn("turn"), rows))
        assertEquals(listOf("web", "server"), parts.map { it.first.name })
        assertEquals(listOf("1".repeat(40) to "4".repeat(40), "2".repeat(40) to "5".repeat(40)), parts.map { it.second.began to it.second.ended })
        // One that is no more of the project, or whose end was not kept, cannot be shown: then all changes are opened, as ever.
        assertNull(turnParts(turn("turn"), rows.take(1)))
        assertNull(turnParts(turnOf("""{"id":"t","kind":"turn","files":1,"checkpoint":{"id":"${rows[0].id}","name":"web","before":"a1"}}"""), rows))
        assertNull(turnParts(turnOf("""{"id":"t","kind":"turn","files":1,"checkpoint":{"before":"a1","after":"b2"}}"""), rows))
        // By its folder where the project was made anew.
        val anew = rows.map { it.copy(id = it.id.replace('0', 'a')) }
        assertEquals(listOf("web", "server"), turnParts(turn("turn"), anew)?.map { it.first.name })
    }

    /** A step names a file from the chat's folder, whole, or under the computer's home; its changes are those of the repository it is in. */
    @Test fun theFileOfAStepIsOfTheOneItIsIn() {
        val rows = Examples.list(Examples.repositories("lists", "beside")).workspaces[1].let { it.repositories to it.folder }
        fun of(path: String, all: List<ProjectRepository> = rows.first, from: String = rows.second) = all.holding(path, from)?.let { (one, inside) -> one.name to inside }
        assertEquals("web" to "src/web.rs", of("src/web.rs"))
        assertEquals("server" to "src/server.rs", of("~/Moonship Workspaces/web-0000/fix/server/src/server.rs"))
        assertEquals("server" to "src/server.rs", of("/home/dev/Moonship Workspaces/web-0000/fix/server/src/server.rs"))
        assertNull(of("~/Moonship Workspaces/web-0000/fix/serverless/a.rs"))
        assertNull(of("/home/dev/notes.md"))
        val folder = Examples.list(Examples.repositories("lists", "inside a folder")).workspaces[1]
        assertEquals("web" to "src/web.rs", of("web/src/web.rs", folder.repositories, folder.folder))
        assertNull(of("notes.md", folder.repositories, folder.folder))
    }
}
