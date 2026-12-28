package com.bgnresearch.moonship

/** What an agent asks, its Markdown read: a first paragraph is the title of its card, or of one that also explains itself the question it begins with; and what comes after
 * that stands under it as in any message. */
internal data class AskedWords(
    /** None where the plane's head would not hold it, or it begins otherwise: then that says who asks, and all of it stands over the choices. */
    val title: List<MdSpan>?,
    val rest: List<MdBlock>,
) {
    companion object {
        /** [fits] tells whether a table has room in the card. Nothing moves sideways there: with one that has none all stands as it was written. */
        fun of(asked: String, fits: (MdBlock.Table) -> Boolean = { true }): AskedWords {
            val words = visible(asked, breaks = false)
            val lead = QuestionLead.of(words)?.takeIf { it.asks.length <= LONG_TITLE }
            val blocks = ChatMarkdown.read(lead?.rest ?: words)
            if (!tables(blocks).all(fits)) return AskedWords(null, listOf(MdBlock.Paragraph(listOf(MdSpan(words)))))
            if (lead != null) return AskedWords(listOf(MdSpan(lead.asks)), blocks)
            val first = (blocks.firstOrNull() as? MdBlock.Paragraph)?.spans?.takeIf { it.said.length <= LONG_TITLE }
            return if (first == null) AskedWords(null, blocks) else AskedWords(first, blocks.drop(1))
        }

        /** The question it begins with, else its first line that has words, without their marks. */
        fun begins(asked: String): String = visible(asked, breaks = false).let { words ->
            QuestionLead.of(words)?.asks ?: ChatPiece.of(ChatMarkdown.read(words)).asSequence().flatMap { it.words.lineSequence() }.firstOrNull { it.isNotBlank() }.orEmpty()
        }

        private fun tables(blocks: List<MdBlock>): List<MdBlock.Table> = blocks.flatMap { block ->
            when (block) {
                is MdBlock.Table -> listOf(block)
                is MdBlock.Quote -> tables(block.blocks)
                is MdBlock.Listing -> block.items.flatMap { tables(it.blocks) }
                else -> emptyList()
            }
        }
    }
}

/** The words of these as they are read. */
internal val List<MdSpan>.said: String get() = joinToString("") { it.text }

/** A choice's name and what the agent says about it, the marks within their lines read: "1. Foo" is no list. Where its name ends in "(Recommended)" that is a
 * mark behind it, and the answer keeps the whole name. */
internal data class ChoiceWords(val name: List<MdSpan>, val about: List<MdSpan>, val recommended: Boolean) {
    companion object {
        fun of(name: String, about: String): ChoiceWords {
            val (bare, recommended) = recommended(visible(name, breaks = false))
            return ChoiceWords(words(bare), words(visible(about, breaks = false)), recommended)
        }

        fun recommended(name: String): Pair<String, Boolean> {
            val whole = name.trimEnd()
            val at = whole.lastIndexOf('(')
            val rest = if (at < 0) "" else whole.substring(0, at).trimEnd()
            val says = rest.isNotEmpty() && whole.endsWith(')') && whole.substring(at + 1, whole.length - 1).trim().equals("recommended", ignoreCase = true)
            return if (says) rest to true else name to false
        }

        /** Its row is one button: where a link in it leads is written behind its words. */
        private fun words(text: String): List<MdSpan> {
            val spans = if (text.isBlank()) emptyList() else ChatMarkdown.words(text)
            var linked = ""
            return spans.flatMapIndexed { at, span ->
                val plain = span.copy(link = null)
                val link = span.link
                if (link.isNullOrEmpty()) return@flatMapIndexed listOf(plain)
                linked += span.text
                // One of several styles is several pieces.
                if (spans.getOrNull(at + 1)?.link == link) return@flatMapIndexed listOf(plain)
                val all = if (link.endsWith(linked)) listOf(plain) else listOf(plain, MdSpan(" ($link)"))
                linked = ""
                all
            }
        }
    }
}
