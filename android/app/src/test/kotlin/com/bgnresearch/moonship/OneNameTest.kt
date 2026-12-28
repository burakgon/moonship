package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** One thing has one name wherever a person reads it: the window's, which the iPhone has too. */
class OneNameTest {
    private fun named(vararg words: Int) = words.map { listOf(NewTabTest.english, NewTabTest.turkish).map { say -> say(it, emptyArray()) } }

    @Test fun aModeHasOneNameInItsMenuItsPanelAndATask() {
        for ((kind, names) in mapOf("ask" to listOf("Ask Before Edits", "Düzenlemeden Önce Sor"), "edits" to listOf("Accept Edits", "Düzenlemeleri Kabul Et"),
            "auto" to listOf("Auto", "Otomatik"), "full" to listOf("Full Access", "Tam Erişim"))) {
            assertEquals(listOf(names), named(Access.words(kind)))
            assertEquals(Access.words(kind), mayWords(kind).first)
        }
        assertEquals(R.string.access_plan, mayWords("plan").first)
        assertEquals(listOf(listOf("Plan First", "Önce Planla")), named(R.string.access_plan))
        // Beside the agent's mark it is one word, also where an older chat says it in words of its own.
        assertEquals(listOf(listOf("Asks", "Sorar"), listOf("Edits", "Düzenler"), listOf("Full", "Tam Erişim"), listOf("Plan", "Plan")),
            named(*listOf("Ask before edits", "Edit automatically", "Full access", "Plan mode").map { ChatModeWord.short(it)!! }.toIntArray()))
    }

    /** What a pull request has for an agent names the one that gets it, where that is one. */
    @Test fun wordsAreHandedToAnAgentByItsName() {
        assertEquals(listOf(listOf("Hand to Claude Code", "Claude Code’a Ver"), listOf("Hand to Codex", "Codex’e Ver"), listOf("Hand to OpenCode", "OpenCode’a Ver"), listOf("Hand to Pi", "Pi’ye Ver"),
            listOf("Hand to Antigravity", "Antigravity’ye Ver")), named(*listOf(AgentProgram.Claude, AgentProgram.Codex, AgentProgram.OpenCode, AgentProgram.Pi, AgentProgram.Antigravity)
                .map { handsTo(listOf(it)) }.toIntArray()))
        // Several, none, or one that Moonship does not know.
        for (agents in listOf(listOf(AgentProgram.Claude, AgentProgram.Codex), emptyList(), listOf(null))) assertEquals(R.string.hand_agent, handsTo(agents))
        assertEquals(listOf(listOf("Hand to an Agent", "Ajana Ver")), named(R.string.hand_agent))
    }

    @Test fun whatWaitsAndWhatRingsIsSaidAsInTheWindow() {
        fun blocked(kind: String) = Facts(1, status = "blocked", kind = kind).labelResource!!
        assertEquals(listOf(listOf("Needs your approval", "Onayınızı bekliyor"), listOf("Needs your answer", "Yanıtınızı bekliyor")), named(blocked("permission"), blocked("question")))
        assertEquals(listOf(listOf("Waiting for its plan", "Planını bekliyor")), named(Signal.Plan.label))
        assertEquals(listOf(listOf("Notifications", "Bildirimler"), listOf("Tasks", "Görevler")), named(HomeTab.Inbox.words, HomeTab.Tasks.words))
        assertEquals(listOf(listOf("Notifications", "Bildirimler"), listOf("Scheduled Tasks", "Zamanlanmış Görevler")), named(R.string.alerts, R.string.tasks_title))
        assertEquals(listOf(listOf("Mark as Done", "Bitti Olarak İşaretle"), listOf("Pin to Top", "En Üste Sabitle"), listOf("Don’t Send", "Gönderme"), listOf("Jump to Latest", "En Yeniye Git")),
            named(R.string.list_mark_done, R.string.pin, R.string.queue_remove, R.string.chat_to_end))
        assertEquals(listOf(listOf("All Steps", "Tüm Adımlar"), listOf("Messages Only", "Yalnızca Mesajlar")), named(R.string.shows_everything, R.string.shows_messages))
        assertEquals(listOf(listOf("A New Workspace Each Run", "Her Çalıştırmada Yeni Bir Çalışma Alanı"), listOf("In the Folder Itself, Each Run", "Her Çalıştırmada Klasörün Kendisinde"),
            listOf("One Conversation, a New Message Each Run", "Tek Konuşma, Her Çalıştırmada Yeni Bir Mesaj")), named(R.string.task_new_workspace, R.string.task_folder_itself, R.string.task_one_conversation))
        assertEquals(listOf(listOf("Tell the Agent", "Ajana Bildir"), listOf("Open on GitHub", "GitHub’da Aç")), named(R.string.pull_watch, R.string.pull_github))
    }

    /** A Terminal has its capital wherever a sentence names one, in both languages. */
    @Test fun aTerminalIsWrittenWithItsCapital() {
        val low = listOf(en, tr).flatMap { words -> words.filterValues { said -> said.any { Regex("\\bterminal").containsMatchIn(it) } }.map { "${it.key}: ${it.value}" } }
        assertEquals("", low.joinToString("\n"))
    }

    /** The button says Edit, so what stands beside it says edited. */
    @Test fun aMessageThatIsEditedIsCalledSo() {
        for (name in listOf("wait_changing", "wait_change_first", "rewind_line", "there_rewind_line")) {
            assertTrue("$name: ${en[name]} ${tr[name]}", "be edited" in en.getValue(name).single() || "being edited" in en.getValue(name).single().lowercase())
            assertTrue(name, "düzenlen" in tr.getValue(name).single())
        }
    }

    /** Every button and every row of a menu, in both languages. What only says how things stand is a sentence there as anywhere. */
    @Test fun buttonsAndMenuRowsHaveCapitals() {
        val names = File("src/main/kotlin").walk().filter { it.extension == "kt" }.flatMap { pressed(it.readText()) }.toSortedSet() - said
        assertTrue("the sources are read: ${names.size}", names.size > 250)
        val low = names.mapNotNull { name ->
            // One that is not there stands in a remark.
            val (english, turkish) = listOf(en, tr).map { it[name] ?: return@mapNotNull null }
            if (english.all { it.titled(small) } && turkish.all { it.titled(kucuk) }) null else "$name: $english | $turkish"
        }
        assertEquals("", low.joinToString("\n"))
    }

    /** Rows that tell how something stands, and one that is a sentence with a name in it. */
    private val said = setOf("who_little_left", "plan_used", "chat_locked", "kit_offline", "chat_catching_up", "events_copied", "private_key_loaded", "pair_add_alternate")

    private val small = setOf("a", "an", "the", "and", "or", "of", "to", "in", "on", "for", "with", "at", "by", "from", "into", "as", "via")
    private val kucuk = setOf("ve", "ile", "de", "da", "ya", "için", "veya")

    private fun String.titled(small: Set<String>): Boolean {
        val words = replace(Regex("%(\\d+\\$)?[sd]"), "").split(' ', '-').map { it.trim('“', '”', '"', '(', ')', '…', ',', ':', '·') }.filter { it.firstOrNull()?.isLetter() == true }
        return words.withIndex().all { (at, word) -> word.first().isUpperCase() || at > 0 && word in small || word in setOf("pi", "npm") }
    }

    /** Where the words of a button or a row stand among what it is given. */
    private val places = mapOf("item" to setOf(0), "more" to setOf(0), "Answer" to setOf(0), "SwipeAct" to setOf(0), "MainAction" to setOf(0), "MainAnswer" to setOf(0), "PlainAnswer" to setOf(0),
        "AnswerPair" to setOf(0, 1), "DialogAnswer" to setOf(0), "AnswerButton" to setOf(1, 2), "FootChip" to setOf(0), "PadButton" to setOf(0), "Action" to setOf(0), "Toggle" to setOf(0),
        "Tool" to setOf(1), "RoundControl" to setOf(1), "HeadControl" to setOf(1), "Choice" to setOf(1), "MakeSheet" to setOf(1), "MenuChoice" to setOf(0), "Confirm" to setOf(2), "FilenameSheet" to setOf(2),
        "LossQuestion" to setOf(5), "Step" to setOf(1), "DropdownMenuItem" to setOf(0))
    private val named = setOf("words", "label", "action", "confirmLabel", "button", "done", "act", "plain", "main", "text")

    /** The names of the words that [source] puts on what is pressed. */
    private fun pressed(source: String): List<String> = buildList {
        for (call in Regex("\\b([A-Za-z]+)\\(").findAll(source)) {
            val name = call.groupValues[1]
            val open = call.range.last
            if (source.substring(0, call.range.first).trimEnd().endsWith("fun")) continue
            val end = close(source, open)
            val inside = arguments(source.substring(open + 1, end))
            val block = Regex("\\s*\\{").matchAt(source, end + 1)?.let { source.substring(it.range.last, close(source, it.range.last)) }
            when (name) {
                "Detail" -> if (block != null || inside.any { it.trim().startsWith("onClick") }) addAll(words(inside.first()))
                "TextButton", "OutlinedButton", "FilledTonalButton" -> block?.let { for (one in Regex("\\bText\\(").findAll(it)) addAll(words(arguments(it.substring(one.range.last + 1, close(it, one.range.last))).first())) }
                "NetLine", "Notice" -> for (one in inside) if (one.trim().startsWith("action")) addAll(words(one))
                else -> places[name]?.let { at ->
                    for ((n, one) in inside.withIndex()) {
                        val label = Regex("^\\s*(\\w+)\\s*=(?!=)").find(one)?.groupValues?.get(1)
                        if (if (label == null) n in at else label in named) addAll(words(one))
                    }
                }
            }
        }
    }

    private fun words(source: String) = Regex("R\\.(?:string|plurals)\\.(\\w+)").findAll(source).map { it.groupValues[1] }.toList()

    /** What stands between the commas of a call. */
    private fun arguments(source: String): List<String> = buildList {
        var from = 0
        var at = 0
        while (at < source.length) {
            if (source[at] == ',') {
                add(source.substring(from, at))
                from = at + 1
            }
            at = after(source, at)
        }
        add(source.substring(from))
    }

    /** Where the bracket that opens at [from] closes. */
    private fun close(source: String, from: Int): Int {
        var at = from + 1
        while (at < source.length && source[at] !in ")}]") at = after(source, at)
        return at.coerceAtMost(source.length)
    }

    /** Past what stands at [at]: a letter, or as one thing what is in brackets, a string, a sign or a remark. */
    private fun after(source: String, at: Int): Int = when {
        source[at] in "({[" -> close(source, at) + 1
        source.startsWith("\"\"\"", at) -> past(source, "\"\"\"", at + 3)
        source[at] == '"' -> {
            var end = at + 1
            while (end < source.length && source[end] != '"') end = when {
                source[end] == '\\' -> end + 2
                source.startsWith("\${", end) -> close(source, end + 1) + 1
                else -> end + 1
            }
            end + 1
        }
        source[at] == '\'' -> past(source, "'", at + if (source.startsWith("\\", at + 1)) 3 else 2)
        source.startsWith("//", at) -> past(source, "\n", at)
        source.startsWith("/*", at) -> past(source, "*/", at)
        else -> at + 1
    }

    private fun past(source: String, mark: String, from: Int) = source.indexOf(mark, from).let { if (it < 0) source.length else it + mark.length }

    private companion object {
        /** Every word of a language by its name; of one that counts, each of its forms. */
        fun table(folder: String): Map<String, List<String>> = buildMap {
            for (file in File("src/main/res/$folder").listFiles().orEmpty().filter { it.name.endsWith(".xml") }) {
                val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
                fun each(tag: String) = document.getElementsByTagName(tag).let { found -> (0 until found.length).map { found.item(it) } }
                for (one in each("string")) put(one.attributes.getNamedItem("name").nodeValue, listOf(one.textContent))
                for (one in each("item")) one.parentNode.attributes.getNamedItem("name")?.nodeValue?.let { put(it, get(it).orEmpty() + one.textContent) }
            }
        }
        val en = table("values")
        val tr = table("values-tr")
    }
}
