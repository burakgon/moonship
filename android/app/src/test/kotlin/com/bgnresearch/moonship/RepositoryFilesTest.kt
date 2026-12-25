package com.bgnresearch.moonship

import com.bgnresearch.moonship.AppWords.Companion.says
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.Greeting
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectCatalog
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The files of a project with several Git repositories, as [Examples] has them: each has a README.md and a file in src that has its name. */
class RepositoryFilesTest {
    private val greeting = Greeting("computer", "keeper")
    private val folders = HashMap<String, Pair<Boolean, List<String>>>()
    /** Those the computer does not list. */
    private val refused = HashSet<String>()

    /** The row [at] of the example [name], its folders filled. */
    private fun row(name: String, at: Int): WorkspaceInfo = Examples.list(Examples.repositories("lists", name)).workspaces[at].also { row ->
        for (one in row.repositories) folders[one.folder] = true to listOf("README.md", "src/${one.name}.rs")
        if (!row.git) folders[row.folder] = false to listOf("notes.md")
    }

    private val WorkspaceInfo.present get() = repositories.filterNot { it.missing }

    /** What the computer answers for the files of a folder that is at [root]. */
    private fun listing(folder: String, root: String = folder): Reply {
        if (folder in refused) throw LinkException(Failure.Remote)
        val (git, paths) = folders.getValue(folder)
        val bytes = ByteBuffer.allocate(4096).order(ByteOrder.LITTLE_ENDIAN).put(1)
        fun put(words: ByteArray) { bytes.putInt(words.size).put(words) }
        put(root.encodeToByteArray())
        // Another project for each folder.
        put(ByteArray(32) { root.hashCode().toByte() })
        bytes.putInt(if (git) 1 else 0).putInt(paths.size)
        for (path in paths) put(path.encodeToByteArray())
        return Reply.Project(bytes.array().copyOf(bytes.position()))
    }

    private suspend fun own(folder: String): ProjectCatalog = Project(1, folder) { listing(folder) }.documents(greeting).catalog()
    private suspend fun of(one: ProjectRepository, root: String = one.folder): ProjectCatalog = Project(one.id, one.folder) { listing(one.folder, root) }.documents(greeting).catalog()

    /** The files of all of them, seen from a Terminal in [folder]. */
    private suspend fun WorkspaceInfo.files(folder: String = this.folder) = filesOfAll(FilePlace(folder), own(folder), present) { of(it) }
    private suspend fun List<FilePart>.found(words: String, recent: List<String> = emptyList()) =
        ProjectNames.together(map { it.name to it.catalog.paths }).search(words, recent).paths

    @Test fun aFileIsFoundInEveryRepositoryByItsName() = runBlocking {
        val parts = row("beside", 1).files()
        assertEquals(listOf("web", "server"), parts.map { it.name })
        // The name says which one it is of; the agent's own comes first.
        assertEquals(listOf("web/README.md", "server/README.md"), parts.found("readme.md"))
        assertEquals(listOf("server/README.md"), parts.found("server/readme.md"))
        assertEquals("server/src/server.rs", parts.found("server.rs").first())
        // It is opened in the one it is of, by its path there.
        val part = parts.single { it.inside("server/src/server.rs") != null }
        assertEquals("/home/dev/Moonship Workspaces/web-0000/fix/server" to "src/server.rs", part.place.folder to part.inside("server/src/server.rs"))
        assertEquals("server", part.place.repository?.name)
        // That of the Terminal's own folder is read there as ever.
        assertNull(parts.first().place.repository)
        assertTrue(parts.none { it.inside("src/server.rs") != null || it.inside("server/") != null || it.inside("server/none.rs") != null })
    }

    /** A project in a folder without Git has the files that lie in it besides; they come last, and have no name before them. */
    @Test fun theLooseFilesOfAFolderComeAfterItsRepositories() = runBlocking {
        val parts = row("inside a folder", 1).files()
        assertEquals(listOf("api", "web", null), parts.map { it.name })
        assertEquals(listOf("notes.md"), parts.found("notes"))
        assertEquals("notes.md", parts.last().inside("notes.md"))
        assertEquals(listOf("api/README.md", "api/src/api.rs", "web/README.md", "web/src/web.rs", "notes.md"), parts.flatMap { it.near })
    }

    /** The only repository in such a folder has its files there too, by their way from the folder. */
    @Test fun theOnlyRepositoryInAFolderIsAFolderOfIt() = runBlocking {
        row("inside a folder", 1)
        val parts = Examples.folderOfOne()[1].files()
        assertEquals(listOf("web/src/web.rs"), parts.found("web.rs"))
        assertEquals(listOf("notes.md"), parts.found("notes"))
        assertEquals(listOf("web/README.md", "web/src/web.rs", "notes.md"), parts.flatMap { it.near })
    }

    /** With one repository nothing stands before a path. */
    @Test fun theOnlyRepositoryIsNotNamed() = runBlocking {
        val row = Examples.list(Examples.repositories("lists", "one")).workspaces.first()
        folders[row.folder] = true to listOf("README.md", "src/a.rs")
        val parts = filesOfAll(FilePlace(row.folder), own(row.folder), emptyList()) { error("Nothing is asked for") }
        assertEquals(listOf("README.md", "src/a.rs"), parts.found(""))
        assertEquals("src/a.rs" to listOf<String?>(null), parts.single().inside("src/a.rs") to parts.map { it.name })
    }

    /** Where one lies in another a file is the inner one's: it is read and saved there. One whose folder is gone is left out. */
    @Test fun aFileBelongsToTheInnerOfTwo() = runBlocking {
        val row = row("inside a repository", 0)
        assertEquals(listOf("app", "engine"), row.files().map { it.name })
        fun around(link: String) = checkNotNull(ChatLink.of(link)).let { file ->
            row.present.around { file.inside(it, "/home/dev/app") != null }?.let { it.name to file.inside(it.folder, "/home/dev/app") }
        }
        assertEquals("engine" to "src/engine.rs", around("engine/src/engine.rs:1"))
        assertEquals("engine" to "README.md", around("/home/dev/app/engine/README.md"))
        assertEquals("app" to "src/app.rs", around("src/app.rs"))
        assertNull(around("/home/dev/site/README.md"))
    }

    /** What an agent names in a conversation from [folder]: where that opens and at which line; nothing where it is refused, as where no file has the name. */
    private suspend fun WorkspaceInfo.opens(named: String, folder: String): String? {
        val file = checkNotNull(ChatLink.of(named))
        val (one, path) = present.place(file.path, this.folder, folder) ?: return null
        val root = one?.folder ?: this.folder
        return if (path in (if (one == null) own(root) else of(one))) "$root $path ${file.line ?: 1}" else null
    }

    /** An agent that works in one repository names a file of another as one types it there, or by its whole path: it opens in that one. */
    @Test fun aFileOfAnotherRepositoryOpensInThatOne() = runBlocking {
        val row = row("beside", 1)
        val work = "/home/dev/Moonship Workspaces/web-0000/fix"
        for ((named, opened) in listOf(
            "../server/src/server.rs:2" to "server src/server.rs 2", "../server/README.md" to "server README.md 1",
            "$work/server/src/server.rs:1" to "server src/server.rs 1", "$work/server/README.md" to "server README.md 1",
            "~/Moonship Workspaces/web-0000/fix/server/README.md" to "server README.md 1",
            // That of the one it works in has no way before it.
            "src/web.rs" to "web src/web.rs 1", "README.md" to "web README.md 1",
        )) assertEquals(named, "$work/$opened", row.opens(named, "$work/web"))
        // A conversation that began in a folder of it names them from there.
        assertEquals("$work/web src/web.rs 1", row.opens("web.rs", "$work/web/src"))
        // One of none of them, as in the project's own folder: this work has a copy.
        for (named in listOf("../notes/README.md", "/home/dev/server/README.md", "../../../secret.txt", "src/server.rs")) assertNull(named, row.opens(named, "$work/web"))
    }

    /** While the Terminal is elsewhere a file is asked for by the id of its repository, or of the workspace itself: that opens as well. In its very folder it is one of
     * the Terminal's files, as with an older computer, which takes no such id. */
    @Test fun aFileIsAskedForByAnIdWhileTheTerminalIsElsewhere() {
        val row = row("beside", 1)
        val (web, server) = row.repositories
        assertNull(row.asks(web, row.folder, ids = true))
        assertNull(row.asks(null, row.folder, ids = true))
        for (at in listOf("/", row.folder + "/src", server.folder)) {
            assertEquals(at, web, row.asks(web, at, ids = true))
            assertEquals(at, row.id to row.folder, row.asks(null, at, ids = true)?.let { it.id to it.folder })
            assertNull(at, row.asks(null, at, ids = false))
        }
        for (at in listOf("/", row.folder, server.folder)) assertEquals(at, server, row.asks(server, at, ids = true))
        // What was opened so is one of its files still, and none of another row's.
        val alone = row.copy(repositories = emptyList())
        val own = checkNotNull(alone.asks(null, "/", ids = true))
        assertTrue(own.isOf(alone) && server.isOf(row))
        assertFalse(server.isOf(alone) || own.isOf(row.copy(id = "another", repositories = emptyList())) || own.isOf(null))
        // Only another one than the workspace's own is named before the path.
        assertEquals(listOf("src/a.rs", "src/a.rs", "server/src/a.rs", "src/a.rs"), listOf(own, web, server, null).map { it.named("src/a.rs") })
    }

    /** An agent that works in the folder above them names each file by its repository: that is the one Files opens from its tree. */
    @Test fun aFileNamedFromTheFolderAboveIsItsRepositorys() = runBlocking {
        val row = row("inside a folder", 1)
        val fix = "/home/dev/Moonship Workspaces/acme-0000/fix"
        assertEquals("$fix/web README.md 1", row.opens("web/README.md", fix))
        val tree = row.files().single { it.inside("web/README.md") != null }
        assertEquals(tree.place.repository to tree.inside("web/README.md"), row.present.place("web/README.md", fix, fix))
        assertEquals("$fix/api src/api.rs 2", row.opens("api/src/api.rs:2", fix))
        assertEquals("$fix/web README.md 1", row.opens("$fix/web/README.md", fix))
        // What lies beside them is of the folder itself.
        assertEquals("$fix notes.md 1", row.opens("notes.md", fix))
        assertNull(row.opens("../other/README.md", fix))
    }

    /** What was opened last stands first, in whichever it is. */
    @Test fun theLastOpenedComesFirst() = runBlocking {
        val parts = row("beside", 1).files()
        val history = DocumentRecents()
        history.add(parts[0].catalog.project, "src/web.rs")
        history.add(parts[1].catalog.project, "README.md")
        history.add("another project", "README.md")
        val recent = history.recent { project, path -> parts.firstOrNull { it.catalog.project == project && path in it.catalog }?.shown(path) }
        assertEquals(listOf("server/README.md", "web/src/web.rs"), recent)
        assertEquals(listOf("server/README.md", "web/README.md"), parts.found("readme.md", recent))
        assertEquals(recent, parts.found("", recent).take(2))
    }

    /** The one that is not the first is not shut out by a name that both have. */
    @Test fun thePathWithoutTheNameFindsItToo() = runBlocking {
        val index = ProjectNames.together(listOf("web" to listOf("src/a.rs", "src/ab.rs"), "server" to listOf("lib/src/a.rs", "src/a.rs")))
        assertEquals(listOf("web/src/a.rs", "server/src/a.rs"), index.search("src/a.rs", emptyList()).paths.take(2))
        assertEquals("server/src/a.rs", index.search("server/src/a", emptyList()).paths.first())
        assertEquals("web/src/ab.rs" to 7, index.search("web/src/ab.rs:7", emptyList()).let { it.paths.first() to it.line })
    }

    /** One that cannot be listed is left out, and the Terminal's own is there once however its folder is written. */
    @Test fun theOthersStayWhereOneCannotBeListed() = runBlocking {
        val row = row("beside", 1)
        refused += row.repositories[1].folder
        val left = row.files()
        assertEquals(listOf("web"), left.map { it.name })
        // What looks for a file says so.
        assertEquals(listOf("server"), left.lack(row.present))
        assertEquals("The files of server were not searched." to "server deposunun dosyalarında arama yapılmadı.", says(RepositoryWords.notSearched(left.lack(row.present))))
        assertEquals("The files of web and server were not searched." to "web ve server depolarının dosyalarında arama yapılmadı.",
            says(RepositoryWords.notSearched(listOf("web", "server"))))
        refused.clear()
        assertEquals(emptyList<String>(), row.files().lack(row.present))
        // The computer names the folder in another way than the Terminal's own listing does.
        val web = "/home/dev/Moonship Workspaces/web-0000/fix/web"
        val over = "/work/web"
        folders[over] = folders.getValue(web)
        val parts = filesOfAll(FilePlace(over), own(over), row.present) { if (it.name == "web") of(it, root = over) else of(it) }
        assertEquals(listOf("web", "server"), parts.map { it.name })
        assertNull(parts.first().place.repository)
    }

    /** "@" in a chat finds the files of all, those of its own folder by their path there, the others by theirs from it. */
    @Test fun atOffersTheOthersByTheirPathFromTheAgentsFolder() = runBlocking {
        val names = NamedFiles.of(row("beside", 1).files().flatMap { it.near })
        assertEquals(listOf("../server/src/server.rs"), names.mentioned("server.rs"))
        assertEquals(listOf("README.md", "../server/README.md"), names.mentioned("readme"))
        assertEquals(listOf("src/web.rs"), names.mentioned("web.rs"))
        val folder = NamedFiles.of(row("inside a folder", 1).files().flatMap { it.near })
        assertEquals(listOf("api/src/api.rs"), folder.mentioned("api.rs"))
    }

    /** One that was started in the folder of another repository has that one's as its own, and the first one's by the way from there. */
    @Test fun atOffersTheFirstOnesByTheirPathWhereTheAgentIsInAnother() = runBlocking {
        val beside = row("beside", 1)
        val names = NamedFiles.of(beside.files(beside.repositories.single { it.name == "server" }.folder).flatMap { it.near })
        assertEquals(listOf("src/server.rs"), names.mentioned("server.rs"))
        assertEquals(listOf("../web/src/web.rs"), names.mentioned("web.rs"))
        assertEquals(listOf("README.md", "../web/README.md"), names.mentioned("readme"))
        val inside = row("inside a folder", 1)
        val folder = NamedFiles.of(inside.files(inside.repositories.single { it.name == "api" }.folder).flatMap { it.near })
        assertEquals(listOf("../web/src/web.rs"), folder.mentioned("web.rs"))
    }

    /** Copied, told to an agent or put into its words, a file has the way from where that works by now, as a folder has. */
    @Test fun aFileIsNamedFromWhereTheAgentWorks() {
        val work = "/home/dev/Moonship Workspaces/web-0000/fix"
        fun names(row: WorkspaceInfo, at: String, vararg whole: String) = whole.map { it.near(at, row.present.map { one -> one.folder } + row.folder) }
        val beside = row("beside", 1)
        val files = arrayOf("$work/web/src/web.rs", "$work/server/src/server.rs", "$work/server")
        assertEquals(listOf("src/web.rs", "../server/src/server.rs", "../server"), names(beside, "$work/web", *files))
        assertEquals(listOf("src/web.rs", "../server/src/server.rs", "../server"), names(beside, "$work/web/src", *files))
        assertEquals(listOf("../web/src/web.rs", "src/server.rs", "$work/server"), names(beside, "$work/server", *files))
        // The project's own copy is another one, and so is any folder elsewhere; nothing is known of a Terminal that does not say where it is.
        for (at in listOf("/home/dev/server", "/", "")) assertEquals(at, files.toList(), names(beside, at, *files))
        // What is beside the project has a short way from its own folder alone.
        assertEquals(listOf("a.rs", "/etc/hosts"), names(beside, "/home/dev/other", "/home/dev/other/a.rs", "/etc/hosts"))
        // An agent that works in the folder around them finds each by the name of its own.
        val (fix, folder) = "/home/dev/Moonship Workspaces/acme-0000/fix" to row("inside a folder", 1)
        assertEquals(listOf("api/src/api.rs", "notes.md"), names(folder, fix, "$fix/api/src/api.rs", "$fix/notes.md"))
        assertEquals(listOf("../api/src/api.rs", "../notes.md"), names(folder, "$fix/web", "$fix/api/src/api.rs", "$fix/notes.md"))
        // With one repository it is as it was.
        val only = "$work/web"
        assertEquals("src/web.rs", files[0].near(only, listOf(only)))
        assertEquals("src/web.rs", files[0].near("$only/src", listOf(only)))
        assertEquals(files[0], files[0].near("/", listOf(only)))
    }

    /** Files shows the others over the folder it opens with, as long as that is one of theirs: not once the shell went elsewhere. */
    @Test fun filesLeadsToTheOthersFromAFolderOfTheirs() {
        val work = "/home/dev/Moonship Workspaces/web-0000/fix"
        fun seen(row: WorkspaceInfo, at: String) = row.present.seenFrom(at, row.folder).map { it.name }
        val beside = row("beside", 1)
        assertEquals(listOf("server"), seen(beside, "$work/web"))
        assertEquals(listOf("web"), seen(beside, "$work/server"))
        assertEquals(listOf("web", "server"), seen(beside, "$work/web/src"))
        for (at in listOf("/home/dev", "/", "/home/dev/server")) assertEquals(at, emptyList<String>(), seen(beside, at))
        assertEquals(listOf("api", "web"), seen(row("inside a folder", 1), "/home/dev/Moonship Workspaces/acme-0000/fix"))
    }

    /** Two tabs of the same name say which repository the other one is of. */
    @Test fun aTabSaysTheRepositoryWhereTwoAreCalledTheSame() {
        assertEquals("README.md", shortest("server/README.md", listOf("src/a.rs")))
        assertEquals("server/README.md", shortest("server/README.md", listOf("README.md")))
        assertEquals("README.md", shortest("README.md", listOf("server/README.md")))
        assertEquals("a/lib.rs", shortest("src/a/lib.rs", listOf("src/b/lib.rs")))
    }

    /** In the column each is a folder of its own: the chosen one of Changes stands open at first, and a file that is opened opens its own. */
    @Test fun eachStandsOpenByItself() {
        val row = row("beside", 1)
        val (web, server) = row.repositories
        val tree = WorkspaceInspector(row.folder)
        tree.begin(web.id)
        assertTrue(tree.isOpen(web) && !tree.isOpen(server))
        tree.toggle(web)
        // It is chosen for a person once, and stays as they leave it.
        tree.begin(web.id)
        assertFalse(tree.isOpen(web))
        tree.reveal("src/db/server.rs", server)
        assertTrue(tree.isOpen(server) && !tree.isOpen(web))
        assertTrue(server.folder + "/src" in tree.expanded && server.folder + "/src/db" in tree.expanded)
        // A folder that has the name of one is no more open for that.
        assertFalse(server.folder in tree.expanded)
    }
}
