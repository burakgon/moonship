package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem

/** What can be done about an alert without opening the app. */
internal sealed interface AlertDeed {
    /** The card's own two answers, to card [ask]. What it [asks], [why] and its [words] stand whole in the alert. */
    data class Decide(val ask: String, val yes: String, val yesName: String, val no: String, val noName: String, val asks: String, val why: String, val words: String) : AlertDeed {
        /** All that is shown of it, by which the card is known again. */
        val shown get() = "$asks\n$why\n$words"

        /** What stands in the one line that is seen beside the answers: what they allow goes first, and why that is asked after it. */
        fun line(says: EngineWords?): String {
            val asked = if (asks == RUN) "Run ${words.substringBefore('\n')}?" else asks
            return listOf(says?.say(asked) ?: asked, told(AskedFor.why(why), says).replace('\n', ' ')).filter { it.isNotBlank() }.joinToString(" · ")
        }

        /** The whole of it, as the card has it: why it is asked before what is asked for, whose words are not the computer's. */
        fun whole(says: EngineWords?): String = listOf(says?.say(asks) ?: asks, told(why, says), words).filter { it.isNotBlank() }.joinToString("\n")

        private fun told(text: String, says: EngineWords?) = says?.lines(text) ?: text
    }
    /** Words go into the conversation. */
    data object Reply : AlertDeed
    /** Only the app shows all there is to see. */
    data object Open : AlertDeed

    companion object {
        /** What stands whole in an alert is no longer than this. */
        private const val MOST = 320
        private const val LINES = 6
        /** The computer's question for a command. */
        private const val RUN = "Run this command?"

        private val SEEN_WHOLE_IN_THE_APP = listOf("trust", "cut", "partial", "diff", "plan", "folders", "folder", "drawn")

        /** What the card [item] can be answered with there. A plan, a folder to trust, a question with choices, and whatever does not stand whole in an alert or
         * destroys something is answered in the app, where all of it is seen. A standing answer is never offered. */
        fun of(item: ChatItem): AlertDeed {
            val card = askOf(item) as? ChatAsk.Allow ?: return Open
            val json = item.json
            // What is told of it is all there is: no change to files, no plan, no line breaks that may be the screen's own.
            if (json.optString("of") != "allow" || SEEN_WHOLE_IN_THE_APP.any { json.optBoolean(it) || json.optJSONObject(it) != null || json.optJSONArray(it) != null || (json.opt(it) as? String)?.isNotEmpty() == true }) return Open
            val yes = card.main ?: return Open
            val no = card.no ?: return Open
            if (yes.optBoolean("standing") || yes.optBoolean("no") || yes.optString("id").isEmpty() || no.optString("id").isEmpty()) return Open
            val raw = json.optString("code")
            val code = visible(raw, breaks = false)
            // Signs nobody can see are shown as such in the app alone.
            if (code != raw || code.isBlank() || destroys(code)) return Open
            val words = listOf(code, json.optString("what"), json.optString("where")).filter { it.isNotBlank() }.distinct().joinToString("\n") { visible(it, breaks = false) }
            val decide = Decide(item.id, yes.optString("id"), yes.optString("name"), no.optString("id"), no.optString("name"), visible(item.title, breaks = false),
                visible(json.optString("why").trim(), breaks = false), words)
            return if (decide.shown.length > MOST || decide.shown.lines().size > LINES) Open else decide
        }

        /** Whether [code] may take something away for good, or does what cannot be seen in it. Rather one too many: such a card is only answered in the app. */
        fun destroys(code: String): Boolean = DESTROYS.any { it.containsMatchIn(code) }

        private val DESTROYS = listOf(
            """(?i)\b(rm|rmdir|unlink|shred|dd|mkfs\S*|fdisk|diskutil|truncate|del|erase|format|remove-item|trash)\b""",
            """(?i)\b(sudo|doas|su|chmod|chown|kill|killall|pkill|shutdown|reboot|halt|launchctl|systemctl)\b""",
            """(?i)\bgit\b.*\b(push|reset|clean|checkout|restore|rebase|branch\s+-\w*d|stash\s+(drop|clear)|filter-\w+|gc|reflog|tag\s+-d|worktree\s+remove)\b""",
            """(?i)\b(drop|truncate|delete|alter|update)\b[\s\S]*\b(table|database|from|schema|set|index)\b""",
            """(?i)\b(delete|destroy|uninstall|purge|prune|wipe|publish|deploy|release|apply)\b""",
            """(?i)(--force|--hard|-delete\b|--yes|\s-f\b|\s-y\b)""",
            """(?i)\b(curl|wget|iwr|invoke-webrequest)\b[\s\S]*(\||-X|--request|-d\b|--data|-F\b|-T\b|--upload)""",
            """(?i)\b(eval|exec|base64|xargs)\b""",
            """\|\s*(ba|z|fi)?sh\b""",
            """(^|[^>&0-9])>[^>&]""",
            """`|\$\(""",
        ).map(::Regex)
    }
}
