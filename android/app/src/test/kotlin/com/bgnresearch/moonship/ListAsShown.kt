package com.bgnresearch.moonship

/** The rows that the list has of these [stocks] at [now] as the app starts, with every drawer opened by hand but those of the projects whose folders are in [shut]. [open] are the lines
 * at the foot of a project that were pressed, by their rows. */
internal fun listOf(vararg stocks: Stock, now: Long = 1_000_000, choice: ListChoice = ListChoice(), shut: Set<String> = emptySet(), startOfDay: Long = 0, open: Set<String> = emptySet()): List<Row> {
    val blocks = stocks.flatMap { it.blocks() }
    val order = Order()
    val told = told(blocks, now, choice.hideEmpty)
    order.take(now, told)
    order.touch(now)
    for (block in blocks) if (block.root in shut) order.shut(block.key) else {
        order.open(block.key, now)
        order.more(block.key)
    }
    return listRows(blocks, order.take(now, told), now, choice, several = stocks.size > 1, startOfDay) { it in open }
}

/** Each row in short: a project by its name, what is in it by what it is and its own. */
internal fun List<Row>.words() = map { row ->
    when (row) {
        is ProjectRow -> "project " + row.block.name
        is ComingRow -> "coming " + row.coming.title
        is TaskRow -> "task " + row.entry.name
        is AgentRow -> "${row.depth} agent ${row.agent.name}"
        is HelperRow -> "${row.depth} helper ${row.helper.name}"
        is FolderRow -> "folder " + row.entry.workspace.name
        is StartRow -> "start " + row.start.name
        is OlderRow -> "older ${row.count}"
        is AwayRow -> "${row.kind} ${row.count}"
        is ShellRow -> "shell " + row.name
    }
}
