package com.bgnresearch.moonship.kit

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import com.bgnresearch.moonship.G

/** What stands in a menu, in groups, said by the page each time the menu is drawn:
 *
 *     PageMenu("page-more") {
 *         trio { item(t(R.string.done), G.CircleCheck) { … } }
 *         group { item(t(R.string.session_rename), G.Pencil) { … } }
 *         group { item(t(R.string.delete), G.Trash, danger = true) { … } }
 *     }
 */
internal class MenuRows(private val say: (Int, Array<out Any>) -> String) {
    private val said = mutableListOf<MenuGroup>()

    /** The app's words, as a page says them outside a menu. */
    fun t(@StringRes key: Int, vararg values: Any): String = say(key, values)

    /** The things done most, side by side at the top, each with its icon over its word: three of them, or as many as there are now. [heading] is what they are about,
     * and [sign] stands before it. */
    fun trio(heading: String? = null, sign: G? = null, rows: MenuGroup.() -> Unit) { said += MenuGroup(heading, beside = true, quiet = true, sign = sign).apply(rows) }

    /** Rows that belong together. [heading] is what the menu asks, where it is a question ("Snooze until"), or what its rows are about.
     * [apart]: they are about something else than the rest, and come after all of it. [quiet]: the heading asks nothing and names nothing, it only tells something of what
     * the menu is about, as when it was said. */
    fun group(heading: String? = null, apart: Boolean = false, quiet: Boolean = false, rows: MenuGroup.() -> Unit) {
        said += MenuGroup(heading, beside = false, apart, quiet).apply(rows)
    }

    /** The groups as they are drawn: the trio on top, none that has nothing to offer now, and what destroys last, in its group and
     * in the menu, wherever the page said it. */
    val groups: List<MenuGroup>
        get() = said.filter { it.rows.isNotEmpty() }.sortedBy { group ->
            if (group.beside) 0 else if (group.apart) 3 else if (group.rows.any(MenuRow::danger)) 2 else 1
        }

    /** The menu at the end of [way], the rows gone into one after the other, with the row that opened it. A row that has gone since
     * leaves one at the menu before it. */
    fun at(way: List<String>): Pair<MenuRow?, MenuRows> {
        var opened: MenuRow? = null
        var here = this
        for (step in way) {
            val row = here.said.flatMap { it.rows }.firstOrNull { it.key == step && it.enabled && it.opens != null } ?: break
            opened = row
            here = MenuRows(say).apply(row.opens!!)
        }
        return opened to here
    }
}

internal class MenuGroup(val heading: String?, val beside: Boolean, val apart: Boolean = false, val quiet: Boolean = false, val sign: G? = null) {
    private val said = mutableListOf<MenuRow>()
    val rows: List<MenuRow> get() = said.sortedBy(MenuRow::danger)

    /** A row that does something. [note] stands under its words: the account, the value it has now. [chosen] where the rows are a
     * choice; one that is chosen has a check. [mark] is a sign of its own in the icon's place, an agent's for example. The keys of a
     * keyboard begin at the one that is [first] for them, wherever it stands. */
    fun item(words: String, icon: G? = null, tag: String = "", note: String? = null, chosen: Boolean? = null, enabled: Boolean = true,
        danger: Boolean = false, mark: (@Composable () -> Unit)? = null, first: Boolean = false, onClick: () -> Unit) {
        said += MenuRow(words, icon, tag, note, chosen, enabled, danger, mark, null, first, run = onClick)
    }

    /** A row that opens more rows, in its own menu and with a way back over them. TalkBack's actions of a thing have no menu in them: [flat] are the ones that stand
     * there in its place. */
    fun more(words: String, icon: G? = null, tag: String = "", note: String? = null, enabled: Boolean = true,
        mark: (@Composable () -> Unit)? = null, flat: (MenuGroup.() -> Unit)? = null, rows: MenuRows.() -> Unit) {
        said += MenuRow(words, icon, tag, note, null, enabled, false, mark, rows, false, flat) {}
    }
}

internal class MenuRow(
    val words: String, val icon: G?, val tag: String, val note: String?, val chosen: Boolean?, val enabled: Boolean, val danger: Boolean,
    val mark: (@Composable () -> Unit)?, val opens: (MenuRows.() -> Unit)?, val first: Boolean, private val flat: (MenuGroup.() -> Unit)? = null, val run: () -> Unit,
) {
    val key get() = tag.ifEmpty { words }
    /** What it is among TalkBack's actions. */
    val actions: List<MenuRow> get() = flat?.let { MenuGroup(null, beside = false).apply(it).rows } ?: listOf(this)
}
