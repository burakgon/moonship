package com.bgnresearch.moonship

import com.bgnresearch.moonship.AppWords.Companion.says
import com.bgnresearch.moonship.bridge.McpAlong
import com.bgnresearch.moonship.bridge.McpEntry
import com.bgnresearch.moonship.bridge.McpEntry.State
import com.bgnresearch.moonship.bridge.McpList
import com.bgnresearch.moonship.bridge.McpPlace
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the page of MCP servers says of a server on each computer, and what is asked before one goes there. */
class McpWordsTest {
    private val source = McpEntry("github", shown = "uvx github-mcp", state = State.Works, tools = 12)
    private fun computer(id: String, vararg servers: McpEntry, failure: String? = null, before: Boolean = false, place: McpPlace.() -> McpPlace = { this }) =
        McpComputer(McpPlace(id, list = McpList(servers.toList()), failed = failure != null).place(), id, failure = failure, before = before)
    private fun row(there: McpComputer, does: McpDoes? = null, refusal: McpRefusal? = null) =
        mcpGroup("github", listOf(computer("mac", source), there), { if (it == "pc") does else null }, { if (it == "pc") refusal else null }).rows[1]
    private fun state(state: State, tools: Int = 0, why: String = "") = row(computer("pc", source.copy(state = state, tools = tools, why = why)))

    @Test fun eachStateHasItsLineAndASwitchWhereSomethingCanBeDone() {
        fun McpRow.read() = Triple(says(line).first, says(line).second, on)
        assertEquals(listOf(Triple("Being put there…", "Ekleniyor…", true), Triple("Being removed…", "Kaldırılıyor…", false), Triple("Being tried…", "Deneniyor…", true)),
            McpDoes.entries.map { row(computer("pc"), it).also { row -> assertTrue(row.waits) }.read() })
        // What is true first is said: one that is too old is that also while it is away.
        val older = row(computer("pc") { copy(able = false, here = false) })
        assertEquals(Triple("Needs a newer Moonship", "Moonship’in güncellenmesi gerekiyor", null) to "pc", older.read() to older.update)
        assertEquals(Triple("Not connected", "Bağlı değil", null), row(computer("pc", source) { copy(here = false) }).read())
        for (reads in listOf(computer("pc") { copy(list = null) }, computer("pc") { copy(able = null) })) assertEquals(Triple("Reading…", "Okunuyor…", null), row(reads).read())
        assertEquals(null to "That name is Moonship's own.", row(computer("pc", source, failure = "That name is Moonship's own.")).let { it.on to says(it.line).first })
        assertEquals("Moonship could not save your MCP servers.", says(row(computer("pc") { copy(list = McpList(problem = "Moonship could not save your MCP servers.")) }).line).first)
        assertEquals(Triple("Not there", "Burada yok", false), row(computer("pc")).read())
        val another = source.copy(name = "GitHub", shown = "npx github")
        assertEquals(Triple("Another one: npx github", "Başka bir sunucu: npx github", true), row(computer("pc", another)).read())
        assertEquals(listOf(Triple("Works · 12 tools", "Çalışıyor · 12 araç", true), Triple("Works · 1 tool", "Çalışıyor · 1 araç", true), Triple("Works · no tools", "Çalışıyor · araç yok", true)),
            listOf(12, 1, 0).map { state(State.Works, it).read() })
        assertEquals(listOf("Not tried yet" to "Henüz denenmedi", "Needs you to sign in" to "Giriş yapmanız gerekiyor"), listOf(State.Untried, State.SignIn).map { says(state(it).line) })
        val failed = state(State.Failed, why = "uvx is not on this Mac.")
        assertEquals(Triple("Failed", "Başarısız", true) to ("uvx is not on this Mac." to "uvx bu Mac’te yok."), failed.read() to says(failed.why))
    }

    @Test fun aRefusalStandsWithWhatWasThereAndAnOlderMoonshipIsUpdated() {
        val refused = McpRefusal(Say.theirs("There is no “github” in your list."))
        val row = row(computer("pc"), refusal = refused)
        assertEquals(listOf("Not there", "There is no “github” in your list." to "Listenizde “github” yok.", false, null), listOf(says(row.line).first, says(row.refused), row.on, row.update))
        // What each of them may say instead of doing it is said in Turkish, too, as why an agent keeps one that is out of the list.
        for ((told, turkish) in listOf("github was changed elsewhere. This is how it is now." to "github başka bir yerde değiştirildi. Şimdiki hali bu.",
            "Another change of your MCP servers did not end. Try again." to "MCP sunucularınızdaki başka bir değişiklik bitmedi. Yeniden deneyin.",
            "Moonship could not save your MCP servers." to "Moonship MCP sunucularınızı kaydedemedi.",
            // One of 0.46 takes a phone that reaches it directly for a program.
            "Moonship could not see who asked to change your MCP servers, so it took this for a program. Use the App." to
                "Moonship, MCP sunucularınızı değiştirmeyi kimin istediğini göremedi ve bunu bir programın isteği saydı. Bilgisayardaki Moonship uygulamasını kullanın.",
            "github is out of your list, but still in ~/.codex/config.toml: Codex did not answer." to "github listenizden çıkarıldı ama hâlâ ~/.codex/config.toml içinde: Codex yanıt vermedi."))
            assertEquals(told to turkish, says(Say.theirs(told)))
        // One of before 0.47 may refuse a phone altogether.
        assertEquals("pc", row(computer("pc", before = true), refusal = refused).update)
        val older = McpRefusal(Say.of(R.string.mcp_source_older, "mac"), "mac")
        assertEquals("mac", row(computer("pc", before = true), refusal = older).update)
        assertEquals("mac needs a newer Moonship before it can give this to others." to "Bunu başkalarına verebilmesi için mac bilgisayarındaki Moonship’in güncellenmesi gerekiyor.", says(older.words))
    }

    @Test fun oneThatLacksItCanBeGivenItAndOnePressDoesItForAll() {
        val (mac, pc) = computer("mac", source) to computer("pc")
        assertEquals("github" to "uvx github-mcp", mcpGroup("GITHUB", listOf(mac, pc)).let { it.name to it.shown })
        assertTrue(mcpGroup("github", listOf(mac, pc)).all)
        assertFalse(mcpGroup("github", listOf(mac)).all || mcpGroup("github", listOf(mac, computer("pc", source))).all)
        assertFalse(mcpGroup("github", listOf(mac, computer("pc") { copy(able = false) })).all || mcpGroup("github", listOf(mac, computer("pc") { copy(here = false) })).all)
        assertFalse(mcpGroup("github", listOf(mac, pc), { if (it == "pc") McpDoes.Puts else null }).all)
        // Without a server only those speak that have something to say.
        assertNull(mac.alone() ?: computer("pc") { copy(list = null) }.alone())
        assertEquals("Needs a newer Moonship", says(computer("pc") { copy(able = false, list = null) }.alone()?.line).first)
    }

    @Test fun thePersonIsToldWhatGoesAlong() {
        val along = McpAlong("github", 3, keys = listOf("GITHUB_TOKEN"))
        fun McpAlong.read() = lines("studio").map(::says)
        val goes = "It goes there over your own connections and is kept there as here. This phone keeps none of it." to
            "Oraya kendi bağlantılarınızdan gider ve orada da aynı şekilde saklanır. Bu telefonda saklanmaz."
        assertEquals(listOf("It has a key, GITHUB_TOKEN. ${goes.first}" to "Bir anahtarı var: GITHUB_TOKEN. ${goes.second}"), along.read())
        fun keys(vararg names: String, sure: Boolean = true, address: Boolean = false) = along.copy(keys = names.toList(), sure = sure, address = address).read().single()
            .let { (en, tr) -> en?.removeSuffix(" " + goes.first) to tr?.removeSuffix(" " + goes.second) }
        assertEquals("It has what may be a key, REGION." to "Anahtar olabilecek bir değeri var: REGION.", keys("REGION", sure = false))
        assertEquals("It has 2 keys, A and B." to "2 anahtarı var: A ve B.", keys("A", "B"))
        assertEquals("It has what may be keys, A, B and a key in its command." to "Anahtar olabilecek değerleri var: A, B ve komutunda bir anahtar.", keys("A", "B", "", sure = false))
        assertEquals("It has a key, a key in its address." to "Bir anahtarı var: adresinde bir anahtar.", keys("", address = true))
        val places = McpAlong("db", 1, program = "/opt/homebrew/bin/uvx", starts = "uvx", places = listOf("~/notes", "DATA"), own = listOf("localhost:3000"), leads = listOf("studio.local:80"))
        assertEquals(listOf("There it starts as uvx: /opt/homebrew/bin/uvx is a place on studio." to "Orada uvx adıyla başlatılır: /opt/homebrew/bin/uvx, studio bilgisayarındaki yeridir.",
            "~/notes and DATA: on studio. The other computer looks for the same place of its own." to "~/notes ve DATA: studio bilgisayarında. Öteki bilgisayar kendisindeki aynı yere bakar.",
            "localhost:3000 is each computer’s own." to "localhost:3000, her bilgisayarda o bilgisayarın kendisidir.",
            "studio.local:80 leads to studio, and is reached only in the same network." to "studio.local:80, studio bilgisayarına götürür ve yalnızca aynı ağdayken ulaşılır."), places.read())
        assertEquals("Put github on pc?" to "pc bilgisayarına github eklensin mi?", says(along.asked(listOf("pc"))))
        assertEquals("Put github on pc and mini?" to "pc ve mini bilgisayarlarına github eklensin mi?", says(along.asked(listOf("pc", "mini"))))
        fun McpAlong.offers() = answers().map { (words, keys) -> says(Say.of(words)) to keys }
        assertEquals(listOf(("Send It Along" to "Birlikte Gönder") to true, ("Without It" to "Göndermeden Ekle") to false), along.offers())
        assertEquals(listOf("Send Them Along", "Without Them"), along.copy(keys = listOf("A", "B")).offers().map { it.first.first })
        assertEquals(listOf(("Put It There" to "Ekle") to false), places.offers())
    }
}
