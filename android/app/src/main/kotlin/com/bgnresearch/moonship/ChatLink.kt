package com.bgnresearch.moonship

/** The file a link in an answer leads to, and the line it names: by its path
 * or its address, `file:///w/render.rs#L42`. None for what is no file, as a
 * page. The rule is the window's, `linked` in app/talk/view.rs. */
internal data class ChatLink(val path: String, val line: Int?) {
    /** Its place in a project, when it is in it. [folder]: where the conversation is. */
    fun inside(root: String, folder: String): String? {
        val home = path.startsWith(HOME)
        val whole = if (home) path else straight(if (path.startsWith('/')) path else folder.trimEnd('/') + "/" + path)
        val start = (if (home) abbreviate(root) else root).trimEnd('/') + "/"
        return whole.removePrefix(start).takeIf { whole.startsWith(start) && it.isNotEmpty() }
    }

    /** All of its way: one from the chat's [folder] as it is there. */
    fun whole(folder: String) = if (path.startsWith(HOME) || path.startsWith('/')) path else straight(folder.trimEnd('/') + "/" + path)

    companion object {
        private const val HOME = "~/"
        private val OUT = Regex("^(\\.\\./)+")

        fun of(target: String): ChatLink? {
            val mark = target.lastIndexOf("#L")
            val place = if (mark < 0) target else target.take(mark)
            val line = if (mark < 0) null else target.drop(mark + 2).takeWhile { it in '0'..'9' }.toIntOrNull()
            val address = place.startsWith("file:///")
            val whole = address || place.startsWith(HOME) || (place.startsWith('/') && !place.startsWith("//"))
            val (path, said) = numbered(if (address) plain(place.removePrefix("file://")) else place)
            if (if (whole) ".." in path.split('/') else !reads(path)) return null
            return ChatLink(if (whole) path else path.removePrefix("./"), (line ?: said)?.coerceAtLeast(1))
        }

        /** `render.rs:42` and `render.rs:42:7` name a line. */
        private fun numbered(text: String): Pair<String, Int?> {
            fun one(text: String): Pair<String, Int>? {
                val number = text.substringAfterLast(':', "")
                if (number.isEmpty() || !number.all { it in '0'..'9' }) return null
                return number.toIntOrNull()?.let { text.substringBeforeLast(':') to it }
            }
            val (rest, column) = one(text) ?: return text to null
            return one(rest) ?: (rest to column)
        }

        /** A whole path without the ".." in it, by its letters: a file of another repository is named from the folder the agent works in. */
        private fun straight(path: String): String = path.split('/').fold(emptyList<String>()) { way, part ->
            when (part) {
                "", "." -> way
                ".." -> way.dropLast(1)
                else -> way + part
            }
        }.joinToString("/", "/")

        /** A path from the chat's folder: a name with an ending, and nothing a page or a part of one would have. One of another repository of the
         * project leads out of that folder first, `../server/render.rs`. */
        private fun reads(path: String): Boolean =
            !path.startsWith('/') && ".." !in path.replace(OUT, "") && ends(path) && path.all { it.isLetterOrDigit() || it in "/._-+@" }

        /** Whether the last name of a path has an ending, as most files' have and few folders'. */
        fun ends(path: String): Boolean {
            val name = path.substringAfterLast('/')
            val ending = name.substringAfterLast('.', "")
            return name.length > ending.length + 1 && ending.length in 1..8 && ending.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }
        }

        /** The path an address means, as in `/a%20b`. A `+` is itself. */
        private fun plain(address: String): String {
            val bytes = java.io.ByteArrayOutputStream()
            val from = address.encodeToByteArray()
            var at = 0
            while (at < from.size) {
                val byte = if (from[at] == '%'.code.toByte() && at + 2 < from.size) hex(from, at + 1) else null
                bytes.write(byte ?: from[at].toInt())
                at += if (byte == null) 1 else 3
            }
            return bytes.toByteArray().decodeToString()
        }

        private fun hex(from: ByteArray, at: Int): Int? {
            val high = Character.digit(from[at].toInt().toChar(), 16)
            val low = Character.digit(from[at + 1].toInt().toChar(), 16)
            return if (high < 0 || low < 0) null else high * 16 + low
        }
    }
}

/** What stands as code in an answer names a file where it reads as one, by its ending or a line behind it, and is in one of the project's [folders]: an
 * address, a command and a folder stay words. [from]: where the conversation is. */
internal data class CodeFiles(val from: String, val folders: List<String>) {
    fun names(code: String): Boolean {
        val file = ChatLink.of(code) ?: return false
        return (file.line != null || ChatLink.ends(file.path)) && holds(file)
    }

    /** Whether a press can open it: it is in one of the folders. */
    fun holds(file: ChatLink) = folders.any { file.inside(it, from) != null }
}
