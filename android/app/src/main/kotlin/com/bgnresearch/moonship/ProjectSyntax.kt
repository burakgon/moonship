package com.bgnresearch.moonship

internal enum class CodeTone { Word, Type, Comment, String, Number }
internal data class CodeToken(val start: Int, val end: Int, val tone: CodeTone)

/** Presentation only. The editor never writes highlighted or normalized
 * content back to the model. Use plain text for unknown or very large files. */
internal object ProjectSyntax {
    private val code = setOf(
        "kt", "kts", "java", "js", "jsx", "ts", "tsx", "swift", "rs", "go", "dart", "c", "cpp", "h", "m",
        "mm", "cs", "css", "scss", "json", "jsonc", "php", "scala", "zig", "gradle", "groovy", "vue",
    )
    private val script = setOf("py", "sh", "bash", "zsh", "rb", "toml", "yaml", "yml", "pl", "r", "properties")
    private val keywords = (
        "let var val const static public private internal protected final lazy weak late class data enum interface " +
            "impl typealias object struct protocol fun func function fn def init import package export use module " +
            "new mut async await suspend throws throw try catch except finally raise guard return yield self this " +
            "true false null nil None True False if else elif case switch when break continue in while do for from " +
            "as is typeof instanceof extends override with match end then fi done and or not void type pub where"
        ).split(' ').toSet()

    fun tokens(path: String, text: String): List<CodeToken> {
        if (text.length > 64_000) return emptyList()
        val ext = path.substringAfterLast('.', "").lowercase()
        val hash = ext in script || path.substringAfterLast('/') in listOf("Makefile", "Dockerfile")
        val markdown = ext == "md" || ext == "markdown"
        if (!hash && !markdown && ext !in code) return emptyList()
        val list = ArrayList<CodeToken>()
        var i = 0
        while (i < text.length) {
            val start = i
            val c = text[i++]
            val next = text.getOrNull(i)
            val tone = when {
                hash && c == '#' || !hash && !markdown && c == '/' && next == '/' -> {
                    i = text.indexOf('\n', i).takeIf { it >= 0 } ?: text.length
                    CodeTone.Comment
                }
                markdown && c == '#' && (start == 0 || text[start - 1] == '\n') -> {
                    i = text.indexOf('\n', i).takeIf { it >= 0 } ?: text.length
                    CodeTone.Word
                }
                !hash && !markdown && c == '/' && next == '*' -> {
                    i = text.indexOf("*/", i + 1).takeIf { it >= 0 }?.plus(2) ?: text.length
                    CodeTone.Comment
                }
                c == '`' || !markdown && (c == '"' || c == '\'') -> {
                    while (i < text.length && text[i] != '\n') {
                        val item = text[i++]
                        if (item == c) break
                        if (item == '\\' && i < text.length) i++
                    }
                    CodeTone.String
                }
                markdown -> continue
                c.isDigit() -> {
                    while (i < text.length && (text[i].isDigit() || text[i] == '_' || text[i] == '.')) i++
                    CodeTone.Number
                }
                c.isLetter() || c == '_' -> {
                    while (i < text.length && (text[i].isLetterOrDigit() || text[i] == '_')) i++
                    when {
                        i - start <= 16 && text.substring(start, i) in keywords -> CodeTone.Word
                        c.isUpperCase() -> CodeTone.Type
                        else -> continue
                    }
                }
                else -> continue
            }
            list += CodeToken(start, i, tone)
            if (list.size > 2400) return emptyList()
        }
        return list
    }
}
