package com.bgnresearch.moonship

/** A branch as the place something starts from: "from main" in English, and in Turkish its name with the ending that says so, "main’den". The
 * ending follows the name's last sound as it is read. So it is with the branch something stands on, "on main", "main’de", and with the names of computers, folders and files. */
internal object BranchWords {
    fun from(name: String, turkish: Boolean) = if (turkish) name + "’" + ending(name) else name

    // -de beside -den, -ta beside -tan.
    fun on(name: String, turkish: Boolean) = if (turkish) name + "’" + ending(name).dropLast(1) else name

    /** The same as the place something goes to: "main’e", "orbit-2’ye". */
    fun to(name: String, turkish: Boolean) = if (turkish) name + "’" + (if (open(name)) "y" else "") + (if (ending(name).endsWith("an")) "a" else "e") else name

    /** The same as what something is done to: ".env’i", "notes’u", "orbit-2’yi". */
    fun it(name: String, turkish: Boolean): String {
        if (!turkish) return name
        val digits = last(name).takeLastWhile(Char::isDigit)
        val sound = if (digits.isEmpty()) vowel(name) else when {
            digits.length > 1 && digits.endsWith("00") -> 'ü'
            digits.length > 1 && digits.last() == '0' -> when (digits[digits.length - 2]) { '1', '3' -> 'o'; '4', '6', '9' -> 'ı'; else -> 'i' }
            else -> when (digits.last()) { '3', '4' -> 'ü'; '6', '0' -> 'ı'; '9' -> 'u'; else -> 'i' }
        }
        return name + "’" + (if (open(name)) "y" else "") + when (sound) { 'a', 'ı', 'â' -> "ı"; 'o', 'u', 'û' -> "u"; 'ö', 'ü' -> "ü"; else -> "i" }
    }

    private const val VOWELS = "aeıioöuüâîû"

    /** Those that are not read as they are written. */
    private val READ = mapOf("mac" to "mek", "iphone" to "ayfon", "ipad" to "ayped")

    /** The word a name ends with, by which it is read: "pc" of "studio-pc". */
    private fun last(name: String) = name.lowercase().split(Regex("[^\\p{L}\\p{N}]+")).lastOrNull { it.isNotEmpty() }.orEmpty().let { READ[it] ?: it }

    /** Its last vowel. Letters no vowel is among are read one by one, each ending in e. */
    private fun vowel(name: String) = last(name).takeLastWhile(Char::isLetter).lastOrNull { it in VOWELS } ?: 'e'

    /** Whether it ends in a vowel as it is read. */
    private fun open(name: String): Boolean {
        val digits = name.takeLastWhile { it.isDigit() }
        // As their number is read: "iki", "altı", "yedi", "yirmi", "elli".
        if (digits.isNotEmpty()) return digits.last() in "267" || digits.length > 1 && digits.last() == '0' && digits[digits.length - 2] in "25"
        val word = last(name)
        return word.lastOrNull()?.let { it in VOWELS || word.none { one -> one in VOWELS } } == true
    }

    /** -den after e, i, ö, ü and -dan after a, ı, o, u; -ten and -tan where a hard sound ends the name. */
    fun ending(name: String): String {
        val letters = last(name)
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
        val vowel = letters.takeLastWhile(Char::isLetter).lastOrNull { it in VOWELS } ?: return "den"
        return (if (last in "fstkçşhpcxq") "t" else "d") + if (vowel in "aıouâû") "an" else "en"
    }
}
