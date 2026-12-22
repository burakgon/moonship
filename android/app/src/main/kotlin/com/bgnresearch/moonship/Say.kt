package com.bgnresearch.moonship

import android.content.res.Resources
import androidx.annotation.PluralsRes
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalResources

/** Something a page has to say, put into words only once it is shown: in words of the app, which follow the phone's language, or in a
 * computer's own, which are said in that language where the app knows them. */
internal data class Say(private val id: Int, private val args: List<Any> = emptyList(), private val count: Int? = null, val theirs: String? = null) {
    fun words(resources: Resources): String {
        if (theirs != null) return theirs
        val values = args.map { if (it is Say) it.words(resources) else it }.toTypedArray()
        return if (count != null) resources.getQuantityString(id, count, *values) else if (values.isEmpty()) resources.getString(id) else resources.getString(id, *values)
    }

    companion object {
        /** [values] stand in the words; one of them may be words of the app itself. */
        fun of(@StringRes id: Int, vararg values: Any) = Say(id, values.toList())

        /** [count] of something: the first value in the words, before any others. */
        fun some(@PluralsRes id: Int, count: Int, vararg values: Any) = Say(id, listOf<Any>(count) + values, count)

        /** A computer's own words. */
        fun theirs(words: String) = Say(0, theirs = visibleText(words))
    }
}

@Composable
internal fun said(words: Say): String = words.theirs?.let { saidSentences(it) } ?: words.words(LocalResources.current)
