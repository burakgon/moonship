package com.bgnresearch.moonship

internal enum class CodeTone { Word, Type, Comment, String, Number }
internal data class CodeToken(val start: Int, val end: Int, val tone: CodeTone)

/** Presentation only. The editor never writes highlighted or normalized
 * content back to the model. Use plain text for unknown or very large files. */
internal object ProjectSyntax {
    private val code = setOf(
        "kt", "kts", "java", "js", "jsx", "mjs", "cjs", "ts", "tsx", "swift", "rs", "go", "dart", "c", "cc", "cpp", "h", "hpp", "m",
        "mm", "cs", "css", "scss", "json", "jsonc", "php", "scala", "zig", "gradle", "groovy", "vue", "svelte", "sql",
    )
    private val script = setOf("py", "sh", "bash", "zsh", "rb", "toml", "yaml", "yml", "pl", "r", "properties", "env")
    private val markup = setOf("html", "htm", "xml", "svg", "plist")
    /** Names and what they are set to: words in them are no words of a language. */
    private val data = setOf("json", "jsonc", "toml", "yaml", "yml", "properties", "env")
    /** Text between backticks goes on over lines. */
    private val templates = setOf("js", "jsx", "mjs", "cjs", "ts", "tsx", "go", "vue", "svelte")
    private val preprocessed = setOf("c", "cc", "cpp", "h", "hpp", "m", "mm", "cs")
    private val keywords = (
        "let var val const static public private internal protected final lazy weak late class data enum interface " +
            "impl typealias object struct protocol fun func function fn def init import package export use module " +
            "new mut async await suspend throws throw try catch except finally raise guard return yield self this " +
            "true false null nil None True False if else elif case switch when break continue in while do for from " +
            "as is typeof instanceof extends override with match end then fi done and or not void type pub where " +
            "mod trait crate super move ref dyn loop echo local pass global lambda defer chan map range select"
        ).split(' ').toSet()
    private val asked = (
        "select from where insert into values update set delete create alter drop table view index unique primary key references foreign on join left " +
            "right inner outer cross full group by order having limit offset union all distinct as and or not null is in like between exists case when then " +
            "else end begin commit rollback with recursive returning default constraint if add column cascade asc desc true false explain analyze"
        ).split(' ').toSet()
    private val settled = setOf("true", "false", "null", "yes", "no", "on", "off")

    fun tokens(path: String, text: String): List<CodeToken> {
        if (text.length > 64_000) return emptyList()
        val ext = path.substringAfterLast('.', "").lowercase()
        if (ext in markup) return tags(text)
        val hash = ext in script || path.substringAfterLast('/') in listOf("Makefile", "Dockerfile")
        val markdown = ext == "md" || ext == "markdown"
        if (!hash && !markdown && ext !in code) return emptyList()
        val sql = ext == "sql"
        val names = ext in data
        val list = ArrayList<CodeToken>()
        var i = 0
        fun past(sign: String, from: Int) = text.indexOf(sign, from).let { if (it < 0) text.length else it + sign.length }
        /** What stands before a colon or a sign of being set is a name. */
        fun named(): Boolean {
            var at = i
            while (at < text.length && text[at] == ' ') at++
            return at < text.length && (text[at] == ':' || text[at] == '=')
        }
        while (i < text.length) {
            val start = i
            val c = text[i++]
            val next = text.getOrNull(i)
            val tone = when {
                hash && c == '#' || !hash && !markdown && !sql && ext != "css" && c == '/' && next == '/' || sql && c == '-' && next == '-' -> {
                    i = text.indexOf('\n', i).takeIf { it >= 0 } ?: text.length
                    CodeTone.Comment
                }
                markdown && c == '#' && (start == 0 || text[start - 1] == '\n') -> {
                    i = text.indexOf('\n', i).takeIf { it >= 0 } ?: text.length
                    CodeTone.Word
                }
                !hash && !markdown && c == '/' && next == '*' -> {
                    i = past("*/", i + 1)
                    CodeTone.Comment
                }
                c == '#' && next?.isLetter() == true && ext in preprocessed -> {
                    while (i < text.length && text[i].isLetter()) i++
                    CodeTone.Word
                }
                // One letter between two signs; else it is how long something lives.
                c == '\'' && ext == "rs" -> {
                    val close = if (next == '\\') text.indexOf('\'', i + 2) else if (text.getOrNull(i + 1) == '\'') i + 1 else -1
                    if (close in i..i + 12) {
                        i = close + 1
                        CodeTone.String
                    } else {
                        while (i < text.length && (text[i].isLetterOrDigit() || text[i] == '_')) i++
                        CodeTone.Type
                    }
                }
                !markdown && (c == '"' || c == '\'' && hash) && next == c && text.getOrNull(i + 1) == c -> {
                    i = past(text.substring(start, start + 3), start + 3)
                    CodeTone.String
                }
                c == '`' || !markdown && (c == '"' || c == '\'') -> {
                    val on = c == '`' && ext in templates
                    while (i < text.length && (on || text[i] != '\n')) {
                        val item = text[i++]
                        if (item == c) break
                        if (item == '\\' && i < text.length) i++
                    }
                    if (names && named()) CodeTone.Type else CodeTone.String
                }
                markdown -> continue
                c.isDigit() -> {
                    while (i < text.length && (text[i].isLetterOrDigit() || text[i] == '_' || text[i] == '.' && text.getOrNull(i + 1)?.isDigit() == true)) i++
                    CodeTone.Number
                }
                c.isLetter() || c == '_' -> {
                    while (i < text.length && (text[i].isLetterOrDigit() || text[i] == '_' || names && (text[i] == '-' || text[i] == '.'))) i++
                    val word = if (i - start <= 16) text.substring(start, i) else ""
                    when {
                        names -> if (named()) CodeTone.Type else if (word in settled) CodeTone.Word else continue
                        sql -> if (word.lowercase() in asked) CodeTone.Word else continue
                        word in keywords -> CodeTone.Word
                        c.isUpperCase() -> CodeTone.Type
                        else -> continue
                    }
                }
                else -> continue
            }
            list += CodeToken(start, i, tone)
            if (list.size > MOST) return emptyList()
        }
        return list
    }

    /** Of markup the tags by their names, what stands in them, and what is said beside. */
    private fun tags(text: String): List<CodeToken> {
        val list = ArrayList<CodeToken>()
        var i = 0
        while (list.size <= MOST) {
            val start = text.indexOf('<', i)
            if (start < 0) return list
            if (text.startsWith("<!--", start)) {
                i = text.indexOf("-->", start).let { if (it < 0) text.length else it + 3 }
                list += CodeToken(start, i, CodeTone.Comment)
                continue
            }
            i = start + 1
            while (i < text.length && text[i] in "/!?") i++
            val name = i
            while (i < text.length && (text[i].isLetterOrDigit() || text[i] in "-_:.")) i++
            if (i == name) continue
            list += CodeToken(name, i, CodeTone.Word)
            while (i < text.length && text[i] != '>' && text[i] != '<') {
                val from = i
                val c = text[i++]
                if (c == '"' || c == '\'') {
                    i = text.indexOf(c, i).let { if (it < 0) text.length else it + 1 }
                    list += CodeToken(from, i, CodeTone.String)
                } else if (c.isLetter() || c == '@' || c == ':') {
                    while (i < text.length && (text[i].isLetterOrDigit() || text[i] in "-_:.")) i++
                    list += CodeToken(from, i, CodeTone.Type)
                }
            }
        }
        return emptyList()
    }

    private const val MOST = 2_400
}
