package com.bgnresearch.moonship

/** A branch as the place something starts from: "from main" in English, and in Turkish its name with the ending that says so, "main’den". The
 * ending follows the name's last sound as it is read. So it is with the branch something stands on: "on main", "main’de". */
internal object BranchWords {
    fun from(name: String, turkish: Boolean) = if (turkish) name + "’" + ending(name) else name

    // -de beside -den, -ta beside -tan.
    fun on(name: String, turkish: Boolean) = if (turkish) name + "’" + ending(name).dropLast(1) else name

    /** -den after e, i, ö, ü and -dan after a, ı, o, u; -ten and -tan where a hard sound ends the name. */
    fun ending(name: String): String {
        val letters = name.lowercase().filter { it.isLetterOrDigit() }
        val last = letters.lastOrNull() ?: return "den"
        if (last.isDigit()) {
            // As its number is read: "bir", "üç", "on", "kırk".
            val digits = letters.takeLastWhile(Char::isDigit).reversed()
            val zeros = digits.takeWhile { it == '0' }.length
            if (zeros > 1) return "den"
            if (zeros == 1 && digits.length > 1) return when (digits[1]) {
                '1', '3', '9' -> "dan"
                '4', '6' -> "tan"
                '7' -> "ten"
                else -> "den"
            }
            return when (last) {
                '3', '4', '5' -> "ten"
                '0', '6', '9' -> "dan"
                else -> "den"
            }
        }
        // Letters no vowel is among are read one by one, each ending in e.
        val vowel = letters.takeLastWhile(Char::isLetter).lastOrNull { it in "aeıioöuüâîû" } ?: return "den"
        return (if (last in "fstkçşhpcxq") "t" else "d") + if (vowel in "aıouâû") "an" else "en"
    }
}
