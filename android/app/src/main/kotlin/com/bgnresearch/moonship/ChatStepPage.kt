package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem

// A command that worked with a page of Moonship's browser leads to that page.

/** A page as a command names it: by its number, and by the address where it is the one that opened it. */
internal data class StepPage(val number: Int, val address: String?)

private val PARTS = Regex("&&|\\|\\||[;|\\n]")
private val BLANKS = Regex("\\s+")

/** The page that the commands of a [line] worked with last. One just opened says its number first in what it printed, [out]. */
internal fun pageOf(line: String, out: String): StepPage? {
    if ("browser" !in line) return null
    for (part in line.split(PARTS).asReversed()) {
        val words = part.trim().split(BLANKS).map { it.trim('\'', '"') }.filter { !it.startsWith("--") }
        if (words.size < 3 || words[0].substringAfterLast('/') != "moonship" || words[1] != "browser") continue
        fun number(word: String?) = word?.trim()?.toIntOrNull()?.takeIf { it > 0 }
        val found = when (words[2]) {
            "open" -> number(out.lineSequence().firstOrNull())?.let { StepPage(it, words.getOrNull(3)?.takeIf(::webLink)) }
            "close", "list", "status", "help" -> null
            else -> number(words.getOrNull(3))?.let { StepPage(it, null) }
        }
        if (found != null) return found
    }
    return null
}

private fun page(item: ChatItem) = if (item.kind == "step" && item.json.optString("verb") == "run" && item.state == "done") pageOf(item.json.optString("what"), item.out) else null

/** Where the page is that [step] worked with: what it opened itself, or the last step before it that opened the page of that number. */
internal fun pageAddress(step: ChatItem, items: List<ChatItem>): String? {
    val page = page(step) ?: return null
    if (page.address != null) return page.address
    return items.asReversed().asSequence().filter { it.at <= step.at }.mapNotNull(::page).firstOrNull { it.number == page.number && it.address != null }?.address
}
