package com.bgnresearch.moonship

/** The file a link in an answer leads to, and the line it names: by its path
 * or its address, `file:///w/render.rs#L42`. None for what is no file, as a
 * page. The rule is the window's, `linked` in app/talk/view.rs. */
internal data class ChatLink(val path: String, val line: Int?) {
    /** Its place in a project, when it is in it. [folder]: where the conversation is. */
    fun inside(root: String, folder: String): String? {
        val whole = if (path.startsWith('/')) path else folder.trimEnd('/') + "/" + path
        val start = root.trimEnd('/') + "/"
        return whole.removePrefix(start).takeIf { whole.startsWith(start) && it.isNotEmpty() }
    }

    companion object {
        fun of(target: String): ChatLink? {
            val mark = target.lastIndexOf("#L")
            val place = if (mark < 0) target else target.take(mark)
            val line = if (mark < 0) null else target.drop(mark + 2).takeWhile { it in '0'..'9' }.toIntOrNull()
            val address = place.startsWith("file:///")
            val whole = address || (place.startsWith('/') && !place.startsWith("//"))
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

        /** A path in the chat's folder: a name with an ending, and nothing a page or a part of one would have. */
        private fun reads(path: String): Boolean {
            val name = path.substringAfterLast('/')
            val ending = name.substringAfterLast('.', "")
            return !path.startsWith('/') && ".." !in path && name.length > ending.length + 1 && ending.length in 1..8 &&
                ending.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' } && path.all { it.isLetterOrDigit() || it in "/._-+@" }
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
