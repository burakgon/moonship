package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Neighbour
import com.bgnresearch.moonship.bridge.NetworkAnswer
import com.bgnresearch.moonship.bridge.PhoneWish
import com.bgnresearch.moonship.bridge.oneLine
import java.util.UUID

/** How long what was written for a computer waits for it once it is not on this phone any more, in milliseconds. */
internal const val RESTS = 30L * 86_400_000

/** The computers of this phone after one of them said which of its own are on it, with those that came by that and those that went. */
internal class Changed(val computers: List<Profile>, val came: List<Profile> = emptyList(), val went: List<Profile> = emptyList())

/** Whether nothing leads to this computer but what goes through the one with the id [by]. */
internal fun Profile.only(by: String) = !own && through.all { it.by == by }

/** The name of a computer as it can be kept here. */
internal fun labelled(title: String): String? {
    var name = oneLine(title)
    while (name.toByteArray().size > 128) name = name.dropLast(if (name.last().isLowSurrogate()) 2 else 1)
    return name.trimEnd().ifEmpty { null }
}

/** Puts in order what the computer with the id [by] answered.
 *
 * A computer is known by its installation, whatever it is called there and whichever way it was reached before. The same one stands here once, and what is kept of it
 * stays its own. One that has an address of its own here keeps it. What the answer does not have, or has as not on this phone, loses the way through the computer that
 * answered, and with its last way it leaves. One that was never reached there comes as soon as it was: until then nobody could say whether it is the right one that
 * answers. */
internal fun List<Profile>.settled(by: String, answer: NetworkAnswer, now: Long, fresh: () -> String = { UUID.randomUUID().toString() }): Changed {
    val asked = firstOrNull { it.id == by && it.rested == null } ?: return Changed(this)
    // It no longer knows this phone. What the phone had through it stays until a person has decided about that.
    val known = answer.known ?: return Changed(this)
    // What was taken off this phone while that computer was away is gone, though it has yet to hear so.
    val rows = known.computers.filter { it.yours && it.installation != null && it.installation != asked.installation && it.name !in asked.told.leaves }
        .distinctBy { it.installation }
    val after = toMutableList()
    val met = HashSet<String>()
    for (row in rows) {
        val via = Via(by, row.name, labelled(row.title) ?: row.name)
        val before = after.filter { it.id !in met && it.isBridge && it.installation == row.installation }.minByOrNull { if (it.rested != null) 2 else if (it.own) 0 else 1 }
        val next = before?.reached(via, row) ?: Profile(via.title, Profile.NOWHERE, fresh(), installation = row.installation, through = listOf(via), kind = row.kind)
        met += next.id
        if (before == null) after += next else after[after.indexOf(before)] = next
    }
    for ((at, one) in after.withIndex()) {
        if (one.id in met || one.rested != null || one.through.none { it.by == by }) continue
        val ways = one.through.filterNot { it.by == by }
        // Its last way stays with it: by what it was called there its name can follow should it come back.
        after[at] = if (one.own || ways.isNotEmpty()) one.copy(through = ways) else one.copy(rested = now)
    }
    val before = here()
    val then = after.here()
    return Changed(after, then.filter { one -> before.none { it.id == one.id } }, before.filter { one -> then.none { it.id == one.id } })
}

/** Those that are on this phone. */
internal fun List<Profile>.here() = filter { it.rested == null }

/** With this way to it, in the place of any other through the same computer. */
private fun Profile.reached(via: Via, row: Neighbour): Profile {
    // It is called here as it is there, until a person called it something else on this phone.
    val follows = !own && through.any { it.title == name }
    val ways = if (rested != null) emptyList() else through
    val at = ways.indexOfFirst { it.by == via.by }
    val next = ways.toMutableList()
    if (at < 0) next += via else next[at] = via
    return copy(name = if (follows) via.title else name, kind = if (own) kind ?: row.kind else row.kind, through = next, rested = null)
}

/** What a computer that was connected by itself is kept as. Where it is on this phone already through another one, or was not long ago, it is that one, with all that
 * is written for it, and has an address of its own from now on. */
internal fun List<Profile>.joined(value: Profile): Profile {
    if (value.installation == null || !value.own || !value.isBridge || any { it.id == value.id }) return value
    val before = filter { it.installation == value.installation && it.isBridge && !it.own }.minByOrNull { if (it.rested == null) 0 else 1 } ?: return value
    val same = before.keeper == value.keeper
    return value.copy(id = before.id, kept = before.account, name = before.name,
        through = if (before.rested == null) before.through else emptyList(), kind = before.kind, told = before.told,
        receipts = if (same) before.receipts else emptyMap(), selected = if (same) before.selected else null)
}

/** Without the computer [id], which a person removed, and without those that nothing else leads to. Whichever computer led to it is told, as soon as it is here, that
 * it is not on this phone any more. */
internal fun List<Profile>.without(id: String): List<Profile> {
    val gone = firstOrNull { it.id == id } ?: return this
    return filterNot { it.id == id || it.only(id) }.map { one ->
        val names = if (gone.rested == null) gone.through.filter { it.by == one.id }.map { it.name } else emptyList()
        val ways = one.through.filterNot { it.by == id }
        if (names.isEmpty() && ways.size == one.through.size) one else one.copy(through = ways, told = one.told.copy(leaves = one.told.leaves + names))
    }
}

/** What the computer with the id [by] has and this phone has not, by its last answer: that is what is offered. One that it never reached is not. */
internal fun List<Profile>.missing(by: String, answer: NetworkAnswer?): List<Neighbour> {
    val asked = firstOrNull { it.id == by } ?: return emptyList()
    return answer?.known?.computers.orEmpty().filter { row ->
        row.installation != null && row.installation != asked.installation && (!row.yours || row.name in asked.told.leaves) &&
            none { it.rested == null && it.isBridge && it.installation == row.installation }
    }
}

/** What a computer has yet to be told whenever it is asked: that a person added it here, the name they gave this phone, [given] or else [own], and the computers that
 * they took off it. */
internal fun PhoneThere.wishes(given: String?, own: String): List<PhoneWish> = listOfNotNull(
    PhoneWish.Join.takeIf { joins },
    (given ?: own).takeIf { if (given != null) given != name else name != null && name != own }?.let(PhoneWish::Name),
    leaves.takeIf { it.isNotEmpty() }?.let { PhoneWish.Leave(it.sorted()) },
)

/** After the computer answered to these [wishes]. */
internal fun PhoneThere.heard(answer: NetworkAnswer, wishes: List<PhoneWish>): PhoneThere {
    val told = wishes.filterIsInstance<PhoneWish.Name>().lastOrNull()?.name ?: name
    // Where it has forgotten the phone nothing of that was done.
    val known = answer.known ?: return this
    val left = wishes.filterIsInstance<PhoneWish.Leave>().flatMap { it.computers }.filterTo(HashSet()) { name -> known.computers.none { it.name == name && it.yours } }
    return copy(name = told, known = known.name, leaves = leaves - left, joins = joins && PhoneWish.Join !in wishes)
}

/** The name that a person gave this phone on the computer that answers, which it has everywhere from now on. None where that is what the computer was told, maybe with
 * the number that tells two phones of one name apart, or what it said before. */
internal fun PhoneThere.renamed(answer: NetworkAnswer, phone: String, wishes: List<PhoneWish>): String? {
    val theirs = answer.known?.name ?: return null
    // What it was told just now it says in return.
    if (theirs == known || wishes.any { it is PhoneWish.Name }) return null
    val number = theirs.removePrefix("$phone ")
    return theirs.takeUnless { it == phone || number != theirs && number.isNotEmpty() && number.all(Char::isDigit) }
}
