package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.kit.AskDay
import com.bgnresearch.moonship.kit.AskRow
import com.bgnresearch.moonship.kit.AskTime
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.ChoiceRow
import com.bgnresearch.moonship.kit.Fact
import com.bgnresearch.moonship.kit.FieldRow
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageRow
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.WordsRow
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.tells
import java.time.DateTimeException
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle as DayStyle
import java.util.Locale

/** All a task is asked for: what it says, when it runs, where and with whom, and what becomes of a run where things go otherwise. */
@Composable
internal fun FormCards(fleet: Fleet, form: TaskForm) {
    First(fleet, form)
    SaysCard(form)
    WhenCard(form)
    PlaceCard(fleet, form)
    RunsCard(form)
}

/** What is to be known before the rest: why it did not go, that its computer is away or too old for it, and that what is in it was written before. */
@Composable
private fun First(fleet: Fleet, form: TaskForm) {
    val host = form.host
    val back = waysBack(fleet)
    val away = isAway(host)
    val trouble = when (val why = form.why) {
        is TaskWhy.Lacks -> when (why.what) {
            TaskLack.Name -> said("Give the task a name.")
            TaskLack.Words -> t(R.string.task_lacks_words)
            TaskLack.Shorter -> said("The words are at most 16 KB.")
            TaskLack.Conversation -> t(R.string.task_lacks_talk)
            TaskLack.Project -> t(R.string.task_lacks_project)
            TaskLack.Day -> t(R.string.task_lacks_day)
        }
        is TaskWhy.Said -> saidSentences(why.words)
        TaskWhy.Silent -> t(R.string.task_form_silent)
        // That is asked, and answered there.
        TaskWhy.Never, null -> null
    }
    if (trouble != null) Refused(trouble, form.missing)
    if (away) Box(Modifier.inPage().padding(top = 4.dp)) { ComputerNet(host, away = true, "task-form", back) {} }
    else if (host.schedule.older) FirstNote(t(R.string.task_update), ink.warning, "task-form-old")
    if (form.back) FirstNote(t(R.string.task_form_back), ink.muted, "task-form-back-note")
}

@Composable
private fun FirstNote(words: String, tint: Color, tag: String) =
    CardNote(words, Modifier.inPage().padding(horizontal = Measure.margin + Measure.inset).padding(top = 8.dp).testTag(tag), tint)

/** Why it did not go, brought into sight each time that is found. */
@Composable
private fun Refused(words: String, again: TaskLack?) {
    val sight = remember { BringIntoViewRequester() }
    LaunchedEffect(words, again) {
        withFrameNanos { }
        sight.bringIntoView()
    }
    SheetCard(apart = 8.dp) {
        row("why") {
            Row(Modifier.fillMaxWidth().bringIntoViewRequester(sight).tells(words, urgent = true).semantics(mergeDescendants = true) {}.testTag("task-form-refused")
                .padding(horizontal = Measure.inset, vertical = 12.dp), Arrangement.spacedBy(12.dp)) {
                AtFirstLine(Type.body) { StatusGlyph(Status.Failed, silent = true, size = 20.dp.grown()) }
                NameText(words, Modifier.weight(1f), style = Type.body)
            }
        }
    }
}

/** What the task is called, and what it says to its agent. */
@Composable
private fun SaysCard(form: TaskForm) {
    val draft = form.draft
    val free = !draft.going
    val name = remember { FocusRequester() }
    val words = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(form.missing) {
        val lacking = when (form.missing) {
            TaskLack.Name -> name
            TaskLack.Words, TaskLack.Shorter -> words
            else -> null
        }
        lacking?.requestFocus()
        // It can have the focus already, and only its keyboard was put away.
        if (lacking != null) keyboard?.show()
        form.missing = null
    }
    val files = draft.files
    SheetCard(apart = 8.dp, under = if (files == 0) null else ({ CardNote(pluralStringResource(R.plurals.task_files, files, files), Modifier.testTag("task-files")) })) {
        row("name") { WordsRow(draft.name, t(R.string.name), "task-name", free, focus = name) { words.requestFocus() } }
        row("words") { WordsRow(draft.words, t(R.string.task_form_words), "task-words", free, if (crowdedWhileWriting()) 3..4 else 3..8, breaks = true, focus = words) }
    }
}

/** How often it runs, with the parts that has, and when that is next as its computer reads it. */
@Composable
private fun WhenCard(form: TaskForm) {
    val draft = form.draft
    val host = form.host
    val chosen = draft.chosen
    val free = !draft.going
    val told = taskTold()
    val apart = told.apart(host.schedule.clockAt(minutes()), visibleText(host.profile.name))
    val kinds = TaskFields.KINDS.map { it to kindWords(it) }
    val locale = LocalConfiguration.current.locales[0]
    val day = try { LocalDate.parse(chosen.date) } catch (_: DateTimeException) { null }
    val date = day?.let { DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale).format(it) } ?: chosen.date
    SheetCard(under = if (apart == null) null else ({ CardNote(apart) })) {
        row("kind") {
            ChoiceRow(t(R.string.task_frequency), kindWords(chosen.kind), "task-kind", free) {
                for ((kind, words) in kinds) item(words, tag = "task-kind-$kind", chosen = kind == chosen.kind) { form.often(kind) }
            }
        }
        when (chosen.kind) {
            "once" -> row("date") { AskRow(t(R.string.task_date), date, "task-date", free) { form.asked = TaskForm.Asked.Day } }
            "every" -> row("every") { EveryRow(draft, free) }
            "weekly" -> row("days") { DaysRow(draft, free) }
            "monthly" -> row("day") {
                ChoiceRow(t(R.string.task_day_of_month), chosen.day.toString(), "task-day", free) {
                    for (n in 1..31) item(n.toString(), tag = "task-day-$n", chosen = n == chosen.day) { draft.choose { copy(day = n) } }
                }
            }
            "cron" -> row("cron") { FieldRow(t(R.string.task_cron_line), draft.cron, "0 9 * * 1-5", "task-cron", free, code = true) }
        }
        if (chosen.kind != "every" && chosen.kind != "cron") row("time") { AskRow(t(R.string.task_time), chosen.at, "task-time", free) { form.asked = TaskForm.Asked.Time } }
        row("next") { NextRuns(form, told) }
    }
    if (form.asked == TaskForm.Asked.Day) AskDay(day, { form.asked = null }, "task-date") { form.on(it.toString()) }
    if (form.asked == TaskForm.Asked.Time) {
        val at = try { LocalTime.parse(chosen.at) } catch (_: DateTimeException) { LocalTime.of(9, 0) }
        AskTime(t(R.string.task_time), at.hour, at.minute, { form.asked = null }, "task-time") { hour, minute -> form.at("%02d:%02d".format(Locale.ROOT, hour, minute)) }
    }
}

/** When it runs next; of a cron line the runs after that too, for they show whether it says what was meant. Until its computer has read a change, what it
 * said before stays, pale. */
@Composable
private fun NextRuns(form: TaskForm, told: TaskTold) {
    val draft = form.draft
    val book = form.host.schedule
    val preview = form.preview
    val dayless = draft.chosen.kind == "weekly" && draft.chosen.days == 0
    // The days it names are counted from when it was told.
    val times = remember(preview, told) {
        val clock = book.clockAt(System.currentTimeMillis())
        preview?.next.orEmpty().map { words -> words to runAt(words, clock.zone, clock.now)?.let { told.moment(it, clock, words) } }
    }
    val tag = Modifier.testTag("task-preview").alpha(if (preview == null || dayless || preview.line == draft.line) 1f else .4f)
    val next = t(R.string.task_label_next)
    when {
        dayless -> Line(t(R.string.task_lacks_day), ink.muted, tag)
        preview == null -> Fact(next, t(if (form.host.interactive) R.string.task_reading else R.string.offline), tag)
        preview.wrong != null -> Line(saidSentences(preview.wrong), ink.danger, tag)
        times.isEmpty() -> Line(t(R.string.task_runs_no_more), ink.warning, tag)
        else -> WordsAndEnd(Type.body, tag.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(horizontal = Measure.inset, vertical = 12.dp), gap = 16.dp, end = {
            Column(horizontalAlignment = Alignment.End) {
                for ((words, time) in times.take(if (draft.chosen.kind == "cron") 3 else 1)) NameText(time ?: said(words), color = ink.muted, style = Type.body)
            }
        }) { NameText(next, style = Type.body) }
    }
}

@Composable
private fun Line(words: String, tint: Color, modifier: Modifier = Modifier) =
    NameText(words, modifier.fillMaxWidth().padding(horizontal = Measure.inset, vertical = 12.dp), tint, Type.body)

/** So many minutes or hours: the number is typed, and which of the two it counts is chosen. */
@Composable
private fun EveryRow(draft: TaskDraft, free: Boolean) {
    val name = t(R.string.task_every)
    val hours = draft.chosen.hours
    val focus = remember { FocusRequester() }
    WordsAndEnd(Type.body, Modifier.fillMaxWidth().padding(horizontal = Measure.inset), gap = 12.dp, end = {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            val field = Modifier.width(64.dp.grown()).keepsFocus(draft.every, asks = false, focus).semantics { contentDescription = name }.testTag("task-every")
            BasicTextField(draft.every, field, readOnly = !free, inputTransformation = COUNT,
                textStyle = Type.body.copy(color = if (free) ink.text else ink.muted, textAlign = TextAlign.Center), cursorBrush = SolidColor(Brand.blue),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done), lineLimits = TextFieldLineLimits.SingleLine,
                decorator = { written ->
                    val ground = Modifier.padding(vertical = 6.dp).background(ink.group, CircleShape)
                    Box(ground.padding(horizontal = 10.dp, vertical = 6.dp), contentAlignment = Alignment.Center) { written() }
                })
            for ((unit, words) in listOf(false to t(R.string.task_unit_minutes), true to t(R.string.task_unit_hours))) {
                val press = remember { MutableInteractionSource() }
                Pill(words, unit == hours, free, press, 14.dp, Modifier.selectable(unit == hours, press, null, free, Role.RadioButton) { draft.choose { copy(hours = unit) } }
                    .testTag(if (unit) "task-every-hours" else "task-every-minutes"))
            }
        }
    }) { NameText(name, Modifier.clearAndSetSemantics {}, style = Type.body) }
}

/** Digits alone, and no more of them than the longest wait has. */
private val COUNT = InputTransformation { if (length > 5 || asCharSequence().any { it !in '0'..'9' }) revertAllChanges() }

/** The days of a week, Monday first, by this phone's names of them. */
@Composable
private fun DaysRow(draft: TaskDraft, free: Boolean) {
    val locale = LocalConfiguration.current.locales[0]
    val name = t(R.string.task_days_label)
    Even(4.dp, Modifier.padding(horizontal = Measure.inset).semantics {
        isTraversalGroup = true
        contentDescription = name
    }) {
        for (day in weekDays(0x7f)) {
            val on = draft.chosen.days and (1 shl day) != 0
            val of = DayOfWeek.of(if (day == 0) 7 else day)
            val whole = of.getDisplayName(DayStyle.FULL_STANDALONE, locale)
            val press = remember { MutableInteractionSource() }
            Pill(of.getDisplayName(DayStyle.SHORT_STANDALONE, locale), on, free, press, 2.dp, Modifier.toggleable(on, press, null, free, Role.Checkbox) {
                draft.choose { copy(days = days xor (1 shl day)) }
            }.semantics { contentDescription = whole }.testTag("task-day-$day"))
        }
    }
}

/** One of several that are all in sight. Less of it is seen than the finger has. */
@Composable
private fun Pill(words: String, on: Boolean, enabled: Boolean, press: MutableInteractionSource, around: Dp, modifier: Modifier) =
    Box(modifier.heightIn(min = Measure.target), contentAlignment = Alignment.Center, propagateMinConstraints = true) {
        Box(Modifier.padding(vertical = 6.dp).clip(CircleShape).background(if (on) ink.text else ink.group).indication(press, LocalIndication.current)
            .padding(horizontal = around), contentAlignment = Alignment.Center) {
            // As wide as its words are once it is chosen, so that nothing beside it moves then.
            Text(words, Modifier.alpha(0f).clearAndSetSemantics {}, style = Type.heading, softWrap = false)
            Text(words, color = (if (on) ink.sheet else ink.text).copy(alpha = if (enabled) 1f else .6f), style = if (on) Type.heading else Type.row, softWrap = false)
        }
    }

/** Beside each other in equal widths, in one line where they have room so, else in two or more that are as long as each other. */
@Composable
private fun Even(gap: Dp, modifier: Modifier, pieces: @Composable () -> Unit) = Layout(pieces, modifier.fillMaxWidth()) { all, space ->
    val apart = gap.roundToPx()
    val least = all.maxOf { it.maxIntrinsicWidth(Constraints.Infinity) }
    val across = generateSequence(all.size) { (it + 1) / 2 }.first { it == 1 || it * (least + apart) - apart <= space.maxWidth }
    val wide = (space.maxWidth - apart * (across - 1)) / across
    val lines = all.map { it.measure(Constraints(minWidth = wide, maxWidth = wide)) }.chunked(across)
    layout(space.maxWidth, lines.sumOf { line -> line.maxOf { it.height } }) {
        var y = 0
        for (line in lines) {
            line.forEachIndexed { at, piece -> piece.placeRelative(at * (wide + apart), y) }
            y += line.maxOf { it.height }
        }
    }
}

/** Where a run works and with whom: in a workspace of a project, new each time, with a profile and what that may do; or in one conversation, as that is by then. */
@Composable
private fun PlaceCard(fleet: Fleet, form: TaskForm) {
    val draft = form.draft
    val host = form.host
    val chosen = draft.chosen
    val free = !draft.going
    val computers = fleet.saved.filter { it.schedule.able || it === host }
    val projects = projectsOf(host)
    val project = projects.firstOrNull { it.root == chosen.project }
    val task = form.id?.let(host.schedule::task)
    // One that is not in Git has no branches, and no copy of its own to work in.
    val plain = if (project != null) !project.git else task != null && task.optBoolean("notInGit") && task.optJSONObject("place")?.text("folder", 4096) == chosen.project
    val workspace = t(if (plain) R.string.task_folder_itself else R.string.task_new_workspace)
    val talk = t(R.string.task_one_conversation)
    val mays = TaskFields.MAYS.map { it to t(mayWords(it).first) }
    val profile = host.agentProfiles?.firstOrNull { it.id == chosen.profile.ifEmpty { "claude" } }
    SheetCard(under = {
        if (chosen.talk) TalkNote(host, chosen) else {
            MayNote(chosen, profile)
            // Why its runs cannot start as they are to, in its computer's own words where that has told of just this.
            val asTold = chosen.may == draft.start.may && chosen.profile == draft.start.profile
            val barred = if (task != null && asTold) task.text("barred", 600) else profile?.let { taskBarred(it, chosen.may) }.orEmpty()
            if (barred.isNotEmpty()) CardNote(saidSentences(barred), Modifier.testTag("task-barred"), ink.warning)
            if (plain) CardNote(t(R.string.task_not_in_git), tint = ink.warning)
            ownSettings(profile?.ownHome.orEmpty(), profile?.ownProgram.orEmpty())?.let { CardNote(it, tint = ink.warning) }
        }
    }) {
        if (form.id == null && computers.size > 1) row("computer") {
            ChoiceRow(t(R.string.task_computer), visibleText(host.profile.name), "task-computer", free) {
                for (one in computers) item(visibleText(one.profile.name), tag = "task-computer-" + one.id, chosen = one === host) { form.move(one) }
            }
        }
        row("where") {
            ChoiceRow(t(R.string.task_label_where), if (chosen.talk) talk else workspace, "task-where", free) {
                item(workspace, tag = "task-where-new", chosen = !chosen.talk) { form.talks(false) }
                item(talk, tag = "task-where-talk", chosen = chosen.talk) { form.talks(true) }
            }
        }
        if (chosen.talk) {
            row("talk") { TalkRow(form, free) }
            return@SheetCard
        }
        row("project") {
            val name = if (chosen.project.isEmpty()) "" else visibleText(project?.project ?: chosen.project.trimEnd('/').substringAfterLast('/'))
            if (projects.isEmpty()) Fact(t(R.string.task_project), name.ifEmpty { t(if (host.projects.read) R.string.task_open_folder else R.string.task_reading) })
            else ChoiceRow(t(R.string.task_project), name.ifEmpty { t(R.string.task_choose_project) }, "task-project", free) {
                for (one in projects) item(visibleText(one.project), tag = "task-project-" + one.root, chosen = one === project) { draft.choose { copy(project = one.root) } }
            }
        }
        if (!plain) row("branch") { FieldRow(t(R.string.task_branch), draft.branch, t(R.string.task_branch_usual), "task-branch", free) }
        row("agent") {
            PageRow(t(R.string.task_label_agent), profileWords(host, chosen.profile, chosen.model, chosen.effort), "task-agent", free && host.agentProfiles != null) {
                form.inside = TaskForm.Inside.Agent
            }
        }
        row("may") {
            ChoiceRow(t(R.string.task_permission), t(mayWords(chosen.may).first), "task-may", free) {
                for ((may, words) in mays) item(words, tag = "task-may-$may", chosen = may == chosen.may) { draft.choose { copy(may = may) } }
            }
        }
    }
}

/** What the agent may do in its workspace while nobody looks. */
@Composable
private fun MayNote(chosen: TaskFields, profile: AgentProfile?) {
    val codex = (profile?.agent ?: chosen.profile.substringBefore('@')) == AgentProgram.Codex.command
    val about = CODEX_ACCESS[chosen.may]?.takeIf { codex }?.let { said(it) } ?: t(mayWords(chosen.may).second)
    CardNote(about, Modifier.testTag("task-may-about"), if (chosen.may == "full") ink.warning else ink.muted)
}

/** Codex's own lines for its access, as its chat says them (`chat/drive/codex/joined.rs`). */
private val CODEX_ACCESS = mapOf(
    "ask" to "Reads and runs commands where they can change nothing; asks you before an edit, and when Codex wants a command to go further",
    "edits" to "Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network",
    "auto" to "Works in the workspace and the temporary folders; Codex’s reviewer allows or refuses the rest, without asking you",
    "full" to "Edits any file, runs anything and uses the network without asking",
)

/** What the chosen conversation runs with now: its mode, its model and its effort are its own when the time comes. */
@Composable
private fun TalkNote(host: Computer, chosen: TaskFields) {
    if (chosen.conversation.isEmpty()) return CardNote(t(R.string.task_talk_adds))
    val (words, tint) = nowLine(host.schedule.conversations["${chosen.agent} ${chosen.conversation}"])
    CardNote(words, Modifier.testTag("task-runs-with"), if (tint == ink.warning) tint else ink.muted)
}

/** The conversations a task can add messages to, the last used first. */
private fun talksOf(host: Computer): List<Conversation> = host.conversations.rows.orEmpty().filter { it.chat }.take(40)

/** The conversation that goes on, by its title and its agent. */
@Composable
private fun TalkRow(form: TaskForm, free: Boolean) {
    val chosen = form.draft.chosen
    val host = form.host
    val name = t(R.string.task_conversation)
    val some = talksOf(host).isNotEmpty()
    val agent = AgentProgram.entries.firstOrNull { it.chatName == chosen.agent }?.label.orEmpty()
    val value = when {
        chosen.conversation.isNotEmpty() -> listOf(visibleText(chosen.title).ifEmpty { t(R.string.task_untitled) }, agent).filter { it.isNotEmpty() }.joinToString(" · ")
        some -> t(R.string.task_choose_conversation)
        !host.interactive -> t(R.string.offline)
        host.conversations.rows == null -> t(R.string.task_reading)
        else -> t(R.string.task_no_conversations)
    }
    if (some) PageRow(name, value, "task-conversation", free) { form.inside = TaskForm.Inside.Talk } else Fact(name, value, Modifier.testTag("task-conversation"))
}

/** How long a run may work, what becomes of one whose time comes while the last still goes, what is to be so before it goes, and whether one that was slept
 * over is made up for. */
@Composable
private fun RunsCard(form: TaskForm) {
    val draft = form.draft
    val chosen = draft.chosen
    val free = !draft.going
    val told = taskTold()
    SheetCard(R.string.task_while, under = { CardNote(t(R.string.task_check_says)) }) {
        row("limit") {
            ChoiceRow(t(R.string.task_limit), told.limit(chosen.limit.toLong()), "task-limit", free) {
                for (one in (TaskFields.LIMITS + chosen.limit).distinct().sorted())
                    item(told.limit(one.toLong()), tag = "task-limit-$one", chosen = one == chosen.limit) { draft.choose { copy(limit = one) } }
            }
        }
        row("overlap") {
            ChoiceRow(t(R.string.task_if_still), told.overlap(chosen.overlap), "task-overlap", free) {
                for (one in TaskFields.OVERLAPS) item(told.overlap(one), tag = "task-overlap-$one", chosen = one == chosen.overlap) { draft.choose { copy(overlap = one) } }
            }
        }
        row("check") { FieldRow(t(R.string.task_label_check), draft.check, t(R.string.task_check_none), "task-check", free, code = true) }
        row("sleep") { SwitchRow(t(R.string.task_after_sleep), chosen.catchUp, tag = "task-catch-up", enabled = free) { draft.choose { copy(catchUp = it) } } }
    }
}

/** Who works: the profiles of the computer that can be a chat there, each with what its plan has left; and what the chosen one starts with. */
@Composable
internal fun AgentCards(form: TaskForm) {
    val host = form.host
    val draft = form.draft
    val chosen = draft.chosen
    val say = appWords()
    LaunchedEffect(host, host.connectionId, host.interactive) { if (host.interactive) host.readPlans() }
    SheetCard(apart = 8.dp) {
        for (one in form.profiles) row(one.id, Measure.inset + 38.dp) {
            Box(Modifier.padding(horizontal = Measure.inset)) { PickerRow(host, one, one.id == chosen.profile, say) { form.works(one) } }
        }
    }
    val profile = form.profiles.firstOrNull { it.id == chosen.profile } ?: return
    val choices = ProfileChoices(profile, host.modelLists[profile.agent], t(R.string.new_tab_default))
    val now = ModelPick(chosen.model, chosen.effort)
    val efforts = choices.effortItems(now)
    val arguments = profile.arguments.trim()
    if (!choices.showsModel && arguments.isEmpty()) return
    fun start(next: ModelPick) = draft.choose { copy(model = next.id, effort = next.effort) }
    SheetCard(R.string.starts_with, under = if (arguments.isEmpty()) null else ({ CardNote(t(R.string.arguments_note)) })) {
        if (choices.showsModel) row("model") {
            ChoiceRow(t(R.string.new_tab_model), choices.modelValue(now), "task-model") {
                for (one in choices.modelItems(now)) item(one.title, tag = "task-model-" + one.id.ifEmpty { "default" }, chosen = one.id == now.id) {
                    start(choices.choosing(one.id, now))
                }
            }
        }
        if (choices.showsModel && efforts.isNotEmpty()) row("effort") {
            ChoiceRow(t(R.string.new_tab_effort), choices.effortValue(now), "task-effort") {
                for (one in efforts) item(one.title, tag = "task-effort-" + one.id.ifEmpty { "default" }, chosen = one.id == now.effort) { start(now.copy(effort = one.id)) }
            }
        }
        if (arguments.isNotEmpty()) row("arguments") { Fact(t(R.string.new_tab_arguments), visibleText(arguments)) }
    }
}

/** The conversations to choose from, each with whose it is, where it works and how long ago it was used. A press takes one, and the form is there again. */
@Composable
internal fun TalkCard(form: TaskForm) {
    val host = form.host
    val chosen = form.draft.chosen
    val talks = talksOf(host)
    val now = minutes()
    if (talks.isEmpty()) return FirstNote(t(when {
        !host.interactive -> R.string.offline
        host.conversations.rows == null -> R.string.task_reading
        else -> R.string.task_no_conversations
    }), ink.muted, "task-talks-none")
    val names = host.projects.listing.workspaces.associate { it.folder to it.project }
    SheetCard(apart = 8.dp) {
        for (talk in talks) row(talk.agent + "/" + talk.id) {
            val on = talk.agent == chosen.agent && talk.id == chosen.conversation
            val (unit, count) = ago(now, talk.used)
            val about = listOf(talk.program.label, visibleText(names[talk.folder] ?: talk.folder.trimEnd('/').substringAfterLast('/')), t(unit.words, count))
            Row(Modifier.fillMaxWidth().clickable(role = Role.Button) {
                form.goOn(talk)
                form.inside = null
            }.semantics { selected = on }.testTag("task-talk-" + talk.id).padding(horizontal = Measure.inset, vertical = 10.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    NameText(visibleText(talk.title).ifEmpty { t(R.string.task_untitled) }, style = Type.body, maxLines = 2)
                    NameText(about.filter { it.isNotEmpty() }.joinToString(" · "), color = ink.muted, style = Type.second)
                }
                if (on) Glyph(G.Check, tint = Brand.word, size = 20.dp.grown())
            }
        }
    }
}

@Composable
private fun kindWords(kind: String) = t(when (kind) {
    "once" -> R.string.task_kind_once
    "every" -> R.string.task_often_every
    "weekdays" -> R.string.task_kind_weekdays
    "weekly" -> R.string.task_often_weekly
    "monthly" -> R.string.task_kind_monthly
    "cron" -> R.string.task_often_cron
    else -> R.string.task_kind_daily
})
