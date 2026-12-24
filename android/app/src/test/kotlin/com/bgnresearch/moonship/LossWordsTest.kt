package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Deletion
import com.bgnresearch.moonship.bridge.Kept
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.RepositoryKept
import com.bgnresearch.moonship.bridge.RepositoryLoss
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the question before a deletion says. Its English is the window's, whose own tests hold the same sentences. */
class LossWordsTest {
    private fun words(turkish: Boolean, vararg all: String) = LossWords(if (turkish) NewTabTest.turkish else NewTabTest.english,
        all.map { ProjectRepository(it, it, ".", "/w/$it", "/w/$it", "ms/fix", missing = false) })
    private fun says(seen: Deletion, turkish: Boolean = false, vararg all: String) =
        words(turkish, *all).run { lost(seen) + goes(seen) + listOfNotNull(gone(seen), stash(seen)) }

    private fun part(name: String, commits: Int = 0, uncommitted: Int = 0, lost: List<String> = emptyList(), more: Int = 0, branch: String = "ms/fix") =
        RepositoryLoss(name, name, uncommitted, branch, commits, lost, more)

    /** As a computer tells it: the sums first, then each of [parts], where there are any. */
    private fun told(folder: String, branch: String, commits: Int, uncommitted: Int, lost: List<String>, more: Int, parts: List<RepositoryLoss> = emptyList(),
        loose: List<String> = emptyList()): Deletion {
        fun JSONObject.of(uncommitted: Int, branch: String, commits: Int, lost: List<String>, more: Int) =
            put("uncommitted", uncommitted).put("branch", branch).put("commits", commits).put("lost", JSONArray(lost)).put("more", more)
        val answer = JSONObject().put("version", 1).put("workspace", "w").put("key", "0".repeat(64)).put("folder", folder).put("terminals", JSONArray())
            .of(uncommitted, branch, commits, lost, more)
        if (parts.isNotEmpty()) answer.put("loose", JSONArray(loose)).put("repositories",
            JSONArray(parts.map { JSONObject().put("id", it.id).put("name", it.name).of(it.uncommitted, it.branch, it.commits, it.lost, it.more) }))
        return runBlocking { ProjectDirectory { Reply.Text(answer.toString()) }.deletion("w") }
    }
    private fun deletion(vararg parts: RepositoryLoss, loose: List<String> = emptyList(), more: Int = 0) = told("deleted", parts.first().branch, parts.sumOf { it.commits },
        parts.sumOf { it.uncommitted }, parts.flatMap { one -> one.lost.map { one.name + "/" + it } } + loose, parts.sumOf { it.more } + more, parts.toList(), loose)
    private fun goes(vararg parts: RepositoryLoss) = deletion(*parts).let { words(false).goes(it) to words(true).goes(it) }

    @Test fun ofSeveralRepositoriesItIsSaidWhatEachLosesAndKeeps() {
        val told = runBlocking { ProjectDirectory { Reply.Text(Examples.repositories("works", "deletion").toString()) }.deletion("%032x".format(4)) }
        assertEquals(listOf("Lost for good, as Git ignores them: server/.env.local.", "Lost for good, made or changed beside the repositories: notes.md.",
            "Their folders go. The branch ms/fix-login goes too in server and notes; web’s stays: 1 commit is nowhere else.", "1 uncommitted file of server is kept in Git’s stash."), says(told))
        assertEquals(listOf("Git bunları yok saydığı için kalıcı olarak kaybolur: server/.env.local.", "Depoların yanında eklenen ya da değişen şunlar kalıcı olarak kaybolur: notes.md.",
            "Klasörleri silinir. ms/fix-login dalı server ve notes depolarında da silinir; web deposundaki kalır: 1 commit başka hiçbir yerde yok.",
            "server deposundaki 1 commit edilmemiş dosya Git’in stash’inde saklanır."), says(told, turkish = true))
        // Each repository has a word before any has a second.
        val all = deletion(part("web", 0, 1, listOf("a", "b", "c", "d", "e"), 2), part("server", 2, 3, listOf(".env.local")), part("docs"))
        assertEquals(listOf("Lost for good, as Git ignores them: web/a, web/b, web/c, server/.env.local and 4 more.",
            "Their folders go. The branch ms/fix goes too in web and docs; server’s stays: 2 commits are nowhere else.",
            "1 uncommitted file of web and 3 of server are kept in Git’s stash."), says(all))
        assertEquals("Git bunları yok saydığı için kalıcı olarak kaybolur: web/a, web/b, web/c, server/.env.local ve 4 tane daha.", says(all, turkish = true)[0])
        assertEquals("web deposundaki 1 ve server deposundaki 3 commit edilmemiş dosya Git’in stash’inde saklanır.", says(all, turkish = true)[2])
        assertEquals("9 uncommitted files of 4 repositories are kept in Git’s stash." to "4 depodaki commit edilmemiş 9 dosya Git’in stash’inde saklanır.",
            deletion(part("a", 0, 1), part("b", 0, 2), part("c", 0, 3), part("d", 0, 3), part("e")).let { words(false).stash(it) to words(true).stash(it) })
    }

    @Test fun theirBranchIsSaidAsOneWhereItIsOne() {
        for ((parts, said) in listOf(
            listOf(part("web"), part("server")) to
                ("The folders and branches of web and server go." to "web ve server depolarının klasörleri ve dalları silinir."),
            listOf(part("web"), part("server", 2)) to
                ("Their folders go. web’s branch ms/fix goes too; server’s stays: 2 commits are nowhere else." to
                    "Klasörleri silinir. web deposundaki ms/fix dalı da silinir; server deposundaki kalır: 2 commit başka hiçbir yerde yok."),
            listOf(part("docs"), part("web", 1), part("server", 2)) to
                ("Their folders go. docs’ branch ms/fix goes too; it stays in web and server: 3 commits are nowhere else." to
                    "Klasörleri silinir. docs deposundaki ms/fix dalı da silinir; web ve server depolarında kalır: 3 commit başka hiçbir yerde yok."),
            listOf(part("web", 1), part("server", 2)) to
                ("Their folders go. The branch ms/fix stays in web and server: 3 commits are nowhere else." to
                    "Klasörleri silinir. ms/fix dalı web ve server depolarında kalır: 3 commit başka hiçbir yerde yok."),
            listOf(part("a"), part("b"), part("c"), part("d"), part("e", 1)) to
                ("Their folders go. The branch ms/fix goes too in 4 repositories; e’s stays: 1 commit is nowhere else." to
                    "Klasörleri silinir. ms/fix dalı 4 depoda da silinir; e deposundaki kalır: 1 commit başka hiçbir yerde yok."),
            // A branch of another name was checked out in one of them, or none.
            listOf(part("web"), part("server", 2, branch = "try")) to
                ("Their folders go. web’s branch ms/fix goes too; server’s branch try stays: 2 commits are nowhere else." to
                    "Klasörleri silinir. web deposundaki ms/fix dalı da silinir; server deposundaki try dalı kalır: 2 commit başka hiçbir yerde yok."),
            listOf(part("web", branch = ""), part("server", 2, branch = "try")) to
                ("Their folders go. server’s branch try stays: 2 commits are nowhere else." to
                    "Klasörleri silinir. server deposundaki try dalı kalır: 2 commit başka hiçbir yerde yok."),
            listOf(part("web"), part("api", branch = "try"), part("docs", 1), part("server", 1)) to
                ("Their folders go. The branches of web and api go too; the branches of docs and server stay: 2 commits are nowhere else." to
                    "Klasörleri silinir. web ve api depolarının dalları da silinir; docs ve server depolarının dalları kalır: 2 commit başka hiçbir yerde yok."),
            listOf(part("web", 1), part("api", 1, branch = "try")) to
                ("Their folders go. The branches of web and api stay: 2 commits are nowhere else." to
                    "Klasörleri silinir. web ve api depolarının dalları kalır: 2 commit başka hiçbir yerde yok."),
            listOf(part("web", branch = ""), part("server", branch = "")) to
                ("The folders of web and server go." to "web ve server depolarının klasörleri silinir."),
            listOf(part("a", branch = ""), part("b", branch = ""), part("c", branch = ""), part("d", branch = "")) to
                ("The folders of 4 repositories go." to "4 deponun klasörleri silinir."),
        )) assertEquals(said, goes(*parts.toTypedArray()))
    }

    /** Nothing is deleted of one whose folder was gone before: the others go by their names then, also where one is left. */
    @Test fun ofOneWhoseFolderIsGoneAlreadyItIsSaidThatNothingIsDeleted() {
        assertEquals(listOf("The folder and the branch of web go.", "server’s folder is gone already: nothing of it is deleted."),
            says(deletion(part("web")), false, "web", "server"))
        assertEquals(listOf("web deposunun klasörü ve dalı silinir.", "server deposunun klasörü zaten yok: ondan hiçbir şey silinmez."),
            says(deletion(part("web")), true, "web", "server"))
        val one = deletion(part("web", 2, 1))
        assertEquals(listOf("The folder of web goes. Its branch ms/fix stays: 2 commits are nowhere else.",
            "The folders of server and docs are gone already: nothing of them is deleted.", "1 uncommitted file of web is kept in Git’s stash."), says(one, false, "server", "web", "docs"))
        assertEquals(listOf("web deposunun klasörü silinir. ms/fix dalı kalır: 2 commit başka hiçbir yerde yok.",
            "server ve docs depolarının klasörleri zaten yok: onlardan hiçbir şey silinmez.", "web deposundaki 1 commit edilmemiş dosya Git’in stash’inde saklanır."), says(one, true, "server", "web", "docs"))
        assertEquals(listOf("The folder of web goes.", "The folders of 4 repositories are gone already: nothing of them is deleted."),
            says(deletion(part("web", branch = "")), false, "web", "a", "b", "c", "d"))
        val two = deletion(part("web"), part("server"))
        assertEquals(listOf("The folders and branches of web and server go.", "docs’ folder is gone already: nothing of it is deleted."), says(two, false, "web", "server", "docs"))
        // All of them are there, or the folder stays: not a word more.
        assertNull(words(false, "web", "server").gone(two))
        assertNull(words(false, "web", "server").gone(told("shared", "ms/fix", 0, 0, emptyList(), 0, listOf(part("web")))))
        // An earlier computer names none of them.
        assertNull(words(false, "web", "server").gone(told("deleted", "ms/fix", 0, 0, emptyList(), 0)))
    }

    /** One repository alone in a folder of its own is no more than that; what lies beside it there is named all the same. */
    @Test fun oneRepositoryWithFilesBesideItSaysWhatIsLostOfBoth() {
        val one = deletion(part("api", lost = listOf(".env")), loose = listOf("notes.md", "plan.md"))
        assertEquals(listOf("Lost for good, as Git ignores them: .env.", "Lost for good, made or changed beside the repository: notes.md, plan.md.", "Its folder and its branch go."), says(one))
        assertEquals("Deponun yanında eklenen ya da değişen şunlar kalıcı olarak kaybolur: notes.md, plan.md.", says(one, turkish = true)[1])
        // More lies beside them than has a name in the answer.
        val many = deletion(part("api"), part("web"), loose = listOf("a", "b", "c", "d", "e"), more = 3)
        assertEquals("Lost for good, made or changed beside the repositories: a, b, c, d and 4 more.", says(many)[0])
    }

    @Test fun withOneRepositoryItSaysWhatItSaid() {
        fun seen(folder: String, branch: String = "", commits: Int = 0, uncommitted: Int = 0, lost: List<String> = emptyList(), more: Int = 0) =
            told(folder, branch, commits, uncommitted, lost, more)
        assertEquals(listOf("Lost for good, as Git ignores them: .env, a, b, c and 8 more.", "Its folder goes. The branch ms/idle stays: 2 commits are nowhere else.",
            "3 uncommitted files are kept in Git’s stash."), says(seen("deleted", "ms/idle", 2, 3, listOf(".env", "a", "b", "c", "d"), 7)))
        assertEquals("Klasörü silinir. ms/idle dalı kalır: 1 commit başka hiçbir yerde yok.", words(true).goes(seen("deleted", "ms/idle", 1)))
        assertEquals(listOf("Its folder and its branch go."), says(seen("deleted", "ms/idle")))
        assertEquals(listOf("Its folder goes."), says(seen("deleted")))
        assertEquals(listOf("Its folder is gone already.", "The folder stays: another workspace uses it.", "The folder and everything in it stay where they are."),
            listOf("missing", "shared", "kept").map { words(false).goes(seen(it)) })
        assertEquals("1 uncommitted file is kept in Git’s stash.", words(false).stash(seen("deleted", uncommitted = 1)))
        assertNull(words(false).stash(seen("deleted")))
        assertTrue(words(false).lost(seen("deleted")).isEmpty())
    }

    @Test fun whatIsKeptIsSaidWithTheRepositoryItIsIn() {
        val told = runBlocking { ProjectDirectory { Reply.Text(Examples.repositories("works", "deleted").toString()) }.delete(deletion(part("web"))) }
        assertEquals("web: ms/fix-login; server: Moonship workspace \"Fix login\"", told.words())
        assertEquals("web: s, b", Kept("s", "b", listOf(RepositoryKept("web", "s", "b"), RepositoryKept("api", "", ""))).words())
        assertNull(Kept("", "", listOf(RepositoryKept("web", "", ""), RepositoryKept("api", "", ""))).words())
        // Of one it is as it was.
        assertEquals("s, b", Kept("s", "b").words())
        assertEquals("b", Kept("", "b", listOf(RepositoryKept("api", "", "b"))).words())
        assertNull(Kept("", "").words())
    }
}
