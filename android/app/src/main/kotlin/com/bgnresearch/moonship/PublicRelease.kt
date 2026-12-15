package com.bgnresearch.moonship

import java.nio.charset.CharacterCodingException
import java.time.LocalDate
import java.time.format.DateTimeParseException

/** Only the title and bullet subset emitted by tools/release-notes.py is displayed. */
internal class PublicRelease private constructor(val version: String, val date: String, val sections: List<Section>) {
    class Section(val title: String, val items: List<String>)

    fun comparedTo(installed: String): Int {
        val local = installed.substringBefore('-').split('.')
        for ((remote, current) in version.split('.').zip(local)) {
            val order = remote.toUInt().compareTo(current.toUInt())
            if (order != 0) return order
        }
        return 0
    }

    companion object {
        const val LIMIT = 32 * 1024

        fun validVersion(value: String): Boolean {
            val parts = value.split('.')
            return parts.size == 3 && parts.all { it.toUIntOrNull()?.toString() == it }
        }

        private fun control(c: Int): Boolean =
            (c != '\n'.code && Character.isISOControl(c)) || Character.getType(c) == Character.FORMAT.toInt() ||
                c == 0x2028 || c == 0x2029

        fun parse(expected: String, bytes: ByteArray): PublicRelease? {
            if (!validVersion(expected) || bytes.size > LIMIT) return null
            val text = try {
                bytes.decodeToString(throwOnInvalidSequence = true).replace("\r\n", "\n")
            } catch (_: CharacterCodingException) {
                return null
            }
            if (text.codePoints().anyMatch(::control)) return null
            if ('<' in text || "](" in text || "][" in text || "```" in text) return null
            val lines = text.lineSequence().iterator()
            val heading = "## $expected · "
            val header = lines.next()
            if (!header.startsWith(heading)) return null
            val date = header.removePrefix(heading)
            try {
                if (date.length != 10 || LocalDate.parse(date).year < 1) return null
            } catch (_: DateTimeParseException) {
                return null
            }
            val sections = mutableListOf<Section>()
            var items = mutableListOf<String>()
            var count = 0
            for (line in lines) {
                if (line.isEmpty()) continue
                val length = line.encodeToByteArray().size
                count++
                if (count > 96 || length > 768) return null
                when {
                    line.startsWith("### ") -> {
                        if (length - 4 > 100) return null
                        val title = line.drop(4).trim()
                        if (title.isEmpty() || sections.isNotEmpty() && items.isEmpty()) return null
                        items = mutableListOf()
                        sections.add(Section(title, items))
                    }
                    line.startsWith("- ") && sections.isNotEmpty() -> {
                        val item = line.drop(2).trim()
                        if (item.isEmpty()) return null
                        items.add(item)
                    }
                    else -> return null
                }
            }
            if (items.isEmpty()) return null
            return PublicRelease(expected, date, sections)
        }
    }
}
