package com.bgnresearch.moonship.bridge

import java.util.Locale

/** How the folder of a new project is spelled from the name a person types: as tools accept it. `docs/cases/folders.txt` has the rules, and the
 * window and the iPhone do the same. The project keeps the name as it was typed. */
object FolderName {
    /** The folder of a project called [name]; none where nothing of it is a letter or a digit. */
    fun of(name: String): String? {
        val out = StringBuilder()
        var length = 0
        fun put(letters: String) {
            out.append(letters)
            length += letters.codePointCount(0, letters.length)
        }
        for (point in name.codePoints().toArray()) for (small in String(Character.toChars(point)).lowercase(Locale.ROOT).codePoints().toArray()) {
            if (small in 0x300..0x36F && out.lastOrNull()?.let { it in 'a'..'z' } == true) continue
            val letters = without[small]
            when {
                letters != null -> put(letters)
                small in 'a'.code..'z'.code || small in '0'.code..'9'.code || small >= 0xC0 && !between(small) -> put(String(Character.toChars(small)))
                out.isNotEmpty() && out.last() != '-' -> put("-")
            }
        }
        val kept = if (length <= LONGEST) out.toString() else out.substring(0, out.offsetByCodePoints(0, LONGEST))
        return kept.trimEnd('-').ifEmpty { null }
    }

    /** So many characters at most. */
    private const val LONGEST = 64

    /** Spaces, punctuation and pictures from U+00C0 on. */
    private fun between(point: Int) = point == 0xD7 || point == 0xF7 || point in 0x2000..0x2BFF || point in 0x3000..0x3004 || point in 0x3008..0x3020 ||
        point == 0x3030 || point in 0xE000..0xF8FF || point in 0xFE00..0xFE1F || point in 0xFE30..0xFE4F || point == 0xFEFF || point in 0xFF00..0xFF0F ||
        point in 0xFF1A..0xFF20 || point in 0xFF3B..0xFF40 || point in 0xFF5B..0xFF65 || point in 0x1F000..0x1FAFF || point >= 0xE0000

    /** What stands for a letter: the letter from a to z it is without its marks, or the one or two that are written in its place. */
    private val without: Map<Int, String> = buildMap {
        for ((letter, marked) in listOf(
            "a" to "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặ",
            "b" to "ḃḅḇ",
            "c" to "çćĉċčḉ",
            "d" to "ďḋḍḏḑḓ",
            "e" to "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ",
            "f" to "ḟ",
            "g" to "ĝğġģǧǵḡ",
            "h" to "ĥȟḣḥḧḩḫẖ",
            "i" to "ìíîïĩīĭįǐȉȋḭḯỉị",
            "j" to "ĵǰ",
            "k" to "ķǩḱḳḵ",
            "l" to "ĺļľḷḹḻḽ",
            "m" to "ḿṁṃ",
            "n" to "ñńņňǹṅṇṉṋ",
            "o" to "òóôõöōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ",
            "p" to "ṕṗ",
            "r" to "ŕŗřȑȓṙṛṝṟ",
            "s" to "śŝşšșṡṣṥṧṩ",
            "t" to "ţťțṫṭṯṱẗ",
            "u" to "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự",
            "v" to "ṽṿ",
            "w" to "ŵẁẃẅẇẉẘ",
            "x" to "ẋẍ",
            "y" to "ýÿŷȳẏẙỳỵỷỹ",
            "z" to "źżžẑẓẕ",
        )) for (point in marked.codePoints().toArray()) put(point, letter)
        for ((other, letters) in listOf('ß' to "ss", 'æ' to "ae", 'œ' to "oe", 'ø' to "o", 'đ' to "d", 'ð' to "d", 'ł' to "l", 'þ' to "th", 'ı' to "i", 'ǿ' to "o"))
            put(other.code, letters)
    }
}
