package com.bgnresearch.moonship

import androidx.compose.runtime.mutableStateListOf

/** What the stack it lies in has to know of a page. */
internal interface StackPage {
    /** It lies over the page it was opened from, which stays in sight: a sheet. */
    val lies: Boolean get() = false
    /** The one thing it shows, as a value that is equal for the same thing: this task of this computer. Opened again it is the same page.
     * An id alone does not name a thing of a computer: with the computer itself in it, one that took its place is another. */
    val subject: Any? get() = null
    /** Something was typed in it and not sent. With a [subject] it is then kept aside when it is left, whichever way, and is there
     * again with its words once the same thing is opened. */
    val unsent: Boolean get() = false
    /** It was kept aside and is open again: what it shows besides those words may be old by now. */
    fun comesBack() {}
}

/** The pages open in each place: a stack for each, so that a place still shows what was left there. Agents and Inbox both show the
 * work that is open, so they have one between them.
 *
 * Every page has a key of its own, under which what its screen remembers (how far it is scrolled) is kept while another page lies
 * over it. A key is never used twice, also not by the app once it runs anew: [next] goes on from the clock. */
internal class PlaceStacks<P : StackPage>(private var next: Long = System.currentTimeMillis(), private val closed: (P) -> Unit) {
    class Entry<out P>(val page: P, val key: Long)

    private val stacks = HomeTab.entries.map { it.stack }.distinct().associateWith { mutableStateListOf<Entry<P>>() }
    private val aside = ArrayDeque<Entry<P>>()
    private fun of(place: HomeTab) = stacks.getValue(place.stack)

    fun pages(place: HomeTab): List<P> = of(place).map { it.page }
    /** Every page there is, also those kept aside. */
    val all: List<P> get() = stacks.values.flatMap { stack -> stack.map { it.page } } + aside.map { it.page }
    /** The one in front: a page, or a sheet that lies over it. */
    fun front(place: HomeTab): Entry<P>? = of(place).lastOrNull()
    /** The page in front under whatever sheet lies over it. */
    fun page(place: HomeTab): Entry<P>? = of(place).lastOrNull { !it.page.lies }
    /** Whether a page lies under the one in front. */
    fun deep(place: HomeTab): Boolean = of(place).count { !it.page.lies } > 1
    /** The keys of all that is open or kept aside. */
    val keys: Set<Long> get() = stacks.values.flatMapTo(HashSet()) { stack -> stack.map { it.key } } + aside.map { it.key }

    /** Lays [page] over what is open in [place]. One of the same thing that was left with words in it comes back in its stead. */
    fun open(place: HomeTab, page: P): P = entry(page).also(of(place)::add).page

    /** The same for a page that stands outside the stacks, in the column at the end of the work; [putAside] is its way out. */
    fun take(page: P): P = entry(page).page

    private fun entry(page: P): Entry<P> {
        val back = page.subject?.let { subject -> aside.firstOrNull { it.page.subject == subject } } ?: return Entry(page, ++next)
        aside.remove(back)
        if (back.page !== page) closed(page)
        back.page.comesBack()
        return back
    }

    fun putAside(page: P) = left(Entry(page, ++next))

    /** Opens [page] from a row of the place's own list: in the stead of what was open there. Where the row's page is open already it
     * comes to the front as it is. */
    fun openRow(place: HomeTab, page: P): P {
        val stack = of(place)
        val same = page.subject?.let { subject -> stack.lastOrNull { it.page.subject == subject } }
        val rest = stack.filter { it !== same }
        if (rest.isNotEmpty()) stack.removeAll(rest)
        rest.asReversed().forEach(::left)
        if (same == null) return open(place, page)
        if (same.page !== page) closed(page)
        return same.page
    }

    /** The one in front goes; false where nothing is open. */
    fun back(place: HomeTab): Boolean {
        val stack = of(place)
        if (stack.isEmpty()) return false
        left(stack.removeAt(stack.lastIndex))
        return true
    }

    /** [page] has done its work and goes, wherever it is; true where it was in front of [place]. */
    fun close(place: HomeTab, page: P): Boolean {
        val front = front(place)?.page === page
        for (stack in stacks.values) stack.firstOrNull { it.page === page }?.let { stack.remove(it); closed(page) }
        aside.firstOrNull { it.page === page }?.let { aside.remove(it); closed(page) }
        return front
    }

    /** All of a place's pages go. */
    fun leave(place: HomeTab) {
        val stack = of(place)
        val all = stack.toList()
        stack.clear()
        all.asReversed().forEach(::left)
    }

    /** What is about something that is no more goes from every place, with what was typed for it. */
    fun drop(gone: (P) -> Boolean) {
        for (stack in stacks.values) stack.filter { gone(it.page) }.asReversed().forEach { stack.remove(it); closed(it.page) }
        aside.filter { gone(it.page) }.forEach { aside.remove(it); closed(it.page) }
    }

    private fun left(entry: Entry<P>) {
        val subject = entry.page.subject
        if (subject == null || !entry.page.unsent) return closed(entry.page)
        aside.filter { it.page.subject == subject }.forEach { aside.remove(it); closed(it.page) }
        aside.addLast(entry)
        while (aside.size > ASIDE) closed(aside.removeFirst().page)
    }

    private companion object {
        /** So many pages left with words in them are kept; the oldest goes first. */
        const val ASIDE = 16
    }
}
