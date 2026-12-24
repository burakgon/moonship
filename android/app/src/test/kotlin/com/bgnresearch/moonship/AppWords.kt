package com.bgnresearch.moonship

import java.io.File
import java.util.Locale
import javax.xml.parsers.DocumentBuilderFactory
import org.w3c.dom.Element

/** The app's own words in one language, as its tables have them, read without a phone: a word that one does not have is the first one's. */
internal class AppWords(val locale: Locale, vararg folders: String) {
    private val single = mutableMapOf<String, String>()
    private val many = mutableMapOf<String, Map<String, String>>()
    private val lists = mutableMapOf<String, List<String>>()

    init {
        for (file in folders.flatMap { File("src/main/res/$it").listFiles().orEmpty().toList() }.filter { it.name.endsWith(".xml") }) {
            val document = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
            fun each(tag: String, take: (String, Element) -> Unit) = document.getElementsByTagName(tag).let { found ->
                for (i in 0 until found.length) (found.item(i) as Element).let { take(it.getAttribute("name"), it) }
            }
            fun Element.items() = getElementsByTagName("item").let { found -> (0 until found.length).map { found.item(it) as Element } }
            each("string") { name, node -> single[name] = node.said() }
            each("plurals") { name, node -> many[name] = node.items().associate { it.getAttribute("quantity") to it.said() } }
            each("string-array") { name, node -> lists[name] = node.items().map { it.said() } }
        }
    }

    fun one(id: Int, values: Array<out Any> = emptyArray()): String = String.format(locale, single.getValue(R.string::class.java.called(id)), *values)

    fun some(id: Int, n: Int, values: Array<out Any>): String =
        String.format(locale, many.getValue(R.plurals::class.java.called(id)).getValue(if (n == 1) "one" else "other"), *values)

    fun list(name: String) = lists.getValue(name)

    /** [their] says what a computer said. */
    fun say(words: Say, their: (String) -> String = { it }) = words.words({ id, values -> one(id, values) }, { id, n, values -> some(id, n, values) }, their)

    private fun Element.said() = textContent.replace("\\'", "'").replace("\\\"", "\"")
    private fun Class<*>.called(id: Int) = fields.first { it.getInt(null) == id }.name

    companion object {
        val english by lazy { AppWords(Locale.ENGLISH, "values") }
        val turkish by lazy { AppWords(Locale.forLanguageTag("tr"), "values", "values-tr") }
        /** What a computer says, in Turkish. */
        val engine by lazy { EngineWords(File("src/main/res/raw/engine_words.tsv").readText()) }

        /** What both languages say. */
        fun says(words: Say?) = words?.let { english.say(it) } to words?.let { turkish.say(it, engine::sentences) }
    }
}
