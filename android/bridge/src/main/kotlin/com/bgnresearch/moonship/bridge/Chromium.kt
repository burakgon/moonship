package com.bgnresearch.moonship.bridge

import java.net.URI
import org.json.JSONArray
import org.json.JSONObject

/** Page identity includes the full navigation and its owning terminal.
 * Only a display hostname is public. Do not log URLs or node contents. */
class ChromiumPage private constructor(
    val id: Long, val terminal: Long, val title: String, private val url: String,
    val visible: Boolean, val selected: Boolean, val recording: Boolean, val feedback: Boolean,
) {
    val site: String = try { URI(url).host.orEmpty() } catch (_: Exception) { "" }
    fun matches(other: ChromiumPage) = id == other.id && terminal == other.terminal && url == other.url

    companion object {
        internal fun decode(bytes: ByteArray): List<ChromiumPage> = validated {
            val rows = JSONArray(bytes.utf8Strict())
            verify(rows.length() <= 4096, Failure.Overflow)
            val seen = HashSet<Long>()
            List(rows.length()) { index ->
                val row = rows.getJSONObject(index)
                val page = row.number("page")
                val terminal = row.number("terminal")
                verify(page in 1..0xffffffffL && terminal in 1..0xffffffffL && seen.add(page))
                fun flag(key: String) = when (row.get(key)) {
                    1, 1L, true -> true
                    0, 0L, false -> false
                    else -> throw LinkException(Failure.Invalid)
                }
                ChromiumPage(page, terminal, row.text("title"), row.text("url").also {
                    verify(it.none(Char::isISOControl) && it.toByteArray().decodeToString() == it)
                }, flag("visible"), flag("selected"), flag("recording"), flag("feedback"))
            }
        }
    }
}

enum class NodeState { On, Off, Mixed }
enum class NodeField(internal val command: String) { Text("fill"), Option("select") }

@ConsistentCopyVisibility
data class ChromiumNode internal constructor(
    val id: String, val role: String, val name: String,
    val disabled: NodeState?, val checked: NodeState?, val selected: NodeState?,
    val expanded: NodeState?, val pressed: NodeState?, val readonly: NodeState?,
) {
    private val enabled = (disabled == null || disabled == NodeState.Off) &&
        id.removePrefix("@").toIntOrNull()?.let { it > 0 && id == "@$it" } == true
    val actionable = enabled && role in actionableRoles
    val field: NodeField? = when {
        !enabled || readonly != null && readonly != NodeState.Off || name.isBlank() -> null
        role == "textbox" || role == "searchbox" -> NodeField.Text
        role == "combobox" -> NodeField.Option
        else -> null
    }

    fun accepts(value: String): Boolean {
        if (field == null || value.isEmpty() && field != NodeField.Text ||
            value.any { it.isISOControl() || it == '\u2028' || it == '\u2029' }
        ) return false
        val bytes = value.toByteArray()
        return bytes.size <= MAX_BYTES && bytes.decodeToString() == value
    }

    override fun toString() = "ChromiumNode(id=$id)"

    companion object {
        const val MAX_BYTES = 2048
        private val actionableRoles = setOf("button", "link", "checkbox", "menuitem", "radio", "tab", "switch")

        private fun JSONObject.state(field: String): NodeState? = when (opt(field)) {
            null, JSONObject.NULL -> null
            1, 1L, true, "true" -> NodeState.On
            0, 0L, false, "false" -> NodeState.Off
            "mixed" -> NodeState.Mixed
            else -> throw LinkException(Failure.Invalid)
        }

        internal fun decode(bytes: ByteArray): List<ChromiumNode> = validated {
            val rows = JSONArray(bytes.utf8Strict())
            verify(rows.length() <= 20_000, Failure.Overflow)
            val seen = HashSet<String>()
            List(rows.length()) { index ->
                val row = rows.getJSONObject(index)
                val node = ChromiumNode(row.text("id"), row.text("role"), row.text("name"),
                    row.state("disabled"), row.state("checked"), row.state("selected"), row.state("expanded"),
                    row.state("pressed"), row.state("readonly"))
                if (node.actionable || node.field != null) verify(seen.add(node.id))
                node
            }
        }
    }
}

enum class ChromiumReport(internal val command: String) {
    Text("text"), Picked("picked"), Console("console"), Network("network"), Feedback("feedback")
}

sealed interface ChromiumAction {
    enum class Page : ChromiumAction {
        Show, Reload, Back, Forward, Stop, DevTools, Up, Down, Phone, Tablet, Reset, Record
    }

    class Click(val node: ChromiumNode, val hover: Boolean = false) : ChromiumAction
    class Edit(val node: ChromiumNode, val value: String) : ChromiumAction
}

internal fun ChromiumAction.node() = when (this) {
    is ChromiumAction.Click -> node
    is ChromiumAction.Edit -> node
    is ChromiumAction.Page -> null
}

internal fun ChromiumAction.arguments(): List<String> = when (this) {
    is ChromiumAction.Click -> {
        verify(node.actionable)
        listOf(if (hover) "hover" else "click", node.id)
    }
    is ChromiumAction.Edit -> {
        val field = node.field ?: throw LinkException(Failure.Invalid)
        verify(node.accepts(value))
        listOf(field.command, node.id, value)
    }
    is ChromiumAction.Page -> when (this) {
        ChromiumAction.Page.Show -> listOf("show")
        ChromiumAction.Page.Reload -> listOf("reload")
        ChromiumAction.Page.Back -> listOf("back")
        ChromiumAction.Page.Forward -> listOf("forward")
        ChromiumAction.Page.Stop -> listOf("stop")
        ChromiumAction.Page.DevTools -> listOf("devtools")
        ChromiumAction.Page.Up -> listOf("scroll", "0", "-480")
        ChromiumAction.Page.Down -> listOf("scroll", "0", "480")
        ChromiumAction.Page.Phone -> listOf("viewport", "390", "844")
        ChromiumAction.Page.Tablet -> listOf("viewport", "820", "1180")
        ChromiumAction.Page.Reset -> listOf("viewport", "reset")
        ChromiumAction.Page.Record -> listOf("record", "start")
    }
}
