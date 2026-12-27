package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Coming

/** Goes where a press in the list leads ([Leads]), on [host]. A page of one that is away opens as well, and it is reached meanwhile. */
internal fun Fleet.follow(host: Computer, leads: Leads) = when (leads) {
    is Leads.Tab -> show(host, leads.terminal)
    is Leads.Work -> open(leads.start)
    is Leads.Page -> if (leads.folder) openFolder(host, leads.of) else openProject(host, leads.of)
    Leads.Alone -> beginAlone(host)
    is Leads.Way -> openWay(host, leads.coming)
}

/** New work asked for by that name in a project or, where nothing is one, without it: the keyboard is there at once. */
internal fun Fleet.beginIn(host: Computer, block: Block) = when (val at = block.begins) {
    is Leads.Page -> openProject(host, at.of, asked = true)
    null -> Unit
    else -> follow(host, at)
}

/** New work without a project on [host]. */
internal fun Fleet.beginAlone(host: Computer) = newWork(host)

/** The page of [coming], which is on its way to [host] or did not come. */
internal fun Fleet.openWay(host: Computer, coming: Coming) = newWork(host)

/** What there is to begin with on a computer that has nothing yet. */
internal fun Fleet.beginFirst(host: Computer) = open(AddProject(host))
