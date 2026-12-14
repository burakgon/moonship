package com.bgnresearch.moonship.bridge

import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

enum class AgentProgram(val command: String, val label: String) {
    Claude("claude", "Claude Code"), Codex("codex", "Codex"), OpenCode("opencode", "OpenCode"), Pi("pi", "Pi");

    val hook get() = this == Claude || this == Codex
    internal fun accepts(id: String) = if (this == OpenCode) OPEN_CODE.matches(id) else UUID.matches(id)
    internal fun resume(id: String): List<String> {
        verify(accepts(id))
        val argument = when (this) {
            Claude -> "--resume"
            Codex -> "resume"
            OpenCode, Pi -> "--session"
        }
        return listOf(command, argument, id)
    }

    companion object {
        fun named(command: String) = entries.firstOrNull { it.command == command }
        private val OPEN_CODE = Regex("ses_[0-9a-f]{12}[a-zA-Z0-9]{14}")
        private val UUID = Regex("[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}")
    }
}

enum class SetupComponent { Skill, Hook }
enum class SetupState { Current, Outdated, Missing, Foreign, Unreadable, Unsupported }
enum class SetupAction { Setup, Remove }
enum class SetupChange(val flag: String, val modifies: Boolean = false) {
    Create("to create", true), Add("to add", true), Update("to update", true), Remove("to remove", true),
    Unchanged("unchanged"), Missing("not there"), Untouched("left alone"),
}

data class SetupStatus(val program: AgentProgram, val installed: Boolean, val skill: SetupState, val hook: SetupState)
data class SetupStep(val component: SetupComponent, val change: SetupChange, val path: String)

/** Invokes only the installed desktop tool with literal names. Paths and
 * other output are for review only and never re-enter the shell. */
class AgentSetup internal constructor(private val command: suspend (String) -> ByteArray) {
    constructor(ssh: SSH) : this({ ssh.run(it, limit = LIMIT) })

    suspend fun status(): List<SetupStatus> = decodeStatus(command(Desktop.SKILL))

    suspend fun preview(program: AgentProgram, action: SetupAction): Plan {
        val steps = decodePlan(command(configure(program, action, true)), program, action)
        return Plan(program, action, steps)
    }

    inner class Plan internal constructor(
        val program: AgentProgram, val action: SetupAction, val steps: List<SetupStep>,
    ) {
        private val consumed = AtomicBoolean(false)
        val modifies get() = steps.any { it.change.modifies }

        /** The original SSH instance is captured by the outer class. A
         * disconnected call cannot be replayed against a replacement login. */
        suspend fun apply(active: () -> Boolean, dispatched: () -> Unit = {}): String {
            verify(modifies && consumed.compareAndSet(false, true), Failure.Conflict)
            verify(active(), Failure.Offline)
            val reviewed = preview(program, action)
            currentCoroutineContext().ensureActive()
            verify(active(), Failure.Offline)
            verify(steps == reviewed.steps, Failure.Conflict)
            dispatched()
            val result = command(configure(program, action, false))
            return lines(result).filter { '\t' !in it }.joinToString("\n")
        }
    }

    internal companion object {
        const val LIMIT = 65_536
        private fun configure(program: AgentProgram, action: SetupAction, dry: Boolean): String =
            Desktop.command("skill ${action.name.lowercase()} --agent ${program.command}" + if (dry) " --dry-run" else "")

        private fun lines(output: ByteArray): List<String> {
            verify(output.size <= LIMIT, Failure.Overflow)
            val value = output.utf8Strict()
            verify(value.split('\t', '\n').all(Shell::safe))
            return value.split('\n').filter(String::isNotEmpty)
        }

        fun decodeStatus(output: ByteArray): List<SetupStatus> {
            val records = mutableMapOf<Pair<AgentProgram, SetupComponent>, SetupState>()
            val found = mutableMapOf<AgentProgram, Boolean>()
            for (line in lines(output)) {
                val row = line.split('\t')
                verify(row.size == 5 && row[1] in listOf("found", "not found"))
                val program = AgentProgram.entries.firstOrNull { it.command == row[0] } ?: throw LinkException(Failure.Incompatible)
                val part = SetupComponent.entries.firstOrNull { it.name.lowercase() == row[2] } ?: throw LinkException(Failure.Invalid)
                val state = SetupState.entries.firstOrNull { it.name.lowercase() == row[3] } ?: throw LinkException(Failure.Invalid)
                val installed = row[1] == "found"
                verify(found.getOrDefault(program, installed) == installed)
                verify(records.put(program to part, state) == null)
                found[program] = installed
            }
            return AgentProgram.entries.map { program ->
                val installed = found[program] ?: throw LinkException(Failure.Incompatible)
                val skill = records[program to SetupComponent.Skill] ?: throw LinkException(Failure.Incompatible)
                val hook = records[program to SetupComponent.Hook] ?: throw LinkException(Failure.Incompatible)
                verify(skill != SetupState.Unsupported && (hook != SetupState.Unsupported) == program.hook,
                    Failure.Incompatible)
                SetupStatus(program, installed, skill, hook)
            }
        }

        fun decodePlan(output: ByteArray, program: AgentProgram, action: SetupAction): List<SetupStep> {
            val steps = lines(output)
            verify(steps.lastOrNull() == "Nothing was changed: --dry-run tells what would be.", Failure.Incompatible)
            val expected = if (program.hook) SetupComponent.entries else listOf(SetupComponent.Skill)
            verify(steps.size == expected.size + 1)
            return expected.mapIndexed { index, component ->
                val row = steps[index].split('\t')
                verify(row.size == 4 && row[0] == program.command && row[1] == component.name.lowercase() && row[3].isNotBlank())
                val change = SetupChange.entries.firstOrNull { it.flag == row[2] } ?: throw LinkException(Failure.Invalid)
                verify(!change.modifies || (action == SetupAction.Remove) == (change == SetupChange.Remove))
                SetupStep(component, change, row[3])
            }
        }
    }
}

internal fun ByteArray.utf8Strict(): String = try {
    decodeToString(throwOnInvalidSequence = true)
} catch (_: java.nio.charset.CharacterCodingException) {
    throw LinkException(Failure.Invalid)
}
