package com.bgnresearch.moonship

import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalResources

/** Something a page has to say, put into words only once it is shown: in words of the app, which follow the phone's language, or in a
 * computer's own, which are said in that language where the app knows them. */
internal data class Say(private val id: Int, private val args: List<Any> = emptyList(), private val count: Int? = null, val theirs: String? = null,
    private val where: Any? = null) {
    /** [their] says a computer's own words in the phone's language. */
    fun words(resources: Resources, their: (String) -> String = { it }): String =
        words({ id, values -> if (values.isEmpty()) resources.getString(id) else resources.getString(id, *values) },
            { id, n, values -> resources.getQuantityString(id, n, *values) }, their)

    /** By a table of the app's words: [one] of them, or [some] by how many there are of what it says. */
    fun words(one: (Int, Array<Any>) -> String, some: (Int, Int, Array<Any>) -> String, their: (String) -> String = { it }): String {
        fun plain(value: Any) = if (value is Say) value.words(one, some, their) else value
        val words = when {
            theirs != null -> their(theirs)
            id == 0 -> args.joinToString("") { plain(it).toString() }
            else -> {
                val values = args.map(::plain).toTypedArray()
                if (count != null) some(id, count, values) else one(id, values)
            }
        }
        return if (where == null) words else RepositoryWords.step(one, words, plain(where).toString())
    }

    /** The same for one repository of several, or for more of them: "Commit 3 Files in web…". As it is where it is for none by [name]. */
    fun within(name: Any?) = if (name == null) this else copy(where = name)

    companion object {
        /** [values] stand in the words; one of them may be words of the app itself. */
        fun of(@StringRes id: Int, vararg values: Any) = Say(id, values.toList())

        /** [count] of something: the first value in the words, before any others. */
        fun some(@PluralsRes id: Int, count: Int, vararg values: Any) = Say(id, listOf<Any>(count) + values, count)

        /** A computer's own words. */
        fun theirs(words: String) = Say(0, theirs = visibleText(words))

        /** What a person called something: it is the same in every language. */
        fun name(words: String) = Say(0, listOf(visibleText(words)))

        /** One after the other, as they are. */
        fun all(vararg parts: Any) = Say(0, parts.toList())
    }
}

@Composable
internal fun said(words: Say): String {
    val table = saidThere()
    return words.words(LocalResources.current) { table?.sentences(it) ?: it }
}
